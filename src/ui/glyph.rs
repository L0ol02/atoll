//! Line icons on a 24 × 24 grid.
use super::{
    paint::{rect, Painter},
    theme::{DEEP, LAGOON, WHITE},
};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Glyph {
    Settings,
    Refresh,
    Down,
    Minimize,
    Maximize,
    Restore,
    Close,
    Warning,
    App,
}
/// Part of an ellipse as points, for `Painter::curve`. Angles in radians.
pub fn sweep(center: (f32, f32), rx: f32, ry: f32, from: f32, to: f32) -> Vec<(f32, f32)> {
    let steps = ((to - from).abs() / 0.22).ceil().max(3.0) as usize;
    (0..=steps)
        .map(|i| {
            let a = from + (to - from) * i as f32 / steps as f32;
            (center.0 + rx * a.cos(), center.1 + ry * a.sin())
        })
        .collect()
}
pub fn glyph(p: &Painter, kind: Glyph, center: (f32, f32), size: f32, color: u32) {
    let s = size / 24.0;
    let at = |(x, y): (f32, f32)| (center.0 + (x - 12.0) * s, center.1 + (y - 12.0) * s);
    let pen = 1.85 * s;
    let line = |points: &[(f32, f32)]| {
        let points: Vec<_> = points.iter().copied().map(at).collect();
        p.line(&points, color, pen);
    };
    let frame = |x: f32, y: f32, side: f32| {
        let (x, y) = at((x, y));
        p.outline(rect(x, y, side * s, side * s), 3.0 * s, color, pen);
    };
    match kind {
        Glyph::Settings => {
            // Two sliders: easier to read at this size than a cog.
            for (y, knob) in [(8.0, 15.0), (16.0, 9.0)] {
                line(&[(4.0, y), (knob - 2.8, y)]);
                line(&[(knob + 2.8, y), (20.0, y)]);
                let (x, y) = at((knob, y));
                p.ring(x, y, 2.8 * s, color, pen);
            }
        }
        Glyph::Refresh => {
            p.curve(
                &sweep(center, 7.2 * s, 7.2 * s, 0.0, 1.75 * PI),
                false,
                color,
                pen,
            );
            line(&[(17.4, 2.9), (17.4, 7.2), (13.1, 7.2)]);
        }
        Glyph::Down => line(&[(5.0, 9.0), (12.0, 16.0), (19.0, 9.0)]),
        Glyph::Minimize => line(&[(6.0, 12.0), (18.0, 12.0)]),
        Glyph::Maximize => frame(5.5, 5.5, 13.0),
        Glyph::Restore => {
            frame(4.5, 8.0, 11.5);
            line(&[(9.0, 4.8), (17.2, 4.8), (19.2, 6.8), (19.2, 15.0)]);
        }
        Glyph::Close => {
            line(&[(6.5, 6.5), (17.5, 17.5)]);
            line(&[(17.5, 6.5), (6.5, 17.5)]);
        }
        Glyph::Warning => {
            line(&[(12.0, 4.0), (21.0, 19.5), (3.0, 19.5), (12.0, 4.0)]);
            line(&[(12.0, 10.0), (12.0, 14.0)]);
            let (x, y) = at((12.0, 16.9));
            p.dot(x, y, 1.1 * s, color);
        }
        Glyph::App => {
            for (x, y) in [(4.0, 4.0), (13.5, 4.0), (4.0, 13.5), (13.5, 13.5)] {
                let (x, y) = at((x, y));
                p.fill(rect(x, y, 6.5 * s, 6.5 * s), 1.8 * s, color);
            }
        }
    }
}
/// The gaps are the channels between the sea and the lagoon.
pub const REEF: [(f32, f32); 4] = [(0.14, 1.43), (1.85, 3.42), (3.87, 4.68), (5.10, 5.97)];

/// The logo without its tile: the island above, the reef below.
pub fn mark(p: &Painter, x: f32, y: f32, size: f32) {
    let s = size / 24.0;
    let center = (x + 12.0 * s, y + 15.6 * s);
    for (from, to) in [(0.35, 2.93), (3.70, TAU - 0.38)] {
        let color = if from > PI { LAGOON } else { DEEP };
        p.curve(
            &sweep(center, 9.6 * s, 6.2 * s, from, to),
            false,
            color,
            3.1 * s,
        );
    }
    p.fill(rect(x + 6.0 * s, y, 12.0 * s, 5.4 * s), 2.4 * s, WHITE);
}
