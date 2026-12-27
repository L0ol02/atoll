//! Colours of the suite, from its style standard.
pub const BLACK: u32 = 0xff000000;
/// Solid surface that covers other content.
pub const FLOAT: u32 = 0xff131315;
/// Outline of floating surfaces.
pub const RIM: u32 = 0x26ffffff;
pub const WHITE: u32 = 0xfff5f6f8;
pub const MUTED: u32 = 0xffa2a5ae;
pub const FAINT: u32 = 0xff73767f;
/// Text on a filled colour.
pub const INK: u32 = 0xff101114;
pub const GREEN: u32 = 0xff86dfa8;
pub const RED: u32 = 0xffff8f7d;
/// Only for the control that closes the app.
pub const CLOSE: u32 = 0xffff453a;
pub const ACCENTS: [u32; 4] = [0xff8eb9ff, 0xff86dfbe, 0xffc4a4ff, 0xffc83c55];
/// Atoll's own hues, for the logo and the background.
pub const LAGOON: u32 = 0xff93f0dd;
pub const DEEP: u32 = 0xff17a8a0;

/// A colour at a given opacity.
pub fn wash(color: u32, alpha: f32) -> u32 {
    ((alpha.clamp(0.0, 1.0) * 255.0).round() as u32) << 24 | color & 0xffffff
}
/// White at a given opacity: the material of every control.
pub fn veil(alpha: f32) -> u32 {
    wash(0xffffff, alpha)
}
pub fn mix(from: u32, to: u32, share: f32) -> u32 {
    let share = share.clamp(0.0, 1.0);
    let part = |shift: u32| {
        let (a, b) = ((from >> shift & 255) as f32, (to >> shift & 255) as f32);
        ((a + (b - a) * share).round() as u32) << shift
    };
    part(0) | part(8) | part(16) | part(24)
}
/// The more readable text colour on a filled button.
pub fn ink_on(fill: u32) -> u32 {
    let light = |color: u32| {
        let part = |shift: u32| {
            let v = (color >> shift & 255) as f32 / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0) + 0.05
    };
    let contrast = |a: f32, b: f32| a.max(b) / a.min(b);
    if contrast(light(fill), light(INK)) >= contrast(light(fill), light(WHITE)) {
        INK
    } else {
        WHITE
    }
}
