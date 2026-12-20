// The house side of the greenway carries the service drops. The street
// side (+X) has stacked conductors on cantilever arms, leaving open sky.
use super::{Mesh, Skin, TAU, V, block, rod};

const TRIAL_Z: f32 = 3.45;
const STATIONS: [f32; 7] = [-56., -36., -16., TRIAL_Z, 23.5, 43., 63.];
const X: V = V(1., 0., 0.);
const Y: V = V::UP;
const Z: V = V(0., 0., 1.);
const STEEL: Skin = Skin {
    mat: 12,
    animal: -1,
    tint: V(0.58, 0.615, 0.655),
};
const DARK: Skin = Skin {
    tint: V(0.28, 0.296, 0.32),
    ..STEEL
};
const JACKET: Skin = Skin {
    mat: 13,
    animal: -1,
    tint: V(0.122, 0.126, 0.143),
};
const GLAZE: Skin = Skin {
    mat: 14,
    animal: -1,
    tint: V(0.895, 0.88, 0.835),
};

// Offset along the arm, height, cable radius and mid-span drop (metres).
const LINES: [(f32, f32, f32, f32); 9] = [
    (0., 9.91, 0.007, 0.22),
    (1.42, 9.09, 0.012, 0.32),
    (1.42, 8.71, 0.012, 0.30),
    (1.42, 8.33, 0.012, 0.31),
    (0.99, 7.63, 0.011, 0.37),
    (0.99, 7.33, 0.011, 0.39),
    (0.99, 7.03, 0.011, 0.38),
    (-0.27, 5.36, 0.021, 0.47),
    (0.24, 4.96, 0.014, 0.42),
];

fn metal(m: &mut Mesh, a: V, b: V, r: f32) {
    rod(m, STEEL, a, b, r, r, 8);
}

// Turn a profile about a coordinate axis. Duplicate rings between faces to keep
// sharp changes in the normals at the drip skirts and drum rims.
fn turn(m: &mut Mesh, skin: Skin, base: V, axis: V, profile: &[(f32, f32)], sides: usize) {
    let radial = if axis.2.abs() > 0.9 { X } else { Z };
    let side = axis.cross(radial);
    for pair in profile.windows(2) {
        let [(a, r), (b, s)] = [pair[0], pair[1]];
        m.patch(sides, 1, |u, v| {
            let (sn, cs) = (u * TAU).sin_cos();
            let out = side * cs + radial * sn;
            let normal = (out * (b - a) + axis * (r - s)).unit();
            skin.v(
                base + axis * (a + (b - a) * v) + out * (r + (s - r) * v),
                normal,
                u,
                v,
                0.,
            )
        });
    }
}

// Carry the previous normal along the curve to keep adjacent rings
// aligned even where the cable passes through vertical.
fn cable(m: &mut Mesh, radius: f32, steps: usize, at: impl Fn(f32) -> V) {
    let mut normal = V::UP;
    let mut binormal = V::default();
    let mut p = V::default();
    m.grid(6, steps, |i, j| {
        if i == 0 {
            let t = j as f32 / steps as f32;
            p = at(t);
            let tangent = (at((t + 0.001).min(1.)) - at((t - 0.001).max(0.))).unit();
            if tangent.dot(normal).abs() > 0.996 {
                normal = if tangent.0.abs() < 0.8 { X } else { Z };
            }
            binormal = tangent.cross(normal).unit();
            normal = binormal.cross(tangent);
        }
        let (s, c) = (i as f32 * TAU / 6.).sin_cos();
        let n = normal * c + binormal * s;
        JACKET.v(p + n * radius, n, 0., 0., 0.)
    });
}

fn jumper(m: &mut Mesh, r: f32, a: V, b: V, c: V, d: V) {
    cable(m, r, 15, |t| {
        let u = 1. - t;
        a * (u * u * u) + b * (3. * u * u * t) + c * (3. * u * t * t) + d * (t * t * t)
    });
}

