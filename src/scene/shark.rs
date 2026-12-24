//! The red shark: how it stands, jumps from island to island, and handles the handheld.
//!
//! Every joint is a spring, so poses run into each other. On the way to another Shelf the shark
//! snaps the handheld shut and pockets it, crouches with its head already turned, leaps seen from
//! the side, lands feet first and takes the handheld out again. The arm never gets longer than
//! [`REACH`]: when the handheld is further away, the hand lets go. On the way between Home and Systems
//! it lets go of the handheld, turns a somersault and catches it again.

use super::DrawList;
use super::math::*;
use super::models::{Part, pocket};
use super::world::{Place, Splash};

/// A joint, or another number of the pose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum J {
    /// How high the body is.
    Up,
    Lean,
    Roll,
    Twist,
    /// Squashed (under 1) or stretched.
    Squash,
    HeadX,
    HeadY,
    HeadZ,
    Jaw,
    LeftX,
    LeftY,
    LeftZ,
    LeftTilt,
    RightX,
    RightY,
    RightZ,
    RightTilt,
    /// Where the left hand is.
    HandX,
    HandY,
    HandZ,
    TailX,
    TailY,
}

const JOINTS: usize = J::TailY as usize + 1;

/// The pose at rest; the other poses change some of it.
const REST: [(J, f32); JOINTS] = [
    (J::Up, 0.66),
    (J::Lean, 0.0),
    (J::Roll, 0.0),
    (J::Twist, 0.0),
    (J::Squash, 1.0),
    (J::HeadX, 0.0),
    (J::HeadY, 0.0),
    (J::HeadZ, 0.0),
    (J::Jaw, 0.3),
    (J::LeftX, -0.26),
    (J::LeftY, 0.0),
    (J::LeftZ, 0.05),
    (J::LeftTilt, 0.0),
    (J::RightX, 0.28),
    (J::RightY, 0.0),
    (J::RightZ, 0.1),
    (J::RightTilt, 0.0),
    (J::HandX, -0.8),
    (J::HandY, 0.95),
    (J::HandZ, 0.35),
    (J::TailX, 0.0),
    (J::TailY, 0.5),
];

/// The poses on Home, one after another as the player moves on.
const POSES: [&[(J, f32)]; 5] = [
    &[
        (J::Lean, 0.06),
        (J::Roll, -0.1),
        (J::Twist, 0.1),
        (J::HeadX, -0.02),
        (J::HeadZ, 0.12),
        (J::LeftX, -0.3),
        (J::RightX, 0.3),
        (J::RightZ, 0.12),
        (J::HandX, -0.78),
        (J::HandY, 1.72),
        (J::HandZ, 0.35),
    ],
    &[
        (J::Lean, 0.14),
        (J::Roll, -0.24),
        (J::Twist, 0.3),
        (J::HeadX, -0.04),
        (J::HeadZ, 0.2),
        (J::LeftX, -0.62),
        (J::LeftY, 0.5),
        (J::LeftZ, -0.42),
        (J::LeftTilt, 0.9),
        (J::RightX, 0.1),
        (J::RightZ, 0.06),
        (J::HandX, -1.02),
        (J::HandY, 1.3),
        (J::HandZ, -0.25),
    ],
    &[
        (J::Lean, -0.06),
        (J::Roll, 0.1),
        (J::Twist, -0.12),
        (J::HeadX, 0.04),
        (J::HeadZ, -0.14),
        (J::LeftX, -0.44),
        (J::RightX, 0.34),
        (J::RightZ, 0.2),
        (J::HandX, -0.62),
        (J::HandY, 0.74),
        (J::HandZ, 0.34),
        (J::Up, 0.62),
    ],
    &[
        (J::Lean, 0.02),
        (J::Roll, -0.16),
        (J::Twist, 0.22),
        (J::HeadZ, 0.06),
        (J::LeftX, -0.2),
        (J::RightX, 0.42),
        (J::RightY, 0.34),
        (J::RightZ, 0.42),
        (J::RightTilt, -0.5),
        (J::HandX, -0.95),
        (J::HandY, 1.9),
        (J::HandZ, 0.1),
    ],
    &[
        (J::Lean, 0.24),
        (J::Roll, -0.04),
        (J::Twist, 0.16),
        (J::HeadX, -0.16),
        (J::HeadZ, 0.16),
        (J::LeftX, -0.5),
        (J::LeftZ, -0.12),
        (J::RightX, 0.42),
        (J::RightZ, 0.16),
        (J::HandX, -1.0),
        (J::HandY, 0.95),
        (J::HandZ, -0.35),
        (J::Up, 0.52),
    ],
];

/// The pose on a System's islet, with the handheld small in its hand.
const STROLL: [(J, f32); 4] = [
    (J::HandX, -0.9),
    (J::HandY, 1.25),
    (J::HandZ, 0.3),
    (J::HeadZ, 0.06),
];

/// The pose at the water's edge, next to the handheld, with the feet dangling.
const SIT: [(J, f32); 17] = [
    (J::Up, 0.62),
    (J::Lean, -0.1),
    (J::HeadY, 0.22),
    (J::HeadZ, -0.08),
    (J::LeftX, -0.24),
    (J::LeftY, -0.02),
    (J::LeftZ, 0.62),
    (J::LeftTilt, 0.3),
    (J::RightX, 0.24),
    (J::RightY, -0.02),
    (J::RightZ, 0.62),
    (J::RightTilt, 0.3),
    (J::HandX, -0.72),
    (J::HandY, 0.56),
    (J::HandZ, -0.1),
    (J::TailX, 0.0),
    (J::TailY, 0.7),
];

/// The pose beside a list or a grid, with the handheld up next to its head.
const DESK: [(J, f32); 6] = [
    (J::HandX, -0.7),
    (J::HandY, 0.86),
    (J::HandZ, 0.42),
    (J::Lean, 0.04),
    (J::Twist, -0.2),
    (J::HeadZ, -0.05),
];

