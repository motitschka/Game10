//! Something from the old world for every System, in its colour: it stands on the System's islet.

use std::f32::consts::{PI, TAU};

use super::build::{Builder, circle};
use super::math::*;
use super::models::*;
use crate::systems::SYSTEMS;

/// In System Order. Each is built in the colour it gets.
pub const RELICS: [fn(&mut Builder, V3); SYSTEMS.len()] = [
    ammonite,
    crawler,
    volcano,
    horsetails,
    footprint,
    tree_fern,
    nest,
    nautiloid,
    sail_back,
    sea_scorpion,
    horned_skull,
    amber,
    mushrooms,
    ribs,
    jellyfish,
    long_neck,
    giant_tooth,
    stone_gate,
    sea_lily,
];

const SAND: V3 = rgb(0xffe39c);
const OFF_WHITE: V3 = rgb(0xe9f4ff);
const PINK: V3 = rgb(0xff8fb8);
const GOLD: V3 = rgb(0xffc629);
const GLASS: V3 = rgb(0x8fe9e0);

const SIDES: [f32; 2] = [-1.0, 1.0];

fn pale(c: V3, by: f32) -> V3 {
    mix(c, WHITE, by)
}

/// `a` for the odd ones, `b` for the even ones.
fn turns(i: usize, a: V3, b: V3) -> V3 {
    if i % 2 == 1 { a } else { b }
}

/// Rings round the y axis: each a height and a radius.
fn rings<const N: usize>(sides: usize, at: [[f32; 2]; N]) -> [Vec<V3>; N] {
    at.map(|[y, r]| circle(sides, 0.0, |x, z, _| [x * r, y, z * r]))
}

fn eye(b: &mut Builder, at: V3, r: V3) {
    b.ball(at, r, INK, 5, 3);
}

fn ammonite(b: &mut Builder, c: V3) {
    b.put(mm([shift(0.0, 0.62, 0.0), turn_y(0.25), scale(0.8)]), |b| {
        spiral(b, c, pale(c, 0.6));
    });
}

/// A trilobite, reared up.
fn crawler(b: &mut Builder, c: V3) {
    let up = mm([shift(0.0, 0.52, 0.05), turn_x(1.0), turn_y(PI), scale(1.35)]);
    b.put(up, |b| trilobite(b, c, pale(c, 0.45)));
}

fn volcano(b: &mut Builder, c: V3) {
    let slopes = [[0.0, 0.66], [0.35, 0.46], [0.75, 0.29], [1.05, 0.22]].map(|[y, d]| {
        circle(9, 0.0, |x, z, i| {
            let (wide, deep) = ((i % 2) as f32 * 0.1, (i % 3) as f32 * 0.06);
            [x * d * (1.0 + wide), y, z * d * (1.0 + deep)]
        })
    });
    let paint = |_: f32, y: f32, _: f32| if y > 0.8 { pale(c, 0.5) } else { c };
    b.loft(&slopes, paint);
    b.pillar([0.0, 1.0, 0.0], 0.17, 0.17, 0.07, LAVA, 7);
    for a in [0.9_f32, 2.3, 4.4] {
        let mut from = [a.cos() * 0.23, 1.05, a.sin() * 0.23];
        for [d, y] in [[0.33, 0.74], [0.5, 0.4]] {
            let to = [(a + d).cos() * d, y, (a + d).sin() * d];
            b.rod(from, to, 0.055, 0.06, LAVA, 4);
            from = to;
        }
    }
    b.ball([0.03, 1.25, 0.0], [0.13; 3], OFF_WHITE, 6, 4);
    b.ball([0.14, 1.46, 0.0], [0.17; 3], OFF_WHITE, 6, 4);
}

fn horsetails(b: &mut Builder, c: V3) {
    for (x, z, n) in [(0.0, 0.0, 5), (0.34, 0.14, 3), (-0.3, 0.12, 4)] {
        reed(b, x, z, n, c, mix(c, LIME, 0.5));
    }
}

/// A footprint in stone.
fn footprint(b: &mut Builder, c: V3) {
    b.put(mm([shift(0.0, 0.6, 0.0), turn_x(-0.22), turn_z(0.06)]), |b| {
        b.block([0.0; 3], [1.05, 1.15, 0.22], SAND, 0.05);
        b.put(shift(0.0, -0.12, 0.11), |b| {
            b.ball([0.0, -0.12, 0.0], [0.17, 0.2, 0.05], c, 7, 4);
            for a in [-0.6_f32, 0.0, 0.6] {
                let tip = [a.sin() * 0.46, 0.08 + a.cos() * 0.42, 0.01];
                b.rod([a.sin() * 0.1, 0.0, 0.01], tip, 0.085, 0.03, c, 5);
            }
        });
    });
}

