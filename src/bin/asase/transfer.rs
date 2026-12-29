//! Synchronous Rust → native outputs shared by the two Metal hosts.
use igarape::{abi, life};

/// # Safety
/// Non-null, aligned pointers must refer to a live, exclusively borrowed
/// simulation and a disjoint writable allocation of the advertised capacity.
/// No Rust reference may escape the callback. Any returned slice pointer
/// must be consumed by the host before re-entering this simulation.
pub(super) unsafe fn write<S, T>(
    state: *mut S,
    out: *mut T,
    capacity_bytes: usize,
    make: impl FnOnce(&mut S) -> Option<T>,
) -> bool {
    if state.is_null()
        || !state.is_aligned()
        || out.is_null()
        || !out.is_aligned()
        || capacity_bytes != size_of::<T>()
    {
        return false;
    }
    // Validate before make: frame generation advances the simulation.
    let Some(value) = make(unsafe { &mut *state }) else {
        return false;
    };
    unsafe { out.write(value) };
    true
}

pub(super) fn model(frame: abi::Frame, poses: &life::Poses) -> abi::ModelDraw {
    let mut palette = [abi::Pose::default(); abi::SHORE_POSES];
    for (slot, pose) in palette.iter_mut().zip(poses.palette()) {
        *slot = *pose;
    }
    abi::ModelDraw {
        frame,
        poses: palette,
        feet: poses.feet,
        plates: poses.plates,
    }
}

#[cfg(test)]
pub(super) fn rejects_invalid_output<T>(mut call: impl FnMut(*mut T, usize) -> bool) {
    let bytes = size_of::<T>();
    let mut storage = vec![u128::MAX; bytes.div_ceil(16) + 1];
    let dest = storage.as_mut_ptr().cast::<T>();
    assert!(dest.is_aligned());
    for (ptr, n) in [
        (std::ptr::null_mut(), bytes),
        (dest.wrapping_byte_add(1), bytes),
        (dest, bytes - 1),
        (dest, bytes + 1),
    ] {
        assert!(!call(ptr, n));
        assert!(storage.iter().all(|&v| v == u128::MAX));
    }
}
