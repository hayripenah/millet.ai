use millet_nn::{MicroSsmLm, ModelError};
use millet_tokenizer::{SpecialToken, TokenId, Tokenizer};

pub(crate) struct Slm {
    pub(crate) tokenizer: Tokenizer,
    pub(crate) model: MicroSsmLm,
}

impl Slm {
    // Greedy decode; returns the text and the number of tokens fed through the model.
    pub(crate) fn generate(&self, prompt: &str, max_new: usize) -> Result<(String, u32), ModelError> {
        let mut state = self.model.new_state();
        let mut prompt_ids = self.tokenizer.encode(prompt);
        prompt_ids.pop();
        let mut logits = Vec::new();
        for &id in &prompt_ids {
            logits = self.model.forward_token(id, &mut state)?;
        }

        let mut generated = Vec::new();
        while generated.len() < max_new {
            let Some(next) = argmax(&logits) else { break };
            if next == SpecialToken::Eos.id() {
                break;
            }
            generated.push(next);
            logits = self.model.forward_token(next, &mut state)?;
        }
        let tokens = (prompt_ids.len() + generated.len()) as u32;
        Ok((self.tokenizer.decode(&generated), tokens))
    }
}

fn argmax(logits: &[f32]) -> Option<TokenId> {
    let mut best: Option<(usize, f32)> = None;
    for (index, &value) in logits.iter().enumerate() {
        if best.is_none_or(|(_, top)| value > top) {
            best = Some((index, value));
        }
    }
    best.map(|(index, _)| index as TokenId)
}
