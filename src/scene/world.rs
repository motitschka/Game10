//! The places of the scene, their colours by day and in the evening, and what lives there besides
//! the shark.

use super::math::*;
use super::models::{Part, WHITE, rgb};
use super::{DrawList, TINTLESS};
use crate::systems::SYSTEMS;

/// The radius of a Shelf's island.
pub const ISLAND: f32 = 3.3;

/// A spot in the world, and which way it faces.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Place {
    pub at: V3,
    pub yaw: f32,
}

impl Place {
    pub fn matrix(&self) -> M4 {
        mul(&shift_to(self.at), &turn_y(self.yaw))
    }
}

/// Where the island of the `shelf`-th Shelf is: terraces that pour into each other.
pub fn island(shelf: usize) -> Place {
    let i = shelf as f32;
    Place {
        at: [i * 9.0, i * -4.0, i * 12.0],
        yaw: 0.0,
    }
}

/// The radius of a System's islet, and of the ring they stand in.
pub const ISLET: f32 = 1.75;
const RING: f32 = 14.2;
/// How far under an island's floor the water is.
pub const WATER: f32 = 0.45;

/// The middle of the ring of islets, on the open sea round the last of the `shelves` islands.
pub fn ring(shelves: usize) -> V3 {
    let last = island(shelves.max(1) - 1).at;
    add(last, [-61.0, -WATER, 26.0], 1.0)
}

/// Where the islet of the `system`-th System is. It faces out of the ring.
pub fn islet(system: usize, shelves: usize) -> Place {
    on_ring(system as f32, shelves)
}

/// The spot on the ring at `system`, which may be between two Systems, or past the last or first one.
pub fn on_ring(system: f32, shelves: usize) -> Place {
    let yaw = system / SYSTEMS.len() as f32 * std::f32::consts::TAU;
    Place {
        at: add(ring(shelves), [yaw.sin() * RING, WATER, yaw.cos() * RING], 1.0),
        yaw,
    }
}

/// The colours of a place: sky top, middle and horizon, the floor's two tiles, the sea.
pub type Tones = [V3; 6];

/// Turns a table of 0xRRGGBB into colours.
const fn colours(table: [[u32; 6]; 4]) -> [Tones; 4] {
    let mut out = [[[0.0; 3]; 6]; 4];
    let mut i = 0;
    while i < 24 {
        out[i / 6][i % 6] = rgb(table[i / 6][i % 6]);
        i += 1;
    }
    out
}

const DAY: [Tones; 4] = colours([
    [0x2a9dff, 0x8ed8ff, 0xffffff, 0xfff48f, 0x9fe04a, 0x35d3e0],
    [0x22bfe0, 0xa0efe6, 0xfffdf0, 0xffe778, 0x58d6b4, 0x2cc7b8],
    [0xff8cc4, 0xffc9e3, 0xfffafd, 0xffe3f0, 0xff9ccb, 0x6fd6f2],
    [0xff9b45, 0xffd38a, 0xfff6e2, 0xffe06a, 0xff9d62, 0x5fc6e6],
]);

/// The same places after sunset; the text on them is cream.
const EVENING: [Tones; 4] = colours([
    [0x0e1546, 0x26409c, 0x4c66ad, 0x6f7fd6, 0x3b4bb0, 0x1f5fae],
    [0x062338, 0x0d5570, 0x2b7a84, 0x4fa3a4, 0x1f7284, 0x137a8c],
    [0x25104a, 0x67297f, 0x9e4280, 0xd583c4, 0x8a3f9c, 0x5a49b8],
    [0x2a1038, 0x7a2a50, 0xb04f40, 0xf0a05a, 0xb8504f, 0x6b3f86],
]);

/// The colours of the `shelf`-th Shelf's island, `evening` of the way (0 to 1) from day to evening.
pub fn tones(shelf: usize, evening: f32) -> Tones {
    let i = shelf % DAY.len();
    std::array::from_fn(|k| mix(DAY[i][k], EVENING[i][k], evening))
}

/// The sky over the Systems and their sea; the islets have their own floors.
const SYSTEMS_DAY: [u32; 6] = [0x35b4ff, 0xa4e6ff, 0xffffff, 0xffffff, 0xffffff, 0x35d3e0];
const SYSTEMS_EVENING: [u32; 6] = [0x0c1440, 0x1f3a94, 0x4660a8, 0xffffff, 0xffffff, 0x1c59a6];

