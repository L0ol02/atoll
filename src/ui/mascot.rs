//! Draws the mascot on its 256 × 256 grid, with the origin in the centre.
use super::paint::{Painter, Shade};
use crate::{
    mascot::{Eyes, Look, Sign, State},
    motion::{phase, smooth},
};
use std::f32::consts::TAU;

/// Side of the grid beside the headline, in logical units.
pub const SIDE: f32 = 168.0;
const CORE: u32 = 0xff113938;
const EYES: u32 = 0xffbcfff3;
const TINT: u32 = 0xff8fffe6;
const STAR: u32 = 0xffffe985;
const ALARM: u32 = 0xfffa5267;
const TRACK: u32 = 0xff465472;
/// The light on the ring falls from above.
const RING: Shade = Shade {
    from: (-38.0, -93.0),
    to: (37.0, 86.0),
    colors: (TINT, 0xff15baad),
};

/// Whether a point is on the mascot when it rests at `center`.
pub fn covers(center: (f32, f32), x: f32, y: f32) -> bool {
    let unit = SIDE / 256.0;
    let (x, y) = ((x - center.0) / unit / 104.0, (y - center.1) / unit / 80.0);
    x * x + y * y <= 1.0
}
pub fn draw(p: &mut Painter, look: &Look, center: (f32, f32), side: f32) {
    let unit = side / 256.0;
    let opacity = p.opacity;
    let at = |x: f32, y: f32| (center.0 + x * unit, center.1 + y * unit);
    p.opacity = opacity * look.alpha;
    let middle = at(look.x, look.y);
    if look.core > 0.0 {
        p.place(middle, unit * look.size * look.core, look.turn);
        p.ellipse((0.0, 0.0), 64.0, 43.0, CORE);
        eyes(p, look);
    }
    p.place(middle, unit * look.size, look.turn);
    for s in look.segments.iter().filter(|s| s.width > 0.0) {
        p.arc(look.radii, s.from, s.to, &RING, s.width);
    }
    for sign in look.signs.iter().filter(|s| s.alpha > 0.0) {
        p.opacity = opacity * look.alpha * sign.alpha;
        p.place(center, unit, 0.0);
        signs(p, sign, center, unit);
    }
    p.opacity = opacity;
    p.origin(0.0, 0.0);
}
fn eyes(p: &Painter, look: &Look) {
    const BIG: f32 = 1.18;
    for side in [-1.0f32, 1.0] {
        // Drawn for the left eye; the right one mirrors it.
        let at = |x: f32, y: f32| ((15.0 * side - side * x) * BIG, y * BIG);
        match look.eyes {
            Eyes::Open(half) => {
                let middle = (15.0 * side * BIG + look.gaze.0 * BIG, look.gaze.1 * BIG);
                p.ellipse(middle, 6.6 * BIG, half * BIG, EYES);
            }
            Eyes::Smiling => {
                p.bend(at(-8.0, 3.0), at(0.0, -12.0), at(8.0, 3.0), EYES, 6.0 * BIG);
            }
            Eyes::Hurt => p.line(
                &[at(-6.0, -7.0), at(5.0, 0.0), at(-6.0, 7.0)],
                EYES,
                6.0 * BIG,
            ),
            Eyes::Asleep => {
                p.bend(at(-8.0, -1.0), at(0.0, 5.0), at(8.0, -1.0), EYES, 6.0 * BIG);
            }
        }
    }
}
fn signs(p: &mut Painter, sign: &Sign, center: (f32, f32), unit: f32) {
    let (q, f) = (sign.q, sign.q * TAU);
    let whole = p.opacity;
    let at = |x: f32, y: f32| (center.0 + x * unit, center.1 + y * unit);
    match sign.state {
        State::Idle | State::Hover => {}
        State::Thinking => {
            for i in 0..3 {
                let wave = (2.0 * f - i as f32 * 1.3).sin();
                let x = 33.0 + i as f32 * 24.0;
                p.dot(x, -103.0 - 3.0 * wave, 4.0 + 3.0 * (1.0 + wave), TINT);
            }
        }
        State::Working => {
            p.line(&[(-42.0, 108.0), (42.0, 108.0)], TRACK, 6.0);
            let x = -42.0 + 65.0 * (0.5 - 0.5 * f.cos());
            p.line(&[(x, 108.0), (x + 19.0, 108.0)], TINT, 6.0);
        }
        State::Success => {
            for i in 0..6 {
                let n = i as f32;
                let up = |a: f32, b: f32| smooth(phase(q, a, b));
                let size = up(0.1 + n * 0.024, 0.29 + n * 0.024)
                    * (1.0 - up(0.36 + n * 0.047, 0.65 + n * 0.047));
                if size <= 0.0 {
                    continue;
                }
                let angle = n * TAU / 6.0 + 0.22;
                let far = 81.0 + 25.0 * smooth(phase(q, 0.11, 0.61));
                let place = at(angle.cos() * far, angle.sin() * far - 7.0);
                p.place(place, unit * size, 0.0);
                p.star(12.0, 14.0, if i % 2 == 1 { TINT } else { STAR });
            }
        }
        State::Error => {
            p.place(at(80.0, -90.0), unit * sign.alpha, 0.0);
            // It grows into view instead of fading.
            p.opacity = whole / sign.alpha;
            p.dot(0.0, 0.0, 20.0, ALARM);
            p.line(&[(0.0, -11.0), (0.0, 1.0)], 0xffffffff, 5.0);
            p.dot(0.0, 9.0, 3.0, 0xffffffff);
        }
        State::Sleeping => {
            for i in 0..2 {
                let v = (q + i as f32 * 0.5) % 1.0;
                p.opacity = whole * (v * TAU / 2.0).sin().powi(2);
                p.place(
                    at(55.0 + 37.0 * v, -48.0 - 59.0 * v),
                    unit * (0.55 + 0.65 * v),
                    0.0,
                );
                let z = [(-8.0, -8.0), (8.0, -8.0), (-8.0, 8.0), (8.0, 8.0)];
                p.line(&z, TINT, 4.0);
            }
        }
    }
}
