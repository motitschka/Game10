//! The world behind the menus: a small red shark on a checkered island, holding the handheld that
//! shows the chosen Game (ADR 0025).
//!
//! [`Scene`] knows what happens, without drawing anything: it is told which Shelf and Game are
//! chosen, moves on with the time, and lists what there is to see in a [`Frame`]. [`gpu::Stage`]
//! draws a `Frame` with OpenGL: the world small and in whole pixels, the covers sharp on top.

pub mod build;
pub mod gpu;
pub mod math;
pub mod models;
pub mod paint;
pub mod shark;
pub mod world;

use math::*;
use models::Part;
use shark::Shark;
use world::{ISLAND, Light, Place, Splash, Tones};

/// The focal length of the camera on the 1920x1080 design: 50 degrees over its height.
pub const FOCAL: f32 = 1158.0;

/// A part's own colours, mixed with nothing.
const NO_TINT: [f32; 4] = [0.0; 4];
/// White all over, whatever the part's own colours and the light are.
const TINTLESS: [f32; 4] = [1.0; 4];

/// A part of a model at its place.
#[derive(Debug, Clone, Copy)]
pub struct Draw {
    pub part: Part,
    pub at: M4,
    /// From 0 to 1: an ink line goes round it wherever something with a clearly lower number is
    /// behind it.
    pub edge: f32,
    /// A colour and how much of it is mixed in.
    pub tint: [f32; 4],
}

#[derive(Debug, Clone, Default)]
pub struct DrawList {
    pub draws: Vec<Draw>,
}

impl DrawList {
    fn draw(&mut self, part: Part, at: M4, edge: f32) {
        self.draw_tinted(part, at, edge, NO_TINT);
    }

    fn draw_tinted(&mut self, part: Part, at: M4, edge: f32, tint: [f32; 4]) {
        self.draws.push(Draw { part, at, edge, tint });
    }
}

/// An island with its checkered floor, and the pool and waterfall round it.
#[derive(Debug, Clone, Copy)]
pub struct Island {
    pub at: V3,
    pub tones: Tones,
    /// The last one lies in the open sea.
    pub last: bool,
}

/// The shark's shadow on the island under it: `flat` presses its parts onto the ground.
#[derive(Debug, Clone, Copy)]
pub struct Shadow {
    pub island: V3,
    pub flat: M4,
    pub colour: V3,
}

/// A cover in the world.
#[derive(Debug, Clone, Copy)]
pub struct Card {
    /// The cover's number, as given to [`Scene::new`].
    pub cover: u64,
    pub at: M4,
    /// The width of its white border, as a share of its height.
    pub border: f32,
}

/// Everything there is to see at one moment.
#[derive(Debug, Clone)]
pub struct Frame {
    /// Where the camera is and how it is turned.
    pub camera: M4,
    pub sun: V3,
    pub tones: Tones,
    pub light: Light,
    /// 0 by day, 1 in the evening.
    pub evening: f32,
    /// In seconds.
    pub time: f32,
    pub islands: Vec<Island>,
    pub shadow: Shadow,
    pub list: DrawList,
    /// The first parts of `list` are the shark's, which cast the shadow.
    pub shark: usize,
    /// Back to front.
    pub cards: Vec<Card>,
}

impl Frame {
    /// Where `card` shows: the box round it as left, top, width and height, on a design 1920 wide
    /// and `height` tall.
    pub fn place(&self, card: &Card, height: f32) -> [f32; 4] {
        let seen = mul(&rigid_inverse(&self.camera), &card.at);
        let corners = [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)].map(|(x, y)| {
            let [x, y, z] = at(&seen, [x, y, 0.0]);
            let near = FOCAL / (-z).max(0.05);
            (960.0 + x * near, height / 2.0 - y * near)
        });
        let ends = |v: [f32; 4]| {
            let low = v.into_iter().fold(f32::INFINITY, f32::min);
            (low, v.into_iter().fold(f32::NEG_INFINITY, f32::max) - low)
        };
        let ((x, w), (y, h)) = (ends(corners.map(|c| c.0)), ends(corners.map(|c| c.1)));
        [x, y, w, h]
    }
}