fn radius(y: f32) -> f32 {
    0.188 - y / 150.
}

fn band(m: &mut Mesh, p: V, y: f32, width: f32) {
    let r = radius(y);
    let c = p + Y * y;
    turn(
        m,
        STEEL,
        c,
        Y,
        &[
            (-width, r - 0.002),
            (-width, r + 0.009),
            (width, r + 0.009),
            (width, r - 0.002),
        ],
        16,
    );
    block(m, c + X * r, V(0.035, width, 0.018), DARK);
    metal(
        m,
        c + X * (r + 0.021) - Z * 0.04,
        c + X * (r + 0.021) + Z * 0.04,
        0.011,
    );
}

fn pin(m: &mut Mesh, p: V, axis: V, length: f32) {
    let scale = length / 0.24;
    metal(m, p, p + axis * length, 0.017);
    let profile = [
        (0.042, 0.),
        (0.042, 0.044),
        (0.073, 0.044),
        (0.079, 0.082),
        (0.105, 0.081),
        (0.127, 0.052),
        (0.136, 0.075),
        (0.16, 0.073),
        (0.176, 0.047),
        (0.195, 0.047),
        (0.195, 0.),
    ];
    turn(
        m,
        GLAZE,
        p,
        axis,
        &profile.map(|(h, r)| (h * scale, r * scale)),
        12,
    );
    let end = p + axis * length;
    rod(
        m,
        DARK,
        end - Z * 0.051,
        end + Z * 0.051,
        0.034 * scale,
        0.034 * scale,
        8,
    );
}

fn bracket(m: &mut Mesh, p: V, level: usize, width: f32) {
    let top = LINES[level].1;
    let bottom = LINES[level + 2].1;
    let reach = LINES[level].0 - width;
    for y in [bottom, top] {
        band(m, p, y, 0.041);
        let v = p + Y * y;
        block(
            m,
            v + X * (reach * 0.5),
            V(reach * 0.5 + 0.028, 0.033, 0.037),
            STEEL,
        );
        for x in [0.215, reach - 0.061] {
            let b = v + X * x;
            rod(m, DARK, b - Z * 0.048, b + Z * 0.048, 0.013, 0.013, 6);
        }
    }
    let mid = (bottom + top) * 0.5;
    // Diagonal fillets tuck into the outer corners of the channel.
    for (h, sign) in [(top, -1.), (bottom, 1.)] {
        let corner = p + V(reach, h, 0.);
        metal(m, corner - X * 0.095, corner + Y * (sign * 0.095), 0.021);
        for side in [-1., 1.] {
            let lug = p + V(0.128, h, side * 0.068);
            block(m, lug, V(0.062, 0.062, 0.037), STEEL);
            rod(m, DARK, lug - Z * 0.056, lug + Z * 0.056, 0.022, 0.022, 6);
        }
    }
    for x in [reach * 0.45, reach] {
        block(
            m,
            p + V(x, mid, 0.),
            V(0.029, (top - bottom) * 0.5, 0.036),
            STEEL,
        );
    }
    for &(_, y, _, _) in &LINES[level..level + 3] {
        pin(m, p + V(reach, y, 0.), X, width);
    }
}

