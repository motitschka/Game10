//! Which of swigino's save folders belong to one Switch Game, so Panthalassa can delete that Game's
//! In-game Saves and no other's. suyu keeps them in its NAND by application ID, and a Game file
//! keeps that ID in the encrypted header of its Program NCA, so finding it takes the
//! `header_key` from the owner's `prod.keys`.
//!
//! Only the headers are read (a Game file is many GB): the NSP's PFS0 or the XCI's HFS0 file
//! lists, then the first 0x400 bytes of each NCA, decrypted with AES-128-XTS (formats as
//! switchbrew documents them).

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use aes::Aes128;
use aes::cipher::{BlockDecrypt, BlockEncrypt, KeyInit};

/// The XTS data unit of an NCA header.
const SECTOR: usize = 0x200;
/// Content type of the NCA that holds the Game's code, and its program ID.
const PROGRAM: u8 = 0;
/// Content types of the NCAs an add-on (DLC) is made of: its description, and its data.
const META: u8 = 1;
const PUBLIC_DATA: u8 = 5;
/// The bit an add-on's ID has on top of its application's, under a number counting up from 1.
const ADD_ON: u64 = 0x1000;
/// The bit an update's program ID has on top of its application's.
const UPDATE: u64 = 0x800;
/// The low bits an application ID never has. A multi-program Game's further programs count up in
/// them from the application's ID.
const PROGRAM_BITS: u64 = 0x1FFF;
/// Limits on a PFS0 or HFS0 file list, far above any real Game's, so that a malformed header
/// can't make Panthalassa allocate gigabytes.
const MAX_FILES: usize = 0x1000;
const MAX_STRINGS: usize = 0x10_0000;
/// The longest file name in such a list. Every entry may name the same text, so without this limit
/// a small file could make Panthalassa copy the names of all of them together, gigabytes.
const MAX_NAME: usize = 0x100;

/// What a Switch file holds, as its content headers say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Contents {
    /// Something to start, with its application ID when the file names exactly one. Also every file
    /// that isn't an update or an add-on for sure.
    Game(Option<u64>),
    /// Nothing but an update of this application: every Program NCA in it is the update's.
    Update(u64),
    /// Nothing but add-on content (DLC), which has no Program NCA.
    AddOn,
}

/// The player's `header_key`, read once for many files. No `Debug`: it holds the key.
pub struct Keys(Xts);

impl Keys {
    pub fn read(prod_keys: &Path) -> Result<Keys, String> {
        header_key(prod_keys).map(Keys)
    }
}

/// What the `.nsp` or `.xci` at `file` holds. Any other kind of file is a Game without an ID.
pub fn contents(file: &Path, keys: &Keys) -> Result<Contents, String> {
    let Some(xci) = is_xci(file) else {
        return Ok(Contents::Game(None));
    };
    let ncas = nca_headers(file, xci, &keys.0)?;
    let mut programs = ncas.iter().filter(|n| n.content_type == PROGRAM).map(|n| n.id);
    if let Some(first) = programs.next() {
        let base = first & !PROGRAM_BITS;
        let updates = |id: u64| id & (UPDATE | ADD_ON) == UPDATE && id & !PROGRAM_BITS == base;
        if base != 0 && updates(first) && programs.all(updates) {
            return Ok(Contents::Update(base));
        }
    } else if ncas.iter().any(|n| n.content_type == PUBLIC_DATA)
        && ncas
            .iter()
            .all(|n| n.content_type == META || (n.content_type == PUBLIC_DATA && n.id & ADD_ON != 0))
    {
        return Ok(Contents::AddOn);
    }
    Ok(Contents::Game(application(&ncas)))
}

/// The application ID of the Switch Game file at `game`, read from its content headers with the
/// `header_key` in `prod_keys`: the program ID it boots, without the update bit. `None` for homebrew
/// (`.nro`, whose saves live on the emulated SD card), for other kinds of file, and when the file
/// doesn't hold exactly one application, since the caller deletes what this names. The error names the file and the
/// problem, and never holds the key.
pub fn application_id(game: &Path, prod_keys: &Path) -> Result<Option<u64>, String> {
    let Some(xci) = is_xci(game) else { return Ok(None) };
    let key = header_key(prod_keys)?;
    Ok(application(&nca_headers(game, xci, &key)?))
}

/// Whether `file` is an `.xci` rather than an `.nsp`; `None` for any other kind of file.
fn is_xci(file: &Path) -> Option<bool> {
    match file.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "nsp" => Some(false),
        "xci" => Some(true),
        _ => None,
    }
}

/// An NCA's content type and program ID.
struct Nca {
    content_type: u8,
    id: u64,
}

