pub const MAGIC: &[u8; 4] = b"MLNN";
pub const VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeightHeader {
    pub version: u32,
    pub d_model: u32,
    pub n_layer: u32,
    pub vocab_size: u32,
}

impl WeightHeader {
    pub const BYTES: usize = 20;

    pub fn encode(self) -> [u8; Self::BYTES] {
        let mut out = [0u8; Self::BYTES];
        out[0..4].copy_from_slice(MAGIC);
        out[4..8].copy_from_slice(&self.version.to_le_bytes());
        out[8..12].copy_from_slice(&self.d_model.to_le_bytes());
        out[12..16].copy_from_slice(&self.n_layer.to_le_bytes());
        out[16..20].copy_from_slice(&self.vocab_size.to_le_bytes());
        out
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < Self::BYTES || &bytes[0..4] != MAGIC {
            return None;
        }
        Some(Self {
            version: u32::from_le_bytes(bytes[4..8].try_into().ok()?),
            d_model: u32::from_le_bytes(bytes[8..12].try_into().ok()?),
            n_layer: u32::from_le_bytes(bytes[12..16].try_into().ok()?),
            vocab_size: u32::from_le_bytes(bytes[16..20].try_into().ok()?),
        })
    }
}