// A single oil tank with pressed cooling fins, cover, support cradle,
// terminal bushings and two separately looped leads from the upper arm.
fn transformer(m: &mut Mesh, p: V, lengths: [f32; 2]) {
    let c = p + V(0.522, 5.98, 0.);
    let paint = Skin::new(12, V(0.692, 0.745, 0.786));
    band(m, p, 5.92, 0.05);
    block(m, c - V(0.17, 0.046, 0.), V(0.35, 0.046, 0.098), DARK);
    metal(m, p + V(0.13, 5.62, 0.), c - Y * 0.06, 0.029);
    let tank = m.vertices.len();
    turn(
        m,
        paint,
        c,
        Y,
        &[
            (0., 0.),
            (0., 0.248),
            (0.022, 0.253),
            (0.035, 0.24),
            (0.728, 0.24),
            (0.73, 0.268),
            (0.76, 0.268),
            (0.777, 0.239),
            (0.777, 0.),
        ],
        32,
    );
    turn(
        m,
        DARK,
        c,
        Y,
        &[(-0.009, 0.), (-0.009, 0.221), (0.008, 0.221)],
        28,
    );
    for i in 0..24 {
        let (s, k) = (TAU * i as f32 / 24.).sin_cos();
        if k.abs() > 0.89 {
            continue;
        }
        let u = V(k, 0., s);
        let side = u.cross(Y);
        for sign in [-1., 1.] {
            m.patch(1, 1, |a, b| {
                let q =
                    c + u * (0.236 + 0.07 * a) + side * (sign * 0.009) + Y * (0.074 + 0.625 * b);
                paint.v(q, side * sign, a, b, 0.)
            });
        }
        metal(
            m,
            c + u * 0.306 + Y * 0.074,
            c + u * 0.306 + Y * 0.699,
            0.009,
        );
    }
    // The painted metal uses radius and height in metres for the shadow
    // under the lid and between fins, independently of its world position.
    if p.2 == TRIAL_Z {
        for v in &mut m.vertices[tank..] {
            if v.tint == paint.tint {
                let d = v.p - c;
                v.uv = [d.0.hypot(d.2), d.1];
                v.motion = 1.;
            }
        }
    }
    for h in [0.125, 0.39, 0.65] {
        turn(
            m,
            STEEL,
            c,
            Y,
            &[(h - 0.007, 0.312), (h + 0.007, 0.312)],
            32,
        );
    }
    // A narrow earth lead follows the straps behind the tank.
    let lug = c + V(-0.18, 0.58, 0.162);
    let tie = p + V(0., 5.92, 0.155);
    jumper(
        m,
        0.009,
        lug,
        lug + V(-0.38, 0.42, 0.23),
        tie + V(0.04, 0.16, 0.04),
        tie,
    );
    jumper(
        m,
        0.008,
        tie,
        tie + V(0., -0.32, 0.09),
        p + V(-0.26, 5.85, 0.25),
        p + V(-0.27, 5.36, 0.),
    );
    let rail = p + V(1.16, 6.03, 0.);
    block(m, rail - X * 0.26, V(0.31, 0.027, 0.033), STEEL);
    block(m, rail, V(0.035, 0.029, 0.475), STEEL);
    for (i, sign) in [-1., 1.].into_iter().enumerate() {
        let base = rail + Z * (sign * 0.36);
        pin(m, base, Y, 0.245);
        let anchor = tap_line(m, p, lengths, 1 + 2 * i, sign * 0.52);
        let head = base + Y * 0.245;
        jumper(
            m,
            0.009,
            anchor,
            anchor + V(0.43, -0.16, 0.),
            head + V(0.46, 0.22, sign * 0.06),
            head,
        );
        let terminal = c + V(0.055, 0.763, sign * 0.14);
        pin(m, terminal, Y, 0.18);
        let tip = terminal + Y * 0.18;
        jumper(
            m,
            0.012,
            tip,
            tip + V(0.36, 0.37, sign * 0.2),
            head + V(-0.43, -0.03, sign * 0.15),
            head,
        );
    }
    for i in 0..3 {
        let z = (i as f32 - 1.) * 0.107;
        let start = c + V(-0.188, 0.77, z);
        let end = tap_line(m, p, lengths, 4 + i, z * 3. + 0.13);
        jumper(
            m,
            0.014,
            start,
            start + V(-0.26, 0.8, z * 3.),
            end + V(-0.32, -0.22, 0.),
            end,
        );
    }
}

