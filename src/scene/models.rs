//! Every model of the scene, in parts that the animation moves one by one. The shark faces +z.

use std::f32::consts::{PI, TAU};
use std::ops::Range;

use super::build::{Builder, Corner, Material, circle};
use super::math::*;
use super::relics::RELICS;
use crate::systems::SYSTEMS;
use crate::wordmark;

/// A colour from 0xRRGGBB.
pub const fn rgb(c: u32) -> V3 {
    [
        (c >> 16) as f32 / 255.0,
        (c >> 8 & 255) as f32 / 255.0,
        (c & 255) as f32 / 255.0,
    ]
}

pub const WHITE: V3 = [1.0; 3];
const RED: V3 = rgb(0xee2b33);
const DEEP: V3 = rgb(0xb8121f);
const STRIPE: V3 = rgb(0x9c0f22);
const BELLY: V3 = rgb(0xfff1e4);
const CREAM: V3 = rgb(0xffd9b8);
pub const INK: V3 = rgb(0x0b2350);
const MOUTH: V3 = rgb(0x5d0b22);
const TONGUE: V3 = rgb(0xff7d8c);
const CYAN: V3 = rgb(0x22c3ee);
pub const YELLOW: V3 = rgb(0xffd21f);
const AMBER: V3 = rgb(0xf2a900);
pub const LIME: V3 = rgb(0xb7f03c);
const LCD: V3 = rgb(0x9be36a);
pub const WOOD: V3 = rgb(0xb8743a);
pub const DARK: V3 = rgb(0x7c4a22);
const GREEN: V3 = rgb(0x38b85a);
const LEAF: V3 = rgb(0x7fdc4a);
const BRASS: V3 = rgb(0xd99a2b);
pub const BONE: V3 = rgb(0xfff3d6);
pub const BONE2: V3 = rgb(0xdcc394);
pub const STONE: V3 = rgb(0x9b93b8);
pub const LAVA: V3 = rgb(0xff7a1f);
const CORD: V3 = rgb(0x7a4a2a);
const FLIER: V3 = rgb(0x4b3f8f);
const FLIER2: V3 = rgb(0x8f7fd6);
const SWIM: V3 = rgb(0x4f6fe0);
const SWIM2: V3 = rgb(0xc9dcff);

macro_rules! parts {
    ($($part:ident = $build:expr;)*) => {
        /// A model, or a part of one that moves on its own.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Part {
            $($part,)*
            /// What stands on the islet of the System with this number in System Order.
            Relic(usize),
        }

        impl Part {
            const BUILD: &[fn(&mut Builder)] = &[$($build),*];

            /// Its place in [`Models`].
            fn number(self) -> usize {
                enum Number { $($part),* }
                match self {
                    $(Part::$part => Number::$part as usize,)*
                    Part::Relic(i) => Part::BUILD.len() + i,
                }
            }
        }
    };
}