/// The Games of a Shelf as the scene sees them.
#[derive(Debug, Clone)]
struct Row {
    covers: Vec<u64>,
    chosen: usize,
    /// Each cover's place: 0 = on the handheld, 1 = the first one to its right.
    slots: Vec<Spring>,
    /// 0 = in view, 1 = below, -1 = above.
    level: Spring,
}

/// A cover at rest at `slot`.
fn slot_at(slot: f32) -> Spring {
    Spring::new(slot, 1.9, 0.72)
}

impl Row {
    /// Turns the Shelf to its `chosen`-th cover.
    fn choose(&mut self, chosen: usize) {
        self.chosen = chosen;
        for (k, slot) in self.slots.iter_mut().enumerate() {
            slot.to = k as f32 - chosen as f32;
        }
    }

    /// Puts `covers` on the Shelf, the `chosen`-th on the handheld. The ones that were there move
    /// from where they are to their new place.
    fn put(&mut self, covers: &[u64], chosen: usize) {
        self.slots = covers
            .iter()
            .enumerate()
            .map(|(k, cover)| match self.covers.iter().position(|c| c == cover) {
                Some(was) => self.slots[was],
                None => slot_at(k as f32 - chosen as f32),
            })
            .collect();
        self.covers = covers.to_vec();
        self.choose(chosen);
    }
}

pub struct Scene {
    rows: Vec<Row>,
    shelf: usize,
    shark: Shark,
    splash: Splash,
    /// How far the plants of each island have grown: they sprout where the shark lives.
    grown: Vec<Spring>,
    tones: Tones,
    is_evening: bool,
    evening: f32,
    /// Reduced motion: still pictures.
    still: bool,
    time: f32,
    dt: f32,
    /// The Shelf whose cover is on the handheld while it goes into the pocket.
    pocketed_shelf: usize,
}

/// The Home camera, relative to the island.
fn camera(on: V3) -> M4 {
    mm([shift_to(on), shift(2.22, 2.3, 5.0), turn_x(-0.105)])
}

/// A spot on the 1920x1080 design, `d` away from the camera.
fn on_design(x: f32, y: f32, d: f32) -> M4 {
    shift((x - 960.0) / FOCAL * d, (540.0 - y) / FOCAL * d, -d)
}

/// The handheld hangs this much further away and is this much larger than it looks: the same
/// picture, but within the shark's reach.
const FURTHER: f32 = 1.58;

/// Where the handheld hangs in the picture, up to the player's face.
fn held(camera: &M4) -> M4 {
    mm([
        *camera,
        on_design(905.0, 452.0, 3.0 * FURTHER),
        turn_y(-0.22),
        turn_x(-0.04),
        turn_z(0.1),
        scale(FURTHER),
        shift(0.0, -0.69, 0.0),
    ])
}

/// A cover's height in the world.
const COVER: f32 = 1.24;
/// Where the covers beside the handheld are, from the third on the left to the fifth on the right,
/// without the one on it: x, y and height on the design, turn, roll.
const SLOTS: [[f32; 5]; 9] = [
    [505.0, 190.0, 40.0, 0.5, 0.1],
    [492.0, 205.0, 160.0, 0.45, 0.08],
    [652.0, 236.0, 232.0, 0.35, 0.05],
    [0.0; 5],
    [1292.0, 338.0, 384.0, -0.3, -0.05],
    [1538.0, 306.0, 312.0, -0.36, -0.03],
    [1742.0, 318.0, 256.0, -0.42, 0.02],
    [1905.0, 352.0, 212.0, -0.45, 0.06],
    [2040.0, 400.0, 180.0, -0.5, 0.1],
];

/// The place of the cover at `slot`, which may be between two places; `screen` is the handheld's.
fn cover_at(slot: f32, bob: f32, camera: &M4, screen: &M4) -> M4 {
    let place = |k: i32| {
        let k = k.clamp(-3, 5);
        if k == 0 {
            return *screen;
        }
        let [x, y, h, turn, roll] = SLOTS[(k + 3) as usize];
        mm([
            *camera,
            on_design(x, y + bob, COVER * FOCAL / h),
            turn_y(turn),
            turn_z(roll),
            stretch(COVER / 1.5, COVER, 1.0),
        ])
    };
    let whole = slot.floor();
    mix_m(&place(whole as i32), &place(whole as i32 + 1), slot - whole)
}