// Rounded enamel face, rolled edge and diagonal screw fasteners. The
// front and rim share the same contour so no gap opens at grazing angles.
fn plate(m: &mut Mesh, c: V, w: f32, h: f32, color: V, number: usize) {
    let id = if c.1 < 2. {
        -(number as f32)
    } else {
        number as f32
    };
    let enamel = Skin::new(15, color);
    let face = c + X * 0.007;
    let point = |p: V| enamel.v(face + p, X, 0.5 - p.2 / (2. * w), 0.5 + p.1 / (2. * h), id);
    let contour = |i: usize| {
        let corner = (i % 24) / 6;
        let angle = (corner as f32 + (i % 6) as f32 / 5.) * TAU / 4.;
        let (s, k) = angle.sin_cos();
        let outward = Y * k + Z * s;
        let r = 0.009;
        (
            Y * ((h - r) * if corner == 0 || corner == 3 { 1. } else { -1. })
                + Z * ((w - r) * if corner < 2 { 1. } else { -1. })
                + outward * r,
            outward,
        )
    };
    m.grid(24, 1, |i, j| {
        point(if j == 0 { V::default() } else { contour(i).0 })
    });
    let rim = [
        (0., 0., X),
        (0.0015, 0.0006, X),
        (0.003, 0.0025, V::default()),
        (0.003, 0.009, V::default()),
    ];
    m.grid(24, rim.len() - 1, |i, j| {
        let (p, out) = contour(i);
        let (lip, back, n) = rim[j];
        STEEL.v(
            face + p + out * lip - X * back,
            (out + n * 2.).unit(),
            0.,
            0.,
            0.,
        )
    });
    m.grid(24, 1, |i, j| {
        let (p, out) = contour(i);
        DARK.v(
            face - X * 0.009 + (p + out * 0.003) * j as f32,
            -X,
            0.,
            0.,
            0.,
        )
    });
    for sign in [-1., 1.] {
        let screw = face + V(0., h * sign * 0.865, -w * sign * 0.827);
        turn(
            m,
            DARK,
            screw,
            X,
            &[(0., 0.007), (0.001, 0.007), (0.0015, 0.006), (0.0015, 0.)],
            16,
        );
        turn(
            m,
            STEEL,
            screw,
            X,
            &[(0.0015, 0.005), (0.004, 0.005), (0.005, 0.004), (0.005, 0.)],
            6,
        );
        block(m, screw + X * 0.005, V(0.0001, 0.0005, 0.003), DARK);
    }
}

fn conduit(p: V, y: f32) -> V {
    p + Y * y - X * (radius(y) + 0.021)
}