/// Asleep, sitting down.
const NAP: [(J, f32); 16] = [
    (J::Up, 0.5),
    (J::Lean, 0.16),
    (J::Roll, -0.1),
    (J::HeadX, 0.24),
    (J::HeadY, 0.12),
    (J::HeadZ, -0.24),
    (J::Jaw, 0.1),
    (J::LeftX, -0.3),
    (J::LeftZ, 0.7),
    (J::LeftTilt, 0.1),
    (J::RightX, 0.3),
    (J::RightZ, 0.66),
    (J::RightTilt, 0.1),
    (J::HandX, -0.5),
    (J::HandY, 0.28),
    (J::HandZ, 0.5),
];

/// How the shark has the handheld.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stance {
    /// Large, held up to the player's face.
    Show,
    /// Small, in its hand.
    Stroll,
    /// Not at all: it sits, and the handheld stands next to it.
    Sit,
    /// Large, at the right of the picture, beside a list or a grid.
    Desk,
}

/// A moment of the leap: the joints it takes over from the pose, and where the free right hand is.
#[derive(Debug, Clone, Copy)]
struct Air {
    lean: f32,
    head: f32,
    left: V3,
    left_tilt: f32,
    right: V3,
    right_tilt: f32,
    left_hand: V3,
    right_hand: V3,
    tail: [f32; 2],
}

const TAKE_OFF: Air = Air {
    lean: 0.5,
    head: -0.3,
    left: [-0.2, 0.44, 0.44],
    left_tilt: -0.35,
    right: [0.2, 0.08, -0.5],
    right_tilt: 0.95,
    left_hand: [-0.5, 1.45, 0.62],
    right_hand: [0.62, 0.75, -0.55],
    tail: [0.5, 0.1],
};
const TOP: Air = Air {
    lean: 0.16,
    head: -0.16,
    left: [-0.22, 0.5, 0.34],
    left_tilt: -0.1,
    right: [0.24, 0.38, -0.34],
    right_tilt: 0.8,
    left_hand: [-1.0, 1.42, -0.05],
    right_hand: [1.0, 1.42, -0.05],
    tail: [0.55, 0.55],
};
const TOUCH_DOWN: Air = Air {
    lean: -0.26,
    head: 0.16,
    left: [-0.24, 0.2, 0.5],
    left_tilt: -0.5,
    right: [0.24, 0.26, 0.42],
    right_tilt: -0.45,
    left_hand: [-0.8, 1.68, -0.3],
    right_hand: [0.8, 1.68, -0.3],
    tail: [0.5, 1.15],
};

/// The whole of a jump on the spot, and of a somersault's middle.
const TUCK: Air = Air {
    lean: 0.06,
    head: -0.12,
    left: [-0.3, 0.26, 0.16],
    left_tilt: 0.5,
    right: [0.3, 0.26, 0.16],
    right_tilt: 0.5,
    left_hand: [-0.95, 1.6, 0.1],
    right_hand: [0.95, 1.6, 0.1],
    tail: [0.0, 0.9],
};

/// In the air on the spot, between two islets.
const HOVER: Air = Air {
    lean: 0.38,
    head: -0.24,
    left: [-0.24, 0.12, -0.12],
    left_tilt: 0.7,
    right: [0.26, 0.26, 0.12],
    right_tilt: 0.45,
    left_hand: [-1.0, 1.3, 0.25],
    right_hand: [0.9, 1.2, 0.3],
    tail: [0.5, -0.2],
};
/// Flying fast: flat, one fist ahead.
const GLIDE: Air = Air {
    lean: 1.12,
    head: -0.86,
    left: [-0.2, 0.4, -0.66],
    left_tilt: 1.35,
    right: [0.2, 0.28, -0.6],
    right_tilt: 1.35,
    left_hand: [-0.3, 1.12, 1.35],
    right_hand: [0.62, 0.9, 0.7],
    tail: [0.55, -1.75],
};

impl Air {
    fn mix(&self, other: &Air, t: f32) -> Air {
        Air {
            lean: lerp(self.lean, other.lean, t),
            head: lerp(self.head, other.head, t),
            left: mix(self.left, other.left, t),
            left_tilt: lerp(self.left_tilt, other.left_tilt, t),
            right: mix(self.right, other.right, t),
            right_tilt: lerp(self.right_tilt, other.right_tilt, t),
            left_hand: mix(self.left_hand, other.left_hand, t),
            right_hand: mix(self.right_hand, other.right_hand, t),
            tail: [
                lerp(self.tail[0], other.tail[0], t),
                lerp(self.tail[1], other.tail[1], t),
            ],
        }
    }

    /// The pose at `k` of the flight, from 0 to 1.
    fn during(k: f32) -> Air {
        if k < 0.5 {
            TAKE_OFF.mix(&TOP, smooth(0.1, 0.5, k))
        } else {
            TOP.mix(&TOUCH_DOWN, smooth(0.5, 0.86, k))
        }
    }

    /// What the leap makes of `joint`; `None` where the pose goes on.
    fn joint(&self, joint: J) -> Option<f32> {
        Some(match joint {
            J::Lean => self.lean,
            J::HeadX => self.head,
            J::LeftX => self.left[0],
            J::LeftY => self.left[1],
            J::LeftZ => self.left[2],
            J::LeftTilt => self.left_tilt,
            J::RightX => self.right[0],
            J::RightY => self.right[1],
            J::RightZ => self.right[2],
            J::RightTilt => self.right_tilt,
            J::HandX => self.left_hand[0],
            J::HandY => self.left_hand[1],
            J::HandZ => self.left_hand[2],
            J::TailX => self.tail[0],
            J::TailY => self.tail[1],
            _ => return None,
        })
    }
}

