//! The Minimal design (Settings → Display), which the menus also have without OpenGL: covers and
//! Systems lie flat on a plain background, and glide to where they belong. It shows what the
//! [`Scene`](crate::scene::Scene) is about, without the shark and its world.

use super::behind::middle_dy;
use crate::scene::math::{follow, mul, scale, shift, stretch};
use crate::scene::{Card, FOCAL, Frame, Near, Subject, way_round};
use crate::systems::SYSTEMS;
use crate::ui::anim::lerp;
use crate::ui::{Rect, W};

/// The chosen cover of a row, the ones after it from its top on, and the ones before it down to its
/// bottom, on the 1080 design. The box about the chosen one is under the ones after it.
const CHOSEN: Rect = Rect::new(360.0, 190.0, 449.0, 674.0);
const SMALL: (f32, f32) = (240.0, 360.0);
const GAP: f32 = 30.0;
/// Where the ones after it begin, and the box.
pub const AFTER: f32 = CHOSEN.x + CHOSEN.w + 50.0;
const BEFORE: f32 = CHOSEN.x - 50.0;
/// A Game by itself, left of what its page says.
const ALONE: Rect = Rect::new(278.0, 160.0, 493.0, 740.0);
/// What is chosen in a list or a grid, right of it.
const DESK: Rect = Rect::new(1347.0, 150.0, 427.0, 640.0);
/// How far apart the Systems' tiles are, the chosen one's middle and size, and the others' size.
const TILES: f32 = 270.0;
const TILE_Y: f32 = 600.0;
const TILE: (f32, f32) = (360.0, 216.0);
/// How fast things glide to their places.
const SPEED: f32 = 15.0;

/// Where everything is on its way to its place.
#[derive(Default)]
pub struct Flat {
    /// What the covers were about in the last picture.
    was: Option<Row>,
    covers: Vec<(u64, Rect)>,
    /// The System in the middle, which is between two of them on the way.
    ring: Option<f32>,
}

/// Which row of covers it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    Shelf(usize),
    System(usize),
    /// One cover only.
    Alone,
}

/// Where the cover `slot` places after the chosen one lies.
fn place(slot: i32) -> Rect {
    let (w, h) = SMALL;
    let step = w + GAP;
    match slot {
        0 => CHOSEN,
        1.. => Rect::new(AFTER + (slot - 1) as f32 * step, CHOSEN.y, w, h),
        _ => {
            let x = BEFORE - w + (slot + 1) as f32 * step;
            Rect::new(x, CHOSEN.y + CHOSEN.h - h, w, h)
        }
    }
}

/// The box round `r` with every side moved towards those of `to`.
fn glide(r: Rect, to: Rect, dt: f32) -> Rect {
    let go = |from: f32, to: f32| {
        let now = follow(from, to, SPEED, dt);
        if (to - now).abs() < 0.3 { to } else { now }
    };
    Rect::new(go(r.x, to.x), go(r.y, to.y), go(r.w, to.w), go(r.h, to.h))
}

impl Flat {
    /// Lays out what `subject` is in `frame`, `dt` seconds after the last time; at once when `still`.
    pub fn lay(&mut self, frame: &mut Frame, subject: &Subject, still: bool, dt: f32) {
        // From where the camera is, a length of 1 on this plane is a pixel of the design.
        frame.camera = scale(1.0);
        (frame.cards, frame.near) = (Vec::new(), Vec::new());
        let (row, places) = match subject {
            Subject::Systems(system) => {
                self.covers.clear();
                self.was = None;
                self.lay_tiles(frame, *system, still, dt);
                return;
            }
            Subject::Cover { cover, at_desk } => {
                let r = if *at_desk { DESK } else { ALONE };
                (Row::Alone, vec![(*cover, r, 0.0)])
            }
            Subject::Row {
                shelf,
                system,
                covers,
                chosen,
            } => {
                let row = shelf.map_or(Row::System(*system), Row::Shelf);
                let slots = covers.iter().enumerate();
                let slots = slots.map(|(k, &cover)| (cover, k as i32 - *chosen as i32));
                let mut slots: Vec<_> = slots.filter(|(_, slot)| (-2..=4).contains(slot)).collect();
                // The chosen one lies over the others.
                slots.sort_by_key(|(_, slot)| -slot.abs());
                let places = slots
                    .into_iter()
                    .map(|(cover, slot)| (cover, place(slot), slot.signum() as f32));
                (row, places.collect())
            }
        };
        self.ring = None;
        let dy = middle_dy();
        // From one Shelf to another the covers come from the way the player went.
        let from_y = match (self.was, row) {
            (Some(Row::Shelf(was)), Row::Shelf(now)) if now != was => {
                self.covers.clear();
                90.0 * (now as f32 - was as f32).signum()
            }
            _ => 0.0,
        };
        let goes_on = self.was == Some(row) && row != Row::Alone;
        self.was = Some(row);
        let covers = places.into_iter().map(|(cover, to, side)| {
            let to = Rect::new(to.x, to.y + dy, to.w, to.h);
            let was = self.covers.iter().find(|(c, _)| *c == cover).map(|(_, r)| *r);
            let from = was.unwrap_or_else(|| {
                let dx = if goes_on { side * (SMALL.0 + GAP) } else { 0.0 };
                Rect::new(to.x + dx, to.y + from_y, to.w, to.h)
            });
            (cover, if still { to } else { glide(from, to, dt) })
        });
        self.covers = covers.collect();
        frame.cards = self.covers.iter().map(|&(cover, r)| card(cover, r)).collect();
        if let Subject::Row { system, covers, .. } = subject
            && covers.is_empty()
        {
            // A System without Games still has something at the left.
            let r = Rect::new(CHOSEN.x, CHOSEN.y + dy, CHOSEN.w, CHOSEN.w);
            frame.near.push(tile(*system, 0, r));
        }
    }

