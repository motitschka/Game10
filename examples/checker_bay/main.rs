//! Checker Bay by itself: the island, the shark and the handheld, drawn by the app's own code on the
//! app's own renderer, with made-up Games. It reads and writes nothing of the player's.
//!
//!     cargo run --release --example checker_bay
//!
//! Up and down change the Shelf, left and right the Game or the System. Tab goes to the Systems and
//! back, Return opens the chosen System or Game and Backspace closes it. N switches between day and evening, R is
//! Reduced motion, O plays the opening and S skips it, T throws the handheld and C catches it, F11 fullscreen, Esc quits. A controller works too.
//!
//!     cargo run --example checker_bay -- --shot out.bmp --size 1280x720 day wait:2.5 down wait:0.3
//!
//! writes a picture after the steps instead, without a window. `--time` says how long a picture takes.
//! The steps `opening` and `skip` play the opening and end it, `throw` and `catch` throw the handheld.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use panthalassa::scene::gpu::Stage;
use panthalassa::scene::{Scene, Seat};
use panthalassa::systems::SYSTEMS;
use panthalassa::ui::gfx::Gfx;
use panthalassa::ui::text::Fonts;
use sdl3::event::Event;
use sdl3::gamepad::{Button, Gamepad};
use sdl3::keyboard::Keycode;
use sdl3::render::create_renderer;

macro_rules! covers {
    ($($name:literal),* $(,)?) => {
        [$(($name, include_bytes!(concat!("covers/", $name, ".jpg")) as &[u8])),*]
    };
}

/// The design's own sample covers.
const COVERS: [(&str, &[u8]); 16] = covers![
    "comet", "hollow", "lantern", "owl", "moss", "tram", "harrier", "orchard", "dragon", "dune", "golem",
    "starling", "velvet", "baron", "mirror", "meridian",
];

/// Continue playing, Favorites, Most played, Recently added.
const SHELVES: [&str; 4] = [
    "comet hollow lantern owl moss tram harrier orchard dragon dune",
    "orchard starling comet golem hollow",
    "hollow starling lantern golem orchard comet meridian harrier moss velvet",
    "dragon mirror baron tram velvet owl dune meridian moss harrier",
];

const STEP: f32 = 1.0 / 60.0;

struct Options {
    shot: Option<PathBuf>,
    time: bool,
    size: (u32, u32),
    steps: Vec<String>,
}

fn options() -> Result<Options, String> {
    let mut options = Options {
        shot: None,
        time: false,
        size: (1600, 900),
        steps: Vec::new(),
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--shot" => options.shot = Some(args.next().ok_or("--shot needs a file")?.into()),
            "--time" => options.time = true,
            "--size" => {
                let size = args.next().unwrap_or_default();
                options.size = size
                    .split_once('x')
                    .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                    .ok_or("--size needs WIDTHxHEIGHT")?;
            }
            _ => options.steps.push(arg),
        }
    }
    Ok(options)
}

/// What is shown.
#[derive(Clone, Copy, PartialEq)]
enum Page {
    Home,
    Systems,
    /// A System's Games, with this one chosen.
    Console(usize),
    /// The chosen Game of the Shelf in front, or of the System whose chosen Game is this one.
    Details(Option<usize>),
}

struct Demo {
    scene: Scene,
    shelves: Vec<Vec<u64>>,
    still: bool,
    page: Page,
}

impl Demo {
    fn act(&mut self, action: &str) -> Result<(), String> {
        let scene = &mut self.scene;
        let by = match action {
            "left" | "up" => -1,
            _ => 1,
        };
        match action {
            "up" | "down" if self.page == Page::Home => scene.shelf_by(by),
            "up" | "down" => scene.stumble(),
            "left" | "right" if matches!(self.page, Page::Details(_)) => {}
            "left" | "right" => match self.page {
                Page::Home => scene.move_by(by),
                Page::Systems => {
                    let count = SYSTEMS.len() as i32;
                    let to = (scene.system() as i32 + by).rem_euclid(count);
                    scene.show_systems(to as usize);
                }
                Page::Console(game) => {
                    let game = game.saturating_add_signed(by as isize);
                    self.page = Page::Console(game.min(self.shelves[0].len() - 1));
                }
                Page::Details(_) => {}
            },
            "systems" if matches!(self.page, Page::Home | Page::Details(None)) => self.page = Page::Systems,
            "systems" => self.page = Page::Home,
            "open" if self.page == Page::Systems => self.page = Page::Console(0),
            "open" => {
                self.page = match self.page {
                    Page::Home => Page::Details(None),
                    Page::Console(game) => Page::Details(Some(game)),
                    page => page,
                };
            }
            "back" => {
                self.page = match self.page {
                    Page::Console(_) => Page::Systems,
                    Page::Details(Some(game)) => Page::Console(game),
                    _ => Page::Home,
                };
            }
            "opening" => scene.open(),
            "skip" => scene.skip_opening(),
            "throw" => scene.throw(),
            "catch" => scene.catch(),
            "day" => scene.set_evening(false),
            "evening" => scene.set_evening(true),
            "light" => scene.set_evening(!scene.is_evening()),
            "still" => {
                self.still = !self.still;
                scene.set_still(self.still);
            }
            _ => return Err(format!("unknown step {action}")),
        }
        let scene = &mut self.scene;
        match self.page {
            Page::Home => {
                let mut chosen = vec![0; self.shelves.len()];
                chosen[scene.shelf()] = scene.chosen();
                scene.show(&self.shelves, scene.shelf(), &chosen);
            }
            Page::Systems => scene.show_systems(scene.system()),
            Page::Console(game) => scene.show_console(scene.system(), &self.shelves[0], game),
            Page::Details(None) => {
                let cover = self.shelves[scene.shelf()][scene.chosen()];
                scene.show_details(Seat::Shelf(scene.shelf()), cover);
            }
            Page::Details(Some(game)) => {
                scene.show_details(Seat::System(scene.system()), self.shelves[0][game]);
            }
        }
        Ok(())
    }
}

