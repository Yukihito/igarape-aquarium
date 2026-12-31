//! The same recipe writes candidate sidecars and checks embedded data.
//! No filesystem, external tool or original export is needed during playback.
use super::{Area, HEADER, camera, cube_pixels, pixels};
use std::{
    fmt::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Product {
    Map(Area),
    Swimmers,
    Surface,
}
use Product::*;

pub(super) const SURFACE: &[u8] = include_bytes!("../../../../assets/light/surface.relief");
const _: () = assert!(
    SURFACE.len() == 512 * 512 * 3 * 4,
    "missing surface relief, run git lfs pull"
);

// Same lightweight identity check as the geometry export. It detects stale
// artifacts, not malicious changes. File transfer uses SHA-256 separately.
fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |key, &b| {
        (key ^ b as u64).wrapping_mul(0x100000001b3)
    })
}

static SPRIGS: std::sync::LazyLock<u64> =
    std::sync::LazyLock::new(|| fingerprint(include_bytes!("../../../../assets/asase_sprigs.png")));

impl Product {
    pub(super) fn area(self) -> Option<Area> {
        match self {
            Map(area) => Some(area),
            Swimmers => Some(Area::Street),
            Surface => None,
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Map(Area::Bank) => "bank",
            Map(Area::Street) => "street",
            Map(Area::Estate) => "estate",
            Swimmers => "swimmers",
            Surface => "surface",
        }
    }

    pub(super) fn command(self) -> &'static str {
        match self {
            Map(Area::Bank) => "tools/gpu/test-optix.sh --bank",
            Map(Area::Street) => "tools/gpu/test-optix.sh --light street",
            Map(Area::Estate) => "tools/gpu/test-optix.sh --light estate",
            Swimmers => "tools/gpu/test-optix.sh --probes",
            Surface => "tools/gpu/bake-surface.sh",
        }
    }

    fn saved(self) -> &'static str {
        match self {
            Map(Area::Bank) => include_str!("../../../../assets/light/bank.bounce.meta"),
            Map(Area::Street) => include_str!("../../../../assets/light/street.bounce.meta"),
            Map(Area::Estate) => include_str!("../../../../assets/light/estate.bounce.meta"),
            Swimmers => include_str!("../../../../assets/light/swimmers.bounce.meta"),
            Surface => include_str!("../../../../assets/light/surface.relief.meta"),
        }
    }

    fn settings(self, input: &str) -> impl Iterator<Item = &str> {
        let unused = if self == Swimmers {
            "map_samples="
        } else {
            "probe_samples="
        };
        input.lines().filter(move |line| !line.starts_with(unused))
    }

    fn describe(self, bytes: &[u8], key: Option<u64>) -> Result<String, String> {
        let mut text = format!("asase-bake=1\nproduct={}\n", self.name());
        let mut source = |name: &str, content: &str| {
            writeln!(
                text,
                "source.{name}={:016x}",
                fingerprint(content.replace("\r\n", "\n").as_bytes())
            )
            .unwrap();
        };
        if self == Surface {
            if bytes.len() != SURFACE.len() || key.is_some() {
                return Err("expected three 512x512 RGBA8 layers".into());
            }
            source("relief.rs", include_str!("../../../../tools/gpu/relief.rs"));
            text.push_str(concat!(
                "geometry=none\ngenerator=Rust seed 507; periodic 3x3 supersampling\n",
                "format=raw RGBA8; tangent normal XY, occlusion, height\n",
                "dimensions=512x512x3\ncoordinates=x,y,layer; pavement,moss,cuticle\n"
            ));
        } else {
            let key = key.ok_or("missing geometry")?;
            source(
                "optix_job.py",
                include_str!("../../../../tools/gpu/optix_job.py"),
            );
            source("bank.py", include_str!("../../../../tools/gpu/bank.py"));
            if self == Swimmers {
                source("probes.py", include_str!("../../../../tools/gpu/probes.py"));
            }
            if self != Map(Area::Estate) {
                writeln!(text, "asase_sprigs.png={:016x}", *SPRIGS).unwrap();
            }
            writeln!(text, "geometry={key:016x}").unwrap();
            let sun = camera::sun();
            writeln!(text, "sun={},{},{}", sun.0, sun.1, sun.2).unwrap();
            text.push_str("generator=Blender 5.2.6 LTS Cycles OptiX; diffuse indirect\n");
            for line in self.settings(include_str!("../../../../tools/gpu/light.settings")) {
                writeln!(text, "{line}").unwrap();
            }
            match self {
                Map(area) => {
                    pixels(bytes, key, area)?;
                    let (w, h) = area.size();
                    writeln!(
                        text,
                        "format={} LE {HEADER}B; sqrt RGB8, coverage A8\ndimensions={w}x{h}",
                        std::str::from_utf8(area.magic()).unwrap()
                    )
                    .unwrap();
                    text.push_str("coordinates=world metres Y up; bottom row first; margin 2px\n");
                    if area != Area::Estate {
                        let ground = if area == Area::Bank {
                            super::ground
                        } else {
                            super::charts::ground
                        };
                        // Sample the actual affine transform at the origin and unit axes.
                        let uv =
                            [(0., 0.), (1., 0.), (0., 1.)].map(|(x, z)| ground(super::V(x, 0., z)));
                        writeln!(text, "ground_px_at_xz_00_10_01={uv:?}").unwrap();
                    }
                    let charts = match area {
                        Area::Bank => "ground; split kerb triangles",
                        Area::Street => "ground; bark,kerb",
                        Area::Estate => "building,window,railing",
                    };
                    writeln!(text, "charts={charts}\natlas_row={}", area.row()).unwrap();
                }
                Swimmers => {
                    cube_pixels(bytes, key)?;
                    text.push_str(concat!(
                        "format=ASCUBE01 LE 28B; sqrt RGB8, A=255\ndimensions=71x105x4x6\n",
                        "coordinates=x,z,depth,face; origin (-4.375,0,-7)m; ",
                        "step (0.125,-0.1,0.125)m; floor +0.012m; +X,-X,+Y,-Y,+Z,-Z\n"
                    ));
                }
                Surface => unreachable!(),
            }
        }
        writeln!(
            text,
            "bytes={}\nfile.fnv1a64={:016x}",
            bytes.len(),
            fingerprint(bytes)
        )
        .unwrap();
        Ok(text)
    }

    pub(super) fn check(self, bytes: &[u8], key: Option<u64>) -> Result<(), String> {
        let current = self.describe(bytes, key)?;
        compare(self.saved(), &current)
    }

    pub(super) fn record(self, file: &Path, key: Option<u64>) -> Result<(), String> {
        use std::io::Write;
        let data = std::fs::read(file).map_err(|e| e.to_string())?;
        let meta = self.describe(&data, key)?;
        let dest = sidecar(file);
        std::fs::File::create_new(&dest)
            .and_then(|mut f| f.write_all(meta.as_bytes()))
            .map_err(|e| format!("{dest:?}: {e}"))?;
        println!("{}", dest.display());
        Ok(())
    }
}

