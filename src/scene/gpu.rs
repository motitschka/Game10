//! Draws a [`Frame`] with OpenGL, in a context of its own beside the menus' renderer.
//!
//! The context shares its textures with the renderer's, so the finished picture is a texture that
//! the renderer draws like any other, without a copy. Nothing the scene sets in OpenGL can disturb
//! the renderer or a Core, which have their own contexts on the same window (`session::gl`).
//!
//! A picture is made in two steps. The world is drawn small, one pixel for every
//! [`ROWS`]th of the window's height, and scaled up in whole pixels. The covers are then laid into
//! the same space at the window's resolution, hidden by the small picture's depth.

use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr;

use sdl3::pixels::PixelFormat;
use sdl3::render::{Texture, TextureCreator};
use sdl3::sys::properties::SDL_GetNumberProperty;
use sdl3::sys::render::{
    SDL_GetTextureProperties, SDL_PROP_TEXTURE_OPENGL_TEXTURE_NUMBER,
    SDL_PROP_TEXTURE_OPENGL_TEXTURE_TARGET_NUMBER,
};
use sdl3::sys::video::{
    SDL_GL_CONTEXT_FLAGS, SDL_GL_CONTEXT_MAJOR_VERSION, SDL_GL_CONTEXT_MINOR_VERSION,
    SDL_GL_CONTEXT_PROFILE_CORE, SDL_GL_CONTEXT_PROFILE_MASK, SDL_GL_CreateContext, SDL_GL_DestroyContext,
    SDL_GL_GetAttribute, SDL_GL_GetProcAddress, SDL_GL_GetSwapInterval, SDL_GL_MakeCurrent,
    SDL_GL_SHARE_WITH_CURRENT_CONTEXT, SDL_GL_SetAttribute, SDL_GL_SetSwapInterval, SDL_GLContext,
};
use sdl3::video::{Window, WindowContext};

use super::build::Corner;
use super::math::*;
use super::models::{Models, Part};
use super::world::WATER;
use super::{FOCAL, Frame, Island, POOL, SHORES, paint};
use crate::libretro::{ProcAddress, gl_functions};

/// The height of the small picture, about: the window's height is a whole number of times this.
const ROWS: f32 = 270.0;
const NEAR: f32 = 0.1;
const FAR: f32 = 200.0;

type Enum = u32;

const TRIANGLES: Enum = 0x0004;
const TRIANGLE_STRIP: Enum = 0x0005;
const DEPTH_BUFFER_BIT: u32 = 0x0100;
const STENCIL_BUFFER_BIT: u32 = 0x0400;
const COLOR_BUFFER_BIT: u32 = 0x4000;
const EQUAL: Enum = 0x0202;
const LEQUAL: Enum = 0x0203;
const ZERO: Enum = 0;
const ONE: Enum = 1;
const SRC_ALPHA: Enum = 0x0302;
const ONE_MINUS_SRC_ALPHA: Enum = 0x0303;
const DEPTH_TEST: Enum = 0x0B71;
const STENCIL_TEST: Enum = 0x0B90;
const BLEND: Enum = 0x0BE2;
const TEXTURE_2D: Enum = 0x0DE1;
const UNSIGNED_BYTE: Enum = 0x1401;
const FLOAT: Enum = 0x1406;
const RGBA: Enum = 0x1908;
const KEEP: Enum = 0x1E00;
const INCR: Enum = 0x1E02;
const NEAREST: c_int = 0x2600;
const LINEAR: c_int = 0x2601;
const LINEAR_MIPMAP_LINEAR: c_int = 0x2703;
const TEXTURE_MAG_FILTER: Enum = 0x2800;
const TEXTURE_MIN_FILTER: Enum = 0x2801;
const TEXTURE_WRAP_S: Enum = 0x2802;
const TEXTURE_WRAP_T: Enum = 0x2803;
const REPEAT: c_int = 0x2901;
const RGBA8: c_int = 0x8058;
const CLAMP_TO_EDGE: c_int = 0x812F;
const TEXTURE0: Enum = 0x84C0;
const DEPTH_STENCIL: Enum = 0x84F9;
const UNSIGNED_INT_24_8: Enum = 0x84FA;
const ARRAY_BUFFER: Enum = 0x8892;
const STATIC_DRAW: Enum = 0x88E4;
const DEPTH24_STENCIL8: c_int = 0x88F0;
const FRAGMENT_SHADER: Enum = 0x8B30;
const VERTEX_SHADER: Enum = 0x8B31;
const COMPILE_STATUS: Enum = 0x8B81;
const LINK_STATUS: Enum = 0x8B82;
const COLOR_ATTACHMENT0: Enum = 0x8CE0;
const DEPTH_STENCIL_ATTACHMENT: Enum = 0x821A;
const FRAMEBUFFER: Enum = 0x8D40;
const FRAMEBUFFER_COMPLETE: Enum = 0x8CD5;

