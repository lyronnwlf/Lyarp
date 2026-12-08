//! The larp menu: a second, larger menu over the game, beside the F10 one
//! ([`super::menu`]) and writing the same settings file. Off unless the
//! settings ask for it (`larp_menu`): opened with F1, and with the pad's
//! Guide button where the settings ask for that too. Windows opens its own
//! overlay on that button unless told not to, which the layer does not
//! change.
//!
//! A panel on the left slides in over the dimmed picture, with a row of
//! tabs, the list of the tab and, on the first tab, a row of quick buttons;
//! beside it stand what the buttons do, what the selected row is, and the
//! clock. The places, sizes, timings and colours follow the console guide
//! the player knows, measured on a 1920 x 1080 canvas. Nothing of its maker's
//! is in the program: the icons are drawn here and the text is Open Sans. Drawn as a translucent layer (`larp_gpu::overlay::layer`).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use larp_game::settings::{Page as FilePage, Target, When};
use larp_gpu::overlay::layer::{self, Item, Rgba, Scene, text_width};

use super::menu::{self, change};
use super::options::{self, Options};
use super::{BACK, CONFIRM, DOWN, LEFT, NEXT_PAGE, PREV_PAGE, RIGHT, TOGGLE, UP};
use super::{State, state};

/// More actions, beside [`super::menu`]'s: F1, the pad's Guide button, X
/// (back to the default) and Y (search).
pub const MENU_KEY: u32 = 0x200;
pub const MENU_BUTTON: u32 = 0x400;
pub const RESET: u32 = 0x800;
pub const SEARCH: u32 = 0x1000;

/// What opens the menu (`Target::LarpMenu`).
pub(super) const OFF: u8 = 0;
pub(super) const WITH_BUTTON: u8 = 2;

const DIRECTIONS: u32 = UP | DOWN | LEFT | RIGHT;
const REPEAT_AFTER: Duration = Duration::from_millis(350);
const REPEAT_EVERY: Duration = Duration::from_millis(90);
/// An open menu is made anew this often, for the clock and the states.
const REFRESH: Duration = Duration::from_millis(500);

const TABS: [&str; 6] = ["Home", "Performance", "Controls", "Saves and storage", "Log and diagnostics", "System"];
/// Rows of the first tab shown at once: two, a line, four.
const HOME_ROWS: usize = 6;
/// The first tab's rows before its separating line.
const FIRST_GROUP: usize = 2;
/// Where the rows below a heading begin and where they end.
const LIST_TOP: f32 = 221.0;
const LIST_BOTTOM: f32 = 1044.0;
const QUICKS: usize = 5;
const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789 ";

/// The entries of the first tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Category {
    Graphics,
    Upscaling,
    Latency,
    Controls,
    Audio,
    Memory,
    Advanced,
}

const CATEGORIES: [(Category, &str, &str); 7] = [
    (Category::Graphics, "Graphics", "The game's picture settings."),
    (Category::Upscaling, "Upscaling and frame generation", "Upscaler, sharpening, and generated frames."),
    (Category::Latency, "AMD Anti-Lag", "AMD's low latency mode, Anti-Lag 2."),
    (Category::Controls, "Controls", "The keyboard's keys, and what opens this menu."),
    (Category::Audio, "Audio", "The speaker layout. Volumes are in the game's own menu."),
    (Category::Memory, "Frame rate and memory", "What the launcher starts the game with (options.ini)."),
    (Category::Advanced, "Advanced", "Settings whose effect is not known."),
];

/// The keys of the upscaling category, in its order.
const UPSCALING: [&str; 6] = [
    "upscaler",
    "upscaler_mode",
    "upscaler_sharpening",
    "frame_generation",
    "frame_generator",
    "xess_frame_generation",
];
const LATENCY: [&str; 1] = ["anti_lag"];
const AUDIO: [&str; 3] = ["audio_layout", "audio_tv_lfe", "audio_tv_level"];
const MENU_SETTING: &str = "larp_menu";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    /// The tab's own list.
    Root,
    Category(Category),
    Search,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    Tabs,
    List,
    Quick,
}

pub(super) struct Guide {
    open: bool,
    tab: usize,
    /// The side the tab last chosen came from: 1 the right, -1 the left.
    side: f32,
    view: View,
    focus: Focus,
    cursor: usize,
    top: usize,
    quick: usize,
    /// While a value is being chosen: the pick shown.
    edit: Option<usize>,
    query: String,
    /// While letters are being chosen with the pad: the letter shown.
    letter: Option<usize>,
    held: u32,
    repeat: Option<(u32, Instant)>,
    swallow: bool,
    note: Option<String>,
    /// The restart button was pressed once.
    restart_asked: bool,
    made: Option<Instant>,
    key_prompts: bool,
}

impl Guide {
    /// Whether the menu is shown.
    pub(super) fn is_open(&self) -> bool {
        self.open
    }
}

