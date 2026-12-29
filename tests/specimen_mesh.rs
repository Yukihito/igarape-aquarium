//! Exercise the public Rust entry points without a viewer, native bridge or textures.
use igarape::{life, mesh::Mesh};

#[test]
fn specimen_triangles_reference_the_shared_pose_palette() {
    let mut mesh = Mesh::default();
    let split = life::specimen(&mut mesh);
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
