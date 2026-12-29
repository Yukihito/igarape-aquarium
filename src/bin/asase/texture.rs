// Check each image in the binary that embeds it. A package-wide check in
// build.rs would also block the aquarium when Git LFS is unavailable.
macro_rules! png {
    ($file:literal) => {{
        const DATA: &[u8] = include_bytes!(concat!("../../../assets/", $file));
        const _: () = assert!(
            matches!(DATA, [0x89, b'P', b'N', b'G', 13, 10, 26, 10, ..]),
            concat!(
                env!("CARGO_BIN_NAME"),
                ": expected PNG at assets/",
                $file,
                ". Install Git LFS and run `git lfs pull` before building."
            )
        );
        igarape::abi::Png {
            data: DATA.as_ptr(),
            len: DATA.len(),
        }
    }};
}
pub(super) use png;