fn main() -> Result<(), String> {
    let options = options()?;
    if options.shot.is_some() || options.time {
        sdl3::hint::set("SDL_VIDEO_DRIVER", "offscreen");
    }
    let sdl = sdl3::init().map_err(|e| e.to_string())?;
    let video = sdl.video().map_err(|e| e.to_string())?;
    let window = video
        .window("Checker Bay", options.size.0, options.size.1)
        .resizable()
        .position_centered()
        .build()
        .map_err(|e| e.to_string())?;
    let canvas = create_renderer(window, Some(c"opengl")).map_err(|e| e.to_string())?;
    // SAFETY: the renderer is alive.
    let vsync =
        unsafe { sdl3::sys::render::SDL_SetRenderVSync(canvas.raw(), if options.time { 0 } else { 1 }) };
    let creator = canvas.texture_creator();
    let mut gfx = Gfx::new(canvas, &creator, Fonts::new()?);
    let (window, context) = gfx.gl_context().ok_or("no OpenGL")?;
    let mut stage = Stage::new(&creator, window, context)?;
    for (i, (name, data)) in COVERS.iter().enumerate() {
        let picture = image::load_from_memory(data).map_err(|e| format!("{name}: {e}"))?;
        let picture = picture.to_rgba8();
        stage.set_cover(i as u64, picture.dimensions(), &picture)?;
    }
    let number = |name: &str| COVERS.iter().position(|(n, _)| *n == name).map(|i| i as u64);
    let shelves = SHELVES.map(|s| s.split(' ').filter_map(number).collect());
    let mut demo = Demo {
        scene: Scene::new(shelves.to_vec(), false, false),
        shelves: shelves.to_vec(),
        still: false,
        page: Page::Home,
    };

    if options.time {
        const PICTURES: u32 = 300;
        let (w, h) = gfx.window_size();
        let start = Instant::now();
        for _ in 0..PICTURES {
            let frame = demo.scene.step(STEP);
            gfx.draw_backdrop(stage.draw(&frame, w as u32, h as u32)?);
            gfx.present();
        }
        println!("{w}x{h}: {:?} a picture", start.elapsed() / PICTURES);
        return Ok(());
    }
    if let Some(out) = options.shot {
        let mut frame = demo.scene.step(STEP);
        for step in &options.steps {
            match step.strip_prefix("wait:") {
                Some(seconds) => {
                    let seconds: f32 = seconds.parse().map_err(|_| format!("bad step {step}"))?;
                    for _ in 0..(seconds / STEP).round() as u32 {
                        frame = demo.scene.step(STEP);
                    }
                }
                None => demo.act(step)?,
            }
        }
        let (w, h) = gfx.window_size();
        gfx.draw_backdrop(stage.draw(&frame, w as u32, h as u32)?);
        return gfx.save_bmp(&out);
    }

    let gamepads = sdl.gamepad().map_err(|e| e.to_string())?;
    let mut open: Vec<Gamepad> = Vec::new();
    let mut events = sdl.event_pump().map_err(|e| e.to_string())?;
    let mut last = Instant::now();
    loop {
        let start = Instant::now();
        for event in events.poll_iter() {
            let action = match event {
                Event::Quit { .. } => return Ok(()),
                Event::KeyDown {
                    keycode: Some(key),
                    repeat: false,
                    ..
                } => match key {
                    Keycode::Escape => return Ok(()),
                    Keycode::F11 => {
                        gfx.toggle_fullscreen();
                        continue;
                    }
                    Keycode::Up => "up",
                    Keycode::Down => "down",
                    Keycode::Left => "left",
                    Keycode::Right => "right",
                    Keycode::Tab => "systems",
                    Keycode::Return => "open",
                    Keycode::Backspace => "back",
                    Keycode::N => "light",
                    Keycode::R => "still",
                    Keycode::O => "opening",
                    Keycode::S => "skip",
                    Keycode::T => "throw",
                    Keycode::C => "catch",
                    _ => continue,
                },
                Event::GamepadAdded { which, .. } => {
                    open.extend(gamepads.open(which));
                    continue;
                }
                Event::GamepadButtonDown { button, .. } => match button {
                    Button::DPadUp => "up",
                    Button::DPadDown => "down",
                    Button::DPadLeft => "left",
                    Button::DPadRight => "right",
                    Button::North => "light",
                    Button::LeftShoulder | Button::RightShoulder => "systems",
                    Button::East => "open",
                    Button::South => "back",
                    _ => continue,
                },
                _ => continue,
            };
            demo.act(action)?;
        }
        // No longer than a tenth of a second at once, should the window have been held up.
        let dt = start.duration_since(last).as_secs_f32().min(0.1);
        last = start;
        gfx.fit();
        let (w, h) = gfx.window_size();
        let frame = demo.scene.step(dt);
        gfx.draw_backdrop(stage.draw(&frame, w as u32, h as u32)?);
        gfx.present();
        if !vsync {
            std::thread::sleep(Duration::from_secs_f32(STEP).saturating_sub(start.elapsed()));
        }
    }
}
