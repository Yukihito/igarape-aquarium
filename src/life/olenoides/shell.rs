use super::{Mesh, Skin, V, bell, ease, part, thorax};
use crate::scene::Material as Mat;
use std::f32::consts::PI;

// Each shield has a rolled perimeter, a return on the underside and a
// shallow concavity over the legs. Positions agree exactly on all four edges.
fn plate(m: &mut Mesh, skin: Skin, cols: usize, rows: usize, shape: impl Fn(f32, f32) -> (V, f32)) {
    plate_with_openings(
        m,
        skin,
        cols,
        rows,
        |u, v, ventral| {
            let surface = shape(u, v);
            if ventral {
                underside(u, v, surface)
            } else {
                surface
            }
        },
        |_, _| false,
    );
}

fn underside(u: f32, v: f32, (mut p, value): (V, f32)) -> (V, f32) {
    let inset = ease(u.min(1. - u) * 35.) * ease(v.min(1. - v) * 14.);
    p.1 -= inset * (0.66 + 0.68 * (p.1 - 6.3).max(0.));
    (p, value * (0.85 - 0.21 * inset))
}

fn plate_with_openings(
    m: &mut Mesh,
    skin: Skin,
    cols: usize,
    rows: usize,
    point: impl Fn(f32, f32, bool) -> (V, f32),
    opening: impl Fn(usize, usize) -> bool,
) {
    for ventral in [false, true] {
        // Keep the same boundary samples on both faces.
        m.grid_where(
            cols,
            rows,
            |i, j| {
                let (u, v) = (i as f32 / cols as f32, j as f32 / rows as f32);
                let d = 0.45 / cols as f32;
                let e = 0.45 / rows as f32;
                let (p, tone) = point(u, v, ventral);
                let a = point((u + d).min(1.), v, ventral).0 - point((u - d).max(0.), v, ventral).0;
                let b = point(u, (v + e).min(1.), ventral).0 - point(u, (v - e).max(0.), ventral).0;
                let mut n = a.unit().cross(b.unit()).unit();
                if (n.1 < 0.) != ventral {
                    n = -n;
                }
                if n.len() < 0.1 {
                    n = V::UP;
                }
                // Project the local grid spacing across the free edges.
                // The v=0 edge mates with the thorax and has no rim band.
                let area = a.cross(b).len();
                let side = u.min(1. - u) * area / (2. * d * b.len().max(1e-6));
                let end = (1. - v) * area / (2. * e * a.len().max(1e-6));
                let mut vert = skin.v(p * 0.001, n, super::plate_u(side.min(end)), v, 0.);
                vert.tint = skin.tint * tone;
                vert
            },
            |i, j| ventral || !opening(i, j),
        );
    }
}

