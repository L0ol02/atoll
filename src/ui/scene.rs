//! The opening animation and the slow sea behind the cards.
use super::{
    glyph::{sweep, REEF},
    mascot,
    paint::{rect, Painter},
    theme::*,
};
use crate::{
    mascot::Look,
    motion::{ease, phase, pop},
};
use std::f32::consts::TAU;

/// Length of the opening, in seconds.
pub const OPENING: f32 = 1.2;
const FALL: f32 = 0.22;
const FLAT: f32 = 0.30;
const TRAVEL: f32 = 0.62;
/// Seconds for a wave to cross the window.
const CROSSING: f32 = 26.0;
const WAVES: usize = 9;

/// How far the parts of the window have appeared, `order` after `order`.
pub fn entrance(opening: f32, order: usize) -> f32 {
    let start = 0.60 + order as f32 * 0.07;
    ease(phase(opening, start, start + 0.32))
}
/// Where the atoll rests, beside the headline.
pub fn home(width: f32) -> (f32, f32) {
    (width - 168.0, 122.0)
}
pub struct Scene {
    pub width: f32,
    pub height: f32,
    /// Seconds the sea has been moving.
    pub time: f32,
    /// Seconds since the opening started, up to `OPENING`.
    pub opening: f32,
    /// Seconds since something was installed, for one bright wave.
    pub pulse: Option<f32>,
    pub accent: u32,
    /// The mascot, in place of the plain reef.
    pub mascot: Option<Look>,
}
impl Scene {
    pub fn draw(&self, p: &mut Painter) {
        let settled = ease(phase(self.opening, TRAVEL, OPENING));
        let start = (self.width / 2.0, self.height * 0.46);
        let home = home(self.width);
        let center = (
            start.0 + (home.0 - start.0) * settled,
            start.1 + (home.1 - start.1) * settled,
        );
        let light = ease(phase(self.opening, FALL, 0.9));
        self.sea(p, center, light);
        let size = 1.55 - 0.55 * settled;
        if let Some(look) = &self.mascot {
            mascot::draw(p, look, center, mascot::SIDE * size);
        } else {
            self.reef(p, center, size);
            self.island(p, center, size);
        }
    }
    fn sea(&self, p: &mut Painter, center: (f32, f32), light: f32) {
        let (w, h) = (self.width, self.height);
        let turn = |seconds: f32, offset: f32| ((self.time / seconds + offset) * TAU).sin();
        p.opacity = light;
        let drift = (
            center.0 + 26.0 * turn(31.0, 0.0),
            center.1 + 14.0 * turn(23.0, 0.2),
        );
        p.glow(drift, w * 0.46, h * 0.52, wash(DEEP, 0.20));
        let low = (
            w * (0.16 + 0.05 * turn(37.0, 0.4)),
            h * (0.98 + 0.04 * turn(29.0, 0.1)),
        );
        p.glow(low, w * 0.52, h * 0.55, wash(self.accent, 0.12));
        let far = (
            w * (0.92 + 0.04 * turn(41.0, 0.7)),
            h * (1.02 + 0.05 * turn(27.0, 0.5)),
        );
        p.glow(far, w * 0.36, h * 0.42, wash(DEEP, 0.10));
        let reach = (w * w + h * h).sqrt();
        for i in 0..WAVES {
            let travel = (self.time / CROSSING + i as f32 / WAVES as f32).fract();
            let fade = phase(travel, 0.0, 0.12) * (1.0 - travel).powf(1.4);
            // At the start the first waves run out from where the drop fell.
            let radius = (96.0 + (reach - 96.0) * travel) * (0.25 + 0.75 * light);
            let color = mix(LAGOON, self.accent, travel * 1.6);
            self.wave(p, center, radius, i as f32, wash(color, 0.17 * fade), 1.3);
        }
        if let Some(age) = self.pulse {
            let travel = ease(phase(age, 0.0, 1.6));
            let color = wash(LAGOON, 0.5 * (1.0 - travel));
            self.wave(p, center, 90.0 + reach * 0.8 * travel, 0.0, color, 2.0);
        }
        let splash = phase(self.opening, FALL, 0.85);
        if splash > 0.0 && splash < 1.0 {
            p.opacity = 1.0;
            let color = wash(LAGOON, 0.55 * (1.0 - splash));
            self.wave(p, center, 24.0 + 420.0 * ease(splash), 2.0, color, 1.6);
        }
        p.opacity = 1.0;
    }
    /// One closed line around the atoll, slightly uneven like a real shore.
    fn wave(&self, p: &Painter, center: (f32, f32), radius: f32, seed: f32, color: u32, pen: f32) {
        const POINTS: usize = 56;
        if color >> 24 == 0 {
            return;
        }
        let sway = self.time / 30.0 * TAU;
        let points: [(f32, f32); POINTS] = std::array::from_fn(|i| {
            let a = i as f32 / POINTS as f32 * TAU;
            let uneven = 0.030 * (3.0 * a + seed * 1.7 + sway).sin()
                + 0.018 * (5.0 * a - seed * 2.3 - sway).sin()
                + 0.010 * (8.0 * a + seed).sin();
            let r = radius * (1.0 + uneven);
            (center.0 + r * a.cos(), center.1 + r * 0.56 * a.sin())
        });
        p.curve(&points, true, color, pen);
    }
    fn reef(&self, p: &mut Painter, center: (f32, f32), size: f32) {
        let turn = self.time / 90.0 * TAU;
        let breath = 1.0 + 0.012 * (self.time / 11.0 * TAU).sin();
        let lagoon = pop(phase(self.opening, FLAT, TRAVEL));
        if lagoon <= 0.0 {
            return;
        }
        let (rx, ry) = (92.0 * size * lagoon * breath, 50.0 * size * lagoon * breath);
        p.glow(center, rx * 1.05, ry * 1.05, wash(LAGOON, 0.30));
        for (i, (from, to)) in REEF.into_iter().enumerate() {
            let shown = pop(phase(
                self.opening,
                FLAT + 0.04 * i as f32,
                TRAVEL + 0.04 * i as f32,
            ));
            if shown <= 0.0 {
                continue;
            }
            let middle = (from + to) / 2.0 + turn;
            let half = (to - from) / 2.0 * shown.min(1.0);
            // Drawn in short pieces, lighter towards the far shore as in the logo.
            let pieces = 7;
            let points = |n: usize| middle - half + 2.0 * half * n as f32 / pieces as f32;
            for n in 0..pieces {
                let a = (points(n) + points(n + 1)) / 2.0;
                let color = mix(LAGOON, DEEP, 0.5 + 0.5 * a.sin());
                let arc = sweep(center, rx, ry, points(n), points(n + 1));
                p.curve(&arc, false, color, 13.0 * size * (0.86 + 0.14 * a.sin()));
            }
        }
    }
    /// The drop that falls, flattens and becomes the island in the lagoon.
    fn island(&self, p: &mut Painter, center: (f32, f32), size: f32) {
        let now = self.opening;
        let (w, h, y) = if now < FALL {
            let fall = (now / FALL).powi(2);
            (15.0, 15.0 + 16.0 * fall, -20.0 + (center.1 + 20.0) * fall)
        } else if now < FLAT {
            let flat = ease(phase(now, FALL, FLAT));
            (15.0 + 41.0 * flat, 31.0 - 20.0 * flat, center.1)
        } else {
            let open = pop(phase(now, FLAT, TRAVEL));
            (56.0 - 12.0 * open, 11.0 + 7.0 * open, center.1)
        };
        let settle = phase(now, FLAT, TRAVEL);
        let bob = 1.6 * (self.time / 7.0 * TAU).sin() * settle;
        let grow = 1.0 + (size - 1.0) * settle;
        let (w, h) = (w * grow, h * grow);
        let y = y + bob;
        if settle > 0.0 {
            // Its shadow on the water.
            p.ellipse(
                (center.0, center.1 + h * 0.62),
                w * 0.5,
                h * 0.26,
                wash(0x02201e, 0.55 * settle),
            );
        }
        p.fill(
            rect(center.0 - w / 2.0, y - h / 2.0, w, h),
            w.min(h) * 0.46,
            WHITE,
        );
    }
}
