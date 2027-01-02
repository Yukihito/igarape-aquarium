//! Static distribution lines and their supports, in the same sheared light
//! space as widePosition. Only the pavement receives this extension. The
//! hardware on the verges is above any pavement it projects onto here.
use super::{Mesh, V};
use igarape::scene::Material;

// Projected bounds in metres: X [-8,48), Z [-48,64). The long axis runs
// uphill; leave space on the right for the final span around the bend.
const WIDTH: usize = 56 * 32;
const HEIGHT: usize = 112 * 32;
const SUB: usize = 4;

fn project(p: V, sun: V) -> [f32; 2] {
    let scale = (32 * SUB) as f32;
    [
        (p.0 - p.1 * sun.0 / sun.1 + 8.) * scale,
        (p.2 - p.1 * sun.2 / sun.1 + 48.) * scale,
    ]
}

// Half-open scanlines at subpixel centres. OR the coverage of both sides
// of each tube and all the overlaps before resolving the 16 samples.
fn cover(mask: &mut [u16], triangle: [[f32; 2]; 3]) {
    let mut points = triangle;
    points.sort_unstable_by(|a, b| a[1].total_cmp(&b[1]));
    let [top, mid, bottom] = points;
    let pixel = |v: f32| (v - 0.5).ceil() as usize;
    for y in pixel(top[1])..pixel(bottom[1]).min(HEIGHT * SUB) {
        let t = y as f32 + 0.5;
        let cross =
            |a: [f32; 2], b: [f32; 2]| pixel(a[0] + (t - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
        let a = cross(top, bottom);
        let b = if t < mid[1] {
            cross(top, mid)
        } else {
            cross(mid, bottom)
        };
        for x in a.min(b)..a.max(b).min(WIDTH * SUB) {
            mask[y / SUB * WIDTH + x / SUB] |= 1 << ((y % SUB) * SUB + x % SUB);
        }
    }
}

fn casts(mat: f32) -> bool {
    use Material::*;
    matches!(
        Material::decode(mat),
        Some(Pole | Steel | Cable | Porcelain | Enamel | Transformer)
    )
}

pub(super) fn bake(mesh: &Mesh, end: usize, sun: V) -> Vec<u8> {
    let mut mask = vec![0; WIDTH * HEIGHT];
    for tri in mesh.indices[..end].chunks_exact(3) {
        if casts(mesh.vertices[tri[0] as usize].material) {
            cover(
                &mut mask,
                [0, 1, 2].map(|i| project(mesh.vertices[tri[i] as usize].p, sun)),
            );
        }
    }
    mask.into_iter()
        .map(|bits| ((bits.count_ones() * 255 + 8) / 16) as u8)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ends_of_every_cable_fit_and_leave_a_trace() {
        let (scene, _) = igarape::scene::shore().unwrap();
        let sun = crate::camera::sun();
        let shadow = bake(&scene.mesh, scene.ranges.foliage_start, sun);
        let mut hill = false;
        let mut bend = false;
        for v in &scene.mesh.vertices {
            if v.material != Material::Cable.raw() {
                continue;
            }
            let [u, v] = project(v.p, sun);
            let (x, y) = (u as usize / SUB, v as usize / SUB);
            assert!((1..WIDTH - 1).contains(&x) && (1..HEIGHT - 1).contains(&y));
            // A vertex can sit on the outside of a tube at a pixel edge.
            assert!(
                (y - 1..=y + 1).any(|j| { (x - 1..=x + 1).any(|i| shadow[j * WIDTH + i] != 0) }),
                "missing shadow at {x}, {y}"
            );
            hill |= y > (48 + 60) * 32;
            bend |= x > (8 + 30) * 32;
        }
        assert!(hill && bend);
    }

    #[test]
    fn thin_overlapping_faces_share_coverage() {
        let mut m = [0; 2];
        let a = [[1., 0.], [2., 0.], [1., 4.]];
        cover(&mut m, a);
        cover(&mut m, [[2., 0.], [1., 4.], [2., 4.]]);
        cover(&mut m, a);
        assert_eq!(m, [0x2222, 0]);
    }

    #[test]
    fn slope_and_caster_have_the_same_light_coordinate() {
        let sun = crate::camera::sun();
        let road = V(0.3, 1.8, 30.);
        let high = project(road + sun * 8., sun);
        let low = project(road, sun);
        for i in 0..2 {
            assert!((high[i] - low[i]).abs() < 0.002);
        }
    }
}