parts! {
    Head = head;
    Jaw = jaw;
    Eye = |b| b.ball([0.0; 3], [0.165, 0.205, 0.07], WHITE, 10, 5);
    Pupil = |b| b.ball([0.0; 3], [0.12, 0.16, 0.05], INK, 10, 5);
    Spark = |b| {
        b.ball([0.045, 0.065, 0.05], [0.045, 0.05, 0.02], WHITE, 6, 3);
        b.ball([-0.045, -0.07, 0.05], [0.022, 0.025, 0.01], WHITE, 4, 2);
    };
    Lid = |b| b.ball([0.0; 3], [0.185, 0.225, 0.085], |_, y, _| if y < -0.13 { DEEP } else { RED }, 10, 6);
    Body = body;
    Pouch = pouch;
    Tail1 = tail1;
    Tail2 = tail2;
    Tail3 = tail3;
    Arm = |b| b.pillar([0.0; 3], 0.135, 0.12, 1.0, RED, 8);
    Forearm = |b| b.pillar([0.0; 3], 0.12, 0.15, 1.0, RED, 8);
    Joint = |b| b.ball([0.0; 3], [0.125; 3], RED, 8, 4);
    Bracelet = bracelet;
    Leg = |b| b.pillar([0.0; 3], 0.165, 0.13, 1.0, RED, 8);
    Hand = hand;
    Grip = grip;
    Shoe = shoe;
    HandheldTop = handheld_top;
    HandheldBottom = handheld_bottom;
    Signal = signal;
    Fern = |b| fern(b, 1.0, GREEN, LEAF);
    Cycad = cycad;
    Reeds = |b| {
        for (x, z, n) in [(0.0, 0.0, 5), (0.3, 0.16, 3), (-0.24, 0.22, 4)] {
            reed(b, x, z, n, GREEN, LEAF);
        }
    };
    Zed = |b| {
        b.block([0.0, 0.8, 0.0], [1.4, 0.36, 0.5], YELLOW, 0.06);
        b.block([0.0, -0.8, 0.0], [1.4, 0.36, 0.5], YELLOW, 0.06);
        b.rod([0.5, 0.7, 0.0], [-0.5, -0.7, 0.0], 0.22, 0.22, YELLOW, 4);
    };
    NameA = |b| {
        let fin = wordmark::FIN.map(|(x, y)| [x - wordmark::width('A') / 2.0, y, 0.8]);
        b.put(turn_y(PI / 2.0), |b| b.slab(&fin, RED, DEEP));
    };
    NameP = |b| letter(b, 'P');
    NameN = |b| letter(b, 'N');
    NameT = |b| letter(b, 'T');
    NameH = |b| letter(b, 'H');
    NameL = |b| letter(b, 'L');
    NameS = |b| letter(b, 'S');
    Rock = rock;
    Trilobite = |b| trilobite(b, WOOD, BRASS);
    Flier = flier;
    Wing = |b| {
        b.face(&[[0.0, 0.0, 0.22], [0.95, 0.03, 0.34], [0.95, 0.0, -0.16], [0.0, 0.0, -0.3]], &FLIER2);
        b.rod([0.0, 0.0, 0.22], [0.95, 0.03, 0.34], 0.04, 0.035, FLIER, 4);
    };
    WingTip = |b| {
        b.face(&[[0.0, 0.03, 0.34], [1.15, 0.0, -0.42], [0.0, 0.0, -0.16]], &FLIER2);
        b.rod([0.0, 0.03, 0.34], [1.15, 0.0, -0.42], 0.035, 0.012, FLIER, 4);
    };
    Swimmer = swimmer;
    SwimmerNeck = swimmer_neck;
    Island = island;
    Water = |b| {
        b.material = Material::Water;
        disc(b, &[0.01, 0.5, 1.0]);
    };
    Waterfall = |b| {
        b.material = Material::Waterfall;
        let ring = |y: f32| circle(32, 0.0, |c, s, _| [c, y, s]);
        b.skin(&[ring(0.0), ring(-1.0)], &WHITE);
    };
    Cube = |b| b.block([0.0; 3], [1.0; 3], WHITE, 0.0);
}

impl Part {
    /// The letter `ch` of the app's name: its foot's middle is at the origin, and it is
    /// [`HEIGHT`](wordmark::HEIGHT) high.
    pub fn of_name(ch: char) -> Part {
        match ch {
            'A' => Part::NameA,
            'P' => Part::NameP,
            'N' => Part::NameN,
            'T' => Part::NameT,
            'H' => Part::NameH,
            'L' => Part::NameL,
            _ => Part::NameS,
        }
    }
}

/// Builds a letter of the app's name from blocks.
fn letter(b: &mut Builder, ch: char) {
    let paint = |_: f32, _: f32, z: f32| if z.abs() > 0.7 { YELLOW } else { AMBER };
    for (row, y) in wordmark::letter(ch).into_iter().zip(0u8..) {
        for (_, x) in row.chars().zip(0u8..).filter(|&(pixel, _)| pixel == 'x') {
            let middle = [
                x as f32 + 0.5 - wordmark::width(ch) / 2.0,
                wordmark::HEIGHT - 0.5 - y as f32,
                0.0,
            ];
            b.block(middle, [1.0, 1.0, 1.6], paint, 0.0);
        }
    }
}

/// All the triangles of the scene in one list, and where each part's are.
pub struct Models {
    pub corners: Vec<Corner>,
    ranges: Vec<Range<usize>>,
}

impl Models {
    pub fn build() -> Models {
        let mut models = Models {
            corners: Vec::new(),
            ranges: Vec::new(),
        };
        for build in Part::BUILD {
            models.add(build);
        }
        for (build, system) in RELICS.iter().zip(&SYSTEMS) {
            models.add(|b| build(b, rgb(system.colour)));
        }
        models
    }

    fn add(&mut self, build: impl FnOnce(&mut Builder)) {
        let mut b = Builder::default();
        build(&mut b);
        let start = self.corners.len();
        self.corners.extend(b.corners);
        self.ranges.push(start..self.corners.len());
    }

    /// The corners of `part` in the list.
    pub fn range(&self, part: Part) -> Range<usize> {
        self.ranges[part.number()].clone()
    }
}

// ---- the red shark ----

