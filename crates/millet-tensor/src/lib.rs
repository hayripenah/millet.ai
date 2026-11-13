#![deny(unsafe_op_in_unsafe_fn)]

mod f32_ops;
mod shape;
mod simd;
mod ternary;

pub use f32_ops::{dot_f32, gemm_f32, gemv_f32, scale_f32};
pub use shape::{Shape, TensorError};
pub use ternary::{TernaryMat, TernaryValue};

#[derive(Debug, Clone, PartialEq)]
pub struct TensorF32 {
    shape: Shape,
    data: Vec<f32>,
}

impl TensorF32 {
    pub fn zeros(shape: Shape) -> Self {
        let n = shape.numel();
        Self {
            shape,
            data: vec![0.0; n],
        }
    }

    pub fn from_vec(shape: Shape, data: Vec<f32>) -> Result<Self, TensorError> {
        if data.len() != shape.numel() {
            return Err(TensorError::ShapeMismatch);
        }
        Ok(Self { shape, data })
    }

    pub fn shape(&self) -> &Shape {
        &self.shape
    }

    pub fn as_slice(&self) -> &[f32] {
        &self.data
    }

    pub fn as_mut_slice(&mut self) -> &mut [f32] {
        &mut self.data
    }

    pub fn rows(&self) -> usize {
        self.shape.rows()
    }

    pub fn cols(&self) -> usize {
        self.shape.cols()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gemm_matches_naive() {
        let a = TensorF32::from_vec(Shape::matrix(2, 3), vec![1., 2., 3., 4., 5., 6.]).unwrap();
        let b = TensorF32::from_vec(Shape::matrix(3, 2), vec![7., 8., 9., 10., 11., 12.]).unwrap();
        let mut c = TensorF32::zeros(Shape::matrix(2, 2));
        gemm_f32(&a, &b, &mut c).unwrap();
        assert_eq!(c.as_slice(), &[58., 64., 139., 154.]);
    }

    #[test]
    fn ternary_gemv_roundtrip() {
        let w = TernaryMat::from_values(
            2,
            3,
            &[
                TernaryValue::Pos,
                TernaryValue::Zero,
                TernaryValue::Neg,
                TernaryValue::Neg,
                TernaryValue::Pos,
                TernaryValue::Zero,
            ],
        )
        .unwrap();
        let x = [1.0_f32, 2.0, 3.0];
        let mut y = [0.0_f32; 2];
        w.gemv(&x, &mut y).unwrap();
        assert_eq!(y, [-2.0, 1.0]);
    }
}
