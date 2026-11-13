use crate::TokenId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpecialToken {
    Pad,
    Unk,
    Bos,
    Eos,
    Path,
    Cmd,
}

impl SpecialToken {
    pub const ALL: [SpecialToken; 6] = [
        Self::Pad,
        Self::Unk,
        Self::Bos,
        Self::Eos,
        Self::Path,
        Self::Cmd,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pad => "<pad>",
            Self::Unk => "<unk>",
            Self::Bos => "<bos>",
            Self::Eos => "<eos>",
            Self::Path => "<path>",
            Self::Cmd => "<cmd>",
        }
    }

    pub fn id(self) -> TokenId {
        self as TokenId
    }
}
