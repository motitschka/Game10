//! The two pictures wrapped round the horizon, painted once at the start: the clouds and the far
//! land with its volcanoes. Every channel is a mask of 0 or 255; the sky shader gives the colours.

use std::f32::consts::TAU;

use super::math::{Rng, V3};

/// Both pictures go all the way round in this many pixels.
const W: usize = 2048;

/// An RGBA picture, its first row first.
pub struct Paint {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

const RED: u8 = 1;
const GREEN: u8 = 2;
const BLUE: u8 = 4;

impl Paint {
    fn new(height: usize) -> Paint {
        Paint {
            width: W,
            height,
            data: vec![0; W * height * 4],
        }
    }

    /// Sets the channels in `mask` to 255 and the others to 0, on every pixel of the box around
    /// `(x0, y0)` to `(x1, y1)` whose centre `inside` accepts. The picture has no left or right edge.
    fn fill(
        &mut self,
        (x0, y0, x1, y1): (f32, f32, f32, f32),
        mask: u8,
        keep: bool,
        inside: impl Fn(f32, f32) -> bool,
    ) {
        let rows = (y0.floor().max(0.0) as usize)..(y1.ceil().clamp(0.0, self.height as f32) as usize);
        for y in rows {
            for x in x0.floor() as i64..=x1.ceil() as i64 {
                if !inside(x as f32 + 0.5, y as f32 + 0.5) {
                    continue;
                }
                let i = (y * W + x.rem_euclid(W as i64) as usize) * 4;
                for c in 0..3 {
                    if mask >> c & 1 == 1 {
                        self.data[i + c] = 255;
                    } else if !keep {
                        self.data[i + c] = 0;
                    }
                }
            }
        }
    }

    fn disc(&mut self, x: f32, y: f32, r: f32, mask: u8, keep: bool) {
        self.fill((x - r, y - r, x + r, y + r), mask, keep, |px, py| {
            (px - x).hypot(py - y) < r
        });
    }

    fn polygon(&mut self, points: &[(f32, f32)], mask: u8) {
        let p: Vec<(f32, f32)> = points.iter().map(|&(x, y)| (x.round(), y.round())).collect();
        self.fill(bounds(&p, 0.0), mask, false, |x, y| {
            let mut inside = false;
            for (i, &(ax, ay)) in p.iter().enumerate() {
                let (bx, by) = p[(i + 1) % p.len()];
                if (ay > y) != (by > y) && x < ax + (y - ay) / (by - ay) * (bx - ax) {
                    inside = !inside;
                }
            }
            inside
        });
    }

