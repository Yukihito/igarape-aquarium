//! Offline indirect diffuse transport. Keep the original bank bake compatible.
mod record;
use super::{Mesh, V, camera, charts};
use igarape::scene::Material as Mat;
use record::Product::{self, Map, Surface, Swimmers};
use std::{fs, io::Write, path::Path};

pub const WIDTH: usize = 768;
pub const HEIGHT: usize = 640;
const HEADER: usize = 28;
const MAGIC: &[u8; 8] = b"ASBANK02";
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Area {
    Bank,
    Street,
    Estate,
}
impl Area {
    fn magic(self) -> &'static [u8; 8] {
        match self {
            Self::Bank => MAGIC,
            Self::Street => b"ASROAD01",
            Self::Estate => b"ASFLAT01",
        }
    }
    fn row(self) -> usize {
        match self {
            Self::Bank => 0,
            Self::Street => HEIGHT,
            Self::Estate => HEIGHT + charts::SIZE,
        }
    }

    fn size(self) -> (usize, usize) {
        if self == Self::Bank {
            (WIDTH, HEIGHT)
        } else {
            (charts::SIZE, charts::SIZE)
        }
    }
}

const CELL: usize = 16;
const LEFT: usize = 320;
const COLS: usize = (WIDTH - LEFT) / CELL;

// Ground shares a 1 cm x/z grid across the asphalt/soil seam. Each chipped
// triangle has its own padded chart, including vertical and overhanging sides.
fn chart(i: usize) -> Result<[[f32; 2]; 3], String> {
    if i >= COLS * (HEIGHT / CELL) {
        return Err("bank atlas full".into());
    }
    let x = (LEFT + i % COLS * CELL) as f32;
    let y = (i / COLS * CELL) as f32;
    Ok([
        [x + 3., y + 3.],
        [x + CELL as f32 - 3., y + 3.],
        [x + 3., y + CELL as f32 - 3.],
    ])
}

fn ground(p: V) -> [f32; 2] {
    [(p.0 - 3.) * 100. + 10., (p.2 + 8.5) * 100. + 20.]
}