fn lower_hardware(m: &mut Mesh, p: V, number: usize, detailed: bool) {
    for i in 0..15 {
        let h = 2.03 + i as f32 * 0.415;
        let side = if i % 2 == 0 { Z } else { -Z };
        let start = p + Y * h + side * (radius(h) - 0.012);
        let end = start + side * 0.172;
        if detailed {
            // Shoulder, washer, exposed shank and a rolled lip on the foothold.
            let axis = side;
            let root = start + axis * 0.012;
            turn(
                m,
                STEEL,
                root,
                axis,
                &[
                    (-0.008, 0.031),
                    (0.003, 0.031),
                    (0.005, 0.028),
                    (0.005, 0.017),
                    (0.023, 0.017),
                    (0.025, 0.013),
                    (0.158, 0.013),
                    (0.160, 0.024),
                    (0.174, 0.024),
                    (0.177, 0.021),
                    (0.177, 0.),
                ],
                16,
            );
            turn(
                m,
                DARK,
                root,
                axis,
                &[(0.005, 0.022), (0.019, 0.022), (0.021, 0.019), (0.021, 0.)],
                6,
            );
            turn(
                m,
                STEEL,
                end + axis * 0.008,
                Y,
                &[(0., 0.01), (0.035, 0.01), (0.037, 0.008), (0.037, 0.)],
                12,
            );
            continue;
        }
        metal(m, start, end, 0.013);
        rod(m, DARK, end, end + side * 0.021, 0.025, 0.025, 8);
        metal(m, end, end + Y * 0.037, 0.012);
    }
    // Conduit running down the back of the shaft.
    rod(m, DARK, conduit(p, 0.), conduit(p, 4.82), 0.023, 0.023, 10);
    for y in [0.72, 1.61, 2.32, 3.73, 4.76] {
        if detailed {
            let r = radius(y);
            let c = p + Y * y;
            turn(
                m,
                STEEL,
                c,
                Y,
                &[
                    (-0.013, r - 0.002),
                    (-0.013, r + 0.005),
                    (-0.0115, r + 0.007),
                    (0.0115, r + 0.007),
                    (0.013, r + 0.005),
                    (0.013, r - 0.002),
                ],
                48,
            );
            block(m, c + X * (r + 0.018), V(0.019, 0.014, 0.025), DARK);
            metal(
                m,
                c + X * (r + 0.019) - Z * 0.04,
                c + X * (r + 0.019) + Z * 0.04,
                0.009,
            );
        } else {
            band(m, p, y, 0.013);
        }
        block(m, conduit(p, y), V(0.031, 0.013, 0.027), STEEL);
    }
    for (y, w, h, color) in [
        (2.32, 0.081, 0.115, V(0.19, 0.34, 0.46)),
        (1.61, 0.068, 0.093, V(0.86, 0.831, 0.743)),
    ] {
        let c = p + V(radius(y) + 0.038, y, 0.);
        if detailed {
            plate(m, c, w, h, color, number);
            continue;
        }
        block(m, c, V(0.006, h + 0.007, w + 0.006), STEEL);
        for corner in [-1., 1.] {
            let stud = c + V(0.007, h * corner * 0.89, -w * corner * 0.84);
            m.ellipsoid(stud, V(0.003, 0.005, 0.005), STEEL, 6);
        }
        let enamel = Skin::new(15, color);
        m.patch(1, 1, |u, v| {
            let mut vert = enamel.v(
                c + V(0.007, (v - 0.5) * 2. * h, (0.5 - u) * 2. * w),
                X,
                u,
                v,
                0.,
            );
            vert.motion = if y < 2. {
                -(number as f32)
            } else {
                number as f32
            };
            vert
        });
    }
}

fn fittings(m: &mut Mesh, p: V, number: usize, lengths: [f32; 2]) {
    let start = m.vertices.len();
    lower_hardware(m, p, number, false);
    if p.2 == TRIAL_Z {
        // Static vertices use the spare first animation channel for A/B
        // visibility. Zero is shared by both views, including all upper gear.
        let split = m.vertices.len();
        lower_hardware(m, p, number, true);
        for v in &mut m.vertices[start..split] {
            v.jaw_gill[0] = -1.;
        }
        for v in &mut m.vertices[split..] {
            v.jaw_gill[0] = 1.;
        }
    }
    // A splice case hung from the messenger, with a coil of spare cable.
    if number.is_multiple_of(2) {
        let c = p + V(-0.27, 5.27, 0.72);
        rod(m, JACKET, c - Z * 0.34, c + Z * 0.34, 0.079, 0.079, 12);
        for sign in [-1., 1.] {
            let tip = c + Z * (0.328 * sign);
            m.ellipsoid(tip, V(0.077, 0.075, 0.064), JACKET, 10);
            for d in [0.183, 0.298] {
                let at = c + Z * (d * sign);
                rod(m, DARK, at - Z * 0.012, at + Z * 0.012, 0.087, 0.087, 10);
                metal(m, at, at + Y * 0.13, 0.012);
            }
        }
        cable(m, 0.013, 42, |t| {
            let (s, k) = (t * TAU * 2.).sin_cos();
            c + V(0.06 * t, -0.194 + 0.183 * k, 0.244 * s)
        });
    }
    // Leave a small service bow as the bundle turns into the conduit.
    for side in [-1., 1.] {
        let a = tap_line(m, p, lengths, 8, side * 0.38);
        let b = conduit(p, 4.82);
        jumper(
            m,
            0.012,
            a,
            a + V(0., 0., -side * 0.34),
            b + V(-0.17, 0.49, side * 0.33),
            b,
        );
    }
}