impl Default for Guide {
    fn default() -> Self {
        Guide {
            open: false,
            tab: 0,
            side: 1.0,
            view: View::Root,
            focus: Focus::List,
            cursor: 0,
            top: 0,
            quick: 0,
            edit: None,
            query: String::new(),
            letter: None,
            held: 0,
            repeat: None,
            swallow: false,
            note: None,
            restart_asked: false,
            made: None,
            key_prompts: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Category(Category),
    /// A setting, by its index in the state's.
    Setting(usize),
    /// A key of `options.ini`.
    Option(&'static str),
    PerfPanel,
    Restart,
    Folder(PathBuf),
    Query,
    Info,
}

#[derive(Debug, Clone)]
struct Line {
    kind: Kind,
    label: String,
    value: String,
    /// Why the row cannot be changed here.
    grey: Option<String>,
    about: String,
    /// How it stands.
    status: String,
}

impl Line {
    fn new(kind: Kind, label: impl Into<String>) -> Line {
        Line { kind, label: label.into(), value: String::new(), grey: None, about: String::new(), status: String::new() }
    }

    fn value(mut self, value: impl Into<String>) -> Line {
        self.value = value.into();
        self
    }

    fn about(mut self, about: impl Into<String>) -> Line {
        self.about = about.into();
        self
    }

    fn grey(mut self, why: impl Into<String>) -> Line {
        self.grey = Some(why.into());
        self
    }

    fn selectable(&self) -> bool {
        self.kind != Kind::Info
    }
}

/// The folders the menu shows, from where the settings file lies:
/// `<data>/<title>/settings.ini`, with the launcher's package around
/// `<data>`.
struct Places {
    title: PathBuf,
    package: PathBuf,
}

impl Places {
    fn of(settings: &Path) -> Places {
        let title = settings.parent().unwrap_or(Path::new(".")).to_owned();
        let package = title.parent().and_then(Path::parent).unwrap_or(Path::new(".")).to_owned();
        Places { title, package }
    }

    fn cache(&self) -> PathBuf {
        std::env::var_os("LARP_CACHE_DIR").map_or_else(|| self.package.join("cache"), PathBuf::from)
    }

    fn logs(&self) -> PathBuf {
        self.package.join("logs")
    }

    fn options(&self) -> PathBuf {
        self.package.join("options.ini")
    }
}

/// Why the choice `value` of `target` cannot be taken now; `None` if it can.
fn choice_unavailable(target: Target, value: f64) -> Option<String> {
    let n = value as u32;
    match target {
        Target::Upscaler if n != larp_gpu::upscale::OWN => larp_gpu::upscale::unavailable(n),
        Target::FrameGenerator => larp_gpu::framegen::unavailable(n),
        Target::FrameGeneration if n > 0 => {
            let (generator, most) = larp_gpu::framegen::offered().ok()?;
            (n > most).then(|| format!("{} makes at most {}x", generator.name(), most + 1))
        }
        _ => None,
    }
}

/// Why the setting cannot be changed here; `None` if it can.
fn setting_unavailable(s: &State, o: usize) -> Option<String> {
    let opt = &s.opts[o];
    if let (Some(_), Some(var)) = (&opt.env, opt.def.env) {
        return Some(format!("fixed by {var} in the environment"));
    }
    if opt.def.target.in_block() && s.manager.is_none() {
        return Some("no hooks for this build: the game's settings are not changed".to_owned());
    }
    let upscaling = larp_gpu::upscale::upscaler() != larp_gpu::upscale::OWN;
    let needs = || "needs FSR, DittoSR or XeSS upscaling".to_owned();
    match opt.def.target {
        Target::AntiLag => larp_gpu::antilag::unavailable(),
        Target::XeFrameGeneration => larp_gpu::xefg::unavailable().map(|why| format!("Intel XeSS: {why}")),
        Target::UpscalerScale | Target::Sharpening => (!upscaling).then(needs),
        Target::FrameGeneration | Target::FrameGenerator => (!upscaling).then(needs),
        _ => None,
    }
}

fn setting_line(s: &State, o: usize) -> Line {
    let opt = &s.opts[o];
    let value = match &opt.env {
        Some((text, _)) => text.clone(),
        None => opt.text(opt.wanted),
    };
    let when = opt.when(s.live);
    let status = match when {
        When::Start(why) if opt.wanted != opt.running => format!("Taken at the next start ({why})."),
        When::Start(_) => "A change takes effect at the next start.".to_owned(),
        _ => super::ours_status(opt.def.target),
    };
    let mut line = Line::new(Kind::Setting(o), opt.def.label).value(value).about(opt.def.about);
    line.status = status;
    line.grey = setting_unavailable(s, o);
    line
}

fn by_keys(s: &State, keys: &[&str]) -> Vec<Line> {
    keys.iter()
        .filter_map(|key| s.opts.iter().position(|o| o.def.key == *key))
        .map(|o| setting_line(s, o))
        .collect()
}

/// The keyboard's stand-in pad (`crate::modules::gameinput`), which this
/// build does not let be changed.
fn control_lines(s: &State) -> Vec<Line> {
    let mut lines = by_keys(s, &[MENU_SETTING]);
    lines.push(
        Line::new(Kind::Info, "Key bindings (controls.ini)")
            .value("not in this build")
            .grey("this build reads no controls.ini: its keys are fixed"),
    );
    for (keys, what) in [
        ("W A S D / I J K L", "left stick / right stick"),
        ("Z / C", "left trigger / right trigger"),
        ("Q / E", "left / right shoulder"),
        ("Enter / Backspace / X / Y", "A / B / X / Y"),
        ("Esc / Tab", "menu / view"),
        ("Arrows / F / H", "d-pad / left, right stick click"),
        ("F9 / F10", "performance panel / settings menu"),
    ] {
        lines.push(Line::new(Kind::Info, keys).value(what));
    }
    lines
}

fn option_lines(places: &Places) -> Vec<Line> {
    let path = places.options();
    let Some(file) = Options::read(&path) else {
        return vec![Line::new(Kind::Info, "options.ini")
            .value("not found")
            .grey(format!("no {} (the launcher's package has it)", path.display()))];
    };
    options::KEYS
        .iter()
        .map(|key| {
            let mut line = Line::new(Kind::Option(key.key), key.label)
                .value(file.get(key.key).unwrap_or(key.default))
                .about(key.about);
            line.status = "Read by the launcher at the next start.".to_owned();
            line
        })
        .collect()
}

fn lines(s: &State) -> Vec<Line> {
    let places = Places::of(&s.path);
    let all = |page: FilePage| (0..s.opts.len()).filter(move |&o| s.opts[o].def.page == page);
    match (s.guide.view, s.guide.tab) {
        (View::Search, _) => {
            let query = s.guide.query.to_ascii_lowercase();
            let mut found = vec![Line::new(Kind::Query, "Search")
                .value(format!("{}_", s.guide.query))
                .about("Type on the keyboard, or press A to choose letters with the pad.")];
            if !query.is_empty() {
                found.extend(
                    (0..s.opts.len())
                        .filter(|&o| {
                            let d = s.opts[o].def;
                            d.label.to_ascii_lowercase().contains(&query) || d.key.contains(&query)
                        })
                        .map(|o| setting_line(s, o)),
                );
            }
            found
        }
        (View::Category(c), _) => match c {
            Category::Graphics => all(FilePage::Picture)
                .filter(|&o| {
                    let key = s.opts[o].def.key;
                    !UPSCALING.contains(&key) && !LATENCY.contains(&key) && !AUDIO.contains(&key) && key != MENU_SETTING
                })
                .map(|o| setting_line(s, o))
                .collect(),
            Category::Upscaling => by_keys(s, &UPSCALING),
            Category::Latency => by_keys(s, &LATENCY),
            Category::Controls => control_lines(s),
            Category::Audio => by_keys(s, &AUDIO),
            Category::Memory => option_lines(&places),
            Category::Advanced => all(FilePage::Untested).map(|o| setting_line(s, o)).collect(),
        },
        (View::Root, 1) => vec![
            Line::new(Kind::PerfPanel, "Performance panel (F9)")
                .value(if larp_gpu::overlay::perf::showing() { "shown" } else { "hidden" })
                .about("Frame rate, frame time, memory and video memory, in the top left corner."),
        ],
        (View::Root, 2) => control_lines(s),
        (View::Root, 5) => {
            let mut lines = by_keys(s, &[MENU_SETTING]);
            lines.push(Line::new(Kind::Category(Category::Advanced), "Advanced").about("Settings whose effect is not known."));
            lines.push(Line::new(Kind::Restart, "Restart game").about("Ends the game and starts it again. Unsaved progress is lost."));
            lines
        }
        (View::Root, 3) => [
            ("Saves", places.title.join("saves")),
            ("Game storage", places.title.join("storage")),
            ("Settings and data", places.title.clone()),
            ("Shader cache", places.cache()),
        ]
        .into_iter()
        .map(|(label, path)| {
            let line = Line::new(Kind::Folder(path.clone()), label)
                .value(tail_of(&path.display().to_string(), 36))
                .about(format!("A opens {} in the file manager.", path.display()));
            if path.is_dir() { line } else { line.grey("the folder is not there") }
        })
        .collect(),
        (View::Root, 4) => {
            let folder = places.logs();
            let open = Line::new(Kind::Folder(folder.clone()), "Open the logs folder")
                .value(tail_of(&folder.display().to_string(), 36))
                .about("play.log is written anew at each launch.");
            let mut lines = vec![if folder.is_dir() { open } else { open.grey("no logs folder: not started by the launcher") }];
            for text in log_tail(&folder.join("play.log"), 8) {
                lines.push(Line::new(Kind::Info, "").value(text));
            }
            lines
        }
        _ => CATEGORIES
            .iter()
            // The advanced settings are under the last tab.
            .filter(|x| x.0 != Category::Advanced)
            .map(|&(c, label, about)| {
                let line = Line::new(Kind::Category(c), label).about(about);
                match c {
                    Category::Latency => match larp_gpu::antilag::unavailable() {
                        Some(why) => line.grey(why),
                        None => line,
                    },
                    _ => line,
                }
            })
            .collect(),
    }
}

/// The end of `text` in at most `n` characters.
fn tail_of(text: &str, n: usize) -> String {
    let count = text.chars().count();
    if count <= n {
        return text.to_owned();
    }
    format!("..{}", text.chars().skip(count + 2 - n).collect::<String>())
}

/// The last `n` lines of the log, without its time stamps and colour codes.
fn log_tail(path: &Path, n: usize) -> Vec<String> {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut file) = std::fs::File::open(path) else { return vec!["(no play.log)".to_owned()] };
    let length = file.metadata().map_or(0, |m| m.len());
    let _ = file.seek(SeekFrom::Start(length.saturating_sub(8192)));
    let mut bytes = Vec::new();
    if file.take(8192).read_to_end(&mut bytes).is_err() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&bytes);
    let mut lines: Vec<String> = text.lines().rev().filter(|l| !l.trim().is_empty()).take(n).map(plain).collect();
    lines.reverse();
    lines
}

/// A log line without colour codes and its leading time.
fn plain(line: &str) -> String {
    let mut out = String::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        } else if c.is_ascii_graphic() || c == ' ' {
            out.push(c);
        }
    }
    let out = out.trim_start();
    match out.split_once(' ') {
        Some((first, rest)) if first.len() > 10 && first.starts_with("20") && first.contains('T') => rest.trim_start().to_owned(),
        _ => out.to_owned(),
    }
}