pub(super) fn sidecar(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(".meta");
    name.into()
}

// An explicit trial must never accept a bundled geometry alias. Older bank
// studies predate sidecars. Keep their exact header and geometry checks.
pub(super) fn trial(file: &Path, bytes: &[u8], key: u64) -> Result<Vec<u8>, String> {
    let data = pixels(bytes, key, Area::Bank)?;
    let path = sidecar(file);
    match std::fs::read_to_string(&path) {
        Ok(saved) => compare(&saved, &Map(Area::Bank).describe(bytes, Some(key))?)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("asase: legacy bank trial without .meta; checking geometry and format only");
        }
        Err(e) => return Err(format!("{}: {e}", path.display())),
    }
    Ok(data.to_vec())
}

fn compare(saved: &str, current: &str) -> Result<(), String> {
    let mut actual = saved.lines();
    for field in current.lines() {
        if actual.next() != Some(field) {
            return Err(format!(
                "stale or missing {} in bake record",
                field.split('=').next().unwrap()
            ));
        }
    }
    if actual.next().is_some() {
        return Err("extra bake fields".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{CUBES, MAPS};
    use super::*;

    #[test]
    fn same_size_corruption_is_local_to_one_product() {
        let street = Map(Area::Street);
        let bytes = MAPS[1].1;
        let key = Some(u64::from_le_bytes(bytes[8..16].try_into().unwrap()));
        let mut damaged = bytes.to_vec();
        damaged[HEADER + 100] ^= 1;
        assert!(
            street
                .check(&damaged, key)
                .unwrap_err()
                .contains("file.fnv1a64")
        );
        Swimmers.check(CUBES, key).unwrap();
        let mut surface = SURFACE.to_vec();
        surface[10] ^= 1;
        assert!(
            Surface
                .check(&surface, None)
                .unwrap_err()
                .contains("file.fnv1a64")
        );
        assert!(Surface.check(&surface[..100], None).is_err());
    }

    #[test]
    fn change_in_street_geometry_invalidates_both_consumers() {
        let bytes = MAPS[1].1;
        let changed = Some(u64::from_le_bytes(bytes[8..16].try_into().unwrap()) ^ 1);
        assert!(Map(Area::Street).check(bytes, changed).is_err());
        assert!(Swimmers.check(CUBES, changed).is_err());
        assert!(Map(Area::Estate).check(bytes, changed).is_err());
    }

    #[test]
    fn source_format_and_coordinates_are_part_of_the_contract() {
        let saved = Swimmers.saved();
        for key in [
            "product",
            "geometry",
            "source.bank.py",
            "source.probes.py",
            "seed",
            "format",
            "coordinates",
            "dimensions",
        ] {
            let changed = saved.replace(&format!("{key}="), &format!("{key}=changed"));
            assert!(compare(saved, &changed).unwrap_err().contains(key));
        }
        assert!(compare("", saved).is_err());
        assert!(compare(&format!("{saved}seed=0\n"), saved).is_err());
        compare(&saved.replace('\n', "\r\n"), saved).unwrap();
    }

    #[test]
    fn only_relevant_sampling_settings_are_tracked() {
        let settings = "seed=1\nmap_samples=2\nprobe_samples=3";
        assert_eq!(
            Swimmers.settings(settings).collect::<Vec<_>>(),
            ["seed=1", "probe_samples=3"]
        );
        assert_eq!(
            Map(Area::Street).settings(settings).collect::<Vec<_>>(),
            ["seed=1", "map_samples=2"]
        );
        assert!(!Map(Area::Estate).saved().contains("asase_sprigs.png"));
        assert!(!Surface.saved().contains("bank.py"));
    }
}
