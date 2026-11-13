use crate::special::SpecialToken;
use crate::TokenId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompressPolicy {
    DropOldest,
    DropMiddle,
}

#[derive(Debug, Clone)]
pub struct ContextCompressor {
    window: usize,
    policy: CompressPolicy,
}

impl ContextCompressor {
    pub fn new(window: usize, policy: CompressPolicy) -> Self {
        Self {
            window: window.max(2),
            policy,
        }
    }

    pub fn window(&self) -> usize {
        self.window
    }

    pub fn compress(&self, ids: &[TokenId]) -> Vec<TokenId> {
        if ids.len() <= self.window {
            return ids.to_vec();
        }

        let bos = SpecialToken::Bos.id();
        let eos = SpecialToken::Eos.id();
        let mut body: Vec<TokenId> = ids
            .iter()
            .copied()
            .filter(|&id| id != bos && id != eos && id != SpecialToken::Pad.id())
            .collect();

        let keep = self.window.saturating_sub(2);
        match self.policy {
            CompressPolicy::DropOldest => {
                if body.len() > keep {
                    body = body[body.len() - keep..].to_vec();
                }
            }
            CompressPolicy::DropMiddle => {
                if body.len() > keep {
                    let head = keep / 2;
                    let tail = keep - head;
                    let mut next = Vec::with_capacity(keep);
                    next.extend_from_slice(&body[..head]);
                    next.extend_from_slice(&body[body.len() - tail..]);
                    body = next;
                }
            }
        }

        let mut out = Vec::with_capacity(body.len() + 2);
        out.push(bos);
        out.extend(body);
        out.push(eos);
        out
    }
}
