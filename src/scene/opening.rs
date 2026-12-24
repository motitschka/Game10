//! The opening: the island comes up out of the water, the shark lands on it, the fins of the app's
//! name rise and its letters pop up between them. Then the name flies off and Home comes.
//!
//! [`Opening`] knows only when what happens; the [`Scene`](super::Scene) does it.

use super::math::*;
use super::models::Part;
use super::{DrawList, FOCAL, on_design, past};
use crate::wordmark;

/// The camera, as in [`HOME`](super::HOME).
pub const LENS: [f32; 5] = [0.0, 0.0, 1.7, 8.4, 0.06];

/// When the shark falls into the picture and lands, in seconds.
const FALL: f32 = 0.75;
const LANDS: f32 = 1.25;
/// How high up it falls from.
const HIGH: f32 = 8.0;
/// When the island comes up, how long that takes, and from how far down.
const RISE: f32 = 0.1;
const RISES_FOR: f32 = 0.85;
const DEEP: f32 = 2.4;
/// When the shark greets, and waves.
const GREETS: f32 = 1.3;
const WAVES: f32 = 1.9;
/// When the name flies off, the camera goes to Home, and Home shows.
const LEAVES: f32 = 3.12;
const TURNS: f32 = 3.15;
const SHOWS: f32 = 3.3;
/// When the shark turns to the handheld, with a small jump.
const HOPS: f32 = 3.8;
/// How long the name takes to fly off.
const LEAVES_FOR: f32 = 0.33;

/// When the credit is there.
const CREDIT: (f32, f32) = (1.75, 3.1);

/// What happens now, for the scene to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    Land,
    Greet,
    Wave,
    /// The camera sets off to where it is on Home.
    Turn,
    /// Home shows.
    Show,
    /// The shark turns to the handheld.
    Hop,
}

const CUES: [(f32, Cue); 6] = [
    (LANDS, Cue::Land),
    (GREETS, Cue::Greet),
    (WAVES, Cue::Wave),
    (TURNS, Cue::Turn),
    (SHOWS, Cue::Show),
    (HOPS, Cue::Hop),
];

#[derive(Debug, Clone, Copy, Default)]
pub struct Opening {
    t: f32,
    /// When the player skipped the rest.
    skipped: Option<f32>,
}

impl Opening {
    /// Moves on by `dt` seconds; returns what happens in them.
    pub fn step(&mut self, dt: f32) -> impl Iterator<Item = Cue> + use<> {
        let (from, to) = (self.t, self.t + dt);
        self.t = to;
        // All that was still to come has happened when it was skipped.
        let skipped = self.skipped.is_some();
        CUES.into_iter()
            .filter(move |&(at, _)| !skipped && from < at && at <= to)
            .map(|(_, cue)| cue)
    }

    /// Ends it now; returns what has to happen at once.
    pub fn skip(&mut self) -> impl Iterator<Item = Cue> + use<> {
        let t = self.t;
        self.skipped = Some(t);
        CUES.into_iter()
            .filter(move |&(at, cue)| at > t && !matches!(cue, Cue::Greet | Cue::Wave))
            .map(|(_, cue)| cue)
    }

    /// How far it is, in seconds.
    pub fn time(&self) -> f32 {
        self.t
    }

    /// Whether Home isn't there yet.
    pub fn hides_home(&self) -> bool {
        self.skipped.is_none() && self.t < SHOWS
    }

    /// Whether the camera still looks at the name.
    pub fn has_camera(&self) -> bool {
        self.skipped.is_none() && self.t < TURNS
    }

    /// Whether the shark still faces the player.
    pub fn has_shark(&self) -> bool {
        self.skipped.is_none() && self.t < HOPS
    }

    pub fn has_landed(&self) -> bool {
        self.skipped.is_some() || self.t >= LANDS
    }

    pub fn is_over(&self) -> bool {
        match self.skipped {
            Some(at) => self.t > at + LEAVES_FOR,
            None => self.t > HOPS,
        }
    }

    /// How far below its place the island is.
    pub fn sunk(&self) -> f32 {
        if self.skipped.is_some() {
            return 0.0;
        }
        (1.0 - past((self.t - RISE) / RISES_FOR)) * DEEP
    }

    /// How high above the island the shark is.
    pub fn height(&self) -> f32 {
        if self.has_landed() {
            return 0.0;
        }
        HIGH * (1.0 - self.fallen().powi(2))
    }

    /// How far it has fallen, from 0 to 1.
    pub fn fallen(&self) -> f32 {
        ((self.t - FALL) / (LANDS - FALL)).clamp(0.0, 1.0)
    }

    /// How much of the credit is there, from 0 to 1, and how long it has been there, in seconds.
    pub fn credit(&self) -> (f32, f32) {
        const COMES_FOR: f32 = 0.16;
        const GOES_FOR: f32 = 0.14;
        let (from, to) = CREDIT;
        let to = self.skipped.map_or(to, |at| at.min(to));
        let age = (self.t - from).max(0.0);
        let here = (age.min(to - from).max(0.0) / COMES_FOR).min(1.0);
        (here * (1.0 - ((self.t - to) / GOES_FOR).clamp(0.0, 1.0)), age)
    }