// Only used to invalidate stale maps. Check in small batches at startup
// without materialising the entire offline mesh a second time.
fn geometry(
    m: &mut Mesh,
    end: usize,
    area: Area,
    mut export: Option<&mut Vec<u8>>,
) -> Result<u64, String> {
    let mut key = 0xcbf29ce484222325u64;
    let mut append = |bytes: &[u8]| {
        if let Some(out) = export.as_mut() {
            out.extend_from_slice(bytes);
        }
        for &b in bytes {
            key = (key ^ b as u64).wrapping_mul(0x100000001b3);
        }
    };
    use Mat::*;
    let mut data = Vec::new();
    if area != Area::Bank {
        charts::assign(m, end, area == Area::Estate)?;
    }
    let (w, h) = area.size();
    for x in [w as u32, h as u32] {
        data.extend(x.to_le_bytes());
    }
    let sun = camera::sun();
    for x in [sun.0, sun.1, sun.2] {
        data.extend(x.to_le_bytes());
    }
    // Pass names with the mesh. Numeric shader IDs are private to the Rust scene.
    let kinds: &[Mat] = match area {
        Area::Bank => &[
            Pavement, Soil, Curb, Butterbur, Sprig, Grit, Stone, Litter, ShootLeaf,
        ],
        Area::Street => &[
            Pavement, Soil, Curb, Butterbur, Sprig, Stone, Litter, ShootLeaf, Bark, CrownLeaf,
            CutWood, Pole, Manhole, Twig,
        ],
        Area::Estate => &[Building, Window, Railing, Laundry],
    };
    data.push(kinds.len() as u8);
    for &kind in kinds {
        let name = format!("{kind:?}");
        data.extend([kind as u8, name.len() as u8]);
        data.extend(name.as_bytes());
    }
    let mut chips = 0;
    for tri in m.indices[..end].chunks_exact(3) {
        if data.len() >= 65536 {
            append(&data);
            data.clear();
        }
        let ids = [tri[0], tri[1], tri[2]].map(|i| i as usize);
        let mut vs = ids.map(|i| m.vertices[i]);
        let at = (vs[0].p + vs[1].p + vs[2].p) * (1. / 3.);
        match area {
            Area::Bank if !(2.0..6.9).contains(&at.0) || (at.2 + 5.5).abs() > 4. || at.1 > 1.5 => {
                continue;
            }
            Area::Street if at.0.abs() > 16. || at.2.abs() > 24. => continue,
            _ => {}
        }
        let Some(mat) = Mat::decode(vs[0].material).filter(|mat| kinds.contains(mat)) else {
            continue;
        };
        // Cycles sees only the original roadside page. Keep the export in
        // that page's coordinates and reject any future overlap with the canopy.
        if mat == Sprig {
            for v in &mut vs {
                if v.uv[1] >= 0.5 {
                    return Err("distant foliage inside the street bake".into());
                }
                v.uv[1] *= 2.;
            }
        }
        let cross = (vs[1].p - vs[0].p).cross(vs[2].p - vs[0].p);
        if cross.dot(cross) < 1e-20 {
            continue;
        }
        let mut uv = [[0.; 2]; 3];
        let receive = match mat {
            Pavement | Soil if area == Area::Street => {
                uv = vs.map(|v| charts::ground(v.p));
                uv.iter()
                    .all(|&[x, y]| (3.0..=605.).contains(&x) && (3.0..=1021.).contains(&y))
            }
            Bark | Building | Window | Railing | Curb if area != Area::Bank => {
                // In a combined scene the broken kerb already has its own UVs.
                let original = mat == Curb && at.0 > 0. && (at.2 + 5.5).abs() < 2.;
                if !original {
                    uv = vs.map(|v| v.jaw_gill);
                }
                !original && uv[0][0] > 0.
            }
            _ if area != Area::Bank => false,
            Pavement | Soil if (3.0..6.0).contains(&at.0) && (at.2 + 5.5).abs() < 3. => {
                uv = vs.map(|v| ground(v.p));
                true
            }
            Curb if (at.2 + 5.5).abs() < 2. => {
                uv = chart(chips)?;
                chips += 1;
                for (i, coord) in ids.into_iter().zip(uv) {
                    let slot = &mut m.vertices[i].jaw_gill;
                    if *slot != [0.; 2] {
                        return Err("expected split kerb corners".into());
                    }
                    *slot = coord;
                }
                true
            }
            _ => false,
        };
        if cross.dot(vs[0].n + vs[1].n + vs[2].n) < 0. {
            vs.swap(1, 2);
            uv.swap(1, 2);
        }
        // Little endian: material ID, receiver flag, three corners of
        // (position, tint, leaf UV, lightmap pixel). No native padding.
        data.extend([mat as u8, u8::from(receive)]);
        for (v, [s, t]) in vs.into_iter().zip(uv) {
            for x in [
                v.p.0, v.p.1, v.p.2, v.tint.0, v.tint.1, v.tint.2, v.uv[0], v.uv[1], s, t,
            ] {
                data.extend(x.to_le_bytes());
            }
        }
    }
    if area == Area::Bank && chips == 0 {
        return Err("missing washout".into());
    }
    append(&data);
    if area != Area::Estate {
        for &b in include_bytes!("../../../assets/asase_sprigs.png") {
            key = (key ^ b as u64).wrapping_mul(0x100000001b3);
        }
    }
    Ok(key)
}

pub fn export(m: &mut Mesh, end: usize, path: &Path, area: Area) -> Result<(), String> {
    let mut data = Vec::new();
    let key = geometry(m, end, area, Some(&mut data))?;
    let mut file = fs::File::create_new(path).map_err(|e| e.to_string())?;
    file.write_all(area.magic())
        .and_then(|_| file.write_all(&key.to_le_bytes()))
        .and_then(|_| file.write_all(&data))
        .map_err(|e| e.to_string())
}

fn pixels(bytes: &[u8], key: u64, area: Area) -> Result<&[u8], String> {
    let (w, h) = area.size();
    if bytes.len() != HEADER + w * h * 4
        || &bytes[..8] != area.magic()
        || bytes[8..16] != key.to_le_bytes()
        || bytes[16..20] != (w as u32).to_le_bytes()
        || bytes[20..24] != (h as u32).to_le_bytes()
        || &bytes[24..28] != b"RGBA"
    {
        return Err(format!(
            "invalid or stale {area:?} lightmap (see docs/shore-light.md)"
        ));
    }
    Ok(&bytes[HEADER..])
}

