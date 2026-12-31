// One wire vocabulary for Cocoa, the shore viewer and the input recorder.
// build.rs emits the named Objective-C constants from this same list.
macro_rules! actions {
    ($($name:ident = $id:literal $(, $word:literal, $arity:literal)?;)+) => {
        #[repr(u32)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Action { $($name = $id,)+ }

        impl Action {
            #[allow(dead_code)] // Used by the build script.
            pub const ALL: &[Self] = &[$(Self::$name,)+];

            pub fn decode(id: u32) -> Option<Self> {
                match id { $($id => Some(Self::$name),)+ _ => None }
            }

            pub fn command(word: &str) -> Option<(Self, usize)> {
                match word { $($($word => Some((Self::$name, $arity)),)?)+ _ => None }
            }
        }
    };
}

actions! {
    Reset = 0;
    Swimmer = 1, "swimmer", 0;
    Crawler = 2, "crawler", 0;
    Overview = 3;
    Street = 4;
    Pause = 5, "pause", 0;
    Previous = 6, "previous", 0;
    Next = 7, "next", 0;
    Look = 8, "look", 2;
    Zoom = 9, "zoom", 1;
    Pan = 10, "pan", 2;
    Keys = 11, "keys", 1;
    Tap = 12, "tap", 2;
    Walk = 13, "walk", 0;
    Crouch = 14, "crouch", 0;
    ClearControls = 15, "release", 0;
    Stick = 16, "stick", 2;
    Aim = 17, "aim", 2;
    Triggers = 18, "triggers", 2;
    CalibratedAim = 19;
    Pole = 20;
    Bend = 21;
    Verge = 22;
    Cutting = 23;
    Sunbeams = 24;
    Sunrise = 25;
    Grain = 26, "grain", 0;
    Spill = 27, "spill", 0;
    Adaptation = 28, "adaptation", 0;
    FocusDrift = 29, "focus-drift", 0;
    DepthOfField = 30, "dof", 0;
    Bounce = 31, "bounce", 0;
    Probes = 32, "probes", 0;
    Micro = 33, "micro", 0;
}