/// The share of a poll of the input: `held`, the actions held now (with the
/// keyboard's `typed`, the keys that went down at this poll). `None`: the
/// poll is not this menu's, and the F10 menu's turn; else whether the title
/// is to get no input from it.
pub(super) fn input(held: u32, anything: bool, typed: &[u8]) -> Option<bool> {
    let mut guard = state();
    let s = guard.as_mut()?;
    let pressed = held & !s.guide.held;
    s.guide.held = held;
    let opens = match s.menu_mode() {
        OFF => 0,
        WITH_BUTTON => MENU_KEY | MENU_BUTTON,
        _ => MENU_KEY,
    };
    if pressed & opens != 0 {
        if s.guide.open {
            close(s);
        } else {
            menu::close_if_open(s);
            s.guide = Guide { open: true, held, ..Guide::default() };
            sound("deck_ui_side_menu_fly_in.wav");
            show(s);
        }
        return Some(true);
    }
    if !s.guide.open {
        if s.guide.swallow && anything {
            return Some(true);
        }
        s.guide.swallow = false;
        return None;
    }
    // F10 takes over: this one closes, and the poll is the F10 menu's.
    if pressed & TOGGLE != 0 {
        close(s);
        s.guide.swallow = false;
        return None;
    }
    let now = Instant::now();
    // While searching, the letters x and y are text.
    let mut act = pressed;
    if s.guide.view == View::Search {
        if typed.contains(&b'X') {
            act &= !RESET;
        }
        if typed.contains(&b'Y') {
            act &= !SEARCH;
        }
        type_into(&mut s.guide, typed);
    }
    match s.guide.repeat {
        _ if pressed & DIRECTIONS != 0 => {
            let d = pressed & DIRECTIONS;
            s.guide.repeat = Some((d & d.wrapping_neg(), now + REPEAT_AFTER));
        }
        Some((d, _)) if held & d == 0 => s.guide.repeat = None,
        Some((d, at)) if now >= at => {
            act |= d;
            s.guide.repeat = Some((d, now + REPEAT_EVERY));
        }
        _ => {}
    }
    if act != 0 {
        act_on(s, act);
    }
    let stale = s.guide.made.is_none_or(|at| now.duration_since(at) >= REFRESH);
    let prompts_changed = s.guide.key_prompts != crate::modules::gameinput::active::prompts_are_keys();
    if s.guide.open && (act != 0 || stale || prompts_changed || (s.guide.view == View::Search && !typed.is_empty())) {
        show(s);
    }
    Some(true)
}

/// The keyboard's letters, digits, space and backspace into the query.
fn type_into(g: &mut Guide, typed: &[u8]) {
    for &key in typed {
        match key {
            b'A'..=b'Z' | b'0'..=b'9' | b' ' if g.query.len() < 24 => {
                g.query.push(key.to_ascii_lowercase() as char);
                (g.cursor, g.top, g.edit) = (0, 0, None);
            }
            0x08 => {
                g.query.pop();
                (g.cursor, g.top, g.edit) = (0, 0, None);
            }
            _ => {}
        }
    }
}

/// Plays a menu sound from the `sounds` folder beside the executable
/// (`deck_ui_side_menu_fly_in.wav` and its siblings). Asynchronous; a
/// missing file is silent, as the achievement popup's sounds are.
#[cfg(windows)]
fn sound(name: &str) {
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};

    let Some(file) = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join("sounds").join(name))) else {
        return;
    };
    if !file.is_file() {
        return;
    }
    let wide: Vec<u16> = file.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: a NUL-terminated path that lives through the call; the sound
    // is asynchronous, so nothing of it is kept after the call.
    unsafe { PlaySoundW(wide.as_ptr(), std::ptr::null_mut(), SND_FILENAME | SND_ASYNC | SND_NODEFAULT) };
}

#[cfg(not(windows))]
fn sound(_: &str) {}

pub(super) fn close(s: &mut State) {
    if s.guide.open {
        sound("deck_ui_side_menu_fly_out.wav");
    }
    s.guide.open = false;
    s.guide.edit = None;
    s.guide.repeat = None;
    s.guide.swallow = true;
    layer::hide();
}

fn go(g: &mut Guide, view: View) {
    g.view = view;
    (g.cursor, g.top, g.edit, g.letter) = (0, 0, None, None);
    g.focus = Focus::List;
}

fn tab(g: &mut Guide, tab: usize) {
    g.side = if tab == (g.tab + 1) % TABS.len() { 1.0 } else { -1.0 };
    g.tab = tab;
    let focus = g.focus;
    go(g, View::Root);
    g.focus = if focus == Focus::Tabs { Focus::Tabs } else { Focus::List };
}

fn quick_row(g: &Guide) -> bool {
    g.tab == 0 && g.view == View::Root
}