// The glabella is nearly parallel-sided with short oblique lateral furrows.
// A palpebral ridge runs off each anterior shoulder towards a crescent eye.
fn shield(u: f32, v: f32) -> (V, f32) {
    let a = 2. * u - 1.;
    let w = a.abs();
    let z = 24.1 * a;
    let r = z.abs();
    let span = (1. - w.powf(2.32)).max(0.).sqrt();
    let x = 14.15 + v * (26.4 * span + 0.46) - 13.3 * w.powi(14) * (1. - v).powi(2);
    let edge = ((1. - v) * (26.4 * span + 0.36)).min((1. - w) * 26.);
    let dome = (1. - w * w).max(0.).sqrt();
    let lobe = r - 7.28 - 0.45 * bell((x - 32.) / 4.) + 0.09 * (x - 33.).max(0.).powi(2);
    let ridge = bell((x - (33.9 - 0.58 * (r - 7.) - 0.087 * (r - 7.).powi(2))) / 0.85)
        * ease((r - 6.) / 2.)
        * ease((12.95 - r) / 2.85);
    let eye = bell((x - 26.7) / 4.7) * bell((r - 12.5) / 2.8);
    // The facial suture continues from the two ends of the palpebral rim.
    let dx = (x - 26.65).abs() - HALF_EYE;
    let seam = ease(dx / 1.2) * bell((r - 12.35 - dx * if x > 26.65 { 0.20 } else { 0.67 }) / 0.24);
    let cheek = 5.55 * dome * ease(edge / 6.).sqrt();
    let axial = ease((1.35 - lobe) / 3.1) * ease((40.5 - x) / 4.6);
    let neck = bell((x - 17.95 + 0.026 * r * r) / 0.63) * ease((10. - r) / 2.);
    let mut furrow = 0.;
    for (i, d) in [21.7, 26.2, 30.9, 35.1].into_iter().enumerate() {
        let f = (r - 7.) * (0.58 - i as f32 * 0.24);
        furrow += bell((x - d - f) / 0.59) * bell((r - 5.85) / 1.84);
    }
    let groove = bell(lobe / 0.69) * ease(edge / 4.);
    let border = bell((edge - 1.05) / 0.75);
    let trench = bell((edge - 2.32) / 0.54);
    let occipital = bell((x - 15.85) / 1.27);
    let back = bell((x - 16.5 + 0.075 * r) / 0.55) * ease((r - 7.) / 3.) * ease((23. - r) / 4.);
    let y = 5.25
        + cheek
        + axial * (3.87 + 1.63 * bell((x - 32.) / 6.) - 0.022 * r * r + 0.94 * occipital)
        + border * 0.75
        - trench * 0.50
        - 1.15 * groove
        - 1.19 * furrow
        - 1.37 * neck
        + 1.24 * ridge
        + 0.42 * eye
        - 0.31 * seam
        - 0.95 * back
        + 0.65 * occipital * bell(r / 1.28)
        - 1.88 * w.powi(12) * (1. - v);
    let value = 0.95 + 0.14 * axial + 0.13 * border + 0.105 * ridge
        - 0.22 * groove
        - 0.22 * furrow
        - 0.19 * trench
        - 0.16 * seam
        - 0.21 * back
        - 0.21 * neck;
    if v >= 0.069 || r >= 21. {
        return (V(x, y, z), value);
    }
    let seat = thorax::seam(0, r);
    let collar = (1. - ease(v / 0.069)) * ease((21. - r) / 4.);
    (
        V(
            x + (seat.x - (14.15 - 13.3 * w.powi(14))) * collar,
            y + (seat.y + 0.74 - y) * collar,
            z,
        ),
        value * (1. - 0.20 * collar),
    )
}

// The visual field replaces cells of the dorsal shield. Each section runs
// from the fixed cheek over the palpebral lobe, down the lenses and across
// the raised socle onto the free cheek. Values are in millimetres, followed
// by a tint multiplier. The vertical profile is a reconstruction.
const PROFILE: [(f32, f32, f32); 25] = [
    (8.837, 0., 1.),
    (9.42, 0.06, 1.),
    (9.95, 0.14, 1.),
    (10.49, 0.23, 1.),
    (10.98, 0.40, 0.94),
    (11.39, 0.64, 0.94),
    (11.92, 1.28, 1.),
    (12.45, 1.96, 1.05),
    (12.94, 2.22, 1.07),
    (13.33, 2.38, 1.09),
    (13.57, 2.37, 1.13),
    (13.69, 2.22, 0.52),
    (13.83, 2.06, 1.),
    (13.98, 1.82, 1.),
    (14.10, 1.53, 1.),
    (14.17, 1.24, 1.),
    (14.21, 0.99, 1.),
    (14.22, 0.83, 0.48),
    (14.36, 0.86, 0.92),
    (14.51, 0.87, 1.15),
    (14.68, 0.67, 1.01),
    (14.86, 0.14, 0.80),
    (15.31, -0.11, 0.88),
    (16.66, -0.02, 1.),
    (18.477, 0., 1.),
];
// Grid units at the lower resolution. Both meshes have whole cells at
// each material boundary, including the two narrow tips of each eye.
const HALF_EYE: f32 = 3.21;
const HALF_COLS: usize = 60;
const ROWS: usize = 72;
const LENS: std::ops::Range<usize> = 33..39;
const LENGTH: std::ops::Range<usize> = 28..52;

