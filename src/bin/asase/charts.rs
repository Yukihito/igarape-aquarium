//! The ground has a single-valued height. Give cylindrical wood and each
//! planar wall a separate padded chart, using the original grid parameters.
use super::{Mesh, V, Vertex};
use igarape::scene::Material as Mat;

pub const SIZE: usize = 1024;
pub const GROUND: usize = 608;
const GAP: usize = 3;
struct Chart {
    start: usize,
    cols: usize,
    rows: usize,
    w: usize,
    h: usize,
}

fn dims(v: &[Vertex], cols: usize, rows: usize, density: f32) -> (usize, usize) {
    let length = |step: usize, count: usize| {
        let mut d = 0.;
        for i in 0..count {
            d += (v[(i + 1) * step].p - v[i * step].p).len();
        }
        (d * density).ceil().clamp(2., 180.) as usize
    };
    (length(1usize, cols), length(cols + 1, rows))
}

fn layout(vertices: &mut [Vertex], charts: &mut [Chart], left: usize) -> Result<(), String> {
    charts.sort_by_key(|c| std::cmp::Reverse(c.h));
    let (mut x, mut y, mut line) = (left, 0, 0);
    for c in charts {
        if x + c.w + 2 * GAP > SIZE {
            x = left;
            y += line;
            line = 0;
        }
        if y + c.h + 2 * GAP > SIZE {
            return Err(format!("lightmap full at y={y}, left={left}"));
        }
        for j in 0..=c.rows {
            for i in 0..=c.cols {
                let v = &mut vertices[c.start + j * (c.cols + 1) + i];
                if v.jaw_gill != [0.; 2] {
                    return Err("occupied lighting channel".into());
                }
                v.jaw_gill = [
                    (x + GAP) as f32 + (i * c.w) as f32 / c.cols as f32,
                    (y + GAP) as f32 + (j * c.h) as f32 / c.rows as f32,
                ];
            }
        }
        line = line.max(c.h + 2 * GAP);
        x += c.w + 2 * GAP;
    }
    Ok(())
}

// Mesh::grid emits independent rectangular patches in row-major order.
// Check the topology before reusing it, including after mesh edits.
fn grid(indices: &[u32]) -> Result<(usize, usize), String> {
    let base = indices[0];
    let stride = indices[2]
        .checked_sub(base)
        .filter(|&s| s >= 2)
        .ok_or("bad chart stride")?;
    let cols = (stride - 1) as usize;
    let mut cells = 0;
    for quad in indices.chunks_exact(6) {
        let i = base + (cells + cells / cols) as u32;
        if quad[0] != i {
            break;
        }
        if quad != [i, i + 1, i + stride, i + 1, i + stride + 1, i + stride] {
            return Err("bad chart quad".into());
        }
        cells += 1;
    }
    if cells == 0 || cells % cols != 0 {
        return Err("partial lighting grid".into());
    }
    Ok((cols, cells / cols))
}

pub fn assign(m: &mut Mesh, end: usize, estate: bool) -> Result<(), String> {
    let mut charts = Vec::new();
    let mut offset = 0;
    while offset < end {
        let rest = &m.indices[offset..end];
        let start = rest[0] as usize;
        let v = &m.vertices[start];
        let kind = Mat::decode(v.material).ok_or("unknown material")?;
        // The fractured kerb uses a per-triangle chart in the bank study.
        let target = if estate {
            matches!(kind, Mat::Building | Mat::Window | Mat::Railing)
        } else {
            kind == Mat::Bark || (kind == Mat::Curb && !(v.p.0 > 0. && (v.p.2 + 5.5).abs() < 2.))
        };
        if !target {
            offset += 3;
            continue;
        }
        let (cols, rows) = grid(rest).map_err(|e| format!("{e} at {start} {kind:?}"))?;
        offset += 6 * cols * rows;
        let patch = &m.vertices[start..start + (cols + 1) * (rows + 1)];
        let centre = (v.p + patch.last().unwrap().p) * 0.5;
        let far = centre.len() > 117.;
        let density = if estate {
            if far { 0.42 } else { 2.65 }
        } else if kind == Mat::Bark {
            28.
        } else {
            18.
        };
        let (w, h) = dims(patch, cols, rows, density);
        if estate {
            if far && w.min(h) <= 2 {
                continue;
            }
        } else if centre.0.abs() > 12. || centre.2.abs() > 20. {
            continue;
        }
        charts.push(Chart {
            start,
            cols,
            rows,
            w,
            h,
        });
    }
    if charts.is_empty() {
        return Err("no lighting grids".into());
    }
    layout(
        &mut m.vertices,
        &mut charts,
        if estate { 0 } else { GROUND },
    )
}

pub fn ground(p: V) -> [f32; 2] {
    [304. + p.0 * 24., 512. + p.2 * 24.]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separate_grids_and_invalid_topology() {
        let mut mesh = Mesh::default();
        let skin = igarape::mesh::Skin::new(Mat::Bark as u8, V::UP);
        for _ in 0..2 {
            mesh.patch(3, 2, |x, y| skin.v(V(x, y, 0.), V::UP, x, y, 0.));
        }
        assert_eq!(grid(&mesh.indices).unwrap(), (3, 2));
        let end = mesh.indices.len();
        assign(&mut mesh, end, false).unwrap();
        let uv = |i: usize| mesh.vertices[i].jaw_gill;
        assert!(uv(0)[0] >= GROUND as f32 + 3.);
        assert!(uv(11)[0] + 5. < uv(12)[0]);
        assert!(uv(0)[1] < uv(11)[1]);
        assert!(grid(&mesh.indices[..12]).is_err());
    }
}
