//! Reject whole stretches of the original index buffer before vertex shading.
//! Keep submission order (especially transparent fins) and never cull the
//! simulation itself. A caster or a reflection may be behind the observer.
use super::{
    Frame, Mesh, State, V, abi,
    life::{COUNT, Poses, SWIMMERS},
    transfer,
};
use igarape::{abi::ShoreView, scene::Material};

#[derive(Clone, Copy)]
struct Bounds {
    center: V,
    half: V,
}

fn abs(v: V) -> V {
    V(v.0.abs(), v.1.abs(), v.2.abs())
}

fn xyz(v: [f32; 4]) -> V {
    V(v[0], v[1], v[2])
}

enum Location {
    Static(Bounds),
    Body(usize),
    Always,
}

impl Location {
    fn from_mesh(mesh: &Mesh, indices: &[u32]) -> Self {
        let first = mesh.vertices[indices[0] as usize].animal;
        let mut lo = V(f32::MAX, f32::MAX, f32::MAX);
        let mut hi = -lo;
        for &i in indices {
            let v = &mesh.vertices[i as usize];
            // Mixed blocks and the separately packed swimming prey are rare.
            let material = Material::decode(v.material).expect("validated shore mesh");
            if v.animal != first || material == Material::Pikaia {
                return Self::Always;
            }
            if first >= 0. {
                continue;
            }
            let pad = material.wind_padding(v);
            let p = v.p;
            lo = V(
                lo.0.min(p.0 - pad),
                lo.1.min(p.1 - pad),
                lo.2.min(p.2 - pad),
            );
            hi = V(
                hi.0.max(p.0 + pad),
                hi.1.max(p.1 + pad),
                hi.2.max(p.2 + pad),
            );
        }
        if first < 0. {
            Self::Static(Bounds {
                center: (lo + hi) * 0.5,
                half: (hi - lo) * 0.5,
            })
        } else if (first as usize) < COUNT {
            Self::Body(first as usize)
        } else {
            Self::Always
        }
    }

    fn bounds(&self, poses: &Poses) -> Option<Bounds> {
        match *self {
            Self::Always => None,
            Self::Static(b) => Some(b),
            Self::Body(i) => {
                let p = poses.body(i);
                // Include fully extended frontal appendages, fan, antennae
                // and walking legs even on a heavily pitched animal.
                let r = p.size * if i < SWIMMERS { 0.40 } else { 0.20 };
                Some(Bounds {
                    center: p.center,
                    half: V(r, r, r),
                })
            }
        }
    }
}

// Clip against full targets, including shadow texel snapping and mirror edges.
enum View {
    Sun {
        center: V,
        shear: V,
        span: f32,
    },
    Camera {
        eye: V,
        planes: [V; 4],
        mirror: bool,
    },
}

