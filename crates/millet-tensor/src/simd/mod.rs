#[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
mod avx2;
#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
mod neon;
mod scalar;

pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    #[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
    {
        return avx2::dot(a, b);
    }
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    {
        return neon::dot(a, b);
    }
    #[cfg(not(any(
        all(target_arch = "x86_64", target_feature = "avx2"),
        all(target_arch = "aarch64", target_feature = "neon")
    )))]
    {
        scalar::dot(a, b)
    }
}

pub fn scale(x: &mut [f32], alpha: f32) {
    #[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
    {
        return avx2::scale(x, alpha);
    }
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    {
        return neon::scale(x, alpha);
    }
    #[cfg(not(any(
        all(target_arch = "x86_64", target_feature = "avx2"),
        all(target_arch = "aarch64", target_feature = "neon")
    )))]
    {
        scalar::scale(x, alpha);
    }
}
