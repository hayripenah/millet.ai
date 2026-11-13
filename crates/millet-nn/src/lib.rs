#![deny(unsafe_op_in_unsafe_fn)]

mod mmap;
mod model;
mod ssm;
mod weights;

pub use mmap::{MappedWeights, MmapError};
pub use model::{MicroSsmLm, ModelConfig, ModelError, ModelState};
pub use ssm::SsmCell;
pub use weights::{WeightHeader, MAGIC, VERSION};

#[cfg(test)]
mod tests {
    use super::*;
    use millet_tensor::{TernaryMat, TernaryValue};
    use std::io::Write;

    fn tiny_model() -> MicroSsmLm {
        let d = 4usize;
        let vocab = 8usize;
        let embed = TernaryMat::from_values(
            vocab,
            d,
            &vec![TernaryValue::Pos; vocab * d],
        )
        .unwrap();
        let out_proj = TernaryMat::from_values(
            d,
            d,
            &[
                TernaryValue::Pos,
                TernaryValue::Zero,
                TernaryValue::Neg,
                TernaryValue::Zero,
                TernaryValue::Zero,
                TernaryValue::Pos,
                TernaryValue::Zero,
                TernaryValue::Neg,
                TernaryValue::Neg,
                TernaryValue::Zero,
                TernaryValue::Pos,
                TernaryValue::Zero,
                TernaryValue::Zero,
                TernaryValue::Neg,
                TernaryValue::Zero,
                TernaryValue::Pos,
            ],
        )
        .unwrap();
        let head = TernaryMat::from_values(vocab, d, &vec![TernaryValue::Pos; vocab * d]).unwrap();
        MicroSsmLm::new(
            ModelConfig {
                d_model: d,
                n_layer: 1,
                vocab_size: vocab,
            },
            embed,
            vec![SsmCell::new(d, [0.9, 0.8, 0.7, 0.6], out_proj)],
            head,
        )
        .unwrap()
    }

    #[test]
    fn forward_is_o1_state() {
        let model = tiny_model();
        let mut state = model.new_state();
        let logits0 = model.forward_token(1, &mut state).unwrap();
        assert_eq!(logits0.len(), 8);
        let before = state.layers[0].h.clone();
        let _ = model.forward_token(2, &mut state).unwrap();
        assert_ne!(before, state.layers[0].h);
        assert_eq!(state.layers[0].h.len(), 4);
    }

    #[test]
    fn mmap_roundtrip_header() {
        let model = tiny_model();
        let bytes = model.to_bytes().unwrap();
        let dir = std::env::temp_dir();
        let path = dir.join("millet-nn-test.mlnn");
        {
            let mut f = std::fs::File::create(&path).unwrap();
            f.write_all(&bytes).unwrap();
        }
        let mapped = MappedWeights::open(&path).unwrap();
        let loaded = MicroSsmLm::from_mapped(&mapped).unwrap();
        assert_eq!(loaded.config().d_model, 4);
        assert_eq!(loaded.config().vocab_size, 8);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn save_load_path_roundtrip() {
        let model = MicroSsmLm::stub(ModelConfig {
            d_model: 8,
            n_layer: 1,
            vocab_size: 64,
        })
        .unwrap();
        let path = std::env::temp_dir().join(format!("millet-nn-save-{}.mlnn", std::process::id()));
        model.save(&path).unwrap();
        let loaded = MicroSsmLm::load(&path).unwrap();
        assert_eq!(loaded.config().d_model, 8);
        assert_eq!(loaded.config().vocab_size, 64);
        let _ = std::fs::remove_file(&path);
    }
}