fn act_on(s: &mut State, act: u32) {
    // Choosing a value (a slider or a pick) steps with a sound.
    if s.guide.edit.is_some() || s.guide.letter.is_some() {
        if act & RIGHT != 0 {
            sound("deck_ui_slider_up.wav");
        } else if act & LEFT != 0 {
            sound("deck_ui_slider_down.wav");
        }
    }
    s.guide.note = None;
    let rows = lines(s);
    s.guide.cursor = s.guide.cursor.min(rows.len().saturating_sub(1));
    if act & CONFIRM == 0 {
        s.guide.restart_asked = false;
    }
    if s.guide.letter.is_some() {
        letters(&mut s.guide, act);
        return;
    }
    if let Some(pick) = s.guide.edit {
        edit(s, &rows, pick, act);
        return;
    }
    if act & (PREV_PAGE | NEXT_PAGE) != 0 {
        let n = TABS.len();
        let to = if act & PREV_PAGE != 0 { (s.guide.tab + n - 1) % n } else { (s.guide.tab + 1) % n };
        tab(&mut s.guide, to);
        return;
    }
    if act & SEARCH != 0 {
        s.guide.tab = 0;
        go(&mut s.guide, View::Search);
        return;
    }
    if act & BACK != 0 {
        match (s.guide.view, s.guide.focus) {
            (View::Category(c), _) => {
                go(&mut s.guide, View::Root);
                s.guide.cursor = CATEGORIES.iter().position(|x| x.0 == c).unwrap_or(0);
            }
            (View::Search, _) => go(&mut s.guide, View::Root),
            _ => close(s),
        }
        return;
    }
    match s.guide.focus {
        Focus::Tabs => {
            let n = TABS.len();
            if act & LEFT != 0 {
                let to = (s.guide.tab + n - 1) % n;
                tab(&mut s.guide, to);
            } else if act & RIGHT != 0 {
                let to = (s.guide.tab + 1) % n;
                tab(&mut s.guide, to);
            } else if act & (DOWN | CONFIRM) != 0 {
                s.guide.focus = Focus::List;
                (s.guide.cursor, s.guide.top) = (0, 0);
            } else if act & UP != 0 && quick_row(&s.guide) {
                s.guide.focus = Focus::Quick;
            }
        }
        Focus::Quick => {
            if act & LEFT != 0 {
                s.guide.quick = (s.guide.quick + QUICKS - 1) % QUICKS;
            } else if act & RIGHT != 0 {
                s.guide.quick = (s.guide.quick + 1) % QUICKS;
            } else if act & UP != 0 {
                s.guide.focus = Focus::List;
                s.guide.cursor = rows.len().saturating_sub(1);
            } else if act & DOWN != 0 {
                s.guide.focus = Focus::Tabs;
            } else if act & CONFIRM != 0 {
                quick(s);
            }
        }
        Focus::List => {
            if act & UP != 0 {
                if s.guide.cursor == 0 {
                    s.guide.focus = Focus::Tabs;
                } else {
                    s.guide.cursor -= 1;
                }
            } else if act & DOWN != 0 {
                if s.guide.cursor + 1 < rows.len() {
                    s.guide.cursor += 1;
                } else if quick_row(&s.guide) {
                    s.guide.focus = Focus::Quick;
                }
            } else if act & CONFIRM != 0 {
                if let Some(row) = rows.get(s.guide.cursor) {
                    confirm(s, row);
                }
            } else if act & RESET != 0
                && let Some(row) = rows.get(s.guide.cursor)
            {
                reset(s, row);
            }
        }
    }
}

fn letters(g: &mut Guide, act: u32) {
    let Some(at) = g.letter else { return };
    let n = LETTERS.len();
    if act & LEFT != 0 {
        g.letter = Some((at + n - 1) % n);
    } else if act & RIGHT != 0 {
        g.letter = Some((at + 1) % n);
    } else if act & CONFIRM != 0 && g.query.len() < 24 {
        g.query.push(LETTERS[at] as char);
    } else if act & RESET != 0 {
        g.query.pop();
    } else if act & (BACK | DOWN | UP) != 0 {
        g.letter = None;
        if act & DOWN != 0 {
            g.cursor = 1;
        }
    }
}

/// The next pick from `from` (a step of `step`, 1 or the length less 1) of
/// the choices that can be taken, the default (pick 0) with them.
fn next_pick(count: usize, from: usize, step: usize, can: impl Fn(usize) -> bool) -> usize {
    let mut at = from;
    for _ in 0..count {
        at = (at + step) % count;
        if can(at) {
            return at;
        }
    }
    from
}

fn edit(s: &mut State, rows: &[Line], pick: usize, act: u32) {
    let Some(row) = rows.get(s.guide.cursor) else {
        s.guide.edit = None;
        return;
    };
    let count = match &row.kind {
        Kind::Setting(o) => s.opts[*o].def.choices.len() + 1,
        Kind::Option(key) => options::key(key).map_or(1, |k| k.values.len()),
        _ => 1,
    };
    if act & (LEFT | UP) != 0 {
        s.guide.edit = Some((pick + count - 1) % count);
    } else if act & (RIGHT | DOWN) != 0 {
        s.guide.edit = Some((pick + 1) % count);
    } else if act & BACK != 0 {
        s.guide.edit = None;
    } else if act & CONFIRM != 0 {
        match &row.kind {
            Kind::Setting(o) => {
                let to = pick.checked_sub(1);
                let why = to.and_then(|i| choice_unavailable(s.opts[*o].def.target, s.opts[*o].def.choices[i].value));
                match why {
                    // Stays in the list of values, saying why.
                    Some(why) => s.guide.note = Some(format!("Not there: {why}.")),
                    None => {
                        s.guide.edit = None;
                        change(s, *o, to);
                    }
                }
            }
            Kind::Option(key) => {
                s.guide.edit = None;
                if let Some(k) = options::key(key) {
                    write_option(s, k.key, k.values[pick.min(k.values.len() - 1)]);
                }
            }
            _ => s.guide.edit = None,
        }
    }
}

fn write_option(s: &mut State, key: &str, value: &str) {
    let path = Places::of(&s.path).options();
    let written = options::write(&path, key, value);
    match &written {
        Ok(()) => println!("settings       larp menu: {key} = {value}, written to {}; at the next start", path.display()),
        Err(e) => s.guide.note = Some(format!("Not written: {e}.")),
    }
}

fn confirm(s: &mut State, row: &Line) {
    if let Some(why) = &row.grey {
        s.guide.note = Some(format!("Not available: {why}."));
        return;
    }
    match &row.kind {
        Kind::Category(c) => go(&mut s.guide, View::Category(*c)),
        Kind::Setting(o) => s.guide.edit = Some(s.opts[*o].wanted.map_or(0, |i| i + 1)),
        Kind::Option(key) => {
            if let Some(k) = options::key(key) {
                s.guide.edit = Some(k.values.iter().position(|v| *v == row.value).unwrap_or(0));
            }
        }
        Kind::PerfPanel => larp_gpu::overlay::perf::toggle(),
        Kind::Folder(path) => {
            if let Err(e) = std::process::Command::new("explorer.exe").arg(path).spawn() {
                s.guide.note = Some(format!("Not opened: {e}."));
            }
        }
        Kind::Query => s.guide.letter = Some(0),
        Kind::Restart => restart(s),
        Kind::Info => {}
    }
}

fn reset(s: &mut State, row: &Line) {
    if row.grey.is_some() || !row.selectable() {
        return;
    }
    match &row.kind {
        Kind::Setting(o) => change(s, *o, None),
        Kind::Option(key) => {
            if let Some(k) = options::key(key) {
                write_option(s, k.key, k.default);
            }
        }
        Kind::Query => s.guide.query.clear(),
        _ => {}
    }
}

