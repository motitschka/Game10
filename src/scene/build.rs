//! Modelling with code: every shape is built from flat, coloured triangles.

use std::f32::consts::TAU;

use super::math::*;

/// What a surface is, for the world's shader: plain colour, or one of the painted grounds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Material {
    Plain = 0,
    /// The checkered top of an island.
    Floor = 1,
    /// An island's side, down into the water.
    Shore = 2,
    Water = 3,
    Waterfall = 4,
}

/// A corner of a triangle, as the shader reads it: position, colour, material.
pub type Corner = [f32; 7];

/// The colour of a face: one for all, or picked by where the middle of the face is.
pub trait Paint {
    fn at(&self, middle: V3) -> V3;
}

impl Paint for V3 {
    fn at(&self, _: V3) -> V3 {
        *self
    }
}

impl<F: Fn(f32, f32, f32) -> V3> Paint for F {
    fn at(&self, [x, y, z]: V3) -> V3 {
        self(x, y, z)
    }
}

/// `n` points round a circle, each made by `f` from its cosine, sine and number; `offset` turns
/// the circle by that share of a step.
pub fn circle(n: usize, offset: f32, f: impl Fn(f32, f32, usize) -> V3) -> Vec<V3> {
    (0..n)
        .map(|i| {
            let (s, c) = ((i as f32 + offset) / n as f32 * TAU).sin_cos();
            f(c, s, i)
        })
        .collect()
}

/// The triangles made so far, and where the next shape goes.
pub struct Builder {
    pub corners: Vec<Corner>,
    here: M4,
    pub material: Material,
}

impl Default for Builder {
    fn default() -> Builder {
        Builder {
            corners: Vec::new(),
            here: scale(1.0),
            material: Material::Plain,
        }
    }
}

impl Builder {
    /// Builds what `f` builds, placed by `m`.
    pub fn put(&mut self, m: M4, f: impl FnOnce(&mut Builder)) {
        let outer = self.here;
        self.here = mul(&outer, &m);
        f(self);
        self.here = outer;
    }

    /// A flat face; its first point must see all the others.
    pub fn face(&mut self, points: &[V3], paint: &impl Paint) {
        let sum = points.iter().fold([0.0; 3], |s, &p| add(s, p, 1.0));
        let [r, g, b] = paint.at(sum.map(|v| v / points.len() as f32));
        let q: Vec<V3> = points.iter().map(|&p| at(&self.here, p)).collect();
        for i in 2..q.len() {
            for [x, y, z] in [q[0], q[i - 1], q[i]] {
                self.corners.push([x, y, z, r, g, b, self.material as u8 as f32]);
            }
        }
    }

    /// A skin over rings with the same number of points, with a lid on the first and last one.
    pub fn loft(&mut self, rings: &[Vec<V3>], paint: impl Paint) {
        self.skin(rings, &paint);
        for ring in [rings.first(), rings.last()].into_iter().flatten() {
            self.face(ring, &paint);
        }
    }

    /// A skin over rings, open at both ends.
    pub fn skin(&mut self, rings: &[Vec<V3>], paint: &impl Paint) {
        for pair in rings.windows(2) {
            let (p, q) = (&pair[0], &pair[1]);
            for i in 0..p.len() {
                let j = (i + 1) % p.len();
                self.face(&[p[i], p[j], q[j], q[i]], paint);
            }
        }
    }

    /// A ball with radii `r`, of `n` sides and `m` rows.
    pub fn ball(&mut self, [x, y, z]: V3, r: V3, paint: impl Paint, n: usize, m: usize) {
        let rings: Vec<Vec<V3>> = (0..=m)
            .map(|k| {
                let (h, w) = ((k as f32 / m as f32 - 0.5) * 2.9).sin_cos();
                circle(n, 0.5, |c, s, _| {
                    [x + r[0] * w * c, y + r[1] * h, z + r[2] * w * s]
                })
            })
            .collect();
        self.loft(&rings, paint);
    }