fn head(u: f32, v: f32, ventral: bool) -> (V, f32) {
    let a = 2. * u - 1.;
    let row = HALF_COLS as f32 * a.abs();
    let t = (ROWS as f32 * v - 40.) / 12.;
    if ventral {
        let surface = shield(u, v);
        let (mut p, tone) = underside(u, v, surface);
        // A shallow recess in the back of the head receives the first
        // half-ring. Fade back to the hollow underside ahead of its lip.
        if v < 0.14 && p.2.abs() < 19. {
            let seat = thorax::seam(0, p.2.abs());
            let contact =
                (1. - ease((p.0 - seat.x - seat.lap - 0.18) / 1.35)) * ease((19. - p.2.abs()) / 2.);
            let bottom = (seat.y + 0.30).min(surface.0.1 - 0.16);
            p.1 += contact * (bottom - p.1).max(0.);
        }
        return (p, tone);
    }
    if !(22.0..46.0).contains(&row) || t.abs() >= 2. {
        return shield(u, v);
    }
    let i = (row - 22.) as usize;
    let f = row - 22. - i as f32;
    let (r, h, c) = PROFILE[i];
    let (rr, hh, cc) = PROFILE[i + 1];
    let along = ease((2. - t.abs()) / 0.92);
    let inner = ease((row - 22.) / 11.);
    let outer = ease((46. - row) / 7.);
    // In plan view the field bows outwards. Pinch the section at both
    // ends so the two lips meet the continuation of the facial suture.
    let arch = t.clamp(-1., 1.);
    let end = arch.powi(4);
    let curve = arch * arch * (1.04 + 0.38 * arch * arch);
    let wrap = 0.83 * end;
    let width = r + (rr - r) * f;
    let rolled = width + (13.91 - width) * wrap * ease((row - 27.) / 6.) * ease((44. - row) / 5.);
    let offset = curve * inner * outer;
    let radius = rolled - offset;
    let w = a.abs() + (radius / 24.1 - a.abs()) * along;
    // Keep the upper and lower edge of a lens column at the same x.
    let span = 26.4 * (1. - w.powf(2.32)).sqrt() + 0.46;
    let x = 26.65 + HALF_EYE * t;
    let center = ease((row - 22.) / 7.) * ease((46. - row) / 6.) * along;
    let (mut p, mut tone) = shield(
        (1. + w * a.signum()) * 0.5,
        v + center * ((x - 14.15) / span - v),
    );
    let taper = (1. - 0.34 * arch * arch - 0.59 * end * end) * ease((1.36 - t.abs()) / 0.36);
    let rise = h + (hh - h) * f;
    let seat = ease((row - 24.) / 7.) * ease((44. - row) / 4.);
    p.1 += rise * taper + 0.67 * seat * (along - taper);
    tone *= 1. + (c + (cc - c) * f - 1.) * taper;
    (p, tone)
}

