use crate::special::SpecialToken;
use crate::vocab::{TokenId, Vocab, VocabError, MIN_VOCAB};
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct BpeModel {
    pub vocab: Vocab,
    merges: Vec<(String, String)>,
    merge_rank: HashMap<(String, String), u32>,
}

impl BpeModel {
    pub fn merges(&self) -> &[(String, String)] {
        &self.merges
    }

    pub fn from_parts(vocab: Vocab, merges: Vec<(String, String)>) -> Self {
        let mut merge_rank = HashMap::with_capacity(merges.len());
        for (rank, pair) in merges.iter().cloned().enumerate() {
            merge_rank.insert(pair, rank as u32);
        }
        Self {
            vocab,
            merges,
            merge_rank,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Tokenizer {
    model: BpeModel,
}

impl Tokenizer {
    pub fn new(model: BpeModel) -> Self {
        Self { model }
    }

    pub fn model(&self) -> &BpeModel {
        &self.model
    }

    pub fn encode(&self, text: &str) -> Vec<TokenId> {
        let mut ids = Vec::new();
        ids.push(SpecialToken::Bos.id());
        for piece in pretokenize(text) {
            ids.extend(self.encode_piece(&piece));
        }
        ids.push(SpecialToken::Eos.id());
        ids
    }

    pub fn decode(&self, ids: &[TokenId]) -> String {
        let mut out = String::new();
        for &id in ids {
            if matches!(
                id,
                x if x == SpecialToken::Pad.id()
                    || x == SpecialToken::Bos.id()
                    || x == SpecialToken::Eos.id()
            ) {
                continue;
            }
            if id == SpecialToken::Unk.id() {
                out.push('�');
                continue;
            }
            if let Ok(tok) = self.model.vocab.token(id) {
                if tok == SpecialToken::Path.as_str() || tok == SpecialToken::Cmd.as_str() {
                    continue;
                }
                out.push_str(tok);
            }
        }
        out
    }

    fn encode_piece(&self, piece: &str) -> Vec<TokenId> {
        if piece.is_empty() {
            return Vec::new();
        }
        if let Some(id) = self.model.vocab.id(piece) {
            return vec![id];
        }

        let mut symbols: Vec<String> = piece.chars().map(|c| c.to_string()).collect();
        if symbols.is_empty() {
            return vec![self.model.vocab.unk_id()];
        }

        loop {
            let mut best: Option<(usize, u32)> = None;
            for i in 0..symbols.len().saturating_sub(1) {
                let key = (symbols[i].clone(), symbols[i + 1].clone());
                if let Some(&rank) = self.model.merge_rank.get(&key) {
                    if best.map(|(_, r)| rank < r).unwrap_or(true) {
                        best = Some((i, rank));
                    }
                }
            }
            let Some((i, _)) = best else { break };
            let merged = format!("{}{}", symbols[i], symbols[i + 1]);
            symbols[i] = merged;
            symbols.remove(i + 1);
        }

        symbols
            .into_iter()
            .map(|s| self.model.vocab.id(&s).unwrap_or_else(|| self.model.vocab.unk_id()))
            .collect()
    }
}

pub fn train_bpe<'a, I>(corpus: I, vocab_size: usize) -> Result<BpeModel, VocabError>
where
    I: IntoIterator<Item = &'a str>,
{
    let vocab_size = vocab_size.clamp(MIN_VOCAB, crate::vocab::MAX_VOCAB);
    let mut vocab = Vocab::with_capacity(vocab_size)?;

    let mut word_freqs: HashMap<String, u32> = HashMap::new();
    for doc in corpus {
        for piece in pretokenize(doc) {
            for ch in piece.chars() {
                let _ = vocab.insert(ch.to_string());
            }
            *word_freqs.entry(piece).or_insert(0) += 1;
        }
    }

    let mut splits: HashMap<String, Vec<String>> = word_freqs
        .keys()
        .map(|w| (w.clone(), w.chars().map(|c| c.to_string()).collect()))
        .collect();

    let mut merges = Vec::new();
    let mut merge_rank = HashMap::new();

    while vocab.len() < vocab_size {
        let mut pair_counts: HashMap<(String, String), u32> = HashMap::new();
        for (word, parts) in &splits {
            let freq = word_freqs[word];
            for i in 0..parts.len().saturating_sub(1) {
                *pair_counts
                    .entry((parts[i].clone(), parts[i + 1].clone()))
                    .or_insert(0) += freq;
            }
        }
        let Some(((left, right), _)) = pair_counts.into_iter().max_by_key(|(_, c)| *c) else {
            break;
        };
        let merged = format!("{left}{right}");
        if vocab.insert(merged.clone()).is_err() {
            break;
        }
        let rank = merges.len() as u32;
        merges.push((left.clone(), right.clone()));
        merge_rank.insert((left.clone(), right.clone()), rank);

        for parts in splits.values_mut() {
            let mut i = 0;
            while i < parts.len().saturating_sub(1) {
                if parts[i] == left && parts[i + 1] == right {
                    parts[i] = merged.clone();
                    parts.remove(i + 1);
                } else {
                    i += 1;
                }
            }
        }
    }

    // Seed remaining slots with frequent pieces for command/path affinity.
    let mut ranked: Vec<_> = word_freqs.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    for (piece, _) in ranked {
        if vocab.len() >= vocab_size {
            break;
        }
        let _ = vocab.insert(piece);
    }
    while vocab.len() < vocab_size {
        let filler = format!("<r{}>", vocab.len());
        vocab.insert(filler)?;
    }

    Ok(BpeModel {
        vocab,
        merges,
        merge_rank,
    })
}

fn pretokenize(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut buf = String::new();
    let flush = |buf: &mut String, out: &mut Vec<String>| {
        if !buf.is_empty() {
            out.push(std::mem::take(buf));
        }
    };

    for c in text.chars() {
        if c == '/' || c == '\\' || c.is_whitespace() || matches!(c, '-' | '_' | '.' | ':' | '=' | '@')
        {
            flush(&mut buf, &mut out);
            out.push(c.to_string());
            continue;
        }
        if c.is_ascii_alphanumeric() {
            buf.push(c);
            continue;
        }
        flush(&mut buf, &mut out);
        out.push(c.to_string());
    }
    flush(&mut buf, &mut out);
    out
}
