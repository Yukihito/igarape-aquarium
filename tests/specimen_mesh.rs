//! Exercise the public Rust entry points without a viewer, native bridge or textures.
use igarape::{
    life,
    scene::{self, Geometry, Material},
};

#[test]
fn specimen_triangles_reference_the_shared_pose_palette() {
    let scene = scene::specimen().unwrap();
    verify_layers(&scene, 1);
    let mesh = scene.mesh;
    let split = scene.ranges.translucent_start;
    let mut poses = life::Poses::default();
    life::Alarms::default().sample(&mut poses, 0.5);
    life::mounted(&mut poses, 0.5, life::Mount::Crossing);
    let palette: Vec<_> = poses.palette().collect();
    assert_eq!(palette.len(), life::POSE_COUNT);

    let mut referenced = [false; life::POSE_COUNT];
    for pass in [&mesh.indices[..split], &mesh.indices[split..]] {
        assert!(!pass.is_empty());
        assert_eq!(pass.len() % 3, 0);
        for &index in pass {
            let v = &mesh.vertices[index as usize];
            assert!(v.p.dot(v.p).is_finite() && v.n.dot(v.n).is_finite());
            assert!(Material::decode(v.material).unwrap().specimen());
            if v.animal == -1. {
                continue; // The stone under the trilobite.
            }
            let slot = v.animal as usize;
            assert_eq!(v.animal, slot as f32);
            assert!(palette[slot].center.iter().all(|x| x.is_finite()));
            referenced[slot] = true;
        }
    }
    // Anomalocaris, Olenoides and Pikaia all have indexed geometry.
    assert!(referenced[0] && referenced[life::SWIMMERS] && referenced[life::POSE_COUNT - 1]);
}

// A valid mesh could still have lost a whole draw. Check indexed triangles,
// including both parts of the prey and each swimmer's two translucent materials.
fn verify_layers(scene: &Geometry, swimmers: usize) {
    use Material::*;
    let r = scene.ranges;
    let mut layers = vec![[false; 5]; swimmers];
    for tri in scene.mesh.indices[r.animals_start..].chunks_exact(3) {
        let v = scene.mesh.vertices[tri[0] as usize];
        match Material::decode(v.material).unwrap() {
            Mouth => layers[v.animal as usize][0] = true,
            TailBlade => layers[v.animal as usize][1] = true,
            LobeBlade => layers[v.animal as usize][2] = true,
            Pikaia => layers[v.motion as usize][if v.uv[1] >= 4. { 3 } else { 4 }] = true,
            _ => {}
        }
    }
    assert!(layers.iter().all(|l| *l == [true; 5]), "{layers:?}");
}

#[test]
fn full_shore_has_the_expected_mirror_shadow_and_film_geometry() {
    use Material::*;
    let (scene, _) = scene::shore().unwrap();
    let r = scene.ranges;
    let mesh = &scene.mesh;
    verify_layers(&scene, life::SWIMMERS);
    let mut reflected = [false; Material::ALL.len()];
    let mut shadow = [false; Material::ALL.len()];
    let mut film = [false; Material::ALL.len()];
    let mut blended = [false; Material::ALL.len()];
    let mut animals = [false; life::COUNT];
    for (i, tri) in mesh.indices.chunks_exact(3).enumerate() {
        let v = mesh.vertices[tri[0] as usize];
        let m = Material::decode(v.material).unwrap();
        let k = m as usize;
        let pos = i * 3;
        if pos < r.pavement_start {
            reflected[k] = true;
        }
        if (pos < r.pavement_start || pos >= r.details_start) && !m.membrane() {
            shadow[k] = true;
        }
        if pos >= r.translucent_start {
            blended[k] = true;
            film[k] = m.membrane();
        }
        if v.animal >= 0. && m != Pikaia {
            animals[v.animal as usize] = true;
        }
    }
    assert!(animals.into_iter().all(|seen| seen));
    for &m in Material::ALL {
        let k = m as usize;
        let mirror = matches!(
            m,
            Building
                | Bark
                | Butterbur
                | Stone
                | Pole
                | Steel
                | Cable
                | Porcelain
                | Enamel
                | Transformer
                | Curb
                | Soil
                | Sprig
                | CutWood
                | ShootLeaf
                | Window
                | Railing
                | Laundry
                | Understorey
                | CrownLeaf
                | Twig
        );
        assert_eq!(reflected[k], mirror, "mirror {m:?}");
        assert_eq!(
            shadow[k],
            !matches!(m, Pavement | TailBlade | LobeBlade),
            "sun {m:?}"
        );
        assert_eq!(film[k], matches!(m, TailBlade | LobeBlade), "film {m:?}");
        assert_eq!(
            blended[k],
            matches!(m, TailBlade | LobeBlade | Pikaia),
            "blended {m:?}"
        );
    }
}