    fn lay_tiles(&mut self, frame: &mut Frame, system: usize, still: bool, dt: f32) {
        let n = SYSTEMS.len() as f32;
        let was = self.ring.unwrap_or(system as f32);
        // The short way round.
        let way = (system as f32 - was + n / 2.0).rem_euclid(n) - n / 2.0;
        let ring = if still || way.abs() < 0.002 {
            system as f32
        } else {
            follow(was, was + way, SPEED, dt).rem_euclid(n)
        };
        self.ring = Some(ring);
        let middle = ring.round();
        let mut tiles: Vec<_> = (-4..=4)
            .map(|by| {
                let off = middle + by as f32 - ring;
                let system_there = (middle as i32 + by).rem_euclid(SYSTEMS.len() as i32) as usize;
                let beside = off.abs().min(1.0);
                let size = lerp(TILE.0, TILE.1, beside);
                let x = W / 2.0 + off.signum() * (beside * 330.0 + (off.abs() - 1.0).max(0.0) * TILES);
                let y = TILE_Y + middle_dy();
                let r = Rect::new(x - size / 2.0, y - size / 2.0, size, size);
                tile(system_there, way_round(system, system_there), r)
            })
            .filter(|near| near.by.abs() <= 4)
            .collect();
        tiles.sort_by_key(|near| near.by);
        frame.near = tiles;
    }

    /// Whether the Systems are still on their way to where they belong.
    pub fn is_moving(&self) -> bool {
        self.ring.is_some_and(|ring| ring.fract() != 0.0)
    }
}

/// The cover `cover` lying at `r` of the canvas.
fn card(cover: u64, r: Rect) -> Card {
    let (x, y) = middle_of(r);
    let at = mul(&shift(x, y, -FOCAL), &stretch(r.w, r.h, 1.0));
    Card {
        cover,
        at,
        border: 0.0,
    }
}

/// The middle of `r` as seen by the camera.
fn middle_of(r: Rect) -> (f32, f32) {
    (r.x + r.w / 2.0 - W / 2.0, crate::ui::h() / 2.0 - r.y - r.h / 2.0)
}