impl Scene {
    /// A scene with one island per Shelf, each with its covers as numbers the caller knows.
    pub fn new(shelves: Vec<Vec<u64>>, evening: bool, still: bool) -> Scene {
        let rows = shelves
            .into_iter()
            .enumerate()
            .map(|(i, covers)| Row {
                chosen: 0,
                slots: (0..covers.len()).map(|k| slot_at(k as f32)).collect(),
                covers,
                level: Spring::new(i.min(1) as f32, 1.5, 0.8),
            })
            .collect::<Vec<_>>();
        let evening_now = if evening { 1.0 } else { 0.0 };
        Scene {
            shelf: 0,
            shark: Shark::new(world::island(0)),
            splash: Splash::default(),
            grown: (0..rows.len())
                .map(|i| Spring::new(if i == 0 { 1.0 } else { 0.0 }, 1.3, 0.55))
                .collect(),
            tones: world::tones(0, evening_now),
            is_evening: evening,
            evening: evening_now,
            still,
            time: 0.0,
            dt: 0.0,
            pocketed_shelf: 0,
            rows,
        }
    }

    pub fn shelf(&self) -> usize {
        self.shelf
    }

    /// The number of the chosen Game on the Shelf.
    pub fn chosen(&self) -> usize {
        self.rows.get(self.shelf).map_or(0, |r| r.chosen)
    }

    pub fn set_evening(&mut self, evening: bool) {
        self.is_evening = evening;
    }

    pub fn is_evening(&self) -> bool {
        self.is_evening
    }

    /// How far the light has turned from day (0) to evening (1).
    pub fn evening(&self) -> f32 {
        self.evening
    }

    /// Reduced motion on or off.
    pub fn set_still(&mut self, still: bool) {
        self.still = still;
    }

    /// Chooses the Game `by` further on the Shelf (-1 or 1).
    pub fn move_by(&mut self, by: i32) {
        let to = self.chosen().saturating_add_signed(by as isize);
        let covers = self.rows.get(self.shelf).map_or(0, |r| r.covers.len());
        if to >= covers || to == self.chosen() {
            self.bump(by);
        } else {
            self.turn_to(to);
        }
    }

    /// The Shelf doesn't go on in the direction of `by`: the covers and the shark jolt.
    pub fn bump(&mut self, by: i32) {
        let dir = by.signum() as f32;
        if let Some(row) = self.rows.get_mut(self.shelf) {
            for slot in &mut row.slots {
                slot.v -= dir * 2.0;
            }
        }
        self.shark.bump(dir);
    }

    /// Chooses the `to`-th Game of the Shelf.
    fn turn_to(&mut self, to: usize) {
        let Some(row) = self.rows.get_mut(self.shelf) else {
            return;
        };
        let dir = if to < row.chosen { -1.0 } else { 1.0 };
        row.choose(to);
        self.shark.show_game(dir);
    }

    /// Goes to the Shelf `by` further down (-1 or 1).
    pub fn shelf_by(&mut self, by: i32) {
        let to = self.shelf.saturating_add_signed(by as isize);
        if to >= self.rows.len() || to == self.shelf {
            self.stumble();
        } else {
            self.jump_to(to);
        }
    }

    /// There is no Shelf that way: the shark stumbles.
    pub fn stumble(&mut self) {
        self.shark.stumble();
    }

    /// Jumps to the `to`-th Shelf.
    fn jump_to(&mut self, to: usize) {
        if self.shark.pocketed() < 0.5 {
            self.pocketed_shelf = self.shelf;
        }
        let camera = self.camera_spot(0.0);
        let dir = if to < self.shelf { -1.0 } else { 1.0 };
        self.shelf = to;
        self.set_levels();
        self.shark.jump(world::island(to), camera, dir, self.still);
    }