/// The settings of the quick buttons that cycle one.
const QUICK_KEYS: [&str; 3] = ["upscaler", "frame_generation", "upscaler_sharpening"];

fn quick(s: &mut State) {
    match s.guide.quick {
        i @ 0..=2 => {
            let Some(o) = s.opts.iter().position(|o| o.def.key == QUICK_KEYS[i]) else { return };
            if let Some(why) = setting_unavailable(s, o) {
                s.guide.note = Some(format!("Not available: {why}."));
                return;
            }
            let (def, wanted) = (s.opts[o].def, s.opts[o].wanted);
            // Through the choices that can be taken, never to the default.
            let from = wanted.map_or(def.choices.len() - 1, |i| i);
            let to = next_pick(def.choices.len(), from, 1, |c| choice_unavailable(def.target, def.choices[c].value).is_none());
            change(s, o, Some(to));
        }
        3 => {
            go(&mut s.guide, View::Search);
        }
        _ => restart(s),
    }
}

/// Restarts the game, at the second asking.
fn restart(s: &mut State) {
    if !s.guide.restart_asked {
        s.guide.restart_asked = true;
        s.guide.note = Some("Unsaved progress is lost. Press A again to restart the game.".to_owned());
        return;
    }
    close(s);
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    crate::modules::lifecycle::end_title("restart asked in the larp menu", Box::new(move || {
        crate::modules::lifecycle::relaunch(args)
    }));
}

// Drawing. Places and sizes on the layer's 1920 x 1080 canvas.

const DIM: Rgba = [0, 0, 0, 150];
const PANEL_TOP: Rgba = [48, 45, 49, 247];
const PANEL_FOOT: Rgba = [26, 24, 28, 247];
const SQUARE: Rgba = [54, 49, 53, 255];
const FOCUS: Rgba = [64, 60, 65, 255];
const TILE_TOP: Rgba = [48, 100, 42, 255];
const TILE_FOOT: Rgba = [40, 93, 32, 255];
const TILE_GREY: Rgba = [58, 56, 61, 255];
const RULE: Rgba = [255, 255, 255, 22];
const ACCENT: Rgba = [78, 164, 72, 255];
const ACCENT_DEEP: Rgba = [25, 74, 22, 255];
const GLOW: Rgba = [78, 164, 72, 70];
const WHITE: Rgba = [242, 241, 243, 255];
const SOFT: Rgba = [162, 159, 163, 255];
const FAINT: Rgba = [112, 109, 114, 255];
const AMBER: Rgba = [232, 184, 100, 255];
const NONE: Rgba = [0, 0, 0, 0];

/// The em of a row's title, of its second line, of a heading.
const TITLE: f32 = 27.0;
const SECOND: f32 = 24.0;
const HEADING: f32 = 42.0;

fn shade(items: &mut Vec<Item>, [x, y, w, h]: [f32; 4], radius: f32, top: Rgba, foot: Rgba) {
    items.push(Item::Shade { x, y, w, h, radius, top, foot });
}

/// The focused place: its fill, a bright line with a darker one within, and
/// a faint glow without.
fn focus(items: &mut Vec<Item>, [x, y, w, h]: [f32; 4], radius: f32) {
    boxed(items, [x - 3.0, y - 3.0, w + 6.0, h + 6.0], radius + 3.0, NONE, Some((3.0, GLOW)));
    boxed(items, [x, y, w, h], radius, FOCUS, Some((5.0, ACCENT)));
    boxed(items, [x + 5.0, y + 5.0, w - 10.0, h - 10.0], radius - 4.0, NONE, Some((2.0, ACCENT_DEEP)));
}

fn boxed(items: &mut Vec<Item>, [x, y, w, h]: [f32; 4], radius: f32, fill: Rgba, outline: Option<(f32, Rgba)>) {
    items.push(Item::Box { x, y, w, h, radius, fill, outline });
}

/// `text` cut, with dots, to at most `width`.
fn fitted(text: &str, size: f32, bold: bool, width: f32) -> String {
    if text_width(text, size, bold) <= width {
        return text.to_owned();
    }
    let mut cut = text.to_owned();
    while cut.pop().is_some() && text_width(&cut, size, bold) + text_width("...", size, bold) > width {}
    format!("{}...", cut.trim_end())
}

/// One line of text from `x`, its capitals centred on `y`, cut to `width`.
fn write(items: &mut Vec<Item>, [x, y]: [f32; 2], size: f32, bold: bool, colour: Rgba, text: &str, width: f32) {
    items.push(Item::Text { x, y, size, bold, colour, text: fitted(text, size, bold, width) });
}

/// A row's name: whole, set a little smaller where that makes it fit.
fn name(items: &mut Vec<Item>, at: [f32; 2], colour: Rgba, text: &str, width: f32) {
    let wide = text_width(text, TITLE, false);
    let size = if wide > width { (TITLE * width / wide).max(TITLE * 0.85) } else { TITLE };
    write(items, at, size, false, colour, text, width);
}

