//! Settings → BIOS (US-28), after `screen_settings_bios` in `design/generate_mockups.py`: a compact
//! table of every System in System Order and its BIOS status, using the same check as launching
//! (FR-EMB-12). The rows have no action: the section can be entered only to move down the table.

use std::path::Path;

use super::{Row, Section};
use crate::cores::{self, BiosRule};
use crate::ctx::Ctx;
use crate::emulators;
use crate::screens::home::tilde;
use crate::systems::{Kind, SYSTEMS, System};
use crate::ui::lcd::{Icon, Lcd};

/// The Missing text for `rule`: what to put where, in its System's words. A test keeps it asking
/// for the same files as launching's message (`launch::missing_bios_message`).
fn missing_text(rule: &BiosRule, games_root: &Path) -> String {
    let dir = tilde(&rule.dir(games_root), dirs::home_dir().as_deref());
    format!("Put {} in {dir}/", rule.wording.ask_for)
}

/// One System's BIOS status.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Status {
    /// The accepted file that was found, named as on disk.
    Found(String),
    /// Its Core needs a BIOS and none is there: what to put where.
    Missing(String),
    /// Its Core plays without one, and plays more Games with one that isn't all there: what to
    /// put where (the DS's, issue #42).
    Optional(String),
    NotNeeded,
    /// An External System: its Standalone Emulator's name.
    Handled(&'static str),
    /// An Upcoming System: nothing plays it yet, so nothing needs a BIOS for it yet.
    Upcoming,
}

impl Status {
    fn of(system: &System, ctx: &Ctx) -> Status {
        if system.kind == Kind::Upcoming {
            return Status::Upcoming;
        }
        if system.kind == Kind::External
            && let Some(emulator) = emulators::for_system(system)
        {
            return Status::Handled(emulator.name);
        }
        if cores::for_system(system).is_some_and(|core| std::ptr::eq(core, &cores::MELONDS_DS)) {
            return Status::of_ds(&ctx.games_root);
        }
        if cores::for_system(system).is_some_and(|core| std::ptr::eq(core, &cores::SWIGINO)) {
            return Status::of_switch(&ctx.games_root);
        }
        match cores::for_system(system).and_then(|core| core.bios) {
            Some(rule) => match rule.found(&ctx.games_root) {
                Some(file) => Status::Found(file),
                None => Status::Missing(missing_text(rule, &ctx.games_root)),
            },
            None => Status::NotNeeded,
        }
    }

    /// Switch's: the player's keys, which only encrypted Games need (homebrew runs without).
    fn of_switch(games_root: &Path) -> Status {
        let rule = &cores::SWITCH_KEYS;
        match rule.found(games_root) {
            Some(file) => Status::Found(file),
            None => {
                let dir = tilde(&rule.dir(games_root), dirs::home_dir().as_deref());
                Status::Optional(format!("For some Games, put {} in {dir}/", rule.wording.ask_for))
            }
        }
    }

    /// The DS's: its own BIOS and firmware found, or which of them to put where.
    fn of_ds(games_root: &Path) -> Status {
        let missing = cores::missing_ds_sysfiles(games_root);
        if missing.is_empty() {
            return Status::Found(cores::DS_SYSFILES.join(", "));
        }
        // One that is there counts as missing for its size, so it says so.
        let bios = games_root.join("bios");
        let missing: Vec<String> = missing
            .into_iter()
            .map(|name| match bios.join(name).is_file() {
                true => format!("{name} (the one there is the wrong size)"),
                false => name.to_owned(),
            })
            .collect();
        let names = match missing.as_slice() {
            [one] => one.clone(),
            [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
            [] => unreachable!(),
        };
        let dir = tilde(&bios, dirs::home_dir().as_deref());
        Status::Optional(format!("For some Games, put {names} in {dir}/"))
    }

    /// The System's row: its status in a word, and what to do about it or what was found.
    fn row(&self, name: &'static str) -> Row {
        let row = Row::new(name).inert();
        let row = match self {
            Status::Found(file) => row.value("Found").sub(file.clone()),
            Status::Missing(text) => row.value("Missing").sub(text.clone()).sub_lines(2).warn(),
            Status::Optional(text) => row.value("Optional").sub(text.clone()).sub_lines(2),
            Status::NotNeeded => row.value("Not needed"),
            Status::Handled(emulator) => row.value(format!("In {emulator}")),
            Status::Upcoming => row.value("Not playable yet"),
        };
        let icon = match self {
            Status::Missing(_) | Status::Optional(_) => Icon::Chip,
            _ => Icon::Tick,
        };
        let word = row.value.clone().unwrap_or_default();
        row.lcd(Lcd::icon(icon, word, name))
    }
}

#[derive(Default)]
pub struct Bios {
    /// Every System's status as of the last time the section was shown.
    statuses: Option<Vec<Status>>,
}

impl Bios {
    fn statuses(&mut self, ctx: &Ctx) -> &[Status] {
        self.statuses
            .get_or_insert_with(|| SYSTEMS.iter().map(|s| Status::of(s, ctx)).collect())
    }
}

impl Section for Bios {
    fn name(&self) -> &'static str {
        "BIOS"
    }

