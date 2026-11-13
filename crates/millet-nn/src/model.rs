use crate::mmap::{MappedWeights, MmapError};
use crate::ssm::{SsmCell, SsmState};
use crate::weights::{WeightHeader, VERSION};
use millet_tensor::{TernaryMat, TensorError};
use millet_tokenizer::TokenId;
use std::fs;
use std::io::Write;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelConfig {
    pub d_model: usize,
    pub n_layer: usize,
    pub vocab_size: usize,
}

#[derive(Debug)]
pub enum ModelError {
    Tensor(TensorError),
    Mmap(MmapError),
    Io(std::io::Error),
    BadHeader,
    BadLayout,
    Oov,
}

impl From<TensorError> for ModelError {
    fn from(value: TensorError) -> Self {
        Self::Tensor(value)
    }
}

impl From<MmapError> for ModelError {
    fn from(value: MmapError) -> Self {
        Self::Mmap(value)
    }
}

impl From<std::io::Error> for ModelError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

#[derive(Debug, Clone)]
pub struct ModelState {
    pub layers: Vec<SsmState>,
}

#[derive(Debug, Clone)]
pub struct MicroSsmLm {
    config: ModelConfig,
    embed: TernaryMat,
    layers: Vec<SsmCell>,
    lm_head: TernaryMat,
}

impl MicroSsmLm {
    pub fn new(
        config: ModelConfig,
        embed: TernaryMat,
        layers: Vec<SsmCell>,
        lm_head: TernaryMat,
    ) -> Result<Self, ModelError> {
        if layers.len() != config.n_layer
            || embed.rows() != config.vocab_size
            || embed.cols() != config.d_model
            || lm_head.rows() != config.vocab_size
            || lm_head.cols() != config.d_model
        {
            return Err(ModelError::BadLayout);
        }
        Ok(Self {
            config,
            embed,
            layers,
            lm_head,
        })
    }

    pub fn config(&self) -> &ModelConfig {
        &self.config
    }

    pub fn new_state(&self) -> ModelState {
        ModelState {
            layers: self.layers.iter().map(SsmCell::new_state).collect(),
        }
    }

    pub fn forward_token(&self, token: TokenId, state: &mut ModelState) -> Result<Vec<f32>, ModelError> {
        let idx = token as usize;
        if idx >= self.config.vocab_size {
            return Err(ModelError::Oov);
        }
        if state.layers.len() != self.layers.len() {
            return Err(ModelError::BadLayout);
        }

        let mut x = vec![0.0f32; self.config.d_model];
        // embed row via unit vector gemv on columns: gather ternary row
        for c in 0..self.config.d_model {
            x[c] = self.embed.get(idx, c).as_f32();
        }

        for (layer, layer_state) in self.layers.iter().zip(state.layers.iter_mut()) {
            x = layer.step(&x, layer_state)?;
        }

        let mut logits = vec![0.0f32; self.config.vocab_size];
        self.lm_head.gemv(&x, &mut logits)?;
        Ok(logits)
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, ModelError> {
        let header = WeightHeader {
            version: VERSION,
            d_model: self.config.d_model as u32,
            n_layer: self.config.n_layer as u32,
            vocab_size: self.config.vocab_size as u32,
        };
        let mut out = Vec::new();
        out.extend_from_slice(&header.encode());
        write_ternary(&mut out, &self.embed);
        for layer in &self.layers {
            for &a in &layer.a {
                out.extend_from_slice(&a.to_le_bytes());
            }
            write_ternary(&mut out, &layer.out_proj);
        }
        write_ternary(&mut out, &self.lm_head);
        Ok(out)
    }

    pub fn from_mapped(mapped: &MappedWeights) -> Result<Self, ModelError> {
        Self::from_bytes(mapped.as_bytes())
    }

    pub fn load(path: &Path) -> Result<Self, ModelError> {
        let mapped = MappedWeights::open(path)?;
        Self::from_mapped(&mapped)
    }

    pub fn save(&self, path: &Path) -> Result<(), ModelError> {
        let bytes = self.to_bytes()?;
        let mut file = fs::File::create(path)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        Ok(())
    }

    // Deterministic stub weights sized for a tokenizer vocab; for bootstrapping offline packs.
    pub fn stub(config: ModelConfig) -> Result<Self, ModelError> {
        let embed = TernaryMat::zeros(config.vocab_size, config.d_model);
        let head = TernaryMat::zeros(config.vocab_size, config.d_model);
        let mut layers = Vec::with_capacity(config.n_layer);
        for _ in 0..config.n_layer {
            let a = vec![0.9_f32; config.d_model];
            let out_proj = TernaryMat::zeros(config.d_model, config.d_model);
            layers.push(SsmCell::new(config.d_model, a, out_proj));
        }
        Self::new(config, embed, layers, head)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ModelError> {
        let header = WeightHeader::decode(bytes).ok_or(ModelError::BadHeader)?;
        if header.version != VERSION {
            return Err(ModelError::BadHeader);
        }
        let config = ModelConfig {
            d_model: header.d_model as usize,
            n_layer: header.n_layer as usize,
            vocab_size: header.vocab_size as usize,
        };
        let mut ofs = WeightHeader::BYTES;
        let embed = read_ternary(bytes, &mut ofs, config.vocab_size, config.d_model)?;
        let mut layers = Vec::with_capacity(config.n_layer);
        for _ in 0..config.n_layer {
            let mut a = Vec::with_capacity(config.d_model);
            for _ in 0..config.d_model {
                let chunk = bytes.get(ofs..ofs + 4).ok_or(ModelError::BadLayout)?;
                a.push(f32::from_le_bytes(chunk.try_into().map_err(|_| ModelError::BadLayout)?));
                ofs += 4;
            }
            let out_proj = read_ternary(bytes, &mut ofs, config.d_model, config.d_model)?;
            layers.push(SsmCell::new(config.d_model, a, out_proj));
        }
        let lm_head = read_ternary(bytes, &mut ofs, config.vocab_size, config.d_model)?;
        Self::new(config, embed, layers, lm_head)
    }
}

fn write_ternary(out: &mut Vec<u8>, mat: &TernaryMat) {
    for word in mat.packed() {
        out.extend_from_slice(&word.to_le_bytes());
    }
}

fn read_ternary(
    bytes: &[u8],
    ofs: &mut usize,
    rows: usize,
    cols: usize,
) -> Result<TernaryMat, ModelError> {
    let words = rows.saturating_mul(cols).saturating_mul(2).div_ceil(64);
    let mut packed = Vec::with_capacity(words);
    for _ in 0..words {
        let chunk = bytes.get(*ofs..*ofs + 8).ok_or(ModelError::BadLayout)?;
        packed.push(u64::from_le_bytes(
            chunk.try_into().map_err(|_| ModelError::BadLayout)?,
        ));
        *ofs += 8;
    }
    TernaryMat::from_packed(rows, cols, packed).map_err(ModelError::from)
}