gl_functions! {
    active_texture = c"glActiveTexture": fn(Enum);
    attach_shader = c"glAttachShader": fn(u32, u32);
    bind_buffer = c"glBindBuffer": fn(Enum, u32);
    bind_framebuffer = c"glBindFramebuffer": fn(Enum, u32);
    bind_texture = c"glBindTexture": fn(Enum, u32);
    bind_vertex_array = c"glBindVertexArray": fn(u32);
    blend_func_separate = c"glBlendFuncSeparate": fn(Enum, Enum, Enum, Enum);
    buffer_data = c"glBufferData": fn(Enum, isize, *const c_void, Enum);
    check_framebuffer_status = c"glCheckFramebufferStatus": fn(Enum) -> Enum;
    clear = c"glClear": fn(u32);
    compile_shader = c"glCompileShader": fn(u32);
    create_program = c"glCreateProgram": fn() -> u32;
    create_shader = c"glCreateShader": fn(Enum) -> u32;
    delete_buffers = c"glDeleteBuffers": fn(c_int, *const u32);
    delete_framebuffers = c"glDeleteFramebuffers": fn(c_int, *const u32);
    delete_program = c"glDeleteProgram": fn(u32);
    delete_shader = c"glDeleteShader": fn(u32);
    delete_textures = c"glDeleteTextures": fn(c_int, *const u32);
    delete_vertex_arrays = c"glDeleteVertexArrays": fn(c_int, *const u32);
    depth_func = c"glDepthFunc": fn(Enum);
    depth_mask = c"glDepthMask": fn(u8);
    disable = c"glDisable": fn(Enum);
    draw_arrays = c"glDrawArrays": fn(Enum, c_int, c_int);
    enable = c"glEnable": fn(Enum);
    enable_vertex_attrib_array = c"glEnableVertexAttribArray": fn(u32);
    framebuffer_texture_2d = c"glFramebufferTexture2D": fn(Enum, Enum, Enum, u32, c_int);
    gen_buffers = c"glGenBuffers": fn(c_int, *mut u32);
    gen_framebuffers = c"glGenFramebuffers": fn(c_int, *mut u32);
    gen_textures = c"glGenTextures": fn(c_int, *mut u32);
    gen_vertex_arrays = c"glGenVertexArrays": fn(c_int, *mut u32);
    generate_mipmap = c"glGenerateMipmap": fn(Enum);
    get_error = c"glGetError": fn() -> Enum;
    get_program_info_log = c"glGetProgramInfoLog": fn(u32, c_int, *mut c_int, *mut c_char);
    get_program_iv = c"glGetProgramiv": fn(u32, Enum, *mut c_int);
    get_shader_info_log = c"glGetShaderInfoLog": fn(u32, c_int, *mut c_int, *mut c_char);
    get_shader_iv = c"glGetShaderiv": fn(u32, Enum, *mut c_int);
    get_uniform_location = c"glGetUniformLocation": fn(u32, *const c_char) -> c_int;
    link_program = c"glLinkProgram": fn(u32);
    shader_source = c"glShaderSource": fn(u32, c_int, *const *const c_char, *const c_int);
    stencil_func = c"glStencilFunc": fn(Enum, c_int, u32);
    stencil_op = c"glStencilOp": fn(Enum, Enum, Enum);
    tex_image_2d = c"glTexImage2D": fn(Enum, c_int, c_int, c_int, c_int, c_int, Enum, Enum, *const c_void);
    tex_parameter_i = c"glTexParameteri": fn(Enum, Enum, c_int);
    uniform_1f = c"glUniform1f": fn(c_int, f32);
    uniform_1i = c"glUniform1i": fn(c_int, c_int);
    uniform_3fv = c"glUniform3fv": fn(c_int, c_int, *const f32);
    uniform_4fv = c"glUniform4fv": fn(c_int, c_int, *const f32);
    uniform_matrix_3fv = c"glUniformMatrix3fv": fn(c_int, c_int, u8, *const f32);
    uniform_matrix_4fv = c"glUniformMatrix4fv": fn(c_int, c_int, u8, *const f32);
    use_program = c"glUseProgram": fn(u32);
    vertex_attrib_pointer = c"glVertexAttribPointer": fn(u32, c_int, Enum, u8, c_int, *const c_void);
    viewport = c"glViewport": fn(c_int, c_int, c_int, c_int);
}

/// The renderer's OpenGL context and the scene's own beside it. While it lives and nothing is
/// being drawn, the renderer's is the current one.
struct Contexts {
    /// Kept alive (it is reference counted) for as long as the context may use it.
    window: Window,
    renderer: SDL_GLContext,
    scene: SDL_GLContext,
}

