#![deny(unsafe_op_in_unsafe_fn)]

mod crystal;
mod episode;
mod quant;
mod store;

pub use crystal::{SkillCrystal, StepTemplate};
pub use episode::{Episode, Feedback};
pub use quant::{quantize_f32, QuantError, QuantVec};
pub use store::{MemoryDb, MemoryError, SearchHit};

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_db() -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("millet-mem-{}.db", std::process::id()));
        p
    }

    #[test]
    fn crystal_roundtrip_and_search() {
        let path = temp_db();
        let _ = std::fs::remove_file(&path);
        let mut db = MemoryDb::create(&path).unwrap();

        let emb = quantize_f32(&[0.2, 0.8, 0.1, 0.0], 4).unwrap();
        let crystal = SkillCrystal {
            id: 1,
            name: "list_tmp".into(),
            steps: vec![StepTemplate {
                command: "ls {path}".into(),
            }],
            success_count: 3,
            embedding: emb,
        };
        db.put_crystal(crystal).unwrap();
        db.put_episode(Episode {
            id: 1,
            command: "ls /tmp".into(),
            exit_code: 0,
            feedback: Feedback::Positive,
            embedding: quantize_f32(&[0.25, 0.75, 0.05, 0.0], 4).unwrap(),
        })
        .unwrap();
        db.flush().unwrap();

        let db = MemoryDb::open(&path).unwrap();
        let q = quantize_f32(&[0.2, 0.8, 0.0, 0.0], 4).unwrap();
        let hits = db.search_crystals(&q, 1).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "list_tmp");
        assert_eq!(db.episodes().len(), 1);
        let _ = std::fs::remove_file(&path);
    }
}