    /// Heads every Shelf's covers for their level: in view, above or below.
    fn set_levels(&mut self) {
        for (i, row) in self.rows.iter_mut().enumerate() {
            row.level.to = (i as f32 - self.shelf as f32).clamp(-1.0, 1.0);
        }
    }

    /// Shows `shelves` with the `shelf`-th in front and the `chosen`-th cover of each on the
    /// handheld. Whatever changed since the last time moves there: the shark jumps to another
    /// Shelf and shows another Game, and covers that are still there keep their place until they
    /// glide to the new one. A different number of Shelves is another world, shown at rest.
    pub fn show(&mut self, shelves: &[Vec<u64>], shelf: usize, chosen: &[usize]) {
        if shelves.len() != self.rows.len() {
            let time = self.time;
            *self = Scene::new(shelves.to_vec(), self.is_evening, self.still);
            self.time = time;
            self.settle(shelf, chosen);
            return;
        }
        for (i, (covers, &chosen)) in shelves.iter().zip(chosen).enumerate() {
            if self.rows[i].covers != *covers {
                self.rows[i].put(covers, chosen);
            } else if self.rows[i].chosen != chosen {
                if i == self.shelf {
                    self.turn_to(chosen);
                } else {
                    self.rows[i].choose(chosen);
                }
            }
        }
        if shelf != self.shelf && shelf < self.rows.len() {
            self.jump_to(shelf);
        }
    }

    /// Puts the `shelf`-th Shelf in front and the `chosen`-th cover of each on the handheld, all at
    /// rest.
    pub fn settle(&mut self, shelf: usize, chosen: &[usize]) {
        self.shelf = shelf.min(self.rows.len().saturating_sub(1));
        self.pocketed_shelf = self.shelf;
        self.shark = Shark::new(world::island(self.shelf));
        self.set_levels();
        for (row, &chosen) in self.rows.iter_mut().zip(chosen) {
            row.choose(chosen);
            row.level.set(row.level.to);
            for slot in &mut row.slots {
                slot.set(slot.to);
            }
        }
        for (i, grown) in self.grown.iter_mut().enumerate() {
            grown.set(if i == self.shelf { 1.0 } else { 0.0 });
        }
        self.tones = world::tones(self.shelf, self.evening);
    }

    /// The point on the ground the camera follows, `dt` from now.
    fn camera_spot(&self, dt: f32) -> V3 {
        self.shark
            .camera(dt)
            .unwrap_or_else(|| world::island(self.shelf).at)
    }

    /// Moves on by `dt` seconds and returns what there is to see.
    pub fn step(&mut self, dt: f32) -> Frame {
        // Reduced motion: everything arrives at once, and nothing moves by itself.
        let dt = if self.still { f32::INFINITY } else { dt };
        self.dt = dt;
        self.time = if self.still { 0.0 } else { self.time + dt };
        let spot = self.camera_spot(dt);
        let home = world::island(self.shelf);
        self.shark.step(dt, home, &mut self.splash);
        self.splash.step(dt);
        for row in &mut self.rows {
            row.level.step(dt);
            for slot in &mut row.slots {
                slot.step(dt);
            }
        }
        for (i, grown) in self.grown.iter_mut().enumerate() {
            grown.to = if i == self.shelf { 1.0 } else { 0.0 };
            grown.step(dt);
        }
        let evening = if self.is_evening { 1.0 } else { 0.0 };
        self.evening = follow(self.evening, evening, 3.0, dt);
        let wanted = world::tones(self.shelf, self.evening);
        for (now, to) in self.tones.iter_mut().flatten().zip(wanted.iter().flatten()) {
            *now = follow(*now, *to, 3.2, dt);
        }
        self.frame(spot, home)
    }

