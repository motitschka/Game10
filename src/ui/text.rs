//! Fonts: the look's own, built into the app, and Adwaita Sans found through fontconfig, one SDL_ttf
//! face per weight and size.
//!
//! Adwaita Sans is a variable font. SDL_ttf 3.2 has no variation API, but FreeType opens a named
//! instance (SemiBold, Bold, ...) when the face index carries it in its upper bits, and fontconfig
//! reports exactly that index for a family and weight. So each weight is opened as fontconfig's
//! (file, index) match, which also works for families shipped as one file per weight.
//!
//! The Checker Bay look's two families are built into the app instead, cut down to Latin letters
//! (`assets/fonts`). A character they lack is drawn by the system's font, or by any font
//! fontconfig finds for Japanese, so every Display Title stays readable.

use std::collections::HashMap;
use std::ffi::CString;
use std::path::PathBuf;
use std::process::Command;

use sdl3::surface::Surface;
use sdl3::sys::iostream::SDL_IOFromConstMem;
use sdl3::sys::pixels::SDL_Color;
use sdl3::sys::properties::{
    SDL_CreateProperties, SDL_DestroyProperties, SDL_PropertiesID, SDL_SetBooleanProperty,
    SDL_SetFloatProperty, SDL_SetNumberProperty, SDL_SetPointerProperty, SDL_SetStringProperty,
};
use sdl3::ttf::Sdl3TtfContext;
use sdl3::ttf::sys as ttf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Weight {
    Regular,
    Medium,
    SemiBold,
    Bold,
    ExtraBold,
}

impl Weight {
    const ALL: [Weight; 5] = [
        Weight::Regular,
        Weight::Medium,
        Weight::SemiBold,
        Weight::Bold,
        Weight::ExtraBold,
    ];

    /// The fontconfig weight name.
    fn fc_name(self) -> &'static str {
        match self {
            Weight::Regular => "regular",
            Weight::Medium => "medium",
            Weight::SemiBold => "semibold",
            Weight::Bold => "bold",
            Weight::ExtraBold => "extrabold",
        }
    }
}

/// Which lettering a text is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    /// The font found through fontconfig: Adwaita Sans, or the system's sans-serif font.
    System,
    /// Gabarito, for the words of the Checker Bay look, in every weight.
    Gabarito,
    /// M PLUS Rounded 1c, for its names. It is always ExtraBold.
    Rounded,
}

impl Family {
    /// The font built into the app and the index of its face for `weight`; `None` for the
    /// system's.
    fn built_in(self, weight: Weight) -> Option<(&'static [u8], i64)> {
        match self {
            Family::System => None,
            Family::Gabarito => {
                // A variable font: its named instances are numbered in the upper 16 bits, the first
                // of which is the font's own weight, Regular.
                let instance = match weight {
                    Weight::Regular => 0,
                    Weight::Medium => 2,
                    Weight::SemiBold => 3,
                    Weight::Bold => 4,
                    Weight::ExtraBold => 5,
                };
                let ttf = include_bytes!("../../assets/fonts/Gabarito-latin.ttf");
                Some((ttf, instance << 16))
            }
            Family::Rounded => {
                let ttf = include_bytes!("../../assets/fonts/MPLUSRounded1c-ExtraBold-latin.ttf");
                Some((ttf, 0))
            }
        }
    }
}

/// A font file and face index (named instance in the upper 16 bits).
#[derive(Debug, Clone, PartialEq, Eq)]
struct FaceSource {
    file: PathBuf,
    index: i64,
}

/// Runs `fc-match` for `pattern`, returning the matched (family, file, index).
fn fc_match(pattern: &str) -> Option<(String, FaceSource)> {
    let out = Command::new("fc-match")
        .args(["-f", "%{family[0]}\t%{file}\t%{index}", pattern])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let mut parts = text.split('\t');
    let family = parts.next()?.to_owned();
    let file = PathBuf::from(parts.next()?);
    let index = parts.next()?.trim().parse().unwrap_or(0);
    (file.is_file()).then_some((family, FaceSource { file, index }))
}

/// Finds Adwaita Sans, falling back to the system's sans-serif font, at every weight.
fn find_faces() -> Result<HashMap<Weight, FaceSource>, String> {
    let family = match fc_match("Adwaita Sans") {
        Some((family, _)) if family == "Adwaita Sans" => family,
        _ => match fc_match("sans-serif") {
            Some((family, _)) => family,
            None => {
                return Err(
                    "Panthalassa needs a font: install Adwaita Sans (or any sans-serif font) \
                                and make sure fontconfig's fc-match is available."
                        .to_owned(),
                );
            }
        },
    };
    Weight::ALL
        .into_iter()
        .map(|w| {
            let (_, source) = fc_match(&format!("{family}:{}", w.fc_name()))
                .ok_or_else(|| format!("fc-match found no {} face of {family}", w.fc_name()))?;
            Ok((w, source))
        })
        .collect()
}

