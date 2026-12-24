//! The world behind the menus: a small red shark on a checkered island, holding the handheld that
//! shows the chosen Game (ADR 0025).
//!
//! [`Scene`] knows what happens, without drawing anything: it is told which Shelf, System and Game
//! are chosen, moves on with the time, and lists what there is to see in a [`Frame`]. [`gpu::Stage`]
//! draws a `Frame` with OpenGL: the world small and in whole pixels, the covers sharp on top.

pub mod build;
pub mod gpu;
pub mod math;
pub mod models;
mod opening;
pub mod paint;
pub mod relics;
pub mod shark;
pub mod world;

use math::*;
use models::Part;
use opening::{Cue, Opening};
use shark::{Leap, Shark, Stance};
use world::{ISLAND, ISLET, Light, Place, Splash, Tones, WATER};

use crate::systems::SYSTEMS;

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

/// An island with its checkered floor.
#[derive(Debug, Clone, Copy)]
pub struct Island {
    pub at: V3,
    pub radius: f32,
    pub tones: Tones,
    /// Whether a waterfall runs down round it, from its own pool.
    pub fall: bool,
}

/// A round piece of water.
#[derive(Debug, Clone)]
pub struct Water {
    pub at: V3,
    pub radius: f32,
    pub colour: V3,
    /// Whether it goes on to the horizon.
    pub open: bool,
    /// The islands in it: their middles and radii. At most [`SHORES`].
    pub shores: Vec<[f32; 4]>,
}

/// The most islands in one water: every System's, and the last Shelf's.
pub const SHORES: usize = SYSTEMS.len() + 1;

/// The shark's shadow on the island under it: `flat` presses its parts onto the ground.
#[derive(Debug, Clone, Copy)]
pub struct Shadow {
    pub island: V3,
    pub radius: f32,
    pub flat: M4,
    pub colour: V3,
}

/// A System's islet that shows close by.
#[derive(Debug, Clone, Copy)]
pub struct Near {
    pub system: usize,
    /// How many Systems it is to the right of the chosen one; to the left when negative.
    pub by: i32,
    /// Its front edge, where its name goes, and a spot over its middle.
    pub front: V3,
    pub middle: V3,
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
    /// Drawn after everything else in the world.
    pub waters: Vec<Water>,
    /// None while the shark is far above the ground.
    pub shadow: Option<Shadow>,
    /// The share of the picture, from the left, that words lie on.
    pub words: f32,
    /// The islets of the chosen System and its neighbours, while the Systems show.
    pub near: Vec<Near>,
    pub list: DrawList,
    /// The first parts of `list` are the shark's, which cast the shadow.
    pub shark: usize,
    /// Back to front.
    pub cards: Vec<Card>,
    /// The covers aren't to be seen yet, only to be made ready.
    pub veiled: bool,
}

impl Frame {
    /// Where the point `p` shows on a design 1920 wide and `height` tall, and how large a length of
    /// 1 is there.
    pub fn spot(&self, p: V3, height: f32) -> [f32; 3] {
        let [x, y, z] = at(&rigid_inverse(&self.camera), p);
        let near = FOCAL / (-z).max(0.05);
        [960.0 + x * near, height / 2.0 - y * near, near]
    }

    /// Where the point of `card` that is `x` of its width from its left edge and `y` of its height from
    /// its top shows, on a design 1920 wide and `height` tall.
    pub fn on_card(&self, card: &Card, x: f32, y: f32, height: f32) -> (f32, f32) {
        let [x, y, _] = self.spot(at(&card.at, [x - 0.5, 0.5 - y, 0.0]), height);
        (x, y)
    }

    /// Where `card` shows: the box round it as left, top, width and height, on a design 1920 wide
    /// and `height` tall.
    pub fn place(&self, card: &Card, height: f32) -> [f32; 4] {
        let corners =
            [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].map(|(x, y)| self.on_card(card, x, y, height));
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
    /// With its first cover on the handheld, at `level`.
    fn new(covers: &[u64], level: f32) -> Row {
        Row {
            chosen: 0,
            slots: (0..covers.len()).map(|k| slot_at(k as f32)).collect(),
            covers: covers.to_vec(),
            level: Spring::new(level, 1.5, 0.8),
        }
    }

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

    /// Turns to the `to`-th cover, which slides in from no further than a few places away.
    fn turn_to(&mut self, to: usize) {
        const FAR: f32 = 8.0;
        let way = to as f32 - self.chosen as f32;
        let skipped = way - way.clamp(-FAR, FAR);
        for slot in &mut self.slots {
            slot.x -= skipped;
        }
        self.choose(to);
    }

    /// At rest on what it is on its way to.
    fn settle(&mut self) {
        self.level.set(self.level.to);
        for slot in &mut self.slots {
            slot.set(slot.to);
        }
    }

    fn step(&mut self, dt: f32) {
        self.level.step(dt);
        for slot in &mut self.slots {
            slot.step(dt);
        }
    }
}

/// What the scene shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    /// The Shelves, each on its island, with the handheld large in the shark's hand.
    Home,
    /// The ring of the Systems' islets, on which the shark strolls.
    Systems,
    /// The chosen System's Games, on its islet.
    Console,
}

/// The shark's way along the ring of islets while the player goes through the Systems faster than it
/// could jump from one to the next: it flies, and the camera with it.
struct Flight {
    /// Where they are on the ring, as a System's number, which goes on past the last one and the first.
    ring: Spring,
    /// To the left (-1) or right (1).
    dir: f32,
    /// How long ago the player went on to another System, in seconds.
    since: f32,
    /// How far off the ring the camera and the shark were when it set off, and how much of that is left.
    camera_off: Place,
    shark_off: Place,
    off: f32,
}

impl Flight {
    /// Its height over the islets.
    const HEIGHT: f32 = 1.15;
    /// How many Systems a second are its full speed.
    const FAST: f32 = 7.0;

    fn step(&mut self, dt: f32) {
        self.ring.step(dt);
        self.since += dt;
        self.off = follow(self.off, 0.0, 7.0, dt);
    }

    /// From 0, on the spot, to 1.
    fn speed(&self) -> f32 {
        smooth(0.12, 1.0, self.ring.v.abs() / Flight::FAST)
    }

    /// Whether the player has stopped, and it is where they stopped.
    fn is_there(&self) -> bool {
        self.since > 0.13 && (self.ring.to - self.ring.x).abs() < 0.3 && self.ring.v.abs() < 2.6
    }
}

/// How far `b` is from `a`.
fn off(a: &Place, b: &Place) -> Place {
    Place {
        at: sub(b.at, a.at),
        yaw: near(a.yaw, b.yaw) - a.yaw,
    }
}

/// `a` and `k` times `off` further.
fn further(a: &Place, off: &Place, k: f32) -> Place {
    Place {
        at: add(a.at, off.at, k),
        yaw: a.yaw + off.yaw * k,
    }
}

/// Where the shark strolls on the islet at `on`.
fn stroll(on: &Place) -> Place {
    Place {
        at: at(&on.matrix(), [0.62, 0.0, 0.5]),
        yaw: on.yaw + 0.08,
    }
}

/// What the picture is about, whatever it looks like.
#[derive(Debug, Clone, PartialEq)]
pub enum Subject {
    /// The Systems, with this one chosen.
    Systems(usize),
    /// The covers of a Shelf, or of `system` where that is none.
    Row {
        shelf: Option<usize>,
        system: usize,
        covers: Vec<u64>,
        chosen: usize,
    },
    /// One cover: a Game by itself, or what the handheld shows beside a list or a grid.
    Cover { cover: u64, at_desk: bool },
}

/// Where the shark sits next to a Game: see [`Scene::show_details`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seat {
    /// On the island of this Shelf.
    Shelf(usize),
    /// On the islet of this System.
    System(usize),
}

pub struct Scene {
    view: View,
    /// The shark sits at the water's edge, with the chosen Game standing next to it.
    seated: bool,
    /// What the handheld shows while a list or a grid lies over the left of the picture; the shark
    /// is then at the right.
    desk: Option<u64>,
    asleep: bool,
    /// How far the Zs of its sleep have come.
    snore: f32,
    /// How far the other covers are out of the way of the Game it sits next to.
    cleared: f32,
    /// How far what grows at the left has made room for a list or a grid.
    hush: f32,
    rows: Vec<Row>,
    shelf: usize,
    /// The chosen System.
    system: usize,
    /// The chosen System's Games, and those that are on their way out of the picture.
    console: Option<Row>,
    leaving: Option<Row>,
    /// Which Systems have no Games: what stands on their islets is pale.
    empty: [bool; SYSTEMS.len()],
    /// How far the thing on an islet has made room for the shark in front of it.
    aside: f32,
    /// The place the camera goes with: x, y, z and which way it faces.
    base: [Spring; 4],
    /// Where the camera is from there: see [`HOME`].
    lens: [Spring; 5],
    /// Where the handheld was, seen from `base`, when it set off to where it is in this view, and
    /// how much of the way it has gone.
    hand_from: M4,
    hand_way: f32,
    /// Where it was in the last picture.
    hand: M4,
    shark: Shark,
    flight: Option<Flight>,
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
    opening: Option<Opening>,
    /// For how many seconds the handheld has been flying at the player.
    thrown: Option<f32>,
}

