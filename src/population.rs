//! Stocking plan. Append profiles to keep the existing observation numbers.
//! Seeds belong to individuals (or a tetra school), not to their array positions.
use crate::math::V;

pub struct School {
    pub count: usize,
    pub appearance_seed: u64,
    pub behaviour_seed: u64,
}

pub const CARDINAL: School = School {
    count: 26,
    appearance_seed: 82943,
    behaviour_seed: 83419,
};
pub const RUMMY: School = School {
    count: 18,
    // State of the original shared generator after the first 26 fish.
    appearance_seed: 0x38c8_0fd3_a9a8_993b,
    behaviour_seed: 319731,
};

#[derive(Clone, Copy)]
pub struct AngelProfile {
    pub start: V,
    pub yaw: f32,
    pub scale: f32,
    pub phase: f32,
    pub seed: u64,
    pub initial_cruise: f32,
    pub pace: f32,
    pub cruise_seconds: f32,
    pub wood_preference: f32,
    pub linger_seconds: f32,
}

impl AngelProfile {
    pub const fn new(start: V, seed: u64) -> Self {
        Self {
            start,
            seed,
            yaw: 0.,
            scale: 0.8,
            phase: (seed % 360) as f32 * std::f32::consts::PI / 180.,
            initial_cruise: 0.5,
            pace: 0.32,
            cruise_seconds: 8.,
            wood_preference: 0.5,
            linger_seconds: 6.,
        }
    }
}

pub const ANGELS: &[AngelProfile] = &[
    // Often interrupts a glide to inspect leaves.
    AngelProfile {
        scale: 1.02,
        phase: -0.57,
        yaw: 0.08,
        initial_cruise: 0.48,
        cruise_seconds: 6.,
        wood_preference: 0.19,
        linger_seconds: 4.6,
        ..AngelProfile::new(V(-1.35, 2.05, 1.90), 43591)
    },
    // Settles by wood and waits before venturing out again.
    AngelProfile {
        phase: 1.24,
        yaw: -0.15,
        initial_cruise: 0.25,
        pace: 0.24,
        cruise_seconds: 7.,
        wood_preference: 0.92,
        linger_seconds: 12.5,
        ..AngelProfile::new(V(-2.1, 1.85, 1.15), 72853)
    },
    // Spends more time crossing the channel between short visits.
    AngelProfile {
        scale: 0.69,
        phase: 3.65,
        yaw: 3.05,
        initial_cruise: 0.80,
        pace: 0.40,
        cruise_seconds: 16.,
        wood_preference: 0.48,
        linger_seconds: 2.8,
        ..AngelProfile::new(V(2.65, 2.45, 2.05), 18397)
    },
];

#[derive(Clone, Copy)]
pub struct ShrimpProfile {
    pub x: f32,
    pub z: f32,
    pub scale: f32,
    pub phase: f32,
    pub pattern: u32,
    pub dash_bias: f32,
}

impl ShrimpProfile {
    pub const fn new(x: f32, z: f32, pattern: u32) -> Self {
        Self {
            x,
            z,
            pattern,
            scale: 0.52,
            phase: (pattern % 7) as f32 * 0.8,
            dash_bias: 0.5,
        }
    }
}

pub const SHRIMP: &[ShrimpProfile] = &[
    ShrimpProfile {
        scale: 0.65,
        phase: 0.,
        dash_bias: 0.81,
        ..ShrimpProfile::new(0.54, 0.40, 0)
    },
    ShrimpProfile {
        scale: 0.50,
        phase: 2.5,
        dash_bias: 0.21,
        ..ShrimpProfile::new(1.48, -0.36, 1)
    },
    ShrimpProfile {
        scale: 0.56,
        phase: 4.1,
        dash_bias: 0.64,
        ..ShrimpProfile::new(-0.48, -1.12, 2)
    },
    ShrimpProfile {
        scale: 0.45,
        phase: 1.6,
        dash_bias: 0.34,
        ..ShrimpProfile::new(0.68, -2.16, 3)
    },
];

// The current species selectors, shoaling and shrimp camera require residents.
// Mesh skin indices reserve negative values for stationary scenery.
const _: () = {
    assert!(CARDINAL.count > 0 && RUMMY.count > 0, "empty tetra school");
    assert!(
        !ANGELS.is_empty() && !SHRIMP.is_empty(),
        "empty angel or shrimp group"
    );
    let mut i = 0;
    while i < ANGELS.len() {
        let a = ANGELS[i];
        assert!(
            a.scale > 0.
                && a.scale.is_finite()
                && a.pace > 0.
                && a.pace.is_finite()
                && a.cruise_seconds > 0.
                && a.cruise_seconds.is_finite()
                && a.linger_seconds > 0.
                && a.linger_seconds.is_finite()
                && a.initial_cruise > 0.
                && a.initial_cruise <= 1.
                && a.wood_preference >= 0.
                && a.wood_preference <= 1.
                && a.yaw.is_finite()
                && a.phase.is_finite()
                && a.start.0.is_finite()
                && a.start.1.is_finite()
                && a.start.2.is_finite(),
            "invalid angelfish profile"
        );
        i += 1;
    }
    i = 0;
    while i < SHRIMP.len() {
        let s = SHRIMP[i];
        assert!(
            s.scale > 0.
                && s.scale.is_finite()
                && s.phase.is_finite()
                && s.x.is_finite()
                && s.z.is_finite()
                && s.dash_bias >= 0.
                && s.dash_bias <= 1.,
            "invalid shrimp profile"
        );
        i += 1;
    }
    let slots = CARDINAL.count + RUMMY.count + ANGELS.len() + SHRIMP.len() + crate::food::SLOTS;
    assert!(
        slots <= i16::MAX as usize + 1,
        "too many pose indices for the mesh"
    );
};
