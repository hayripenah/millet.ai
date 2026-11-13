#[cfg(target_arch = "x86_64")]
use core::arch::x86_64::*;

pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    debug_assert_eq!(a.len(), b.len());
    let n = a.len();
    let mut i = 0;
    // SAFETY: AVX2 gated by cfg(target_feature = "avx2"); pointers are from slices.
    let mut acc = unsafe { _mm256_setzero_ps() };
    while i + 8 <= n {
        unsafe {
            let va = _mm256_loadu_ps(a.as_ptr().add(i));
            let vb = _mm256_loadu_ps(b.as_ptr().add(i));
            acc = _mm256_add_ps(acc, _mm256_mul_ps(va, vb));
        }
        i += 8;
    }
    let mut sum = horizontal_sum(acc);
    while i < n {
        sum += a[i] * b[i];
        i += 1;
    }
    sum
}

pub fn scale(x: &mut [f32], alpha: f32) {
    let n = x.len();
    let mut i = 0;
    let va = unsafe { _mm256_set1_ps(alpha) };
    while i + 8 <= n {
        unsafe {
            let vx = _mm256_loadu_ps(x.as_ptr().add(i));
            let vy = _mm256_mul_ps(vx, va);
            _mm256_storeu_ps(x.as_mut_ptr().add(i), vy);
        }
        i += 8;
    }
    while i < n {
        x[i] *= alpha;
        i += 1;
    }
}

fn horizontal_sum(v: __m256) -> f32 {
    unsafe {
        let hi = _mm256_extractf128_ps(v, 1);
        let lo = _mm256_castps256_ps128(v);
        let sum = _mm_add_ps(lo, hi);
        let shuf = _mm_movehdup_ps(sum);
        let sums = _mm_add_ps(sum, shuf);
        let shuf2 = _mm_movehl_ps(sums, sums);
        let result = _mm_add_ss(sums, shuf2);
        _mm_cvtss_f32(result)
    }
}