fn cephalon(m: &mut Mesh, skin: Skin, d: usize) {
    let start = m.vertices.len();
    let cols = 2 * HALF_COLS * d;
    let rows = ROWS * d;
    plate_with_openings(m, skin, cols, rows, head, |i, j| {
        let row = if i < cols / 2 {
            cols / 2 - 1 - i
        } else {
            i - cols / 2
        };
        LENS.contains(&(row / d)) && LENGTH.contains(&(j / d))
    });
    // Duplicate only for the change of material and facet coordinates.
    // Positions and normals on the two lips are identical to the cheek.
    let lens = part(skin.animal as usize, Mat::Eye, V(0.127, 0.104, 0.083));
    let width = LENS.len() * d;
    let length = LENGTH.len() * d;
    for left in [true, false] {
        let col = if left {
            cols / 2 - LENS.end * d
        } else {
            cols / 2 + LENS.start * d
        };
        let samples: Vec<_> = (LENGTH.start * d..=LENGTH.end * d)
            .flat_map(|j| {
                let at = start + j * (cols + 1) + col;
                m.vertices[at..=at + width].iter().map(|q| (q.p, q.n))
            })
            .collect();
        m.grid(width, length, |i, j| {
            let (p, n) = samples[j * (width + 1) + i];
            let t = 2. * j as f32 / length as f32 - 1.;
            let v = if left { width - i } else { i } as f32 / width as f32;
            // The facet rows follow the arc and narrow towards each end.
            let u = 0.5 + 0.435 * t + 0.065 * t.powi(3);
            let h = 0.5 + (v - 0.5) * (1. - 0.31 * t * t - 0.56 * t.powi(8));
            let mut eye = lens.v(p, n, u, h, 0.);
            eye.tint = eye.tint * (0.73 + 0.27 * (PI * v).sin());
            eye
        });
    }
}

// Continue the last thoracic slope, easing it towards the rounded end.
fn tail_radius(d: f32) -> f32 {
    thorax::axis_radius(1.) - d * (0.104 - 0.0007 * d)
}

// The five ribs on either side of the pygidium, from the axial tip
// outwards. Distances in mm are reconstruction choices, see docs/olenoides.md.
struct Rib {
    start: f32, // distance behind the hinge
    reach: f32, // spine length beyond the shield, projected aft
    breadth: f32,
}

const RIBS: [Rib; 5] = [
    Rib {
        start: 17.3,
        reach: 6.30,
        breadth: 1.31,
    },
    Rib {
        start: 13.2,
        reach: 8.62,
        breadth: 1.76,
    },
    Rib {
        start: 9.48,
        reach: 8.68,
        breadth: 1.99,
    },
    Rib {
        start: 5.84,
        reach: 8.10,
        breadth: 2.04,
    },
    Rib {
        start: 2.12,
        reach: 7.01,
        breadth: 1.96,
    },
];

const TAIL_COLS: usize = 16 * 2 * RIBS.len();
const TAIL_ROWS: usize = 48;

// Denser sampling towards the shoulders. Place every spine tip on a
// column in both meshes, so even the smaller mesh keeps the fine points.
fn margin(w: f32) -> (f32, f32) {
    let theta = w * (1.34 + (PI * 0.5 - 1.34) * w * w);
    let (s, c) = theta.sin_cos();
    (21.23 * s, 21.1 * c + 0.18)
}

// A bowed rib from the axial furrow into the spine. Parameterise by
// lateral + posterior travel so the curve can turn almost straight aft.
fn rib_relief(r: f32, d: f32) -> f32 {
    let mut relief = 0.;
    for (i, rib) in RIBS.iter().enumerate() {
        let d0 = rib.start;
        // The innermost pair turns around the end of the axis.
        let r0 = if i == 0 { 1.45 } else { tail_radius(d0) };
        let (r1, d1) = margin((i as f32 + 0.5) / RIBS.len() as f32);
        let (dr, dd) = (r1 - r0, d1 - d0);
        let t = ((r - r0 + d - d0) / (dr + dd)).clamp(0., 1.);
        let bow = 0.92 * dr.min(dd);
        let slope = (dr + bow * (1. - 2. * t)) / (dr + dd);
        let offset = r - r0 - dr * t - bow * t * (1. - t);
        let distance = offset / slope.hypot(1. - slope);
        let width = rib.breadth * (1. - 0.22 * t);
        let crest = bell(distance / width);
        let furrow = bell((distance - 0.23) / (0.24 * width));
        relief += (crest - 0.22 * furrow * (1. - ease(t)))
            * ease((d - d0 + 2.5) / 2.5)
            * ease((r - r0 + 1.4) / 1.4);
    }
    relief
}