impl Contexts {
    fn new(window: Window, renderer: SDL_GLContext) -> Result<Contexts, String> {
        let mut contexts = Contexts {
            window,
            renderer,
            scene: ptr::null_mut(),
        };
        // The new context shares with the one that is current.
        contexts.make_current(renderer)?;
        let wanted = [
            (
                SDL_GL_CONTEXT_PROFILE_MASK,
                SDL_GL_CONTEXT_PROFILE_CORE.0 as c_int,
            ),
            (SDL_GL_CONTEXT_MAJOR_VERSION, 3),
            (SDL_GL_CONTEXT_MINOR_VERSION, 3),
            (SDL_GL_CONTEXT_FLAGS, 0),
            (SDL_GL_SHARE_WITH_CURRENT_CONTEXT, 1),
        ];
        let mut vsync = 0;
        // SAFETY: plain attribute calls with pointers to live locals; the window is alive.
        let (scene, error) = unsafe {
            // SDL sets the swap interval back to 0 when it makes a context: see `session::gl`.
            let had_vsync = SDL_GL_GetSwapInterval(&mut vsync);
            let saved = wanted.map(|(attr, value)| {
                let mut old = 0;
                SDL_GL_GetAttribute(attr, &mut old);
                SDL_GL_SetAttribute(attr, value);
                (attr, old)
            });
            let scene = SDL_GL_CreateContext(contexts.window.raw());
            let error = sdl3::get_error().to_string();
            // Later contexts, a Core's for one, are made as before.
            for (attr, old) in saved {
                SDL_GL_SetAttribute(attr, old);
            }
            SDL_GL_MakeCurrent(contexts.window.raw(), renderer);
            if had_vsync {
                SDL_GL_SetSwapInterval(vsync);
            }
            (scene, error)
        };
        if scene.is_null() {
            return Err(format!("no OpenGL 3.3 context for the scene: {error}"));
        }
        contexts.scene = scene;
        Ok(contexts)
    }

    fn make_current(&self, context: SDL_GLContext) -> Result<(), String> {
        // SAFETY: the window is alive (held by `self`) and `context` is a live one made on it.
        if unsafe { SDL_GL_MakeCurrent(self.window.raw(), context) } {
            Ok(())
        } else {
            Err(format!("can't switch OpenGL contexts: {}", sdl3::get_error()))
        }
    }

    /// Runs `f` in the scene's context, then goes back to the renderer's.
    fn inside<R>(&self, f: impl FnOnce() -> R) -> Result<R, String> {
        self.make_current(self.scene)?;
        let r = f();
        self.make_current(self.renderer)?;
        Ok(r)
    }
}

impl Drop for Contexts {
    fn drop(&mut self) {
        if !self.scene.is_null() {
            // SAFETY: made by `new`, and not current outside `inside`.
            unsafe { SDL_GL_DestroyContext(self.scene) };
        }
    }
}

struct Program {
    id: u32,
}

/// Reads the message OpenGL has about a shader or program.
fn info_log(read: impl FnOnce(c_int, *mut c_int, *mut c_char)) -> String {
    let mut text = vec![0u8; 2048];
    let mut n = 0;
    read(text.len() as c_int, &mut n, text.as_mut_ptr().cast());
    String::from_utf8_lossy(&text[..n.clamp(0, 2048) as usize]).into_owned()
}

impl Gl {
    fn program(&self, name: &str, vertex: &str, fragment: &str) -> Result<Program, String> {
        let head = format!(
            "{}const float NEAR = {NEAR:?}, FAR = {FAR:?};\nconst int SHORES = {SHORES};\n",
            include_str!("shaders/common.glsl")
        );
        // SAFETY: the scene's context is current, as for every method here; the strings end in
        // NUL and live through the calls, and each out-pointer is to a live local.
        unsafe {
            let id = (self.create_program)();
            for (kind, source) in [(VERTEX_SHADER, vertex), (FRAGMENT_SHADER, fragment)] {
                let source = CString::new(format!("{head}{source}")).map_err(|e| e.to_string())?;
                let shader = (self.create_shader)(kind);
                (self.shader_source)(shader, 1, &source.as_ptr(), ptr::null());
                (self.compile_shader)(shader);
                let mut ok = 0;
                (self.get_shader_iv)(shader, COMPILE_STATUS, &mut ok);
                if ok == 0 {
                    let log = info_log(|size, n, text| (self.get_shader_info_log)(shader, size, n, text));
                    return Err(format!("the scene's {name} shader: {log}"));
                }
                (self.attach_shader)(id, shader);
                (self.delete_shader)(shader);
            }
            (self.link_program)(id);
            let mut ok = 0;
            (self.get_program_iv)(id, LINK_STATUS, &mut ok);
            if ok == 0 {
                let log = info_log(|size, n, text| (self.get_program_info_log)(id, size, n, text));
                return Err(format!("the scene's {name} shaders: {log}"));
            }
            Ok(Program { id })
        }
    }

    fn texture(&self, min: c_int, mag: c_int, wrap: c_int) -> u32 {
        let mut id = 0;
        // SAFETY: see `program`.
        unsafe {
            (self.gen_textures)(1, &mut id);
            (self.bind_texture)(TEXTURE_2D, id);
            for (key, value) in [
                (TEXTURE_MIN_FILTER, min),
                (TEXTURE_MAG_FILTER, mag),
                (TEXTURE_WRAP_S, wrap),
                (TEXTURE_WRAP_T, CLAMP_TO_EDGE),
            ] {
                (self.tex_parameter_i)(TEXTURE_2D, key, value);
            }
        }
        id
    }