fn tree_fern(b: &mut Builder, c: V3) {
    for i in 0..6 {
        let k = i as f32;
        let foot = [(k * 0.5).sin() * 0.06, k * 0.18, 0.0];
        let (low, high) = (0.17 - k * 0.012, 0.12 - k * 0.01);
        b.pillar(foot, low, high, 0.2, turns(i, DARK, WOOD), 7);
    }
    b.put(shift(0.03, 1.08, 0.0), |b| fern(b, 0.8, c, mix(c, LIME, 0.5)));
}

/// A nest of eggs.
fn nest(b: &mut Builder, c: V3) {
    const TWIGS: usize = 11;
    for ring in 0..2 {
        let k = ring as f32;
        let d = 0.56 - k * 0.06;
        let point = |i: usize| {
            let a = i as f32 / TWIGS as f32 * TAU + k;
            [a.cos() * d, 0.08 + k * 0.13 + (i % 2) as f32 * 0.05, a.sin() * d]
        };
        for i in 0..TWIGS {
            b.rod(
                point(i),
                point(i + 1),
                0.085,
                0.07,
                turns(i + ring, WOOD, DARK),
                5,
            );
        }
    }
    for (x, z, h, lean) in [
        (-0.2, 0.1, 0.42, 0.18),
        (0.22, 0.02, 0.46, -0.2),
        (0.02, -0.2, 0.5, 0.0),
    ] {
        b.put(mul(&shift(x, 0.16, z), &turn_z(lean)), |b| {
            b.ball([0.0, 0.24, 0.0], [0.21, h * 0.7, 0.21], BONE, 8, 6);
            for [a, y] in [[0.4_f32, 0.3], [1.5, 0.12], [2.4, 0.36], [1.0, 0.46]] {
                let spot = [a.cos() * 0.17, y, a.sin() * 0.17];
                b.ball(spot, [0.06, 0.065, 0.06], c, 5, 3);
            }
        });
    }
}

/// An animal like a squid in a long straight shell.
fn nautiloid(b: &mut Builder, c: V3) {
    b.put(mm([shift(-0.1, 0.3, 0.0), turn_z(0.62), turn_y(-0.3)]), |b| {
        const SHELL: [f32; 8] = [0.27, 0.235, 0.2, 0.165, 0.13, 0.09, 0.05, 0.01];
        for (i, r) in SHELL.windows(2).enumerate() {
            let foot = [0.0, 0.12 + i as f32 * 0.19, 0.0];
            b.pillar(foot, r[0], r[1], 0.19, turns(i, BONE, c), 9);
        }
        b.ball([0.0, 0.02, 0.0], [0.23, 0.2, 0.23], PINK, 8, 4);
        for s in SIDES {
            b.ball([s * 0.17, 0.0, 0.15], [0.07, 0.075, 0.05], WHITE, 6, 3);
            eye(b, [s * 0.18, 0.0, 0.19], [0.035, 0.045, 0.03]);
        }
        for i in 0..6 {
            let (sin, cos) = (i as f32 * 1.05).sin_cos();
            let tip = [cos * 0.26, -0.34 + (i % 2) as f32 * 0.08, sin * 0.26];
            b.rod([cos * 0.12, -0.1, sin * 0.12], tip, 0.05, 0.025, PINK, 4);
        }
    });
}

/// A four-legged animal with a sail on its back.
fn sail_back(b: &mut Builder, c: V3) {
    b.put(turn_y(0.5), |b| {
        b.ball([0.0, 0.36, 0.0], [0.5, 0.24, 0.24], WOOD, 9, 5);
        for x in [-0.32, 0.32] {
            for z in [-0.2, 0.2] {
                b.rod([x, 0.34, z * 0.7], [x + 0.06, 0.0, z * 1.3], 0.085, 0.07, DARK, 5);
            }
        }
        b.rod([-0.42, 0.36, 0.0], [-0.98, 0.12, 0.0], 0.14, 0.02, WOOD, 6);
        b.ball([0.6, 0.5, 0.0], [0.24, 0.17, 0.16], WOOD, 7, 4);
        b.block([0.74, 0.43, 0.0], [0.22, 0.05, 0.2], BONE, 0.0);
        for s in SIDES {
            eye(b, [0.64, 0.58, s * 0.14], [0.04, 0.05, 0.03]);
        }
        const SAIL: [[f32; 2]; 6] = [
            [-0.5, 0.5],
            [-0.36, 1.05],
            [-0.14, 1.36],
            [0.1, 1.42],
            [0.3, 1.2],
            [0.44, 0.56],
        ];
        for i in 1..6 {
            let ([x0, y0], [x1, y1]) = (SAIL[i - 1], SAIL[i]);
            let part = [[0.0, 0.4, 0.0], [x0, y0, 0.0], [x1, y1, 0.0]];
            b.face(&part, &turns(i, c, pale(c, 0.35)));
        }
        for [x, y] in SAIL {
            b.rod([x * 0.75, 0.5, 0.0], [x, y + 0.06, 0.0], 0.03, 0.02, BONE, 4);
        }
    });
}