// Exact aliases for the bundled bakes only. tools/gpu/compare-bakes.rs checked
// every exported triangle against the arm64 macOS release bake input. The
// material, receiver flag, tint and lightmap coordinates must match bitwise.
// Keep exports and user-specified files on their own original keys.
const WINDOWS_STREET: u64 = 0x54077bc7d5232890;

fn bundled_key(area: Area, geometry: u64) -> u64 {
    match (area, geometry) {
        // arm64 macOS debug and x64 Windows release respectively
        (Area::Bank, 0x619703b4d33e1c03 | 0xb68d845ef57f8070) => 0xe89ad7cb3e46a0da,
        // arm64 macOS debug
        (Area::Estate, 0x108ed13af71bae3d) => 0x4d33c55987365686,
        // arm64 macOS debug and x64 Windows release respectively
        (Area::Street, 0xf05979ff6ad2e9e7 | WINDOWS_STREET) => 0x303f9cb895dca100,
        _ => geometry,
    }
}

const MAPS: [(Area, &[u8]); 3] = [
    (
        Area::Bank,
        include_bytes!("../../../assets/light/bank.bounce"),
    ),
    (
        Area::Street,
        include_bytes!("../../../assets/light/street.bounce"),
    ),
    (
        Area::Estate,
        include_bytes!("../../../assets/light/estate.bounce"),
    ),
];

fn cube_pixels(bytes: &[u8], key: u64) -> Result<&[u8], String> {
    let dims = [71u32, 105, 4];
    if bytes.len() != HEADER + 71 * 105 * 4 * 6 * 4
        || &bytes[..8] != b"ASCUBE01"
        || bytes[8..16] != key.to_le_bytes()
        || bytes[16..HEADER]
            .chunks_exact(4)
            .zip(dims)
            .any(|(b, d)| b != d.to_le_bytes())
    {
        return Err(
            "invalid or stale swimmer probes, rerun tools/gpu/test-optix.sh --probes".into(),
        );
    }
    Ok(&bytes[HEADER..])
}

const CUBES: &[u8] = include_bytes!("../../../assets/light/swimmers.bounce");

// Evaluate street geometry only once. A bad street input invalidates both
// outputs, but damage to either output must not suppress its sibling.
fn products(
    m: &mut Mesh,
    end: usize,
    verbose: bool,
    mut visit: impl FnMut(Product, Result<&'static [u8], String>),
) {
    for (area, file) in MAPS {
        let geometry = geometry(m, end, area, None);
        let validate = |product: Product, file: &'static [u8]| {
            let actual = *geometry.as_ref().map_err(Clone::clone)?;
            let key = bundled_key(area, actual);
            if verbose {
                println!(
                    "{} geometry={actual:016x} reference={key:016x}",
                    product.name()
                );
            }
            product.check(file, Some(key))?;
            Ok(&file[HEADER..])
        };
        visit(Map(area), validate(Map(area), file));
        if area == Area::Street {
            visit(Swimmers, validate(Swimmers, CUBES));
        }
    }
}

fn issue(product: Product, reason: &str) {
    eprintln!(
        "asase: skipping {}: {reason}; regenerate with {}",
        product.name(),
        product.command()
    );
}

// Merge on the CPU so the shader needs just one texture binding. Keep
// unused rows transparent even when a whole region was rejected.
pub fn bundled(m: &mut Mesh, end: usize) -> (Option<Vec<u8>>, &'static [u8]) {
    let mut probes: &[u8] = &[];
    const STRIDE: usize = charts::SIZE * 4;
    let mut atlas = vec![0; STRIDE * (HEIGHT + charts::SIZE * 2)];
    let mut loaded = false;
    products(m, end, false, |product, result| match result {
        Ok(bytes) => {
            if let Map(area) = product {
                let (w, _) = area.size();
                for (row, src) in atlas[area.row() * STRIDE..]
                    .chunks_exact_mut(STRIDE)
                    .zip(bytes.chunks_exact(w * 4))
                {
                    row[..src.len()].copy_from_slice(src);
                }
                loaded = true;
            } else {
                probes = bytes;
            }
        }
        Err(reason) => issue(product, &reason),
    });
    (loaded.then_some(atlas), probes)
}

pub fn surface() -> &'static [u8] {
    if let Err(reason) = Surface.check(record::SURFACE, None) {
        issue(Surface, &reason);
        return &[];
    }
    record::SURFACE
}