/// The headers of every NCA in the Game file at `game`.
fn nca_headers(game: &Path, xci: bool, key: &Xts) -> Result<Vec<Nca>, String> {
    let file = File::open(game).map_err(|e| format!("Can't open {}: {e}", game.display()))?;
    let mut game = GameFile { file, path: game };
    let ncas = if xci {
        game.xci_ncas()?
    } else {
        game.file_list(0, b"PFS0", 0x18)?
    };
    game.headers(key, &ncas)
}

/// The application ID from the Program NCAs among `ncas`. suyu boots the lowest program ID and
/// saves under it, so the others must be further programs or updates of that one; with a second
/// application, or an ID no application has, the answer is `None`.
fn application(ncas: &[Nca]) -> Option<u64> {
    let programs = ncas.iter().filter(|n| n.content_type == PROGRAM);
    let ids: Vec<u64> = programs.map(|n| n.id & !UPDATE).collect();
    let one_application =
        |&id: &u64| id != 0 && id & PROGRAM_BITS == 0 && ids.iter().all(|other| other & !PROGRAM_BITS == id);
    ids.iter().min().copied().filter(one_application)
}

/// The folders holding the In-game Saves of application `id` in swigino's NAND under `save_dir`
/// (the System's save folder, `<Games Root>/saves/switch`): every directory
/// `<save_dir>/suyu/nand/user/save/0000000000000000/<any user folder>/<id as 16 uppercase hex digits>`,
/// and the same under `save/account/<user>/` and `save/device/`, the newer layout suyu prefers
/// where a NAND has it (`GetFutureSaveDataPath`), sorted. Empty when there are none or the NAND doesn't exist. A symbolic link in place of a user's
/// or the application's folder is left out: these folders get deleted, and suyu makes no links.
pub fn save_folders(save_dir: &Path, id: u64) -> Vec<PathBuf> {
    let is_dir = |path: &Path| fs::symlink_metadata(path).is_ok_and(|m| m.is_dir());
    // `dir`'s subfolder `name`, when it is a real folder.
    let real = |dir: &Path, name: &str| Some(dir.join(name)).filter(|path| is_dir(path));
    let Some(save) = ["suyu", "nand", "user", "save"]
        .iter()
        .try_fold(save_dir.to_path_buf(), |dir, name| real(&dir, name))
    else {
        return Vec::new();
    };
    let mut parents: Vec<PathBuf> = real(&save, "device").into_iter().collect();
    for users in ["0000000000000000", "account"]
        .iter()
        .filter_map(|name| real(&save, name))
    {
        let entries = fs::read_dir(users).into_iter().flatten().flatten();
        parents.extend(entries.map(|user| user.path()).filter(|user| is_dir(user)));
    }
    let name = format!("{id:016X}");
    let mut folders: Vec<PathBuf> = parents.iter().filter_map(|parent| real(parent, &name)).collect();
    folders.sort();
    folders
}

/// The `header_key` from a `prod.keys` file: `name = hex` lines, names in any case, `;` and `#`
/// comment lines.
fn header_key(prod_keys: &Path) -> Result<Xts, String> {
    let text =
        fs::read_to_string(prod_keys).map_err(|e| format!("Can't read {}: {e}", prod_keys.display()))?;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        if !name.trim().eq_ignore_ascii_case("header_key") {
            continue;
        }
        return match hex_32(value.trim()) {
            Some(key) => Ok(Xts::new(&key)),
            None => Err(format!(
                "{}: header_key is not 64 hex digits",
                prod_keys.display()
            )),
        };
    }
    Err(format!("{} has no header_key", prod_keys.display()))
}

fn hex_32(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    let mut key = [0; 32];
    for (byte, pair) in key.iter_mut().zip(text.as_bytes().as_chunks::<2>().0) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(key)
}

/// AES-128-XTS with a data key and a tweak key (the first and the last 16 bytes of a 32-byte
/// key). No `Debug`: it holds the key.
struct Xts {
    data: Aes128,
    tweak: Aes128,
}

impl Xts {
    fn new(key: &[u8; 32]) -> Xts {
        Xts {
            data: Aes128::new(key[..16].into()),
            tweak: Aes128::new(key[16..].into()),
        }
    }

    /// Decrypts an NCA header in place, sector by sector from sector 0.
    fn decrypt_nca_header(&self, header: &mut [u8]) {
        for (sector, unit) in header.chunks_mut(SECTOR).enumerate() {
            self.decrypt(unit, nintendo_tweak(sector as u64));
        }
    }

    fn decrypt(&self, unit: &mut [u8], tweak: [u8; 16]) {
        self.crypt(unit, tweak, |block| self.data.decrypt_block(block));
    }

