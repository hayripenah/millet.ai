use crate::special::SpecialToken;
use std::collections::HashMap;

pub type TokenId = u16;

pub const MIN_VOCAB: usize = 4096;
pub const MAX_VOCAB: usize = 8192;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VocabError {
    SizeOutOfRange,
    Full,
    MissingToken,
}

#[derive(Debug, Clone)]
pub struct Vocab {
    token_to_id: HashMap<String, TokenId>,
    id_to_token: Vec<String>,
    capacity: usize,
}

impl Vocab {
    pub fn with_capacity(capacity: usize) -> Result<Self, VocabError> {
        if !(MIN_VOCAB..=MAX_VOCAB).contains(&capacity) {
            return Err(VocabError::SizeOutOfRange);
        }
        let mut vocab = Self {
            token_to_id: HashMap::with_capacity(capacity),
            id_to_token: Vec::with_capacity(capacity),
            capacity,
        };
        for special in SpecialToken::ALL {
            vocab.insert(special.as_str().to_string())?;
        }
        Ok(vocab)
    }

    pub fn len(&self) -> usize {
        self.id_to_token.len()
    }

    pub fn is_empty(&self) -> bool {
        self.id_to_token.is_empty()
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn insert(&mut self, token: String) -> Result<TokenId, VocabError> {
        if let Some(&id) = self.token_to_id.get(&token) {
            return Ok(id);
        }
        if self.id_to_token.len() >= self.capacity {
            return Err(VocabError::Full);
        }
        let id = self.id_to_token.len() as TokenId;
        self.token_to_id.insert(token.clone(), id);
        self.id_to_token.push(token);
        Ok(id)
    }

    pub fn id(&self, token: &str) -> Option<TokenId> {
        self.token_to_id.get(token).copied()
    }

    pub fn token(&self, id: TokenId) -> Result<&str, VocabError> {
        self.id_to_token
            .get(id as usize)
            .map(String::as_str)
            .ok_or(VocabError::MissingToken)
    }

    pub fn unk_id(&self) -> TokenId {
        SpecialToken::Unk.id()
    }
}