/// How a jump goes.
#[derive(Debug, Clone, Copy)]
pub struct Leap {
    /// In seconds, without the time on the ground.
    pub dur: f32,
    pub height: f32,
    /// Seen from the side, facing left (-1) or right (1); 0 = facing the player, tucked up.
    pub dir: f32,
    /// The camera goes along, from one place to the other, and the hand lets go of the handheld.
    pub ride: Option<(Place, Place)>,
    /// How far the way there bends, and where to: past what stands in it.
    pub bend: V3,
    /// With a somersault.
    pub flip: bool,
    /// The handheld goes into the pocket first.
    pub pocket: bool,
}

/// A jump on its way.
#[derive(Debug, Clone)]
struct Hop {
    /// From 0 to 1.
    t: f32,
    /// In seconds, the time on the ground before the leap included.
    dur: f32,
    /// The share of `t` before the leap: the handheld goes into the pocket, then the crouch.
    wind: f32,
    /// When the crouch starts, until it has.
    crouch_at: Option<f32>,
    height: f32,
    dir: f32,
    flip: bool,
    left_ground: bool,
    /// It comes down from flying.
    alights: bool,
    from: Place,
    to: Place,
    ride: Option<(Place, Place)>,
    bend: V3,
}

/// How long the crouch takes, in seconds.
const CROUCH: f32 = 0.11;
/// How long the shark waits with the crouch for the handheld to go into the pocket.
const POCKETING: f32 = 0.17;

impl Hop {
    /// How far the leap itself is after `t`, from 0 to 1.
    fn flight(&self, t: f32) -> f32 {
        ((t - self.wind) / (1.0 - self.wind)).clamp(0.0, 1.0)
    }

    fn in_the_air(&self) -> bool {
        (0.0001..0.97).contains(&self.flight(self.t))
    }
}

/// From `a` to `b` at `e` of the way: over the edge first, then down, or up and over it.
fn ride_height(a: f32, b: f32, e: f32) -> f32 {
    let k = if b < a { e.powi(3) } else { 1.0 - (1.0 - e).powi(3) };
    lerp(a, b, k) + (e * std::f32::consts::PI).sin() * 0.9
}

fn ease(k: f32) -> f32 {
    k * k * (3.0 - 2.0 * k)
}

/// A place on the way from `a` to `b`, along with the camera.
fn ride(a: &Place, b: &Place, e: f32) -> Place {
    let mut on = way(a, b, e);
    on.at[1] = ride_height(a.at[1], b.at[1], e);
    on
}

/// A place on the straight way from `a` to `b`.
fn way(a: &Place, b: &Place, e: f32) -> Place {
    Place {
        at: mix(a.at, b.at, e),
        yaw: lerp(a.yaw, b.yaw, e),
    }
}

/// The furthest the hand holds on to the handheld, measured from the shoulder.
pub const REACH: f32 = 2.75;
/// The same for the small handheld in its hand.
const SMALL_REACH: f32 = 1.2;
/// One bone of an arm.
const BONE: f32 = 0.4;
const SHOULDER: V3 = [0.37, 0.6, 0.02];
/// How far the lid is open, in radians: in the hand, and in the pocket.
const OPEN: f32 = 0.62;
const OPEN_SMALL: f32 = 0.5;
const OPEN_WIDE: f32 = 1.42;
const SHUT: f32 = 2.98;

/// The handheld, and whether it is in the hand or in the pocket.
#[derive(Debug, Clone)]
struct Handheld {
    open: Spring,
    kick: Spring,
    squash: Spring,
    /// Seconds since the last signal rings, and the way they go.
    signal: f32,
    signal_dir: f32,
    /// Seconds since it last showed another Game.
    shown: f32,
    /// 0 = in the hand, 1 = in the pocket.
    pocketed: f32,
    to_pocket: bool,
    /// 1 = the hand has it.
    grab: f32,
    /// 1 = the hand goes to it, 0 = the hand rests while it stands by itself.
    hold: Spring,
    /// How large the hand is drawn, right after it let go of the large handheld.
    hand_size: f32,
}

#[derive(Debug, Clone)]
pub struct Shark {
    joints: [Spring; JOINTS],
    stance: Stance,
    pose: usize,
    me: Place,
    turn: Spring,
    hop: Option<Hop>,
    flying: bool,
    /// Seconds to the next spray under it while it flies.
    spray: f32,
    /// How much of the pose is the leap's, from 0 to 1, and the leap's pose.
    air: f32,
    airborne: Air,
    /// The somersault's angle.
    flip: f32,
    /// How far an islet gives way under it.
    dip: Spring,
    handheld: Handheld,
    /// Where it looks: -1 left, 1 right.
    look: f32,
    asleep: bool,
    /// Without the handheld, in the opening.
    empty_handed: bool,
    /// Seconds to the next blink and wave, and since the last wave began.
    blink: f32,
    next_wave: f32,
    waving: f32,
    rng: Rng,
    /// The right arm's length in the last picture.
    #[cfg(test)]
    pub arm: f32,
}

/// Where everything is that hangs on the shark, for the picture.
pub struct Drawn {
    /// The handheld's hinge.
    pub handheld: M4,
    /// How many of the list's first parts are the shark's own: they cast its shadow.
    pub parts: usize,
}

impl Shark {
    /// Standing at `at`.
    pub fn new(at: Place, stance: Stance) -> Shark {
        let mut shark = Shark {
            joints: REST.map(|(_, x)| Spring::new(x, 2.3, 0.5)),
            stance,
            pose: 0,
            me: at,
            turn: Spring::new(0.0, 3.1, 0.62),
            hop: None,
            flying: false,
            spray: 0.0,
            air: 0.0,
            airborne: TAKE_OFF,
            flip: 0.0,
            dip: Spring::new(0.0, 1.5, 0.26),
            handheld: Handheld {
                open: Spring::new(OPEN, 1.6, 0.7),
                kick: Spring::new(0.0, 2.6, 0.34),
                squash: Spring::new(1.0, 2.8, 0.4),
                signal: 9.0,
                shown: 9.0,
                signal_dir: 1.0,
                pocketed: 0.0,
                to_pocket: false,
                grab: 1.0,
                hold: Spring::new(1.0, 1.5, 1.0),
                hand_size: 1.0,
            },
            look: 0.0,
            asleep: false,
            empty_handed: false,
            blink: 1.5,
            next_wave: 6.0,
            waving: 9.0,
            rng: Rng::new(7),
            #[cfg(test)]
            arm: 0.0,
        };
        shark.strike_pose();
        for j in &mut shark.joints {
            j.set(j.to);
        }
        let Handheld { open, hold, .. } = &mut shark.handheld;
        open.set(open.to);
        hold.set(hold.to);
        shark
    }

