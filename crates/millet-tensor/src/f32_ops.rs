use crate::simd;
use crate::{TensorError, TensorF32};

pub fn scale_f32(x: &mut [f32], alpha: f32) {
    simd::scale(x, alpha);
}

pub fn dot_f32(a: &[f32], b: &[f32]) -> Result<f32, TensorError> {
    if a.len() != b.len() {
        return Err(TensorError::ShapeMismatch);
    }
    Ok(simd::dot(a, b))
}

pub fn gemv_f32(a: &TensorF32, x: &[f32], y: &mut [f32]) -> Result<(), TensorError> {
    let m = a.rows();
    let n = a.cols();
    if x.len() != n || y.len() != m {
        return Err(TensorError::ShapeMismatch);
    }
    let data = a.as_slice();
    for i in 0..m {
        let row = &data[i * n..(i + 1) * n];
        y[i] = simd::dot(row, x);
    }
    Ok(())
}

pub fn gemm_f32(a: &TensorF32, b: &TensorF32, c: &mut TensorF32) -> Result<(), TensorError> {
    let (m, k) = (a.rows(), a.cols());
    if b.rows() != k || c.rows() != m || c.cols() != b.cols() {
        return Err(TensorError::ShapeMismatch);
    }
    let n = b.cols();
    let a_data = a.as_slice();
    let b_data = b.as_slice();
    let c_data = c.as_mut_slice();

    for i in 0..m {
        for j in 0..n {
            let mut acc = 0.0_f32;
            for p in 0..k {
                acc += a_data[i * k + p] * b_data[p * n + j];
            }
            c_data[i * n + j] = acc;
        }
    }
    Ok(())
}