/// The skull from back to front: z, half width, low, top.
const HEAD: [[f32; 4]; 9] = [
    [-0.66, 0.26, -0.22, 0.24],
    [-0.5, 0.5, -0.38, 0.5],
    [-0.2, 0.65, -0.45, 0.64],
    [0.05, 0.68, -0.43, 0.63],
    [0.09, 0.68, 0.1, 0.62],
    [0.36, 0.62, -0.03, 0.54],
    [0.62, 0.5, -0.14, 0.41],
    [0.84, 0.33, -0.19, 0.27],
    [0.97, 0.16, -0.13, 0.12],
];
const JAW: [[f32; 4]; 6] = [
    [-0.12, 0.58, -0.47, 0.02],
    [0.1, 0.665, -0.49, 0.09],
    [0.36, 0.615, -0.5, 0.035],
    [0.62, 0.505, -0.47, -0.09],
    [0.84, 0.33, -0.4, -0.2],
    [0.91, 0.2, -0.34, -0.23],
];

/// Half a barrel across the head at one z: round on top, or below when it is the jaw.
fn dome([z, w, low, high]: [f32; 4], jaw: bool) -> Vec<V3> {
    let mut ring: Vec<V3> = (0..=8)
        .map(|i| {
            let (s, c) = (i as f32 / 8.0 * PI).sin_cos();
            let y = if jaw {
                high + (low - high) * s
            } else {
                low + (high - low) * s
            };
            [w * c.signum() * c.abs().powf(0.8), y, z]
        })
        .collect();
    let flat = if jaw { high - 0.05 } else { low + 0.05 };
    ring.extend([-0.4, 0.4].map(|k| [w * k, flat, z]));
    ring
}

/// The measures of `rings` at `z`, between its rows.
fn along(rings: &[[f32; 4]], z: f32) -> [f32; 4] {
    let mut i = 1;
    while i < rings.len() - 1 && rings[i][0] < z {
        i += 1;
    }
    let (a, b) = (rings[i - 1], rings[i]);
    let t = (z - a[0]) / (b[0] - a[0]);
    std::array::from_fn(|k| lerp(a[k], b[k], t))
}

fn tooth(b: &mut Builder, rings: &[[f32; 4]], side: f32, z: f32, h: f32) {
    let [_, w, low, high] = along(rings, z);
    // Down from the skull, up from the jaw.
    let y = if h > 0.0 { high - 0.03 } else { low + 0.03 };
    b.put(shift(side * w * 0.93, y, z), |b| {
        spike(b, 0.08, 0.08, [0.0, h, 0.0]);
    });
}

/// Four white sides from a base `x` by `z` to a tip.
fn spike(b: &mut Builder, x: f32, z: f32, tip: V3) -> Vec<V3> {
    let base = circle(4, 0.5, |c, s, _| [c * x, 0.0, s * z]);
    for i in 0..4 {
        b.face(&[base[i], base[(i + 1) % 4], tip], &WHITE);
    }
    base
}

fn head(b: &mut Builder) {
    let rings: Vec<Vec<V3>> = HEAD.iter().map(|&r| dome(r, false)).collect();
    b.loft(&rings, |x: f32, y: f32, z: f32| {
        let palate = z > 0.05 && y < 0.14 && x.abs() < 0.45 && y < along(&HEAD, z.clamp(0.1, 0.9))[2] + 0.05;
        if palate || (z > 0.06 && z < 0.1 && y < 0.12) {
            MOUTH
        } else if z < 0.05 && y < -0.2 {
            BELLY
        } else {
            RED
        }
    });
    for s in [-1.0, 1.0] {
        for (z, h) in [(0.56, 0.1), (0.76, 0.14), (0.93, 0.12)] {
            tooth(b, &HEAD, s, z, -h);
        }
        for i in 0..5 {
            let i = i as f32;
            let z = -0.02 - i * 0.088;
            let w = along(&HEAD, z)[1];
            let gill = mm([
                shift(s * w * 0.985, 0.02 + i * 0.012, z),
                turn_y(s * -0.06 * i),
                turn_x(-0.16),
            ]);
            b.put(gill, |b| {
                b.block([0.0; 3], [0.05, 0.34 - i * 0.03, 0.034], DEEP, 0.0);
            });
        }
        b.block([s * 0.13, 0.13, 0.895], [0.05, 0.045, 0.06], DEEP, 0.0);
        for (x, z, w) in [(0.3, -0.02, 0.3), (0.34, -0.24, 0.24)] {
            let [_, half, _, high] = along(&HEAD, z);
            let top = high * (1.0 - (x / half).powi(2)).sqrt();
            b.put(mul(&shift(s * x, top * 0.97, z), &turn_z(-s * 0.62)), |b| {
                b.block([0.0; 3], [w, 0.05, 0.075], STRIPE, 0.0);
            });
        }
    }
    // The fin is turned a little, so that it reads from the front too.
    let turned = mm([shift(0.0, 0.0, -0.2), turn_y(-0.75), shift(0.0, 0.0, 0.2)]);
    b.put(turned, |b| {
        let fin = [
            [-0.34, 0.5, 0.09],
            [0.2, 0.56, 0.05],
            [-0.02, 0.8, 0.06],
            [-0.3, 1.02, 0.04],
            [-0.56, 1.13, 0.02],
            [-0.5, 0.88, 0.05],
            [-0.52, 0.4, 0.09],
        ];
        b.slab(&fin, RED, DEEP);
        b.rod([0.0, 0.52, 0.22], [0.0, 0.8, 0.05], 0.075, 0.06, BONE, 5);
        b.rod([0.0, 0.8, 0.05], [0.0, 1.0, -0.2], 0.06, 0.012, BONE, 5);
        for (z, y, h) in [(-0.02, 0.66, 0.2), (-0.2, 0.76, 0.3)] {
            b.block([0.0, y, z], [0.125, h, 0.05], STRIPE, 0.0);
        }
    });
}