fn tail(u: f32, v: f32) -> (V, f32) {
    let a = 2. * u - 1.;
    let (r, edge) = margin(a.abs());
    let sector = a.abs() * RIBS.len() as f32;
    let rib = &RIBS[(sector as usize).min(RIBS.len() - 1)];
    let side = (sector.fract() * 2. - 1.).abs();
    let power = 3.38 - 0.98 * a.abs();
    let extension = rib.reach * (1. - side).powf(power);
    let sweep = a.abs().powi(5);
    let d = v * edge + extension * v.powi(4);
    let taper = ((d - edge) / rib.reach).clamp(0., 1.);
    // Invert the outline at this depth to roll each spine down towards
    // its two edges. Fade the relief to zero at the point itself.
    let width = (1. - taper.powf(1. / power)).max(0.001);
    let roll = (side / width).min(1.).powi(2) * ease(taper / 0.22) * (1. - taper);
    // Sweep the broad bases outwards, then turn the slender tips aft.
    let offset = d - edge;
    let flare = 0.5 * (offset + offset.hypot(1.8));
    let z = a.signum() * (r + ease(r / 12.) * flare * (0.32 - 0.014 * flare));
    let run = r.hypot(d) / 21.3;
    let dome = ease((1.04 - run) / 0.68).sqrt();
    // Six axial rings, increasingly short towards the rounded terminus.
    let radius = tail_radius(d);
    let ring = (d - 2.).max(0.) * (0.267 + d * 0.006) + 0.085 * (r / radius).powi(2);
    let crest = (PI * ring.min(6.)).sin();
    let ridges = (crest * crest + 0.025).powf(0.36);
    let axis = radius + 0.22 * crest * crest * (1. - ease((d - 11.) / 6.));
    let radial = r.hypot(1.25 * (d - 15.).max(0.));
    let stem = ease((axis + 1.17 - radial) / 2.6);
    let groove = bell((radial - axis) / 0.65);
    let pleura = rib_relief(r, d) * (1. - stem);
    let rim = bell((run - 0.966) / 0.043) * (1. - sweep);
    let y = 5.71
        + 3.73 * dome
        + stem * (3.45 - 0.137 * d + 1.33 * ridges)
        + pleura * (1.31 + 0.54 * dome) * (1. - taper)
        - 0.61 * groove
        + 0.31 * rim
        - 0.54 * roll
        - 1.35 * taper
        + 0.21 * taper * taper;
    let tone = 0.79 + 0.29 * (stem * ridges + pleura) + 0.10 * stem + 0.06 * rim - 0.17 * groove;
    // The anterior edge alone slides under the last free segment.
    let seat = thorax::seam(thorax::COUNT, r);
    let join = 1. - sweep;
    let x = -13.64 - d - 6.80 * sweep + (seat.x + seat.lap + 13.64) * join * (1. - ease(v / 0.72));
    let collar = join * (1. - ease((d - seat.lap - 0.27) / 2.04));
    let y = y + (seat.y - 0.08 + 0.18 * bell((d - seat.lap) / 0.65) - y) * collar;
    (V(x, y, z), tone * (1. - 0.45 * collar))
}

