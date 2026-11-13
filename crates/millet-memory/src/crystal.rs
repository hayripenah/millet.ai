use crate::quant::QuantVec;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepTemplate {
    pub command: String,
}

#[derive(Debug, Clone)]
pub struct SkillCrystal {
    pub id: u64,
    pub name: String,
    pub steps: Vec<StepTemplate>,
    pub success_count: u32,
    pub embedding: QuantVec,
}
