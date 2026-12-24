# The look is Checker Bay, drawn with OpenGL beside the menus' renderer

The owner picked the prototype Checker Bay (`design/panthalassa/32-checker-bay.html`) as Panthalassa's
look on 2026-12-24 and said to build it: a small red shark on a checkered island holds a handheld that
shows the chosen Game. It is a real 3D scene in chunky pixels with sharp covers in it. SDL's 2D renderer,
which draws the menus, can't draw that: it has no depth and no shaders of our own.

**The scene is drawn with OpenGL 3.3 in a context of its own**, which shares its textures with the
context of SDL's `opengl` renderer. The finished picture is a texture of that renderer, drawn like any
other before the menus. Nothing is copied, and neither side can disturb the other's OpenGL state. It is
the arrangement embedded Games already have (`session::gl`), and both work side by side in one window.

SDL's own 3D interface (SDL GPU) was the other candidate. It would need a second graphics device beside
the renderer that embedded Games depend on, or everything on the new one, with every Game's picture
copied over.

**The world is drawn small, the covers sharp.** One small pixel is the window's height divided by 270,
rounded, so pixels are always whole. The small picture is scaled up with an ink line round the shark and
the handheld. The covers are drawn after that at the window's resolution, hidden by the small picture's
depth.

**What happens is kept apart from how it is drawn.** `scene::Scene` holds the poses, jumps and places, and
lists what there is to see in a `Frame`; `scene::gpu::Stage` draws a `Frame`. So the owner's rules are
plain tests without a graphics card: the handheld is in the pocket whenever the shark is in the air
between Shelves, and the arm never gets longer than its reach.

The shapes and pictures are built by Rust code when the app starts, so there are no model files. The
shaders are GLSL text, the only language OpenGL takes. That isn't C or C++, so ADR 0023 holds.

## Consequences

- Where the `opengl` renderer isn't available, the app falls back to another one, as it does now. There
  the menus have the Minimal design, which the player can also choose (Settings → Display → Design).
- The Minimal design draws no scene. `src/screens/flat.rs` lays the same covers and Systems out flat, in a
  `Frame` with a camera that looks straight at them, so clicks, pausing and everything else that asks a
  `Frame` where something is works the same in both designs.
- Drawing the scene took 0.4 ms at 1920×1080 and 1.1 ms at 3840×2160 on the owner's computer. Weaker
  graphics chips haven't been measured; R6 does that.
- Reduced motion draws the same scene as still pictures.
- `cargo run --release --example checker_bay` shows the scene by itself with made-up Games. It touches
  nothing of the player's. `--shot` writes a picture, to compare with the prototype.