    /// Has the handheld in another way from now on. `again` starts over with the first pose.
    pub fn take_stance(&mut self, stance: Stance, again: bool) {
        self.stance = stance;
        if again {
            self.pose = 0;
        }
        self.strike_pose();
    }

    fn joint(&mut self, j: J) -> &mut Spring {
        &mut self.joints[j as usize]
    }

    fn strike_pose(&mut self) {
        let (pose, open) = match self.stance {
            Stance::Show => (POSES[self.pose], OPEN),
            Stance::Stroll => (STROLL.as_slice(), OPEN_SMALL),
            Stance::Sit => (SIT.as_slice(), OPEN_WIDE),
            Stance::Desk => (DESK.as_slice(), OPEN),
        };
        let nap: &[(J, f32)] = if self.asleep { &NAP } else { &[] };
        for &(j, x) in REST.iter().chain(pose).chain(nap) {
            self.joint(j).to = x;
        }
        self.handheld.open.to = open;
        self.handheld.hold.to = if self.stance == Stance::Sit { 0.0 } else { 1.0 };
    }

    /// Falls asleep or wakes up.
    pub fn sleep(&mut self, asleep: bool) {
        if self.asleep == asleep {
            return;
        }
        self.asleep = asleep;
        self.strike_pose();
        if !asleep {
            self.joint(J::Jaw).v += 6.0;
            self.joint(J::Up).v -= 4.0;
        }
    }

    /// Has the handheld or doesn't.
    pub fn set_empty_handed(&mut self, empty_handed: bool) {
        self.empty_handed = empty_handed;
    }

    /// Falls from the sky, `k` of the way (0 to 1): tucked up, until its feet reach the ground.
    pub fn fall(&mut self, k: f32) {
        self.airborne = TUCK;
        self.air = 1.0 - smooth(0.86, 1.0, k);
        self.joint(J::Jaw).to = 0.55;
    }

    /// Stands at `at` at once.
    pub fn set_down(&mut self, at: Place) {
        self.me = at;
    }

    /// Lands from the sky.
    pub fn touch_down(&mut self, splash: &mut Splash) {
        self.air = 0.0;
        self.joint(J::Squash).v -= 9.0;
        self.joint(J::Up).v -= 5.0;
        splash.burst(self.me.at, 20, 2.6, &mut self.rng);
    }

    /// Throws the handheld at the player, `t` seconds in: it swings back, throws, and looks after it.
    pub fn throw(&mut self, t: f32) {
        let (lean, up, front) = match t {
            ..0.3 => (-0.25, 1.75, -0.2),
            ..0.8 => (0.35, 1.75, 0.8),
            _ => (-0.1, 0.9, 0.8),
        };
        let side = self.joint(J::HandX).x;
        for (j, x) in [
            (J::Lean, lean),
            (J::HandX, side),
            (J::HandY, up),
            (J::HandZ, front),
            (J::Jaw, 0.55),
        ] {
            self.joint(j).to = x;
        }
        // Nearly flat, so that its screen faces the player.
        self.handheld.open.to = 0.1;
    }

    /// Stands as it did before the throw.
    pub fn catch(&mut self) {
        self.strike_pose();
    }

    /// Raises its hand to the player.
    pub fn greet(&mut self) {
        self.joint(J::HandX).to = -0.95;
        self.joint(J::HandY).to = 1.9;
    }

    pub fn wave(&mut self) {
        self.waving = 0.0;
    }

    /// Looks at what is chosen beside it: `x` and `y` from 0 to 1, from the left and the top.
    pub fn watch(&mut self, x: f32, y: f32) {
        self.joint(J::HeadY).to = -0.95 + 0.75 * (x / 0.6).clamp(0.0, 1.0);
        self.joint(J::HeadX).to = -0.12 + 0.5 * y.clamp(0.0, 1.0);
        self.look = -1.0;
    }

    /// Reacts to something else being chosen, further on (1) or back (-1).
    pub fn nudge(&mut self, dir: f32) {
        self.handheld.kick.v += dir * 2.2;
        self.joint(J::Up).v -= 0.9;
    }

    pub fn at(&self) -> Place {
        self.me
    }

    pub fn is_jumping(&self) -> bool {
        self.hop.is_some() || self.flying
    }

    /// Flies, now at `at`, to the left (-1) or right (1); `speed` goes from 0, on the spot, to 1.
    pub fn fly(&mut self, at: Place, dir: f32, speed: f32, dt: f32) {
        if !self.flying {
            self.flying = true;
            if self.hop.take().is_none() {
                self.airborne = TAKE_OFF;
                self.joint(J::Squash).v += 5.5;
            }
            self.flip = 0.0;
            self.joint(J::Jaw).v += 4.0;
        }
        self.me = at;
        self.turn.to = dir * lerp(0.9, 1.3, speed);
        self.look = dir;
        self.joint(J::HeadY).to = dir * -0.12;
        self.air = follow(self.air, 1.0, 14.0, dt);
        let pose = HOVER.mix(&GLIDE, speed);
        self.airborne = self.airborne.mix(&pose, 1.0 - (-9.0 * dt).exp());
    }

    /// Comes down from flying, to stand at `to`.
    pub fn alight(&mut self, to: Place, dir: f32) {
        self.flying = false;
        self.hop = Some(Hop {
            t: 0.0,
            dur: 0.4,
            wind: 0.0,
            crouch_at: None,
            height: 0.12,
            dir,
            flip: false,
            left_ground: true,
            alights: true,
            from: self.me,
            to: Place {
                yaw: near(self.me.yaw, to.yaw),
                ..to
            },
            ride: None,
            bend: [0.0; 3],
        });
    }