/// The camera on Home and in a System, from the island's middle: a turn round it, then how far to
/// the right, up and back, and how far it looks down.
const HOME: [f32; 5] = [0.0, 2.22, 2.3, 5.0, -0.105];
/// The camera on the Systems.
const SYSTEMS_LENS: [f32; 5] = [0.0, 0.1, 3.1, 8.9, -0.13];
/// The same while the shark flies: a little further back.
const FLIGHT_LENS: [f32; 5] = [0.0, 0.1, 3.5, 10.0, -0.14];

/// The way round the island to where the shark sits, seen from its middle.
const SEAT: f32 = -0.75;

/// The camera beside a list or a grid.
const DESK: [f32; 5] = [0.0, -2.62, 2.42, 7.0, -0.105];

/// The camera on the shark sitting on an island of this `radius`.
fn seat_lens(radius: f32) -> [f32; 5] {
    [SEAT, 0.25, 0.72, radius + 5.3, 0.165]
}

fn camera(on: &Place, [turn, x, y, z, tilt]: [f32; 5]) -> M4 {
    mm([on.matrix(), turn_y(turn), shift(x, y, z), turn_x(tilt)])
}

/// How many Systems further `to` is than `from` on the short way round the ring; less than 0 to the left.
pub fn way_round(from: usize, to: usize) -> i32 {
    let n = SYSTEMS.len() as i32;
    (to as i32 - from as i32 + n / 2).rem_euclid(n) - n / 2
}

/// How long the handheld takes from one hold to another, in seconds.
const HAND_OVER: f32 = 0.62;
/// How long it waits when the shark goes to sit down.
const SHARK_FIRST: f32 = 0.19;