    /// Draws the name in front of the `camera`.
    pub fn draw_name(&self, list: &mut DrawList, camera: &M4) {
        /// On the design 1920 wide: the name's width, and its middle from the top of 1080.
        const WIDTH: f32 = 1500.0;
        const Y: f32 = 330.0;
        /// How far away it is, and how far up it flies off.
        const AWAY: f32 = 5.4;
        const UP: f32 = 620.0;
        /// How long a letter takes to come.
        const COMES_FOR: f32 = 0.38;
        const EDGE: f32 = 0.75;
        // What hasn't come by the time it is skipped doesn't come any more.
        let came = self.skipped.map_or(self.t, |at| at.min(self.t));
        let leaves = self.skipped.map_or(LEAVES, |at| at.min(LEAVES));
        let gone = smooth(0.0, LEAVES_FOR, self.t - leaves);
        if gone >= 1.0 {
            return;
        }
        let whole = wordmark::whole();
        let pixel = WIDTH / whole;
        let size = pixel / FOCAL * AWAY;
        for (i, (ch, left)) in wordmark::places().enumerate() {
            let n = i as f32;
            let is_fin = ch == 'A';
            // The first fins come as the shark lands, or one would be in front of its face.
            let from = if is_fin { 1.2 + n * 0.03 } else { 1.35 + n * 0.045 };
            if came < from {
                continue;
            }
            let k = past((came - from) / COMES_FOR);
            // A fin rises, a letter turns up from below.
            let (up, turn) = if is_fin { (-160.0, 0.0) } else { (40.0, 1.6) };
            let x = (left + wordmark::width(ch) / 2.0 - whole / 2.0) * pixel;
            let y = Y - gone * gone * UP - (1.0 - k) * up + (self.t * 5.0 + n).sin() * 5.0;
            let at = mm([
                *camera,
                on_design(960.0 + x, y, AWAY),
                turn_y(-x / 2600.0 + (1.0 - k) * turn),
                turn_x(0.12),
                stretch(size, size * k.max(0.02), size),
                shift(0.0, -wordmark::HEIGHT / 2.0, 0.0),
            ]);
            list.draw(Part::of_name(ch), at, EDGE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything that happens until it is over, a sixtieth of a second at a time.
    fn play(opening: &mut Opening) -> Vec<Cue> {
        let mut cues = Vec::new();
        while !opening.is_over() {
            cues.extend(opening.step(1.0 / 60.0));
        }
        cues
    }

    #[test]
    fn everything_happens_once_in_its_order_and_it_ends() {
        let mut opening = Opening::default();
        assert_eq!(play(&mut opening), CUES.map(|(_, cue)| cue));
        assert!((3.8..3.9).contains(&opening.t), "{}", opening.t);
        assert!(!opening.hides_home());
        assert_eq!((opening.height(), opening.sunk()), (0.0, 0.0));
    }

    #[test]
    fn skipped_it_does_the_rest_at_once_but_no_greeting() {
        for (after, rest) in [
            (0.3, vec![Cue::Land, Cue::Turn, Cue::Show, Cue::Hop]),
            (2.0, vec![Cue::Turn, Cue::Show, Cue::Hop]),
        ] {
            let mut opening = Opening::default();
            let _ = opening.step(after).count();
            assert!(opening.hides_home());
            assert_eq!(opening.skip().collect::<Vec<_>>(), rest);
            assert!(!opening.hides_home() && opening.has_landed());
            assert_eq!((opening.height(), opening.sunk()), (0.0, 0.0));
            assert_eq!(play(&mut opening), [], "nothing happens twice");
            assert!(opening.t < after + 0.4, "over soon: {}", opening.t);
        }
    }

    #[test]
    fn the_credit_can_be_read_and_goes_with_the_name() {
        let credit = |t: f32| {
            let mut opening = Opening::default();
            let _ = opening.step(t).count();
            opening.credit().0
        };
        assert_eq!(credit(1.7), 0.0);
        assert_eq!((credit(2.0), credit(3.0)), (1.0, 1.0));
        assert_eq!(credit(3.3), 0.0);
        let mut opening = Opening::default();
        let _ = opening.step(1.0).count();
        let _ = opening.skip().count();
        let _ = opening.step(1.0).count();
        assert_eq!(opening.credit().0, 0.0, "it doesn't come after a skip");
    }

    #[test]
    fn a_skipped_name_brings_no_more_letters_and_flies_off() {
        let count = |opening: &Opening| {
            let mut list = DrawList::default();
            opening.draw_name(&mut list, &scale(1.0));
            list.draws.len()
        };
        let mut opening = Opening::default();
        let _ = opening.step(1.3).count();
        let fins = count(&opening);
        assert!((1..11).contains(&fins), "{fins}");
        let _ = opening.skip().count();
        let _ = opening.step(0.1).count();
        assert_eq!(count(&opening), fins);
        let _ = opening.step(0.4).count();
        assert_eq!(count(&opening), 0);
        let mut whole = Opening::default();
        let _ = whole.step(2.5).count();
        assert_eq!(count(&whole), 11);
    }
}