    /// How far down the islet under it is, in its landing's swing.
    pub fn dip(&self) -> f32 {
        self.dip.x * 0.16
    }

    /// Whether it is still on the way of a jump that the camera goes along with, but for the last bit.
    pub fn is_riding(&self) -> bool {
        self.hop.as_ref().is_some_and(|h| h.ride.is_some() && h.t < 0.85)
    }

    /// 0 while the shark holds the handheld, 1 while it is in the pocket.
    pub fn pocketed(&self) -> f32 {
        self.handheld.pocketed
    }

    /// Whether the handheld is in the pocket or on its way there, rather than on its way out.
    pub fn pocketing(&self) -> bool {
        self.handheld.to_pocket
    }

    /// Reacts to another Game on the handheld, to the left (-1) or right (1). While Games rush by, only
    /// the first one knocks the handheld, or the knocks would add up and bend it out of shape.
    pub fn show_game(&mut self, dir: f32) {
        const RUSH: f32 = 0.14;
        self.look = dir;
        if std::mem::take(&mut self.handheld.shown) < RUSH {
            return;
        }
        self.handheld.kick.v += dir * 9.0;
        self.handheld.squash.v -= 5.0;
        self.handheld.signal = 0.0;
        self.handheld.signal_dir = dir;
        self.pose = (self.pose + 1) % POSES.len();
        self.strike_pose();
        self.joint(J::Up).v -= 2.4;
        self.joint(J::HeadY).v += dir * 7.0;
        self.joint(J::Jaw).v += 5.0;
        self.blink = self.blink.min(0.12);
    }

    /// There is no other Game that way.
    pub fn bump(&mut self, dir: f32) {
        self.handheld.kick.v -= dir * 2.5;
        self.joint(J::HeadY).v -= dir * 5.0;
    }

    /// There is no other Shelf that way.
    pub fn stumble(&mut self) {
        self.joint(J::Up).v -= 3.0;
        self.handheld.squash.v -= 2.0;
    }

    /// The next pose of Home but one, for another Shelf.
    pub fn change_shelf(&mut self) {
        self.pose = (self.pose + 2) % POSES.len();
        self.strike_pose();
        self.handheld.kick.v += 4.0;
        self.handheld.squash.v -= 4.0;
    }

    /// Jumps to stand at `to`. `still` puts it there at once.
    pub fn jump(&mut self, to: Place, leap: Leap, still: bool) {
        let flew = std::mem::take(&mut self.flying);
        if still {
            self.me = to;
            self.hop = None;
            return;
        }
        let up = flew || self.hop.as_ref().is_some_and(Hop::in_the_air);
        let pocketing = if leap.pocket && !up {
            POCKETING * (1.0 - self.handheld.pocketed)
        } else {
            0.0
        };
        let ground = if up || leap.dir == 0.0 {
            0.0
        } else {
            CROUCH + pocketing
        };
        let dur = leap.dur + ground;
        self.hop = Some(Hop {
            t: 0.0,
            dur,
            wind: ground / dur,
            crouch_at: Some(pocketing / dur),
            height: if up { leap.height * 0.45 } else { leap.height },
            dir: leap.dir,
            flip: leap.flip,
            left_ground: false,
            alights: false,
            from: self.me,
            to: Place {
                yaw: near(self.me.yaw, to.yaw),
                ..to
            },
            ride: leap.ride,
            bend: leap.bend,
        });
        self.handheld.to_pocket |= leap.pocket;
    }

    /// The crouch, with the head already turned.
    fn crouch(&mut self, dir: f32, on_the_ground: bool) {
        if dir != 0.0 {
            self.turn.to = dir * 1.22;
            self.look = dir;
            let head = self.joint(J::HeadY);
            head.v += dir * 9.0;
            head.to = dir * -0.12;
        }
        self.joint(J::Squash).v -= if on_the_ground { 7.0 } else { 3.0 };
        if on_the_ground {
            self.joint(J::Up).v -= 3.4;
        }
        self.joint(J::Jaw).v += 4.0;
    }

    /// Where the camera's place is on the jump, `dt` from now; `None` when it doesn't go along.
    pub fn ride(&self, dt: f32) -> Option<Place> {
        let hop = self.hop.as_ref()?;
        let (from, to) = hop.ride.as_ref()?;
        let e = ease(hop.flight((hop.t + dt / hop.dur).min(1.0)));
        Some(ride(from, to, e))
    }

    /// Moves on by `dt` seconds (endless for no movement at all), standing at `home` when it doesn't
    /// jump.
    pub fn step(&mut self, dt: f32, home: Place, splash: &mut Splash) {
        for j in &mut self.joints {
            j.step(dt);
        }
        self.turn.step(dt);
        self.dip.step(dt);
        self.look = follow(self.look, 0.0, 1.6, dt);
        let handheld = &mut self.handheld;
        handheld.open.step(dt);
        handheld.hold.step(dt);
        handheld.kick.step(dt);
        handheld.squash.step(dt);
        handheld.signal += dt;
        handheld.shown += dt;
        if self.hop.is_none() {
            handheld.to_pocket = false;
        }
        if handheld.to_pocket {
            handheld.pocketed = (handheld.pocketed + dt / 0.25).min(1.0);
        } else if handheld.pocketed > 0.0 {
            handheld.pocketed = (handheld.pocketed - dt / 0.32).max(0.0);
            if handheld.pocketed == 0.0 {
                handheld.squash.v -= 3.0;
                handheld.kick.v += 2.0;
            }
        }
        if !dt.is_finite() {
            self.blink = 9.0;
            self.waving = 9.0;
        } else {
            self.blink -= dt;
            if self.blink < 0.0 {
                self.blink = 1.6 + self.rng.roll() * 3.0;
            }
            self.waving += dt;
            self.next_wave -= dt;
            if self.next_wave < 0.0 {
                self.next_wave = 9.0 + self.rng.roll() * 7.0;
                if matches!(self.stance, Stance::Show | Stance::Stroll) && !self.asleep {
                    self.waving = 0.0;
                }
            }
        }
        match self.hop.take() {
            Some(hop) => self.hop = self.leap(hop, dt, splash),
            None if self.flying => self.trail(home.at[1], dt, splash),
            None => self.me = home,
        }
    }