    fn frame(&mut self, spot: V3, home: Place) -> Frame {
        let t = self.time;
        let camera = camera(spot);
        let mut list = DrawList::default();
        let drawn = self.shark.draw(&mut list, held(&camera), t, self.dt, self.still);
        self.splash.draw(&mut list);
        for (i, grown) in self.grown.iter().enumerate() {
            if grown.x > 0.02 {
                let last = i + 1 == self.rows.len();
                world::draw_island_life(&mut list, i, last, grown.x, t);
            }
        }
        world::draw_fliers(&mut list, spot, self.tones[1], t);
        let islands = (0..self.rows.len())
            .map(|i| (i, world::island(i).at))
            // The others are out of sight.
            .filter(|(_, at)| (at[1] - spot[1]).abs() <= 9.0)
            .map(|(i, at)| Island {
                at,
                tones: if i == self.shelf {
                    self.tones
                } else {
                    world::tones(i, self.evening)
                },
                last: i + 1 == self.rows.len(),
            })
            .collect();
        let sun = unit([-0.5, 0.78, 0.5]);
        Frame {
            camera,
            sun,
            tones: self.tones,
            light: world::light(&self.tones, self.evening),
            evening: self.evening,
            time: t,
            islands,
            shadow: shadow(home.at, sun, self.tones[4]),
            shark: drawn.parts,
            cards: self.cards(&camera, &drawn.handheld),
            list,
        }
    }

    fn cards(&self, camera: &M4, handheld: &M4) -> Vec<Card> {
        // The screen on the handheld's upper half.
        let screen = mm([*handheld, shift(0.0, 0.72, 0.1), stretch(0.8, 1.2, 1.0)]);
        let up = unit([handheld[4], handheld[5], handheld[6]]);
        let pocketed = self.shark.pocketed();
        // On the way into the pocket the old cover is still on the screen; the new one comes out.
        let on_screen = if self.shark.pocketing() {
            self.pocketed_shelf
        } else {
            self.shelf
        };
        let mut cards = Vec::new();
        for (i, row) in self.rows.iter().enumerate() {
            let level = row.level.x;
            if level.abs() > 0.97 {
                continue;
            }
            for (k, (slot, &cover)) in row.slots.iter().zip(&row.covers).enumerate() {
                let slot = slot.x;
                if !(-3.4..=5.0).contains(&slot) {
                    continue;
                }
                let along_with_it = pocketed > 0.0 && k == row.chosen;
                if along_with_it && (pocketed > 0.4 || i != on_screen) {
                    continue;
                }
                let bob = if self.still {
                    0.0
                } else {
                    (self.time * 1.5 + k as f32 * 1.3).sin() * 6.0
                };
                let mut at = cover_at(slot, bob, camera, &screen);
                if !along_with_it {
                    // Along the handheld's own screen, or it would cut through it.
                    let lift = level * -5.2 * (0.55 + 0.45 * smooth(0.0, 1.0, level.abs()));
                    let n = (1.0 - slot.abs().min(1.0)).powi(2);
                    let way = [up[0] * n, lerp(1.0, up[1], n), up[2] * n];
                    at = mul(&shift_to(way.map(|v| v * lift)), &at);
                }
                let border = 0.022 * (slot.abs() * 3.0).min(1.0);
                cards.push((depth(camera, origin(&at)), Card { cover, at, border }));
            }
        }
        cards.retain(|(z, _)| *z > 0.2);
        cards.sort_by(|a, b| b.0.total_cmp(&a.0));
        cards.into_iter().map(|(_, card)| card).collect()
    }
}

/// How far `p` is in front of the camera.
fn depth(camera: &M4, p: V3) -> f32 {
    -at(&rigid_inverse(camera), p)[2]
}

/// The shadow on the island at `island`, away from the `sun`.
fn shadow(island: V3, sun: V3, colour: V3) -> Shadow {
    let (kx, kz) = (-sun[0] / sun[1], -sun[2] / sun[1]);
    let ground = island[1] + 0.012;
    Shadow {
        island,
        flat: [
            1.0,
            0.0,
            0.0,
            0.0, //
            kx,
            0.0,
            kz,
            0.0, //
            0.0,
            0.0,
            1.0,
            0.0, //
            -kx * ground,
            ground,
            -kz * ground,
            1.0,
        ],
        colour,
    }
}

/// The radius of the pool round an island.
pub const POOL: f32 = 7.4;
/// How far under the island's floor the water is.
pub const WATER: f32 = 0.45;