    #[cfg(test)]
    fn encrypt(&self, unit: &mut [u8], tweak: [u8; 16]) {
        self.crypt(unit, tweak, |block| self.data.encrypt_block(block));
    }

    /// XTS over one data unit of whole 16-byte blocks: each block is xored with T, put through
    /// `cipher` and xored with T again, T starting as the encrypted tweak and multiplied by α in
    /// GF(2^128) after each block.
    fn crypt(&self, unit: &mut [u8], tweak: [u8; 16], cipher: impl Fn(&mut aes::Block)) {
        let mut t = aes::Block::from(tweak);
        self.tweak.encrypt_block(&mut t);
        let mut t = u128::from_le_bytes(t.into());
        for chunk in unit.as_chunks_mut::<16>().0 {
            let mut block = aes::Block::from((u128::from_le_bytes(*chunk) ^ t).to_le_bytes());
            cipher(&mut block);
            chunk.copy_from_slice(&(u128::from_le_bytes(block.into()) ^ t).to_le_bytes());
            t = (t << 1) ^ if t >> 127 == 1 { 0x87 } else { 0 };
        }
    }
}

/// Nintendo's XTS tweak for an NCA sector: the sector number as a big-endian 128-bit integer,
/// where standard XTS has it little-endian.
fn nintendo_tweak(sector: u64) -> [u8; 16] {
    u128::from(sector).to_be_bytes()
}

/// A file inside a PFS0 or HFS0, with its data's offset in the Game file.
struct Entry {
    name: String,
    offset: u64,
}

struct GameFile<'a> {
    file: File,
    path: &'a Path,
}

impl GameFile<'_> {
    fn error(&self, problem: &str) -> String {
        format!("{}: {problem}", self.path.display())
    }

    fn read(&mut self, offset: u64, len: usize) -> Result<Vec<u8>, String> {
        let mut bytes = vec![0; len];
        self.file
            .seek(SeekFrom::Start(offset))
            .and_then(|_| self.file.read_exact(&mut bytes))
            .map_err(|e| match e.kind() {
                io::ErrorKind::UnexpectedEof => self.error("the file is truncated"),
                _ => self.error(&format!("can't read: {e}")),
            })?;
        Ok(bytes)
    }

    /// The files of the PFS0 or HFS0 (`magic`) at `start`, whose file entries are `entry_len`
    /// bytes long. Both start an entry with its data offset, size and name offset.
    fn file_list(&mut self, start: u64, magic: &[u8; 4], entry_len: usize) -> Result<Vec<Entry>, String> {
        let kind = String::from_utf8_lossy(magic);
        let header = self.read(start, 0x10)?;
        if &header[..4] != magic {
            return Err(self.error(&format!("no {kind} header at {start:#x}")));
        }
        let count = u32_at(&header[4..]) as usize;
        let strings_len = u32_at(&header[8..]) as usize;
        if count > MAX_FILES || strings_len > MAX_STRINGS {
            return Err(self.error(&format!("the {kind} header at {start:#x} is malformed")));
        }
        let table = self.read(start + 0x10, count * entry_len + strings_len)?;
        let (entries, strings) = table.split_at(count * entry_len);
        let data = start + 0x10 + table.len() as u64;
        entries
            .chunks_exact(entry_len)
            .map(|entry| {
                let offset = data.checked_add(u64_at(entry));
                let name = strings.get(u32_at(&entry[0x10..]) as usize..).and_then(|text| {
                    let text = &text[..text.len().min(MAX_NAME + 1)];
                    let name = text.split(|&b| b == 0).next()?;
                    (name.len() <= MAX_NAME).then_some(name)
                });
                match (offset, name) {
                    (Some(offset), Some(name)) => Ok(Entry {
                        name: String::from_utf8_lossy(name).into_owned(),
                        offset,
                    }),
                    _ => Err(self.error(&format!("the {kind} header at {start:#x} is malformed"))),
                }
            })
            .collect()
    }

    /// The files of an XCI's `secure` partition, which holds the Game's NCAs.
    fn xci_ncas(&mut self) -> Result<Vec<Entry>, String> {
        let header = self.read(0, 0x140)?;
        if &header[0x100..0x104] != b"HEAD" {
            return Err(self.error("not an XCI (no HEAD header)"));
        }
        let partitions = self.file_list(u64_at(&header[0x130..]), b"HFS0", 0x40)?;
        let Some(secure) = partitions.iter().find(|p| p.name == "secure") else {
            return Err(self.error("the XCI has no secure partition"));
        };
        self.file_list(secure.offset, b"HFS0", 0x40)
    }

    /// The decrypted headers of the NCAs among `files`.
    fn headers(&mut self, key: &Xts, files: &[Entry]) -> Result<Vec<Nca>, String> {
        let mut ncas = Vec::new();
        for nca in files
            .iter()
            .filter(|f| f.name.to_ascii_lowercase().ends_with(".nca"))
        {
            let mut header = self.read(nca.offset, 2 * SECTOR)?;
            key.decrypt_nca_header(&mut header);
            if &header[0x200..0x204] != b"NCA3" && &header[0x200..0x204] != b"NCA2" {
                return Err(self.error(&format!(
                    "{} has no NCA header (is header_key in prod.keys right?)",
                    nca.name
                )));
            }
            ncas.push(Nca {
                content_type: header[0x205],
                id: u64_at(&header[0x210..]),
            });
        }
        Ok(ncas)
    }
}

