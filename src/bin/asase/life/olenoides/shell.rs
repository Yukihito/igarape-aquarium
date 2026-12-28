use super::{Mesh, Skin, V, bell, ease, part};
use std::f32::consts::PI;

// Each shield has a rolled perimeter, a return on the underside and a
// shallow concavity over the legs. Positions agree exactly on all four edges.
fn plate(m: &mut Mesh, skin: Skin, cols: usize, rows: usize, shape: impl Fn(f32, f32) -> (V, f32)) {
    let point = |u: f32, v: f32, ventral: bool| {
        let (mut p, mut value) = shape(u, v);
        let edge = 1. - ease(u.min(1. - u) * 35.) * ease(v.min(1. - v) * 14.);
        if ventral {
            let inside = (p.1 - 6.3).max(0.);
            p.1 -= (1. - edge) * (0.66 + 0.68 * inside);
            value *= 0.64 + 0.21 * edge;
        }
        (p, value)
    };
    for ventral in [false, true] {
        // Keep the same boundary samples on both faces.
        m.patch(cols, rows, |u, v| {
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
            let mut vert = skin.v(p * 0.001, n, u, v, 0.);
            vert.tint = skin.tint * tone;
            vert
        });
    }
}

// The glabella is nearly parallel-sided with short oblique lateral furrows.
// A palpebral ridge runs off each anterior shoulder towards a crescent eye.
fn head(u: f32, v: f32) -> (V, f32) {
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
        * ease((14. - r) / 2.);
    let eye = bell((x - 26.7) / 4.7) * bell((r - 12.5) / 2.4);
    let seam = bell((r - 11. - 0.036 * (x - 26.).powi(2) - 0.20 * (26. - x).max(0.)) / 0.25);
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
        + 1.24 * eye
        - 0.31 * seam
        - 0.95 * back
        + 0.89 * occipital * bell(r / 1.28)
        - 1.88 * w.powi(12) * (1. - v);
    let value = 0.95 + 0.14 * axial + 0.13 * border + 0.105 * ridge
        - 0.22 * groove
        - 0.22 * furrow
        - 0.19 * trench
        - 0.16 * seam
        - 0.21 * back
        - 0.21 * neck;
    (V(x, y, z), value)
}

fn eye(m: &mut Mesh, skin: Skin, s: f32, d: usize) {
    // One surface rolls down into the cheek on both sides. Separate
    // materials meet at the exact same two rims of the visual band.
    let arc = |u: f32, t: f32| {
        let (sn, cs) = ((u - 0.5) * 2.83).sin_cos();
        let lip = 0.11 * bell((t - 0.68) / 0.12) + 0.12 * bell((t - 2.14) / 0.13);
        let (h, k) = t.sin_cos();
        V(
            26.65 + sn * (2.48 + 1.87 * h),
            10.06 + (3.21 + lip) * k - 0.81 * sn * sn - 3.52 * sn.powi(4) - 1.56 * (-t).max(0.),
            s * (10.74 + cs * (1.51 + (2.28 + lip) * h)),
        )
    };
    for (lo, hi, band) in [
        (-1.12, 0.74, false),
        (0.74, 2.04, true),
        (2.04, 2.64, false),
    ] {
        let body = if band {
            part(skin.animal as usize, 5, V(0.127, 0.104, 0.083))
        } else {
            skin
        };
        m.patch(d, if band { 10 } else { 12 }, |u, v| {
            let t = lo * (1. - v) + hi * v;
            let du = arc(u + 0.002, t) - arc(u - 0.002, t);
            let dv = arc(u, t + 0.002) - arc(u, t - 0.002);
            let n = dv.unit().cross(du.unit()).unit() * s;
            let mut q = body.v(arc(u, t) * 0.001, n, u, v, 0.);
            if !band {
                q.tint = q.tint
                    * (1.05 + 0.13 * bell((t - 0.62) / 0.12) - 0.28 * bell((t - 2.22) / 0.14));
            }
            q
        });
    }
}