pub fn check_all() -> Result<(), String> {
    let (mut scene, _) = igarape::scene::shore()?;
    let mut bad = 0;
    let mut report = |product: Product, result: Result<(), String>| match result {
        Ok(()) => println!("{} OK", product.name()),
        Err(reason) => {
            issue(product, &reason);
            bad += 1;
        }
    };
    products(
        &mut scene.mesh,
        scene.ranges.animals_start,
        true,
        |product, result| report(product, result.map(|_| ())),
    );
    report(Surface, Surface.check(record::SURFACE, None));
    if bad > 0 {
        return Err(format!("{bad} incompatible bake(s)"));
    }
    Ok(())
}

// Only freshly exported, exact inputs can produce a new record. The aliases
// for the bundled assets never apply to a candidate.
pub fn record(name: &str, file: &Path) -> Result<(), String> {
    let product = [
        Map(Area::Bank),
        Map(Area::Street),
        Map(Area::Estate),
        Swimmers,
        Surface,
    ]
    .into_iter()
    .find(|p| p.name() == name)
    .ok_or("unknown bake")?;
    let key = if let Some(area) = product.area() {
        let (mut scene, _) = igarape::scene::shore()?;
        Some(geometry(
            &mut scene.mesh,
            scene.ranges.animals_start,
            area,
            None,
        )?)
    } else {
        None
    };
    product.record(file, key)
}

pub fn load(
    m: &mut Mesh,
    end: usize,
    path: &Path,
    archive: Option<&Path>,
) -> Result<Vec<u8>, String> {
    let key = geometry(m, end, Area::Bank, None)?;
    let file = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let data = record::trial(path, &file, key)?;
    if let Some(dir) = archive {
        fs::write(dir.join("trial.bank"), &file).map_err(|e| e.to_string())?;
        let meta = record::sidecar(path);
        if meta.try_exists().map_err(|e| e.to_string())? {
            fs::copy(meta, dir.join("trial.bank.meta")).map_err(|e| e.to_string())?;
        }
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn committed_bakes_match_current_scene() {
        check_all().unwrap();
        let key = u64::from_le_bytes(CUBES[8..16].try_into().unwrap());
        let rgba = cube_pixels(CUBES, key).unwrap();
        assert!(rgba.chunks_exact(4).all(|c| c[3] == 255));
        assert!(cube_pixels(CUBES, key ^ 1).is_err());
        assert!(cube_pixels(&CUBES[..HEADER], key).is_err());
    }
    #[test]
    fn validated_geometry_is_specific_to_the_bake_and_region() {
        let windows = WINDOWS_STREET;
        let key = bundled_key(Area::Street, windows);
        let (_, street) = MAPS[1];
        assert!(pixels(street, key, Area::Street).is_ok());
        assert!(cube_pixels(CUBES, key).is_ok());
        assert_eq!(bundled_key(Area::Bank, windows), windows);
        assert!(pixels(street, bundled_key(Area::Street, windows ^ 1), Area::Street).is_err());
        assert!(pixels(street, windows, Area::Street).is_err());
    }
    #[test]
    fn disjoint_charts_with_padding() {
        assert_eq!(ground(V(3., 0., -8.5)), [10., 20.]);
        assert_eq!(ground(V(6., 0., -2.5)), [310., 620.]);
        let count = COLS * (HEIGHT / CELL);
        for i in 0..count {
            for [x, y] in chart(i).unwrap() {
                assert!(x >= LEFT as f32 + 3. && x <= WIDTH as f32 - 3.);
                assert!(y >= 3. && y <= HEIGHT as f32 - 3.);
            }
        }
        assert!(chart(count).is_err());
    }
    #[test]
    fn reject_truncated_or_stale_bakes() {
        let mut b = MAGIC.to_vec();
        b.extend(32u64.to_le_bytes());
        b.extend((WIDTH as u32).to_le_bytes());
        b.extend((HEIGHT as u32).to_le_bytes());
        b.extend(b"RGBA");
        b.resize(HEADER + WIDTH * HEIGHT * 4, 0);
        assert!(pixels(&b, 32, Area::Bank).is_ok());
        assert!(pixels(&b, 33, Area::Bank).is_err());
        assert!(pixels(&b[1..], 32, Area::Bank).is_err());
        assert!(pixels(&[], 32, Area::Bank).is_err());
    }
}