fn sea_scorpion(b: &mut Builder, c: V3) {
    b.put(mm([shift(0.0, 0.1, -0.05), turn_x(-0.5), scale(1.1)]), |b| {
        b.ball([0.0, 0.12, 0.5], [0.27, 0.12, 0.22], c, 8, 4);
        for i in 0..7 {
            let k = i as f32;
            let size = [0.5 - k * 0.06, 0.15 - k * 0.01, 0.13];
            b.block([0.0, 0.1, 0.3 - k * 0.15], size, turns(i, c, pale(c, 0.35)), 0.02);
        }
        b.rod([0.0, 0.1, -0.7], [0.0, 0.22, -1.05], 0.06, 0.01, c, 4);
        for s in SIDES {
            eye(b, [s * 0.13, 0.22, 0.56], [0.055, 0.05, 0.05]);
            let elbow = [s * 0.56, 0.16, 0.76];
            b.rod([s * 0.22, 0.12, 0.56], elbow, 0.06, 0.05, c, 5);
            b.rod(elbow, [s * 0.5, 0.22, 1.06], 0.06, 0.06, c, 5);
            for q in SIDES {
                let tip = [s * 0.5 + q * 0.1, 0.24, 1.3];
                b.rod([s * 0.5, 0.22, 1.04], tip, 0.055, 0.015, pale(c, 0.3), 4);
            }
            for i in 0..3 {
                let k = i as f32;
                let foot = [s * 0.58, -0.02, 0.3 - k * 0.24];
                b.rod([s * 0.24, 0.08, 0.25 - k * 0.16], foot, 0.04, 0.02, c, 4);
            }
        }
    });
}

fn horned_skull(b: &mut Builder, c: V3) {
    b.put(mul(&shift(0.0, 0.1, 0.0), &turn_x(-0.12)), |b| {
        let rim = |k: f32| {
            let a = (k / 9.0 - 0.5) * 3.5;
            [a.sin() * 0.72, 0.62 + a.cos() * 0.62, -0.2]
        };
        for i in 0..9 {
            let k = i as f32;
            let part = [[0.0, 0.5, 0.0], rim(k), rim(k + 1.0)];
            b.face(&part, &turns(i, c, pale(c, 0.4)));
            b.ball(rim(k + 0.5), [0.09, 0.09, 0.07], BONE, 5, 3);
        }
        b.ball([0.0, 0.46, 0.12], [0.32, 0.28, 0.3], BONE, 8, 5);
        b.rod([0.0, 0.36, 0.3], [0.0, 0.16, 0.74], 0.2, 0.09, BONE, 6);
        for s in SIDES {
            b.rod(
                [s * 0.2, 0.62, 0.2],
                [s * 0.44, 1.12, 0.56],
                0.08,
                0.012,
                BONE2,
                5,
            );
            b.ball([s * 0.2, 0.46, 0.34], [0.085, 0.1, 0.06], INK, 6, 3);
        }
        b.rod([0.0, 0.36, 0.62], [0.0, 0.62, 0.78], 0.07, 0.012, BONE2, 5);
    });
}

/// An insect in amber.
fn amber(b: &mut Builder, c: V3) {
    b.put(shift(0.0, 0.62, 0.0), |b| {
        let drop = [
            [-0.58, 0.26],
            [-0.42, 0.44],
            [0.0, 0.54],
            [0.36, 0.46],
            [0.6, 0.22],
        ]
        .map(|[y, d]| circle(7, 0.0, |x, z, _| [x * d, y, z * d * 0.62]));
        let paint = |_: f32, y: f32, _: f32| mix(GOLD, if y > 0.1 { YELLOW } else { LAVA }, 0.35);
        b.put(turn_z(0.12), |b| b.loft(&drop, paint));
        b.put(shift(0.0, 0.0, 0.36), |b| {
            b.ball([0.0, 0.04, 0.0], [0.07, 0.16, 0.04], INK, 5, 4);
            eye(b, [0.0, 0.24, 0.0], [0.07, 0.07, 0.04]);
            for s in SIDES {
                let wing = [[0.0, 0.14, 0.02], [s * 0.3, 0.3, 0.0], [s * 0.24, 0.06, 0.0]];
                b.face(&wing, &pale(c, 0.5));
                for y in [0.1, 0.0, -0.08] {
                    b.rod(
                        [s * 0.04, y, 0.0],
                        [s * 0.22, y - 0.16, 0.0],
                        0.018,
                        0.014,
                        INK,
                        3,
                    );
                }
            }
        });
        b.pillar([0.0, -0.62, 0.0], 0.5, 0.42, 0.14, c, 7);
    });
}

