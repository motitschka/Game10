//! Checker Bay by itself: the island, the shark and the handheld, drawn by the app's own code on the
//! app's own renderer, with made-up Games. It reads and writes nothing of the player's.
//!
//!     cargo run --release --example checker_bay
//!
//! Up and down change the Shelf, left and right the Game, N switches between day and evening, R is
//! Reduced motion, F11 fullscreen, Esc quits. A controller's D-pad works too.
//!
//!     cargo run --example checker_bay -- --shot out.bmp --size 1280x720 day wait:2.5 down wait:0.3
//!
//! writes a picture after the steps instead, without a window. `--time` says how long a picture takes.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use panthalassa::scene::Scene;
use panthalassa::scene::gpu::Stage;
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

fn act(scene: &mut Scene, still: &mut bool, action: &str) -> Result<(), String> {
    match action {
        "up" => scene.shelf_by(-1),
        "down" => scene.shelf_by(1),
        "left" => scene.move_by(-1),
        "right" => scene.move_by(1),
        "day" => scene.set_evening(false),
        "evening" => scene.set_evening(true),
        "light" => scene.set_evening(!scene.is_evening()),
        "still" => {
            *still = !*still;
            scene.set_still(*still);
        }
        _ => return Err(format!("unknown step {action}")),
    }
    Ok(())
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
    let mut still = false;
    let mut scene = Scene::new(shelves.to_vec(), false, still);

    if options.time {
        const PICTURES: u32 = 300;
        let (w, h) = gfx.window_size();
        let start = Instant::now();
        for _ in 0..PICTURES {
            let frame = scene.step(STEP);
            gfx.draw_backdrop(stage.draw(&frame, w as u32, h as u32)?);
            gfx.present();
        }
        println!("{w}x{h}: {:?} a picture", start.elapsed() / PICTURES);
        return Ok(());
    }
    if let Some(out) = options.shot {
        let mut frame = scene.step(STEP);
        for step in &options.steps {
            match step.strip_prefix("wait:") {
                Some(seconds) => {
                    let seconds: f32 = seconds.parse().map_err(|_| format!("bad step {step}"))?;
                    for _ in 0..(seconds / STEP).round() as u32 {
                        frame = scene.step(STEP);
                    }
                }
                None => act(&mut scene, &mut still, step)?,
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
                    Keycode::N => "light",
                    Keycode::R => "still",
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
                    _ => continue,
                },
                _ => continue,
            };
            act(&mut scene, &mut still, action)?;
        }
        // No longer than a tenth of a second at once, should the window have been held up.
        let dt = start.duration_since(last).as_secs_f32().min(0.1);
        last = start;
        gfx.fit();
        let (w, h) = gfx.window_size();
        let frame = scene.step(dt);
        gfx.draw_backdrop(stage.draw(&frame, w as u32, h as u32)?);
        gfx.present();
        if !vsync {
            std::thread::sleep(Duration::from_secs_f32(STEP).saturating_sub(start.elapsed()));
        }
    }
}
