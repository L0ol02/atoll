//! Movement: damped springs solved exactly, so the frame rate does not change the path.

/// A value that follows a target and stops exactly on it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spring {
    pub at: f32,
    pub to: f32,
    speed: f32,
}
impl Spring {
    pub fn new(at: f32) -> Self {
        Self {
            at,
            to: at,
            speed: 0.0,
        }
    }
    pub fn jump(&mut self, to: f32) {
        *self = Self::new(to);
    }
    pub fn moving(&self) -> bool {
        self.at != self.to || self.speed != 0.0
    }
    /// `damping` 1 never overshoots; lower values bounce a little.
    pub fn step(&mut self, dt: f32, ms: f32, damping: f32) {
        if !self.moving() {
            return;
        }
        let omega = 6000.0 / ms.max(1.0);
        let gap = self.at - self.to;
        let decay = (-damping * omega * dt).exp();
        let (gap, speed) = if damping >= 0.999 {
            let slope = self.speed + omega * gap;
            (
                (gap + slope * dt) * decay,
                (self.speed - omega * slope * dt) * decay,
            )
        } else {
            let wave = omega * (1.0 - damping * damping).sqrt();
            let side = (self.speed + damping * omega * gap) / wave;
            let (sin, cos) = (wave * dt).sin_cos();
            (
                decay * (gap * cos + side * sin),
                decay
                    * ((side * wave - gap * damping * omega) * cos
                        - (gap * wave + side * damping * omega) * sin),
            )
        };
        (self.at, self.speed) = (self.to + gap, speed);
        if gap.abs() < 0.002 && speed.abs() < 0.05 {
            self.jump(self.to);
        }
    }
}
/// Progress of a phase between two instants, from 0 to 1.
pub fn phase(now: f32, from: f32, to: f32) -> f32 {
    ((now - from) / (to - from)).clamp(0.0, 1.0)
}
pub fn mix(from: f32, to: f32, share: f32) -> f32 {
    from + (to - from) * share
}
/// Leaves and lands softly.
pub fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}
/// Leaves fast and lands softly.
pub fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}
/// Lands with one small overshoot.
pub fn pop(t: f32) -> f32 {
    let u = t.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.2 * u.powi(3) + 1.2 * u.powi(2)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn springs_ignore_the_frame_rate_and_settle() {
        for damping in [1.0, 0.8] {
            let run = |hz: usize| {
                let mut s = Spring {
                    to: 1.0,
                    ..Default::default()
                };
                (0..hz / 10).for_each(|_| s.step(1.0 / hz as f32, 280.0, damping));
                s.at
            };
            assert!((run(240) - run(60)).abs() < 0.001);
            let mut s = Spring {
                to: 5.0,
                ..Default::default()
            };
            (0..120).for_each(|_| s.step(1.0 / 60.0, 280.0, damping));
            assert!(!s.moving() && s.at == 5.0);
        }
    }
    #[test]
    fn curves_start_and_end_in_place() {
        for curve in [ease, pop, smooth] {
            assert!(curve(0.0).abs() < 0.001 && (curve(1.0) - 1.0).abs() < 0.001);
        }
        assert_eq!(
            (phase(5.0, 10.0, 20.0), phase(15.0, 10.0, 20.0)),
            (0.0, 0.5)
        );
    }
}
