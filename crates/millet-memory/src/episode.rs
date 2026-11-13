use crate::quant::QuantVec;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feedback {
    None = 0,
    Positive = 1,
    Negative = 2,
}

impl Feedback {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Positive,
            2 => Self::Negative,
            _ => Self::None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Episode {
    pub id: u64,
    pub command: String,
    pub exit_code: i32,
    pub feedback: Feedback,
    pub embedding: QuantVec,
}
