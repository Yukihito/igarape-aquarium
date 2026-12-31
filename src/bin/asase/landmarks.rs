//! Sample the mounted specimen before projection, using the renderer's own deformation.
use super::*;
use igarape::scene::Material as Mat;
use std::fmt::Write;

unsafe extern "C" {
    fn specimen_landmarks(
        source: *const c_char,
        model: *const abi::ModelDraw,
        points: *const Vertex,
        count: usize,
        out: *mut f32,
        floats: usize,
    ) -> bool;
}

const CASES: [(&str, f32); 3] = [("straight", 59.90), ("turn", 4.95), ("feeding", 26.75)];
// Targets in the rest mesh (metres). Pick actual indexed vertices, not
// interpolated positions, so the binding and the vertex normal are tested too.
const POINTS: [(&str, Mat, V); 7] = [
    ("head", Mat::DorsalPlate, V(0.145, 0.04, 0.)),
    ("lobe_neg", Mat::LobeBlade, V(0., 0., -0.10)),
    ("lobe_pos", Mat::LobeBlade, V(0., 0., 0.10)),
    ("fan_neg", Mat::TailBlade, V(-0.25, 0., -0.06)),
    ("fan_pos", Mat::TailBlade, V(-0.25, 0., 0.06)),
    ("hook_neg", Mat::Appendage, V(0.19, -0.035, -0.008)),
    ("hook_pos", Mat::Appendage, V(0.19, -0.035, 0.008)),
];
pub(super) fn deform(draw: &abi::ModelDraw, points: &[Vertex]) -> Result<Vec<[f32; 6]>, String> {
    let shader = CString::new(format!(
        "{SHADER}\n{}",
        include_str!("../../../assets/specimen_landmarks.metal")
    ))
    .unwrap();
    let mut values = vec![[f32::NAN; 6]; points.len()];
    // SAFETY: synchronous call, matching C layouts, output has six floats per vertex.
    if !unsafe {
        specimen_landmarks(
            shader.as_ptr(),
            draw,
            points.as_ptr(),
            points.len(),
            values.as_mut_ptr().cast(),
            values.len() * 6,
        )
    } {
        return Err("Metal specimen readback failed".into());
    }
    Ok(values)
}

fn sample() -> Result<String, String> {
    let mut viewer = Viewer {
        mesh: igarape::scene::specimen()?.mesh,
        ..Default::default()
    };
    let mesh = &viewer.mesh;
    let mut points = Vec::new();
    let mut ids = Vec::new();
    for (name, material, target) in POINTS {
        let (id, v) = mesh
            .indices
            .iter()
            .map(|&i| (i, mesh.vertices[i as usize]))
            .filter(|(_, v)| {
                v.animal == 0.
                    && v.material == material.raw()
                    && (material != Mat::Appendage || v.uv[0] == 13.)
            })
            .min_by(|(_, a), (_, b)| (a.p - target).len().total_cmp(&(b.p - target).len()))
            .ok_or_else(|| format!("missing specimen vertex for {name}"))?;
        ids.push(id);
        points.push(v);
    }
    let mut csv = String::from("case,seconds,point,vertex,x,y,z,nx,ny,nz\n");
    for (case, time) in CASES {
        viewer.time = Some(time);
        let draw = transfer::model(viewer.frame(0., 1.6), &viewer.poses);
        let root = viewer.poses.swimmers[0];
        let prey = viewer.poses.pikaia[0];
        let matches = match case {
            "straight" => {
                root.steering.now.abs() < 0.05
                    && root.steering.ahead.abs() < 0.05
                    && root.speed > 0.1
                    && prey.is_none()
            }
            "turn" => root.steering.now.abs() > 0.7 && prey.is_none(),
            "feeding" => prey
                .and_then(|p| p.feeding)
                .is_some_and(|f| f > 0. && f < 1.),
            _ => false,
        };
        if !matches {
            return Err(format!("unexpected behaviour at {case}/{time} s"));
        }
        let values = deform(&draw, &points)?;
        for (((name, _, _), id), row) in POINTS.into_iter().zip(&ids).zip(values) {
            if !row.iter().all(|x| x.is_finite())
                || (V(row[3], row[4], row[5]).len() - 1.).abs() > 0.0001
            {
                return Err(format!("invalid surface at {case}/{name}: {row:?}"));
            }
            write!(csv, "{case},{time:.2},{name},{id}").unwrap();
            for x in row {
                write!(csv, ",{x:.9}").unwrap();
            }
            csv.push('\n');
        }
    }
    Ok(csv)
}

const BASELINE: &str = include_str!("../../../scenes/specimen-landmarks.csv");

fn compare(actual: &str) -> Result<(), String> {
    let rows = 1 + CASES.len() * POINTS.len();
    if actual.lines().count() != rows || BASELINE.lines().count() != rows {
        return Err(format!("expected {rows} CSV lines including header"));
    }
    for (i, (a, b)) in actual.lines().zip(BASELINE.lines()).enumerate() {
        if i == 0 && a == b {
            continue;
        }
        let a: Vec<_> = a.split(',').collect();
        let b: Vec<_> = b.split(',').collect();
        if i == 0 || a.len() != 10 || b.len() != 10 || a[..4] != b[..4] {
            return Err(format!(
                "landmark identity mismatch at line {}: {a:?} vs {b:?}",
                i + 1
            ));
        }
        for (k, axis) in ["x", "y", "z", "nx", "ny", "nz"].into_iter().enumerate() {
            let parse = |v: &str| v.parse::<f32>().unwrap_or(f32::NAN);
            let delta = (parse(a[k + 4]) - parse(b[k + 4])).abs();
            let limit = if k < 3 { 0.000020 } else { 0.0005 };
            if !delta.is_finite() || delta > limit {
                return Err(format!(
                    "{} / {} {axis}: got {}, expected {} (tolerance {limit})",
                    a[0],
                    a[2],
                    a[k + 4],
                    b[k + 4]
                ));
            }
        }
    }
    Ok(())
}

pub(super) fn run(check: bool) -> ExitCode {
    let result = sample().and_then(|csv| {
        if check {
            compare(&csv)?;
            println!(
                "{} specimen positions and normals match",
                CASES.len() * POINTS.len()
            );
        } else {
            print!("{csv}");
        }
        Ok(())
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn check_identity_position_normal_and_missing_rows() {
        compare(BASELINE).unwrap();
        assert!(compare(BASELINE.lines().next().unwrap()).is_err());
        let row = BASELINE.lines().nth(1).unwrap();
        for (field, bad) in [(3, "999999"), (4, "0.7"), (7, "0.2"), (9, "NaN")] {
            let mut cols: Vec<_> = row.split(',').collect();
            cols[field] = bad;
            assert!(compare(&BASELINE.replacen(row, &cols.join(","), 1)).is_err());
        }
    }
}
