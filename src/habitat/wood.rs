//! Swept driftwood. Keep the centre lines and recursive RNG order shared
//! with the original layout, irrespective of the surface resolution.
use super::{Mesh, PI, Rng, Skin, TAU, V};

struct Limb {
    start: V,
    dir: V,
    side: V,
    phase: f32,
    radius: f32,
    fracture: f32,
}

// A worn root in the foreground. Both ends disappear into the sand.
// Keep the original flutes, weathering coordinates and broken fibres.
pub(super) fn fallen_root(mesh: &mut Mesh) {
    let root = Limb {
        start: V(2.96, 0., 2.28),
        dir: V(-1.78, 0., -0.23),
        side: V(-0.08, -0.065, -0.13),
        phase: -PI * 0.5,
        radius: 0.34,
        fracture: 0.83,
    };
    let start = mesh.vertices.len();
    root.sweep(mesh, &[], true);
    let (cols, rows) = root.resolution();
    for (i, v) in mesh.vertices[start..].iter_mut().enumerate() {
        let t = ((i / (cols + 1)) as f32 / rows as f32).min(1.);
        let V(x, y, z) = v.p;
        let bed = super::sand_height(x, z);
        v.p.1 = bed + 0.55 * y - 0.285 + 0.145 * t + 0.120 * (PI * t).sin().powi(6);
        // Static wood uses the spare pair for clearance and a fallen-root flag.
        v.jaw_gill = [v.p.1 - bed, 1.];
    }
    root.normals(mesh, start);
}

const TRUNK_DEPTH: u8 = 2;

// Stacked limbs leave room for plants underneath. Keep overlapping
// cross-sections in 3D, indexed by the patch of sand below them.
#[derive(Default)]
pub(super) struct Branches {
    cells: std::collections::HashMap<(i32, i32), Vec<(V, f32)>>,
}

impl Branches {
    // The longest ribbons sway by up to 0.28 (see swayPlant).
    const PADDING: f32 = 0.32;

    fn cell(x: f32) -> i32 {
        (x * 4.).floor() as i32
    }

    fn record(&mut self, limb: &Limb, mesh: &Mesh, first: usize) {
        let (cols, rows) = limb.resolution();
        for j in 0..=rows {
            let center = limb.center(j as f32 / rows as f32);
            let start = first + j * (cols + 1);
            // Include the ridges and the flared collars at forks.
            let radius = mesh.vertices[start..start + cols]
                .iter()
                .map(|v| (v.p - center).len())
                .fold(0., f32::max);
            let reach = radius + Self::PADDING;
            for x in Self::cell(center.0 - reach)..=Self::cell(center.0 + reach) {
                for z in Self::cell(center.2 - reach)..=Self::cell(center.2 + reach) {
                    self.cells.entry((x, z)).or_default().push((center, radius));
                }
            }
        }
    }

    pub(super) fn touches(&self, p: V, margin: f32) -> bool {
        debug_assert!(margin <= Self::PADDING);
        let key = (Self::cell(p.0), Self::cell(p.2));
        self.cells.get(&key).is_some_and(|rings| {
            rings.iter().any(|&(c, r)| {
                let d = p - c;
                d.dot(d) < (r + margin).powi(2)
            })
        })
    }

    pub(super) fn trunk(&mut self, mesh: &mut Mesh, rng: &mut Rng, start: V, dir: V, radius: f32) {
        limb(self, mesh, rng, start, dir, radius, TRUNK_DEPTH);
    }
}