    fn lcd(&self, _: &Ctx) -> Lcd {
        Lcd::icon(Icon::Chip, "BIOS", "")
    }

    fn rows(&mut self, ctx: &Ctx) -> Vec<Row> {
        let statuses = self.statuses(ctx);
        SYSTEMS
            .iter()
            .zip(statuses)
            .map(|(system, status)| status.row(system.name))
            .collect()
    }

    fn shown(&mut self, _ctx: &Ctx) {
        self.statuses = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::settings::{Focus, Settings};
    use crate::ui::input::{Action, Input};
    use crate::ui::nav::{Hint, Screen, Transition};
    use std::fs;

    /// A Ctx on a temporary Games Root with an empty `bios/` folder.
    fn world() -> (tempfile::TempDir, Ctx) {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = Ctx::empty();
        ctx.games_root = dir.path().join("Games");
        fs::create_dir_all(ctx.games_root.join("bios")).unwrap();
        (dir, ctx)
    }

    fn value(rows: &[Row], id: &str) -> String {
        let i = SYSTEMS.iter().position(|s| s.id == id).unwrap();
        let (value, sub) = (rows[i].value.clone().unwrap(), rows[i].sub.as_deref());
        sub.map_or(value.clone(), |sub| format!("{value}: {sub}"))
    }

    /// The `scph….bin` names in `text`, sorted.
    fn bios_names(text: &str) -> Vec<String> {
        let mut names: Vec<_> = text
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '.'))
            .filter(|w| w.starts_with("scph"))
            .map(|w| w.trim_end_matches('.').to_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn there_is_one_row_per_system_in_system_order_and_none_has_an_action() {
        let (_dir, ctx) = world();
        let rows = Bios::default().rows(&ctx);
        let labels: Vec<_> = rows.iter().map(|r| r.label).collect();
        let names: Vec<_> = SYSTEMS.iter().map(|s| s.name).collect();
        assert_eq!((rows.len(), labels), (19, names));
        assert!(rows.iter().all(|r| r.inert));
    }

    #[test]
    fn each_kind_of_status() {
        let (_dir, ctx) = world();
        let rows = Bios::default().rows(&ctx);
        let bios = ctx.games_root.join("bios");
        let dir = tilde(&bios, dirs::home_dir().as_deref());
        let missing = format!("Missing: Put scph5500.bin, scph5501.bin or scph5502.bin in {dir}/");
        assert_eq!(value(&rows, "ps1"), missing);
        for id in [
            "nes", "gb", "snes", "n64", "gbc", "gba", "gc", "wii", "3ds", "psp",
        ] {
            assert_eq!(value(&rows, id), "Not needed", "{id}");
        }
        assert_eq!(
            value(&rows, "nds"),
            format!("Optional: For some Games, put bios7.bin, bios9.bin and firmware.bin in {dir}/")
        );
        assert_eq!(value(&rows, "wiiu"), "In Cemu");
        for id in ["switch2", "ps5"] {
            assert_eq!(value(&rows, id), "Not playable yet", "{id}");
        }
        assert_eq!(
            value(&rows, "ps2"),
            format!("Missing: Put your own BIOS dump, any file name, in {dir}/pcsx2/bios/")
        );
    }

    #[test]
    fn found_names_the_file_actually_there() {
        let (_dir, ctx) = world();
        fs::write(ctx.games_root.join("bios/SCPH5502.BIN"), b"x").unwrap();
        assert_eq!(value(&Bios::default().rows(&ctx), "ps1"), "Found: SCPH5502.BIN");
        let ps2 = ctx.games_root.join("bios/pcsx2/bios");
        fs::create_dir_all(&ps2).unwrap();
        fs::File::create(ps2.join("My PS2.bin"))
            .unwrap()
            .set_len(4 << 20)
            .unwrap();
        assert_eq!(value(&Bios::default().rows(&ctx), "ps2"), "Found: My PS2.bin");
    }

    /// #42: the DS's own BIOS and firmware are optional; the row names the ones still missing, by
    /// their exact names, and says Found once all three are there.
    #[test]
    fn the_ds_asks_for_its_missing_files_until_all_three_are_there() {
        let (_dir, ctx) = world();
        let bios = ctx.games_root.join("bios");
        let dir = tilde(&bios, dirs::home_dir().as_deref());
        let file = |name: &str, len| fs::File::create(bios.join(name)).unwrap().set_len(len).unwrap();
        file("bios7.bin", 16_384);
        file("BIOS9.BIN", 4_096);
        assert_eq!(
            value(&Bios::default().rows(&ctx), "nds"),
            format!("Optional: For some Games, put bios9.bin and firmware.bin in {dir}/"),
            "melonDS DS opens them by exact name"
        );
        file("bios9.bin", 4_096);
        file("firmware.bin", 1);
        assert_eq!(
            value(&Bios::default().rows(&ctx), "nds"),
            format!("Optional: For some Games, put firmware.bin (the one there is the wrong size) in {dir}/"),
            "a file of a size the Core refuses doesn't count, and the row says why"
        );
        file("firmware.bin", 262_144);
        assert_eq!(
            value(&Bios::default().rows(&ctx), "nds"),
            "Found: bios7.bin, bios9.bin, firmware.bin"
        );
    }

    #[test]
    fn missing_asks_for_the_same_files_as_launching_does() {
        let (_dir, ctx) = world();
        let launch = crate::launch::missing_bios_message(&ctx.games_root, &cores::PS1_BIOS);
        let names = bios_names(&value(&Bios::default().rows(&ctx), "ps1"));
        assert_eq!(names, ["scph5500.bin", "scph5501.bin", "scph5502.bin"]);
        assert_eq!(names, bios_names(&launch));
    }

    #[test]
    fn the_ps2_bios_is_asked_for_in_its_sub_folder() {
        let root = Path::new("/srv/Games");
        assert_eq!(
            missing_text(&cores::PS2_BIOS, root),
            "Put your own BIOS dump, any file name, in /srv/Games/bios/pcsx2/bios/"
        );
    }

    fn act(s: &mut Settings, ctx: &mut Ctx, actions: &[Action]) -> Transition {
        let mut last = Transition::None;
        for &action in actions {
            last = s.handle(Input::Action(action), ctx);
        }
        last
    }

    #[test]
    fn the_section_rechecks_when_shown_and_its_rows_only_move_the_focus() {
        let (_dir, mut ctx) = world();
        let ctx = &mut ctx;
        let mut s = Settings::new();
        act(&mut s, ctx, &[Action::Down, Action::Down, Action::Right]);
        assert_eq!((s.section(), s.focus()), ("BIOS", Focus::Rows));
        assert_eq!(s.hints(), [Hint::new(&[Action::Back], "Back")]);
        let ps1 = SYSTEMS.iter().position(|s| s.id == "ps1").unwrap();
        act(&mut s, ctx, &vec![Action::Down; ps1]);
        assert!(matches!(act(&mut s, ctx, &[Action::Confirm]), Transition::None));
        assert_eq!((s.focus(), s.row()), (Focus::Rows, ps1), "Confirm does nothing");

        fs::write(ctx.games_root.join("bios/scph5501.bin"), b"x").unwrap();
        act(&mut s, ctx, &[Action::Down]);
        assert!(
            value(&s.rows, "ps1").starts_with("Missing"),
            "not re-checked every frame"
        );
        act(
            &mut s,
            ctx,
            &[Action::Left, Action::Down, Action::Up, Action::Right],
        );
        assert_eq!(s.section(), "BIOS");
        assert_eq!(
            value(&s.rows, "ps1"),
            "Found: scph5501.bin",
            "re-checked when shown"
        );
        assert_eq!(s.hints(), [Hint::new(&[Action::Back], "Back")]);
    }
}