/// An open SDL_ttf face at one size.
pub struct Face {
    raw: *mut ttf::TTF_Font,
    ascent: i32,
    /// The faces SDL_ttf takes the characters this one lacks from, open for as long as it is.
    fallbacks: Vec<Face>,
}

impl Face {
    fn open(source: &FaceSource, size: f32) -> Result<Face, String> {
        let file = CString::new(source.file.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
        // SAFETY: the property set is alive, and SDL copies the string.
        let set_source = |props| unsafe {
            SDL_SetStringProperty(props, ttf::TTF_PROP_FONT_CREATE_FILENAME_STRING, file.as_ptr());
        };
        Face::open_with(set_source, source.index, size)
            .map_err(|e| format!("Can't open {}: {e}", source.file.display()))
    }

    /// Opens a font built into the app.
    fn open_built_in(ttf: &'static [u8], index: i64, size: f32) -> Result<Face, String> {
        // SAFETY: the property set is alive. The stream reads bytes that live as long as the app;
        // the font owns the stream and closes it.
        let set_source = |props| unsafe {
            let stream = SDL_IOFromConstMem(ttf.as_ptr().cast(), ttf.len());
            SDL_SetPointerProperty(props, ttf::TTF_PROP_FONT_CREATE_IOSTREAM_POINTER, stream.cast());
            SDL_SetBooleanProperty(props, ttf::TTF_PROP_FONT_CREATE_IOSTREAM_AUTOCLOSE_BOOLEAN, true);
        };
        Face::open_with(set_source, index, size).map_err(|e| format!("Can't open a built-in font: {e}"))
    }

    /// Opens face `index` of the font that `set_source` names in a property set.
    fn open_with(set_source: impl FnOnce(SDL_PropertiesID), index: i64, size: f32) -> Result<Face, String> {
        // SAFETY: plain SDL property and SDL_ttf calls on values that outlive them; the property set
        // is destroyed once the font has been created from it.
        unsafe {
            let props = SDL_CreateProperties();
            set_source(props);
            SDL_SetNumberProperty(props, ttf::TTF_PROP_FONT_CREATE_FACE_NUMBER, index);
            SDL_SetFloatProperty(props, ttf::TTF_PROP_FONT_CREATE_SIZE_FLOAT, size);
            let raw = ttf::TTF_OpenFontWithProperties(props);
            SDL_DestroyProperties(props);
            if raw.is_null() {
                return Err(sdl3::get_error().to_string());
            }
            Ok(Face {
                raw,
                ascent: ttf::TTF_GetFontAscent(raw),
                fallbacks: Vec::new(),
            })
        }
    }

    /// Takes the characters this face lacks from `fallback`, after the fallbacks it already has.
    fn add_fallback(&mut self, fallback: Face) {
        // SAFETY: both fonts are open. `self` keeps `fallback` open until after its own is closed.
        if unsafe { ttf::TTF_AddFallbackFont(self.raw, fallback.raw) } {
            self.fallbacks.push(fallback);
        }
    }

    /// Distance from the top of rendered text to its baseline.
    pub fn ascent(&self) -> i32 {
        self.ascent
    }

    /// Distance from the baseline down to the bottom of its lowest letters.
    pub fn descent(&self) -> i32 {
        // SAFETY: the font is open.
        -unsafe { ttf::TTF_GetFontDescent(self.raw) }
    }

    /// Renders `text` in white with alpha; colour comes from the texture's colour modulation.
    pub fn render(&self, text: &str) -> Result<Surface<'static>, String> {
        // SDL_ttf reads a length of 0 as "NUL-terminated", which an empty `&str` isn't.
        if text.is_empty() {
            return Err("there is no text to render".to_owned());
        }
        let white = SDL_Color {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        };
        // SAFETY: `self.raw` is an open font; the pointer and length describe `text`. SDL_ttf
        // returns a new surface that the `Surface` takes ownership of.
        unsafe {
            let surface = ttf::TTF_RenderText_Blended(self.raw, text.as_ptr().cast(), text.len(), white);
            if surface.is_null() {
                return Err(sdl3::get_error().to_string());
            }
            Ok(Surface::from_ll(surface))
        }
    }

    /// Width in pixels of `text` rendered by [`Face::render`], without rendering it.
    pub fn width(&self, text: &str) -> Result<i32, String> {
        // SDL_ttf reads a length of 0 as "NUL-terminated", which an empty `&str` isn't.
        if text.is_empty() {
            return Ok(0);
        }
        let (mut w, mut h) = (0, 0);
        // SAFETY: `self.raw` is an open font; the pointer and length describe `text`, and SDL_ttf
        // only writes the two locals.
        let ok =
            unsafe { ttf::TTF_GetStringSize(self.raw, text.as_ptr().cast(), text.len(), &mut w, &mut h) };
        if ok {
            Ok(w)
        } else {
            Err(sdl3::get_error().to_string())
        }
    }
}