    /// Fills the bound texture with RGBA pixels, or makes it empty.
    fn image(&self, (w, h): (u32, u32), data: Option<&[u8]>) {
        assert!(data.is_none_or(|d| d.len() == w as usize * h as usize * 4));
        let data = data.map_or(ptr::null(), |d| d.as_ptr().cast());
        // SAFETY: see `program`; `data` is null or as large as the picture.
        unsafe {
            (self.tex_image_2d)(
                TEXTURE_2D,
                0,
                RGBA8,
                w as c_int,
                h as c_int,
                0,
                RGBA,
                UNSIGNED_BYTE,
                data,
            );
        }
    }

    fn painted(&self, p: &paint::Paint, filter: c_int) -> u32 {
        let id = self.texture(filter, filter, REPEAT);
        self.image((p.width as u32, p.height as u32), Some(&p.data));
        id
    }

    fn bind(&self, unit: u32, texture: u32) {
        // SAFETY: see `program`.
        unsafe {
            (self.active_texture)(TEXTURE0 + unit);
            (self.bind_texture)(TEXTURE_2D, texture);
        }
    }

    fn set(&self, program: &Program, name: &CStr, value: impl Uniform) {
        // SAFETY: see `program`. A name the shader doesn't use gives -1, which OpenGL ignores.
        let place = unsafe { (self.get_uniform_location)(program.id, name.as_ptr()) };
        value.set(self, place);
    }

    /// Makes `program` the one that draws and takes the values of `set`.
    fn use_program(&self, program: &Program) {
        // SAFETY: see `program`.
        unsafe { (self.use_program)(program.id) };
    }
}

/// A value a shader takes.
trait Uniform {
    fn set(self, gl: &Gl, place: c_int);
}

// SAFETY (all of them): the scene's context is current, and the arrays are as long as said.
impl Uniform for f32 {
    fn set(self, gl: &Gl, place: c_int) {
        unsafe { (gl.uniform_1f)(place, self) };
    }
}
impl Uniform for c_int {
    fn set(self, gl: &Gl, place: c_int) {
        unsafe { (gl.uniform_1i)(place, self) };
    }
}
impl Uniform for V3 {
    fn set(self, gl: &Gl, place: c_int) {
        unsafe { (gl.uniform_3fv)(place, 1, self.as_ptr()) };
    }
}
impl Uniform for [f32; 4] {
    fn set(self, gl: &Gl, place: c_int) {
        unsafe { (gl.uniform_4fv)(place, 1, self.as_ptr()) };
    }
}
impl Uniform for &[V3] {
    fn set(self, gl: &Gl, place: c_int) {
        unsafe { (gl.uniform_3fv)(place, self.len() as c_int, self.as_ptr().cast()) };
    }
}
impl Uniform for &[[f32; 4]] {
    fn set(self, gl: &Gl, place: c_int) {
        unsafe { (gl.uniform_4fv)(place, self.len() as c_int, self.as_ptr().cast()) };
    }
}
impl Uniform for &M4 {
    fn set(self, gl: &Gl, place: c_int) {
        unsafe { (gl.uniform_matrix_4fv)(place, 1, 0, self.as_ptr()) };
    }
}
/// The turning part of a matrix.
struct Turn<'a>(&'a M4);
impl Uniform for Turn<'_> {
    fn set(self, gl: &Gl, place: c_int) {
        let m = self.0;
        let turn = [m[0], m[1], m[2], m[4], m[5], m[6], m[8], m[9], m[10]];
        unsafe { (gl.uniform_matrix_3fv)(place, 1, 0, turn.as_ptr()) };
    }
}

/// The small picture's textures, and the sizes that follow from the window's.
struct Small {
    colour: u32,
    depth: u32,
    size: (u32, u32),
    /// The window's size, and how many of its pixels one small pixel is wide.
    window: (u32, u32),
    pixel: u32,
}

/// One small pixel's size, and the small picture's, for a window of `w` by `h`.
fn small_size(w: u32, h: u32) -> (u32, (u32, u32)) {
    let pixel = ((h as f32 / ROWS).round() as u32).max(1);
    (pixel, (w.div_ceil(pixel), h.div_ceil(pixel)))
}

/// The camera's lens for a window of `w` by `h` pixels. The picture is `over` as large as the
/// window, from its lower left corner: the last small pixel may hang over the edge.
fn lens((w, h): (f32, f32), over: (f32, f32)) -> M4 {
    let focal = FOCAL * (w / 1920.0).min(h / 1080.0);
    let (sx, sy) = (1.0 / over.0, 1.0 / over.1);
    let mut m = [0.0; 16];
    m[0] = 2.0 * focal / w * sx;
    m[5] = 2.0 * focal / h * sy;
    m[8] = 1.0 - sx;
    m[9] = 1.0 - sy;
    m[10] = -(FAR + NEAR) / (FAR - NEAR);
    m[11] = -1.0;
    m[14] = -2.0 * FAR * NEAR / (FAR - NEAR);
    m
}