/// From 0 to 1, a little past it and back.
fn past(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.9 * x * x * x + 1.9 * x * x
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
            .map(|(i, covers)| Row::new(&covers, i.min(1) as f32))
            .collect::<Vec<_>>();
        let evening_now = if evening { 1.0 } else { 0.0 };
        let home = world::island(0);
        let on = |x| Spring::new(x, 0.95, 1.0);
        let [x, y, z] = home.at;
        Scene {
            view: View::Home,
            seated: false,
            desk: None,
            asleep: false,
            snore: 0.0,
            cleared: 0.0,
            hush: 0.0,
            shelf: 0,
            system: 0,
            console: None,
            leaving: None,
            empty: [false; SYSTEMS.len()],
            aside: 1.0,
            base: [on(x), on(y), on(z), on(home.yaw)],
            lens: HOME.map(|x| Spring::new(x, 1.2, 1.0)),
            hand_from: scale(1.0),
            hand_way: 1.0,
            hand: scale(1.0),
            shark: Shark::new(stand(&home), Stance::Show),
            flight: None,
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
            opening: None,
            thrown: None,
            rows,
        }
    }

    pub fn shelf(&self) -> usize {
        self.shelf
    }

    /// The chosen System, in System Order.
    pub fn system(&self) -> usize {
        self.system
    }

    /// The covers in front, unless the Systems show.
    fn front(&mut self) -> Option<&mut Row> {
        match self.view {
            View::Home => self.rows.get_mut(self.shelf),
            View::Systems => None,
            View::Console => self.console.as_mut(),
        }
    }

    /// What the picture is about.
    pub fn subject(&self) -> Subject {
        if let Some(cover) = self.desk {
            return Subject::Cover { cover, at_desk: true };
        }
        let row = match self.view {
            View::Systems => return Subject::Systems(self.system),
            View::Home => self.rows.get(self.shelf),
            View::Console => self.console.as_ref(),
        };
        let chosen = row.map_or(0, |row| row.chosen);
        let covers = row.map_or_else(Vec::new, |row| row.covers.clone());
        match covers.get(chosen) {
            Some(&cover) if self.seated => Subject::Cover {
                cover,
                at_desk: false,
            },
            _ => Subject::Row {
                shelf: (self.view == View::Home).then_some(self.shelf),
                system: self.system,
                covers,
                chosen,
            },
        }
    }

    /// Whether the `system`-th System has no Games.
    pub fn is_empty(&self, system: usize) -> bool {
        self.empty[system]
    }

    /// The number of the chosen Game on the Shelf.
    pub fn chosen(&self) -> usize {
        self.rows.get(self.shelf).map_or(0, |r| r.chosen)
    }

    /// Whether the shark is on its way somewhere.
    pub fn is_moving(&self) -> bool {
        self.shark.is_jumping()
    }

    /// Says which Systems have no Games, in System Order.
    pub fn set_empty(&mut self, empty: [bool; SYSTEMS.len()]) {
        self.empty = empty;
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

    /// The covers don't go on in the direction of `by`: the covers and the shark jolt.
    pub fn bump(&mut self, by: i32) {
        let dir = by.signum() as f32;
        if let Some(row) = self.front() {
            for slot in &mut row.slots {
                slot.v -= dir * 2.0;
            }
        }
        self.shark.bump(dir);
    }

    /// Chooses the `to`-th of the covers in front.
    fn turn_to(&mut self, to: usize) {
        let Some(row) = self.front() else {
            return;
        };
        let dir = if to < row.chosen { -1.0 } else { 1.0 };
        row.turn_to(to);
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
        let dir = if to < self.shelf { -1.0 } else { 1.0 };
        self.shelf = to;
        self.set_levels();
        self.aim();
        self.shark.change_shelf();
        let leap = Leap {
            dur: 0.64,
            height: 0.8,
            dir,
            ride: Some((self.base(), self.aimed())),
            bend: [0.0; 3],
            flip: false,
            pocket: true,
        };
        self.leap(leap);
    }

    /// The shark jumps to where it stands from now on.
    fn leap(&mut self, leap: Leap) {
        if self.flight.take().is_some() {
            self.aim();
        }
        if self.is_opening() {
            // The player hasn't seen it anywhere else yet: the opening goes on there.
            for s in self
                .base
                .iter_mut()
                .chain(self.rows.iter_mut().map(|row| &mut row.level))
            {
                s.set(s.to);
            }
            return;
        }
        self.shark.jump(self.standing(), leap, self.still);
    }

    /// The shark throws the handheld at the player, until its screen fills the picture.
    pub fn throw(&mut self) {
        if !self.still {
            self.thrown = Some(0.0);
        }
    }

    /// The handheld comes back from where it was thrown.
    pub fn catch(&mut self) {
        if self.thrown.take().is_some() {
            self.hand_over();
            self.shark.catch();
        }
    }

    /// Plays the opening, which ends on what the scene shows. Reduced motion has none.
    pub fn open(&mut self) {
        if self.still {
            return;
        }
        self.opening = Some(Opening::default());
        self.aim();
        for s in &mut self.lens {
            s.set(s.to);
        }
        for grown in &mut self.grown {
            grown.set(0.0);
        }
        self.shark.set_empty_handed(true);
        self.shark.take_stance(Stance::Show, false);
    }

    /// Plays the opening from `seconds` into it.
    pub fn open_at(&mut self, seconds: f32) {
        const STEP: f32 = 1.0 / 60.0;
        self.open();
        for _ in 0..(seconds / STEP).round() as u32 {
            self.step(STEP);
        }
    }

    /// Whether the opening still hides what the scene shows.
    pub fn is_opening(&self) -> bool {
        self.opened().is_some()
    }

    /// How far the opening is, in seconds, while it hides what the scene shows.
    pub fn opened(&self) -> Option<f32> {
        self.opening.filter(|o| o.hides_home()).map(|o| o.time())
    }

    /// Ends the opening at once.
    pub fn skip_opening(&mut self) {
        if let Some(opening) = self.opening.as_mut().filter(|o| o.hides_home()) {
            opening.skip().for_each(|cue| self.follow(cue));
        }
    }

    /// How much of the opening's credit shows, from 0 to 1, and for how many seconds it has.
    pub fn credit(&self) -> (f32, f32) {
        self.opening.map_or((0.0, 0.0), |o| o.credit())
    }

    /// Does what happens in the opening.
    fn follow(&mut self, cue: Cue) {
        match cue {
            Cue::Land => {
                let standing = self.standing();
                self.shark.set_down(standing);
                self.shark.touch_down(&mut self.splash);
            }
            Cue::Greet => self.shark.greet(),
            Cue::Wave => self.shark.wave(),
            Cue::Turn => self.aim(),
            Cue::Show => self.come_home(),
            Cue::Hop => {
                self.shark.take_stance(self.stance(), false);
                if !self.shark.is_jumping() {
                    let leap = Leap {
                        dur: 0.4,
                        height: 0.5,
                        dir: 0.0,
                        ride: None,
                        bend: [0.0; 3],
                        flip: false,
                        pocket: false,
                    };
                    self.leap(leap);
                }
            }
        }
    }

    /// At the end of the opening the handheld grows out of the shark's hand, and the covers beside it
    /// come in from both sides.
    fn come_home(&mut self) {
        const OUTSIDE: f32 = 6.0;
        self.hand = mul(&self.shark.in_hand(), &scale(0.02));
        self.hand_over();
        self.shark.set_empty_handed(false);
        if let Some(row) = self.front() {
            let chosen = row.chosen;
            for (k, slot) in row.slots.iter_mut().enumerate() {
                match k.cmp(&chosen) {
                    std::cmp::Ordering::Less => slot.x -= OUTSIDE,
                    std::cmp::Ordering::Equal => {}
                    std::cmp::Ordering::Greater => slot.x += OUTSIDE,
                }
            }
        }
    }

    /// The place the camera goes with, now.
    fn base(&self) -> Place {
        let [x, y, z, yaw] = self.base.map(|s| s.x);
        Place { at: [x, y, z], yaw }
    }

    /// The place it is on its way to.
    fn aimed(&self) -> Place {
        let [x, y, z, yaw] = self.base.map(|s| s.to);
        Place { at: [x, y, z], yaw }
    }

    /// The island or islet the shark is on, or on its way to.
    fn place(&self) -> Place {
        match self.view {
            View::Home => world::island(self.shelf),
            View::Systems | View::Console => world::islet(self.system, self.rows.len()),
        }
    }

    /// How large it is.
    fn radius(&self) -> f32 {
        match self.view {
            View::Home => ISLAND,
            View::Systems | View::Console => ISLET,
        }
    }

    /// Where the shark stands or sits there.
    fn standing(&self) -> Place {
        if self.desk.is_some() {
            return stand(&self.place());
        }
        if self.seated {
            let on = self.place();
            let edge = mul(&on.matrix(), &turn_y(SEAT));
            return Place {
                at: at(&edge, [-2.95, -0.5, self.radius() - 0.42]),
                yaw: on.yaw + SEAT + 0.42,
            };
        }
        match self.view {
            View::Home | View::Console => stand(&self.place()),
            View::Systems => stroll(&self.place()),
        }
    }

    /// Sends the camera to the place of the view.
    fn aim(&mut self) {
        let Place { at: [x, y, z], yaw } = self.place();
        let yaw = near(self.base[3].x, yaw);
        for (s, to) in self.base.iter_mut().zip([x, y, z, yaw]) {
            s.to = to;
        }
        let lens = match self.view {
            _ if self.opening.is_some_and(|o| o.has_camera()) => opening::LENS,
            _ if self.desk.is_some() => DESK,
            _ if self.seated => seat_lens(self.radius()),
            View::Home | View::Console => HOME,
            View::Systems if self.flight.is_some() => FLIGHT_LENS,
            View::Systems => SYSTEMS_LENS,
        };
        for (s, to) in self.lens.iter_mut().zip(lens) {
            s.to = to;
        }
    }

    /// Turns the picture so that a list or a grid has room at the left, on the island where the shark
    /// is, with `cover` on the handheld.
    pub fn show_desk(&mut self, cover: u64) {
        let shown = self.desk.replace(cover);
        if shown.is_none() {
            self.aim();
            self.hand_over();
            if self.is_opening() {
                // It faces the player until the opening ends.
                return;
            }
            self.shark.take_stance(Stance::Desk, false);
            self.step_aside();
        } else if shown != Some(cover) {
            self.shark.nudge(1.0);
        }
    }

    /// The handheld shows something else about what is chosen at the desk.
    pub fn nudge(&mut self) {
        self.shark.nudge(1.0);
    }

    /// Where the shark is: on a Shelf's island or a System's.
    pub fn seat(&self) -> Seat {
        match self.view {
            View::Home => Seat::Shelf(self.shelf),
            View::Systems | View::Console => Seat::System(self.system),
        }
    }

    /// Has the shark at the desk look at what is chosen there, at (`x`, `y`) of the picture: 0 to 1
    /// from the left and the top.
    pub fn watch(&mut self, x: f32, y: f32) {
        if self.desk.is_some() && !self.is_opening() {
            self.shark.watch(x, y);
        }
    }

    /// The shark sleeps while a Game waits.
    pub fn sleep(&mut self, asleep: bool) {
        self.asleep = asleep;
        self.shark.sleep(asleep);
    }

    /// The handheld sets off from where it is, seen from the place the camera goes with.
    fn hand_over(&mut self) {
        self.hand_from = mul(&rigid_inverse(&self.base().matrix()), &self.hand);
        self.hand_way = 0.0;
    }

    /// A small jump to where the shark stands now, if it isn't there.
    fn step_aside(&mut self) {
        let (to, me) = (self.standing(), self.shark.at());
        if len(sub(to.at, me.at)) < 0.05 && !self.shark.is_jumping() {
            return;
        }
        let leap = Leap {
            dur: 0.6,
            height: 0.7,
            dir: 0.0,
            ride: None,
            bend: [0.0; 3],
            flip: false,
            pocket: false,
        };
        self.leap(leap);
    }

    /// Goes to another view: between Home and the Systems with a somersault, the camera along with
    /// the shark; on a System's islet with a hop; to and from the seat with a leap past the handheld.
    fn go(&mut self, view: View, seated: bool) {
        let from = std::mem::replace(&mut self.view, view);
        let was_seated = std::mem::replace(&mut self.seated, seated);
        let was_at_desk = self.desk.take().is_some();
        self.set_levels();
        self.aim();
        self.hand_over();
        let first = view == View::Console && !seated && !was_seated;
        self.shark.take_stance(self.stance(), first);
        let far = (from == View::Home) != (view == View::Home);
        let leap = if far {
            let out = view != View::Home;
            Leap {
                dur: 0.92,
                height: if out { 1.9 } else { 1.1 },
                dir: if out { -1.0 } else { 1.0 },
                ride: Some((self.base(), self.aimed())),
                bend: [0.0; 3],
                flip: true,
                pocket: false,
            }
        } else if was_at_desk {
            self.step_aside();
            return self.put_console_away();
        } else if seated || was_seated {
            let bend = if seated {
                // The shark goes first, in front of the handheld, or it would go through it.
                self.hand_way = -SHARK_FIRST / HAND_OVER;
                at(&turn_y(self.place().yaw + SEAT), [0.0, 0.0, 1.2])
            } else {
                [0.0; 3]
            };
            Leap {
                dur: 0.66,
                height: 0.9,
                dir: if seated { -1.0 } else { 1.0 },
                ride: None,
                bend,
                flip: false,
                pocket: false,
            }
        } else {
            Leap {
                dur: 0.66,
                height: 1.0,
                dir: 0.0,
                ride: None,
                bend: [0.0; 3],
                flip: false,
                pocket: false,
            }
        };
        self.leap(leap);
        self.put_console_away();
    }

    /// Away from its System, the row of its Games leaves.
    fn put_console_away(&mut self) {
        if self.view != View::Console
            && let Some(mut row) = self.console.take()
        {
            row.level.to = 1.0;
            self.leaving = Some(row);
        }
    }

    /// Whether the picture has room for one cover only: the one on the handheld.
    fn is_alone(&self) -> bool {
        self.seated || self.desk.is_some()
    }

    /// Whether the ring of the Systems is what shows.
    fn is_on_the_map(&self) -> bool {
        self.view == View::Systems && self.desk.is_none()
    }

    fn stance(&self) -> Stance {
        match self.view {
            _ if self.desk.is_some() => Stance::Desk,
            _ if self.seated => Stance::Sit,
            View::Home | View::Console => Stance::Show,
            View::Systems => Stance::Stroll,
        }
    }

    /// Heads every Shelf's covers for their level: in view, above or below. Away from Home all of
    /// them are below.
    fn set_levels(&mut self) {
        for (i, row) in self.rows.iter_mut().enumerate() {
            row.level.to = match self.view {
                View::Home => (i as f32 - self.shelf as f32).clamp(-1.0, 1.0),
                View::Systems | View::Console => 1.0,
            };
        }
    }

    /// Shows the ring of the Systems with the `system`-th chosen. The shark goes there from
    /// wherever it is, the short way round the ring.
    pub fn show_systems(&mut self, system: usize) {
        let system = system % SYSTEMS.len();
        if self.view != View::Systems || self.desk.is_some() {
            self.system = system;
            self.go(View::Systems, false);
        } else if system != self.system {
            let n = SYSTEMS.len();
            let right = (system + n - self.system) % n <= n / 2;
            let way = way_round(self.system, system);
            let from = std::mem::replace(&mut self.system, system);
            if self.flies(from, way) {
                return self.fly(from, way);
            }
            self.aim();
            let leap = Leap {
                dur: 0.56,
                height: 1.5,
                dir: if right { 1.0 } else { -1.0 },
                ride: None,
                bend: [0.0; 3],
                flip: false,
                pocket: false,
            };
            self.leap(leap);
        }
    }

    /// Whether the shark flies `way` Systems further from the `from`-th: when it is still on its way
    /// there, or has far to go.
    fn flies(&self, from: usize, way: i32) -> bool {
        const NEARBY: f32 = 7.0;
        if self.still || self.is_opening() {
            return false;
        }
        let from = world::islet(from, self.rows.len());
        let is_there = len(sub(self.base().at, from.at)) < NEARBY;
        self.flight.is_some() || is_there && (self.shark.is_jumping() || way.abs() > 2)
    }

    /// Flies on, `way` Systems further than the `from`-th.
    fn fly(&mut self, from: usize, way: i32) {
        let start = world::islet(from, self.rows.len());
        let (camera, shark) = (self.base(), self.shark.at());
        let flight = self.flight.get_or_insert_with(|| Flight {
            ring: Spring::new(from as f32, 1.7, 1.0),
            dir: 1.0,
            since: 0.0,
            camera_off: off(&start, &camera),
            shark_off: off(&stroll(&start), &shark),
            off: 1.0,
        });
        flight.ring.to += way as f32;
        flight.dir = way.signum() as f32;
        flight.since = 0.0;
        self.aim();
    }

    /// Moves the shark and the camera along the ring.
    fn step_flight(&mut self, dt: f32) {
        let Some(flight) = &mut self.flight else { return };
        flight.step(dt);
        let on = world::on_ring(flight.ring.x, self.rows.len());
        let camera = further(&on, &flight.camera_off, flight.off);
        let [x, y, z] = camera.at;
        for (s, now) in self.base.iter_mut().zip([x, y, z, camera.yaw]) {
            // It goes on like that where the flight ends.
            s.v = if dt > 0.0 { (now - s.x) / dt } else { s.v };
            s.x = now;
        }
        let mut shark = further(&stroll(&on), &flight.shark_off, flight.off);
        let bob = (self.time * 6.5).sin() * 0.05;
        shark.at[1] += (Flight::HEIGHT + bob) * (1.0 - flight.off);
        self.shark.fly(shark, flight.dir, flight.speed(), dt);
        if flight.is_there() {
            let dir = flight.dir;
            self.flight = None;
            self.aim();
            self.shark.alight(self.standing(), dir);
        }
    }

    /// Shows the Games of the `system`-th System, as `covers`, with the `chosen`-th on the handheld.
    /// Like [`Scene::show`], it moves to whatever changed.
    pub fn show_console(&mut self, system: usize, covers: &[u64], chosen: usize) {
        if self.view != View::Console || system != self.system || self.seated || self.desk.is_some() {
            self.system = system % SYSTEMS.len();
            self.go(View::Console, false);
        }
        match &mut self.console {
            None => {
                let mut row = Row::new(covers, 1.0);
                row.level.to = 0.0;
                row.put(covers, chosen);
                row.slots.iter_mut().for_each(|s| s.set(s.to));
                self.console = Some(row);
            }
            Some(row) if row.covers != covers => row.put(covers, chosen),
            Some(row) if row.chosen != chosen => self.turn_to(chosen),
            Some(_) => {}
        }
    }

    /// Shows the Game with this `cover` by itself: the shark sits at the water's edge, and the
    /// handheld stands next to it. On `seat`'s island it goes there from wherever it is.
    pub fn show_details(&mut self, seat: Seat, cover: u64) {
        let (view, there) = match seat {
            Seat::Shelf(shelf) => {
                let shelf = shelf.min(self.rows.len().saturating_sub(1));
                let there = self.view == View::Home && self.shelf == shelf;
                (self.shelf, self.pocketed_shelf) = (shelf, shelf);
                (View::Home, there)
            }
            Seat::System(system) => {
                let system = system % SYSTEMS.len();
                let there = self.view == View::Console && self.system == system;
                self.system = system;
                (View::Console, there)
            }
        };
        if !there {
            self.console = None;
        }
        if !there || !self.seated || self.desk.is_some() {
            self.go(view, true);
        }
        let row = match view {
            View::Home => self.rows.get_mut(self.shelf),
            _ => Some(self.console.get_or_insert_with(|| {
                let mut row = Row::new(&[cover], 1.0);
                row.level.to = 0.0;
                row
            })),
        };
        let Some(row) = row else { return };
        match row.covers.iter().position(|&c| c == cover) {
            Some(i) if i != row.chosen => row.turn_to(i),
            Some(_) => {}
            // It isn't on the Shelf any more, or the Shelves aren't known yet.
            None => row.put(&[cover], 0),
        }
    }

    /// Shows `shelves` with the `shelf`-th in front and the `chosen`-th cover of each on the
    /// handheld. Whatever changed since the last time moves there: the shark jumps to another
    /// Shelf and shows another Game, and covers that are still there keep their place until they
    /// glide to the new one. From the Systems the shark comes back to Home. A different number of Shelves is another world, shown at rest.
    pub fn show(&mut self, shelves: &[Vec<u64>], shelf: usize, chosen: &[usize]) {
        if shelves.len() != self.rows.len() {
            let (time, empty, opened) = (self.time, self.empty, self.opened());
            *self = Scene::new(shelves.to_vec(), self.is_evening, self.still);
            (self.time, self.empty) = (time, empty);
            self.settle(shelf, chosen);
            if let Some(seconds) = opened {
                self.open_at(seconds);
            }
            return;
        }
        let shelf = shelf.min(self.rows.len().saturating_sub(1));
        if self.view != View::Home || self.seated || self.desk.is_some() {
            self.shelf = shelf;
            self.pocketed_shelf = shelf;
            self.go(View::Home, false);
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
        if shelf != self.shelf {
            self.jump_to(shelf);
        }
    }

    /// Puts the `shelf`-th Shelf in front and the `chosen`-th cover of each on the handheld, all at
    /// rest.
    pub fn settle(&mut self, shelf: usize, chosen: &[usize]) {
        self.shelf = shelf.min(self.rows.len().saturating_sub(1));
        self.pocketed_shelf = self.shelf;
        (self.view, self.seated, self.desk) = (View::Home, false, None);
        for (row, &chosen) in self.rows.iter_mut().zip(chosen) {
            row.choose(chosen);
        }
        self.rest();
    }

    /// Puts everything at rest where it is on its way to.
    pub fn rest(&mut self) {
        self.flight = None;
        self.set_levels();
        self.aim();
        self.shark = Shark::new(self.standing(), self.stance());
        self.shark.sleep(self.asleep);
        self.snore = if self.asleep { 1.0 } else { 0.0 };
        for s in self.base.iter_mut().chain(&mut self.lens) {
            s.set(s.to);
        }
        self.leaving = None;
        for row in self.rows.iter_mut().chain(&mut self.console) {
            row.settle();
        }
        for (i, grown) in self.grown.iter_mut().enumerate() {
            let lives = self.view == View::Home && i == self.shelf;
            grown.set(if lives { 1.0 } else { 0.0 });
        }
        self.aside = if self.is_on_the_map() { 0.0 } else { 1.0 };
        self.cleared = if self.is_alone() { 1.0 } else { 0.0 };
        self.hush = if self.desk.is_some() { 1.0 } else { 0.0 };
        self.hand_way = 1.0;
        self.tones = self.wanted_tones();
    }

    /// The colours of the place of the view.
    fn wanted_tones(&self) -> Tones {
        match self.view {
            View::Home => world::tones(self.shelf, self.evening),
            View::Systems | View::Console => world::islet_tones(self.system, self.evening),
        }
    }

    /// Moves on by `dt` seconds and returns what there is to see.
    pub fn step(&mut self, dt: f32) -> Frame {
        // Reduced motion: everything arrives at once, and nothing moves by itself.
        let dt = if self.still { f32::INFINITY } else { dt };
        self.dt = dt;
        self.time = if self.still { 0.0 } else { self.time + dt };
        self.step_flight(dt);
        // On a jump with the camera, the camera is exactly where the shark's way is; else it follows.
        if self.flight.is_some() {
            // It is where the shark is already.
        } else if let Some(on) = self.shark.ride(dt) {
            let [x, y, z] = on.at;
            for (s, now) in self.base.iter_mut().zip([x, y, z, on.yaw]) {
                s.x = now;
                s.v = 0.0;
            }
        } else {
            for s in &mut self.base {
                s.step(dt);
            }
        }
        for s in &mut self.lens {
            s.step(dt);
        }
        if let Some(opening) = &mut self.opening {
            let cues = opening.step(dt);
            cues.for_each(|cue| self.follow(cue));
            self.opening.take_if(|o| o.is_over());
        }
        if let Some(thrown) = &mut self.thrown {
            *thrown += dt;
            self.shark.throw(*thrown);
        }
        let mut standing = self.standing();
        if let Some(opening) = self.opening {
            if opening.has_shark() {
                standing.at[1] += opening.height();
                standing.yaw = self.place().yaw;
            }
            if !opening.has_landed() {
                self.shark.fall(opening.fallen());
            }
        }
        self.shark.step(dt, standing, &mut self.splash);
        self.splash.step(dt);
        let has_landed = self.opening.is_none_or(|o| o.has_landed());
        let rows = self.rows.iter_mut().chain(&mut self.console);
        for row in rows.chain(&mut self.leaving) {
            row.step(dt);
        }
        self.leaving.take_if(|row| row.level.x > OUT_OF_VIEW);
        for (i, grown) in self.grown.iter_mut().enumerate() {
            let lives = self.view == View::Home && i == self.shelf && has_landed;
            grown.to = if lives { 1.0 } else { 0.0 };
            grown.step(dt);
        }
        let aside = if self.is_on_the_map() { 0.0 } else { 1.0 };
        self.aside = follow(self.aside, aside, 6.0, dt);
        self.cleared = follow(self.cleared, if self.is_alone() { 1.0 } else { 0.0 }, 9.0, dt);
        let hush = if self.desk.is_some() { 1.0 } else { 0.0 };
        self.hush = follow(self.hush, hush, 7.0, dt);
        self.snore = follow(self.snore, if self.asleep { 1.0 } else { 0.0 }, 4.0, dt);
        self.hand_way = (self.hand_way + dt / HAND_OVER).min(1.0);
        let evening = if self.is_evening { 1.0 } else { 0.0 };
        self.evening = follow(self.evening, evening, 3.0, dt);
        let wanted = self.wanted_tones();
        for (now, to) in self.tones.iter_mut().flatten().zip(wanted.iter().flatten()) {
            *now = follow(*now, *to, 3.2, dt);
        }
        self.frame()
    }

    /// Where the handheld is, on its way from the hold of the view before.
    fn hand(&self, base: &Place, hold: &M4) -> M4 {
        let to = match self.stance() {
            Stance::Show => held(hold),
            Stance::Desk => mm([
                camera(base, DESK),
                on_design(1660.0, 470.0, 4.0 * FURTHER),
                turn_y(-0.5),
                turn_x(-0.03),
                turn_z(0.07),
                scale(FURTHER),
                shift(0.0, -0.69, 0.0),
            ]),
            Stance::Stroll => self.shark.in_hand(),
            Stance::Sit => mm([
                self.place().matrix(),
                turn_y(SEAT),
                shift(-1.02, 0.13, self.radius() - 2.05),
                turn_y(0.14),
                turn_x(-0.12),
                scale(2.5),
            ]),
        };
        if self.hand_way >= 1.0 {
            return to;
        }
        let from = mul(&base.matrix(), &self.hand_from);
        mix_m(&from, &to, past(self.hand_way))
    }

    fn frame(&mut self) -> Frame {
        let t = self.time;
        let base = self.base();
        let lens = self.lens.map(|s| s.x);
        let camera_now = camera(&base, lens);
        // The large handheld and the covers hang where they are on Home, whatever the camera does.
        let hold = camera(&base, HOME);
        self.hand = self.hand(&base, &hold);
        if let Some(t) = self.thrown {
            self.hand = thrown(t, &camera_now, &self.hand);
        }
        let mut list = DrawList::default();
        let drawn = self.shark.draw(&mut list, self.hand, t, self.dt, self.still);
        self.splash.draw(&mut list);
        for (i, grown) in self.grown.iter().enumerate() {
            if grown.x > 0.02 {
                let last = i + 1 == self.rows.len();
                world::draw_island_life(&mut list, i, last, grown.x, self.hush, t);
            }
        }
        self.draw_snore(&mut list, t);
        if let Some(opening) = &self.opening {
            opening.draw_name(&mut list, &camera_now);
        }
        world::draw_fliers(&mut list, base.at, self.tones[1], t, self.cleared);
        // The Systems are behind the player's back on Home.
        let ring = self.view != View::Home || self.shark.ride(0.0).is_some();
        if ring {
            self.draw_relics(&mut list, t);
            world::draw_ring_life(&mut list, self.rows.len(), t);
        }
        let sun = at(&turn_y(base.yaw + lens[0]), unit([-0.5, 0.78, 0.5]));
        Frame {
            camera: camera_now,
            sun,
            tones: self.tones,
            light: world::light(&self.tones, self.evening),
            evening: self.evening,
            time: t,
            islands: self.islands(&base, ring),
            waters: self.waters(&base, ring),
            shadow: self.shadow(sun),
            words: match self.view {
                _ if self.desk.is_some() => 0.66,
                _ if self.seated => 0.0,
                View::Systems => 0.4,
                View::Home | View::Console => 0.185,
            },
            near: self.near(),
            // The handheld that stands next to it has a shadow too.
            shark: drawn.parts + if self.stance() == Stance::Sit { 2 } else { 0 },
            cards: self.cards(&camera_now, &hold, &drawn.handheld),
            veiled: self.is_opening(),
            list,
        }
    }

    /// The place of the `i`-th System's islet, which gives way a little when the shark lands.
    fn islet(&self, i: usize) -> Place {
        let mut place = world::islet(i, self.rows.len());
        if i == self.system {
            place.at[1] += self.shark.dip();
        }
        place.at[1] -= self.sunk(i) * 2.8;
        place
    }

    /// How far the `i`-th System's islet has gone under water, from 0 to 1: the one that would hide the
    /// shark's legs while it sits.
    fn sunk(&self, i: usize) -> f32 {
        let left = (self.system + SYSTEMS.len() - 1) % SYSTEMS.len();
        if i == left && self.view == View::Console {
            self.cleared
        } else {
            0.0
        }
    }

    /// Draws the Zs that rise from the sleeping shark.
    fn draw_snore(&self, list: &mut DrawList, t: f32) {
        if self.snore < 0.5 {
            return;
        }
        let me = self.shark.at().matrix();
        for i in 0..3 {
            let k = if self.still {
                0.3 + i as f32 * 0.25
            } else {
                (t * 0.28 + i as f32 / 3.0).fract()
            };
            let z = mm([
                me,
                shift(-0.15 - k * 0.55 + (k * 9.0).sin() * 0.08, 1.7 + k * 1.5, 0.5),
                turn_z(0.2 - k * 0.3),
                scale(0.17 * (k * 3.1).sin() + 0.04),
            ]);
            list.draw(Part::Zed, z, 0.8);
        }
    }

    /// Draws what stands on the islets: behind the shark, or further aside where it holds up the
    /// System's Games.
    fn draw_relics(&self, list: &mut DrawList, t: f32) {
        let k = self.aside;
        for (i, empty) in self.empty.into_iter().enumerate() {
            // It would be in the handheld's way.
            if self.is_alone() && i == self.system {
                continue;
            }
            let chosen = i == self.system && self.is_on_the_map();
            let hop = if chosen {
                (t * 2.6).sin().max(0.0) * 0.05
            } else {
                0.0
            };
            let on = self.islet(i);
            let relic = mm([
                shift(0.0, hop, 0.0),
                on.matrix(),
                turn_y(0.12),
                shift(-0.72 - k * 0.5, 0.0, -0.35 - k * 0.55),
                scale(1.18 - k * 0.12),
            ]);
            let [r, g, b] = self.tones[2];
            let pale = if empty { [r, g, b, 0.5] } else { NO_TINT };
            list.draw_tinted(Part::Relic(i), relic, 0.0, pale);
        }
    }

    fn islands(&self, base: &Place, ring: bool) -> Vec<Island> {
        let sunk = self.opening.map_or(0.0, |o| o.sunk());
        let shelves = self.terraces(base).map(|(i, at)| Island {
            at: add(at, [0.0, -sunk, 0.0], 1.0),
            radius: ISLAND,
            tones: if self.view == View::Home && i == self.shelf {
                self.tones
            } else {
                world::tones(i, self.evening)
            },
            // The last one lies in the open sea.
            fall: i + 1 < self.rows.len(),
        });
        let islets = (0..SYSTEMS.len()).filter(|_| ring).map(|i| Island {
            at: self.islet(i).at,
            radius: ISLET,
            tones: world::islet_tones(i, self.evening),
            fall: false,
        });
        shelves.chain(islets).collect()
    }

    /// The Shelves' islands that are in sight of `base`.
    fn terraces(&self, base: &Place) -> impl Iterator<Item = (usize, V3)> {
        let y = base.at[1];
        (0..self.rows.len())
            .map(|i| (i, world::island(i).at))
            .filter(move |(_, at)| (at[1] - y).abs() <= 9.0)
    }

    fn waters(&self, base: &Place, ring: bool) -> Vec<Water> {
        let last = self.rows.len().saturating_sub(1);
        let shore = |[x, y, z]: V3, r: f32| [x, y, z, r];
        let sea = |i: usize| {
            if i == self.shelf || (i == last && self.view != View::Home) {
                self.tones[5]
            } else {
                world::tones(i, self.evening)[5]
            }
        };
        let mut waters: Vec<Water> = self
            .terraces(base)
            .filter(|&(i, _)| i < last)
            .map(|(i, at)| Water {
                at: add(at, [0.0, -WATER, 0.0], 1.0),
                radius: POOL,
                colour: sea(i),
                open: false,
                shores: vec![shore(at, ISLAND)],
            })
            .collect();
        let end = world::island(last).at;
        if ring || (end[1] - base.at[1]).abs() <= 9.0 {
            let mut shores = vec![shore(end, ISLAND)];
            if ring {
                shores.extend(
                    (0..SYSTEMS.len()).map(|i| shore(self.islet(i).at, ISLET * (1.0 - self.sunk(i)))),
                );
            }
            waters.push(Water {
                at: add(world::ring(self.rows.len()), [20.0, 0.0, -6.0], 1.0),
                radius: 110.0,
                colour: sea(last),
                open: true,
                shores,
            });
        }
        waters
    }

    fn shadow(&self, sun: V3) -> Option<Shadow> {
        let mut island = self.place().at;
        island[1] += self.shark.dip();
        let colour = match self.view {
            View::Home => self.tones[4],
            View::Systems | View::Console => world::islet_tones(self.system, self.evening)[4],
        };
        // There is no ground for it while the island comes up.
        let has_ground = self.opening.is_none_or(|o| o.sunk() == 0.0);
        (has_ground && self.shark.at().at[1] - island[1] < 6.0).then(|| Shadow {
            island,
            radius: self.radius(),
            flat: flatten(island[1], sun),
            colour,
        })
    }

    /// The islets close by, once the shark is among them.
    fn near(&self) -> Vec<Near> {
        if !self.is_on_the_map() || self.shark.is_riding() || self.flight.is_some() {
            return Vec::new();
        }
        let n = SYSTEMS.len() as i32;
        (-2..=2)
            .map(|by| {
                let system = (self.system as i32 + by).rem_euclid(n) as usize;
                let on = self.islet(system).matrix();
                Near {
                    system,
                    by,
                    front: at(&on, [0.0, 0.0, ISLET]),
                    middle: at(&on, [0.0, 0.6, 0.0]),
                }
            })
            .collect()
    }

    fn cards(&self, camera: &M4, hold: &M4, handheld: &M4) -> Vec<Card> {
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
        let shelves = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| (row, self.view == View::Home && i == on_screen));
        let console = self.console.iter().map(|row| (row, true));
        let leaving = self.leaving.iter().map(|row| (row, false));
        let mut cards = Vec::new();
        for (row, is_on_screen) in shelves.chain(console).chain(leaving) {
            let level = row.level.x;
            if level.abs() > OUT_OF_VIEW {
                continue;
            }
            for (k, (slot, &cover)) in row.slots.iter().zip(&row.covers).enumerate() {
                let slot = slot.x;
                if !(-3.4..=5.0).contains(&slot) {
                    continue;
                }
                let along_with_it = pocketed > 0.0 && k == row.chosen;
                if along_with_it && (pocketed > 0.4 || !is_on_screen) {
                    continue;
                }
                let beside = slot.abs().min(1.0);
                let is_shown = is_on_screen && k == row.chosen;
                if self.is_alone() && k != row.chosen && self.cleared > 0.9 || self.desk.is_some() && is_shown
                {
                    continue;
                }
                let bob = if self.still {
                    0.0
                } else {
                    (self.time * 1.5 + k as f32 * 1.3).sin() * 6.0
                };
                let mut at = cover_at(slot, bob, hold, &screen);
                if !along_with_it {
                    // Along the handheld's own screen, or it would cut through it.
                    let lift = level * -5.2 * (0.55 + 0.45 * smooth(0.0, 1.0, level.abs()))
                        + beside * self.cleared * 7.0;
                    let n = (1.0 - beside).powi(2);
                    let way = [up[0] * n, lerp(1.0, up[1], n), up[2] * n];
                    at = mul(&shift_to(way.map(|v| v * lift)), &at);
                }
                let border = 0.022 * (slot.abs() * 3.0).min(1.0);
                cards.push((depth(camera, origin(&at)), Card { cover, at, border }));
            }
        }
        if let Some(cover) = self.desk {
            let at = cover_at(0.0, 0.0, hold, &screen);
            let border = 0.0;
            cards.push((depth(camera, origin(&at)), Card { cover, at, border }));
        }
        cards.retain(|(z, _)| *z > 0.2);
        cards.sort_by(|a, b| b.0.total_cmp(&a.0));
        cards.into_iter().map(|(_, card)| card).collect()
    }
}

