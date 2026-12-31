//! Run the embedded declarations through the Windows compiler and the real GPU.
//! The two malformed copies never reach a rendering pipeline.
use std::ffi::{CString, c_char};

pub fn verify(source: &str) -> bool {
    unsafe extern "C" {
        fn shore_check_packets(
            good: *const c_char,
            swapped: *const c_char,
            longer: *const c_char,
        ) -> i32;
    }
    let probe = concat!(
        include_str!(concat!(env!("OUT_DIR"), "/probe.hlsl")),
        include_str!("../../../native/windows/check_layout.hlsl"),
    );
    let full = format!("{source}\n{probe}");
    let swapped = full.replacen(
        "float4 eyeTime;\n    float4 rightAspect;",
        "float4 rightAspect;\n    float4 eyeTime;",
        1,
    );
    let longer = full.replacen("poses[AquaShorePoses];", "poses[AquaShorePoses+1];", 1);
    let [good, swapped, longer] = [full, swapped, longer].map(|s| CString::new(s).unwrap());
    // SAFETY: all three sources stay live until the synchronous readbacks finish.
    unsafe { shore_check_packets(good.as_ptr(), swapped.as_ptr(), longer.as_ptr()) == 0 }
}