/// Mushrooms as tall as the shark.
fn mushrooms(b: &mut Builder, c: V3) {
    b.pillar([0.0; 3], 0.16, 0.12, 0.85, BONE, 8);
    let cap = rings(10, [[0.72, 0.5], [0.86, 0.58], [1.08, 0.46], [1.26, 0.2]]);
    b.loft(&cap, |_: f32, y: f32, _: f32| if y < 0.8 { BONE2 } else { c });
    for [a, y, d] in [
        [1.2_f32, 1.02, 0.5],
        [2.1, 1.16, 0.36],
        [0.4, 1.13, 0.38],
        [1.7, 0.92, 0.56],
        [2.8, 1.0, 0.5],
    ] {
        let spot = [a.cos() * d, y, a.sin() * d];
        b.ball(spot, [0.085, 0.07, 0.085], WHITE, 6, 3);
    }
    b.pillar([0.42, 0.0, 0.2], 0.07, 0.05, 0.3, BONE, 6);
    b.ball([0.42, 0.34, 0.2], [0.18, 0.11, 0.18], c, 7, 4);
}

/// Ribs in the sand.
fn ribs(b: &mut Builder, c: V3) {
    b.put(turn_y(0.5), |b| {
        const SPINE: [V3; 4] = [
            [-0.7, 0.1, 0.0],
            [-0.35, 0.82, 0.0],
            [0.35, 0.9, 0.0],
            [0.8, 0.62, 0.0],
        ];
        for (p, (r1, r2)) in SPINE.windows(2).zip([(0.08, 0.1), (0.1, 0.1), (0.1, 0.06)]) {
            b.rod(p[0], p[1], r1, r2, BONE2, 5);
        }
        for i in 0..5 {
            let k = i as f32;
            let (x, h) = (-0.4 + k * 0.23, 0.84 - (k - 2.0).abs() * 0.05);
            let paint = turns(i, BONE, pale(c, 0.45));
            for s in SIDES {
                let bend = [x + 0.02, h * 0.72, s * 0.4];
                b.rod([x, h, 0.0], bend, 0.06, 0.055, paint, 5);
                b.rod(bend, [x + 0.06, 0.0, s * 0.3], 0.055, 0.03, paint, 5);
            }
        }
        b.ball([0.92, 0.5, 0.0], [0.22, 0.16, 0.16], BONE, 7, 4);
        for s in SIDES {
            eye(b, [0.9, 0.56, s * 0.13], [0.05, 0.055, 0.04]);
        }
    });
}

/// Older than all the others.
fn jellyfish(b: &mut Builder, c: V3) {
    let bell = rings(9, [[0.72, 0.44], [0.86, 0.48], [1.12, 0.4], [1.3, 0.2]]);
    let paint = |_: f32, y: f32, _: f32| {
        if y < 0.8 {
            pale(c, 0.75)
        } else {
            mix(c, GLASS, 0.35)
        }
    };
    b.loft(&bell, paint);
    for i in 0..6 {
        let (sin, cos) = (i as f32 * 1.047).sin_cos();
        let (x, z) = (cos * 0.3, sin * 0.3);
        let bend = [x * 1.2 + 0.05, 0.4, z * 1.2];
        b.rod([x, 0.74, z], bend, 0.05, 0.04, pale(c, 0.6), 4);
        b.rod(bend, [x * 0.9 - 0.04, 0.04, z], 0.04, 0.015, pale(c, 0.8), 4);
    }
    for s in SIDES {
        eye(b, [s * 0.16, 0.98, 0.43], [0.045, 0.065, 0.03]);
    }
}