impl Drop for Face {
    fn drop(&mut self) {
        // SAFETY: `raw` came from TTF_OpenFontWithProperties and is closed once. `Fonts` keeps the
        // SDL_ttf context alive until every face is dropped. The fallbacks close after it.
        unsafe { ttf::TTF_CloseFont(self.raw) }
    }
}

/// Every face in use, opened on first use per (family, weight, size).
pub struct Fonts {
    sources: HashMap<Weight, FaceSource>,
    /// Per weight, the fonts that draw what the built-in ones lack.
    fallbacks: HashMap<Weight, Vec<FaceSource>>,
    faces: HashMap<(Family, Weight, u16), Face>,
    // Declared last so SDL_ttf shuts down after the faces close.
    _ttf: Sdl3TtfContext,
}

impl Fonts {
    pub fn new() -> Result<Fonts, String> {
        let sources = find_faces()?;
        let ttf = sdl3::ttf::init().map_err(|e| format!("Can't start SDL_ttf: {e}"))?;
        Ok(Fonts {
            sources,
            fallbacks: HashMap::new(),
            faces: HashMap::new(),
            _ttf: ttf,
        })
    }

    pub fn face(&mut self, family: Family, weight: Weight, size: u16) -> Result<&Face, String> {
        // One face, whatever the weight asked for.
        let weight = if family == Family::Rounded {
            Weight::ExtraBold
        } else {
            weight
        };
        let key = (family, weight, size);
        if !self.faces.contains_key(&key) {
            let face = match family.built_in(weight) {
                None => Face::open(&self.sources[&weight], size as f32)?,
                Some((ttf, index)) => {
                    let mut face = Face::open_built_in(ttf, index, size as f32)?;
                    for source in self.fallbacks(weight) {
                        // One that can't be opened is left out.
                        match Face::open(source, size as f32) {
                            Ok(fallback) => face.add_fallback(fallback),
                            Err(e) => eprintln!("{e}"),
                        }
                    }
                    face
                }
            };
            self.faces.insert(key, face);
        }
        Ok(&self.faces[&key])
    }

    /// The fonts that draw the characters the built-in ones lack, best first: the system's, then
    /// one with Japanese.
    fn fallbacks(&mut self, weight: Weight) -> &[FaceSource] {
        let system = &self.sources[&weight];
        self.fallbacks.entry(weight).or_insert_with(|| {
            let pattern = format!("sans-serif:charset=3042 65e5:lang=ja:{}", weight.fc_name());
            let japanese = fc_match(&pattern).map(|(_, source)| source);
            let mut found = vec![system.clone()];
            found.extend(japanese.filter(|j| j != system));
            found
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` as `face` draws it: its size and pixels.
    fn drawn(face: &Face, text: &str) -> (u32, u32, Vec<u8>) {
        let surface = face.render(text).unwrap();
        (
            surface.width(),
            surface.height(),
            surface.with_lock(<[u8]>::to_vec),
        )
    }

    #[test]
    fn the_built_in_fonts_draw_latin_letters_in_their_weights() {
        let _serial = crate::libretro::tests::serial();
        let _ttf = sdl3::ttf::init().unwrap();
        let open = |family: Family, weight| {
            let (ttf, index) = family.built_in(weight).unwrap();
            Face::open_built_in(ttf, index, 48.0).unwrap()
        };
        let mut seen = Vec::new();
        for weight in Weight::ALL {
            let face = open(Family::Gabarito, weight);
            // U+FFFF is no character, so every font draws its missing-glyph box for it.
            assert!(drawn(&face, "é") != drawn(&face, "\u{ffff}"), "{weight:?}");
            let p = drawn(&face, "Pocket");
            assert!(!seen.contains(&p), "{weight:?} looks like another weight");
            seen.push(p);
        }
        let face = open(Family::Rounded, Weight::ExtraBold);
        assert!(drawn(&face, "é") != drawn(&face, "\u{ffff}"));
        assert!(!seen.contains(&drawn(&face, "Pocket")));
    }

    #[test]
    fn a_character_the_built_in_fonts_lack_is_drawn_by_another_font() {
        let _serial = crate::libretro::tests::serial();
        let mut fonts = Fonts::new().unwrap();
        for c in ['ő', '日', '→'] {
            let on_this_machine = fc_match(&format!("sans-serif:charset={:x}", u32::from(c)))
                .and_then(|(_, source)| Face::open(&source, 48.0).ok())
                // SAFETY: the font is open.
                .is_some_and(|f| unsafe { ttf::TTF_FontHasGlyph(f.raw, c.into()) });
            if !on_this_machine {
                eprintln!("skipped: no font on this machine has {c}");
                continue;
            }
            for family in [Family::Gabarito, Family::Rounded] {
                let face = fonts.face(family, Weight::ExtraBold, 48).unwrap();
                let text = c.to_string();
                assert!(drawn(face, &text) != drawn(face, "\u{ffff}"), "{c} is the box");
            }
        }
    }
}
