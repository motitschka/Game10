//! Vectors, 4x4 matrices, springs and the small curves the scene moves by.

use std::f32::consts::{PI, TAU};

pub type V3 = [f32; 3];
/// A 4x4 matrix, column by column, as OpenGL takes it.
pub type M4 = [f32; 16];

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Runs from 0 at `a` to 1 at `b`, soft at both ends.
pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let x = ((x - a) / (b - a)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// `x` on its way to `to`, the same at any frame rate. An endless `dt` arrives at once.
pub fn follow(x: f32, to: f32, speed: f32, dt: f32) -> f32 {
    to + (x - to) * (-speed * dt).exp()
}

/// The angle nearest to `a` that points the same way as `b`.
pub fn near(a: f32, b: f32) -> f32 {
    a + (b - a + PI).rem_euclid(TAU) - PI
}

pub fn add(a: V3, b: V3, k: f32) -> V3 {
    std::array::from_fn(|i| a[i] + b[i] * k)
}

pub fn sub(a: V3, b: V3) -> V3 {
    add(a, b, -1.0)
}

/// `t` of the way from `a` to `b`: points and colours.
pub fn mix(a: V3, b: V3, t: f32) -> V3 {
    std::array::from_fn(|i| lerp(a[i], b[i], t))
}

pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn len(a: V3) -> f32 {
    dot(a, a).sqrt()
}

pub fn unit(a: V3) -> V3 {
    let l = len(a);
    if l == 0.0 { a } else { a.map(|x| x / l) }
}

pub fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The product of the matrices; the last one is applied first.
pub fn mm<const N: usize>(ms: [M4; N]) -> M4 {
    ms.into_iter().reduce(|a, b| mul(&a, &b)).unwrap_or(scale(1.0))
}

pub fn mul(a: &M4, b: &M4) -> M4 {
    std::array::from_fn(|k| {
        let (c, i) = (k / 4 * 4, k % 4);
        a[i] * b[c] + a[4 + i] * b[c + 1] + a[8 + i] * b[c + 2] + a[12 + i] * b[c + 3]
    })
}

pub const fn shift(x: f32, y: f32, z: f32) -> M4 {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, x, y, z, 1.0,
    ]
}

pub const fn shift_to(p: V3) -> M4 {
    shift(p[0], p[1], p[2])
}