/// The colours round the islet of the `system`-th System.
pub fn islet_tones(system: usize, evening: f32) -> Tones {
    let mut tones: Tones =
        std::array::from_fn(|k| mix(rgb(SYSTEMS_DAY[k]), rgb(SYSTEMS_EVENING[k]), evening));
    let c = rgb(SYSTEMS[system % SYSTEMS.len()].colour);
    let night = [
        mix(mix(c, [0.5, 0.55, 0.95], 0.5), WHITE, 0.25),
        mix(c, [0.08, 0.10, 0.34], 0.45),
    ];
    tones[3] = mix(mix(c, WHITE, 0.82), night[0], evening);
    tones[4] = mix(mix(c, WHITE, 0.3), night[1], evening);
    tones
}

/// The colours that follow from an island's tones and the hour, as the sky and world shaders take
/// them.
#[derive(Debug, Clone, Copy)]
pub struct Light {
    pub cloud: V3,
    pub cloud_line: V3,
    pub land_shade: V3,
    pub land_sun: V3,
    pub smoke: V3,
    pub white: V3,
    pub foam: V3,
    /// The light on things.
    pub things: V3,
}

pub fn light(tones: &Tones, evening: f32) -> Light {
    let [top, middle, horizon, ..] = *tones;
    let by = |day: V3, night: V3| mix(day, night, evening);
    Light {
        cloud: by(WHITE, mix(middle, horizon, 0.75)),
        cloud_line: by(WHITE, mix(horizon, WHITE, 0.12)),
        land_shade: by(
            mix(middle, [0.36, 0.36, 0.74], 0.4),
            mix(top, [0.10, 0.05, 0.22], 0.6),
        ),
        land_sun: by(
            mix(middle, [0.62, 0.56, 0.86], 0.4),
            mix(middle, [0.16, 0.08, 0.30], 0.6),
        ),
        smoke: by(
            mix(middle, [0.95, 0.93, 1.0], 0.72),
            mix(middle, [0.42, 0.30, 0.52], 0.6),
        ),
        white: by(WHITE, [0.60, 0.68, 0.96]),
        foam: by(WHITE, [0.52, 0.97, 1.0]),
        things: by(WHITE, [0.86, 0.76, 0.96]),
    }
}

/// What grows on a Shelf's island: x, z, size, turn.
const PLANTS: [(Part, [f32; 4]); 5] = [
    (Part::Cycad, [-2.55, -1.35, 1.05, 0.4]),
    (Part::Fern, [-1.75, -2.3, 0.85, 1.2]),
    (Part::Reeds, [2.5, -1.5, 1.0, 0.2]),
    (Part::Rock, [2.0, -2.25, 0.9, 0.35]),
    (Part::Fern, [2.75, -0.5, 0.6, 2.0]),
];

/// How strongly the outline shader tells these apart from what is behind them.
const LIVING: f32 = 0.2;
const FAR_AWAY: f32 = 0.05;

/// The plants, the trilobite and the swimmer of the `shelf`-th island, `grown` from 0 to 1 (and a
/// little over, as they sprout). At a `hush` of 1, those at the left are gone, for words to be read
/// there.
pub fn draw_island_life(list: &mut DrawList, shelf: usize, last: bool, grown: f32, hush: f32, t: f32) {
    const AT_THE_LEFT: usize = 2;
    let quiet = grown * (1.0 - hush);
    let i = shelf as f32;
    let place = island(shelf).matrix();
    for (n, (part, [x, z, size, turn])) in PLANTS.into_iter().enumerate() {
        let sway = 1.0 + (t * 1.3 + n as f32).sin() * 0.012;
        let grown = if n < AT_THE_LEFT { quiet } else { grown };
        if grown < 0.02 {
            continue;
        }
        let wide = grown.min(1.0);
        let size = stretch(size * wide, size * grown * sway, size * wide);
        list.draw(
            part,
            mm([place, shift(x, 0.0, z), turn_y(turn + i), size]),
            LIVING,
        );
    }
    let round = t * 0.16 + i * 2.0 + 0.9;
    let walk = mm([
        place,
        shift(round.sin() * 2.72, 0.0, round.cos() * 2.72),
        turn_y(round + 1.571 + (t * 9.0).sin() * 0.05),
        scale(0.62 * grown),
    ]);
    list.draw(Part::Trilobite, walk, LIVING);
    // The last island lies in the open sea, without a pool of its own to swim in.
    if last {
        return;
    }
    let swim = mm([
        place,
        shift(
            -4.7 + (t * 0.21).sin() * 0.5,
            -0.62 - (1.0 - quiet.min(1.0)) * 3.0,
            -4.6,
        ),
        turn_y(1.15 + (t * 0.21 + 1.6).sin() * 0.3),
        scale(0.95),
    ]);
    draw_swimmer(list, swim, t + i * 2.0);
}