/// Draws the scene into a texture of the menus' renderer.
pub struct Stage<'tc> {
    // Dropped before `contexts` (its texture belongs to the renderer).
    picture: Option<(Texture<'tc>, u32, (u32, u32))>,
    creator: &'tc TextureCreator<WindowContext>,
    gl: Gl,
    models: Models,
    sky: Program,
    world: Program,
    blit: Program,
    card: Program,
    clouds: u32,
    land: u32,
    /// The covers by number, as [`super::Card::cover`] names them.
    covers: HashMap<u64, u32>,
    corners: u32,
    vertices: u32,
    no_vertices: u32,
    small: Small,
    /// Draws into the small picture, and into the finished one.
    small_target: u32,
    target: u32,
    contexts: Contexts,
}

impl<'tc> Stage<'tc> {
    /// A stage beside the renderer that `creator` belongs to, whose window and OpenGL context are
    /// `window` and `renderer` (`Gfx::gl_context`).
    pub fn new(
        creator: &'tc TextureCreator<WindowContext>,
        window: Window,
        renderer: SDL_GLContext,
    ) -> Result<Stage<'tc>, String> {
        let contexts = Contexts::new(window, renderer)?;
        let made = contexts.inside(|| {
            // SAFETY: SDL looks the names up in the OpenGL library of the current context.
            let gl = unsafe { Gl::load(|name| -> ProcAddress { SDL_GL_GetProcAddress(name.as_ptr()) }) }?;
            let full = include_str!("shaders/full.vert");
            let sky = gl.program("sky", full, include_str!("shaders/sky.frag"))?;
            let world = gl.program(
                "world",
                include_str!("shaders/world.vert"),
                include_str!("shaders/world.frag"),
            )?;
            let blit = gl.program("blit", full, include_str!("shaders/blit.frag"))?;
            let card = gl.program(
                "card",
                include_str!("shaders/card.vert"),
                include_str!("shaders/card.frag"),
            )?;
            let models = Models::build();
            let clouds = gl.painted(&paint::sky(), LINEAR);
            let land = gl.painted(&paint::land(), NEAREST);
            let small = Small {
                colour: gl.texture(NEAREST, NEAREST, CLAMP_TO_EDGE),
                depth: gl.texture(NEAREST, NEAREST, CLAMP_TO_EDGE),
                size: (0, 0),
                window: (0, 0),
                pixel: 1,
            };
            let (mut corners, mut arrays, mut targets) = (0, [0; 2], [0; 2]);
            // SAFETY: the out-pointers are to live locals; the buffer is copied, and its layout is
            // that of `Corner`.
            unsafe {
                (gl.gen_vertex_arrays)(2, arrays.as_mut_ptr());
                (gl.gen_framebuffers)(2, targets.as_mut_ptr());
                (gl.gen_buffers)(1, &mut corners);
                (gl.bind_vertex_array)(arrays[0]);
                (gl.bind_buffer)(ARRAY_BUFFER, corners);
                (gl.buffer_data)(
                    ARRAY_BUFFER,
                    size_of_val(models.corners.as_slice()) as isize,
                    models.corners.as_ptr().cast(),
                    STATIC_DRAW,
                );
                for (i, (count, from)) in [(3, 0), (3, 3), (1, 6)].into_iter().enumerate() {
                    (gl.enable_vertex_attrib_array)(i as u32);
                    (gl.vertex_attrib_pointer)(
                        i as u32,
                        count,
                        FLOAT,
                        0,
                        size_of::<Corner>() as c_int,
                        ptr::without_provenance(from * size_of::<f32>()),
                    );
                }
            }
            Ok::<_, String>((
                gl, models, sky, world, blit, card, clouds, land, small, corners, arrays, targets,
            ))
        })?;
        let (gl, models, sky, world, blit, card, clouds, land, small, corners, arrays, targets) = made?;
        Ok(Stage {
            picture: None,
            creator,
            gl,
            models,
            sky,
            world,
            blit,
            card,
            clouds,
            land,
            covers: HashMap::new(),
            corners,
            vertices: arrays[0],
            no_vertices: arrays[1],
            small,
            small_target: targets[0],
            target: targets[1],
            contexts,
        })
    }

    /// Sets the picture of the cover `number`: `rgba` pixels of the size `w` by `h`.
    pub fn set_cover(&mut self, number: u64, (w, h): (u32, u32), rgba: &[u8]) -> Result<(), String> {
        let old = self.covers.get(&number).copied();
        let gl = &self.gl;
        let id = self.contexts.inside(|| {
            let id = old.unwrap_or_else(|| gl.texture(LINEAR_MIPMAP_LINEAR, LINEAR, CLAMP_TO_EDGE));
            gl.bind(0, id);
            gl.image((w, h), Some(rgba));
            // SAFETY: the scene's context is current.
            unsafe { (gl.generate_mipmap)(TEXTURE_2D) };
            id
        })?;
        self.covers.insert(number, id);
        Ok(())
    }

    /// Drops the picture of the cover `number`.
    pub fn forget_cover(&mut self, number: u64) -> Result<(), String> {
        let Some(id) = self.covers.remove(&number) else {
            return Ok(());
        };
        // SAFETY: the scene's context is current, and the texture was made in it by `set_cover`.
        self.contexts
            .inside(|| unsafe { (self.gl.delete_textures)(1, &id) })
    }

    /// Draws `frame` for a window of `w` by `h` pixels. The texture is the window's size.
    pub fn draw(&mut self, frame: &Frame, w: u32, h: u32) -> Result<&Texture<'tc>, String> {
        let size = (w.max(1), h.max(1));
        if self.picture.as_ref().is_none_or(|p| p.2 != size) {
            // The old one goes first: it may be as large as the screen.
            self.picture = None;
            let texture = self
                .creator
                .create_texture_static(PixelFormat::RGBA32, size.0, size.1)
                .map_err(|e| e.to_string())?;
            let number = opengl_number(&texture)?;
            self.picture = Some((texture, number, size));
        }
        let number = self.picture.as_ref().map_or(0, |p| p.1);
        // Takes `self` apart, because `resize` changes `small`.
        let Stage {
            contexts,
            gl,
            small,
            small_target,
            target,
            ..
        } = self;
        contexts.inside(|| {
            if small.window != size {
                resize(gl, small, *small_target, size)?;
            }
            attach(gl, *target, number, None)
        })??;
        self.contexts.inside(|| {
            self.draw_world(frame);
            self.draw_window(frame);
            // Going back to the renderer's context sends the picture off, so that one sees it whole.
            // SAFETY: the scene's context is current.
            let error = unsafe { (self.gl.get_error)() };
            debug_assert_eq!(error, 0, "OpenGL error {error:#x} in the scene");
        })?;
        self.picture
            .as_ref()
            .map(|p| &p.0)
            .ok_or_else(|| "no picture".into())
    }

    /// The camera's matrix for a picture that is `over` as large as the window.
    fn view(&self, frame: &Frame, over: (f32, f32)) -> M4 {
        let window = (self.small.window.0 as f32, self.small.window.1 as f32);
        mul(&lens(window, over), &rigid_inverse(&frame.camera))
    }

    fn put(&self, part: Part, at: &M4) {
        let range = self.models.range(part);
        self.gl.set(&self.world, c"model", at);
        // SAFETY: the scene's context is current and the range is within the buffer.
        unsafe { (self.gl.draw_arrays)(TRIANGLES, range.start as c_int, range.len() as c_int) };
    }

    /// The whole world, small.
    fn draw_world(&self, frame: &Frame) {
        let gl = &self.gl;
        let small = &self.small;
        let (w, h) = small.size;
        let pixel = small.pixel as f32;
        let window = (small.window.0 as f32, small.window.1 as f32);
        let light = &frame.light;
        let [top, middle, horizon, tile_a, tile_b, sea] = frame.tones;

        // SAFETY (here and below): the scene's context is current and these take plain numbers.
        unsafe {
            (gl.bind_framebuffer)(FRAMEBUFFER, self.small_target);
            (gl.viewport)(0, 0, w as c_int, h as c_int);
            (gl.disable)(BLEND);
            (gl.disable)(STENCIL_TEST);
            (gl.disable)(DEPTH_TEST);
            (gl.depth_mask)(1);
            (gl.clear)(COLOR_BUFFER_BIT | DEPTH_BUFFER_BIT | STENCIL_BUFFER_BIT);
            (gl.bind_vertex_array)(self.no_vertices);
        }
        gl.bind(0, self.clouds);
        gl.bind(1, self.land);
        let sky = &self.sky;
        gl.use_program(sky);
        gl.set(sky, c"clouds", 0);
        gl.set(sky, c"far_land", 1);
        gl.set(sky, c"turn", Turn(&frame.camera));
        let focal = FOCAL * (window.0 / 1920.0).min(window.1 / 1080.0);
        gl.set(
            sky,
            c"focus",
            [window.0 / 2.0, window.1 / 2.0, focal].map(|v| v / pixel),
        );
        for (name, colour) in [
            (c"top", top),
            (c"middle", middle),
            (c"horizon", horizon),
            (c"cloud", light.cloud),
            (c"cloud_line", light.cloud_line),
            (c"land_shade", light.land_shade),
            (c"land_sun", light.land_sun),
            (c"smoke", light.smoke),
        ] {
            gl.set(sky, name, colour);
        }
        gl.set(sky, c"volcanoes", paint::VOLCANOES.as_slice());
        gl.set(sky, c"time", frame.time);
        gl.set(sky, c"evening", frame.evening);
        gl.set(sky, c"words", frame.words);
        unsafe { (gl.draw_arrays)(TRIANGLES, 0, 3) };

        unsafe {
            (gl.enable)(DEPTH_TEST);
            (gl.depth_func)(LEQUAL);
            (gl.bind_vertex_array)(self.vertices);
        }
        let world = &self.world;
        gl.use_program(world);
        let over = (w as f32 * pixel / window.0, h as f32 * pixel / window.1);
        gl.set(world, c"view", &self.view(frame, over));
        for (name, colour) in [
            (c"eye", origin(&frame.camera)),
            (c"sun", frame.sun),
            (c"haze", horizon),
            (c"white", light.white),
            (c"foam", light.foam),
            (c"things", light.things),
            (c"tile_a", tile_a),
            (c"tile_b", tile_b),
            (c"sea", sea),
        ] {
            gl.set(world, name, colour);
        }
        gl.set(world, c"time", frame.time);
        gl.set(world, c"shadow", 0.0);
        gl.set(world, c"edge", 0.0);
        gl.set(world, c"tint", [0.0; 4]);
        for island in &frame.islands {
            self.draw_island(island);
        }
        self.draw_shadow(frame);
        for draw in &frame.list.draws {
            gl.set(world, c"edge", draw.edge);
            gl.set(world, c"tint", draw.tint);
            self.put(draw.part, &draw.at);
        }

        // The water comes last: what is in it shows through.
        unsafe {
            (gl.enable)(BLEND);
            // The edge numbers in the alpha stay what they are.
            (gl.blend_func_separate)(SRC_ALPHA, ONE_MINUS_SRC_ALPHA, ZERO, ONE);
        }
        gl.set(world, c"tint", [0.0; 4]);
        gl.set(world, c"edge", 0.0);
        for water in &frame.waters {
            let count = water.shores.len().min(SHORES);
            gl.set(world, c"shores", &water.shores[..count]);
            gl.set(world, c"shore_count", count as c_int);
            gl.set(world, c"open_sea", if water.open { 1.0 } else { 0.0 });
            gl.set(world, c"sea", water.colour);
            self.put(Part::Water, &mul(&shift_to(water.at), &scale(water.radius)));
        }
        unsafe { (gl.disable)(BLEND) };
    }

    fn draw_island(&self, island: &Island) {
        let (gl, world) = (&self.gl, &self.world);
        let [x, y, z] = island.at;
        let r = island.radius;
        gl.set(world, c"island", [x, y, z, r]);
        gl.set(world, c"tile_a", island.tones[3]);
        gl.set(world, c"tile_b", island.tones[4]);
        gl.set(world, c"sea", island.tones[5]);
        self.put(Part::Island, &mul(&shift_to(island.at), &stretch(r, 1.0, r)));
        if island.fall {
            gl.set(world, c"island", [x, y - WATER, z, POOL]);
            let fall = mul(&shift(x, y - 0.5, z), &stretch(POOL - 0.1, 12.0, POOL - 0.1));
            self.put(Part::Waterfall, &fall);
        }
    }

    /// The shark's shadow, darkening each pixel once.
    fn draw_shadow(&self, frame: &Frame) {
        let (gl, world) = (&self.gl, &self.world);
        let Some(shadow) = &frame.shadow else {
            return;
        };
        let [x, y, z] = shadow.island;
        // SAFETY: the scene's context is current and these take plain numbers.
        unsafe {
            (gl.enable)(BLEND);
            (gl.blend_func_separate)(SRC_ALPHA, ONE_MINUS_SRC_ALPHA, ZERO, ONE);
            (gl.enable)(STENCIL_TEST);
            (gl.stencil_func)(EQUAL, 0, 255);
            (gl.stencil_op)(KEEP, KEEP, INCR);
            (gl.depth_mask)(0);
        }
        gl.set(world, c"shadow", 1.0);
        gl.set(world, c"island", [x, y, z, shadow.radius]);
        gl.set(world, c"tile_b", shadow.colour);
        for draw in &frame.list.draws[..frame.shark] {
            self.put(draw.part, &mul(&shadow.flat, &draw.at));
        }
        gl.set(world, c"shadow", 0.0);
        unsafe {
            (gl.disable)(STENCIL_TEST);
            (gl.disable)(BLEND);
            (gl.depth_mask)(1);
        }
    }

    /// The small picture in whole pixels, and the covers on top, at the window's resolution.
    fn draw_window(&self, frame: &Frame) {
        let gl = &self.gl;
        let small = &self.small;
        let (w, h) = small.window;
        // SAFETY: the scene's context is current and these take plain numbers.
        unsafe {
            (gl.bind_framebuffer)(FRAMEBUFFER, self.target);
            (gl.viewport)(0, 0, w as c_int, h as c_int);
            (gl.disable)(DEPTH_TEST);
            (gl.bind_vertex_array)(self.no_vertices);
        }
        gl.bind(1, small.depth);
        gl.bind(0, small.colour);
        for program in [&self.blit, &self.card] {
            gl.use_program(program);
            gl.set(program, c"small_depth", 1);
            gl.set(program, c"pixel", small.pixel as f32);
            gl.set(program, c"height", h as f32);
        }
        gl.use_program(&self.blit);
        gl.set(&self.blit, c"small", 0);
        unsafe {
            (gl.draw_arrays)(TRIANGLES, 0, 3);
            (gl.enable)(BLEND);
            (gl.blend_func_separate)(SRC_ALPHA, ONE_MINUS_SRC_ALPHA, ZERO, ONE);
        }
        let card = &self.card;
        gl.use_program(card);
        gl.set(card, c"cover", 0);
        gl.set(card, c"view", &self.view(frame, (1.0, 1.0)));
        for c in frame.cards.iter().filter(|_| !frame.veiled) {
            let Some(cover) = self.covers.get(&c.cover).copied() else {
                continue;
            };
            gl.bind(0, cover);
            gl.set(card, c"model", &c.at);
            gl.set(card, c"border", c.border);
            unsafe { (gl.draw_arrays)(TRIANGLE_STRIP, 0, 4) };
        }
        unsafe { (gl.disable)(BLEND) };
    }
}