fn jaw(b: &mut Builder) {
    let rings: Vec<Vec<V3>> = JAW.iter().map(|&r| dome(r, true)).collect();
    b.loft(&rings, |_: f32, y: f32, z: f32| {
        if y > along(&JAW, z)[3] - 0.054 {
            MOUTH
        } else {
            BELLY
        }
    });
    b.ball([0.0, -0.2, 0.46], [0.24, 0.07, 0.3], TONGUE, 8, 3);
    for s in [-1.0, 1.0] {
        tooth(b, &JAW, s * 0.95, 0.72, 0.1);
    }
}

fn body(b: &mut Builder) {
    let rings = [
        [-0.22, 0.24, 0.22, 0.0],
        [-0.1, 0.4, 0.36, 0.0],
        [0.1, 0.47, 0.43, 0.02],
        [0.34, 0.45, 0.41, 0.03],
        [0.6, 0.37, 0.33, 0.0],
        [0.84, 0.28, 0.25, -0.03],
    ]
    .map(|[y, w, d, z]| circle(12, 0.5, |c, s, _| [w * c, y, z + d * s]));
    b.loft(&rings, |x: f32, y: f32, z: f32| {
        if z > 0.16 && y < 0.52 && x.abs() < 0.33 {
            CREAM
        } else if y > 0.5 {
            DEEP
        } else {
            RED
        }
    });
    for s in [-1.0, 1.0] {
        for i in 0..5 {
            let i = i as f32;
            let stripe = mm([
                shift(s * 0.385, 0.14 + i * 0.085, 0.25 - i * 0.012),
                turn_y(s * 0.95),
                turn_z(s * 0.3),
            ]);
            b.put(stripe, |b| {
                b.block([0.0; 3], [0.2, 0.032, 0.06], DEEP, 0.0);
            });
        }
    }
    // The necklace of teeth and beads.
    b.put(mul(&shift(0.0, 0.47, 0.02), &turn_x(0.2)), |b| {
        let cord = circle(14, 0.0, |c, s, _| [c * 0.445, 0.0, s * 0.435]);
        for i in 0..14 {
            b.rod(cord[i], cord[(i + 1) % 14], 0.03, 0.03, CORD, 4);
        }
        for (x, h, z) in [(-0.21, 0.2, 0.42), (0.0, 0.32, 0.47), (0.21, 0.2, 0.42)] {
            b.put(shift(x, -0.03, z), |b| {
                let base = spike(b, h * 0.4, 0.06, [0.0, -h, 0.03]);
                b.face(&base, &BONE2);
            });
        }
        for x in [-0.1, 0.1, -0.29, 0.29_f32] {
            let z = (1.0 - x * x / 0.2).sqrt() * 0.45;
            let paint = if x * x > 0.05 { CYAN } else { LAVA };
            b.ball([x, -0.01, z], [0.045; 3], paint, 5, 3);
        }
    });
}

/// Where the pocket sits on the body: at the right hip.
pub fn pocket() -> M4 {
    mm([shift(0.33, 0.06, 0.37), turn_y(0.72), turn_x(-0.06)])
}

