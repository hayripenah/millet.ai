#![forbid(unsafe_code)]

mod agent;
mod audit;
mod fetch;
mod learn;
mod plan;
mod policy;
mod slm;
#[cfg(test)]
mod tests;

pub use agent::{Agent, Conclusion, Execution, Mode, Thinking};
pub use audit::{AuditEntry, AuditLog, RollbackReport, Snapshot};
pub use fetch::{FetchError, FetchResponse};
pub use learn::{embed_text, Learned};
pub use millet_memory::{Feedback, MemoryDb, MemoryError};
pub use millet_nn::{MicroSsmLm, ModelConfig, ModelError};
pub use millet_sandbox::{Isolation, Limits, Output, ReadOnlyCommand, SandboxError};
pub use millet_tokenizer::{train_bpe, PersistError, Tokenizer};
pub use plan::{Access, ApprovalToken, Origin, Plan, Step};
pub use policy::{Domain, NetworkPolicy};
