use millet_tensor::dot_f32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuantError {
    Empty,
    DimMismatch,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QuantVec {
    pub scale: f32,
    pub data: Vec<i8>,
}

pub fn quantize_f32(values: &[f32], dim: usize) -> Result<QuantVec, QuantError> {
    if values.is_empty() || values.len() != dim {
        return Err(if values.is_empty() {
            QuantError::Empty
        } else {
            QuantError::DimMismatch
        });
    }
    let max_abs = values.iter().map(|v| v.abs()).fold(0.0_f32, f32::max);
    let scale = if max_abs == 0.0 {
        1.0
    } else {
        max_abs / 127.0
    };
    let data = values
        .iter()
        .map(|v| {
            let q = (v / scale).round();
            q.clamp(-127.0, 127.0) as i8
        })
        .collect();
    Ok(QuantVec { scale, data })
}

impl QuantVec {
    pub fn dim(&self) -> usize {
        self.data.len()
    }

    pub fn dequantize(&self) -> Vec<f32> {
        self.data.iter().map(|&q| q as f32 * self.scale).collect()
    }

    pub fn dot(&self, other: &QuantVec) -> Result<f32, QuantError> {
        if self.data.len() != other.data.len() {
            return Err(QuantError::DimMismatch);
        }
        let a = self.dequantize();
        let b = other.dequantize();
        dot_f32(&a, &b).map_err(|_| QuantError::DimMismatch)
    }
}