fn limb(
    wood: &mut Branches,
    mesh: &mut Mesh,
    rng: &mut Rng,
    start: V,
    dir: V,
    radius: f32,
    depth: u8,
) -> Limb {
    let side = V(
        rng.range(-0.4, 0.4),
        rng.range(-0.28, 0.34),
        rng.range(-0.5, 0.5),
    ) * dir.len()
        * 0.35;
    let q = rng.range(0., TAU);
    let branch = Limb {
        start,
        dir,
        side,
        phase: q,
        radius,
        fracture: rng.f(),
    };
    let mut forks = Vec::new();
    let count = match depth {
        0 => 0,
        1 => 2,
        _ => 4,
    };
    for j in 0..count {
        let t = 0.19 + (j as f32 + rng.range(0., 0.40)) * if depth >= 2 { 0.19 } else { 0.32 };
        let v = V(
            dir.0 * rng.range(0.17, 0.57) + rng.range(-0.53, 0.53),
            rng.range(-0.04, 0.58) * dir.len(),
            dir.2 * 0.30 + rng.range(-0.7, 0.7),
        );
        let origin = branch.center(t);
        // Thin shoots on the inner bank end sooner. Shorten the whole
        // shoot before branching so all its forks stay attached.
        let inward = (1. - (origin.0 + v.0).abs() / 1.85).clamp(0., 1.);
        let v = if origin.1 > 1.3 {
            v * (1. - 0.88 * inward.sqrt())
        } else {
            v
        };
        let child_radius = radius * (1. - t) * rng.range(0.40, 0.67);
        forks.push(limb(wood, mesh, rng, origin, v, child_radius, depth - 1));
    }
    let first = mesh.vertices.len();
    branch.sweep(mesh, &forks, depth == TRUNK_DEPTH);
    wood.record(&branch, mesh, first);
    branch
}

impl Limb {
    fn center(&self, t: f32) -> V {
        self.start
            + self.dir * t
            + self.side * (PI * t).sin()
            + V(0.08, 0.12, 0.08)
                * ((t * TAU + self.phase).sin() - self.phase.sin())
                * self.dir.len()
                * 0.66
    }

    fn radius_at(&self, t: f32) -> f32 {
        // Some ends have snapped off quite thick, others wear down to a twig.
        let end = 0.09 + 0.23 * self.fracture;
        self.radius * ((1. - t).powf(0.81) * (1. - end) + end)
    }

    fn resolution(&self) -> (usize, usize) {
        if self.radius > 0.15 {
            (48, 90)
        } else if self.radius > 0.055 {
            (28, 52)
        } else {
            (14, 25)
        }
    }

    fn sweep(&self, mesh: &mut Mesh, forks: &[Limb], trunk: bool) {
        let (cols, rows) = self.resolution();
        // Measure the bulge and deflection of fibres at the actual emergence
        // of each fork. A shallow fork can run inside the trunk for some way.
        let mut sockets = Vec::new();
        for fork in forks {
            let steps = (fork.dir.len() / fork.radius * 1.7).ceil().clamp(8., 96.) as usize;
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                sockets.push((fork.center(t), fork.radius_at(t)));
            }
        }
        let first = mesh.vertices.len();
        let q = self.phase;
        let mut across = if self.dir.unit().1.abs() < 0.85 {
            V::UP
        } else {
            V(1., 0., 0.)
        };
        let mut last = self.start;
        let mut nearby = Vec::new();
        let mut length = 0.;
        let mut axis = V::UP;
        mesh.grid(cols, rows, |i, j| {
            let t = j as f32 / rows as f32;
            let center = self.center(t);
            let radius = self.radius_at(t);
            if i == 0 {
                // Discard sockets outside the reach of this entire ring.
                nearby.clear();
                nearby.extend(
                    sockets
                        .iter()
                        .copied()
                        .filter(|&(p, r)| (p - center).len() <= radius + 2.5 * r),
                );
                // Carry the previous cross-section through vertical tangents.
                axis = (self.center(t + 0.001) - self.center(t - 0.001)).unit();
                across = (across - axis * axis.dot(across)).unit();
                length += (center - last).len();
                last = center;
            }
            let theta = TAU * (i % cols) as f32 / cols as f32;
            let a = theta + 0.44 * t + 0.21 * (t * 6. + q).sin();
            let radial = across * a.cos() + axis.cross(across) * a.sin();
            let mut collar = 0.;
            let mut bend = 0.;
            for &(p, r) in &nearby {
                let d = center + radial * radius - p;
                let influence = (1. - d.dot(d) / (6.25 * r * r)).max(0.).powi(2) * r;
                if influence > collar {
                    collar = influence;
                    bend = d.dot(axis.cross(radial)) / r;
                }
            }
            // Long irregular flutes with a deeper channel on the worn face.
            let grain =
                theta + 0.14 * (7. * t + q + 2. * theta).sin() - 0.53 * bend * collar / radius;
            let furrow = (0.5 + 0.5 * (3. * grain + q + 1.7 * t).cos()).powi(8)
                * (0.62 + 0.38 * (5. * t - 2. * grain).sin());
            let profile = 1.
                + 0.105 * (2. * a + q).sin()
                + 0.065 * (5. * grain + q).sin()
                + 0.035 * (9. * grain - 3. * t).cos()
                - 0.19 * furrow;
            let flare = if trunk {
                0.
            } else {
                0.38 * (1. - length / (self.radius * 6.)).max(0.).powi(2)
            };
            let offset = radius * (profile + flare) + 0.78 * collar;
            // The last fibres break at different lengths along a sloping face.
            let chip = 0.52 * (a + q).cos()
                + 0.29 * (4. * theta + q).sin()
                + 0.18 * (9. * theta + q).cos();
            let split = chip * self.radius_at(1.) * t.powi(9);
            let pos = center + radial * offset + axis * split;
            // Material 2 uses tint.xy as seamless cross-grain coordinates,
            // tint.z for exposed end grain and UV for length and weathering.
            let width = self.radius * (1. - 0.59 * t);
            let skin = Skin::new(2, V(width * grain.cos(), width * grain.sin(), 0.));
            skin.v(
                pos,
                radial,
                length + split + q,
                furrow - 0.5 * collar / radius,
                0.,
            )
        });