/// A swimmer with a long neck.
fn long_neck(b: &mut Builder, c: V3) {
    b.put(mul(&shift(0.05, 0.1, 0.0), &turn_y(0.9)), |b| {
        b.ball([0.0, 0.16, 0.0], [0.42, 0.32, 0.62], c, 9, 5);
        for s in SIDES {
            for z in [0.32, -0.34] {
                let flipper = [
                    [s * 0.3, 0.14, z + 0.14],
                    [s * 0.86, 0.0, z - 0.12],
                    [s * 0.3, 0.12, z - 0.16],
                ];
                b.face(&flipper, &mix(c, INK, 0.25));
            }
        }
        b.rod([0.0, 0.16, -0.5], [0.0, 0.1, -1.0], 0.16, 0.02, c, 5);
        const NECK: [V3; 4] = [
            [0.0, 0.22, 0.45],
            [0.0, 0.62, 0.7],
            [0.0, 1.05, 0.72],
            [0.0, 1.34, 0.66],
        ];
        for i in 1..4 {
            let k = i as f32 * 0.025;
            let paint = turns(i, c, pale(c, 0.3));
            b.rod(NECK[i - 1], NECK[i], 0.17 - k, 0.15 - k, paint, 6);
        }
        b.ball([0.0, 1.42, 0.78], [0.13, 0.11, 0.22], c, 7, 4);
        for s in SIDES {
            b.ball([s * 0.11, 1.48, 0.8], [0.035, 0.045, 0.045], WHITE, 5, 3);
        }
    });
}

/// The tooth of a giant, on a stone.
fn giant_tooth(b: &mut Builder, c: V3) {
    b.pillar([0.0; 3], 0.46, 0.4, 0.2, STONE, 7);
    b.put(mul(&shift(0.0, 0.24, 0.0), &turn_x(-0.08)), |b| {
        const EDGE: [[f32; 2]; 7] = [
            [-0.44, 0.1],
            [-0.3, 0.4],
            [-0.16, 0.8],
            [0.0, 1.2],
            [0.16, 0.8],
            [0.3, 0.4],
            [0.44, 0.1],
        ];
        for pair in EDGE.windows(2) {
            let ([x0, y0], [x1, y1]) = (pair[0], pair[1]);
            for z in SIDES {
                let side = [[0.0, 0.1, z * 0.15], [x0, y0, z * 0.05], [x1, y1, z * 0.05]];
                b.face(&side, &BONE);
            }
            b.rod([x0, y0, 0.0], [x1, y1, 0.0], 0.055, 0.055, BONE2, 4);
        }
        b.block([0.0, 0.06, 0.0], [0.92, 0.24, 0.3], c, 0.05);
    });
}

/// A stone gate with painted signs.
fn stone_gate(b: &mut Builder, c: V3) {
    for s in SIDES {
        let paint = if s > 0.0 { STONE } else { pale(STONE, 0.16) };
        b.block([s * 0.42, 0.46, 0.0], [0.3, 0.94, 0.36], paint, 0.05);
        for y in [0.3, 0.5, 0.7] {
            b.block([s * 0.42, y, 0.185], [0.16, 0.055, 0.03], c, 0.0);
        }
    }
    b.block([0.0, 1.04, 0.0], [1.36, 0.26, 0.44], pale(STONE, 0.3), 0.05);
    b.put(mul(&shift(0.0, 1.05, 0.24), &scale(0.105)), |b| spiral(b, c, c));
}

fn sea_lily(b: &mut Builder, c: V3) {
    let mut foot = [0.0; 3];
    for i in 0..6 {
        let k = i as f32;
        let to = [(k * 0.7).sin() * 0.09, 0.13 + k * 0.13, 0.0];
        b.rod(foot, to, 0.06, 0.06, turns(i, BONE, BONE2), 6);
        foot = to;
    }
    b.put(shift_to(foot), |b| {
        b.ball([0.0, 0.1, 0.0], [0.17, 0.16, 0.17], c, 7, 4);
        for i in 0..9 {
            let (sin, cos) = (i as f32 * 0.698).sin_cos();
            let on = |r: f32, y: f32| [cos * r, y, sin * r];
            b.rod(on(0.1, 0.16), on(0.36, 0.4), 0.055, 0.045, c, 4);
            b.rod(on(0.36, 0.4), on(0.44, 0.72), 0.045, 0.04, pale(c, 0.4), 4);
            b.rod(on(0.44, 0.72), on(0.32, 0.92), 0.04, 0.015, pale(c, 0.7), 4);
        }
    });
    for a in [0.5_f32, 2.6, 4.7] {
        let root = [a.cos() * 0.3, 0.0, a.sin() * 0.3];
        b.rod([0.0, 0.03, 0.0], root, 0.05, 0.02, BONE2, 4);
    }
}
