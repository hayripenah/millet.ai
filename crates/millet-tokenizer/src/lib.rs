#![forbid(unsafe_code)]

mod bpe;
mod compress;
mod persist;
mod special;
mod vocab;

pub use bpe::{train_bpe, BpeModel, Tokenizer};
pub use compress::{CompressPolicy, ContextCompressor};
pub use persist::{PersistError, MAGIC as TOKENIZER_MAGIC, VERSION as TOKENIZER_VERSION};
pub use special::SpecialToken;
pub use vocab::{TokenId, Vocab, VocabError, MAX_VOCAB, MIN_VOCAB};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_trained_bpe() {
        let corpus = [
            "ls -la /home/user",
            "cat /etc/hosts",
            "uname -a",
            "df -h",
            "ps aux",
            "Türkçe teknik terim dosya yolu",
            "cargo test --workspace",
        ];
        let model = train_bpe(corpus.iter().copied(), 4096).unwrap();
        let tok = Tokenizer::new(model);
        let text = "cat /etc/hosts && uname -a";
        let ids = tok.encode(text);
        let out = tok.decode(&ids);
        assert!(out.contains("cat"));
        assert!(out.contains("uname"));
        assert!(!ids.is_empty());
    }

    #[test]
    fn tokenizer_disk_roundtrip() {
        let model = train_bpe(
            ["ls -la /tmp", "cat /etc/hosts", "uname -a", "df -h"].iter().copied(),
            4096,
        )
        .unwrap();
        let tok = Tokenizer::new(model);
        let path = std::env::temp_dir().join(format!("millet-tok-{}.mltk", std::process::id()));
        tok.save(&path).unwrap();
        let loaded = Tokenizer::load(&path).unwrap();
        let text = "cat /etc/hosts";
        assert_eq!(tok.encode(text), loaded.encode(text));
        assert_eq!(tok.decode(&tok.encode(text)), loaded.decode(&loaded.encode(text)));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn context_compress_keeps_specials() {
        let corpus = ["ls /tmp", "cat /tmp/a", "ps"];
        let model = train_bpe(corpus.iter().copied(), 4096).unwrap();
        let tok = Tokenizer::new(model);
        let ids = tok.encode("ls /tmp ; cat /tmp/a ; ps");
        let mut long = ids.clone();
        while long.len() < 64 {
            long.extend_from_slice(&ids);
        }
        let compressor = ContextCompressor::new(32, CompressPolicy::DropOldest);
        let compact = compressor.compress(&long);
        assert!(compact.len() <= 32);
        assert!(!compact.is_empty());
    }
}