/// A pocket of hide on a belt; the handheld goes in here on the way to another Shelf.
fn pouch(b: &mut Builder) {
    let belt = circle(16, 0.0, |c, s, _| [c * 0.48, 0.135 - s * 0.03, 0.02 + s * 0.445]);
    for i in 0..16 {
        b.rod(belt[i], belt[(i + 1) % 16], 0.035, 0.035, CORD, 4);
    }
    b.put(pocket(), |b| {
        b.block([0.0, -0.03, 0.0], [0.4, 0.33, 0.13], WOOD, 0.035);
        b.block([0.0, 0.125, 0.008], [0.43, 0.065, 0.15], DARK, 0.0);
        for x in [-0.12, 0.0, 0.12] {
            b.block([x, -0.145, 0.067], [0.06, 0.022, 0.02], BONE, 0.0);
        }
        for x in [-0.155, 0.155] {
            for y in [-0.07, 0.02] {
                b.block([x, y, 0.067], [0.022, 0.05, 0.02], BONE, 0.0);
            }
        }
        b.ball([0.0, 0.125, 0.09], [0.045, 0.04, 0.035], BONE, 6, 3);
    });
}

/// Rings of radius `r` around the z axis, one per `[z, r]`.
fn tube<const N: usize>(sides: usize, rings: [[f32; 2]; N]) -> [Vec<V3>; N] {
    rings.map(|[z, r]| circle(sides, 0.5, |c, s, _| [r * c, r * s, z]))
}

fn tail1(b: &mut Builder) {
    let rings = tube(
        8,
        [
            [0.12, 0.3],
            [-0.1, 0.28],
            [-0.21, 0.265],
            [-0.32, 0.24],
            [-0.48, 0.19],
        ],
    );
    b.loft(&rings, |_: f32, y: f32, z: f32| {
        if y < -0.1 {
            BELLY
        } else if z < -0.2 && z > -0.32 {
            STRIPE
        } else {
            RED
        }
    });
}

fn tail2(b: &mut Builder) {
    let rings = tube(8, [[0.06, 0.2], [-0.08, 0.18], [-0.18, 0.16], [-0.4, 0.12]]);
    b.loft(&rings, |_: f32, y: f32, z: f32| {
        if y < -0.05 {
            BELLY
        } else if z < -0.1 && z > -0.17 {
            STRIPE
        } else {
            RED
        }
    });
    b.rod([0.0, 0.1, -0.1], [0.0, 0.36, -0.26], 0.05, 0.01, BONE, 5);
}

fn tail3(b: &mut Builder) {
    b.loft(&tube(6, [[0.05, 0.125], [-0.24, 0.07]]), RED);
    let fluke = [
        [-0.12, 0.0, 0.07],
        [-0.2, 0.2, 0.05],
        [-0.52, 0.62, 0.02],
        [-0.7, 0.74, 0.01],
        [-0.56, 0.3, 0.04],
        [-0.42, 0.02, 0.06],
        [-0.52, -0.24, 0.03],
        [-0.6, -0.42, 0.01],
        [-0.34, -0.3, 0.03],
        [-0.16, -0.12, 0.05],
    ];
    b.slab(&fluke, RED, DEEP);
}

fn bracelet(b: &mut Builder) {
    b.pillar([0.0, -0.04, 0.0], 0.16, 0.165, 0.08, CORD, 8);
    for i in 0..6 {
        let (s, c) = (i as f32 * 1.047 + 0.52).sin_cos();
        let paint = if i % 2 == 1 { BONE } else { YELLOW };
        b.ball([c * 0.165, 0.0, s * 0.165], [0.05, 0.062, 0.05], paint, 5, 3);
    }
}

fn hand(b: &mut Builder) {
    b.ball([0.0, 0.1, 0.0], [0.17, 0.17, 0.12], RED, 8, 4);
    for x in [-1.0, 0.0, 1.0_f32] {
        let tip = [x * 0.15, 0.38 - x.abs() * 0.03, 0.02];
        b.rod([x * 0.09, 0.18, 0.0], tip, 0.068, 0.05, RED, 6);
    }
    b.rod([0.1, 0.06, 0.04], [0.27, 0.16, 0.06], 0.06, 0.045, RED, 6);
}

/// Holds the lower half of the handheld from behind: three fingers left, the thumb right.
fn grip(b: &mut Builder) {
    b.ball([0.0, -0.02, -0.17], [0.36, 0.3, 0.17], RED, 9, 5);
    for y in [0.16, -0.02, -0.2] {
        let knuckle = [-0.52, y + 0.02, -0.06];
        let bend = [-0.5, y + 0.03, 0.09];
        b.rod([-0.25, y, -0.17], knuckle, 0.09, 0.085, RED, 6);
        b.rod(knuckle, bend, 0.085, 0.075, RED, 6);
        b.rod(bend, [-0.35, y + 0.04, 0.125], 0.075, 0.055, RED, 6);
    }
    let (knuckle, bend) = ([0.53, -0.04, -0.05], [0.5, 0.04, 0.1]);
    b.rod([0.25, -0.1, -0.17], knuckle, 0.11, 0.095, RED, 6);
    b.rod(knuckle, bend, 0.095, 0.085, RED, 6);
    b.rod(bend, [0.27, 0.14, 0.14], 0.085, 0.06, RED, 6);
}