fn span(a: V, b: V, sag: f32, t: f32) -> V {
    a.lerp(b, t) - Y * (4. * sag * t * (1. - t))
}

// Use the same piecewise parabolic curve for attachment points as the
// visible span. Branch sleeves must still touch the wire when zoomed in.
const SEGMENTS: usize = 32;
fn tap_line(m: &mut Mesh, p: V, lengths: [f32; 2], i: usize, dz: f32) -> V {
    let (x, y, r, sag) = LINES[i];
    let length = lengths[usize::from(dz > 0.)];
    let at =
        |j: f32| span(p, p + Z * (length * dz.signum()), sag, j / SEGMENTS as f32) + V(x, y, 0.);
    let u = dz.abs() * SEGMENTS as f32 / length;
    let a = at(u.floor());
    let b = at(u.floor() + 1.);
    let joint = a.lerp(b, u.fract());
    let half = (b - a).unit() * 0.058;
    rod(
        m,
        JACKET,
        joint - half,
        joint + half,
        r + 0.011,
        r + 0.011,
        8,
    );
    metal(m, joint - half, joint - half * 0.75, r + 0.012);
    joint
}

fn lines(m: &mut Mesh, a: V, b: V) {
    for (i, &(x, y, r, sag)) in LINES.iter().enumerate() {
        let offset = V(x, y, 0.);
        let at = |t| span(a, b, sag, t) + offset;
        cable(m, r, SEGMENTS, at);
        if i == 7 {
            // The thick telecom bundle hangs below a thin tensioned wire.
            cable(m, 0.006, SEGMENTS, |t| at(t) + Y * 0.078);
            for j in 0..30 {
                let c = at((j as f32 + 0.5) / 30.);
                rod(m, JACKET, c - Y * 0.025, c + Y * 0.084, 0.009, 0.009, 5);
            }
        }
    }
}

// Materials 17..20 correspond to steel, insulation, porcelain and enamel.
fn trial_materials(m: &mut Mesh, start: usize) {
    for v in &mut m.vertices[start..] {
        debug_assert!((12.0..=15.0).contains(&v.material));
        v.material += 5.;
    }
}