/// `text` in lines of at most `width`, broken between words.
fn wrapped(text: &str, size: f32, width: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if text_width(line, size, false) + text_width(word, size, false) + size * 0.3 <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

fn stroke(items: &mut Vec<Item>, points: &[[f32; 2]], width: f32, colour: Rgba) {
    for pair in points.windows(2) {
        items.push(Item::Line { from: pair[0], to: pair[1], width, colour });
    }
}

/// Our own icons.
#[derive(Clone, Copy)]
enum Icon {
    Home,
    Bars,
    Pad,
    Disk,
    Page,
    System,
    Picture,
    Upscale,
    Frames,
    Clock,
    Speaker,
    Memory,
    Warning,
    Sharpen,
    Find,
    Again,
}

/// `which` around (`x`, `y`), in a square of about 38.
fn icon(items: &mut Vec<Item>, which: Icon, x: f32, y: f32, c: Rgba) {
    const K: f32 = 0.86;
    let at = |dx: f32, dy: f32| [x + dx * K, y + dy * K];
    let line = |items: &mut Vec<Item>, points: &[(f32, f32)], width: f32| {
        let points: Vec<[f32; 2]> = points.iter().map(|&(dx, dy)| at(dx, dy)).collect();
        stroke(items, &points, width * K, c);
    };
    let shape = |items: &mut Vec<Item>, [dx, dy, w, h]: [f32; 4], radius: f32, solid: bool| {
        let [left, top] = at(dx, dy);
        let (fill, outline) = if solid { (c, None) } else { (NONE, Some((3.0 * K, c))) };
        boxed(items, [left, top, w * K, h * K], radius * K, fill, outline);
    };
    let ring = |from: f32, steps: u8, radius: f32| -> Vec<(f32, f32)> {
        (0..=steps)
            .map(|i| {
                let a = (from + f32::from(i) * 18.0).to_radians();
                (radius * a.cos(), radius * a.sin())
            })
            .collect()
    };
    match which {
        Icon::Home => {
            line(items, &[(-20.0, -2.0), (0.0, -19.0), (20.0, -2.0)], 3.5);
            line(items, &[(-14.0, -4.0), (-14.0, 17.0), (14.0, 17.0), (14.0, -4.0)], 3.5);
        }
        Icon::Bars => {
            for (dx, top) in [(-14.0, 2.0), (0.0, -16.0), (14.0, -6.0)] {
                line(items, &[(dx, 16.0), (dx, top)], 6.0);
            }
        }
        Icon::Pad => {
            shape(items, [-22.0, -13.0, 44.0, 28.0], 13.0, false);
            line(items, &[(-15.0, 1.0), (-5.0, 1.0)], 3.0);
            line(items, &[(-10.0, -4.0), (-10.0, 6.0)], 3.0);
            shape(items, [7.0, -4.0, 7.0, 7.0], 3.5, true);
        }
        Icon::Disk => {
            for dy in [-17.0, -5.0, 7.0] {
                shape(items, [-18.0, dy, 36.0, 11.0], 5.0, false);
            }
        }
        Icon::Page => {
            shape(items, [-15.0, -19.0, 30.0, 38.0], 4.0, false);
            for dy in [-9.0, 0.0, 9.0] {
                line(items, &[(-7.0, dy), (7.0, dy)], 3.0);
            }
        }
        Icon::System => {
            line(items, &ring(0.0, 20, 11.0), 3.5);
            for i in 0..8u8 {
                let a = (f32::from(i) * 45.0).to_radians();
                line(items, &[(13.0 * a.cos(), 13.0 * a.sin()), (19.0 * a.cos(), 19.0 * a.sin())], 5.0);
            }
        }
        Icon::Picture => {
            shape(items, [-20.0, -16.0, 40.0, 29.0], 3.0, false);
            line(items, &[(-9.0, 19.0), (9.0, 19.0)], 3.5);
        }
        Icon::Upscale => {
            shape(items, [-19.0, 1.0, 18.0, 18.0], 3.0, false);
            line(items, &[(-3.0, 3.0), (17.0, -17.0)], 3.5);
            line(items, &[(4.0, -17.0), (17.0, -17.0), (17.0, -4.0)], 3.5);
        }
        Icon::Frames => {
            shape(items, [-19.0, -15.0, 28.0, 22.0], 4.0, false);
            shape(items, [-9.0, -5.0, 28.0, 22.0], 4.0, false);
        }
        Icon::Clock => {
            line(items, &ring(0.0, 20, 18.0), 3.5);
            line(items, &[(0.0, -10.0), (0.0, 0.0), (9.0, 5.0)], 3.5);
        }
        Icon::Speaker => {
            line(items, &[(-18.0, -6.0), (-9.0, -6.0), (1.0, -16.0), (1.0, 16.0), (-9.0, 6.0), (-18.0, 6.0), (-18.0, -6.0)], 3.0);
            line(items, &ring(-45.0, 5, 13.0), 3.0);
        }
        Icon::Memory => {
            shape(items, [-20.0, -11.0, 40.0, 22.0], 3.0, false);
            for dx in [-11.0, 0.0, 11.0] {
                line(items, &[(dx, -3.0), (dx, 3.0)], 4.0);
                line(items, &[(dx, 12.0), (dx, 17.0)], 3.0);
            }
        }
        Icon::Warning | Icon::Sharpen => {
            line(items, &[(0.0, -19.0), (19.0, 15.0), (-19.0, 15.0), (0.0, -19.0)], 3.5);
            line(items, &[(0.0, -6.0), (0.0, 4.0)], 3.5);
            if matches!(which, Icon::Warning) {
                shape(items, [-2.0, 7.0, 4.0, 4.0], 2.0, true);
            }
        }
        Icon::Find => {
            shape(items, [-17.0, -17.0, 26.0, 26.0], 13.0, false);
            line(items, &[(6.0, 6.0), (17.0, 17.0)], 4.5);
        }
        Icon::Again => {
            line(items, &ring(-40.0, 16, 16.0), 3.5);
            line(items, &[(4.0, -14.0), (13.0, -11.0), (15.0, -21.0)], 3.5);
        }
    }
}

fn category_icon(c: Category) -> Icon {
    match c {
        Category::Graphics => Icon::Picture,
        Category::Upscaling => Icon::Upscale,
        Category::Latency => Icon::Clock,
        Category::Controls => Icon::Pad,
        Category::Audio => Icon::Speaker,
        Category::Memory => Icon::Memory,
        Category::Advanced => Icon::Warning,
    }
}

/// The time of day as `h:mm AM`.
fn time_text(hour: u16, minute: u16) -> String {
    let half = if hour < 12 { "AM" } else { "PM" };
    format!("{}:{minute:02} {half}", (hour + 11) % 12 + 1)
}

/// The clock at the top right and, where there is a battery, its charge
/// above it: from Windows only.
fn clock(items: &mut Vec<Item>) {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    // SAFETY: plain queries into structures of ours.
    let (time, power) = unsafe {
        let mut time = std::mem::zeroed();
        GetLocalTime(&mut time);
        let mut power: SYSTEM_POWER_STATUS = std::mem::zeroed();
        let asked = GetSystemPowerStatus(&mut power) != 0;
        (time, asked.then_some(power))
    };
    const RIGHT_EDGE: f32 = 1760.0;
    let text = time_text(time.wHour, time.wMinute);
    let size = 64.0;
    write(items, [RIGHT_EDGE - text_width(&text, size, true), 156.0], size, true, WHITE, &text, 500.0);
    if let Some(p) = power.filter(|p| p.BatteryFlag & 128 == 0 && p.BatteryLifePercent <= 100) {
        let (x, y) = (RIGHT_EDGE - 34.0, 90.0);
        boxed(items, [x, y, 30.0, 16.0], 3.0, NONE, Some((2.0, WHITE)));
        boxed(items, [x + 31.0, y + 5.0, 3.0, 6.0], 1.0, WHITE, None);
        boxed(items, [x + 4.0, y + 4.0, 22.0 * f32::from(p.BatteryLifePercent) / 100.0, 8.0], 1.0, WHITE, None);
    }
}

fn value_of(s: &State, key: &str) -> String {
    s.opts
        .iter()
        .find(|o| o.def.key == key)
        .map_or_else(String::new, |o| o.env.as_ref().map_or_else(|| o.wanted.map_or("auto".to_owned(), |i| o.def.choices[i].text.to_owned()), |e| e.0.clone()))
}

fn tabs(panel: &mut Vec<Item>, g: &Guide) {
    let icons = [Icon::Home, Icon::Bars, Icon::Pad, Icon::Disk, Icon::Page, Icon::System];
    for (i, which) in icons.into_iter().enumerate() {
        let (x, y) = (148.0 + 82.0 * i as f32, 89.0);
        let active = g.tab == i;
        if g.focus == Focus::Tabs && active {
            focus(panel, [x - 37.0, y - 35.0, 74.0, 70.0], 10.0);
        }
        // The last tab's icon sits in a disc of its own.
        if i == TABS.len() - 1 {
            boxed(panel, [x - 24.0, y - 24.0, 48.0, 48.0], 24.0, if active { TILE_FOOT } else { TILE_GREY }, None);
        }
        icon(panel, which, x, y, if active { WHITE } else { FAINT });
        if active {
            boxed(panel, [x - 40.0, 138.0, 81.0, 6.0], 3.0, ACCENT, None);
        }
    }
}

/// A row's second line: its value or why it is greyed, and its colour.
fn second_line(s: &State, row: &Line, focused: bool) -> Option<(String, Rgba)> {
    let editing = s.guide.edit.filter(|_| focused);
    match (editing, &row.kind) {
        (Some(pick), Kind::Setting(o)) => {
            let opt = &s.opts[*o];
            let why = pick.checked_sub(1).and_then(|c| choice_unavailable(opt.def.target, opt.def.choices[c].value));
            Some(match why {
                Some(why) => (format!("< {} >  {why}", opt.text(pick.checked_sub(1))), AMBER),
                None => (format!("< {} >", opt.text(pick.checked_sub(1))), ACCENT),
            })
        }
        (Some(pick), Kind::Option(key)) => {
            let value = options::key(key).map_or("", |k| k.values[pick.min(k.values.len() - 1)]);
            Some((format!("< {value} >"), ACCENT))
        }
        _ => match &row.grey {
            Some(why) => Some((why.clone(), FAINT)),
            None => (!row.value.is_empty()).then(|| (row.value.clone(), SOFT)),
        },
    }
}

/// The first tab: large rows in two groups, and the quick buttons.
fn home(fixed: &mut Vec<Item>, panel: &mut Vec<Item>, s: &State, rows: &[Line], cursor: usize) {
    let g = &s.guide;
    let top = (cursor + 1).saturating_sub(HOME_ROWS);
    let mut y = 185.0;
    for (i, row) in rows.iter().enumerate().skip(top).take(HOME_ROWS) {
        if i == FIRST_GROUP {
            boxed(panel, [127.0, y + 16.0, 432.0, 2.0], 0.0, RULE, None);
            y += 42.0;
        }
        let focused = g.focus == Focus::List && i == cursor;
        if focused {
            focus(panel, [94.0, y, 514.0, 108.0], 9.0);
        }
        let grey = row.grey.is_some();
        if let Kind::Category(c) = row.kind {
            if i >= FIRST_GROUP {
                let (top, foot) = if grey { (TILE_GREY, TILE_GREY) } else { (TILE_TOP, TILE_FOOT) };
                shade(panel, [103.0, y + 8.5, 91.0, 91.0], 4.0, top, foot);
            }
            icon(panel, category_icon(c), 148.0, y + 54.0, if grey { FAINT } else { WHITE });
        }
        let colour = if grey { FAINT } else { WHITE };
        match second_line(s, row, focused) {
            Some((text, tint)) => {
                name(panel, [207.0, y + 39.0], colour, &row.label, 388.0);
                write(panel, [207.0, y + 74.0], SECOND, false, tint, &text, 388.0);
            }
            None => name(panel, [207.0, y + 54.0], colour, &row.label, 388.0),
        }
        y += 108.0;
    }
    for (i, which) in [Icon::Upscale, Icon::Frames, Icon::Sharpen, Icon::Find, Icon::Again].into_iter().enumerate() {
        let x = [98.0, 200.0, 304.0, 409.0, 511.0][i];
        let focused = g.focus == Focus::Quick && g.quick == i;
        let grey = i < 3 && s.opts.iter().position(|o| o.def.key == QUICK_KEYS[i]).and_then(|o| setting_unavailable(s, o)).is_some();
        if focused {
            focus(fixed, [x, 953.0, 92.0, 90.0], 7.0);
        } else {
            boxed(fixed, [x, 953.0, 92.0, 90.0], 6.0, SQUARE, None);
        }
        icon(fixed, which, x + 46.0, 998.0, if grey { FAINT } else { WHITE });
    }
}

/// How tall a row below a heading is.
fn row_height(s: &State, row: &Line) -> f32 {
    match row.kind {
        Kind::Info if row.label.is_empty() => 40.0,
        Kind::Info => 66.0,
        _ if row.grey.is_some() || !row.value.is_empty() => 114.0,
        _ => {
            let _ = s;
            75.0
        }
    }
}

/// The first row to show, from `top` as it was, so that the row at `cursor`
/// is wholly within `room`.
fn first_row(heights: &[f32], top: usize, cursor: usize, room: f32) -> usize {
    let mut top = top.min(cursor);
    while top < cursor && heights[top..=cursor].iter().sum::<f32>() > room {
        top += 1;
    }
    top
}

/// Where the list below a heading starts: lower under the warning.
fn list_top(g: &Guide) -> f32 {
    if g.view == View::Category(Category::Advanced) { LIST_TOP + 34.0 } else { LIST_TOP }
}

/// A tab or a category: a heading and its rows.
fn list(fixed: &mut Vec<Item>, panel: &mut Vec<Item>, s: &State, rows: &[Line], cursor: usize) {
    let g = &s.guide;
    let heading = match g.view {
        View::Category(c) => CATEGORIES.iter().find(|x| x.0 == c).map_or("", |x| x.1),
        View::Search => "Search settings",
        View::Root => TABS[g.tab],
    };
    // A long heading is set smaller, to stand whole.
    let size = (HEADING * 480.0 / text_width(heading, HEADING, true)).clamp(26.0, HEADING);
    write(fixed, [115.0, 183.0], size, true, WHITE, heading, 480.0);
    if g.view == View::Category(Category::Advanced) {
        write(fixed, [115.0, 232.0], 21.0, false, AMBER, "Warning: untested, effect not known.", 480.0);
    }
    let mut y = list_top(g);
    if rows.is_empty() {
        write(panel, [115.0, y + 37.0], TITLE, false, SOFT, "Nothing to change here.", 480.0);
    }
    let heights: Vec<f32> = rows.iter().map(|r| row_height(s, r)).collect();
    let top = first_row(&heights, g.top, cursor, LIST_BOTTOM - y);
    for (i, row) in rows.iter().enumerate().skip(top) {
        let height = heights[i];
        if y + height > LIST_BOTTOM {
            break;
        }
        let focused = g.focus == Focus::List && i == cursor;
        if focused {
            focus(panel, [94.0, y, 514.0, height], 9.0);
        }
        let colour = if row.grey.is_some() { FAINT } else { WHITE };
        if row.kind == Kind::Info && row.label.is_empty() {
            write(panel, [115.0, y + 20.0], 19.0, false, SOFT, &row.value, 480.0);
        } else if row.kind == Kind::Info {
            write(panel, [115.0, y + 20.0], 22.0, false, colour, &row.label, 480.0);
            let text = row.grey.as_ref().unwrap_or(&row.value);
            write(panel, [115.0, y + 47.0], 20.0, false, SOFT, text, 480.0);
        } else {
            match second_line(s, row, focused) {
                Some((text, tint)) => {
                    name(panel, [115.0, y + 40.0], colour, &row.label, 480.0);
                    write(panel, [115.0, y + 77.0], SECOND, false, tint, &text, 480.0);
                }
                None => name(panel, [115.0, y + height / 2.0], colour, &row.label, 480.0),
            }
        }
        y += height;
    }
}

fn scene(s: &State) -> Scene {
    let g = &s.guide;
    let rows = lines(s);
    let cursor = g.cursor.min(rows.len().saturating_sub(1));
    let mut panel = Vec::new();
    shade(&mut panel, [89.0, 38.0, 521.0, 1014.0], 14.0, PANEL_TOP, PANEL_FOOT);
    tabs(&mut panel, g);
    // The rows apart: they alone slide when the tab changes.
    let mut moving = Vec::new();
    if quick_row(g) {
        home(&mut panel, &mut moving, s, &rows, cursor);
    } else {
        list(&mut panel, &mut moving, s, &rows, cursor);
    }
    let mut items = Vec::new();
    beside(&mut items, s, &rows, cursor);
    clock(&mut items);
    Scene { dim: DIM, panel, list: moving, items, page: g.tab as u32, side: g.side }
}

/// The prompt for a button of the guide's: its controller glyph, or the key
/// that stands in for it while the keyboard is the device in use.
fn prompt(button: &str, key_prompts: bool) -> &'static str {
    if key_prompts {
        match button {
            "A" => "Enter",
            "B" => "Esc",
            "X" => "X",
            "Y" => "Y",
            "< >" => "\u{2190} \u{2192}",
            _ => "PgUp / PgDn",
        }
    } else {
        match button {
            "A" => "\u{F093}",
            "B" => "\u{F094}",
            "X" => "\u{F096}",
            "Y" => "\u{F095}",
            "< >" => "\u{F10E}",
            _ => "\u{F10C}\u{F10D}",
        }
    }
}