fn shoe(b: &mut Builder) {
    let sole = |y: f32, k: f32| {
        circle(12, 0.0, |c, s, _| {
            [c * 0.2 * k * (1.0 + s * 0.12), y, 0.1 + s * 0.33 * k]
        })
    };
    b.loft(&[sole(-0.17, 0.94), sole(-0.15, 1.03), sole(-0.08, 1.05)], CYAN);
    b.loft(&[sole(-0.08, 1.02), sole(-0.045, 1.0)], WHITE);
    let rings = [
        [-0.21, 0.12, 0.03],
        [-0.12, 0.17, 0.13],
        [0.02, 0.185, 0.12],
        [0.14, 0.19, 0.06],
        [0.3, 0.18, 0.0],
        [0.41, 0.11, -0.03],
    ]
    .map(|[z, w, h]| {
        vec![
            [-w, -0.06, z],
            [-w, h * 0.5, z],
            [-w * 0.55, h, z],
            [w * 0.55, h, z],
            [w, h * 0.5, z],
            [w, -0.06, z],
        ]
    });
    b.loft(
        &rings,
        |_: f32, _: f32, z: f32| {
            if (-0.12..=0.3).contains(&z) { WHITE } else { CYAN }
        },
    );
    for (z, y) in [(0.08, 0.115), (0.16, 0.075), (0.24, 0.045)] {
        b.block([0.0, y, z], [0.27, 0.03, 0.04], CYAN, 0.0);
    }
    b.pillar([0.0, 0.06, -0.04], 0.15, 0.16, 0.1, CYAN, 8);
}

// ---- the handheld: its hinge is the origin, one half goes up, the other down ----

fn shell(split: f32) -> impl Fn(f32, f32, f32) -> V3 {
    move |_, _, z| if z < split { AMBER } else { YELLOW }
}

fn handheld_top(b: &mut Builder) {
    b.block([0.0, 0.8, -0.02], [1.0, 1.58, 0.13], shell(-0.05), 0.06);
    b.block([0.0, 0.72, 0.05], [0.88, 1.3, 0.02], INK, 0.02);
    b.block([0.0, 0.72, 0.062], [0.82, 1.22, 0.01], LCD, 0.0);
    for i in -2..3 {
        b.block([i as f32 * 0.09, 1.49, 0.05], [0.05, 0.035, 0.02], AMBER, 0.0);
    }
    b.block([0.36, 1.49, 0.05], [0.07, 0.05, 0.03], LIME, 0.0);
    b.put(turn_z(PI / 2.0), |b| {
        b.pillar([0.0, -0.42, -0.02], 0.09, 0.09, 0.84, AMBER, 8);
    });
}

fn handheld_bottom(b: &mut Builder) {
    b.block([0.0, -0.56, -0.02], [1.0, 1.0, 0.15], shell(-0.06), 0.06);
    b.block([0.0, -0.55, 0.055], [0.88, 0.86, 0.015], WHITE, 0.05);
    b.block([-0.2, -0.42, 0.08], [0.34, 0.11, 0.05], INK, 0.0);
    b.block([-0.2, -0.42, 0.08], [0.11, 0.34, 0.05], INK, 0.0);
    for (x, y, paint) in [(0.17, -0.5, CYAN), (0.32, -0.35, RED)] {
        b.put(mul(&shift(x, y, 0.06), &turn_x(PI / 2.0)), |b| {
            b.pillar([0.0; 3], 0.085, 0.075, 0.05, paint, 8);
        });
    }
    for (x, paint) in [(-0.25, LIME), (0.0, CYAN), (0.25, LIME)] {
        b.block([x, -0.82, 0.075], [0.18, 0.07, 0.04], paint, 0.0);
    }
}

/// Three rings of a signal, open to the left and right.
fn signal(b: &mut Builder) {
    for (r, a) in [(0.2, 0.5), (0.36, 0.55), (0.52, 0.6_f32)] {
        let p = |k: i32| {
            let (s, c) = lerp(-a, a, k as f32 / 4.0).sin_cos();
            [c * r, s * r, 0.0]
        };
        for i in 0..4 {
            b.rod(p(i), p(i + 1), 0.045, 0.045, YELLOW, 6);
        }
    }
}

// ---- the old sea and its animals ----

