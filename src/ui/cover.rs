//! The tall Game cover used by Shelves and grids: the Game's Artwork (FR-ART-1), or until it arrives and
//! for Games without any (FR-ART-3), a plain card in the System's colour with the Display Title.

use super::Rect;
use super::gfx::Gfx;
use super::theme::Colour;
use crate::artwork::Art;
use crate::library::db::GameRow;
use crate::systems;

/// Space between neighbouring covers.
pub const COVER_GAP: f32 = 28.0;

const ELLIPSIS: char = '…';

/// Draws `game`'s cover in the Checker Bay look, without anything round it: its Artwork, or a plain
/// cover while there is none.
pub fn draw_bay(gfx: &mut Gfx<'_>, r: Rect, game: &GameRow, art: &Art) {
    if let Art::Ready(picture) = art
        && gfx.picture_opacity(picture.id) >= 1.0
    {
        gfx.draw_picture(picture, r, 0.0);
        return;
    }
    let colour = Colour::hex(systems::by_id(&game.system).map_or(0x5B6477, |s| s.colour));
    super::bay::plain_cover(gfx, r, &game.title, "", colour);
    if let Art::Ready(picture) = art {
        gfx.draw_picture(picture, r, 0.0);
    }
}

/// Whether a grid shows the chosen Game's Playtime (FR-UI-8), chosen in Settings → Display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShowPlaytime {
    Off,
    /// In a System's grid and "See all"; Home's box about the chosen Game always says it.
    #[default]
    Grids,
}

impl ShowPlaytime {
    pub const ALL: [ShowPlaytime; 2] = [ShowPlaytime::Off, ShowPlaytime::Grids];

    /// The name the library's `settings` table stores it under.
    pub fn id(self) -> &'static str {
        match self {
            ShowPlaytime::Off => "off",
            ShowPlaytime::Grids => "grids",
        }
    }

    pub fn from_id(id: &str) -> Option<ShowPlaytime> {
        ShowPlaytime::ALL.into_iter().find(|s| s.id() == id)
    }

    /// The label its Settings row shows.
    pub fn label(self) -> &'static str {
        match self {
            ShowPlaytime::Off => "Off",
            ShowPlaytime::Grids => "On",
        }
    }

    /// The other choice.
    pub fn other(self) -> ShowPlaytime {
        match self {
            ShowPlaytime::Off => ShowPlaytime::Grids,
            ShowPlaytime::Grids => ShowPlaytime::Off,
        }
    }
}

/// Whether a grid says the chosen Game's Playtime (FR-UI-8): where `setting` allows it, and only for a
/// Game played for at least a minute.
pub fn shows_playtime(setting: ShowPlaytime, secs: u64) -> bool {
    setting == ShowPlaytime::Grids && secs >= 60
}

/// Wraps `text` at spaces into at most `max_lines` lines no wider than `max_w`, as `measure`
/// reports widths. A word too wide for a line, and the last line when text is left over, end in
/// an ellipsis.
pub fn fit_lines(
    text: &str,
    max_w: f32,
    max_lines: usize,
    mut measure: impl FnMut(&str) -> f32,
) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let candidate = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if measure(&candidate) <= max_w {
            line = candidate;
            continue;
        }
        if !line.is_empty() {
            lines.push(std::mem::take(&mut line));
        }
        if measure(word) <= max_w {
            line = word.to_owned();
        } else {
            lines.push(ellipsize(word, max_w, &mut measure));
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    if lines.len() > max_lines {
        lines.truncate(max_lines);
        let last = lines.pop().unwrap_or_default();
        lines.push(with_ellipsis(&last, max_w, &mut measure));
    }
    lines
}

/// `text` if it fits in `max_w`, else its longest prefix that fits with an ellipsis added.
pub fn ellipsize(text: &str, max_w: f32, mut measure: impl FnMut(&str) -> f32) -> String {
    if measure(text) <= max_w {
        return text.to_owned();
    }
    with_ellipsis(text, max_w, &mut measure)
}

/// The longest prefix of `text` that fits in `max_w` with an ellipsis added, always ending in one.
fn with_ellipsis(text: &str, max_w: f32, measure: &mut impl FnMut(&str) -> f32) -> String {
    let ends: Vec<usize> = text
        .char_indices()
        .map(|(i, _)| i)
        .skip(1)
        .chain([text.len()])
        .collect();
    let fitted = |end: usize| format!("{}{ELLIPSIS}", text[..end].trim_end());
    // Binary search for the longest prefix that fits: widths only grow with length.
    let (mut lo, mut hi) = (0, ends.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if measure(&fitted(ends[mid - 1])) <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    match lo {
        0 => ELLIPSIS.to_string(),
        n => fitted(ends[n - 1]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every character is 10 wide.
    fn mono(s: &str) -> f32 {
        s.chars().count() as f32 * 10.0
    }

    #[test]
    fn short_titles_stay_on_one_line() {
        assert_eq!(fit_lines("Persona 4", 150.0, 3, mono), ["Persona 4"]);
    }

    #[test]
    fn titles_wrap_at_spaces() {
        assert_eq!(
            fit_lines("Kirby Planet Robobot", 150.0, 3, mono),
            ["Kirby Planet", "Robobot"]
        );
    }

    #[test]
    fn titles_longer_than_the_lines_end_in_an_ellipsis() {
        let lines = fit_lines("Monster Hunter Freedom Unite Portable Edition", 100.0, 3, mono);
        assert_eq!(lines, ["Monster", "Hunter", "Freedom…"]);
        assert!(lines.iter().all(|l| mono(l) <= 100.0));
    }

    #[test]
    fn a_word_wider_than_a_line_is_cut_with_an_ellipsis() {
        let lines = fit_lines("Supercalifragilistic Kart", 100.0, 3, mono);
        assert_eq!(lines, ["Supercali…", "Kart"]);
    }

    #[test]
    fn ellipsize_keeps_what_fits() {
        assert_eq!(ellipsize("GAMECUBE", 80.0, mono), "GAMECUBE");
        assert_eq!(ellipsize("GAMECUBE", 50.0, mono), "GAME…");
        assert_eq!(ellipsize("Pokémon", 40.0, mono), "Pok…");
        assert_eq!(ellipsize("GAMECUBE", 5.0, mono), "…");
    }

    #[test]
    fn playtime_shows_in_a_grid_unless_off_and_from_a_minute_on() {
        assert!(!shows_playtime(ShowPlaytime::Off, 3600));
        assert!(!shows_playtime(ShowPlaytime::Grids, 0));
        assert!(!shows_playtime(ShowPlaytime::Grids, 59));
        assert!(shows_playtime(ShowPlaytime::Grids, 60));
    }
}