    /// Sprays up the water it flies over, whose islets' floors are at `floor`.
    fn trail(&mut self, floor: f32, dt: f32, splash: &mut Splash) {
        self.spray -= dt;
        if self.spray < 0.0 {
            self.spray = 0.07;
            let [x, _, z] = self.me.at;
            splash.burst([x, floor - super::world::WATER, z], 3, 1.5, &mut self.rng);
        }
    }

    /// Moves along the jump; `None` once it has landed.
    fn leap(&mut self, mut hop: Hop, dt: f32, splash: &mut Splash) -> Option<Hop> {
        hop.t = (hop.t + dt / hop.dur).min(1.0);
        if hop.crouch_at.is_some_and(|at| hop.t >= at) {
            hop.crouch_at = None;
            self.crouch(hop.dir, hop.wind > 0.0);
        }
        let k = hop.flight(hop.t);
        self.me = if hop.ride.is_some() {
            ride(&hop.from, &hop.to, ease(k))
        } else {
            way(&hop.from, &hop.to, k * (1.12 - 0.12 * k))
        };
        self.me.at = add(self.me.at, hop.bend, (k * std::f32::consts::PI).sin());
        // It hangs a little at the top.
        self.me.at[1] += (1.0 - (2.0 * k - 1.0).abs().powf(2.3)) * hop.height;
        if !hop.left_ground && k > 0.0 {
            hop.left_ground = true;
            self.joint(J::Squash).v += 5.5;
            if hop.wind > 0.0 {
                splash.burst(hop.from.at, 7, 1.2, &mut self.rng);
            }
        }
        self.air = smooth(0.0, 0.16, k) * (1.0 - smooth(0.88, 1.0, k));
        if hop.alights {
            self.air = 1.0 - smooth(0.8, 1.0, k);
            self.airborne = self.airborne.mix(&TOUCH_DOWN, 1.0 - (-14.0 * dt).exp());
        } else {
            self.airborne = if hop.dir == 0.0 { TUCK } else { Air::during(k) };
        }
        self.flip = if hop.flip {
            std::f32::consts::TAU * smooth(0.14, 0.8, k)
        } else {
            0.0
        };
        if k > 0.9 {
            // Turns back to the player while it lands.
            self.turn.to = 0.0;
        }
        if hop.t < 1.0 {
            return Some(hop);
        }
        self.air = 0.0;
        self.flip = 0.0;
        self.turn.to = 0.0;
        self.handheld.to_pocket = false;
        self.strike_pose();
        // It lands harder after a real leap than after one on the spot.
        let (squash, down, bits, force) = if hop.dir == 0.0 {
            (6.5, 3.0, 12, 1.7)
        } else {
            (9.0, 4.2, 18, 2.1)
        };
        self.joint(J::Squash).v -= squash;
        self.joint(J::Up).v -= down;
        self.joint(J::Jaw).v += 3.0;
        self.handheld.kick.v += 0.8;
        if self.stance == Stance::Stroll {
            self.dip.v -= 1.5;
        }
        splash.burst(self.me.at, bits, force, &mut self.rng);
        None
    }

    /// How far the lid is open.
    fn lid(&self) -> f32 {
        lerp(
            self.handheld.open.x,
            SHUT,
            smooth(0.0, 0.5, self.handheld.pocketed),
        )
    }

    /// The handheld's way into the pocket of the body `body`: small and shut to a spot over it,
    /// then down into it. Its top still looks out.
    fn stow(&self, held: M4, body: &M4) -> M4 {
        const OVER: f32 = 0.68;
        let spot = |y: f32, z: f32| mm([*body, pocket(), shift(0.0, y, z), scale(0.27)]);
        let k = self.handheld.pocketed;
        if k == 0.0 {
            held
        } else if k < OVER {
            mix_m(&held, &spot(0.42, 0.1), smooth(0.0, OVER, k))
        } else {
            mix_m(&spot(0.42, 0.1), &spot(-0.13, 0.0), smooth(OVER, 1.0, k))
        }
    }

    /// Where the shark is and how it is turned, without the somersault.
    fn upright(&self) -> M4 {
        mm([shift(0.0, self.dip(), 0.0), self.me.matrix(), turn_y(self.turn.x)])
    }

    /// Where the small handheld is while the shark has it in its hand.
    pub fn in_hand(&self) -> M4 {
        let up = self.joints[J::Up as usize].x - 0.66;
        mm([
            self.upright(),
            shift(0.68, 0.92 + up, 0.5),
            turn_y(-0.35),
            turn_x(-0.3),
            turn_z(-0.15),
            scale(0.5),
        ])
    }