/// Beside the panel: what the buttons do, and below it what the selected row
/// is, why it cannot be changed and how it stands.
fn beside(items: &mut Vec<Item>, s: &State, rows: &[Line], cursor: usize) {
    let g = &s.guide;
    let buttons: &[(&str, &str)] = if g.letter.is_some() {
        &[("A", "Add the letter"), ("B", "Done"), ("X", "Delete"), ("< >", "Choose")]
    } else if g.edit.is_some() {
        &[("A", "Set"), ("B", "Cancel"), ("< >", "Choose")]
    } else {
        &[("A", "Select"), ("B", "Back"), ("Y", "Search"), ("X", "Reset to default"), ("LB/RB", "Switch tab")]
    };
    let mut y = 192.0;
    for &(name, what) in buttons {
        let button = prompt(name, g.key_prompts);
        let width = (text_width(button, 17.0, true) + 14.0).max(28.0);
        boxed(items, [662.0, y - 14.0, width, 28.0], 14.0, WHITE, None);
        write(items, [662.0 + (width - text_width(button, 17.0, true)) / 2.0, y], 17.0, true, [24, 22, 26, 255], button, width);
        write(items, [(662.0 + width + 13.0).max(703.0), y], TITLE, false, WHITE, what, 400.0);
        y += 47.0;
    }

    let (title, about, grey, status) = match g.focus {
        Focus::Tabs => (TABS[g.tab].to_owned(), String::new(), None, String::new()),
        Focus::Quick => {
            let (title, about) = [
                ("Upscaler", "Steps through the upscalers that work here."),
                ("Frame generation", "Steps through the counts the generator can make."),
                ("Sharpening", "Steps through the sharpening strengths."),
                ("Search settings", "Find a setting by its name."),
                ("Restart game", "Ends the game and starts it again."),
            ][g.quick.min(4)];
            let found = (g.quick < 3).then(|| s.opts.iter().position(|o| o.def.key == QUICK_KEYS[g.quick])).flatten();
            let title = found.map_or_else(|| title.to_owned(), |_| format!("{title}: {}", value_of(s, QUICK_KEYS[g.quick])));
            let (grey, status) = found.map_or((None, String::new()), |o| {
                (setting_unavailable(s, o), super::ours_status(s.opts[o].def.target))
            });
            (title, about.to_owned(), grey, status)
        }
        Focus::List => rows.get(cursor).filter(|r| r.kind != Kind::Info).map_or_else(
            || (String::new(), String::new(), None, String::new()),
            |r| (r.label.clone(), r.about.clone(), r.grey.clone(), r.status.clone()),
        ),
    };
    const X: f32 = 662.0;
    const ROOM: f32 = 560.0;
    let mut y = 470.0;
    if !title.is_empty() {
        write(items, [X, y], 28.0, true, WHITE, &title, ROOM);
        y += 40.0;
    }
    let mut block = |items: &mut Vec<Item>, text: &str, colour: Rgba, most: usize| {
        if text.is_empty() {
            return;
        }
        for line in wrapped(text, 21.0, ROOM).into_iter().take(most) {
            write(items, [X, y], 21.0, false, colour, &line, ROOM);
            y += 29.0;
        }
        y += 10.0;
    };
    block(items, &about, SOFT, 8);
    if let Some(why) = &grey {
        block(items, &format!("Not available: {why}."), AMBER, 4);
    }
    block(items, &status, SOFT, 4);
    if let Some(note) = &g.note {
        block(items, note, AMBER, 3);
    }
    if let Some(at) = g.letter {
        let letter = if LETTERS[at] == b' ' { "space".to_owned() } else { (LETTERS[at] as char).to_string() };
        block(items, &format!("Letter: < {letter} >"), ACCENT, 1);
    }
}

