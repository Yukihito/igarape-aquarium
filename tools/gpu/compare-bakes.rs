// Compare the input of two light bakes, never the rendered result.
// rustc -O --edition 2024 tools/gpu/compare-bakes.rs -o target/compare-bakes
use std::{env, fs};

fn key(data: &[u8], sprigs: &[u8]) -> u64 {
    let hash = data[16..]
        .iter()
        .chain(sprigs)
        .fold(0xcbf29ce484222325u64, |h, &b| {
            (h ^ b as u64).wrapping_mul(0x100000001b3)
        });
    assert_eq!(
        hash.to_le_bytes(),
        data[8..16],
        "invalid export or changed sprig atlas"
    );
    hash
}

fn main() {
    let [_, src, dst]: [String; 3] = env::args()
        .collect::<Vec<_>>()
        .try_into()
        .expect("reference.bin candidate.bin");
    let a = fs::read(src).unwrap();
    let b = fs::read(dst).unwrap();
    assert_eq!(a.len(), b.len());
    let area = match &a[..8] {
        b"ASROAD01" => "street",
        b"ASFLAT01" => "estate",
        b"ASBANK02" => "bank",
        _ => panic!("unknown format"),
    };
    assert_eq!(a[..8], b[..8]);
    let sprigs = if area == "estate" {
        vec![]
    } else {
        fs::read("assets/asase_sprigs.png").unwrap()
    };
    let reference = key(&a, &sprigs);
    let candidate = key(&b, &sprigs);
    let bake = fs::read(format!("assets/light/{area}.bounce")).unwrap();
    assert_eq!(
        bake[..16],
        a[..16],
        "reference does not match the bundled bake"
    );
    let mut offset = 37;
    for _ in 0..a[36] {
        offset += 2 + usize::from(a[offset + 1]);
    }
    assert_eq!(
        a[16..offset],
        b[16..offset],
        "dimensions, sun or material table changed"
    );
    const RECORD: usize = 2 + 3 * 10 * 4;
    assert_eq!((a.len() - offset) % RECORD, 0);
    let mut changed = 0;
    let mut max = [0f32; 10];
    for (i, (x, y)) in a[offset..]
        .chunks_exact(RECORD)
        .zip(b[offset..].chunks_exact(RECORD))
        .enumerate()
    {
        if x == y {
            continue;
        }
        changed += 1;
        assert_eq!(x[..2], y[..2], "material or receiver flag, triangle {i}");
        for (j, (p, q)) in x[2..]
            .chunks_exact(4)
            .zip(y[2..].chunks_exact(4))
            .enumerate()
        {
            if p == q {
                continue;
            }
            let lane = j % 10;
            // Metres, then tint (exact), leaf UV, and lightmap UV (exact).
            let limit = match lane {
                0..=2 if area == "estate" => 0.000032,
                0..=2 => 0.000002,
                6..=7 => 0.0000005,
                _ => panic!("tint or lightmap changed, triangle {i} lane {lane}"),
            };
            let delta = (f32::from_le_bytes(p.try_into().unwrap())
                - f32::from_le_bytes(q.try_into().unwrap()))
            .abs();
            assert!(delta <= limit, "triangle {i} lane {lane} delta {delta}");
            max[lane] = max[lane].max(delta);
        }
    }
    println!(
        "{area} {reference:016x} {candidate:016x} changed {changed} of {}, max {max:?}",
        (a.len() - offset) / RECORD
    );
}
