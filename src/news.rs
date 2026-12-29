//! What is new in the suite, from the catalogue: slides about the suite and its apps, in a banner
//! that moves on by itself. No Windows code, so it is tested everywhere.
use crate::{
    catalog::{Package, Words},
    motion::Spring,
};
use serde::Deserialize;

/// Seconds a slide stays before the next one.
const STAY: f32 = 6.0;
/// The largest picture of a slide.
const MAX_PICTURE: u64 = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct News {
    /// Changes with the content: closing the banner hides only this one.
    pub id: String,
    pub slides: Vec<Slide>,
}
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Slide {
    /// `id` of an app in the catalogue. Empty when the slide is about the whole suite.
    #[serde(default)]
    pub app: String,
    /// The line above the title.
    pub about: Words,
    pub title: Words,
    pub text: Words,
    /// `RRGGBB`, for the light behind the picture.
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub picture: Option<Picture>,
}
/// A PNG with square frames in rows, from the top left.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Picture {
    #[serde(flatten)]
    pub package: Package,
    #[serde(default = "one")]
    pub columns: u32,
    #[serde(default = "one")]
    pub frames: u32,
    #[serde(default = "one")]
    pub fps: u32,
    /// Once at the end, frames run back to this one and forward again.
    #[serde(default)]
    pub back_to: u32,
}
fn one() -> u32 {
    1
}
impl News {
    /// News that this version cannot read are left out: they must never stop the updates.
    pub fn parse(value: serde_json::Value) -> Option<Self> {
        let mut news: Self = serde_json::from_value(value).ok()?;
        news.slides.truncate(8);
        for slide in &mut news.slides {
            slide.picture = slide.picture.take().filter(Picture::is_good);
        }
        (!news.id.is_empty() && !news.slides.is_empty()).then_some(news)
    }
}
impl Slide {
    pub fn tint(&self) -> Option<u32> {
        u32::from_str_radix(&self.color, 16)
            .ok()
            .filter(|_| self.color.len() == 6)
    }
}
impl Picture {
    fn is_good(&self) -> bool {
        self.package.check().is_ok()
            && self.package.size <= MAX_PICTURE
            && self.columns > 0
            && self.columns <= self.frames
            && self.frames <= 240
            && self.fps > 0
            && self.back_to < self.frames
    }
    /// The frame that says the most without moving: the animation has finished.
    pub fn still(&self) -> u32 {
        self.frames - 1
    }
    /// The frame to show after some seconds.
    pub fn frame(&self, time: f32) -> u32 {
        let last = self.frames - 1;
        let n = (time.max(0.0) * self.fps as f32) as u32;
        let span = last - self.back_to;
        if n <= last || span == 0 {
            return n.min(last);
        }
        let past = (n - last) % (2 * span);
        if past <= span {
            last - past
        } else {
            self.back_to + past - span
        }
    }
}
/// Which slide is in view, and how far it has moved in.
#[derive(Clone, Debug, Default)]
pub struct Carousel {
    /// 0 closed, 1 open.
    pub open: Spring,
    pub index: usize,
    pub time: f32,
    /// The slide that is leaving, and its time.
    pub past: (usize, f32),
    /// Distance of the slide in view from its place: 1 or -1 when it starts moving, then 0.
    pub shift: Spring,
}
impl Carousel {
    pub fn go(&mut self, index: usize, motion: bool) {
        if index == self.index {
            return;
        }
        self.slide(index, if index > self.index { 1.0 } else { -1.0 }, motion);
    }
    fn slide(&mut self, index: usize, from: f32, motion: bool) {
        self.past = (self.index, self.time);
        (self.index, self.time) = (index, 0.0);
        self.shift.jump(if motion { from } else { 0.0 });
        self.shift.to = 0.0;
    }
    pub fn moving(&self) -> bool {
        self.open.moving() || self.shift.moving()
    }
    /// `held` keeps the slide in view, for who is reading it. Call it only with animations on.
    pub fn advance(&mut self, dt: f32, slides: usize, held: bool) {
        self.time += dt;
        if self.time >= STAY && !held && slides > 1 && self.open.to > 0.0 {
            self.slide((self.index + 1) % slides, 1.0, true);
        }
    }
    /// The springs also run without animations, where they have nothing left to do.
    pub fn step(&mut self, dt: f32) {
        self.open.step(dt, 420.0, 1.0);
        self.shift.step(dt, 520.0, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn picture() -> Picture {
        serde_json::from_value(json!({
            "url": "news/a.png", "size": 9, "sha256": "0".repeat(64),
            "columns": 2, "frames": 6, "fps": 10, "back_to": 3
        }))
        .unwrap()
    }
    #[test]
    fn frames_play_once_and_then_swing() {
        let p = picture();
        let shown: Vec<u32> = (0..12).map(|i| p.frame(i as f32 / 10.0 + 0.01)).collect();
        assert_eq!(shown, [0, 1, 2, 3, 4, 5, 4, 3, 4, 5, 4, 3]);
        let still = Picture {
            columns: 1,
            frames: 1,
            back_to: 0,
            ..p
        };
        assert_eq!(still.frame(100.0), 0);
    }
    #[test]
    fn unreadable_news_are_left_out() {
        let words = json!({"it": "a", "en": "b"});
        let slide = json!({"app": "x", "about": words, "title": words, "text": words, "color": "ff0010",
            "picture": {"url": "a.png", "size": 9, "sha256": "bad"}});
        let news = json!({"id": "1", "slides": [slide]});
        let read = News::parse(news.clone()).unwrap();
        assert_eq!(read.slides[0].picture, None);
        assert_eq!(read.slides[0].tint(), Some(0xff0010));
        assert_eq!(News::parse(json!({"id": "1"})), None);
        assert_eq!(News::parse(json!({"id": "", "slides": [slide]})), None);
        assert_eq!(News::parse(json!([1, 2])), None);
    }
    #[test]
    fn slides_move_on_unless_someone_is_reading() {
        let mut c = Carousel::default();
        c.open.jump(1.0);
        c.advance(5.9, 3, false);
        assert_eq!(c.index, 0);
        c.advance(1.0, 3, true);
        assert_eq!(c.index, 0);
        c.advance(0.1, 3, false);
        assert_eq!((c.index, c.past.0, c.shift.at), (1, 0, 1.0));
        (0..200).for_each(|_| c.step(0.01));
        assert!(!c.moving());
        c.go(0, true);
        assert_eq!((c.index, c.shift.at), (0, -1.0));
        c.go(2, false);
        assert!(!c.moving());
        c.advance(6.1, 3, false);
        assert_eq!((c.index, c.shift.at), (0, 1.0));
    }
}