    /// A round pillar standing on `foot`, `h` high, from radius `r1` to `r2`.
    pub fn pillar(&mut self, [x, y, z]: V3, r1: f32, r2: f32, h: f32, paint: impl Paint, n: usize) {
        let ring = |r: f32, y: f32| circle(n, 0.5, |c, s, _| [x + r * c, y, z + r * s]);
        self.loft(&[ring(r1, y), ring(r2, y + h)], paint);
    }

    /// A round stick from `a` to `b`, from radius `r1` to `r2`.
    pub fn rod(&mut self, a: V3, b: V3, r1: f32, r2: f32, paint: impl Paint, n: usize) {
        let d = sub(b, a);
        let towards = if d[2].abs() > 0.9 * len(d) {
            [0.0, 1.0, 0.0]
        } else {
            [0.0, 0.0, 1.0]
        };
        self.put(aim(a, d, towards, 1.0), |s| {
            s.pillar([0.0; 3], r1, r2, 1.0, paint, n);
        });
    }

    /// A box around its middle; `bevel` pulls its corners in.
    pub fn block(&mut self, [x, y, z]: V3, [w, h, d]: V3, paint: impl Paint, bevel: f32) {
        let ring = |z: f32, k: f32| -> Vec<V3> {
            let (w, h) = (w / 2.0, h / 2.0);
            [
                (-w + k, -h),
                (w - k, -h),
                (w, -h + k),
                (w, h - k),
                (w - k, h),
                (-w + k, h),
                (-w, h - k),
                (-w, -h + k),
            ]
            .map(|(a, b)| [x + a, y + b, z])
            .to_vec()
        };
        let (back, front) = (z - d / 2.0, z + d / 2.0);
        if bevel == 0.0 {
            self.loft(&[ring(back, 0.0), ring(front, 0.0)], paint);
            return;
        }
        let small = |ring: Vec<V3>| -> Vec<V3> {
            let k = |size: f32| 1.0 - bevel * 0.5 / size * 2.0;
            ring.into_iter()
                .map(|[a, b, c]| [x + (a - x) * k(w), y + (b - y) * k(h), c])
                .collect()
        };
        let cut = bevel * 2.0;
        self.loft(
            &[
                small(ring(back, cut)),
                ring(back + bevel * 0.4, cut),
                ring(front - bevel * 0.4, cut),
                small(ring(front, cut)),
            ],
            paint,
        );
    }

    /// A flat shape seen from the side, each point as z, y and half its thickness there; the
    /// first point must see all the others.
    pub fn slab(&mut self, points: &[V3], paint: V3, edge: V3) {
        for s in [-1.0, 1.0] {
            for i in 2..points.len() {
                let side = [points[0], points[i - 1], points[i]].map(|[z, y, t]| [t * s, y, z]);
                self.face(&side, &paint);
            }
        }
        for (i, p) in points.iter().enumerate() {
            let q = points[(i + 1) % points.len()];
            self.face(
                &[
                    [p[2], p[1], p[0]],
                    [-p[2], p[1], p[0]],
                    [-q[2], q[1], q[0]],
                    [q[2], q[1], q[0]],
                ],
                &edge,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_face_is_coloured_by_its_middle_and_moved_by_put() {
        let mut b = Builder::default();
        b.put(shift(10.0, 0.0, 0.0), |b| {
            b.face(
                &[[0.0, 0.0, 0.0], [3.0, 0.0, 0.0], [0.0, 3.0, 0.0]],
                &|x: f32, _: f32, _: f32| [x, 0.0, 0.0],
            );
        });
        assert_eq!(b.corners.len(), 3);
        assert_eq!(b.corners[0], [10.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn a_rod_reaches_both_ends() {
        let mut b = Builder::default();
        b.rod([0.0; 3], [0.0, 0.0, 2.0], 0.1, 0.1, [1.0; 3], 6);
        let z = b.corners.iter().map(|c| c[2]);
        assert!(z.clone().fold(f32::MAX, f32::min).abs() < 1e-5);
        assert!((z.fold(f32::MIN, f32::max) - 2.0).abs() < 1e-5);
    }
}