/// Nine fronds that bend down, each with leaflets on both sides of its rib.
pub fn fern(b: &mut Builder, size: f32, dark: V3, light: V3) {
    const RIB: [[f32; 2]; 5] = [[0.05, 0.0], [0.3, 0.34], [0.6, 0.42], [0.86, 0.26], [1.0, 0.02]];
    for i in 0..9 {
        let odd = (i % 2) as f32;
        let frond = mul(&turn_y(i as f32 / 9.0 * TAU + odd * 0.2), &scale(size));
        b.put(frond, |b| {
            for j in 1..5 {
                let ([d0, h0], [d1, h1]) = (RIB[j - 1], RIB[j]);
                let (h0, h1) = (h0 + odd * 0.1, h1 + odd * 0.1);
                let w = [0.12, 0.2, 0.19, 0.12][j - 1];
                let paint = if (i + j) % 2 == 1 { dark } else { light };
                for s in [-1.0, 1.0] {
                    b.face(
                        &[[d0, h0, 0.0], [d1, h1, 0.0], [d1 - 0.02, h1 - 0.09, s * w]],
                        &paint,
                    );
                }
            }
        });
    }
}

fn cycad(b: &mut Builder) {
    for i in 0..5 {
        let k = i as f32;
        let paint = if i % 2 == 1 { DARK } else { WOOD };
        b.pillar(
            [0.0, k * 0.27, 0.0],
            0.2 - k * 0.012,
            0.15 - k * 0.012,
            0.3,
            paint,
            7,
        );
    }
    b.put(shift(0.0, 1.35, 0.0), |b| {
        fern(b, 1.25, GREEN, LEAF);
        b.ball([0.0, 0.1, 0.0], [0.15, 0.24, 0.15], LAVA, 6, 4);
    });
}

/// A horsetail of `n` pieces.
pub fn reed(b: &mut Builder, x: f32, z: f32, n: usize, dark: V3, light: V3) {
    for i in 0..n {
        let k = i as f32;
        let paint = if i % 2 == 1 { light } else { dark };
        b.pillar(
            [x, k * 0.3, z],
            0.07 - k * 0.006,
            0.062 - k * 0.006,
            0.3,
            paint,
            6,
        );
        for q in 0..7 {
            let (s, c) = (q as f32 / 7.0 * TAU + k).sin_cos();
            let d = 0.3 - k * 0.035;
            let tip = [x + c * d, k * 0.3 + 0.44, z + s * d];
            b.rod([x, k * 0.3 + 0.28, z], tip, 0.022, 0.01, light, 3);
        }
    }
    b.ball([x, n as f32 * 0.3 + 0.06, z], [0.07, 0.12, 0.07], BRASS, 5, 3);
}

/// An ammonite, turned round once per ten pieces.
pub fn spiral(b: &mut Builder, one: V3, other: V3) {
    let point = |i: i32| {
        let a = i as f32 * 0.52;
        let d = 0.1 * (a * 0.155).exp();
        ([a.cos() * d, a.sin() * d, 0.0], d)
    };
    for i in 1..27 {
        let ((from, _), (to, d)) = (point(i - 1), point(i));
        let paint = if i % 2 == 1 { one } else { other };
        b.rod(from, to, d * 0.3, d * 0.34, paint, 6);
    }
}

fn rock(b: &mut Builder) {
    let paint = |_: f32, y: f32, _: f32| if y > 0.5 { mix(STONE, WHITE, 0.3) } else { STONE };
    b.ball([0.0, 0.3, 0.0], [0.62, 0.48, 0.42], paint, 8, 4);
    b.put(mm([shift(-0.04, 0.42, 0.36), turn_x(-0.18), scale(0.36)]), |b| {
        spiral(b, BONE, BONE2);
    });
}

pub fn trilobite(b: &mut Builder, one: V3, other: V3) {
    let shield = [[0.34, 0.02], [0.3, 0.1], [0.12, 0.17]]
        .map(|[d, y]| circle(10, 0.0, |c, s, _| [c * d, y, 0.34 + s * d * 0.8]));
    b.loft(&shield, one);
    for s in [-1.0, 1.0] {
        b.ball([s * 0.17, 0.15, 0.42], [0.06, 0.05, 0.06], INK, 5, 3);
    }
    for i in 0..8 {
        let k = i as f32;
        let (w, z) = (0.3 - k * 0.026, 0.12 - k * 0.095);
        let (back, side) = if i % 2 == 1 { (one, other) } else { (other, one) };
        b.block([0.0, 0.09, z], [w * 0.5, 0.15 - k * 0.008, 0.085], back, 0.02);
        for s in [-1.0, 1.0] {
            b.put(mul(&shift(s * w * 0.62, 0.07, z), &turn_z(-s * 0.35)), |b| {
                b.block([0.0; 3], [w * 0.75, 0.06, 0.07], side, 0.0);
            });
        }
    }
}

