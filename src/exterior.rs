//! The room camera is independent of the live tank/portrait camera. Keep
//! tracking the latter while outside so returning needs no reacquisition.
use crate::math::V;

pub(crate) struct Exterior {
    yaw: f32,
    pitch: f32,
    zoom: f32,
    pan: [f32; 2],
}

impl Default for Exterior {
    fn default() -> Self {
        Self {
            yaw: 0.,
            pitch: 0.105,
            zoom: 1.,
            pan: [0.; 2],
        }
    }
}

impl Exterior {
    // Keep the whole tank inside the renderer's 50-unit far plane. Zoom
    // optically so even at maximum magnification we stay outside the glass.
    pub const DISTANCE: f32 = 35.;
    pub fn orbit(&mut self, dx: f32, dy: f32, zoom: f32) {
        self.yaw = (self.yaw - dx * 0.0035).clamp(-0.84, 0.84);
        self.pitch = (self.pitch + dy * 0.0027).clamp(-0.035, 0.39);
        self.zoom = (self.zoom * (zoom * 0.018).exp()).clamp(0.53, 1.24);
    }
    pub fn pan(&mut self, x: f32, y: f32) {
        let scale = self.zoom;
        self.pan[0] = (self.pan[0] + x * scale).clamp(-0.3, 0.3);
        self.pan[1] = (self.pan[1] + y * scale).clamp(-0.17, 0.17);
    }
    pub fn look(&self, aspect: f32) -> (V, f32, f32, f32) {
        let (s, c) = self.yaw.sin_cos();
        let (e, k) = self.pitch.sin_cos();
        let scale = 2. * Self::DISTANCE * self.tan(aspect) / self.zoom;
        let x = (self.pan[0] * scale).clamp(-6., 6.);
        let y = (self.pan[1] * scale).clamp(-3.4, 3.4);
        let center = V(0., 2.35, -1.5) + V(c, 0., -s) * x + V(-s * e, k, -c * e) * y;
        (center, self.yaw, self.pitch, Self::DISTANCE)
    }
    pub fn tan(&self, aspect: f32) -> f32 {
        // Reserve horizontal space for the projected front corners during
        // a turn, and vertical space for the pendant in a wide window.
        // The closest bottom corner moves down faster than the far rim
        // moves up as the camera rises. Leave headroom even on ultrawide.
        let vertical = 0.266 + 0.46 * (self.pitch - 0.105).max(0.);
        vertical.max((0.458 + 0.035 * self.yaw.sin().powi(2)) / aspect) * self.zoom
    }
}