        self.finish(mesh, first, axis, length);
    }

    fn normals(&self, mesh: &mut Mesh, first: usize) {
        let (cols, rows) = self.resolution();
        // Normals from the carved surface, including the wrap at the seam.
        let at = |i: usize, j: usize| first + j * (cols + 1) + i;
        for j in 0..=rows {
            for i in 0..=cols {
                let p = |x, y| mesh.vertices[at(x, y)].p;
                let around = p((i + 1) % cols, j) - p((i + cols - 1) % cols, j);
                let along = p(i, (j + 1).min(rows)) - p(i, j.saturating_sub(1));
                mesh.vertices[at(i, j)].n = around.cross(along).unit();
            }
        }
    }

    fn finish(&self, mesh: &mut Mesh, first: usize, axis: V, length: f32) {
        self.normals(mesh, first);
        let (cols, rows) = self.resolution();
        let at = |i: usize, j: usize| first + j * (cols + 1) + i;
        // Duplicate the rim for the change of normal at the fracture.
        let hub = mesh.vertices.len() as u32;
        let end = self.center(1.) - axis * (0.34 * self.radius_at(1.));
        mesh.vertices
            .push(Skin::new(2, V(0., 0., 1.)).v(end, axis, length + self.phase, 0., 0.));
        for i in 0..=cols {
            let mut v = mesh.vertices[at(i, rows)];
            v.tint.2 = 1.;
            v.n = (axis + v.n * 0.32).unit();
            mesh.vertices.push(v);
            if i < cols {
                let a = hub + 1 + i as u32;
                mesh.indices.extend([hub, a, a + 1]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upright_bend_has_continuous_seam_and_closed_fracture() {
        let mut mesh = Mesh::default();
        let branch = limb(
            &mut Branches::default(),
            &mut mesh,
            &mut Rng::new(741),
            V::default(),
            V(0.15, 2.2, -0.17),
            0.12,
            0,
        );
        let (cols, rows) = branch.resolution();
        let hub = (cols + 1) * (rows + 1);
        let vertices = &mesh.vertices;
        let mut previous = None;
        for ring in vertices[..hub].chunks_exact(cols + 1) {
            assert!(ring[0] == ring[cols]);
            let across = (ring[0].p - ring[cols / 2].p).unit();
            if let Some(last) = previous {
                assert!(across.dot(last) > 0.94);
            }
            previous = Some(across);
        }
        for i in 0..=cols {
            let end = vertices[hub + 1 + i];
            assert_eq!(end.p, vertices[rows * (cols + 1) + i].p);
            assert_eq!(end.tint.2, 1.);
        }
        assert_eq!(mesh.indices.len(), cols * (6 * rows + 3));
        assert!(vertices.iter().all(|v| (v.n.len() - 1.).abs() < 1e-4));
    }
}