/// The tile of `system` lying at `r`, a square of the canvas. [`super::behind::around`] is that square.
fn tile(system: usize, by: i32, r: Rect) -> Near {
    let (x, y) = middle_of(r);
    // A tile is as large as an islet's surroundings, so the larger ones lie closer.
    let near = r.w / 2.0 / super::behind::ISLET;
    let at = |y: f32| [x / near, y / near, -FOCAL / near];
    Near {
        system,
        by,
        front: at(y - r.h / 2.0),
        middle: at(y),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Scene;
    use crate::screens::behind;
    use crate::ui;

    fn frame() -> Frame {
        Scene::new(vec![vec![1]], false, true).step(0.0)
    }

    fn row(shelf: usize, covers: &[u64], chosen: usize) -> Subject {
        Subject::Row {
            shelf: Some(shelf),
            system: 0,
            covers: covers.to_vec(),
            chosen,
        }
    }

    fn places(frame: &Frame) -> Vec<(u64, Rect)> {
        let cards = frame.cards.iter();
        cards.map(|c| (c.cover, behind::place(frame, c))).collect()
    }

    fn is_at(r: Rect, to: Rect) -> bool {
        let near = |a: f32, b: f32| (a - b).abs() < 0.5;
        near(r.x, to.x) && near(r.y, to.y) && near(r.w, to.w) && near(r.h, to.h)
    }

    #[test]
    fn covers_lie_flat_where_they_belong_on_every_window_shape() {
        for h in [1080.0, 1200.0] {
            ui::with_h(h, || {
                let mut frame = frame();
                Flat::default().lay(&mut frame, &row(0, &[1, 2, 3, 4], 1), true, 0.0);
                let places = places(&frame);
                let covers: Vec<u64> = places.iter().map(|p| p.0).collect();
                assert_eq!(covers, [4, 1, 3, 2], "the chosen one over the others");
                let dy = (h - 1080.0) / 2.0;
                let to = Rect::new(CHOSEN.x, CHOSEN.y + dy, CHOSEN.w, CHOSEN.h);
                assert!(is_at(places[3].1, to), "{:?}", places[3]);
                for (a, b) in [(0, 2), (2, 3), (1, 3)] {
                    let (a, b) = (places[a].1, places[b].1);
                    assert!(a.x >= b.x + b.w || b.x >= a.x + a.w, "{a:?} {b:?}");
                }
            });
        }
    }

    #[test]
    fn covers_glide_to_their_places() {
        let mut frame = frame();
        let mut flat = Flat::default();
        flat.lay(&mut frame, &row(0, &[1, 2, 3], 0), false, 0.016);
        assert!(is_at(places(&frame)[2].1, CHOSEN), "there at first");
        flat.lay(&mut frame, &row(0, &[1, 2, 3], 1), false, 0.016);
        let chosen = |frame: &Frame| *places(frame).last().unwrap();
        let on_its_way = chosen(&frame).1;
        assert_eq!(chosen(&frame).0, 2);
        assert!(on_its_way.x > CHOSEN.x && on_its_way.x < AFTER, "{on_its_way:?}");
        for _ in 0..60 {
            flat.lay(&mut frame, &row(0, &[1, 2, 3], 1), false, 0.016);
        }
        assert!(is_at(chosen(&frame).1, CHOSEN));
        // On to its page, and the picture beside a list.
        for (at_desk, to) in [(false, ALONE), (true, DESK)] {
            let alone = Subject::Cover { cover: 2, at_desk };
            flat.lay(&mut frame, &alone, false, 0.016);
            assert!(!is_at(chosen(&frame).1, to));
            for _ in 0..60 {
                flat.lay(&mut frame, &alone, false, 0.016);
            }
            assert_eq!(frame.cards.len(), 1);
            assert!(is_at(chosen(&frame).1, to));
        }
    }

    #[test]
    fn the_systems_go_the_short_way_round() {
        let mut frame = frame();
        let mut flat = Flat::default();
        flat.lay(&mut frame, &Subject::Systems(0), false, 0.016);
        let last = SYSTEMS.len() - 1;
        assert!(!flat.is_moving());
        flat.lay(&mut frame, &Subject::Systems(last), false, 0.016);
        assert!(flat.is_moving());
        let x = |frame: &Frame, by: i32| {
            let near = frame.near.iter().find(|n| n.by == by).unwrap();
            behind::around(frame, near.middle)
        };
        assert!(x(&frame, 0).x > 400.0 && x(&frame, 0).x < 780.0, "from the left");
        for _ in 0..90 {
            flat.lay(&mut frame, &Subject::Systems(last), false, 0.016);
        }
        assert!(!flat.is_moving());
        let r = x(&frame, 0);
        assert!(is_at(r, Rect::new(780.0, TILE_Y - 180.0, 360.0, 360.0)), "{r:?}");
        let next = frame.near.iter().find(|n| n.by == 1).unwrap();
        assert_eq!(next.system, 0);
        let [_, y, _] = frame.spot(next.front, 1080.0);
        assert!((y - TILE_Y - 108.0).abs() < 0.5, "its lower edge: {y}");
    }

    #[test]
    fn a_system_without_games_shows_its_tile() {
        let mut frame = frame();
        let empty = Subject::Row {
            shelf: None,
            system: 5,
            covers: Vec::new(),
            chosen: 0,
        };
        Flat::default().lay(&mut frame, &empty, false, 0.016);
        assert!(frame.cards.is_empty());
        assert_eq!(frame.near[0].system, 5);
    }

    /// Every page of the menus, one after the other, as the app goes through them.
    #[test]
    fn the_minimal_design_follows_the_player_from_page_to_page() {
        use crate::ctx::Ctx;
        use crate::scene::Seat;
        use crate::screens::behind::{Behind, Page};
        let mut ctx = Ctx::empty();
        (ctx.minimal, ctx.plain) = (true, true);
        let behind = Behind::default();
        let shelves = [vec![1, 2, 3], vec![4]];
        let on = |page, show: &dyn Fn(&mut Scene)| {
            let make = || Scene::new(shelves.to_vec(), false, true);
            let frame = behind.step(&ctx, page, make, show).frame;
            let covers: Vec<u64> = frame.cards.iter().map(|c| c.cover).collect();
            (covers, frame.near.len(), places(&frame).last().map(|p| p.1))
        };
        let (covers, tiles, at) = on(Page::Home, &|s| s.show(&shelves, 0, &[1, 0]));
        assert_eq!((covers, tiles), (vec![1, 3, 2], 0));
        assert!(is_at(at.unwrap(), CHOSEN));
        let (covers, _, at) = on(Page::Details, &|s| s.show_details(Seat::Shelf(0), 2));
        assert_eq!(covers, [2]);
        assert!(is_at(at.unwrap(), ALONE));
        let (covers, tiles, _) = on(Page::Systems, &|s| s.show_systems(3));
        assert!(covers.is_empty() && tiles == 9, "{covers:?} {tiles}");
        let (covers, _, _) = on(Page::Console, &|s| s.show_console(3, &[7, 8], 0));
        assert_eq!(covers, [8, 7]);
        let (covers, _, at) = on(Page::Desk, &|s| s.show_desk(8));
        assert_eq!(covers, [8]);
        assert!(is_at(at.unwrap(), DESK));
    }
}
