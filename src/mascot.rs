//! Atoll's mascot: a core with four segments orbiting around it. This is the movement only, on a
//! 256 × 256 grid with the origin in its centre; `ui/mascot.rs` draws it.
use crate::motion::{mix, phase, smooth};
use std::f32::consts::{PI, TAU};

/// Seconds the mascot takes to come to life.
pub const START: f32 = 1.5;
/// The idle movement repeats after this many seconds.
const LOOP: f32 = 10.0;
/// A thought or a job shorter than this is shown a little longer, so that it does not flash.
const HOLD: f32 = 0.9;
pub const SEGMENTS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Hover,
    Thinking,
    Working,
    Success,
    Error,
    Sleeping,
}
impl State {
    pub const ALL: [State; 7] = [
        State::Idle,
        State::Hover,
        State::Thinking,
        State::Working,
        State::Success,
        State::Error,
        State::Sleeping,
    ];
    /// Length of one cycle, in seconds.
    pub fn length(self) -> f32 {
        match self {
            State::Idle => LOOP,
            State::Hover => 1.6,
            State::Thinking => 3.0,
            State::Working => 2.4,
            State::Success => 2.0,
            State::Error => 1.8,
            State::Sleeping => 4.0,
        }
    }
    /// A gesture plays once for each event; the others last as long as their reason.
    pub fn once(self) -> bool {
        matches!(self, State::Hover | State::Success | State::Error)
    }
    /// Radians a second of the segments around the core.
    fn orbit(self) -> f32 {
        let share = match self {
            State::Idle => return 2.0 * TAU / LOOP,
            State::Working => 1.0,
            State::Sleeping => 0.25,
            _ => 0.5,
        };
        share * TAU / self.length()
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Eyes {
    /// Half height.
    Open(f32),
    Smiling,
    Hurt,
    Asleep,
}
/// What can be blended from one state to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    x: f32,
    y: f32,
    /// Degrees.
    turn: f32,
    size: f32,
    gaze: (f32, f32),
    /// 0 closed, 1 open.
    lids: f32,
    /// Added to the two radii of the orbit.
    reach: (f32, f32),
}
impl Pose {
    fn blend(self, to: Pose, share: f32) -> Pose {
        let m = |a, b| mix(a, b, share);
        Pose {
            x: m(self.x, to.x),
            y: m(self.y, to.y),
            turn: m(self.turn, to.turn),
            size: m(self.size, to.size),
            gaze: (m(self.gaze.0, to.gaze.0), m(self.gaze.1, to.gaze.1)),
            lids: m(self.lids, to.lids),
            reach: (m(self.reach.0, to.reach.0), m(self.reach.1, to.reach.1)),
        }
    }
}
/// Rises from `a` to `b` and falls from `c` to `d`.
fn gate(q: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    smooth(phase(q, a, b)) * (1.0 - smooth(phase(q, c, d)))
}
/// Strength of a gesture along its cycle.
fn envelope(q: f32) -> f32 {
    gate(q, 0.0, 0.19, 0.76, 1.0)
}
/// The idle movement, `t` seconds after the mascot came to life. Negative while it is waking up.
fn idle(t: f32) -> Pose {
    let z = t * TAU / LOOP;
    let p = 3.0 * z;
    let now = (t + LOOP) % LOOP;
    let pulse = |a: f32, b: f32, c: f32, d: f32| {
        smooth(phase(now, a, a + b)) * (1.0 - smooth(phase(now, a + b + c, a + b + c + d)))
    };
    let action = pulse(2.1, 0.42, 0.3, 0.61) + pulse(7.2, 0.35, 0.1, 0.56);
    let blink = [0.5, 4.52, 4.82, 8.36]
        .map(|a| pulse(a, 0.073, 0.028, 0.108))
        .into_iter()
        .fold(0.0, f32::max);
    let swell = 2.0 * p.sin() + 3.0 * action;
    Pose {
        x: 3.8 * (2.0 * z).sin(),
        y: 8.0 * p.sin() + 1.4 * (2.0 * p + 0.5).sin(),
        turn: 3.6 * (2.0 * z + 0.4).sin(),
        size: 0.94,
        gaze: (
            4.0 * (pulse(0.82, 0.18, 0.98, 0.15) - pulse(5.3, 0.14, 0.67, 0.22)),
            -2.0 * pulse(3.0, 0.19, 1.0, 0.26) + 1.5 * (p + 0.9).sin(),
        ),
        lids: 1.0 - 0.96 * blink,
        reach: (swell, swell),
    }
}
/// Any other state, `q` from 0 to 1 along its cycle.
fn acting(state: State, q: f32) -> Pose {
    let f = TAU * q;
    let env = envelope(q);
    let on = |s: State, value: f32| if state == s { value } else { 0.0 };
    let (hover, think) = (on(State::Hover, env), on(State::Thinking, env));
    let (win, error) = (on(State::Success, env), on(State::Error, env));
    let (work, sleep) = (on(State::Working, 1.0), on(State::Sleeping, 1.0));
    let jump = on(
        State::Success,
        gate(q, 0.09, 0.26, 0.27, 0.46) + 0.45 * gate(q, 0.45, 0.55, 0.56, 0.71),
    );
    let shake = error * (5.0 * f).sin() * (-2.0 * q).exp();
    let beat = work * (3.0 * f).sin() + hover * f.sin() + jump - shake;
    let rest = idle(0.0);
    let size =
        1.0 - 0.09 * env - 0.08 * work - 0.14 * sleep + 0.1 * hover + 0.017 * sleep * f.sin();
    let blink = hover * gate(q, 0.32, 0.38, 0.4, 0.48)
        + think * gate(q, 0.52, 0.56, 0.57, 0.6)
        + work * gate(q, 0.78, 0.82, 0.83, 0.88);
    Pose {
        x: rest.x + shake * 17.0 + work * 4.0 * f.sin() + hover * 4.0,
        y: rest.y - 17.0 * jump
            + 8.0 * win * gate(q, 0.0, 0.07, 0.08, 0.17)
            + sleep * (14.0 + 4.0 * f.sin())
            + think * 5.0
            - 8.0 * hover
            + work * 4.0 * f.sin(),
        turn: rest.turn + hover * (11.0 + 5.0 * f.sin()) + think * 10.0 * f.cos() - jump * 9.0
            + shake * 12.0
            + sleep * (9.0 + 2.0 * f.cos())
            + work * 3.0 * (2.0 * f).sin(),
        size: rest.size * size,
        gaze: (
            hover * 5.0 + think * 6.0 * f.cos() + work * 5.0 * f.sin(),
            -think * 5.0 - 2.0 * hover + work * 2.0 * (2.0 * f).sin(),
        ),
        lids: (1.0 - 0.94 * blink) * (1.0 - sleep),
        reach: (0.0, 6.0 * beat),
    }
}
/// The signs around the mascot: a state, where it is in its cycle, and how visible it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sign {
    pub state: State,
    pub q: f32,
    pub alpha: f32,
}
impl Sign {
    fn of(state: State, q: f32) -> Self {
        let alpha = match state {
            State::Idle | State::Hover => 0.0,
            State::Working | State::Sleeping | State::Success => 1.0,
            State::Thinking | State::Error => envelope(q),
        };
        Self { state, q, alpha }
    }
}
/// One piece of the ring, as angles, and how thick it has grown.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Segment {
    pub from: f32,
    pub to: f32,
    pub width: f32,
}
/// Everything needed to draw one instant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub x: f32,
    pub y: f32,
    /// Degrees.
    pub turn: f32,
    pub size: f32,
    pub alpha: f32,
    pub core: f32,
    pub gaze: (f32, f32),
    pub eyes: Eyes,
    pub radii: (f32, f32),
    pub segments: [Segment; SEGMENTS],
    pub signs: [Sign; 2],
}
impl Look {
    /// `awake` is the time since the start, `spin` the angle of the ring.
    fn new(pose: Pose, eyes: Eyes, spin: f32, awake: f32, signs: [Sign; 2]) -> Self {
        let ramp = |a: f32, b: f32| smooth(phase(awake, a, a + b));
        let wave = ramp(0.32, 0.14) * (1.0 - ramp(0.46, 0.26));
        Self {
            x: pose.x,
            y: pose.y,
            turn: pose.turn,
            size: pose.size,
            alpha: ramp(0.0, 0.18),
            // The core wakes first, then the segments speed up into their orbit.
            core: ramp(0.0, 0.49) + 0.09 * wave,
            gaze: pose.gaze,
            eyes,
            radii: (94.0 + pose.reach.0, 69.0 + pose.reach.1),
            segments: std::array::from_fn(|i| {
                let grown = ramp(0.21 + 0.105 * i as f32, 0.61);
                let from = i as f32 * PI / 2.0 + spin - 2.6 * (1.0 - ramp(0.14, 1.18)) + 0.23;
                Segment {
                    from,
                    to: from + grown * (PI / 2.0 - 0.46),
                    width: 21.0 * grown,
                }
            }),
            signs,
        }
    }
    /// A pose that says the same without moving, for who prefers no animations.
    pub fn still(state: State) -> Self {
        let (q, sign) = match state {
            State::Success => (0.42, true),
            State::Error => (0.5, true),
            State::Thinking => (0.3, true),
            // Its sign is a bar that runs: standing still it would look stuck.
            State::Working => (0.0, false),
            _ => (0.5, state == State::Sleeping),
        };
        let pose = match state {
            State::Idle | State::Hover => idle(0.0),
            _ => acting(state, q),
        };
        let eyes = eyes(state, q, pose.lids);
        let sign = Sign::of(if sign { state } else { State::Idle }, q);
        Self::new(pose, eyes, 0.0, START, [sign, Sign::of(State::Idle, 0.0)])
    }
}
fn eyes(state: State, q: f32, lids: f32) -> Eyes {
    match state {
        State::Success if envelope(q) > 0.47 => Eyes::Smiling,
        State::Error if envelope(q) > 0.47 => Eyes::Hurt,
        State::Sleeping if lids < 0.05 => Eyes::Asleep,
        _ => Eyes::Open(1.9 + 10.9 * lids),
    }
}
/// The mascot in time. The angle of the ring is kept between states, and poses blend.
#[derive(Clone, Debug)]
pub struct Mascot {
    /// Seconds since the start, up to `START`.
    awake: f32,
    state: State,
    /// Seconds in this state; negative while waking up.
    time: f32,
    spin: f32,
    speed: f32,
    /// The state to be in when no gesture is playing.
    base: State,
    gesture: Option<State>,
    /// Where the blend starts from.
    past: (Pose, Sign),
    blend: f32,
    pace: f32,
}
impl Default for Mascot {
    fn default() -> Self {
        Self {
            awake: 0.0,
            state: State::Idle,
            time: -START,
            spin: -START * State::Idle.orbit(),
            speed: State::Idle.orbit(),
            base: State::Idle,
            gesture: None,
            past: (idle(0.0), Sign::of(State::Idle, 0.0)),
            blend: 1.0,
            pace: 1.0,
        }
    }
}
impl Mascot {
    /// Sets what is going on. Gestures play in front of it.
    pub fn set(&mut self, base: State) {
        self.base = base;
    }
    /// Plays a gesture for something that has just happened.
    pub fn react(&mut self, gesture: State) {
        // An error is not hidden by what finishes in the same moment.
        if gesture.once() && self.gesture != Some(State::Error) {
            self.gesture = Some(gesture);
        }
    }
    /// The pointer came over it: it answers only when it has nothing else to say.
    pub fn greet(&mut self) {
        let free = matches!(self.state, State::Idle | State::Sleeping);
        if free && self.awake >= START && self.gesture.is_none() {
            self.gesture = Some(State::Hover);
        }
    }
    /// Forgets gestures, when nobody can see them.
    pub fn skip(&mut self) {
        self.gesture = None;
        self.awake = START;
        if self.state.once() || self.time < 0.0 {
            self.state = State::Idle;
            self.time = 0.0;
        }
        self.blend = 1.0;
    }
    /// Coming to life, blending or playing a gesture: worth more frames.
    pub fn lively(&self) -> bool {
        self.awake < START || self.blend < 1.0 || self.state.once() || self.gesture.is_some()
    }
    /// Nothing to show but the slow idle movement.
    pub fn resting(&self) -> bool {
        let calm = |s| matches!(s, State::Idle | State::Sleeping);
        !self.lively() && calm(self.state) && calm(self.base)
    }
    pub fn advance(&mut self, dt: f32) {
        self.awake = (self.awake + dt).min(START);
        self.time += dt;
        self.blend = (self.blend + dt / self.pace).min(1.0);
        self.speed += (self.state.orbit() - self.speed) * (1.0 - (-6.0 * dt).exp());
        self.spin = (self.spin + self.speed * dt) % TAU;
        if self.awake < START {
            return;
        }
        if let Some(gesture) = self.gesture.take() {
            self.enter(gesture);
        } else if self.state.once() {
            if self.time >= self.state.length() {
                self.enter(self.base);
            }
        } else if self.state != self.base
            && (self.time >= HOLD || matches!(self.state, State::Idle | State::Sleeping))
        {
            self.enter(self.base);
        }
        if self.time >= self.state.length() && !self.state.once() {
            self.time %= self.state.length();
        }
    }
    fn enter(&mut self, state: State) {
        let mut sign = self.sign();
        sign.alpha *= self.eased();
        self.past = (self.pose(), sign);
        let sleepy = self.state == State::Sleeping || state == State::Sleeping;
        self.pace = if sleepy { 0.7 } else { 0.3 };
        (self.state, self.time, self.blend) = (state, 0.0, 0.0);
    }
    fn eased(&self) -> f32 {
        smooth(self.blend)
    }
    fn share(&self) -> f32 {
        (self.time / self.state.length()).clamp(0.0, 1.0)
    }
    fn sign(&self) -> Sign {
        Sign::of(self.state, self.share())
    }
    fn pose(&self) -> Pose {
        let now = match self.state {
            State::Idle => idle(self.time),
            state => acting(state, self.share()),
        };
        self.past.0.blend(now, self.eased())
    }
    pub fn look(&self) -> Look {
        let pose = self.pose();
        let (mut now, mut past) = (self.sign(), self.past.1);
        now.alpha *= self.eased();
        past.alpha *= 1.0 - self.eased();
        let eyes = eyes(self.state, self.share(), pose.lids);
        Look::new(pose, eyes, self.spin, self.awake, [now, past])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DT: f32 = 1.0 / 60.0;

    fn run(m: &mut Mascot, seconds: f32) {
        (0..(seconds / DT).round() as usize).for_each(|_| m.advance(DT));
    }
    fn awake() -> Mascot {
        let mut m = Mascot::default();
        run(&mut m, START + 0.2);
        m
    }
    /// Numbers read from the drawings of the original design.
    #[test]
    fn poses_match_the_design() {
        let same = |pose: Pose, x: [f32; 8]| {
            let mine = [
                pose.x,
                pose.y,
                pose.turn,
                pose.size,
                pose.gaze.0,
                pose.gaze.1,
                1.9 + 10.9 * pose.lids,
                69.0 + pose.reach.1,
            ];
            for (a, b) in mine.iter().zip(x) {
                assert!((a - b).abs() < 0.01, "{mine:?} is not {x:?}");
            }
        };
        #[rustfmt::skip]
        let designs = [
            (idle(-1.2), [-3.7925, -5.083, -3.2213, 0.94, 0.0, -1.4674, 12.8, 67.459]),
            (idle(0.0), [0.0, 0.6712, 1.4019, 0.94, 0.0, 1.175, 12.8, 69.0]),
            (idle(2.6), [-0.4763, -8.9346, -1.8064, 0.94, 0.0, -0.6957, 12.8, 70.0354]),
            (idle(4.55), [-2.0361, 4.6978, -0.593, 0.94, 0.0, -0.0776, 8.9508, 70.5002]),
            (acting(State::Hover, 0.37), [4.0, -7.3288, 16.0467, 0.9494, 5.0, -2.0, 3.313, 73.3738]),
            (acting(State::Thinking, 0.8), [0.0, 5.3008, 4.2632, 0.8617, 1.7168, -4.6296, 12.8, 69.0]),
            (acting(State::Working, 0.8), [-3.8042, -3.133, -0.3614, 0.7865, -4.7553, -1.1756, 7.677, 72.5267]),
            (acting(State::Success, 0.37), [0.0, -7.1584, -2.7432, 0.8554, 0.0, 0.0, 12.8, 71.7634]),
            (acting(State::Error, 0.37), [-6.5619, 0.6712, -3.23, 0.8554, 0.0, 0.0, 12.8, 71.316]),
            (acting(State::Sleeping, 0.37), [0.0, 17.5871, 9.0328, 0.7354, 0.0, 0.0, 1.9, 69.0]),
        ];
        designs.into_iter().for_each(|(pose, x)| same(pose, x));
    }
    #[test]
    fn it_starts_once_and_then_rests() {
        let mut m = Mascot::default();
        assert_eq!((m.look().alpha, m.look().core), (0.0, 0.0));
        m.set(State::Working);
        run(&mut m, 1.0);
        assert!(m.lively() && m.state == State::Idle && m.look().segments[3].width > 0.0);
        m.set(State::Idle);
        run(&mut m, 1.0);
        let look = m.look();
        assert!(m.resting() && look.alpha == 1.0 && look.core == 1.0);
        assert!(look.segments.iter().all(|s| s.width == 21.0));
    }
    #[test]
    fn gestures_play_once_and_return_to_what_goes_on() {
        for gesture in [State::Hover, State::Success, State::Error] {
            for base in [State::Idle, State::Working] {
                let mut m = awake();
                m.set(base);
                m.react(gesture);
                run(&mut m, 0.1);
                assert_eq!(m.state, gesture);
                run(&mut m, gesture.length() + 0.5);
                assert_eq!(m.state, base);
                run(&mut m, 5.0);
                assert_eq!(m.state, base);
            }
        }
    }
    #[test]
    fn an_error_wins_and_a_cancelled_job_leaves_nothing() {
        let mut m = awake();
        m.react(State::Error);
        m.react(State::Success);
        run(&mut m, 0.1);
        assert_eq!(m.state, State::Error);
        let mut m = awake();
        m.set(State::Working);
        run(&mut m, 0.1);
        m.set(State::Idle);
        // Long enough to be read, then gone with its bar.
        run(&mut m, 0.5);
        assert_eq!(m.state, State::Working);
        run(&mut m, 1.0);
        assert!(m.resting() && m.look().signs.iter().all(|s| s.alpha == 0.0));
    }
    #[test]
    fn only_a_free_mascot_greets_the_pointer() {
        let mut m = awake();
        m.set(State::Working);
        run(&mut m, 0.1);
        m.greet();
        run(&mut m, 0.1);
        assert_eq!(m.state, State::Working);
        let mut m = awake();
        m.set(State::Sleeping);
        run(&mut m, 2.0);
        assert_eq!(m.look().eyes, Eyes::Asleep);
        m.greet();
        run(&mut m, 0.1);
        assert_eq!(m.state, State::Hover);
    }
    #[test]
    fn out_of_sight_gestures_are_dropped() {
        let mut m = awake();
        m.react(State::Success);
        run(&mut m, 0.2);
        m.react(State::Error);
        m.skip();
        assert!(m.resting());
        let mut m = Mascot::default();
        m.skip();
        assert!(m.resting() && m.look().alpha == 1.0);
    }
    /// From any state to any other, no frame is far from the one before it.
    #[test]
    fn nothing_jumps() {
        for from in State::ALL {
            for to in State::ALL {
                let mut m = awake();
                let go = |m: &mut Mascot, s: State, seconds: f32| {
                    if s.once() {
                        m.react(s);
                    } else {
                        m.set(s);
                    }
                    let mut last = m.look();
                    for _ in 0..(seconds / DT) as usize {
                        m.advance(DT);
                        let now = m.look();
                        let near = |a: f32, b: f32, most: f32| {
                            assert!((a - b).abs() < most, "{from:?} to {to:?}: {a} then {b}")
                        };
                        near(last.x, now.x, 6.0);
                        near(last.y, now.y, 4.0);
                        near(last.turn, now.turn, 4.5);
                        near(last.size, now.size, 0.03);
                        near(last.gaze.0, now.gaze.0, 1.2);
                        // The ring turns forward, never faster than while it works.
                        let step = (now.segments[0].from - last.segments[0].from).rem_euclid(TAU);
                        assert!(step > 0.0 && step < 0.05, "{from:?} to {to:?}: {step}");
                        last = now;
                    }
                };
                go(&mut m, from, 1.3);
                m.set(State::Idle);
                go(&mut m, to, 6.0);
            }
        }
    }
    #[test]
    fn without_animations_each_state_still_reads() {
        assert_eq!(Look::still(State::Success).eyes, Eyes::Smiling);
        assert_eq!(Look::still(State::Error).eyes, Eyes::Hurt);
        assert_eq!(Look::still(State::Sleeping).eyes, Eyes::Asleep);
        let working = Look::still(State::Working);
        assert!(working.alpha == 1.0 && working.signs.iter().all(|s| s.alpha == 0.0));
    }
}