/// Where the handheld from `hand` is, `t` seconds after it was thrown: it turns over once on its way,
/// until its screen is right in front of the `camera`, a little wider than the picture.
fn thrown(t: f32, camera: &M4, hand: &M4) -> M4 {
    const FROM: f32 = 0.12;
    const THERE: f32 = 0.92;
    /// The middle of its screen, and how wide that is.
    const SCREEN: V3 = [0.0, 0.72, 0.1];
    const SCREEN_W: f32 = 0.8;
    let k = smooth(FROM, THERE, t);
    if k == 0.0 {
        return *hand;
    }
    let [x, y, z] = SCREEN;
    let there = mm([
        *camera,
        shift(0.0, 0.0, -1.0),
        scale(1920.0 / FOCAL / SCREEN_W * 1.03),
        shift(-x, -y, -z),
    ]);
    // It gets faster as it comes nearer.
    let way = k * k * (0.4 + 0.6 * k);
    let up = (k * std::f32::consts::PI).sin() * 0.9;
    mm([
        shift(0.0, up, 0.0),
        mix_m(hand, &there, way),
        shift(0.0, y, 0.0),
        turn_x(-std::f32::consts::TAU * smooth(0.0, 0.86, k)),
        shift(0.0, -y, 0.0),
    ])
}