impl View {
    fn new(f: &Frame, pass: ShoreView) -> Self {
        if pass == ShoreView::Shadow {
            return Self::Sun {
                center: xyz(f.light_right),
                shear: xyz(f.light) / f.light[1],
                span: f.light_right[3],
            };
        }
        let y = xyz(f.forward) * f.up_tan[3];
        let x = y * f.right_aspect[3];
        let r = xyz(f.right_aspect);
        let u = xyz(f.up_tan);
        Self::Camera {
            eye: xyz(f.eye_time),
            planes: [x + r, x - r, y + u, y - u],
            mirror: pass == ShoreView::Mirror,
        }
    }
    fn visible(&self, bounds: Bounds) -> bool {
        let Bounds {
            mut center,
            mut half,
        } = bounds;
        match *self {
            Self::Sun {
                center: origin,
                shear,
                span,
            } => {
                let d = abs(center - origin - shear * center.1);
                let extent = half + abs(shear) * half.1;
                d.0 <= span + extent.0 + 0.001 && d.2 <= span + extent.2 + 0.001
            }
            Self::Camera {
                eye,
                planes,
                mirror,
            } => {
                if mirror {
                    if center.1 + half.1 < -0.001 {
                        return false;
                    }
                    center.1 = -center.1;
                } else {
                    // A submerged vertex may appear anywhere between its
                    // true depth and the water surface after refraction.
                    let extra = (-center.1 - half.1).max(0.) * 0.5;
                    center.1 += extra;
                    half.1 += extra;
                }
                planes
                    .iter()
                    .all(|&n| n.dot(center - eye) + abs(n).dot(half) >= -0.001)
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Visibility {
    index_count: usize,
    blocks: Vec<Location>,
    spans: Vec<[usize; 2]>,
}

// A block is a multiple of whole triangles. Pass boundaries need not
// coincide with block boundaries; always clip spans to the requested range.
const BLOCK: usize = 3 * 768;

impl Visibility {
    pub fn build(mesh: &Mesh) -> Self {
        let blocks = mesh
            .indices
            .chunks(BLOCK)
            .map(|indices| Location::from_mesh(mesh, indices))
            .collect();
        Self {
            index_count: mesh.indices.len(),
            blocks,
            spans: Vec::new(),
        }
    }

    fn collect(&mut self, view: View, poses: &Poses, start: usize, end: usize) -> &[[usize; 2]] {
        self.spans.clear();
        let mut cursor = start;
        for i in start / BLOCK..end.div_ceil(BLOCK) {
            if self.blocks[i]
                .bounds(poses)
                .is_some_and(|b| !view.visible(b))
            {
                if i * BLOCK > cursor {
                    self.spans.push([cursor, i * BLOCK]);
                }
                cursor = (i + 1) * BLOCK;
            }
        }
        if cursor < end {
            self.spans.push([cursor, end]);
        }
        &self.spans
    }
}

// Consume the half-open index ranges before the next callback on state.
// SAFETY: frame is readable and disjoint from state and out (native/scene.h).
#[unsafe(no_mangle)]
unsafe extern "C" fn shore_visible(
    state: *mut State,
    frame: *const Frame,
    pass: u32,
    start: usize,
    end: usize,
    out: *mut abi::Visible,
    capacity_bytes: usize,
) -> bool {
    let Ok(pass) = ShoreView::try_from(pass) else {
        return false;
    };
    if frame.is_null()
        || !frame.is_aligned()
        || start > end
        || !start.is_multiple_of(3)
        || !end.is_multiple_of(3)
    {
        return false;
    }
    let visible = |s: &mut State| {
        if end > s.visibility.index_count {
            return None;
        }
        let view = View::new(unsafe { &*frame }, pass);
        let spans = s.visibility.collect(view, &s.poses, start, end);
        Some(abi::Visible {
            spans: super::borrowed_data(spans),
            span_count: spans.len(),
        })
    };
    unsafe { transfer::write(state, out, capacity_bytes, visible) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_transfer_rejects_invalid_ranges_before_touching_scratch() {
        let mut s = State {
            visibility: Visibility {
                index_count: 6,
                blocks: vec![Location::Always],
                spans: vec![[3, 6]],
            },
            ..Default::default()
        };
        let f = frame();
        transfer::rejects_invalid_output(|ptr, n| unsafe {
            shore_visible(&mut s, &f, ShoreView::World as u32, 0, 6, ptr, n)
        });
        let mut result = abi::Visible {
            spans: std::ptr::null(),
            span_count: usize::MAX,
        };
        let bytes = size_of::<abi::Visible>();
        let world = ShoreView::World as u32;
        for (pass, start, end) in [
            (3, 0, 6),
            (u32::MAX, 0, 6),
            (world, 3, 0),
            (world, 0, 9),
            (world, 1, 6),
            (world, 0, 5),
        ] {
            assert!(!unsafe { shore_visible(&mut s, &f, pass, start, end, &mut result, bytes) });
            assert_eq!(result.span_count, usize::MAX);
        }
        assert_eq!(s.visibility.spans, [[3, 6]]);
        for view in [ShoreView::Shadow, ShoreView::Mirror, ShoreView::World] {
            assert_eq!(ShoreView::try_from(view as u32), Ok(view));
            assert!(unsafe { shore_visible(&mut s, &f, view as u32, 0, 6, &mut result, bytes) });
            assert_eq!(result.span_count, 1);
            assert_eq!(unsafe { *result.spans }, [0, 6]);
        }
        assert!(unsafe { shore_visible(&mut s, &f, world, 3, 3, &mut result, bytes) });
        assert_eq!(result.span_count, 0);
        assert!(result.spans.is_null());
    }

    fn frame() -> Frame {
        Frame {
            eye_time: [0., 0.1, 0., 0.],
            right_aspect: [1., 0., 0., 1.],
            forward: [0., 0., -1., 1.],
            up_tan: [0., 1., 0., 0.5],
            light: [-1., 1., 0., 0.],
            light_right: [0., 0., 0., 1.],
            ..Frame::default()
        }
    }

    #[test]
    fn reflections_refraction_and_cast_shadows_have_independent_bounds() {
        let at = |center| Bounds {
            center,
            half: V(0.01, 0.01, 0.01),
        };
        let f = frame();
        let world = View::new(&f, ShoreView::World);
        let mirror = View::new(&f, ShoreView::Mirror);
        let sun = View::new(&f, ShoreView::Shadow);
        let submerged = at(V(0., -0.29, -0.4));
        assert!(world.visible(submerged));
        assert!(!mirror.visible(submerged));
        let pole = at(V(-5., 5., 0.));
        assert!(!world.visible(pole));
        assert!(sun.visible(pole));
        let mut down = f;
        down.forward = [0., -1., 0., 1.];
        down.up_tan = [0., 0., -1., 0.5];
        let overhead = at(V(0., 3., 0.));
        assert!(!View::new(&down, ShoreView::World).visible(overhead));
        assert!(View::new(&down, ShoreView::Mirror).visible(overhead));
    }

    #[test]
    fn preserve_partial_blocks_and_merge_adjacent_visible_runs() {
        let mut v = Visibility {
            blocks: vec![
                Location::Always,
                Location::Body(0),
                Location::Always,
                Location::Always,
            ],
            ..Visibility::default()
        };
        let mut poses = Poses::default();
        let end = 3 * BLOCK + 6;
        poses.swimmers[0].size = 1.;
        poses.swimmers[0].center = V(0., 0., 5.);
        assert_eq!(
            v.collect(View::new(&frame(), ShoreView::World), &poses, 3, end),
            &[[3, BLOCK], [2 * BLOCK, end]]
        );
        assert!(
            v.collect(
                View::new(&frame(), ShoreView::World),
                &poses,
                BLOCK + 3,
                BLOCK + 9
            )
            .is_empty()
        );
        poses.swimmers[0].center = V(0.7, 0., -1.);
        assert_eq!(
            v.collect(View::new(&frame(), ShoreView::World), &poses, 3, end),
            &[[3, end]]
        );
    }
}