fn flier(b: &mut Builder) {
    b.ball([0.0; 3], [0.13, 0.13, 0.36], FLIER, 7, 4);
    b.rod([0.0, 0.04, 0.28], [0.0, 0.16, 0.52], 0.07, 0.06, FLIER2, 5);
    b.ball([0.0, 0.19, 0.58], [0.1, 0.1, 0.14], FLIER, 6, 4);
    b.rod([0.0, 0.18, 0.66], [0.0, 0.06, 1.16], 0.06, 0.012, BRASS, 4);
    b.rod([0.0, 0.22, 0.52], [0.0, 0.46, 0.1], 0.055, 0.012, RED, 4);
    for s in [-1.0, 1.0] {
        b.rod(
            [s * 0.06, 0.0, -0.3],
            [s * 0.1, -0.04, -0.62],
            0.03,
            0.02,
            FLIER2,
            4,
        );
    }
}

fn swimmer(b: &mut Builder) {
    let paint = |_: f32, y: f32, _: f32| if y < -0.05 { SWIM2 } else { SWIM };
    b.ball([0.0, -0.12, 0.0], [0.62, 0.52, 1.15], paint, 9, 6);
    for z in [-0.5, 0.0, 0.5_f32] {
        let y = 0.37 - z.abs() * 0.16;
        b.block([0.0, y, z], [0.3, 0.06, 0.16], mix(SWIM, INK, 0.4), 0.0);
    }
    for s in [-1.0, 1.0] {
        for z in [0.55, -0.6] {
            let flipper = [
                [s * 0.4, -0.2, z + 0.2],
                [s * 1.25, -0.42, z - 0.1],
                [s * 0.4, -0.2, z - 0.22],
            ];
            b.face(&flipper, &SWIM);
        }
    }
    b.rod([0.0, -0.1, -1.0], [0.0, 0.02, -1.8], 0.2, 0.03, SWIM, 6);
}

fn swimmer_neck(b: &mut Builder) {
    const NECK: [V3; 5] = [
        [0.0, 0.05, 0.85],
        [0.0, 0.55, 1.2],
        [0.0, 1.15, 1.32],
        [0.0, 1.72, 1.26],
        [0.0, 2.1, 1.36],
    ];
    for i in 1..5 {
        let k = i as f32;
        let paint = if i % 2 == 1 { SWIM } else { mix(SWIM, INK, 0.16) };
        b.rod(
            NECK[i - 1],
            NECK[i],
            0.27 - k * 0.035,
            0.235 - k * 0.035,
            paint,
            7,
        );
        b.ball(NECK[i], [0.2 - k * 0.02; 3], SWIM, 6, 4);
    }
    let paint = |_: f32, y: f32, _: f32| if y < 2.1 { SWIM2 } else { SWIM };
    b.ball([0.0, 2.16, 1.55], [0.2, 0.165, 0.32], paint, 8, 5);
    for s in [-1.0, 1.0] {
        b.ball([s * 0.16, 2.24, 1.56], [0.05, 0.07, 0.07], WHITE, 6, 3);
        b.ball([s * 0.19, 2.24, 1.58], [0.03, 0.045, 0.045], INK, 5, 3);
    }
}

// ---- places ----

fn island(b: &mut Builder) {
    let mut rng = Rng::new(4);
    let rough: [f32; 28] = std::array::from_fn(|_| 1.0 + (rng.roll() - 0.5) * 0.07);
    let ring = |r: f32, y: f32| circle(28, 0.0, |c, s, i| [c * r * rough[i], y, s * r * rough[i]]);
    b.material = Material::Floor;
    let top = [ring(0.02, 0.0), ring(0.5, 0.0), ring(0.97, 0.0)];
    b.face(&top[0], &WHITE);
    b.skin(&top, &WHITE);
    b.material = Material::Shore;
    b.skin(
        &[
            ring(0.97, 0.0),
            ring(1.0, -0.1),
            ring(1.02, -0.5),
            ring(0.92, -1.2),
        ],
        &WHITE,
    );
}

fn disc(b: &mut Builder, radii: &[f32]) {
    let rings: Vec<Vec<V3>> = radii
        .iter()
        .map(|&r| circle(32, 0.0, |c, s, _| [c * r, 0.0, s * r]))
        .collect();
    b.face(&rings[0], &WHITE);
    b.skin(&rings, &WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_has_whole_triangles_with_real_numbers() {
        let models = Models::build();
        for (i, r) in models.ranges.iter().enumerate() {
            assert!(!r.is_empty() && r.len() % 3 == 0, "part {i}: {r:?}");
        }
        assert!(models.corners.iter().flatten().all(|v| v.is_finite()));
        let last = models.range(Part::Relic(SYSTEMS.len() - 1));
        assert_eq!(last.end, models.corners.len());
    }
}