fn thorax(u: f32, v: f32, j: usize) -> (V, f32) {
    let a = u * 2. - 1.;
    let w = a.abs();
    let f = j as f32 / 6.;
    let width = 23.65 + 1.25 * (PI * f).sin() - 2.1 * f * f;
    let r = w * width;
    let hinge = 7.48 - 0.61 * f;
    let z = r * a.signum();
    let wing = ease((r - hinge + 1.) / 2.);
    let out = ((r - hinge) / (width - hinge)).max(0.);
    let tip = ease((out - 0.68) / 0.32);
    let arc = (0.55 + 2.36 * f) * out * out + tip * (4.68 + 1.90 * f);
    let mid = 12.28 - 4.03 * j as f32;
    let t = v * 2. - 1.;
    let x = mid
        + 0.58 * (1. - wing) * (1. - (r / hinge).min(1.).powi(2))
        + t * (2.33 - 0.07 * wing) * (1. - 0.985 * tip.powi(3))
        - arc;
    let ring = (1. - (r / hinge).min(1.).powi(3)).sqrt();
    let roll = (1. - t * t).max(0.).sqrt();
    let slot = bell((v - 0.55 + 0.30 * out) / 0.115) * wing * (1. - tip);
    let sulcus = bell((r - hinge) / 0.68);
    let tubercle = bell((v - 0.36) / 0.23) * bell(r / 1.32);
    let y = 10.1 - 0.48 * f
        + (3.21 - 0.44 * f) * ring
        + roll * (1.34 + 0.54 * ring) * (1. - tip)
        + 0.83 * tubercle
        - 0.98 * slot
        - sulcus * 0.68
        - 4.65 * ease((out - 0.21) / 0.78)
        - 0.57 * tip;
    let tone = 0.72 + 0.31 * roll + 0.086 * ring + 0.12 * tip - 0.175 * slot - 0.18 * sulcus
        + 0.08 * tubercle;
    (V(x, y, z), tone)
}

// Pygidial pleural furrows diverge as they sweep around the posterior
// margin. They end on a single shield, not on another row of free joints.
fn tail(u: f32, v: f32) -> (V, f32) {
    let a = 2. * u - 1.;
    let w = a.abs();
    let span = (1. - w * w).max(0.).sqrt();
    let x = -13.64 - v * (23.66 * span + 0.12);
    let d = -x - 13.64;
    let z = 21.23 * a;
    let r = z.abs();
    let run = (w * w + (d / 23.8).powi(2)).sqrt();
    let rim = bell((run - 0.947) / 0.038);
    let axis = 6.92 - 0.137 * d - 0.13 * (d - 15.).max(0.).powi(2);
    let stem = ease((axis + 1. - r) / 2.4);
    let groove = bell((r - axis) / 0.59);
    let ring = d * 0.248 + d * d * 0.0047 + 0.074 * (r / 6.).powi(2);
    let ridges = (PI * ring.min(6.5)).sin().abs().powf(0.64);
    let angle = (d / 23.8).atan2(w);
    let fan = (d / (14.5 + (r - 7.).max(0.) * 0.43)).atan() * 4.34;
    let pleura = (PI * (fan - 0.08)).sin().abs().powf(0.72);
    let dome = ease((1.02 - run) / 0.66).sqrt();
    let y = 5.71
        + 3.73 * dome
        + stem * (3.45 - 0.137 * d + 1.33 * ridges)
        + 1.53 * pleura * (1. - stem) * dome
        - 0.83 * groove
        + 0.56 * rim;
    let tone = 0.77 + 0.29 * (stem * ridges + (1. - stem) * pleura) + 0.10 * stem + 0.10 * rim
        - 0.17 * groove;
    // The five pairs of spines are continuous extensions of the rim.
    let mut tooth = 0.;
    for j in 0..5 {
        let center = 0.16 + 0.307 * j as f32;
        tooth += bell((angle - center) / 0.087);
    }
    let spine = tooth * ease((run - 0.80) / 0.20).powi(2);
    (
        V(
            x - spine * (6.92 - 1.22 * angle),
            y - spine * 1.64,
            z + a.signum() * spine * angle.cos() * 1.85,
        ),
        tone + 0.16 * spine,
    )
}

pub(super) fn build(m: &mut Mesh, skin: Skin, fine: bool) {
    let d = if fine { 2 } else { 1 };
    plate(m, skin, 72 * d, 42 * d, head);
    for j in 0..7 {
        plate(m, skin, 56 * d, 10 * d, |u, v| thorax(u, v, j));
    }
    plate(m, skin, 100 * d, 55 * d, tail);
    for s in [-1., 1.] {
        eye(m, skin, s, 18 * d);
    }
}
