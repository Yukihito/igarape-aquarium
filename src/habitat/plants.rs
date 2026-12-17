//! Rooted blades and opposite leaf pairs. The same node drives both the
//! stem ring and the attached blades, including in the shadow pass.
use super::wood::Branches;
use super::{Mesh, PI, Rng, Skin, TAU, V, on_bed, rock::Relief, sand_height};
use crate::mesh::Vertex;

#[derive(Default)]
pub(super) struct Planting<'a> {
    pub rocks: Option<&'a Relief>,
    pub wood: Branches,
}

impl Planting<'_> {
    fn clears_blade(&self, blade: &[Vertex], stride: usize) -> bool {
        // currentAt and the vertical bend in swayPlant bound travel by
        // 0.104 * motion. Check between rows too on long, sparse ribbons.
        for (i, v) in blade.iter().enumerate() {
            let margin = 0.024 + 0.104 * v.motion;
            if self.wood.touches(v.p, margin) {
                return false;
            }
            if i >= stride {
                let prev = blade[i - stride].p;
                let delta = v.p - prev;
                if delta.dot(delta) > 0.08 * 0.08 && self.wood.touches((prev + v.p) * 0.5, margin) {
                    return false;
                }
            }
        }
        true
    }
}

fn turn(v: V, angle: f32) -> V {
    let (s, c) = angle.sin_cos();
    V(c * v.0 - s * v.2, v.1, s * v.0 + c * v.2)
}

#[derive(Clone, Copy)]
pub(super) struct Node {
    position: V,
    phase: f32,
    sway: f32,
}

impl Node {
    pub(super) fn root(position: V) -> Self {
        Self {
            position,
            phase: position.0 * 0.92 + position.2 * 0.78,
            sway: 0.,
        }
    }