pub(super) fn build(m: &mut Mesh, homes: &[V]) {
    let poles = STATIONS.map(|z| V(-5.7, 0., z));
    let lengths = |i: usize| [poles[i].2 - poles[i - 1].2, poles[i + 1].2 - poles[i].2];
    for (i, &p) in poles.iter().enumerate() {
        rod(
            m,
            Skin::new(if p.2 == TRIAL_Z { 16 } else { 11 }, V(0.625, 0.621, 0.605)),
            p,
            p + Y * 9.46,
            radius(0.),
            radius(9.46),
            24,
        );
        let gear = m.vertices.len();
        turn(
            m,
            STEEL,
            p,
            Y,
            &[
                (9.38, 0.133),
                (9.46, 0.133),
                (9.5, 0.055),
                (9.885, 0.049),
                (9.91, 0.),
            ],
            12,
        );
        for &(x, y, _, _) in &LINES[7..] {
            band(m, p, y, 0.024);
            block(
                m,
                p + V(x * 0.5, y, 0.),
                V(x.abs() * 0.5 + 0.022, 0.031, 0.039),
                DARK,
            );
        }
        bracket(m, p, 1, 0.24);
        bracket(m, p, 4, 0.165);
        // Only interior poles have spans on both sides for branch taps.
        if i == 0 || i + 1 == poles.len() {
            continue;
        }
        if i % 2 == 1 {
            transformer(m, p, lengths(i));
        }
        if p.2.abs() < 29. {
            fittings(m, p, i + 1, lengths(i));
        }
        if p.2 == TRIAL_Z {
            trial_materials(m, gear);
        }
    }
    for pair in poles.windows(2) {
        lines(m, pair[0], pair[1]);
    }
    // Only one lead and bracket per side, even when two houses share it.
    let mut feeds = [[None; 2]; STATIONS.len()];
    for &end in homes {
        let (i, &pole) = poles
            .iter()
            .enumerate()
            .skip(1)
            .take(poles.len() - 2)
            .min_by(|(_, a), (_, b)| (a.2 - end.2).abs().total_cmp(&(b.2 - end.2).abs()))
            .unwrap();
        let side = if end.2 > pole.2 { 1. } else { -1. };
        let gear = m.vertices.len();
        if feeds[i] == [None; 2] {
            band(m, pole, 6.42, 0.039);
        }
        let start = *feeds[i][usize::from(side > 0.)].get_or_insert_with(|| {
            let tap = pole + V(-0.221, 6.42, 0.21 * side);
            metal(m, pole + Y * 6.42, tap, 0.026);
            pin(m, tap, Y, 0.134);
            let start = tap + Y * 0.134;
            let feed = tap_line(m, pole, lengths(i), 6, 0.62 * side);
            jumper(
                m,
                0.012,
                feed,
                feed + V(-0.31, -0.15, 0.12 * side),
                start + V(0.13, 0.31, 0.37 * side),
                start,
            );
            start
        });
        if pole.2 == TRIAL_Z {
            trial_materials(m, gear);
        }
        let hook = end + X * 0.16;
        metal(m, end - X * 0.042, hook, 0.025);
        cable(m, 0.011, 20, |t| span(start, hook, 0.26, t));
        jumper(
            m,
            0.012,
            hook,
            hook - Y * 0.35,
            end - Y * 0.31,
            end - Y * 0.15 - X * 0.025,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taps_meet_the_sagging_span_on_either_side_of_a_pole() {
        let p = V(-5.7, 0., 3.45);
        let lengths = [19.45, 20.05];
        let mut m = Mesh::default();
        for dz in [-0.52, 0.62] {
            let point = tap_line(&mut m, p, lengths, 6, dz);
            let (x, y, _, sag) = LINES[6];
            let length = lengths[usize::from(dz > 0.)];
            let expected =
                span(p, p + Z * (length * dz.signum()), sag, dz.abs() / length) + V(x, y, 0.);
            assert!((point - expected).len() < 0.001);
        }
    }

    #[test]
    fn only_trial_pole_has_alternative_hardware_and_faces_switch_as_a_unit() {
        let mut m = Mesh::default();
        build(&mut m, &[]);
        let mut faces = [false; 2];
        for tri in m.indices.chunks_exact(3) {
            let a = m.vertices[tri[0] as usize];
            for &i in tri {
                let v = m.vertices[i as usize];
                assert_eq!(v.jaw_gill[0], a.jaw_gill[0]);
                if v.material >= 17. {
                    assert!((v.p.2 - TRIAL_Z).abs() < 2.);
                }
                if v.material == 20. && v.jaw_gill[0] > 0. {
                    assert!(v.uv.iter().all(|t| (-0.0001..=1.0001).contains(t)));
                    faces[usize::from(v.motion < 0.)] = true;
                }
            }
        }
        assert_eq!(faces, [true; 2]);
    }

    #[test]
    fn overhead_geometry_has_finite_normals_and_shared_spans() {
        let mut m = Mesh::default();
        build(&mut m, &[V(-11., 4., 4.), V(-13., 5., 5.)]);
        for v in &m.vertices {
            assert!(v.p.len().is_finite() && (v.n.len() - 1.).abs() < 1e-4);
            assert!(v.animal < 0.);
            if v.material == 13. {
                assert!(v.p.1 > 3.5);
            }
        }
        assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
    }
}
