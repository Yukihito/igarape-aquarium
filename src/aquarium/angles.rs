//! Keep the tank's heading and contact calculations on one rounding path.
//! On macOS, optimized Rust can fuse sin and cos, even when written as
//! separate calls. In debug, even f32::sin_cos can call them separately.
//! One bit of drift can change who gets the next feeding lane (#102).
#[cfg(target_os = "macos")]
pub(crate) fn sin_cos(angle: f32) -> (f32, f32) {
    unsafe extern "C" {
        fn aqua_sin_cos(angle: f32, sine: *mut f32, cosine: *mut f32);
    }
    let (mut s, mut c) = (0., 0.);
    // SAFETY: two distinct writable floats, borrowed only for this call.
    unsafe { aqua_sin_cos(angle, &mut s, &mut c) };
    (s, c)
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn sin_cos(angle: f32) -> (f32, f32) {
    angle.sin_cos()
}

pub(crate) fn shortest(angle: f32) -> f32 {
    let (s, c) = sin_cos(angle);
    s.atan2(c)
}
