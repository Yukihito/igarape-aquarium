//! Offline transfer of one mounted Anomalocaris. Never serialize Rust/Metal ABI padding.
use super::*;
use igarape::scene::Material;
use std::{
    collections::BTreeMap,
    fs,
    io::{BufWriter, Write},
    path::Path,
};

pub(super) fn write(viewer: &mut Viewer, dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let draw = transfer::model(viewer.frame(0., 1.6), &viewer.poses);
    let f = &draw.frame;
    let mesh = &viewer.mesh;
    let mut points = Vec::new();
    let mut ids = Vec::new();
    let mut remap = vec![usize::MAX; mesh.vertices.len()];
    for &id in &mesh.indices {
        let i = id as usize;
        let v = mesh.vertices[i];
        if remap[i] == usize::MAX
            && (v.animal == 0. || (f.forward[3] != 0. && v.material == Material::Pikaia.raw()))
        {
            remap[i] = points.len();
            ids.push(id);
            points.push(v);
        }
    }
    let posed = landmarks::deform(&draw, &points)?;
    fs::create_dir(dir)?;
    let mut out = BufWriter::new(fs::File::create(dir.join("mesh.bin"))?);
    // <I17f: original index, mounted position and normal, rest position and
    // normal, pigment tint, material coordinates (see materialUV).
    for ((id, v), row) in ids.iter().zip(&points).zip(&posed) {
        let u = if v.material == Material::Appendage.raw() {
            v.motion
        } else {
            v.uv[0]
        };
        out.write_all(&id.to_le_bytes())?;
        for &x in row.iter().chain(&[
            v.p.0, v.p.1, v.p.2, v.n.0, v.n.1, v.n.2, v.tint.0, v.tint.1, v.tint.2, u, v.uv[1],
        ]) {
            if !x.is_finite() {
                return Err(format!("invalid vertex {id}").into());
            }
            out.write_all(&x.to_le_bytes())?;
        }
    }
    let mut materials = BTreeMap::new();
    let mut faces = 0;
    // <4I: three compact indices then material ID. Hidden prey and pinched
    // poles have zero area. Metal draws both sides, Cycles needs winding.
    for tri in mesh.indices.chunks_exact(3) {
        let [a, mut b, mut c] = [tri[0], tri[1], tri[2]].map(|i| remap[i as usize]);
        if a == usize::MAX && b == a && c == a {
            continue;
        }
        if [a, b, c].contains(&usize::MAX)
            || points[a].material != points[b].material
            || points[a].material != points[c].material
        {
            return Err("mixed specimen triangle".into());
        }
        let [p, q, r] = [a, b, c].map(|i| V(posed[i][0], posed[i][1], posed[i][2]));
        let cross = (q - p).cross(r - p);
        if cross.dot(cross) <= 1.0e-30 {
            continue;
        }
        let [n, m, l] = [a, b, c].map(|i| V(posed[i][3], posed[i][4], posed[i][5]));
        if cross.dot(n + m + l) < 0. {
            std::mem::swap(&mut b, &mut c);
        }
        let mat = Material::decode(points[a].material).ok_or("unknown material")?;
        materials.insert(mat as u32, mat);
        for i in [a as u32, b as u32, c as u32, mat as u32] {
            out.write_all(&i.to_le_bytes())?;
        }
        faces += 1;
    }
    out.flush()?;
    let names = materials
        .iter()
        .map(|(id, mat)| format!(r#""{id}":"{mat:?}""#))
        .collect::<Vec<_>>()
        .join(",");
    fs::write(
        dir.join("scene.json"),
        format!(
            r#"{{
  "version":1,"vertices":{},"faces":{faces},"materials":{{{names}}},
  "size":[1600,1000],"center_time":{:?},"right_width":{:?},"up_height":{:?},
  "toward_animated":{:?},"light":{:?},"ivory":{}
}}
"#,
            points.len(),
            f.eye_time,
            f.right_aspect,
            f.up_tan,
            f.forward,
            &f.light[..3],
            viewer.ivory
        ),
    )?;
    Ok(())
}