impl Drop for Stage<'_> {
    fn drop(&mut self) {
        let mut textures = vec![self.clouds, self.land, self.small.colour, self.small.depth];
        textures.extend(self.covers.values());
        let gl = &self.gl;
        // Shared objects outlive the scene's context, so they are deleted one by one.
        let done = self.contexts.inside(|| {
            // SAFETY: everything was made by `new`, `resize` and `set_cover` in this context.
            unsafe {
                (gl.delete_textures)(textures.len() as c_int, textures.as_ptr());
                (gl.delete_buffers)(1, &self.corners);
                (gl.delete_vertex_arrays)(2, [self.vertices, self.no_vertices].as_ptr());
                (gl.delete_framebuffers)(2, [self.small_target, self.target].as_ptr());
                for program in [&self.sky, &self.world, &self.blit, &self.card] {
                    (gl.delete_program)(program.id);
                }
            }
        });
        if let Err(e) = done {
            eprintln!("panthalassa: {e}");
        }
    }
}

/// Makes `texture` what is drawn into through `target`, with `depth` if there is one.
fn attach(gl: &Gl, target: u32, texture: u32, depth: Option<u32>) -> Result<(), String> {
    // SAFETY: the scene's context is current and the textures are alive.
    let status = unsafe {
        (gl.bind_framebuffer)(FRAMEBUFFER, target);
        (gl.framebuffer_texture_2d)(FRAMEBUFFER, COLOR_ATTACHMENT0, TEXTURE_2D, texture, 0);
        if let Some(depth) = depth {
            (gl.framebuffer_texture_2d)(FRAMEBUFFER, DEPTH_STENCIL_ATTACHMENT, TEXTURE_2D, depth, 0);
        }
        (gl.check_framebuffer_status)(FRAMEBUFFER)
    };
    if status == FRAMEBUFFER_COMPLETE {
        Ok(())
    } else {
        Err(format!("OpenGL can't draw the scene's picture ({status:#x})"))
    }
}