fn u32_at(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes[..4].try_into().expect("4 bytes"))
}

fn u64_at(bytes: &[u8]) -> u64 {
    u64::from_le_bytes(bytes[..8].try_into().expect("8 bytes"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A made-up header_key, not Nintendo's.
    const KEY: [u8; 32] = [
        0x5a, 0x17, 0xc3, 0x09, 0x8e, 0x41, 0xf2, 0x6b, 0xd0, 0x33, 0x7c, 0xa5, 0x12, 0xe9, 0x84, 0x2f, 0x61,
        0xbe, 0x0d, 0x97, 0x3a, 0xc8, 0x55, 0xf0, 0x2e, 0x79, 0xa4, 0x1b, 0xd6, 0x63, 0x08, 0xcf,
    ];
    const CONTROL: u8 = 2;
    const GAME_ID: u64 = 0x0100_ABCD_0001_0000;

    fn key_hex() -> String {
        KEY.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn keys_file(dir: &Path, text: &str) -> PathBuf {
        let path = dir.join("prod.keys");
        fs::write(&path, text).unwrap();
        path
    }

    /// Makes a named pipe at `path`: opening it to read blocks until someone opens it to write.
    pub(crate) fn fifo(path: &Path) {
        let made = std::process::Command::new("mkfifo").arg(path).status().unwrap();
        assert!(made.success());
    }

    /// Writes a made-up `prod.keys` into `dir`.
    pub(crate) fn good_keys(dir: &Path) -> PathBuf {
        let text = format!(
            concat!(
                "; made-up keys\n# another comment\nheader_kek_source = {}\n",
                "HEADER_KEY={}\nkey_area_key_application_00 = 00\n",
            ),
            "11".repeat(16),
            key_hex().to_uppercase()
        );
        keys_file(dir, &text)
    }

    /// A 0xC00-byte NCA header, encrypted with `key` as Nintendo does.
    fn nca_with(key: &[u8; 32], content_type: u8, program_id: u64) -> Vec<u8> {
        let mut header = vec![0; 0xC00];
        header[0x200..0x204].copy_from_slice(b"NCA3");
        header[0x205] = content_type;
        header[0x210..0x218].copy_from_slice(&program_id.to_le_bytes());
        let xts = Xts::new(key);
        for (sector, unit) in header.chunks_mut(SECTOR).enumerate() {
            xts.encrypt(unit, nintendo_tweak(sector as u64));
        }
        header
    }

    fn nca(content_type: u8, program_id: u64) -> Vec<u8> {
        nca_with(&KEY, content_type, program_id)
    }

    /// A PFS0 or HFS0 holding `files`, with entries of `entry_len` bytes.
    fn file_list(magic: &[u8; 4], entry_len: usize, files: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut strings = Vec::new();
        let mut entries = Vec::new();
        let mut data: Vec<u8> = Vec::new();
        for (name, bytes) in files {
            let mut entry = vec![0; entry_len];
            entry[..8].copy_from_slice(&(data.len() as u64).to_le_bytes());
            entry[8..16].copy_from_slice(&(bytes.len() as u64).to_le_bytes());
            entry[16..20].copy_from_slice(&(strings.len() as u32).to_le_bytes());
            entries.extend(entry);
            strings.extend(name.as_bytes());
            strings.push(0);
            data.extend(bytes);
        }
        let mut list = magic.to_vec();
        list.extend((files.len() as u32).to_le_bytes());
        list.extend((strings.len() as u32).to_le_bytes());
        list.extend([0; 4]);
        list.extend(entries);
        list.extend(strings);
        list.extend(data);
        list
    }

    fn pfs0(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
        file_list(b"PFS0", 0x18, files)
    }

    fn hfs0(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
        file_list(b"HFS0", 0x40, files)
    }

    /// The bytes of an `.nsp` of application `id` that [`good_keys`] opens.
    pub(crate) fn nsp(id: u64) -> Vec<u8> {
        pfs0(&[("game.nca", nca(PROGRAM, id))])
    }

    /// The bytes of an `.nsp` holding only add-on content `id`, that [`good_keys`] opens.
    pub(crate) fn add_on_nsp(id: u64) -> Vec<u8> {
        pfs0(&[("a.cnmt.nca", nca(META, id)), ("b.nca", nca(PUBLIC_DATA, id))])
    }

    /// However long the text table is, a name in it is at most 256 bytes: thousands of entries may
    /// all name the same text, and each would get a copy of it.
    #[test]
    fn a_file_list_with_a_name_over_256_bytes_is_malformed() {
        let dir = tempfile::tempdir().unwrap();
        let keys = Keys::read(&good_keys(dir.path())).unwrap();
        let of = |len: usize| {
            let name = format!("{}.nca", "x".repeat(len - 4));
            let file = game_file(dir.path(), "Game.nsp", &pfs0(&[(&name, nca(PROGRAM, GAME_ID))]));
            contents(&file, &keys)
        };
        assert_eq!(of(256), Ok(Contents::Game(Some(GAME_ID))));
        let e = of(257).unwrap_err();
        assert!(e.ends_with("is malformed"), "{e}");
    }

    #[test]
    fn only_a_file_of_nothing_but_an_update_or_add_ons_is_one() {
        let dir = tempfile::tempdir().unwrap();
        let keys = Keys::read(&good_keys(dir.path())).unwrap();
        let of = |ncas: &[(u8, u64)]| {
            let names: Vec<String> = (0..ncas.len()).map(|i| format!("{i}.nca")).collect();
            let files: Vec<_> = names
                .iter()
                .zip(ncas)
                .map(|(name, &(kind, id))| (name.as_str(), nca(kind, id)))
                .collect();
            contents(&game_file(dir.path(), "G.nsp", &pfs0(&files)), &keys).unwrap()
        };
        let update = GAME_ID | UPDATE;
        assert_eq!(
            of(&[(CONTROL, update), (PROGRAM, update)]),
            Contents::Update(GAME_ID)
        );
        assert_eq!(
            of(&[(PROGRAM, update), (PROGRAM, update | 1)]),
            Contents::Update(GAME_ID)
        );
        assert_eq!(of(&[(PROGRAM, GAME_ID)]), Contents::Game(Some(GAME_ID)));
        assert_eq!(
            of(&[(PROGRAM, GAME_ID), (PROGRAM, update)]),
            Contents::Game(Some(GAME_ID)),
            "a Game with its update inside"
        );
        assert_eq!(of(&[(PROGRAM, update), (PROGRAM, 0x4800)]), Contents::Game(None));
        assert_eq!(
            of(&[(PROGRAM, UPDATE)]),
            Contents::Game(None),
            "an update of nothing"
        );
        let add_on = GAME_ID | 0x1001;
        assert_eq!(of(&[(META, add_on), (PUBLIC_DATA, add_on)]), Contents::AddOn);
        assert_eq!(of(&[(META, add_on)]), Contents::Game(None));
        assert_eq!(of(&[(PUBLIC_DATA, GAME_ID)]), Contents::Game(None));
        assert_eq!(
            of(&[(PUBLIC_DATA, add_on), (CONTROL, add_on)]),
            Contents::Game(None)
        );
    }

    /// An XCI whose root HFS0 at 0x1000 holds `partitions`.
    fn xci(partitions: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let root = hfs0(partitions);
        let mut card = vec![0; 0x1000];
        card[0x100..0x104].copy_from_slice(b"HEAD");
        card[0x130..0x138].copy_from_slice(&0x1000u64.to_le_bytes());
        card[0x138..0x140].copy_from_slice(&0x200u64.to_le_bytes());
        card.extend(root);
        card
    }

    fn game_file(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn nsp_gives_the_program_ncas_id_after_a_meta_nca() {
        let dir = tempfile::tempdir().unwrap();
        let nsp = pfs0(&[
            ("0123456789abcdef0123456789abcdef.tik", vec![0x55; 0x2C0]),
            (
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.cnmt.nca",
                nca(META, 0x0100_0000_0000_2000),
            ),
            ("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb.nca", nca(PROGRAM, GAME_ID)),
        ]);
        let game = game_file(dir.path(), "Game.nsp", &nsp);
        assert_eq!(application_id(&game, &good_keys(dir.path())), Ok(Some(GAME_ID)));
    }

    /// The caller deletes the saves of the ID it gets, so a file that doesn't name one application
    /// for sure names none.
    #[test]
    fn only_a_file_with_exactly_one_application_has_an_id() {
        let dir = tempfile::tempdir().unwrap();
        let keys = good_keys(dir.path());
        let id_of = |programs: &[u64]| {
            let names: Vec<String> = (0..programs.len()).map(|i| format!("{i}.nca")).collect();
            let files: Vec<_> = names
                .iter()
                .zip(programs)
                .map(|(name, &id)| (name.as_str(), nca(PROGRAM, id)))
                .collect();
            application_id(&game_file(dir.path(), "Game.nsp", &pfs0(&files)), &keys)
        };
        let lower = 0x0100_0000_0000_4000;
        assert_eq!(id_of(&[GAME_ID, lower]), Ok(None), "suyu boots the second");
        assert_eq!(id_of(&[lower, GAME_ID]), Ok(None));
        assert_eq!(
            id_of(&[GAME_ID | 1, GAME_ID | 0x800, GAME_ID]),
            Ok(Some(GAME_ID)),
            "a second program and an update beside the base"
        );
        assert_eq!(id_of(&[0]), Ok(None));
        assert_eq!(id_of(&[0x800]), Ok(None), "an update of nothing");
        assert_eq!(id_of(&[GAME_ID | 1]), Ok(None), "suyu saves under that very ID");
        assert_eq!(id_of(&[GAME_ID | 0x1000]), Ok(None));
    }

    #[test]
    fn an_updates_program_id_maps_to_the_base_application() {
        let dir = tempfile::tempdir().unwrap();
        let nsp = pfs0(&[
            ("control.nca", nca(CONTROL, GAME_ID | 0x800)),
            ("program.NCA", nca(PROGRAM, GAME_ID | 0x800)),
        ]);
        let game = game_file(dir.path(), "Update.NSP", &nsp);
        assert_eq!(application_id(&game, &good_keys(dir.path())), Ok(Some(GAME_ID)));
    }

    #[test]
    fn xci_finds_the_nca_in_the_secure_partition() {
        let dir = tempfile::tempdir().unwrap();
        let card = xci(&[
            (
                "update",
                hfs0(&[("system.nca", nca(PROGRAM, 0x0100_0000_0000_0800))]),
            ),
            ("normal", hfs0(&[])),
            (
                "secure",
                hfs0(&[
                    ("meta.cnmt.nca", nca(META, GAME_ID)),
                    ("program.nca", nca(PROGRAM, GAME_ID)),
                ]),
            ),
        ]);
        let game = game_file(dir.path(), "Game.xci", &card);
        assert_eq!(application_id(&game, &good_keys(dir.path())), Ok(Some(GAME_ID)));
    }

    #[test]
    fn homebrew_has_no_application_id_and_needs_no_keys() {
        let dir = tempfile::tempdir().unwrap();
        let no_keys = dir.path().join("missing.keys");
        for name in ["hello.nro", "HELLO.NRO"] {
            let game = game_file(dir.path(), name, b"not even read");
            assert_eq!(application_id(&game, &no_keys), Ok(None));
        }
        assert_eq!(application_id(&dir.path().join("absent.nro"), &no_keys), Ok(None));
    }

    #[test]
    fn no_program_nca_or_another_kind_of_file_gives_none() {
        let dir = tempfile::tempdir().unwrap();
        let keys = good_keys(dir.path());
        let nsp = pfs0(&[
            ("meta.cnmt.nca", nca(META, GAME_ID)),
            ("control.nca", nca(CONTROL, GAME_ID)),
        ]);
        assert_eq!(
            application_id(&game_file(dir.path(), "Game.nsp", &nsp), &keys),
            Ok(None)
        );
        assert_eq!(
            application_id(&game_file(dir.path(), "Game.zip", &nsp), &keys),
            Ok(None)
        );
    }

    /// Asserts `result` is an error naming `file` that holds no form of the key.
    fn assert_safe_error(result: Result<Option<u64>, String>, file: &str) {
        let message = result.expect_err("expected an error");
        assert!(message.contains(file), "{message:?} doesn't name {file}");
        let hex = key_hex();
        for form in [
            hex.clone(),
            hex.to_uppercase(),
            hex[..16].to_string(),
            hex[48..].to_uppercase(),
        ] {
            assert!(
                !message.to_lowercase().contains(&form.to_lowercase()),
                "{message:?} holds the key"
            );
        }
    }

    #[test]
    fn bad_keys_or_game_files_give_errors_without_the_key() {
        let dir = tempfile::tempdir().unwrap();
        let nsp = pfs0(&[("program.nca", nca(PROGRAM, GAME_ID))]);
        let game = game_file(dir.path(), "Game.nsp", &nsp);

        assert_safe_error(
            application_id(&game, &dir.path().join("missing.keys")),
            "missing.keys",
        );
        let no_header_key = keys_file(dir.path(), &format!("header_kek = {}\n", key_hex()));
        assert_safe_error(application_id(&game, &no_header_key), "prod.keys");
        let short_key = keys_file(dir.path(), &format!("header_key = {}\n", &key_hex()[..62]));
        assert_safe_error(application_id(&game, &short_key), "prod.keys");

        let keys = good_keys(dir.path());
        let mut bad_magic = nsp.clone();
        bad_magic[..4].copy_from_slice(b"PFS1");
        assert_safe_error(
            application_id(&game_file(dir.path(), "Magic.nsp", &bad_magic), &keys),
            "Magic.nsp",
        );
        let card = xci(&[("secure", hfs0(&[]))]);
        let mut no_head = card.clone();
        no_head[0x100..0x104].copy_from_slice(b"HAED");
        assert_safe_error(
            application_id(&game_file(dir.path(), "Head.xci", &no_head), &keys),
            "Head.xci",
        );
        let no_secure = xci(&[("normal", hfs0(&[]))]);
        assert_safe_error(
            application_id(&game_file(dir.path(), "Normal.xci", &no_secure), &keys),
            "Normal.xci",
        );

        let mut other_key = KEY;
        other_key[0] ^= 1;
        let wrong_key = pfs0(&[("program.nca", nca_with(&other_key, PROGRAM, GAME_ID))]);
        assert_safe_error(
            application_id(&game_file(dir.path(), "Other.nsp", &wrong_key), &keys),
            "Other.nsp",
        );

        let truncated = &nsp[..nsp.len() - 0xC00 + 0x300];
        assert_safe_error(
            application_id(&game_file(dir.path(), "Cut.nsp", truncated), &keys),
            "Cut.nsp",
        );
        assert_safe_error(
            application_id(&game_file(dir.path(), "Tiny.xci", b"HEAD"), &keys),
            "Tiny.xci",
        );
    }

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }

    /// IEEE 1619-2007 XTS-AES-128 Vector 4: data unit 0, the standard little-endian tweak.
    #[test]
    fn xts_matches_ieee_1619_vector_4() {
        let key: [u8; 32] = hex("2718281828459045235360287471352631415926535897932384626433832795")
            .try_into()
            .unwrap();
        let plain: Vec<u8> = (0..512).map(|i| i as u8).collect();
        let cipher = hex(concat!(
            "27a7479befa1d476489f308cd4cfa6e2a96e4bbe3208ff25287dd3819616e89c",
            "c78cf7f5e543445f8333d8fa7f56000005279fa5d8b5e4ad40e736ddb4d35412",
            "328063fd2aab53e5ea1e0a9f332500a5df9487d07a5c92cc512c8866c7e860ce",
            "93fdf166a24912b422976146ae20ce846bb7dc9ba94a767aaef20c0d61ad0265",
            "5ea92dc4c4e41a8952c651d33174be51a10c421110e6d81588ede82103a252d8",
            "a750e8768defffed9122810aaeb99f9172af82b604dc4b8e51bcb08235a6f434",
            "1332e4ca60482a4ba1a03b3e65008fc5da76b70bf1690db4eae29c5f1badd03c",
            "5ccf2a55d705ddcd86d449511ceb7ec30bf12b1fa35b913f9f747a8afd1b130e",
            "94bff94effd01a91735ca1726acd0b197c4e5b03393697e126826fb6bbde8ecc",
            "1e08298516e2c9ed03ff3c1b7860f6de76d4cecd94c8119855ef5297ca67e9f3",
            "e7ff72b1e99785ca0a7e7720c5b36dc6d72cac9574c8cbbc2f801e23e56fd344",
            "b07f22154beba0f08ce8891e643ed995c94d9a69c9f1b5f499027a78572aeebd",
            "74d20cc39881c213ee770b1010e4bea718846977ae119f7a023ab58cca0ad752",
            "afe656bb3c17256a9f6e9bf19fdd5a38fc82bbe872c5539edb609ef4f79c203e",
            "bb140f2e583cb2ad15b4aa5b655016a8449277dbd477ef2c8d6c017db738b18d",
            "eb4a427d1923ce3ff262735779a418f20a282df920147beabe421ee5319d0568",
        ));
        let xts = Xts::new(&key);
        let tweak = 0u128.to_le_bytes();
        let mut unit = plain.clone();
        xts.encrypt(&mut unit, tweak);
        assert_eq!(unit, cipher);
        xts.decrypt(&mut unit, tweak);
        assert_eq!(unit, plain);
    }

    #[test]
    fn nca_sectors_use_the_big_endian_tweak() {
        assert_eq!(
            nintendo_tweak(0x0102),
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x01, 0x02]
        );
        let xts = Xts::new(&KEY);
        let plain: Vec<u8> = (0..2 * SECTOR).map(|i| (i * 7) as u8).collect();
        let mut header = plain.clone();
        xts.encrypt(&mut header[..SECTOR], 0u128.to_be_bytes());
        xts.encrypt(&mut header[SECTOR..], 1u128.to_be_bytes());
        let mut little_endian = plain[SECTOR..].to_vec();
        xts.encrypt(&mut little_endian, 1u128.to_le_bytes());
        assert_ne!(little_endian, header[SECTOR..]);
        xts.decrypt_nca_header(&mut header);
        assert_eq!(header, plain);
    }

    #[test]
    fn save_folders_finds_the_ids_folder_under_every_user() {
        let dir = tempfile::tempdir().unwrap();
        let users = dir.path().join("suyu/nand/user/save/0000000000000000");
        let first = users.join("11111111111111111111111111111111");
        let second = users.join("22222222222222222222222222222222");
        for folder in [
            second.join("0100ABCD00010000"),
            first.join("0100ABCD00010000"),
            first.join("0100ABCD00012000"),
            users.join("55555555555555555555555555555555/0100abcd00010000"),
        ] {
            fs::create_dir_all(folder).unwrap();
        }
        fs::create_dir_all(users.join("33333333333333333333333333333333")).unwrap();
        fs::write(users.join("44444444444444444444444444444444"), b"").unwrap();
        fs::write(
            users.join("33333333333333333333333333333333/0100ABCD00010000"),
            b"a file",
        )
        .unwrap();
        assert_eq!(
            save_folders(dir.path(), GAME_ID),
            vec![first.join("0100ABCD00010000"), second.join("0100ABCD00010000")]
        );
        assert_eq!(
            save_folders(dir.path(), 0x0100_0000_0000_6000),
            Vec::<PathBuf>::new()
        );
    }

    #[test]
    fn save_folders_finds_the_newer_layout_too() {
        let dir = tempfile::tempdir().unwrap();
        let save = dir.path().join("suyu/nand/user/save");
        let name = format!("{GAME_ID:016X}");
        let folders = [
            save.join("0000000000000000/A").join(&name),
            save.join("account/a").join(&name),
            save.join("device").join(&name),
        ];
        for folder in &folders {
            fs::create_dir_all(folder.join("0")).unwrap();
        }
        fs::create_dir_all(save.join("account/a/0100000000006000/0")).unwrap();
        assert_eq!(save_folders(dir.path(), GAME_ID), folders);
    }

    #[test]
    fn save_folders_is_empty_without_a_nand() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(save_folders(dir.path(), GAME_ID), Vec::<PathBuf>::new());
        assert_eq!(
            save_folders(&dir.path().join("missing"), GAME_ID),
            Vec::<PathBuf>::new()
        );
    }

    #[test]
    fn save_folders_leaves_out_symbolic_links() {
        let dir = tempfile::tempdir().unwrap();
        let users = dir.path().join("suyu/nand/user/save/0000000000000000");
        let name = format!("{GAME_ID:016X}");
        let real = users.join("A").join(&name);
        let outside = dir.path().join("outside");
        fs::create_dir_all(&real).unwrap();
        fs::create_dir_all(users.join("B")).unwrap();
        fs::create_dir_all(outside.join(&name)).unwrap();
        std::os::unix::fs::symlink(&outside, users.join("B").join(&name)).unwrap();
        std::os::unix::fs::symlink(&outside, users.join("C")).unwrap();
        assert_eq!(save_folders(dir.path(), GAME_ID), [real]);
    }

    /// A link anywhere on the way there leads out of Panthalassa's NAND, to another emulator's say.
    #[test]
    fn save_folders_follows_no_symbolic_link_on_the_way() {
        let outside = tempfile::tempdir().unwrap();
        let name = format!("{GAME_ID:016X}");
        for nand in ["", "suyu", "suyu/nand", "suyu/nand/user", "suyu/nand/user/save"] {
            for users in ["0000000000000000/A", "account/a", "device"] {
                let below = Path::new("suyu/nand/user/save").join(users).join(&name);
                fs::create_dir_all(outside.path().join(below.strip_prefix(nand).unwrap())).unwrap();
            }
        }
        for link in [
            "suyu",
            "suyu/nand",
            "suyu/nand/user",
            "suyu/nand/user/save",
            "suyu/nand/user/save/0000000000000000",
            "suyu/nand/user/save/account",
            "suyu/nand/user/save/device",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let link = dir.path().join(link);
            fs::create_dir_all(link.parent().unwrap()).unwrap();
            let target = match link.parent().unwrap().ends_with("save") {
                true => outside.path().join(link.file_name().unwrap()),
                false => outside.path().to_path_buf(),
            };
            std::os::unix::fs::symlink(&target, &link).unwrap();
            assert!(link.is_dir(), "{} leads to saves", link.display());
            assert!(save_folders(dir.path(), GAME_ID).is_empty(), "{}", link.display());
        }
    }
}
