//! Extend the Windows upload with the signed distance to just the kerbs.
//! Keep the simulation and the first two channels byte-for-byte unchanged.
use super::{HEIGHT, Material, Mesh, V, WIDTH, Waterline, raster};

const UNIT: f32 = 0.0002;
const BAND: f32 = 127. * UNIT;

fn section(face: [V; 3]) -> Option<(V, V)> {
    let mut hits = [(0, 1), (1, 2), (2, 0)].into_iter().filter_map(|(i, j)| {
        let (a, b) = (face[i], face[j]);
        ((a.1 > 0.) != (b.1 > 0.)).then(|| a.lerp(b, -a.1 / (b.1 - a.1)))
    });
    let (a, b) = (hits.next()?, hits.next()?);
    ((b - a).len() > 1e-6).then_some((a, b))
}

fn span(a: f32, b: f32, count: usize) -> std::ops::Range<usize> {
    let offset = 0.5 * count as f32 - 0.5;
    let lo = ((a.min(b) - BAND) * 100. + offset).ceil() as usize;
    let hi = ((a.max(b) + BAND) * 100. + offset).floor() as usize;
    lo..(hi + 1).min(count)
}

fn imprint(pixels: &mut [[u8; 4]], face: [V; 3]) {
    let Some((a, b)) = section(face) else { return };
    let n = (face[1] - face[0]).cross(face[2] - face[0]).unit();
    // A nearly horizontal broken top should not act like a vertical wall.
    let strength = (255. * (1. - n.1 * n.1)).round() as u8;
    let axis = b - a;
    for z in span(a.2, b.2, HEIGHT) {
        for x in span(a.0, b.0, WIDTH) {
            let q = V(
                (x as f32 + 0.5 - WIDTH as f32 * 0.5) * 0.01,
                0.,
                (z as f32 + 0.5 - HEIGHT as f32 * 0.5) * 0.01,
            ) - a;
            let t = (q.dot(axis) / axis.dot(axis)).clamp(0., 1.);
            let distance = (q - axis * t).len();
            let px = &mut pixels[z * WIDTH + x];
            let code = 128u8.saturating_add((distance / UNIT).round() as u8);
            if code < px[2] {
                px[2] = code;
                px[3] = strength;
            }
        }
    }
}

impl Waterline {
    pub fn windows_pixels(&self, mesh: &Mesh, scenery_end: usize) -> Vec<[u8; 4]> {
        assert_eq!(self.pixels.len(), WIDTH * HEIGHT);
        let mut pixels: Vec<_> = self.pixels.iter().map(|&[r, g]| [r, g, 255, 0]).collect();
        let mut inside = vec![0; pixels.len()];
        for face in mesh.indices[..scenery_end].chunks_exact(3) {
            if Material::decode(mesh.vertices[face[0] as usize].material) != Some(Material::Curb) {
                continue;
            }
            let points = [0, 1, 2].map(|i| mesh.vertices[face[i] as usize].p);
            raster(&mut inside, points, false);
            imprint(&mut pixels, points);
        }
        // Use the projected solid for the sign, independent of winding.
        for (px, solid) in pixels.iter_mut().zip(inside) {
            if solid != 0 {
                px[2] = 128 - (px[2] - 128);
            }
        }
        pixels
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_intersecting_faces_leave_a_line() {
        let a = V(0., 0., 0.);
        let b = V(1., 0., 0.);
        assert!(section([a, b, V::UP]).is_some());
        assert!(section([a, V::UP, b + V::UP]).is_none());
        assert!(section([a - V::UP, b - V::UP, a]).is_none());
    }

    #[test]
    fn signed_distance_recovers_the_face_between_cells_without_closing_the_breach() {
        let mut m = Mesh::default();
        super::super::super::verge::shoulder(&mut m, 1.);
        let water = super::super::build(&m, m.indices.len());
        let pixels = water.windows_pixels(&m, m.indices.len());
        assert!(
            pixels
                .iter()
                .zip(water.pixels())
                .all(|(p, old)| p[..2] == old[..])
        );
        let sample = |x: usize, z: usize| pixels[(HEIGHT / 2 - z) * WIDTH + WIDTH / 2 + x];
        // The face is at x=4.399, between samples at 4.395 and 4.405.
        assert_eq!(&sample(439, 270)[2..], &[148, 255]);
        assert_eq!(&sample(440, 270)[2..], &[98, 255]);
        assert_eq!(&sample(439, 500)[2..], &[255, 0]);
        assert!((420..460).any(|x| sample(x, 594)[3] > 0));
    }
}