    fn attach(self, mut vertex: Vertex) -> Vertex {
        // Material 3/4/11/12. The extra pair stores root phase and stem
        // travel, while motion bounds the combined travel for RefugeMap.
        vertex.jaw_gill = [self.phase, self.sway];
        vertex.motion += self.sway;
        vertex
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Leaf {
    Ribbon,
    Tenellus,
    Sword,
    Pair(Stem),
}

impl Leaf {
    // Keep the phase seed independent of pigment. Metal decodes these
    // non-overlapping ranges in leafSeed before bending or shading a blade.
    fn material(self, seed: f32) -> (u8, f32) {
        match self {
            Self::Ribbon => (3, seed),
            Self::Tenellus => (3, 2. + seed),
            Self::Sword => (4, seed),
            Self::Pair(Stem::Bacopa) => (12, seed),
            Self::Pair(Stem::Repens) => (12, -seed),
            Self::Pair(Stem::SuperRed) => (12, -2. - seed),
        }
    }

    fn profile(self, t: f32) -> f32 {
        match self {
            // Strap leaves stay nearly parallel until the rounded cap.
            Self::Ribbon => {
                let tip = ((t - 0.84) / 0.16).max(0.);
                (0.89 - 0.49 * (1. - 5. * t).max(0.).powi(2)) * (1. - tip * tip).max(0.).sqrt()
            }
            // A narrow sheath, a shallow shoulder and a long tapered point.
            Self::Tenellus => (0.46 + 0.67 * (PI * t).sin()) * (1. - t).max(0.).powf(0.54),
            // A short petiole opens into a broad blade beyond the crown.
            Self::Sword => {
                let blade = ((t - 0.12) / 0.88).max(0.);
                0.09 * (1. - blade) + (PI * blade).sin().max(0.).powf(0.72)
            }
            Self::Pair(Stem::SuperRed) => {
                let blade = ((t - 0.12) / 0.88).clamp(0., 1.);
                0.065 * (1. - blade) + (PI * blade).sin().max(0.).powf(0.77)
            }
            Self::Pair(Stem::Bacopa) => (0.55 + 0.9 * t) * (PI * t).sin().max(0.).powf(0.46),
            Self::Pair(Stem::Repens) => (PI * t).sin().max(0.).powf(0.78),
        }
    }
}

pub(super) struct Blade {
    pub kind: Leaf,
    pub reach: V,
    pub width: f32,
    pub arch: f32,
    pub twist: f32,
    pub age: f32,
    pub seed: f32,
}

impl Blade {
    // A blade rooted beside a boulder can pass through the sloping face
    // even when its root and tip are both clear. Try steeper arcs before
    // giving up on the blade. Use its original length for every candidate.
    fn clear_rock(&mut self, root: V, relief: &Relief) -> bool {
        let reach = self.reach;
        let length = reach.len();
        let hook = self.hook(length);
        for scale in [1., 0.6, 0.25] {
            if scale != 1. {
                self.reach = reach.lerp(V::UP * length, 1. - scale).unit() * length;
            }
            if (1..=10).all(|i| {
                let t = i as f32 * 0.1;
                relief.cover(self.midrib(root, t, hook)) < 0.045
            }) {
                return true;
            }
        }
        false
    }

    // Rise out of the crown before spreading. Endpoints and the tangent
    // used for the transverse fold follow the same centreline as rock tests.
    fn bow(&self) -> V {
        let amount = match self.kind {
            Leaf::Sword => 0.48,
            Leaf::Ribbon => 0.28,
            _ => 0.,
        };
        V(self.reach.0, 0., self.reach.2) * amount
    }

    fn midrib(&self, root: V, t: f32, hook: f32) -> V {
        root + self.reach * t - self.bow() * (t * (1. - t))
            + V::UP * (self.arch * (PI * t).sin() + hook * t.powi(4))
    }

    fn tangent(&self, t: f32, hook: f32) -> V {
        self.reach - self.bow() * (1. - 2. * t)
            + V::UP * (PI * self.arch * (PI * t).cos() + 4. * hook * t.powi(3))
    }

    fn hook(&self, length: f32) -> f32 {
        let young = (1. - self.age * 2.4).max(0.);
        let wear = ((self.age - 0.58) * 2.38).max(0.);
        (0.065 * young - 0.11 * wear) * length
    }

    // Try a small turn at the petiole first. Test both edges of the
    // actual folded blade and leave space for its motion in swayPlant.
    pub(super) fn grow(mut self, mesh: &mut Mesh, node: Node, site: &Planting) {
        let rocks = site.rocks.filter(|_| !matches!(self.kind, Leaf::Pair(_)));
        if rocks.is_some_and(|map| !self.clear_rock(node.position, map)) {
            return;
        }
        let reach = self.reach;
        let first = mesh.vertices.len();
        let index = mesh.indices.len();
        let side = if self.seed < 0.5 { -1. } else { 1. };
        for angle in [0., 0.26, -0.26, 0.58, -0.58, 0.96, -0.96] {
            if angle != 0. {
                self.reach = turn(reach, angle * side);
                if rocks.is_some_and(|map| !self.clear_rock(node.position, map)) {
                    continue;
                }
            }
            let stride = self.draw(mesh, node);
            if site.clears_blade(&mesh.vertices[first..], stride) {
                return;
            }
            mesh.vertices.truncate(first);
            mesh.indices.truncate(index);
        }
    }

    // Return the row stride of this patch for clearance sampling.
    fn draw(&self, mesh: &mut Mesh, node: Node) -> usize {
        let Self {
            kind,
            reach,
            width,
            twist,
            arch: _,
            age,
            seed,
        } = *self;
        let flat = V(reach.0, 0., reach.2).unit();
        let side = V(-flat.2, 0., flat.0);
        let length = reach.len();
        let (material, pigment) = kind.material(seed);
        let young = (1. - age * 2.4).max(0.);
        let wear = ((age - 0.58) * 2.38).max(0.);
        let curl = (seed - 0.5) * 0.8 + 0.48 * wear;
        let notch = 0.42 + 0.43 * (seed * 11.7).fract();
        let phase = TAU * seed;
        let hook = self.hook(length);
        // Only the sheaths emerge from the substrate. Spread the older
        // blades around the bud and seat each one in the actual sand mesh.
        // Keep the upper arcs intact, including the shrimp shelters.
        let anchor = if matches!(kind, Leaf::Pair(_)) {
            V::default()
        } else {
            let offset = (0.045 * length + 0.19 * width).min(0.063) * (0.31 + 0.69 * age);
            let V(x, _, z) = node.position + flat * offset;
            let depth = (0.11 * length).clamp(0.014, 0.066);
            V(x, sand_height(x, z) - depth, z) - node.position
        };
        let surface = |u: f32, t: f32| {
            let x = u * 2. - 1.;
            let profile = kind.profile(t);
            let mut edge = 1. + (0.022 + 0.065 * wear) * (t * 33. + phase + x * 2.1).sin();
            if x * twist > 0. {
                let cut = (1. - (t - notch).abs() * 11.).max(0.);
                edge -= 0.36 * wear * x.abs() * cut * cut * (3. - 2. * cut);
            }
            let w = width * x * (profile + 0.015) * edge * (1. - 0.22 * young);
            let angle = twist * t + 0.22 * (4.4 * t).sin() + curl * t * t;
            // Fold and roll perpendicular to the midrib, including on
            // upright leaves. Sword margins undulate independently while
            // the central vein and the attached bubbles stay on the blade.
            let sheath = (1. - t * 2.5).max(0.);
            let tangent = self.tangent(t, hook) - anchor * (5. * sheath);
            let normal = side.cross(tangent).unit();
            let cup = if kind == Leaf::Sword {
                let fold = 0.43 * young - 0.28 + 0.19 * (t * 6. + phase).cos();
                let ripple = (t * (19. + 6. * seed) + phase + x * 1.7).sin();
                w * x * (fold + 0.105 * x * x * ripple)
            } else {
                (0.54 * young - 0.30 + 0.12 * (phase + t * 8.).sin()) * w * x
            };
            let (s, c) = angle.sin_cos();
            self.midrib(node.position, t, hook)
                + anchor * sheath.powi(2)
                + side * (w * c - cup * s)
                + normal * (w * s + cup * c)
        };
        let (cols, rows) = match kind {
            // Resolve the rippled silhouettes that fill a shrimp portrait.
            Leaf::Sword if length > 1. || width > 0.18 => (6, 34),
            Leaf::Sword if length > 0.74 => (6, 20),
            Leaf::Sword => (4, 14),
            Leaf::Ribbon => (
                2,
                if self.tangent(1., hook).1 < 0. {
                    22
                } else {
                    16
                },
            ),
            Leaf::Tenellus => (2, 10),
            Leaf::Pair(Stem::SuperRed) => (4, 10),
            Leaf::Pair(_) if age < 0.42 => (2, 10),
            Leaf::Pair(_) => (2, 8),
        };
        let flexible = (0.76 + 0.55 * seed + 0.23 * young - 0.21 * age)
            * (if kind == Leaf::Sword { 0.87 } else { 1. });
        let travel = (length * flexible).min(2.65);
        // tint carries age, signed pigment seed and the projection onto
        // the flow direction. Horizontal blades lift as they bow.
        let projection = reach.unit().dot(V(0.94, 0., 0.34));
        let skin = Skin::new(material, V(age, pigment, projection));
        mesh.patch(cols, rows, |u, t| {
            // Concentrate rings near the pointed end, where width changes fastest.
            let mut t = t + 0.76 * t * t * (1. - t);
            if kind == Leaf::Ribbon {
                // Keep more rings near the crown of a strong bend without
                // adding triangles to upright leaves. Preserve both ends.
                let slope = self.tangent(t, hook).1;
                t += 0.26 * t * (1. - t) * slope / (length + slope.abs());
            }
            let n = (surface(u + 0.003, t) - surface(u - 0.003, t))
                .cross(surface(u, (t + 0.002).min(1.)) - surface(u, (t - 0.002).max(0.)))
                .unit();
            node.attach(skin.v(surface(u, t), n, u, t, t * t * travel))
        });
        cols + 1
    }
}

// Find a pocket large enough for the sheaths at the edge of a stone.
// Search in expanding rings, with the first direction specific to this
// plant so neighbouring crowns don't all line up on one grid axis.
fn open_sand(map: &Relief, root: V, scale: f32, phase: f32) -> Option<V> {
    let cover = map.cover(root);
    if cover > scale * 0.55 {
        return None;
    }
    if cover <= 0.045 {
        return Some(root);
    }
    let radius = (0.36 * scale).min(0.27);
    for ring in 1..=4 {
        let r = radius * ring as f32 / 4.;
        for j in 0..16 {
            let (s, c) = (phase + TAU * j as f32 / 16.).sin_cos();
            let p = on_bed(root.0 + r * c, root.2 + r * s);
            let dx = V(0.05, 0., 0.);
            let dz = V(0., 0., 0.05);
            if [p, p + dx, p - dx, p + dz, p - dz]
                .into_iter()
                .all(|q| map.cover(q) <= 0.045)
            {
                return Some(p);
            }
        }
    }
    None
}

pub(super) fn rosette(
    mesh: &mut Mesh,
    planting: &Planting,
    rng: &mut Rng,
    root: V,
    scale: f32,
    kind: Leaf,
    number: usize,
) {
    let phase = rng.f() * TAU;
    let site = planting
        .rocks
        .map_or(Some(root), |map| open_sand(map, root, scale, phase));
    for j in 0..number {
        let a = phase + j as f32 * 2.40 + rng.range(-0.20, 0.2);
        let length = scale * rng.range(0.55, 1.2);
        let spread = length * rng.range(0.23, 0.83);
        let height = length * rng.range(0.38, 1.);
        let width = length
            * match kind {
                Leaf::Sword => rng.range(0.147, 0.236),
                Leaf::Ribbon => rng.range(0.018, 0.045),
                Leaf::Tenellus => rng.range(0.021, 0.041),
                Leaf::Pair(_) => unreachable!("paired leaves grow on stems"),
            };
        // Keep the three original tint draws local to each blade. Outer
        // blades are generally older, with at least one bud per crown.
        let seed = rng.f();
        let age = if j == 0 {
            rng.range(0.02, 0.17)
        } else {
            (spread / length - 0.23 + rng.range(0.09, 0.46)).min(1.)
        };
        let variation = rng.range(0.89, 1.09);
        let bud = (1. - age * 2.5).max(0.);
        let spread = spread * (1. - 0.33 * bud);
        let mut blade = Blade {
            kind,
            reach: V(
                a.cos() * spread,
                height * (1. - 0.10 * bud),
                a.sin() * spread,
            ),
            width: width * variation,
            arch: length * rng.range(0.10, 0.34),
            twist: rng.range(-1.3, 1.3),
            age,
            seed,
        };
        if kind == Leaf::Sword {
            // The central spear is narrow and vertical. Older leaves fan
            // out over the sand, leaving the younger blades visible inside.
            let fan = 0.88 + 0.62 * age;
            blade.reach.0 *= fan;
            blade.reach.2 *= fan;
            blade.reach.1 *= 1.14 - 0.44 * age;
            blade.arch = 0.58 * blade.arch + length * (0.08 + 0.14 * age);
            blade.twist *= 0.77;
        }
        if kind == Leaf::Tenellus {
            // New blades still unfolding in the centre of the tuft.
            blade.reach = blade.reach * (1. - 0.4 * bud);
            blade.arch *= 0.83 - 0.35 * bud;
            blade.twist *= 0.64;
        }
        // Consume the same random draws even for a buried plant.
        let Some(root) = site else { continue };
        blade.grow(mesh, Node::root(root), planting);
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Stem {
    Bacopa,
    Repens,
    SuperRed,
}

// Opposite pairs of leaves grow from each node on the smaller stem plants.
pub(super) fn stem_patch(
    mesh: &mut Mesh,
    planting: &Planting,
    rng: &mut Rng,
    center: V,
    spread: f32,
    height: f32,
    variety: Stem,
) {
    for _ in 0..34 {
        let a = rng.range(0., TAU);
        let d = spread * rng.f().sqrt();
        let root = on_bed(center.0 + d * a.cos(), center.2 + d * a.sin());
        let vigour = rng.range(0.54, 1.14);
        let radius = d / spread;
        let node_span = height * (1. - 0.28 * radius) * vigour;
        // A patch has a common slope and an off-centre crest. The outer
        // stems lean out of its shade, rather than all ending at one level.
        let slope = 0.15 * a.sin() + 0.11 * center.0.signum() * a.cos();
        let h = height * (1.13 - 0.46 * radius * radius - slope * radius) * (0.52 + 0.56 * vigour);
        let bend = V(a.cos(), 0., a.sin()) * (0.07 + 0.24 * radius) + V(0.10, 0., 0.04);
        let red = variety == Stem::SuperRed;
        let shoot = |t: f32, bend: V| {
            // Pack the upper pairs closer to the tip, on the same curved stem.
            let v = if red { t + 0.24 * t * (1. - t) } else { t };
            root + V::UP * h * v + bend * v * v * h
        };
        let stem = Skin::new(
            11,
            if red {
                V(0.42, 0.068, 0.087)
            } else {
                V(0.232, 0.3276, 0.1224)
            },
        );
        const MAX_NODES: usize = 16;
        // Preserve the number of node draws and hence all subsequent roots.
        let nodes = (node_span / 0.13).clamp(5., MAX_NODES as f32) as usize;
        // Sample the whole shoot before testing its root, so hidden stems
        // do not change the position of the next plant in the patch.
        let phase = rng.f() * TAU;
        let mut sizes = [0.; MAX_NODES];
        for size in &mut sizes[..nodes] {
            *size = rng.range(0.76, 1.12);
        }
        if planting.rocks.is_some_and(|map| map.cover(root) > h * 0.65) {
            continue;
        }
        // Bend the shoot as a whole so opposite leaves still share a
        // moving stem ring. Keep the same random draws for the next shoot.
        let steps = ((h / 0.04).ceil() as usize).max(1);
        let Some(bend) = [0., 0.42, -0.42, 0.9, -0.9, 1.6, -1.6, PI]
            .into_iter()
            .map(|angle| turn(bend, angle))
            .find(|&candidate| {
                (0..=steps).all(|i| {
                    let t = i as f32 / steps as f32;
                    !planting
                        .wood
                        .touches(shoot(t, candidate), 0.037 + t * t * h * 0.03)
                })
            })
        else {
            continue;
        };
        let at = |t| shoot(t, bend);
        let node = |t: f32| Node {
            position: at(t),
            sway: t * t * h * 0.29,
            ..Node::root(root)
        };
        mesh.patch(4, nodes, |u, t| {
            let n = V((TAU * u).cos(), 0., (TAU * u).sin());
            // Extend the open base below the triangulated floor. All rings
            // above it still meet their leaf pairs at the exact same node.
            let mut p = at(t) + n * (0.009 - 0.005 * t);
            if t == 0. {
                p.1 = sand_height(p.0, p.2) - 0.022;
            }
            node(t).attach(stem.v(p, n, u, t, 0.))
        });
        for j in 1..=nodes {
            let t = j as f32 / nodes as f32;
            let size = (0.23 + 0.11 * h) * (1. - 0.65 * t * t) * sizes[j - 1];
            // Nearly perpendicular pairs of opposite leaves on the red shoots.
            let angle = phase + j as f32 * if red { PI * 0.5 + 0.065 } else { 1.72 };
            for flip in [-1., 1.] {
                let size = if red {
                    size * (0.87 + 0.06 * flip * angle.sin())
                } else {
                    size
                };
                let reach = V(
                    flip * size * angle.cos(),
                    size * if red {
                        0.19 + 0.92 * t.powi(3)
                    } else {
                        0.36 + 0.51 * t
                    },
                    flip * size * angle.sin(),
                );
                let seed = (angle * 0.873 + flip * 0.34).rem_euclid(1.).max(0.001);
                Blade {
                    kind: Leaf::Pair(variety),
                    reach,
                    width: size
                        * match variety {
                            Stem::Bacopa => 0.326,
                            Stem::Repens => 0.295,
                            Stem::SuperRed => 0.292,
                        },
                    arch: size * (0.13 + 0.13 * seed),
                    twist: flip * (0.34 + 0.44 * seed),
                    age: (1. - t + 0.28 * (seed - 0.4)).clamp(0., 1.),
                    seed,
                }
                .grow(mesh, node(t), planting);
            }
        }
    }
}

// Long-term colour follows the static planting. Ripple shadows and fish
// still affect illumination, but cannot recolour a leaf in a single frame.
pub(super) fn colour_repens(mesh: &mut Mesh) {
    let project = |p: V| {
        let slope = p.1 / crate::DAYLIGHT.1;
        V(
            p.0 - slope * crate::DAYLIGHT.0,
            p.1,
            p.2 - slope * crate::DAYLIGHT.2,
        )
    };
    let canopy = Relief::projected(mesh, 0, mesh.sand_end, project);
    // A patch owns its vertices in row order. Sample the middle of the
    // blade and its surroundings, allowing for the blade's own curvature.
    // Use a single maturity value per leaf (also used for pearling).
    for blade in mesh.vertices.chunk_by_mut(|a, b| {
        a.material == b.material && a.tint == b.tint && a.jaw_gill == b.jaw_gill
    }) {
        let v = blade[0];
        if v.material != 12. || !(-1.0..0.).contains(&v.tint.1) {
            continue;
        }
        let mut shade = 0.;
        let mut weight = 0.;
        for mid in blade
            .iter()
            .filter(|v| v.uv[0] == 0.5 && (0.31..0.89).contains(&v.uv[1]))
        {
            let p = project(mid.p);
            for x in -2..=2 {
                for z in -2..=2 {
                    let w = 1. / (1. + (x * x + z * z) as f32);
                    let cover = canopy.cover(p + V(x as f32 * 0.061, 0., z as f32 * 0.061));
                    shade += w * ((cover - 0.045) / 0.17).clamp(0., 1.);
                    weight += w;
                }
            }
        }
        if weight > 0. {
            let maturity = 0.33 * v.tint.0 + 0.67 * shade / weight;
            for point in blade {
                point.tint.0 = maturity;
            }
        }
    }
}

/// Pick one margin or the midrib of selected, exposed leaves. Keep the
/// original vertices (including their bend weights) as instance data.
/// Neither the plant generator nor the position of other meshes affects
/// which sites a given leaf receives.
pub fn bubble_sites(vertices: &[Vertex]) -> Vec<Vertex> {
    let mut sites: Vec<_> = vertices
        .iter()
        .filter(|v| {
            let [across, along] = v.uv;
            if !(0.32..0.94).contains(&along) || !(0.54..4.85).contains(&v.p.1) || v.p.2 > 0.45 {
                return false;
            }
            let chance = match v.material {
                12. => 0.39 * (1. - v.tint.0).powi(2),
                3. if v.p.1 > 1.05 => 0.19,
                4. => 0.09,
                _ => return false,
            };
            let key = (u64::from(v.jaw_gill[0].to_bits()) << 32) | u64::from(v.tint.1.to_bits());
            let mut rng = Rng::new(key ^ 0x6162_3fa7_3e81_c092);
            if rng.f() >= chance {
                return false;
            }
            let edge = match rng.f() {
                x if x < 0.42 => 0.,
                x if x < 0.84 => 1.,
                _ => 0.5,
            };
            // A short cluster with occasional gaps. The node closest to
            // the tip is favoured without filling every row of the blade.
            let start = rng.range(0.32, 0.68);
            across == edge
                && along >= start
                && Rng::new(key ^ u64::from(along.to_bits())).f() < 0.74
        })
        .copied()
        .collect();
    // Rows on one blade are consecutive. Skip the next site when the
    // narrowing tip would bring two mature bubbles through one another.
    sites
        .dedup_by(|b, a| a.jaw_gill == b.jaw_gill && a.tint == b.tint && (a.p - b.p).len() < 0.034);
    sites
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wood_above_only_shades_the_covered_repens_blade() {
        let mut mesh = Mesh::default();
        let wood = Skin::new(2, V::UP);
        mesh.patch(1, 1, |u, v| {
            wood.v(V(u - 0.5, 1., v - 0.2), V::UP, u, v, 0.)
        });
        for (x, kind) in [(0., Stem::Repens), (2., Stem::Repens), (0., Stem::SuperRed)] {
            Blade {
                kind: Leaf::Pair(kind),
                reach: V(0.3, 0., 0.),
                width: 0.07,
                arch: 0.02,
                twist: 0.,
                age: 0.4,
                seed: 0.5,
            }
            .draw(&mut mesh, Node::root(V(x, 0., 0.)));
        }
        let original = mesh.vertices.clone();
        colour_repens(&mut mesh);
        for (v, mut prior) in mesh.vertices.iter().zip(original) {
            if v.material == 12. && v.tint.1 == -0.5 {
                if v.p.0 < 1. {
                    assert!(v.tint.0 > 0.75);
                } else {
                    assert!(v.tint.0 < 0.25);
                }
                prior.tint.0 = v.tint.0;
            }
            assert!(*v == prior);
        }
    }

    #[test]
    fn ribbon_and_foreground_blades_keep_distinct_outlines() {
        for kind in [Leaf::Ribbon, Leaf::Tenellus] {
            assert!(kind.profile(1.) < 0.001);
            assert!(kind.profile(0.4) > 0.8);
        }
        assert!(Leaf::Ribbon.profile(0.83) > 0.85);
        assert!(Leaf::Tenellus.profile(0.83) < 0.35);
        assert!(Leaf::Tenellus.material(0.).1 > Leaf::Ribbon.material(1.).1);
    }

    #[test]
    fn twisting_ribbons_keep_their_width_and_never_double_back_in_uv() {
        for reach in [V(0.25, 1., 0.), V(0.23, 0.38, 0.)] {
            let blade = Blade {
                kind: Leaf::Ribbon,
                reach,
                width: 0.027,
                arch: 0.34,
                twist: 1.3,
                age: 0.55,
                seed: 0.85,
            };
            let mut mesh = Mesh::default();
            blade.draw(&mut mesh, Node::root(on_bed(1., 2.)));
            let mut previous = -1.;
            for row in mesh.vertices.chunks_exact(3) {
                let t = row[1].uv[1];
                assert!(t > previous && t <= 1.);
                previous = t;
                if (0.45..0.84).contains(&t) {
                    let cross = row[2].p - row[0].p;
                    let axis = blade.tangent(t, blade.hook(reach.len()));
                    assert!(cross.unit().dot(axis.unit()).abs() < 0.001);
                    assert!((1.7..1.96).contains(&(cross.len() / blade.width)));
                }
            }
            assert_eq!(previous, 1.);
        }
    }

    #[test]
    fn arching_sword_has_a_narrow_petiole_and_a_fold_across_the_midrib() {
        let blade = Blade {
            kind: Leaf::Sword,
            reach: V(0.88, 0.54, 0.21),
            width: 0.22,
            arch: 0.34,
            twist: -0.62,
            age: 0.75,
            seed: 0.35,
        };
        let mut mesh = Mesh::default();
        let root = on_bed(0., 1.);
        blade.draw(&mut mesh, Node::root(root));
        let hook = blade.hook(blade.reach.len());
        assert!(blade.kind.profile(0.1) < 0.15);
        assert!(blade.kind.profile(0.57) > 0.95);
        let mut folded = false;
        for row in mesh.vertices.chunk_by(|a, b| a.uv[1] == b.uv[1]) {
            let t = row[0].uv[1];
            if !(0.42..0.85).contains(&t) {
                continue;
            }
            let axis = blade.tangent(t, hook).unit();
            let mid = blade.midrib(root, t, hook);
            let left = row.first().unwrap().p - mid;
            let right = row.last().unwrap().p - mid;
            assert!((row[row.len() / 2].p - mid).len() < 1e-5);
            assert!(left.dot(axis).abs() < 1e-5 && right.dot(axis).abs() < 1e-5);
            assert!(left.dot(right) < 0.);
            folded |= (left.unit() + right.unit()).len() > 0.2;
        }
        assert!(folded);
    }

    #[test]
    fn buried_crowns_find_nearby_sand_or_skip_without_shifting_the_next_plant() {
        let mut stone = Mesh::default();
        let skin = Skin::new(1, V::UP);
        let root = on_bed(-0.07, 0.);
        stone.patch(1, 1, |u, v| {
            skin.v(V(u - 1., root.1 + 0.2, v - 0.5), V::UP, u, v, 0.)
        });
        let map = super::super::rock::weather(&mut stone, 0, 0);
        let next = open_sand(&map, root, 1., 0.).unwrap();
        assert!(next.0 > 0.05 && next.0 - root.0 <= 0.27);
        assert_eq!(map.cover(next), 0.);
        assert_eq!(open_sand(&map, next, 1., 0.), Some(next));
        let mut draws = vec![];
        for (site, visible) in [(root, true), (on_bed(-0.5, 0.), false), (next, true)] {
            let mut mesh = Mesh::default();
            let mut rng = Rng::new(5);
            rosette(
                &mut mesh,
                &Planting {
                    rocks: Some(&map),
                    ..Planting::default()
                },
                &mut rng,
                site,
                1.,
                Leaf::Ribbon,
                7,
            );
            assert_eq!(!mesh.vertices.is_empty(), visible);
            draws.push(rng.f());
        }
        assert!(draws.windows(2).all(|pair| pair[0] == pair[1]));
    }

    #[test]
    fn a_blade_can_clear_a_rock_between_its_root_and_tip() {
        let mut mesh = Mesh::default();
        let skin = Skin::new(1, V::UP);
        mesh.patch(1, 1, |u, v| {
            skin.v(V(0.4 + 0.2 * u, 0.5, v - 0.5), V::UP, u, v, 0.)
        });
        let map = super::super::rock::weather(&mut mesh, 0, 0);
        let root = V::default();
        let mut blade = Blade {
            kind: Leaf::Ribbon,
            reach: V(1., 0.55, 0.),
            width: 0.03,
            arch: 0.08,
            twist: 0.,
            age: 0.5,
            seed: 0.2,
        };
        let length = blade.reach.len();
        let hook = blade.hook(length);
        assert!(map.cover(blade.midrib(root, 0.5, hook)) > 0.1);
        assert!(blade.clear_rock(root, &map));
        assert!((blade.reach.len() - length).abs() < 1e-5);
        for i in 0..=50 {
            assert_eq!(map.cover(blade.midrib(root, i as f32 / 50., hook)), 0.);
        }
    }

    #[test]
    fn a_crown_has_fixed_roots_and_distinct_leaf_responses() {
        let mut mesh = Mesh::default();
        let root = on_bed(0.3, 1.4);
        rosette(
            &mut mesh,
            &Planting::default(),
            &mut Rng::new(73),
            root,
            1.,
            Leaf::Sword,
            9,
        );
        let axis: Vec<_> = mesh.vertices.iter().filter(|v| v.uv[0] == 0.5).collect();
        let mut tips = Vec::new();
        let mut bases = Vec::new();
        let mut previous = 0.;
        for v in axis {
            assert_eq!(v.jaw_gill, [Node::root(root).phase, 0.]);
            if v.uv[1] == 0. {
                assert!(v.p.1 < sand_height(v.p.0, v.p.2));
                assert!(!bases.contains(&v.p));
                bases.push(v.p);
                assert_eq!(v.motion, 0.);
            } else {
                assert!(v.motion > previous);
            }
            if v.uv[1] == 1. {
                tips.push(v);
            }
            previous = v.motion;
        }
        assert_eq!(tips.len(), 9);
        assert_eq!(bases.len(), tips.len());
        assert!(tips.iter().any(|v| v.tint.0 < 0.18));
        assert!(tips.iter().any(|v| v.tint.0 > 0.70));
        assert!(
            tips.iter()
                .any(|v| (v.motion - tips[0].motion).abs() > 0.15)
        );
    }

    #[test]
    fn pearling_uses_sparse_repeatable_sites_on_the_moving_blades() {
        let mut mesh = Mesh::default();
        stem_patch(
            &mut mesh,
            &Planting::default(),
            &mut Rng::new(8),
            V(3., 0., -1.),
            0.37,
            1.7,
            Stem::Bacopa,
        );
        let sites = bubble_sites(&mesh.vertices);
        assert!(!sites.is_empty());
        assert!(sites.iter().all(|v| v.material == 12.
            && v.motion > v.jaw_gill[1]
            && v.jaw_gill[1] > 0.
            && mesh.vertices.contains(v)));
        let same_leaf = |a: &Vertex, b: &Vertex| a.jaw_gill == b.jaw_gill && a.tint == b.tint;
        assert!(sites.windows(2).any(|pair| same_leaf(&pair[0], &pair[1])));
        for pair in sites.windows(2) {
            if same_leaf(&pair[0], &pair[1]) {
                assert!((pair[0].p - pair[1].p).len() >= 0.034);
            }
        }
        // Moving the patch within the vertex buffer cannot shift its sites.
        let mut outside = mesh.vertices.clone();
        for v in &mut outside {
            v.p.2 += 4.;
        }
        assert!(bubble_sites(&outside).is_empty());
        outside.extend(mesh.vertices);
        assert!(bubble_sites(&outside) == sites);
    }

    #[test]
    fn super_red_has_distinct_pigment_without_moving_the_stand() {
        let grow = |variety| {
            let mut mesh = Mesh::default();
            stem_patch(
                &mut mesh,
                &Planting::default(),
                &mut Rng::new(8),
                V::default(),
                0.37,
                0.88,
                variety,
            );
            let roots: Vec<_> = mesh
                .vertices
                .iter()
                .filter(|v| v.material == 11. && v.uv == [0., 0.])
                .map(|v| v.p)
                .collect();
            let leaves: Vec<_> = mesh
                .vertices
                .iter()
                .filter(|v| v.material == 12.)
                .map(|v| v.tint.1)
                .collect();
            (roots, leaves)
        };
        let (roots, red) = grow(Stem::SuperRed);
        let (original, repens) = grow(Stem::Repens);
        assert_eq!(roots, original);
        assert!(!red.is_empty() && red.iter().all(|s| (-3.0..-2.0).contains(s)));
        assert!(!repens.is_empty() && repens.iter().all(|s| (-1.0..0.0).contains(s)));
    }

    #[test]
    fn each_leaf_pair_moves_with_its_own_stem_ring() {
        let mut mesh = Mesh::default();
        stem_patch(
            &mut mesh,
            &Planting::default(),
            &mut Rng::new(8),
            V::default(),
            0.37,
            1.5,
            Stem::SuperRed,
        );
        let mut rings = Vec::new();
        let mut bases = 0;
        for v in &mesh.vertices {
            if v.material == 11. && v.uv[0] == 0. {
                if v.uv[1] == 0. {
                    assert!(v.p.1 < sand_height(v.p.0, v.p.2));
                    assert_eq!(v.motion, 0.);
                } else {
                    rings.push(v);
                }
            } else if v.material == 12. && v.uv == [0.5, 0.] {
                let ring = rings[bases / 2];
                assert_eq!(v.jaw_gill, ring.jaw_gill);
                assert_eq!(v.motion, ring.motion);
                assert!((v.p - ring.p).len() < 0.01);
                bases += 1;
            }
        }
        assert!(!rings.is_empty());
        assert_eq!(rings.len() * 2, bases);
    }
}