pub const fn stretch(x: f32, y: f32, z: f32) -> M4 {
    [
        x, 0.0, 0.0, 0.0, 0.0, y, 0.0, 0.0, 0.0, 0.0, z, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

pub const fn scale(k: f32) -> M4 {
    stretch(k, k, k)
}

pub fn turn_x(a: f32) -> M4 {
    let (s, c) = a.sin_cos();
    [
        1.0, 0.0, 0.0, 0.0, 0.0, c, s, 0.0, 0.0, -s, c, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

pub fn turn_y(a: f32) -> M4 {
    let (s, c) = a.sin_cos();
    [
        c, 0.0, -s, 0.0, 0.0, 1.0, 0.0, 0.0, s, 0.0, c, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

pub fn turn_z(a: f32) -> M4 {
    let (s, c) = a.sin_cos();
    [
        c, s, 0.0, 0.0, -s, c, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

/// Where `m` puts the point `p`.
pub fn at(m: &M4, p: V3) -> V3 {
    std::array::from_fn(|i| m[i] * p[0] + m[4 + i] * p[1] + m[8 + i] * p[2] + m[12 + i])
}

pub fn origin(m: &M4) -> V3 {
    [m[12], m[13], m[14]]
}

/// `m` without its shift: how it turns directions.
pub fn turn_only(m: &M4) -> M4 {
    let mut r = *m;
    r[12..15].fill(0.0);
    r
}

pub fn mix_m(a: &M4, b: &M4, t: f32) -> M4 {
    std::array::from_fn(|i| lerp(a[i], b[i], t))
}

/// The inverse of a matrix that only turns and shifts.
pub fn rigid_inverse(m: &M4) -> M4 {
    let mut r = [
        m[0], m[4], m[8], 0.0, m[1], m[5], m[9], 0.0, m[2], m[6], m[10], 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    let p = at(&r, origin(m));
    for i in 0..3 {
        r[12 + i] = -p[i];
    }
    r
}

/// A matrix at `p` whose y axis is `d`, length included, and whose z axis looks towards
/// `towards`; `thick` scales it across.
pub fn aim(p: V3, d: V3, towards: V3, thick: f32) -> M4 {
    let y = unit(d);
    let x = unit(cross(y, towards));
    let z = cross(x, y);
    let (x, z) = (x.map(|v| v * thick), z.map(|v| v * thick));
    [
        x[0], x[1], x[2], 0.0, d[0], d[1], d[2], 0.0, z[0], z[1], z[2], 0.0, p[0], p[1], p[2], 1.0,
    ]
}

/// A value that is pulled to its target like a weight on a spring.
#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub x: f32,
    pub to: f32,
    pub v: f32,
    w: f32,
    damping: f32,
}

impl Spring {
    /// At rest at `x`. `hz` is how fast it swings; with a `damping` of 1 it arrives without
    /// swinging past its target.
    pub const fn new(x: f32, hz: f32, damping: f32) -> Spring {
        Spring {
            x,
            to: x,
            v: 0.0,
            w: hz * TAU,
            damping,
        }
    }

    /// Moves on by `dt` seconds. An endless `dt` puts it at rest on its target.
    pub fn step(&mut self, dt: f32) -> f32 {
        if !dt.is_finite() {
            self.set(self.to);
            return self.x;
        }
        let n = (dt * 120.0).ceil();
        for _ in 0..n as u32 {
            let h = dt / n;
            self.v += ((self.to - self.x) * self.w * self.w - 2.0 * self.damping * self.w * self.v) * h;
            self.x += self.v * h;
        }
        self.x
    }

    pub fn set(&mut self, x: f32) {
        self.x = x;
        self.to = x;
        self.v = 0.0;
    }
}

/// Small repeatable random numbers (mulberry32): the same seed always makes the same island.
#[derive(Debug, Clone)]
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Rng {
        Rng(seed)
    }

    /// The next number, from 0 up to 1.
    pub fn roll(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let s = self.0;
        let mut t = (s ^ (s >> 15)).wrapping_mul(1 | s);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        ((t ^ (t >> 14)) as f64 / 4_294_967_296.0) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rigid_inverse_undoes_the_matrix() {
        let m = mm([shift(3.0, -2.0, 7.0), turn_y(0.7), turn_x(-0.3)]);
        let p = at(&rigid_inverse(&m), at(&m, [1.0, 2.0, 3.0]));
        assert!(len(sub(p, [1.0, 2.0, 3.0])) < 1e-4, "{p:?}");
    }

    #[test]
    fn aim_reaches_from_one_point_to_the_other() {
        let (a, b) = ([1.0, 1.0, 0.0], [2.0, 3.0, -1.0]);
        let m = aim(a, sub(b, a), [0.0, 0.0, 1.0], 0.2);
        assert!(len(sub(at(&m, [0.0, 1.0, 0.0]), b)) < 1e-5);
    }

    #[test]
    fn a_spring_arrives_and_an_endless_step_arrives_at_once() {
        let mut s = Spring::new(0.0, 2.0, 0.6);
        s.to = 1.0;
        for _ in 0..240 {
            s.step(1.0 / 60.0);
        }
        assert!((s.x - 1.0).abs() < 1e-3, "{}", s.x);
        s.to = 5.0;
        assert_eq!(s.step(f32::INFINITY), 5.0);
        assert_eq!(follow(0.0, 3.0, 2.0, f32::INFINITY), 3.0);
    }

    #[test]
    fn near_takes_the_short_way_round() {
        assert!((near(0.1, TAU - 0.1) + 0.1).abs() < 1e-5);
    }

    /// The first numbers the prototype's generator gives for seed 4.
    #[test]
    fn random_numbers_match_the_prototypes() {
        let mut r = Rng::new(4);
        let got: Vec<f32> = (0..3).map(|_| r.roll()).collect();
        for (g, want) in got.iter().zip(RNG4) {
            assert!((g - want).abs() < 1e-6, "{got:?}");
        }
    }

    const RNG4: [f32; 3] = [0.9236362, 0.3330459, 0.2216679];
}