    fn line(&mut self, points: &[(f32, f32)], width: f32, mask: u8) {
        for pair in points.windows(2) {
            let ((ax, ay), (bx, by)) = (pair[0], pair[1]);
            let (dx, dy) = (bx - ax, by - ay);
            let l2 = (dx * dx + dy * dy).max(1e-6);
            self.fill(bounds(pair, width), mask, false, |x, y| {
                let t = (((x - ax) * dx + (y - ay) * dy) / l2).clamp(0.0, 1.0);
                (x - ax - dx * t).hypot(y - ay - dy * t) < width / 2.0
            });
        }
    }
}

fn bounds(p: &[(f32, f32)], pad: f32) -> (f32, f32, f32, f32) {
    let far = f32::INFINITY;
    p.iter().fold((far, far, -far, -far), |b, &(x, y)| {
        (
            b.0.min(x - pad),
            b.1.min(y - pad),
            b.2.max(x + pad),
            b.3.max(y + pad),
        )
    })
}

/// The points along a line of cubic curves: a start, then two handles and an end for each.
fn curves(start: (f32, f32), rest: &[[(f32, f32); 3]]) -> Vec<(f32, f32)> {
    let mut points = vec![start];
    let mut a = start;
    for &[b, c, d] in rest {
        for i in 1..=20 {
            let t = i as f32 / 20.0;
            let u = 1.0 - t;
            let k = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            points.push((
                a.0 * k[0] + b.0 * k[1] + c.0 * k[2] + d.0 * k[3],
                a.1 * k[0] + b.1 * k[1] + c.1 * k[2] + d.1 * k[3],
            ));
        }
        a = d;
    }
    points
}

/// The clouds, lowest row first: red = puffy clouds, blue = clouds and swirls drawn as outlines.
pub fn sky() -> Paint {
    let mut p = Paint::new(256);
    let mut rng = Rng::new(12);
    let puff = |rng: &mut Rng, x: f32, y: f32, s: f32| -> [(f32, f32, f32); 5] {
        std::array::from_fn(|i| {
            let k = (i as f32 + 0.5) / 5.0 * 2.0 - 1.0;
            let round = 1.0 - k * k;
            (
                x + k * s * 1.5,
                y - round * s * 0.32 + (i % 2) as f32 * s * 0.1,
                s * (0.34 + 0.3 * round + rng.roll() * 0.12),
            )
        })
    };
    // Half a pixel wider and emptier than drawn, as a browser's soft edges end up.
    let line = 4.6;
    for i in 0..8 {
        let x = i as f32 * 256.0 + 40.0 + rng.roll() * 90.0;
        let y = 84.0 + rng.roll() * 90.0;
        let s = 44.0 + rng.roll() * 26.0;
        let discs = puff(&mut rng, x, y, s);
        for (x, y, r) in discs {
            p.disc(x, y, r + line + 0.5, BLUE, false);
        }
        for (x, y, r) in discs {
            p.disc(x, y, r - 0.5, 0, false);
        }
    }
    for i in 0..6 {
        let (x, y, s) = (i as f32 * 341.0 + 170.0, 214.0, 0.8 + (i % 3) as f32 * 0.22);
        let q = |dx: f32, dy: f32| (x + dx * s, y + dy * s);
        let swirl = curves(
            q(-120.0, 0.0),
            &[
                [q(-60.0, 0.0), q(-50.0, -100.0), q(20.0, -100.0)],
                [q(75.0, -100.0), q(78.0, -34.0), q(38.0, -34.0)],
                [q(8.0, -34.0), q(10.0, -68.0), q(34.0, -64.0)],
            ],
        );
        p.line(&swirl, line + 1.0, BLUE);
        let tail = curves(q(2.0, -36.0), &[[q(6.0, -8.0), q(40.0, 0.0), q(110.0, 0.0)]]);
        p.line(&tail, line + 1.0, BLUE);
    }
    for i in 0..9 {
        let x = i as f32 * 228.0 + rng.roll() * 80.0;
        let y = 128.0 + rng.roll() * 74.0;
        let s = 34.0 + rng.roll() * 38.0;
        for (x, y, r) in puff(&mut rng, x, y, s) {
            p.disc(x, y, r + 0.5, RED, true);
        }
    }
    let rows: Vec<u8> = p.data.chunks(W * 4).rev().flatten().copied().collect();
    p.data = rows;
    p
}

/// The volcanoes: where on the horizon (0 is straight ahead on Home, 1 is all the way round), how
/// high, how large.
pub const VOLCANOES: [V3; 4] = [
    [-0.064, 0.2, 0.8],
    [0.22, 0.16, 0.65],
    [0.455, 0.19, 0.75],
    [0.73, 0.18, 0.7],
];

/// The far land, half a radian high, highest row first: red = land, green = its sunny side, blue =
/// lava.
pub fn land() -> Paint {
    const H: usize = 163;
    let h = H as f32;
    let mut p = Paint::new(H);
    let mut rng = Rng::new(21);
    let y = |el: f32| h - el / 0.5 * h;
    let wide = |a: f32| a / TAU * W as f32;
    for i in 0..15 {
        let x = i as f32 * 137.0 + rng.roll() * 70.0;
        let t = 0.035 + rng.roll() * 0.05;
        let l = 60.0 + rng.roll() * 90.0;
        let (foot, knee, top) = ((x - l, h), (x - l * 0.5, y(t * 0.7)), (x - 8.0, y(t)));
        p.polygon(&[foot, knee, top, (x + l * 0.3, y(t * 0.8)), (x + l, h)], RED);
        p.polygon(&[foot, knee, top, (x - l * 0.2, h)], RED | GREEN);
    }
    for [a, top, k] in VOLCANOES {
        let x = a.rem_euclid(1.0) * W as f32;
        let lip = wide(0.042 * k);
        let mut side = |s: f32| -> Vec<(f32, f32)> {
            (0..=9)
                .map(|i| {
                    let q = i as f32 / 9.0;
                    let rough = if i > 0 && i < 9 {
                        (rng.roll() - 0.5) * 7.0
                    } else {
                        0.0
                    };
                    (
                        x + s * (lip + wide(0.52 * k) * q.powf(1.75) + rough),
                        y(top * (1.0 - q)),
                    )
                })
                .collect()
        };
        let (mut left, right) = (side(-1.0), side(1.0));
        left.reverse();
        let crater = (x - lip * 0.4, y(top - 0.014));
        let mut cone = left.clone();
        cone.extend([crater, (x + lip * 0.5, y(top - 0.01))]);
        cone.extend(&right);
        p.polygon(&cone, RED);
        let mut sunny = left;
        sunny.extend([
            crater,
            (x - lip * 0.1, y(top * 0.72)),
            (x - lip * 0.9, y(top * 0.55)),
            (x - lip * 0.3, y(top * 0.3)),
            (x - lip * 1.8, h),
        ]);
        p.polygon(&sunny, RED | GREEN);
        for (d, to, width) in [(0.1, 0.42, 4.0), (0.75, 0.62, 3.0), (-0.7, 0.7, 3.0)] {
            let mut stream = vec![(x + d * lip * 0.6, y(top - 0.008))];
            stream.extend((1..6).map(|i| {
                let q = i as f32 / 5.0 * (1.0 - to);
                let wobble = if i % 2 == 1 { 4.0 } else { -3.0 };
                (
                    x + d * (lip + wide(0.5 * k) * q.powf(1.7) * 0.8) + wobble * k,
                    y(top * (1.0 - q)),
                )
            }));
            p.line(&stream, width * k, RED | BLUE);
        }
        let pool = [
            (-0.92, 0.0),
            (-0.4, 0.016),
            (0.5, 0.013),
            (0.92, 0.0),
            (0.5, 0.028),
            (-0.4, 0.03),
        ];
        p.polygon(&pool.map(|(d, down)| (x + lip * d, y(top - down))), RED | BLUE);
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(p: &Paint, channel: usize) -> usize {
        p.data.chunks(4).filter(|c| c[channel] == 255).count()
    }

    #[test]
    fn the_sky_has_clouds_and_room_between_them() {
        let p = sky();
        for channel in [0, 2] {
            let share = count(&p, channel) as f32 / (p.width * p.height) as f32;
            assert!((0.05..0.6).contains(&share), "channel {channel}: {share}");
        }
    }

    #[test]
    fn every_volcano_reaches_its_height_and_carries_lava() {
        let p = land();
        for [a, top, _] in VOLCANOES {
            let x = (a.rem_euclid(1.0) * p.width as f32) as usize;
            let highest =
                (0..p.height).find(|y| (x - 40..x + 40).any(|x| p.data[(y * p.width + x) * 4] == 255));
            let el = (p.height - highest.unwrap()) as f32 / p.height as f32 * 0.5;
            assert!((el - top).abs() < 0.01, "{el} for {top}");
            assert!((0..p.height).any(|y| p.data[(y * p.width + x) * 4 + 2] == 255));
        }
    }
}