    /// Draws the shark, then the handheld, which hangs at `held` while it is in the hand. `t` is
    /// the time in seconds and `dt` the time since the last picture; `still` is Reduced motion.
    pub fn draw(&mut self, list: &mut DrawList, held: M4, t: f32, dt: f32, still: bool) -> Drawn {
        let start = list.draws.len();
        let sq = self.handheld.squash.x;
        // It stands on the ground next to the sitting shark.
        let bob = if still {
            0.0
        } else {
            (t * 2.6).sin() * 0.012 * self.handheld.hold.x
        };
        let held = mm([
            held,
            shift(0.0, 0.7, 0.0),
            turn_y(self.handheld.kick.x * 0.5),
            turn_z(-self.handheld.kick.x * 0.12),
            stretch(1.0 / sq.sqrt(), sq, 1.0),
            shift(0.0, -0.7 + bob, 0.0),
        ]);
        let handheld = self.draw_shark(list, held, t, dt, still);
        let parts = list.draws.len() - start;
        if self.empty_handed {
            return Drawn { handheld, parts };
        }
        list.draw(Part::HandheldTop, handheld, 1.0);
        list.draw(Part::HandheldBottom, mul(&handheld, &turn_x(-self.lid())), 1.0);
        let k = self.handheld.signal / 0.5;
        if k < 1.0 && !still {
            let dir = self.handheld.signal_dir;
            let back = if dir > 0.0 { 0.0 } else { std::f32::consts::PI };
            let rings = mm([
                handheld,
                shift(dir * (0.62 + k * 0.12), 1.25, 0.0),
                turn_y(back),
                scale(0.35 + k * 0.55),
            ]);
            list.draw(Part::Signal, rings, 1.0);
        }
        Drawn { handheld, parts }
    }

    /// Draws the shark itself and returns where the handheld is.
    fn draw_shark(&mut self, list: &mut DrawList, held: M4, t: f32, dt: f32, still: bool) -> M4 {
        const EDGE: f32 = 0.5;
        let air = self.air;
        let joints = self.joints.map(|s| s.x);
        let airborne = self.airborne;
        let j = |joint: J| {
            let x = joints[joint as usize];
            airborne.joint(joint).map_or(x, |a| lerp(x, a, air))
        };
        // What only the pose decides, the leap switches off.
        let grounded = |joint: J| joints[joint as usize] * (1.0 - air);
        let idle = if still { 0.0 } else { 1.0 };
        let mut whole = self.upright();
        if self.flip != 0.0 {
            // Round its middle.
            whole = mm([
                whole,
                shift(0.0, 0.8, 0.0),
                turn_x(self.flip),
                shift(0.0, -0.8, 0.0),
            ]);
        }
        let direction = |d: V3| at(&turn_only(&whole), d);

        let beat = (t * 5.2).sin() * idle * (1.0 - air);
        let sq = (joints[J::Squash as usize] + beat * 0.012).clamp(0.6, 1.4);
        let body = mm([
            whole,
            shift(0.0, joints[J::Up as usize] + beat * 0.018, 0.0),
            turn_y(grounded(J::Twist)),
            turn_x(j(J::Lean)),
            turn_z(grounded(J::Roll)),
            stretch(1.0 / sq.sqrt(), sq, 1.0 / sq.sqrt()),
        ]);
        list.draw(Part::Body, body, EDGE);
        list.draw(Part::Pouch, body, EDGE);
        let handheld = self.stow(held, &body);

        // The head looks at the player, or for a moment towards the Game they move to.
        let head = mm([
            body,
            shift(0.0, 1.02, 0.06),
            turn_y(
                joints[J::HeadY as usize] - joints[J::Twist as usize] * 0.6 + (t * 0.7).sin() * 0.05 * idle,
            ),
            turn_x(j(J::HeadX) - 0.2 + (t * 5.2 + 0.9).sin() * 0.02 * idle),
            turn_z(joints[J::HeadZ as usize]),
        ]);
        list.draw(Part::Head, head, EDGE);
        let bite = (joints[J::Jaw as usize] + air * 0.16).clamp(0.1, 0.6);
        let jaw = mm([head, shift(0.0, -0.1, 0.06), turn_x(bite), shift(0.0, 0.1, -0.06)]);
        list.draw(Part::Jaw, jaw, EDGE);
        let look = (self.look * 0.05).clamp(-0.045, 0.045);
        for s in [-1.0, 1.0] {
            let eye = mm([
                head,
                shift(s * 0.385, 0.25, 0.56),
                turn_y(s * 0.6),
                turn_x(-0.3),
                turn_z(s * -0.12),
                scale(1.12),
            ]);
            if self.blink < 0.11 || self.asleep {
                list.draw(Part::Lid, eye, EDGE);
                continue;
            }
            list.draw(Part::Eye, eye, EDGE);
            let pupil = mul(&eye, &shift(look + s * -0.018, 0.005, 0.05));
            list.draw(Part::Pupil, pupil, EDGE);
            list.draw(Part::Spark, pupil, EDGE);
        }

        // The tail: three joints, each a little later than the one before.
        let sway = |k: f32| {
            (t * 2.6 - k * 0.7).sin() * 0.3 * idle * (1.0 - air * 0.7)
                - self.joints[J::HeadY as usize].v * 0.02
        };
        let mut tail = mm([
            body,
            shift(0.0, 0.06, -0.28),
            turn_y(-0.62 + j(J::TailX)),
            turn_x(j(J::TailY) * 0.7),
            turn_y(sway(0.0)),
        ]);
        list.draw(Part::Tail1, tail, EDGE);
        tail = mm([
            tail,
            shift(0.0, 0.0, -0.46),
            turn_y(-0.2 + sway(1.0)),
            turn_x(0.3),
        ]);
        list.draw(Part::Tail2, tail, EDGE);
        tail = mm([
            tail,
            shift(0.0, 0.0, -0.38),
            turn_y(-0.2 + sway(2.0)),
            turn_x(0.3),
            scale(1.15),
        ]);
        list.draw(Part::Tail3, tail, EDGE);

        let feet = [
            (-1.0, [J::LeftX, J::LeftY, J::LeftZ], J::LeftTilt),
            (1.0, [J::RightX, J::RightY, J::RightZ], J::RightTilt),
        ];
        let sit = 1.0 - self.handheld.hold.x;
        for (s, [x, y, z], tilt) in feet {
            // They dangle while it sits.
            let swing = sit * (t * 2.1 + s).sin() * 0.13 * idle * (1.0 - air);
            let hip = at(&body, [s * 0.22, -0.06, 0.03]);
            let foot = at(&whole, [j(x), j(y) + 0.2 + swing * 0.5, j(z) + swing]);
            let knee = direction([s * 0.25, 0.2, 1.0]);
            limb(list, (hip, foot), 0.3, knee, (Part::Leg, Part::Leg));
            let shoe = mm([
                shift_to(foot),
                turn_only(&whole),
                turn_y(s * 0.22),
                turn_x(j(tilt) - swing * 2.0),
                scale(1.12),
            ]);
            list.draw(Part::Shoe, shoe, EDGE);
        }

        // The left arm waves now and then.
        let wave = if self.waving < 1.6 {
            (self.waving / 1.6 * std::f32::consts::PI).sin() * (1.0 - air)
        } else {
            0.0
        };
        let hand = [
            j(J::HandX),
            lerp(j(J::HandY), 2.05, wave) + beat * 0.02,
            j(J::HandZ),
        ];
        let mut hand = at(&whole, hand);
        hand[0] += (self.waving * 13.0).sin() * 0.13 * wave;
        let arm = ArmOf {
            body: &body,
            whole: &whole,
        };
        arm.draw(list, -1.0, hand, 1.1, Some(1.0));

        // The right one holds the handheld as long as it can reach it.
        let bottom = mm([handheld, turn_x(-self.lid()), shift(0.0, -0.6, 0.0)]);
        let grip = mul(&bottom, &scale(1.02));
        let size = len([bottom[0], bottom[1], bottom[2]]) * 1.7;
        let shoulder = at(&body, SHOULDER);
        let pocketed = self.handheld.pocketed;
        let over_pocket = at(&mul(&body, &pocket()), [0.0, 0.36, 0.1]);
        let wrist = mix(
            at(&grip, [0.02, -0.2, -0.24]),
            over_pocket,
            smooth(0.3, 0.7, pocketed),
        );
        let far = len(sub(wrist, shoulder));
        // On a jump with the camera both hands are free.
        let free = self.hop.as_ref().is_some_and(|h| h.ride.is_some());
        let reach = match self.stance {
            Stance::Show | Stance::Desk => REACH,
            Stance::Stroll | Stance::Sit => SMALL_REACH,
        };
        let hold = self.handheld.hold.x;
        let held = &mut self.handheld;
        held.grab = if self.empty_handed || hold <= 0.5 || far > reach || (free && air > 0.05) {
            0.0
        } else if still {
            1.0
        } else {
            (held.grab + dt / 0.13).min(1.0)
        };
        let _length = if held.grab == 1.0 && pocketed < 0.42 {
            held.hand_size = size;
            list.draw(Part::Grip, grip, EDGE);
            arm.draw(list, 1.0, wrist, f32::INFINITY, None)
        } else {
            // In the air, at the pocket, or on its way back to the handheld.
            held.hand_size = if still {
                1.0
            } else {
                1.0 + (held.hand_size - 1.0) * 0.86_f32.powf(dt * 60.0)
            };
            let away = if free { air } else { 0.0 };
            let rest = at(&whole, [0.78, 0.6 - sit * 0.02, 0.1]);
            let to = if self.empty_handed {
                mix(rest, at(&whole, airborne.right_hand), air)
            } else {
                mix(mix(rest, wrist, hold), at(&whole, airborne.right_hand), away)
            };
            let longest = lerp(1.0, far, held.grab * held.grab).max(1.0);
            let hand = lerp(1.0, size, held.grab).max(held.hand_size).max(1.0);
            arm.draw(list, 1.0, to, longest, Some(hand))
        };
        #[cfg(test)]
        {
            self.arm = _length;
        }
        handheld
    }
}

