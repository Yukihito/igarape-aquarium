use super::{Geometry, Material};
use crate::{Vertex, abi, life};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    Scenery,
    Foliage,
    Pavement,
    Details,
    Animals,
    Translucent,
}

impl Material {
    // Second foliage page: static vertices interpolate sun and sky
    // transmission instead of sharing a single wind anchor per face.
    fn static_canopy(self, v: &Vertex) -> bool {
        self == Self::Sprig && v.uv[1] > 0.5
    }

    fn belongs_to(self, v: &Vertex, section: Section, exhibit: bool) -> bool {
        use Material::*;
        match self {
            Sprig => section == Section::Foliage,
            Pavement => section == Section::Pavement,
            // The bank reflects, loose chips on the road do not. The mounted
            // trilobite also has a single stone in its opaque draw.
            Stone => {
                if exhibit {
                    section == Section::Animals
                } else {
                    matches!(section, Section::Scenery | Section::Details)
                }
            }
            Grit | Litter | Manhole => section == Section::Details,
            Building | Bark | Butterbur | Pole | Steel | Cable | Porcelain | Enamel
            | Transformer | Curb | Soil | CutWood | ShootLeaf | Window | Railing | Laundry
            | Understorey | CrownLeaf | Twig => section == Section::Scenery,
            TailBlade | LobeBlade => section == Section::Translucent,
            Pikaia if v.uv[1] < 4. => section == Section::Translucent,
            Pikaia | Appendage | Eye | Trilobite | TrilobiteLimb | Cuticle | LobeRoot
            | TailRoot | DorsalPlate | SidePlate | Mouth => section == Section::Animals,
        }
    }
}

fn index(x: f32, limit: usize) -> bool {
    x >= 0. && x < limit as f32 && x.fract() == 0.
}

fn check_vertex(v: &Vertex, exhibit: bool) -> Result<(), &'static str> {
    let [u, w] = v.uv;
    let [joint, blend] = v.jaw_gill;
    if ![
        v.p.0, v.p.1, v.p.2, v.n.0, v.n.1, v.n.2, v.tint.0, v.tint.1, v.tint.2, u, w, v.motion,
        v.animal, joint, blend, v.material,
    ]
    .iter()
    .all(|x| x.is_finite())
    {
        return Err("non-finite vertex field");
    }
    let mat = Material::decode(v.material).ok_or("unknown or fractional material")?;
    let swimmers = if exhibit { 1 } else { life::SWIMMERS };
    let crawlers = if exhibit { 1 } else { abi::CRAWLERS };
    let id = v.animal;
    use Material::*;
    match mat {
        Pikaia => {
            if id != life::PREY_SLOT as f32 || !index(v.motion, swimmers) {
                return Err("Pikaia palette or prey ID");
            }
            if v.jaw_gill != [0.; 2]
                || !((-1.0..=1.0).contains(&w) || matches!(w, 2. | 3. | 4. | 5. | 6.))
            {
                return Err("Pikaia layer or joint");
            }
        }
        Trilobite | TrilobiteLimb | Eye if id >= life::SWIMMERS as f32 => {
            if !index(id - life::SWIMMERS as f32, crawlers) {
                return Err("trilobite ID");
            }
            if !index(joint, abi::PLATE_COUNT)
                || !(0.0..1.0).contains(&blend)
                || (blend > 0. && joint as usize + 1 >= abi::PLATE_COUNT)
            {
                return Err("trilobite plate or neighbour");
            }
            if mat == TrilobiteLimb {
                if !index(u, 2 * abi::TIPS + abi::PROBES) {
                    return Err("leg, gill or probe slot");
                }
                if v.jaw_gill != [life::limb_plate(u as usize) as f32, 0.] {
                    return Err("limb attached to wrong plate");
                }
                // Only the probes turn this coordinate into a node index.
                if u >= (2 * abi::TIPS) as f32 && !(0.0..=1.0).contains(&w) {
                    return Err("probe node weight");
                }
            }
        }
        Trilobite | TrilobiteLimb => return Err("trilobite ID"),
        Appendage | Eye | TailBlade | Cuticle | LobeRoot | LobeBlade | TailRoot | DorsalPlate
        | SidePlate | Mouth => {
            if !index(id, swimmers) {
                return Err("swimmer ID");
            }
            let base = life::COUNT + id as usize * life::SEGMENTS;
            // trunkTangent reads both neighbours even for a zero blend.
            if !index(joint - base as f32, life::SEGMENTS - 1) || !(0.0..=1.0).contains(&blend) {
                return Err("trunk joint outside swimmer's palette or invalid blend");
            }
            if mat == Appendage
                && (joint != base as f32
                    || blend != 0.
                    || !index(u, life::SEGMENTS + 1)
                    || !(0.0..=1.0).contains(&w)
                    || (u == life::SEGMENTS as f32 && w > 0.))
            {
                return Err("appendage bone or neighbour");
            }
            if mat == Mouth && v.motion != life::PREY_SLOT as f32 {
                return Err("mouth prey slot");
            }
        }
        _ => {
            let woody = matches!(mat, CrownLeaf | Twig)
                || (mat == Sprig && u < 0.5 && w > 0.25 && !mat.static_canopy(v));
            if id != -1. && !(woody && index(-1. - id, 16384)) {
                return Err("scenery references an animal");
            }
            if mat.static_canopy(v) {
                if v.motion != 0. || !v.jaw_gill.iter().all(|x| (0.0..=1.).contains(x)) {
                    return Err("invalid canopy transmission");
                }
            } else if mat.wind() {
                if !mat.wind_padding(v).is_finite() || v.motion.abs() > 1. {
                    return Err("wind displacement");
                }
            } else if mat != Pavement && v.jaw_gill != [0.; 2] {
                return Err("unexpected wind anchor or joint");
            }
        }
    }
    Ok(())
}

