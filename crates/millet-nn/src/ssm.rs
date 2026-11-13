use millet_tensor::{TernaryMat, TensorError};

#[derive(Debug, Clone)]
pub struct SsmCell {
    pub a: Vec<f32>,
    pub out_proj: TernaryMat,
}

#[derive(Debug, Clone)]
pub struct SsmState {
    pub h: Vec<f32>,
}

impl SsmCell {
    pub fn new(d_model: usize, a: impl Into<Vec<f32>>, out_proj: TernaryMat) -> Self {
        let a = a.into();
        debug_assert_eq!(a.len(), d_model);
        debug_assert_eq!(out_proj.rows(), d_model);
        debug_assert_eq!(out_proj.cols(), d_model);
        Self { a, out_proj }
    }

    pub fn new_state(&self) -> SsmState {
        SsmState {
            h: vec![0.0; self.a.len()],
        }
    }

    pub fn step(&self, x: &[f32], state: &mut SsmState) -> Result<Vec<f32>, TensorError> {
        if x.len() != self.a.len() || state.h.len() != self.a.len() {
            return Err(TensorError::ShapeMismatch);
        }
        for i in 0..self.a.len() {
            // Diagonal SSM: h <- a*h + x  (O(d) time, O(d) state)
            state.h[i] = self.a[i] * state.h[i] + x[i];
        }
        let mut y = vec![0.0; self.a.len()];
        self.out_proj.gemv(&state.h, &mut y)?;
        for i in 0..y.len() {
            y[i] += x[i];
        }
        Ok(y)
    }
}