/// The swimmers that go round in the middle of the ring of islets.
pub fn draw_ring_life(list: &mut DrawList, shelves: usize, t: f32) {
    let [x, y, z] = ring(shelves);
    for (k, size, far) in [(0.0, 1.05, 7.4), (2.4, 0.72, 8.6), (4.4, 0.85, 6.2)] {
        let a = t * 0.07 + k;
        let swim = mm([
            shift(x + a.sin() * far, y - 0.1, z + a.cos() * far),
            turn_y(a + 1.571),
            scale(size),
        ]);
        draw_swimmer(list, swim, t + k * 3.0);
    }
}

fn draw_swimmer(list: &mut DrawList, at: M4, t: f32) {
    let body = mm([
        at,
        shift(0.0, (t * 0.9).sin() * 0.07, 0.0),
        turn_x((t * 0.9 + 1.0).sin() * 0.04),
    ]);
    list.draw(Part::Swimmer, body, LIVING);
    let neck = mm([
        body,
        shift(0.0, 0.0, 0.85),
        turn_y((t * 0.43).sin() * 0.35),
        turn_x((t * 0.6).sin() * 0.07),
        shift(0.0, 0.0, -0.85),
    ]);
    list.draw(Part::SwimmerNeck, neck, LIVING);
}

/// The fliers in the sky round `centre`: always at the same distance, so some are in every view.
/// `haze` is the colour of the air before them. At 1, `away` has them above the picture.
pub fn draw_fliers(list: &mut DrawList, centre: V3, haze: V3, t: f32, away: f32) {
    let tint = [haze[0], haze[1], haze[2], 0.42];
    for i in 0..7 {
        let k = i as f32;
        let round = -0.75 + k * 0.9 + t * (0.045 + (i % 3) as f32 * 0.008);
        let high = 3.6 + (k * 1.7) % 3.1 + (t * 0.5 + k).sin() * 0.3 + away * 24.0;
        let far = 14.0 + (i % 3) as f32 * 2.2;
        let flaps = (t * 0.37 + k * 1.9).sin() > 0.1;
        let (wing, tip) = if flaps {
            ((t * 5.5 + k).sin() * 0.5, (t * 5.5 + k - 0.9).sin() * 0.55)
        } else {
            (0.12 + (t * 1.2 + k).sin() * 0.05, -0.1)
        };
        let body = mm([
            shift_to(add(centre, [round.sin() * far, high, -round.cos() * far], 1.0)),
            turn_y(1.571 - round + 0.25),
            turn_z(-0.16),
            scale(0.95),
        ]);
        list.draw_tinted(Part::Flier, body, FAR_AWAY, tint);
        for side in [1.0, -1.0] {
            let wing = mm([
                body,
                stretch(side, 1.0, 1.0),
                shift(0.08, 0.05, 0.0),
                turn_z(wing),
            ]);
            list.draw_tinted(Part::Wing, wing, FAR_AWAY, tint);
            let tip = mm([wing, shift(0.95, 0.0, 0.0), turn_z(tip)]);
            list.draw_tinted(Part::WingTip, tip, FAR_AWAY, tint);
        }
    }
}

/// White cubes that fly up where the shark takes off and lands.
#[derive(Debug, Clone, Default)]
pub struct Splash {
    bits: Vec<Bit>,
}

#[derive(Debug, Clone, Copy)]
struct Bit {
    age: f32,
    at: V3,
    speed: V3,
    size: f32,
}

/// How long a bit of a splash flies, in seconds.
const BIT_LIFE: f32 = 0.55;

impl Splash {
    pub fn burst(&mut self, from: V3, count: usize, force: f32, rng: &mut Rng) {
        for i in 0..count {
            let a = i as f32 / count as f32 * std::f32::consts::TAU + rng.roll();
            let out = force * (0.6 + rng.roll() * 0.6);
            self.bits.push(Bit {
                age: 0.0,
                at: add(from, [0.0, 0.05, 0.0], 1.0),
                speed: [a.cos() * out, force * (0.7 + rng.roll() * 0.8), a.sin() * out],
                size: 0.07 + rng.roll() * 0.08,
            });
        }
    }

    pub fn step(&mut self, dt: f32) {
        for bit in &mut self.bits {
            bit.age += dt;
            bit.speed[1] -= 9.0 * dt;
            bit.at = add(bit.at, bit.speed, dt);
        }
        self.bits.retain(|b| b.age < BIT_LIFE);
    }

    pub fn draw(&self, list: &mut DrawList) {
        for b in &self.bits {
            let size = b.size * (1.0 - b.age / BIT_LIFE);
            let m = mm([shift_to(b.at), turn_y(b.age * 6.0), scale(size)]);
            list.draw_tinted(Part::Cube, m, FAR_AWAY, TINTLESS);
        }
    }
}