/// Fits the small picture to a window of `size`.
fn resize(gl: &Gl, small: &mut Small, target: u32, size: (u32, u32)) -> Result<(), String> {
    let (pixel, (w, h)) = small_size(size.0, size.1);
    gl.bind(0, small.colour);
    gl.image((w, h), None);
    gl.bind(0, small.depth);
    // SAFETY: the scene's context is current; the texture is made empty.
    unsafe {
        (gl.tex_image_2d)(
            TEXTURE_2D,
            0,
            DEPTH24_STENCIL8,
            w as c_int,
            h as c_int,
            0,
            DEPTH_STENCIL,
            UNSIGNED_INT_24_8,
            ptr::null(),
        );
    }
    attach(gl, target, small.colour, Some(small.depth))?;
    small.window = size;
    small.size = (w, h);
    small.pixel = pixel;
    Ok(())
}

/// OpenGL's own number for a texture of the `opengl` renderer.
fn opengl_number(texture: &Texture<'_>) -> Result<u32, String> {
    // SAFETY: the texture is alive; missing properties read as 0.
    let (number, target) = unsafe {
        let p = SDL_GetTextureProperties(texture.raw());
        (
            SDL_GetNumberProperty(p, SDL_PROP_TEXTURE_OPENGL_TEXTURE_NUMBER, 0),
            SDL_GetNumberProperty(p, SDL_PROP_TEXTURE_OPENGL_TEXTURE_TARGET_NUMBER, 0),
        )
    };
    if number > 0 && target == i64::from(TEXTURE_2D) {
        Ok(number as u32)
    } else {
        Err("the renderer's textures aren't OpenGL's".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_pixels_are_whole_and_cover_the_window() {
        assert_eq!(small_size(1920, 1080), (4, (480, 270)));
        assert_eq!(small_size(1280, 800), (3, (427, 267)));
        assert_eq!(small_size(3840, 2160), (8, (480, 270)));
        assert_eq!(small_size(100, 80), (1, (100, 80)));
    }

    /// A small picture that hangs over the window's edge shows the same things in the same spots.
    #[test]
    fn a_picture_that_hangs_over_keeps_its_scale() {
        let window = (1280.0, 800.0);
        let over = (1281.0 / 1280.0, 801.0 / 800.0);
        let spot = |m: &M4, size: (f32, f32)| {
            let p = [1.0, 0.5, -4.0];
            let w = -p[2];
            let q = at(m, p);
            [(q[0] / w + 1.0) / 2.0 * size.0, (q[1] / w + 1.0) / 2.0 * size.1]
        };
        let a = spot(&lens(window, (1.0, 1.0)), window);
        let b = spot(&lens(window, over), (1281.0, 801.0));
        assert!(
            (a[0] - b[0]).abs() < 0.01 && (a[1] - b[1]).abs() < 0.01,
            "{a:?} {b:?}"
        );
    }
}