/// The radius of a Shelf's island.
pub const fn island_radius() -> f32 {
    ISLAND
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn scene() -> Scene {
        Scene::new(
            (0..4).map(|s| (s * 10..s * 10 + 6).collect()).collect(),
            false,
            false,
        )
    }

    fn run(scene: &mut Scene, seconds: f32) -> Frame {
        (1..(seconds / DT) as usize).fold(scene.step(DT), |_, _| scene.step(DT))
    }

    #[test]
    fn the_shark_lands_on_the_next_shelf_and_looks_at_the_player_again() {
        let mut s = scene();
        run(&mut s, 1.0);
        s.shelf_by(1);
        assert_eq!(s.shelf(), 1);
        run(&mut s, 0.5);
        assert!(s.shark.is_jumping());
        run(&mut s, 1.5);
        assert!(!s.shark.is_jumping());
        assert_eq!(s.shark.at().at, world::island(1).at);
        assert_eq!(s.camera_spot(0.0), world::island(1).at);
        assert_eq!(s.shark.pocketed(), 0.0);
    }

    /// The owner's wish: up and down, the handheld goes into the pocket.
    #[test]
    fn the_handheld_is_in_the_pocket_whenever_the_shark_is_in_the_air() {
        for by in [1, -1] {
            let mut s = scene();
            if by < 0 {
                s.shelf_by(1);
                run(&mut s, 2.0);
            }
            s.shelf_by(by);
            let ground = s.shark.at().at;
            let mut flown = 0;
            while s.shark.is_jumping() {
                s.step(DT);
                let gone = len(sub(s.shark.at().at, ground));
                if s.shark.is_jumping() && gone > 0.2 {
                    flown += 1;
                    assert!(s.shark.pocketed() > 0.9, "{by}: {}", s.shark.pocketed());
                }
            }
            assert!(flown > 20, "{flown} pictures in the air");
        }
    }

    /// The owner's wish: the arm never stretches further than it does at rest.
    #[test]
    fn the_arm_never_gets_longer_than_its_reach() {
        let mut s = scene();
        for by in [1, 1, -1, 1, 1, 1, -1, -1, -1, -1] {
            s.shelf_by(by);
            for _ in 0..33 {
                s.step(DT);
                assert!(s.shark.arm <= shark::REACH, "{}", s.shark.arm);
            }
            s.move_by(by);
            for _ in 0..33 {
                s.step(DT);
                assert!(s.shark.arm <= shark::REACH, "{}", s.shark.arm);
            }
        }
        run(&mut s, 2.0);
        assert!(s.shark.arm > 1.5, "it holds the handheld again: {}", s.shark.arm);
    }

    #[test]
    fn the_handheld_shows_the_chosen_game_and_after_a_jump_the_other_shelfs() {
        let front = |f: &Frame, s: &Scene| {
            let screen = f.cards.iter().filter(|c| c.border < 0.001);
            let covers: Vec<u64> = screen.map(|c| c.cover).collect();
            assert_eq!(covers.len(), 1, "{covers:?} on shelf {}", s.shelf());
            covers[0]
        };
        let mut s = scene();
        let f = run(&mut s, 1.0);
        assert_eq!(front(&f, &s), 0);
        s.move_by(1);
        s.move_by(1);
        let f = run(&mut s, 3.0);
        assert_eq!(front(&f, &s), 2);
        s.shelf_by(1);
        let f = run(&mut s, 3.0);
        assert_eq!(front(&f, &s), 10);
    }

    #[test]
    fn the_ends_of_a_shelf_and_of_home_stop_the_player() {
        let mut s = scene();
        s.move_by(-1);
        s.shelf_by(-1);
        assert_eq!((s.shelf(), s.chosen()), (0, 0));
        for _ in 0..9 {
            s.move_by(1);
            s.shelf_by(1);
        }
        assert_eq!(s.shelf(), 3);
        let mut empty = Scene::new(vec![Vec::new()], false, false);
        empty.move_by(1);
        assert!(empty.step(DT).cards.is_empty());
    }

    #[test]
    fn reduced_motion_shows_still_pictures() {
        let mut s = Scene::new(vec![vec![0, 1], vec![2, 3]], false, true);
        let picture = |f: &Frame| f.list.draws.iter().map(|d| d.at).collect::<Vec<_>>();
        let first = s.step(DT);
        assert_eq!(picture(&first), picture(&s.step(DT)));
        s.shelf_by(1);
        let there = s.step(DT);
        assert_eq!(s.shark.at().at, world::island(1).at);
        assert_eq!(picture(&there), picture(&s.step(DT)));
        let screen = there.cards.iter().find(|c| c.border < 0.001);
        assert_eq!(screen.map(|c| c.cover), Some(2));
    }

    /// The cover on the handheld and its place on the design.
    fn on_the_handheld(f: &Frame) -> (u64, [f32; 4]) {
        let mut screen = f.cards.iter().filter(|c| c.border < 0.001);
        let card = screen.next().expect("a cover on the handheld");
        assert!(screen.next().is_none());
        (card.cover, f.place(card, 1080.0))
    }

    #[test]
    fn showing_other_shelves_and_games_moves_there() {
        let mut shelves = vec![vec![1, 2, 3], vec![4, 5], vec![]];
        let mut s = Scene::new(shelves.clone(), false, false);
        s.settle(1, &[0, 1, 0]);
        assert_eq!(on_the_handheld(&s.step(DT)).0, 5, "at rest at once");
        s.show(&shelves, 1, &[0, 1, 0]);
        assert!(!s.shark.is_jumping(), "nothing new");
        s.show(&shelves, 0, &[2, 1, 0]);
        assert!(s.shark.is_jumping());
        assert_eq!(on_the_handheld(&run(&mut s, 3.0)).0, 3);

        // Game 2 goes and Game 9 comes: the handheld still shows Game 3, without a move.
        shelves[0] = vec![9, 1, 3];
        s.show(&shelves, 0, &[2, 1, 0]);
        assert_eq!(on_the_handheld(&s.step(DT)).0, 3);
        // An emptied Shelf has nothing to show.
        shelves[0] = vec![];
        s.show(&shelves, 0, &[0, 1, 0]);
        assert!(run(&mut s, 2.0).cards.is_empty());
        // Fewer Shelves: at rest on the one asked for.
        s.show(&[vec![4, 5]], 0, &[1]);
        assert!(!s.shark.is_jumping());
        assert_eq!(on_the_handheld(&s.step(DT)).0, 5);
    }

    /// Clicks go by these places: the cover on the handheld is in the middle, the next one to its
    /// right, and on a taller canvas all of them are further down.
    #[test]
    fn a_cards_place_is_where_it_shows() {
        let mut s = Scene::new(vec![vec![1, 2, 3]], false, true);
        let f = s.step(DT);
        let (_, [x, y, w, h]) = on_the_handheld(&f);
        assert!((x + w / 2.0 - 905.0).abs() < 12.0, "{x} {w}");
        assert!(y > 100.0 && y + h < 700.0 && h > w, "{y} {w} {h}");
        let next = f.cards.iter().find(|c| c.cover == 2).unwrap();
        let [nx, ny, nw, nh] = f.place(next, 1080.0);
        assert!((nx + nw / 2.0 - 1292.0).abs() < 12.0, "{nx} {nw}");
        assert!((ny + nh / 2.0 - 338.0).abs() < 12.0, "{ny} {nh}");
        assert_eq!(f.place(next, 1200.0)[1], ny + 60.0);
    }

    /// Every number of every picture is a real one, also right after a long pause.
    #[test]
    fn nothing_gets_lost_in_a_busy_minute() {
        let mut s = scene();
        for i in 0..600 {
            if i % 7 == 0 {
                s.shelf_by(if i % 21 == 0 { -1 } else { 1 });
            }
            if i % 5 == 0 {
                s.move_by(if i % 3 == 0 { -1 } else { 1 });
            }
            let f = s.step(if i % 50 == 0 { 0.5 } else { DT });
            assert!(f.list.draws.iter().flat_map(|d| d.at).all(f32::is_finite), "{i}");
            assert!(f.cards.iter().flat_map(|c| c.at).all(f32::is_finite), "{i}");
        }
    }
}
