//! What moves. Every value that can move is a [`Tween`], which knows where it
//! was going and how fast it was: told to go elsewhere halfway, it turns
//! without a jump. It depends on the time and not on how many frames there
//! were.

use crate::layout::Id;
use nosh_config::section::Piece;
use std::collections::HashMap;

/// What answers a hand at once: the pointer over something, a press.
pub const QUICK: f32 = 0.14;
/// What goes from one place to another.
pub const MOVE: f32 = 0.22;

/// What crosses the window: a piece from its box to the prompt.
pub const FLY: f32 = 0.34;

/// A spring without bounce that is still after so many seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tween {
    from: f32,
    to: f32,
    /// How fast it was going when it was told where to go, by second.
    speed: f32,
    start: f64,
    long: f32,
}

/// With this much of a spring's own time, a thousandth of the way is left.
const SETTLED: f32 = 9.2;

impl Tween {
    /// Already there.
    pub const fn at(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            speed: 0.0,
            start: 0.0,
            long: 0.0,
        }
    }

    pub fn done(&self, now: f64) -> bool {
        self.long <= 0.0 || now - self.start >= f64::from(self.long)
    }

    pub const fn to(&self) -> f32 {
        self.to
    }

    /// Where it is, and how fast it goes.
    fn state(&self, now: f64) -> (f32, f32) {
        if self.done(now) {
            return (self.to, 0.0);
        }
        let time = (now - self.start).max(0.0) as f32;
        let pull = SETTLED / self.long;
        let away = self.from - self.to;
        let push = self.speed + pull * away;
        let left = (-pull * time).exp();
        let value = self.to + (away + push * time) * left;
        let speed = (push - pull * (away + push * time)) * left;
        (value, speed)
    }

    pub fn value(&self, now: f64) -> f32 {
        self.state(now).0
    }

    /// From where it is to another place, in so many seconds.
    pub fn aim(&mut self, now: f64, to: f32, long: f32) {
        if to == self.to {
            return;
        }
        let (from, speed) = self.state(now);
        *self = Self {
            from,
            to,
            speed,
            start: now,
            long,
        };
    }
}

/// The values the drawing asks for by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Track {
    /// The pointer is over it.
    Over(Id),
    /// It is on, or it is the chosen one.
    On(Id),
    /// It is being pressed.
    Down(Id),
    /// The box that goes from one to another of the same row: which row, and
    /// each of its four sides.
    Pill(usize, u8),
    /// The mark of the keyboard.
    Focus(u8),
    /// Where the piece on its way would land.
    Slot(u8),
    /// What can be grabbed.
    Grip(Piece),
    /// What is under the terminal, when it is another place or another group.
    Content,
    Tiles,
    /// The options of a piece.
    Pop,
    Scroll,
    /// What comes with "more": of a place, or of a piece.
    Detail(bool),
    /// How tall the terminal is.
    Tall,
    Drag,
}

/// The clock of the window, and everything that is moving.
#[derive(Debug, Default)]
pub struct Motion {
    pub now: f64,
    /// Without it, everything is where it goes at once.
    pub still: bool,
    all: HashMap<Track, (Tween, bool)>,
}

impl Motion {
    /// The value of something on its way to `to`. The first time it is asked
    /// for, it is there already.
    pub fn to(&mut self, track: Track, to: f32, long: f32) -> f32 {
        self.from(track, to, to, long)
    }

    /// The same, for something that comes from `from` the first time.
    pub fn from(&mut self, track: Track, from: f32, to: f32, long: f32) -> f32 {
        if self.still {
            self.all.remove(&track);
            return to;
        }
        let now = self.now;
        let (tween, asked) = self
            .all
            .entry(track)
            .or_insert_with(|| (Tween::at(from), true));
        *asked = true;
        tween.aim(now, to, long);
        tween.value(now)
    }

    /// Takes it somewhere without moving: the next time it comes from there.
    pub fn put(&mut self, track: Track, value: f32) {
        self.all.insert(track, (Tween::at(value), true));
    }

    /// Forgets where some things were: what takes their place does not come
    /// from there.
    pub fn forget(&mut self, which: impl Fn(&Track) -> bool) {
        self.all.retain(|track, _| !which(track));
    }

    /// Something has not arrived yet.
    pub fn busy(&self) -> bool {
        self.all.values().any(|(tween, _)| !tween.done(self.now))
    }

    /// After a frame: what nobody asked for is not there any more.
    pub fn sweep(&mut self) {
        self.all.retain(|_, (_, asked)| std::mem::take(asked));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_gets_there_and_stays() {
        let mut tween = Tween::at(10.0);
        assert!(tween.done(0.0));
        tween.aim(1.0, 110.0, 0.2);
        assert_eq!(tween.value(1.0), 10.0);
        let mut last = 10.0;
        for n in 1..=48 {
            let value = tween.value(1.0 + f64::from(n) / 240.0);
            assert!(value >= last && value <= 110.0, "{n}: {value}");
            last = value;
        }
        assert!(tween.done(1.21) && tween.value(1.21) == 110.0);
        // Nearly all of the way is done by the middle of its time.
        assert!(tween.value(1.1) > 95.0);
    }

    /// Whatever the frames there were in between, it is in the same place.
    #[test]
    fn frames_do_not_count() {
        let mut slow = Motion::default();
        let mut fast = Motion::default();
        for motion in [&mut slow, &mut fast] {
            motion.to(Track::Pop, 0.0, MOVE);
        }
        for n in 0..=24 {
            fast.now = f64::from(n) / 240.0;
            fast.to(Track::Pop, 1.0, MOVE);
        }
        slow.to(Track::Pop, 1.0, MOVE);
        slow.now = 0.1;
        let (a, b) = (
            slow.to(Track::Pop, 1.0, MOVE),
            fast.to(Track::Pop, 1.0, MOVE),
        );
        assert!((a - b).abs() < 1e-3, "{a} {b}");
    }

    #[test]
    fn it_turns_without_a_jump() {
        let mut tween = Tween::at(0.0);
        tween.aim(0.0, 100.0, 0.2);
        let now = 0.05;
        let (before, speed) = tween.state(now);
        tween.aim(now, -50.0, 0.2);
        let (after, same) = tween.state(now);
        assert!((before - after).abs() < 1e-3 && (speed - same).abs() < 0.1);
        let soon = tween.value(now + 1.0 / 240.0);
        assert!((soon - after).abs() < 8.0, "{after} {soon}");
        assert_eq!(tween.value(1.0), -50.0);
    }

    #[test]
    fn without_motion_all_is_there_at_once() {
        let mut motion = Motion {
            still: true,
            ..Motion::default()
        };
        assert_eq!(motion.from(Track::Pop, 0.0, 1.0, MOVE), 1.0);
        assert_eq!(motion.to(Track::Pop, 0.0, MOVE), 0.0);
        assert!(!motion.busy());
    }
}
