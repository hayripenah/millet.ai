#[cfg(target_arch = "aarch64")]
use core::arch::aarch64::*;

pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    debug_assert_eq!(a.len(), b.len());
    let n = a.len();
    let mut i = 0;
    let mut acc = unsafe { vdupq_n_f32(0.0) };
    while i + 4 <= n {
        unsafe {
            let va = vld1q_f32(a.as_ptr().add(i));
            let vb = vld1q_f32(b.as_ptr().add(i));
            acc = vfmaq_f32(acc, va, vb);
        }
        i += 4;
    }
    let mut sum = unsafe { vaddvq_f32(acc) };
    while i < n {
        sum += a[i] * b[i];
        i += 1;
    }
    sum
}

pub fn scale(x: &mut [f32], alpha: f32) {
    let n = x.len();
    let mut i = 0;
    let va = unsafe { vdupq_n_f32(alpha) };
    while i + 4 <= n {
        unsafe {
            let vx = vld1q_f32(x.as_ptr().add(i));
            let vy = vmulq_f32(vx, va);
            vst1q_f32(x.as_mut_ptr().add(i), vy);
        }
        i += 4;
    }
    while i < n {
        x[i] *= alpha;
        i += 1;
    }
}