impl Geometry {
    pub(super) fn validate(&self, exhibit: bool) -> Result<(), String> {
        use Section::*;
        let r = self.ranges;
        let mesh = &self.mesh;
        let sections = [
            (Scenery, 0..r.foliage_start),
            (Foliage, r.foliage_start..r.pavement_start),
            (Pavement, r.pavement_start..r.details_start),
            (Details, r.details_start..r.animals_start),
            (Animals, r.animals_start..r.translucent_start),
            (Translucent, r.translucent_start..r.end),
        ];
        if r.end != mesh.indices.len() {
            return Err(format!("index count {} != {}", r.end, mesh.indices.len()));
        }
        for (section, range) in &sections {
            let absent = exhibit && !matches!(section, Animals | Translucent);
            if range.end > r.end
                || range.end % 3 != 0
                || range.start > range.end
                || range.is_empty() != absent
            {
                return Err(format!("{section:?}: invalid triangle range {range:?}"));
            }
        }
        for (i, v) in mesh.vertices.iter().enumerate() {
            check_vertex(v, exhibit).map_err(|why| {
                format!(
                    "vertex {i} material {} animal {}: {why}",
                    v.material, v.animal
                )
            })?;
        }
        for (section, range) in sections {
            for (i, tri) in mesh.indices[range.clone()].chunks_exact(3).enumerate() {
                let offset = range.start + 3 * i;
                if tri[0] == tri[1] || tri[1] == tri[2] || tri[2] == tri[0] {
                    return Err(format!(
                        "{section:?} at index {offset}: repeated vertex in {tri:?}"
                    ));
                }
                let get = |id: u32| {
                    mesh.vertices.get(id as usize).ok_or_else(|| {
                        format!("{section:?} at index {offset}: vertex {id} out of bounds")
                    })
                };
                let a = get(tri[0])?;
                let mat = Material::decode(a.material).expect("vertex already checked");
                if !mat.belongs_to(a, section, exhibit) {
                    return Err(format!("{section:?} at index {offset}: misplaced {mat:?}"));
                }
                for &id in &tri[1..] {
                    let b = get(id)?;
                    if a.material != b.material
                        || a.shore_pose_slot() != b.shore_pose_slot()
                        || mat.static_canopy(a) != mat.static_canopy(b)
                        || (mat == Material::Pikaia
                            && (a.motion != b.motion || !mat.belongs_to(b, section, exhibit)))
                    {
                        return Err(format!(
                            "{section:?} at index {offset}: mixed material, animal or layer, vertex {id}"
                        ));
                    }
                    if mat.wind() && !mat.static_canopy(a) && a.jaw_gill != b.jaw_gill {
                        return Err(format!(
                            "{section:?} at index {offset}: {mat:?} wind anchors disagree"
                        ));
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Mesh, V, abi::ShoreRanges};
    use Material::*;

    fn vertex(material: Material) -> Vertex {
        material.skin(V::UP).v(V::default(), V::UP, 0., 0., 0.)
    }

    #[test]
    fn packed_light_is_static_and_only_valid_on_woody_foliage() {
        let mut g = fixture();
        for (v, (sun, sky)) in g.mesh.vertices[3..6]
            .iter_mut()
            .zip([(0., 1.), (1., 0.), (0., 0.)])
        {
            v.uv = [0.1, 0.31];
            v.animal = crate::scene::branch_light(sun, sky);
            assert_eq!(v.shore_pose_slot(), -1.);
            let bits = (-1. - v.animal) as u32;
            assert_eq!(bits & 127, ((1. - sun) * 127.) as u32);
            assert_eq!(bits >> 7, ((1. - sky) * 127.) as u32);
        }
        g.validate(false).unwrap();
        let v = &mut g.mesh.vertices[3];
        for invalid in [-16385., -2.5, 0.] {
            v.animal = invalid;
            assert!(check_vertex(v, false).is_err());
        }
        v.animal = -2.;
        for uv in [[0.1, 0.15], [0.1, 0.55], [0.7, 0.31]] {
            v.uv = uv;
            assert!(check_vertex(v, false).is_err());
        }
    }

    // A tiny mesh lets each failure be isolated without rebuilding the street.
    fn fixture() -> Geometry {
        let mut mesh = Mesh::default();
        for mat in [Bark, Sprig, Pavement, Grit, Cuticle, LobeBlade] {
            let mut v = vertex(mat);
            if matches!(mat, Cuticle | LobeBlade) {
                v.animal = 0.;
                v.jaw_gill = [life::COUNT as f32, 0.];
            }
            for p in [V::default(), V::UP, V(1., 0., 0.)] {
                mesh.indices.push(mesh.vertices.len() as u32);
                mesh.vertices.push(Vertex { p, ..v });
            }
        }
        Geometry {
            mesh,
            ranges: ShoreRanges {
                foliage_start: 3,
                pavement_start: 6,
                details_start: 9,
                animals_start: 12,
                translucent_start: 15,
                end: 18,
            },
        }
    }

    #[test]
    fn reject_corrupt_ranges_and_faces_before_submission() {
        let valid = fixture();
        valid.validate(false).unwrap();
        let reject = |edit: fn(&mut Geometry), why: &str| {
            let mut g = fixture();
            edit(&mut g);
            let error = g.validate(false).unwrap_err();
            assert!(error.contains(why), "{error}");
        };
        reject(|g| g.ranges.foliage_start = 7, "range");
        reject(|g| g.ranges.pavement_start = 2, "range");
        reject(|g| g.ranges.end = 15, "count");
        reject(|g| g.mesh.indices[8] = 18, "out of bounds");
        reject(|g| g.mesh.indices[8] = 7, "repeated vertex");
        reject(|g| g.mesh.vertices[1].material = 99., "unknown");
        reject(|g| g.mesh.vertices[0].material = 2.5, "fractional");
        reject(|g| g.mesh.vertices[7].material = Building.raw(), "mixed");
        reject(|g| g.mesh.vertices[9].tint.2 = f32::NAN, "non-finite");
        reject(|g| g.mesh.vertices[3].jaw_gill[0] = 1., "wind anchors");
        reject(|g| g.mesh.vertices[4].motion = f32::INFINITY, "non-finite");
        reject(|g| g.mesh.vertices[12].animal = 0.5, "swimmer ID");
        reject(
            |g| g.mesh.vertices[15].jaw_gill[0] = (life::COUNT + life::SEGMENTS) as f32,
            "trunk joint",
        );
        // Move a whole triangle. Alignment, ordering and index bounds still hold.
        reject(
            |g| g.mesh.indices[12..].rotate_left(3),
            "misplaced LobeBlade",
        );
        reject(|g| g.mesh.indices[..6].rotate_left(3), "misplaced Sprig");
    }

    #[test]
    fn static_leaf_light_is_interpolated_but_never_mixed_with_wind() {
        let mut g = fixture();
        for v in &mut g.mesh.vertices[3..6] {
            v.uv[1] = 0.72;
        }
        g.mesh.vertices[3].jaw_gill = [0.9, 0.6];
        g.validate(false).unwrap();
        g.mesh.vertices[3].jaw_gill[1] = 1.1;
        assert!(
            g.validate(false)
                .unwrap_err()
                .contains("canopy transmission")
        );
        g.mesh.vertices[3].jaw_gill = [0.; 2];
        g.mesh.vertices[3].uv[1] = 0.24;
        assert!(g.validate(false).unwrap_err().contains("mixed material"));
    }

    #[test]
    fn reject_cross_species_and_neighbour_references() {
        let mut v = vertex(TrilobiteLimb);
        v.animal = life::SWIMMERS as f32;
        v.uv[0] = (2 * abi::TIPS + abi::PROBES) as f32;
        assert!(check_vertex(&v, false).is_err());
        v.uv[0] -= 1.;
        v.jaw_gill = [(abi::PLATE_COUNT - 1) as f32, 0.];
        check_vertex(&v, false).unwrap();
        v.uv[1] = 1.01;
        assert!(check_vertex(&v, false).is_err());
        v.uv[1] = 0.;
        v.jaw_gill[0] = 0.;
        assert!(check_vertex(&v, false).is_err());
        v.jaw_gill[0] = (abi::PLATE_COUNT - 1) as f32;
        v.jaw_gill[1] = 0.01;
        assert!(check_vertex(&v, false).is_err());
        v = vertex(Appendage);
        v.animal = 0.;
        v.jaw_gill[0] = life::COUNT as f32;
        v.uv = [life::SEGMENTS as f32, 0.];
        check_vertex(&v, true).unwrap();
        v.uv[1] = 0.1;
        assert!(check_vertex(&v, true).is_err());
        v.material = Mouth.raw();
        assert!(check_vertex(&v, true).is_err());
        v.motion = life::PREY_SLOT as f32;
        check_vertex(&v, true).unwrap();
        v = vertex(Pikaia);
        v.animal = life::PREY_SLOT as f32;
        v.motion = 1.;
        check_vertex(&v, false).unwrap();
        assert!(check_vertex(&v, true).is_err());
        v.motion = life::SWIMMERS as f32;
        assert!(check_vertex(&v, false).is_err());
    }

    #[test]
    fn wind_and_visibility_use_the_same_materials() {
        for &m in Material::ALL {
            let mut v = vertex(m);
            v.motion = 0.6;
            v.uv[1] = 1.;
            assert_eq!(m.wind(), m.wind_padding(&v) > 0., "{m:?}");
            assert_eq!(m.membrane(), matches!(m, TailBlade | LobeBlade));
        }
    }
}