/// How far `p` is in front of the camera.
fn depth(camera: &M4, p: V3) -> f32 {
    -at(&rigid_inverse(camera), p)[2]
}

/// Presses things onto the ground of an island whose floor is at `y`, away from the `sun`.
fn flatten(y: f32, sun: V3) -> M4 {
    let (kx, kz) = (-sun[0] / sun[1], -sun[2] / sun[1]);
    let ground = y + 0.012;
    [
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
    ]
}

/// Where the shark stands with the handheld held up.
fn stand(on: &Place) -> Place {
    Place {
        yaw: on.yaw + 0.3,
        ..*on
    }
}

/// The radius of the pool round an island.
pub const POOL: f32 = 7.4;

/// Covers at this level or further can't be seen.
const OUT_OF_VIEW: f32 = 0.97;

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
        assert_eq!(s.base(), world::island(1));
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

    #[test]
    fn a_thrown_handheld_fills_the_window_and_comes_back_when_caught() {
        let mut s = scene();
        s.show_details(Seat::Shelf(0), 0);
        let rest = run(&mut s, 3.0);
        // Its screen: how far it reaches to each side of the window's middle.
        let sides = |f: &Frame| {
            let card = f.cards.iter().find(|c| c.cover == 0).expect("its screen");
            let (x0, y0) = f.on_card(card, 0.0, 0.0, 1080.0);
            let (x1, y1) = f.on_card(card, 1.0, 1.0, 1080.0);
            [960.0 - x0, x1 - 960.0, 540.0 - y0, y1 - 540.0]
        };
        s.throw();
        let mut there = rest.clone();
        for _ in 0..60 {
            there = s.step(DT);
            assert!(s.shark.arm <= shark::REACH, "{}", s.shark.arm);
        }
        let [left, right, up, down] = sides(&there);
        assert!(left >= 960.0 && right >= 960.0, "{left} {right}");
        assert!(up >= 540.0 && down >= 540.0, "{up} {down}");
        s.catch();
        let mut back = there;
        for _ in 0..180 {
            back = s.step(DT);
            assert!(s.shark.arm <= shark::REACH, "{}", s.shark.arm);
        }
        for (a, b) in sides(&back).into_iter().zip(sides(&rest)) {
            assert!((a - b).abs() < 12.0, "{a} {b}");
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

    /// The Systems, reached from Home, and a System's Games: the shark lands on the chosen islet, and
    /// goes the short way round the ring.
    #[test]
    fn the_shark_goes_to_the_systems_and_back_home() {
        let mut s = scene();
        run(&mut s, 0.5);
        s.show_systems(18);
        assert!(s.is_moving());
        let f = run(&mut s, 2.5);
        assert!(!s.is_moving());
        let on = world::islet(18, 4);
        assert!(len(sub(s.shark.at().at, on.at)) < 1.0);
        assert!(f.cards.is_empty(), "Home's covers are gone");
        assert_eq!(
            f.near.iter().map(|n| n.system).collect::<Vec<_>>(),
            [16, 17, 18, 0, 1]
        );
        // On to the first one: a little further round, not all the way back.
        s.show_systems(0);
        let turned = s.base[3].to - s.base[3].x;
        assert!((turned - std::f32::consts::TAU / 19.0).abs() < 1e-3, "{turned}");
        run(&mut s, 2.0);

        s.show_console(0, &[7, 8, 9], 1);
        assert_eq!(on_the_handheld(&run(&mut s, 3.0)).0, 8);
        s.show_console(0, &[7, 8, 9], 2);
        assert_eq!(on_the_handheld(&run(&mut s, 2.0)).0, 9);
        s.show_systems(0);
        assert!(run(&mut s, 3.0).cards.is_empty());
        assert!(s.leaving.is_none());

        let shelves: Vec<Vec<u64>> = s.rows.iter().map(|r| r.covers.clone()).collect();
        s.show(&shelves, 2, &[0, 0, 3, 0]);
        let f = run(&mut s, 3.0);
        assert_eq!(on_the_handheld(&f).0, 23);
        assert_eq!(s.base().at, world::island(2).at);
        assert!(f.near.is_empty());
    }

    /// The handheld hangs in the same place of the picture on Home and in a System, wherever that is.
    /// Where the shark is in the picture, from the left and the top, 0 to 1.
    fn in_the_picture(s: &Scene, f: &Frame) -> (f32, f32) {
        let [x, y, _] = f.spot(add(s.shark.at().at, [0.0, 0.8, 0.0], 1.0), 1080.0);
        (x / 1920.0, y / 1080.0)
    }

    #[test]
    fn the_shark_flies_along_while_the_systems_rush_by() {
        for dir in [1, SYSTEMS.len() - 1] {
            let mut s = scene();
            s.show_systems(0);
            run(&mut s, 3.0);
            let start = s.shark.at().at[1];
            let mut last = s.base().at;
            // More than one time round the ring, a System every 80 ms.
            for step in 0..30 {
                s.show_systems((s.system() + dir) % SYSTEMS.len());
                for _ in 0..5 {
                    let f = s.step(DT);
                    let (x, y) = in_the_picture(&s, &f);
                    assert!(
                        (0.3..0.7).contains(&x) && (0.3..0.8).contains(&y),
                        "{step}: {x} {y}"
                    );
                    let now = s.base().at;
                    assert!(len(sub(now, last)) < 1.6, "{step}: the camera jumps");
                    let middle = world::ring(s.rows.len());
                    let out = len(sub([now[0], middle[1], now[2]], middle));
                    assert!(out > 12.0, "{step}: the camera leaves the ring, {out}");
                    last = now;
                }
                if step > 4 {
                    assert!(s.shark.at().at[1] > start + 0.7, "{step}: it is in the air");
                }
            }
            assert!(s.is_moving());
            let f = run(&mut s, 2.0);
            assert!(!s.is_moving(), "it has landed");
            assert_eq!(f.near[2].system, s.system());
            assert!(len(sub(s.shark.at().at, s.standing().at)) < 0.01);
            assert!(len(sub(s.base().at, s.place().at)) < 0.05);
        }
    }

    #[test]
    fn the_handheld_keeps_its_shape_while_games_rush_by() {
        let games: Vec<u64> = (0..60).collect();
        let mut s = Scene::new(vec![games], false, false);
        s.rest();
        run(&mut s, 0.5);
        for i in 0..50 {
            s.move_by(1);
            for _ in 0..2 {
                let f = s.step(DT);
                let screen = f.list.draws.iter().find(|d| d.part == Part::HandheldTop).unwrap();
                let [wide, tall] = [0, 4].map(|k| len([screen.at[k], screen.at[k + 1], screen.at[k + 2]]));
                assert!((0.6..1.3).contains(&(tall / wide)), "{i}: {tall} to {wide}");
            }
        }
    }

    #[test]
    fn a_system_far_off_is_flown_to_and_the_next_one_is_a_jump() {
        let mut s = scene();
        s.show_systems(0);
        run(&mut s, 3.0);
        s.show_systems(1);
        assert!(s.flight.is_none());
        run(&mut s, 3.0);
        s.show_systems(7);
        assert!(s.flight.is_some());
        run(&mut s, 0.2);
        // On to its Games in the middle of the flight.
        s.show_console(7, &[1, 2, 3], 0);
        assert!(s.flight.is_none());
        run(&mut s, 2.0);
        assert!(len(sub(s.shark.at().at, s.standing().at)) < 0.01);
        assert!(len(sub(s.base().at, s.place().at)) < 0.05);
        s.show_systems(7);
        run(&mut s, 2.0);
        s.set_still(true);
        s.show_systems(14);
        assert!(s.flight.is_none(), "Reduced motion goes there at once");
    }

    #[test]
    fn a_systems_games_look_like_a_shelf() {
        let home = on_the_handheld(&Scene::new(vec![vec![5]], false, true).step(DT)).1;
        for system in [0, 7, 18] {
            let mut s = Scene::new(vec![Vec::new()], false, true);
            s.show_console(system, &[5], 0);
            let there = on_the_handheld(&s.step(DT)).1;
            for (a, b) in home.iter().zip(there) {
                assert!((a - b).abs() < 1.0, "{system}: {home:?} {there:?}");
            }
        }
    }

    /// The owner's wish holds between the views too.
    #[test]
    fn the_arm_never_stretches_on_the_way_to_the_systems() {
        let mut s = scene();
        let shelves: Vec<Vec<u64>> = s.rows.iter().map(|r| r.covers.clone()).collect();
        run(&mut s, 1.0);
        for wait in [2.0, 0.3] {
            for n in 0..6 {
                match n {
                    0 | 4 => s.show_systems(n),
                    1 | 2 => s.show_systems(n + 7),
                    3 => {
                        s.show_console(9, &[1, 2], 0);
                        run(&mut s, 0.2);
                        s.show_details(Seat::System(9), 1);
                    }
                    _ => s.show(&shelves, 1, &[0; 4]),
                }
                for _ in 0..(wait / DT) as usize {
                    s.step(DT);
                    assert!(s.shark.arm <= shark::REACH, "{n}: {}", s.shark.arm);
                }
            }
        }
    }

    /// Next to a Game: the shark sits left of the handheld, which stands large with the Game's cover
    /// and no other one in the picture, wherever it came from.
    #[test]
    fn the_shark_sits_next_to_a_game() {
        let seen = |f: &Frame| {
            assert_eq!(f.cards.len(), 1, "only its own cover");
            (f.cards[0].cover, f.place(&f.cards[0], 1080.0))
        };
        let mut s = scene();
        let home = on_the_handheld(&run(&mut s, 0.5)).0;
        s.show_details(Seat::Shelf(0), home);
        assert!(s.is_moving());
        let f = run(&mut s, 3.0);
        let (cover, on_home) = seen(&f);
        assert_eq!(cover, home);
        let [x, y, w, h] = on_home;
        assert!(
            x > 560.0 && x + w < 960.0 && y > 300.0 && y + h < 800.0,
            "{on_home:?}"
        );
        let shark = f.spot(s.shark.at().at, 1080.0);
        assert!((120.0..460.0).contains(&shark[0]), "{shark:?}");
        let at_once = {
            let mut s = scene();
            s.show_details(Seat::Shelf(0), home);
            s.rest();
            seen(&s.step(DT)).1
        };
        for (a, b) in on_home.iter().zip(at_once) {
            assert!((a - b).abs() < 2.0, "{on_home:?} {at_once:?}");
        }

        // Back to Home with everything where it was.
        let shelves: Vec<Vec<u64>> = s.rows.iter().map(|r| r.covers.clone()).collect();
        s.show(&shelves, 0, &[0; 4]);
        assert!(s.is_moving());
        let f = run(&mut s, 3.0);
        assert_eq!(on_the_handheld(&f).0, home);
        assert!(f.cards.len() > 1);

        // From a System's Games, whose islet is smaller, and to the other tab and back.
        s.show_console(18, &[7, 8, 9], 1);
        run(&mut s, 3.0);
        s.show_details(Seat::System(18), 8);
        let in_system = seen(&run(&mut s, 3.0));
        assert_eq!(in_system.0, 8);
        s.show(&shelves, 2, &[0; 4]);
        run(&mut s, 3.0);
        s.show_details(Seat::System(18), 8);
        assert_eq!(seen(&run(&mut s, 3.0)).0, 8);
        s.show_console(18, &[7, 8, 9], 1);
        assert_eq!(on_the_handheld(&run(&mut s, 3.0)).0, 8);
    }

    /// On the way to its seat the shark doesn't go through the handheld: its middle is in front of
    /// the screen wherever the two overlap in the picture.
    #[test]
    fn the_shark_leaps_past_the_handheld_not_through_it() {
        for system in [None, Some(4)] {
            let mut s = scene();
            let seat = match system {
                None => Seat::Shelf(0),
                Some(system) => {
                    s.show_console(system, &[5], 0);
                    Seat::System(system)
                }
            };
            run(&mut s, 3.0);
            let cover = on_the_handheld(&s.step(DT)).0;
            s.show_details(seat, cover);
            for _ in 0..90 {
                let f = s.step(DT);
                let Some(card) = f.cards.iter().find(|c| c.cover == cover) else {
                    panic!("the Game's cover is gone");
                };
                let middle = add(s.shark.at().at, [0.0, 1.0, 0.0], 1.0);
                let [x, _, _] = f.spot(middle, 1080.0);
                let [left, _, width, _] = f.place(card, 1080.0);
                if (left..left + width).contains(&x) {
                    let (shark, screen) = (depth(&f.camera, middle), depth(&f.camera, origin(&card.at)));
                    assert!(shark < screen, "{system:?}: {shark} behind {screen}");
                }
            }
        }
    }

    /// A Game that isn't on the Shelf any more still has its cover on the handheld.
    #[test]
    fn a_game_that_left_its_shelf_is_still_shown() {
        let mut s = Scene::new(vec![Vec::new(); 4], false, true);
        s.show_details(Seat::Shelf(2), 77);
        let f = s.step(DT);
        assert_eq!(f.cards.iter().map(|c| c.cover).collect::<Vec<_>>(), [77]);
        assert_eq!(s.shelf(), 2);
    }

    /// Turning to a cover far along a long row doesn't send hundreds of them past.
    #[test]
    fn a_far_cover_slides_in_from_close_by() {
        let mut s = scene();
        let covers: Vec<u64> = (0..500).collect();
        s.show_console(3, &covers, 0);
        run(&mut s, 2.0);
        s.show_console(3, &covers, 499);
        s.step(DT);
        let slot = s.console.as_ref().map(|r| r.slots[499].x);
        assert!(slot.is_some_and(|x| (0.0..=8.0).contains(&x)), "{slot:?}");
        assert_eq!(on_the_handheld(&run(&mut s, 2.0)).0, 499);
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

    /// A scene of two Shelves at a desk that shows `cover`, at rest.
    fn at_desk(cover: u64) -> Scene {
        let mut s = Scene::new(vec![vec![1, 2, 3], vec![4, 5]], false, false);
        s.show_desk(cover);
        s.rest();
        s
    }

    #[test]
    fn beside_a_list_the_handheld_alone_shows_what_is_chosen_at_the_right() {
        let mut s = at_desk(77);
        let frame = s.step(0.0);
        let covers: Vec<u64> = frame.cards.iter().map(|c| c.cover).collect();
        assert_eq!(covers, [77]);
        s.show_desk(78);
        s.rest();
        let covers: Vec<u64> = s.step(0.0).cards.iter().map(|c| c.cover).collect();
        assert_eq!(covers, [78]);
    }

    #[test]
    fn what_grows_at_the_left_makes_room_for_a_list_and_comes_back() {
        let mut s = at_desk(77);
        assert_eq!(s.hush, 1.0);
        s.show(&[vec![1, 2, 3], vec![4, 5]], 0, &[0, 0]);
        for _ in 0..180 {
            s.step(1.0 / 60.0);
        }
        assert!(s.hush < 0.01, "{}", s.hush);
    }

    #[test]
    fn asleep_the_zs_come_and_awake_they_go() {
        let mut s = at_desk(77);
        s.sleep(true);
        for _ in 0..120 {
            s.step(1.0 / 60.0);
        }
        assert!(s.snore > 0.9, "{}", s.snore);
        s.sleep(false);
        for _ in 0..180 {
            s.step(1.0 / 60.0);
        }
        assert!(s.snore < 0.01, "{}", s.snore);
    }

    /// The opening ends on the very picture that is there without it.
    #[test]
    fn the_opening_ends_on_home() {
        // Few enough covers that all are in the picture.
        let short = || Scene::new(vec![vec![1, 2, 3, 4]; 4], false, false);
        let mut opened = short();
        let mut plain = short();
        opened.open();
        let (mut hidden, mut lowest) = (0, f32::INFINITY);
        while opened.opening.is_some() {
            plain.step(DT);
            let frame = opened.step(DT);
            assert_eq!(frame.veiled, opened.is_opening());
            hidden += u32::from(frame.veiled);
            lowest = lowest.min(opened.shark.at().at[1]);
            assert!(opened.shark.arm <= shark::REACH, "{}", opened.shark.arm);
        }
        assert!((190..=200).contains(&hidden), "{hidden} pictures without Home");
        assert_eq!(lowest, world::island(0).at[1], "never through the ground");
        let (a, b) = (run(&mut opened, 4.0), run(&mut plain, 4.0));
        assert_eq!(opened.shark.at().at, plain.shark.at().at);
        assert_eq!(a.cards.len(), b.cards.len());
        for (a, b) in a.cards.iter().zip(&b.cards) {
            assert_eq!(a.cover, b.cover);
            let (a, b) = (at(&a.at, [0.0; 3]), at(&b.at, [0.0; 3]));
            assert!(len(sub(a, b)) < 0.05, "{a:?} {b:?}");
        }
    }

    #[test]
    fn a_skipped_opening_is_home_at_once_and_reduced_motion_has_none() {
        let mut s = scene();
        s.open();
        run(&mut s, 0.5);
        assert!(s.is_opening());
        s.skip_opening();
        assert!(!s.is_opening());
        assert!(!s.step(DT).veiled);
        while s.opening.is_some() {
            s.step(DT);
            s.skip_opening();
            assert!(s.shark.arm <= shark::REACH, "{}", s.shark.arm);
        }
        run(&mut s, 2.0);
        assert_eq!(s.shark.at().at, world::island(0).at);
        s.set_still(true);
        s.open();
        assert!(!s.is_opening());
    }

    /// Games found while the opening plays, and the Shelves they bring, don't end it or start it over.
    #[test]
    fn the_opening_goes_on_when_the_library_changes() {
        for count in [4, 5] {
            let mut s = scene();
            s.open();
            run(&mut s, 2.0);
            let shelves: Vec<Vec<u64>> = (0..count).map(|n| vec![n * 10, n * 10 + 3]).collect();
            s.show(&shelves, 2, &vec![0; shelves.len()]);
            assert!(s.is_opening());
            run(&mut s, 1.0);
            assert!(s.is_opening(), "it goes on where it was");
            assert_eq!(s.shark.at().at, world::island(2).at);
            run(&mut s, 0.5);
            assert!(!s.is_opening());
            run(&mut s, 3.0);
            assert_eq!((s.shelf(), s.shark.at().at), (2, world::island(2).at));
        }
    }

    /// Without any Games it ends beside the handheld at the desk.
    #[test]
    fn the_opening_ends_at_the_desk_without_games() {
        let desk = || Scene::new(vec![Vec::new(); 4], false, false);
        let (mut opened, mut plain) = (desk(), desk());
        opened.open();
        for _ in 0..(8.0 / DT) as usize {
            for s in [&mut opened, &mut plain] {
                s.show_desk(7);
                s.watch(0.1, 0.5);
                s.step(DT);
            }
        }
        assert!(opened.opening.is_none());
        assert_eq!(opened.shark.at().at, plain.shark.at().at);
        let (a, b) = (opened.step(DT), plain.step(DT));
        assert_eq!((a.cards.len(), a.cards[0].cover), (1, 7));
        let (a, b) = (at(&a.cards[0].at, [0.0; 3]), at(&b.cards[0].at, [0.0; 3]));
        assert!(len(sub(a, b)) < 0.05, "{a:?} {b:?}");
    }
}