struct ArmOf<'a> {
    body: &'a M4,
    whole: &'a M4,
}

impl ArmOf<'_> {
    /// Draws the left (-1) or right (1) arm to `to`, no longer than `longest`, with a hand of the
    /// given size. Returns its length.
    fn draw(&self, list: &mut DrawList, side: f32, to: V3, longest: f32, hand: Option<f32>) -> f32 {
        const EDGE: f32 = 0.5;
        let direction = |d: V3| at(&turn_only(self.whole), d);
        let shoulder = at(self.body, [side * SHOULDER[0], SHOULDER[1], SHOULDER[2]]);
        let way = sub(to, shoulder);
        let length = len(way).min(longest);
        let to = add(shoulder, unit(way), length);
        let out = direction([side * 0.6, -1.0, -0.4]);
        let elbow = limb(list, (shoulder, to), BONE, out, (Part::Arm, Part::Forearm));
        list.draw(Part::Joint, mul(&shift_to(shoulder), &scale(1.15)), EDGE);
        let along = unit(sub(to, elbow));
        let front = direction([0.0, 0.0, 1.0]);
        let wrist = if hand.is_some() { -0.1 } else { -0.16 };
        list.draw(
            Part::Bracelet,
            aim(add(to, along, wrist), along, front, 1.0),
            EDGE,
        );
        if let Some(size) = hand {
            // The left hand is the right one, mirrored.
            let m = aim(add(to, along, -0.03), along, front, side);
            list.draw(Part::Hand, mul(&m, &scale(size)), EDGE);
        }
        length
    }
}

/// Two bones of the length `bone` from one point to another, with the joint towards `pole`; they
/// stretch when the way is too long. Returns where the joint is.
fn limb(list: &mut DrawList, (a, b): (V3, V3), bone: f32, pole: V3, (upper, lower): (Part, Part)) -> V3 {
    const EDGE: f32 = 0.5;
    let way = sub(b, a);
    let d = len(way).max(0.01);
    let bone = bone * (d / (bone * 2.0) * 1.001).max(1.0);
    let out = (bone * bone - d * d / 4.0).max(0.0).sqrt();
    let u = unit(way);
    let q = unit(add(pole, u, -dot(pole, u)));
    let joint = add(add(a, u, d / 2.0), q, out);
    list.draw(upper, aim(a, sub(joint, a), q, 1.0), EDGE);
    list.draw(Part::Joint, shift_to(joint), EDGE);
    list.draw(lower, aim(joint, sub(b, joint), q, 1.0), EDGE);
    joint
}