fn show(s: &mut State) {
    s.guide.made = Some(Instant::now());
    s.guide.key_prompts = crate::modules::gameinput::active::prompts_are_keys();
    if !quick_row(&s.guide) {
        let rows = lines(s);
        let heights: Vec<f32> = rows.iter().map(|r| row_height(s, r)).collect();
        if !heights.is_empty() {
            let cursor = s.guide.cursor.min(heights.len() - 1);
            s.guide.top = first_row(&heights, s.guide.top, cursor, LIST_BOTTOM - list_top(&s.guide));
        }
    }
    layer::show(scene(s));
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_step_over_what_cannot_be_taken() {
        assert_eq!(next_pick(4, 0, 1, |_| true), 1);
        assert_eq!(next_pick(4, 0, 1, |c| c != 1), 2);
        assert_eq!(next_pick(4, 3, 1, |c| c == 0), 0);
        assert_eq!(next_pick(4, 2, 1, |_| false), 2);
    }

    #[test]
    fn typing_goes_into_the_query() {
        let mut g = Guide::default();
        type_into(&mut g, b"SH A\x08X");
        assert_eq!(g.query, "sh x");
    }

    #[test]
    fn log_lines_lose_their_colours_and_time() {
        let line = "\u{1b}[2m2026-12-05T09:05:10.746122Z\u{1b}[0m \u{1b}[32m INFO\u{1b}[0m larp: hello";
        assert_eq!(plain(line), "INFO larp: hello");
        assert_eq!(plain("settings       written"), "settings       written");
    }

    #[test]
    fn the_list_scrolls_only_as_far_as_the_cursor_needs() {
        let rows = [100.0; 6];
        assert_eq!(first_row(&rows, 0, 2, 300.0), 0);
        assert_eq!(first_row(&rows, 0, 4, 300.0), 2);
        assert_eq!(first_row(&rows, 2, 3, 300.0), 2);
        assert_eq!(first_row(&rows, 2, 1, 300.0), 1);
    }

    #[test]
    fn the_clock_reads_in_half_days() {
        assert_eq!(time_text(0, 5), "12:05 AM");
        assert_eq!(time_text(12, 55), "12:55 PM");
        assert_eq!(time_text(23, 0), "11:00 PM");
    }

    #[test]
    fn long_paths_keep_their_end() {
        assert_eq!(tail_of("abcdef", 6), "abcdef");
        assert_eq!(tail_of("abcdefgh", 6), "..efgh");
    }
}