pub(super) fn build(m: &mut Mesh, skin: Skin, fine: bool) {
    let d = if fine { 2 } else { 1 };
    cephalon(m, skin, d);
    thorax::build(m, skin, d);
    let start = m.vertices.len();
    plate(m, skin, TAIL_COLS * d, TAIL_ROWS * d, tail);
    super::bind(m, start, super::TAIL);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_plate_supplies_a_rim_and_an_interior_at_both_resolutions() {
        for fine in [false, true] {
            let mut mesh = Mesh::default();
            build(&mut mesh, part(3, Mat::Trilobite, V::UP), fine);
            let mut rim = [false; super::super::TAIL + 1];
            let mut interior = rim;
            for v in &mesh.vertices {
                if v.material != Mat::Trilobite.raw() || v.uv[0] <= 1. {
                    continue;
                }
                let plate = v.jaw_gill[0] as usize;
                assert!((2.0..=6.0).contains(&v.uv[0]));
                rim[plate] |= v.uv[0] == 2.;
                interior[plate] |= v.uv[0] == 6.;
            }
            assert!(rim.into_iter().all(|v| v) && interior.into_iter().all(|v| v));
        }
    }

    #[test]
    fn tail_has_five_spine_pairs_without_folded_bases() {
        for detail in [1, 2] {
            let (cols, rows) = (TAIL_COLS * detail, TAIL_ROWS * detail);
            let mut m = Mesh::default();
            plate(&mut m, part(3, Mat::Trilobite, V::UP), cols, rows, tail);
            let surface = &m.vertices[..(cols + 1) * (rows + 1)];
            let rim = &surface[rows * (cols + 1)..];
            for half in [&rim[..=cols / 2], &rim[cols / 2..]] {
                let tips = half
                    .windows(3)
                    .filter(|w| w[1].p.0 < w[0].p.0.min(w[2].p.0));
                assert_eq!(tips.count(), 5);
            }
            for (i, tri) in m.indices[..6 * cols * rows].chunks_exact(3).enumerate() {
                let p = |k: u32| surface[k as usize].p * 1000.;
                let (a, b, c) = (p(tri[0]), p(tri[1]), p(tri[2]));
                assert!(
                    (b - a).cross(c - a).1 < 0.,
                    "fold at detail={detail} col={} row={}: {a:?} {b:?} {c:?}",
                    i / 2 % cols,
                    i / 2 / cols
                );
            }
        }
    }

    #[test]
    fn each_visual_field_fills_its_opening_exactly() {
        use std::collections::HashMap;
        for d in [1, 2] {
            let mut m = Mesh::default();
            cephalon(&mut m, part(3, Mat::Trilobite, V::UP), d);
            // Count visible edges by position, independent of material/UV.
            let mut edges = HashMap::new();
            let key = |i: u32| {
                let p = m.vertices[i as usize].p;
                [p.0.to_bits(), p.1.to_bits(), p.2.to_bits()]
            };
            for tri in m.indices.chunks_exact(3) {
                let lens = m.vertices[tri[0] as usize].material == Mat::Eye.raw();
                for i in 0..3 {
                    let a = key(tri[i]);
                    let b = key(tri[(i + 1) % 3]);
                    let counts = edges.entry((a.min(b), a.max(b))).or_insert([0, 0]);
                    counts[lens as usize] += 1;
                }
            }
            let mut perimeter = 0;
            for [shell, eye] in edges.into_values().filter(|e| e[1] > 0) {
                assert_eq!(shell + eye, 2);
                perimeter += shell;
            }
            assert_eq!(perimeter, 4 * d * (LENS.len() + LENGTH.len()));
        }
    }

    #[test]
    fn cheeks_do_not_fold_across_the_visual_surface() {
        for d in [1, 2] {
            let mut m = Mesh::default();
            cephalon(&mut m, part(3, Mat::Trilobite, V::UP), d);
            let stride = 2 * HALF_COLS * d + 1;
            for j in 16 * d..64 * d {
                for i in 22 * d..46 * d {
                    let at = j * stride + HALF_COLS * d + i;
                    let p = |k: usize| m.vertices[at + k].p * 1000.;
                    for (a, b, c) in [(p(0), p(1), p(stride)), (p(1), p(stride + 1), p(stride))] {
                        assert!(
                            (b - a).cross(c - a).1 > 0.,
                            "fold at d={d} i={i} j={j}: {a:?} {b:?} {c:?}"
                        );
                    }
                }
            }
        }
    }
}
