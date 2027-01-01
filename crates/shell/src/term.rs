//! A shell of the user inside Smooth: Windows runs it behind a pseudo console, and what it writes becomes a grid of letters that a
//! view paints. Nothing of it exists before somebody opens it, and it ends with Smooth.
use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::term::{self, TermMode};
use alacritty_terminal::tty::{self, Options, Shell};
use alacritty_terminal::vte::ansi::{Color as Ink, CursorShape, NamedColor, Rgb};
use smooth_core::color::{rgb, Color};
use smooth_core::letter::Extra;
use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, OnceLock};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Lines that can be scrolled back to.
const HISTORY: usize = 5000;
/// So many lines are searched for what a command has written, and so many of the last ones are told.
const LOOKED: i32 = 2000;
const SAID: usize = 200;
/// The ground is dark in both looks, as programs choose their colours for that.
pub const GROUND: Color = rgb(0x1f1e1d);
const TEXT: Color = rgb(0xe8e6dc);
const CHOSEN: Color = rgb(0x4a4843);
const ANSI: [u32; 16] = [
    0x3d3d3a, 0xe5776a, 0x8fb573, 0xd9b36c, 0x7fa6d9, 0xb795cf, 0x73b5b0, 0xd6d3c7, //
    0x87867f, 0xf0958a, 0xa9cc8f, 0xebca8a, 0x9dbdeb, 0xcdb0e3, 0x92ceca, 0xfaf9f5,
];

/// What the shell has to say to Smooth.
pub enum News {
    /// Something looks different. Said once, until somebody has looked.
    Changed,
    Title(String),
    /// A program has copied that.
    Copy(String),
    End,
}

/// How a command is getting on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Running,
    Done,
    Failed,
    /// The user has pressed Ctrl+C.
    Stopped,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    /// Empty if it was typed in the shell.
    pub line: String,
    pub how: How,
}
/// Each prompt says in the title which one it is, and whether what came before it went well. That way nobody has to look again and again
/// whether something still runs. The prompt of the user stays as it is.
const MARK: &str = "smooth:";
const PROMPT: &str = "$global:SmoothN=0; $global:SmoothP=$function:prompt; function global:prompt { $k=$?; $global:SmoothN++; \
    $Host.UI.RawUI.WindowTitle='smooth:'+$global:SmoothN+':'+[int]$k; & $global:SmoothP }";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub cols: u16,
    pub rows: u16,
}
impl Dimensions for Grid {
    fn total_lines(&self) -> usize {
        self.rows as usize
    }
    fn screen_lines(&self) -> usize {
        self.rows as usize
    }
    fn columns(&self) -> usize {
        self.cols as usize
    }
}
impl From<Grid> for WindowSize {
    fn from(g: Grid) -> Self {
        // The size of a cell only matters to programs that draw pictures.
        WindowSize { num_lines: g.rows, num_cols: g.cols, cell_width: 8, cell_height: 16 }
    }
}

struct Inner {
    tell: Box<dyn Fn(News) + Send + Sync>,
    to: OnceLock<EventLoopSender>,
    /// There is something new, and that has been said.
    told: AtomicBool,
}
#[derive(Clone)]
struct Ear(Arc<Inner>);
impl EventListener for Ear {
    fn send_event(&self, e: Event) {
        let write = |s: String| {
            if let Some(to) = self.0.to.get() {
                let _ = to.send(Msg::Input(s.into_bytes().into()));
            }
        };
        match e {
            Event::Wakeup if !self.0.told.swap(true, SeqCst) => (self.0.tell)(News::Changed),
            Event::Title(t) => (self.0.tell)(News::Title(t)),
            Event::ResetTitle => (self.0.tell)(News::Title(String::new())),
            Event::ClipboardStore(_, t) => (self.0.tell)(News::Copy(t)),
            Event::PtyWrite(s) => write(s),
            // Programs ask for the ground to know whether it is dark.
            Event::ColorRequest(i, say) => write(say(to_rgb(standard(i)))),
            Event::Exit => (self.0.tell)(News::End),
            _ => {}
        }
    }
}

/// Letters next to each other that look the same.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub row: usize,
    pub col: usize,
    pub cells: usize,
    pub text: String,
    pub ink: Color,
    pub ground: Option<Color>,
    pub bold: bool,
    pub under: bool,
    pub through: bool,
}
/// What there is to see.
#[derive(Default)]
pub struct Sight {
    pub runs: Vec<Run>,
    /// Row and column, while it is in sight.
    pub cursor: Option<(usize, usize)>,
    /// How many lines it is scrolled back, and how many there are.
    pub back: (usize, usize),
}

pub struct Terminal {
    grid: Arc<FairMutex<term::Term<Ear>>>,
    ear: Ear,
    /// How many prompts there have been, and the one that ends what runs.
    prompts: u32,
    until: u32,
    pub task: Option<Task>,
    stopped: bool,
    /// Where the command was written: how many lines were above it, and how wide they were.
    from: (usize, u16),
    /// Which one this is: an earlier one may still have something to say.
    pub run: u32,
    pub size: Grid,
    /// What a program calls itself.
    pub title: String,
    /// What an input method is putting together.
    pub preedit: String,
    /// Whether it gets what is typed.
    pub awake: bool,
}
impl Drop for Terminal {
    fn drop(&mut self) {
        // The console closes with it, and Windows ends whatever still runs in there.
        self.send(Msg::Shutdown);
    }
}

impl Terminal {
    pub fn start(run: u32, size: Grid, dir: PathBuf, tell: impl Fn(News) + Send + Sync + 'static) -> std::io::Result<Terminal> {
        let shell = smooth_platform::util::system(r"WindowsPowerShell\v1.0\powershell.exe");
        let env = [("TERM", "xterm-256color"), ("COLORTERM", "truecolor")].map(|(k, v)| (k.to_string(), v.to_string()));
        let options = Options {
            shell: Some(Shell::new(shell, vec!["-NoLogo".into(), "-NoExit".into(), "-Command".into(), format!("\"{PROMPT}\"")])),
            working_directory: Some(dir).filter(|d| d.is_dir()),
            env: env.into(),
            ..Default::default()
        };
        smooth_platform::util::hear_ctrl_c();
        let pty = tty::new(&options, size.into(), 0)?;
        let ear = Ear(Arc::new(Inner { tell: Box::new(tell), to: OnceLock::new(), told: AtomicBool::new(false) }));
        let config = term::Config { scrolling_history: HISTORY, ..Default::default() };
        let grid = Arc::new(FairMutex::new(term::Term::new(config, &size, ear.clone())));
        let events = EventLoop::new(grid.clone(), ear.clone(), pty, true, false)?;
        let _ = ear.0.to.set(events.channel());
        events.spawn();
        Ok(Terminal { grid, ear, prompts: 0, until: 0, task: None, stopped: false, from: (0, 0), run, size, title: String::new(), preedit: String::new(), awake: false })
    }
    fn send(&self, m: Msg) {
        if let Some(to) = self.ear.0.to.get() {
            let _ = to.send(m);
        }
    }
    fn write(&self, b: impl Into<Cow<'static, [u8]>>) {
        let b = b.into();
        if !b.is_empty() {
            self.send(Msg::Input(b));
        }
    }
    /// Somebody looks now; the next change is news again.
    pub fn looked(&self) {
        self.ear.0.told.store(false, SeqCst);
    }
    pub fn resize(&mut self, size: Grid) {
        if self.size != size {
            self.size = size;
            self.grid.lock().resize(size);
            self.send(Msg::Resize(size.into()));
        }
    }
    pub fn running(&self) -> bool {
        self.task.as_ref().is_some_and(|t| t.how == How::Running)
    }
    fn begin(&mut self, line: &str) {
        // The first prompt only says that the shell is there.
        self.until = self.prompts.max(1) + 1;
        {
            let g = self.grid.lock();
            self.from = ((g.grid().history_size() as i32 + g.grid().cursor.point.line.0).max(0) as usize, self.size.cols);
        }
        self.task = Some(Task { line: line.into(), how: How::Running });
    }
    /// There is another title. `true`: with that, what ran has ended.
    pub fn titled(&mut self, s: String) -> bool {
        let Some((n, ok)) = s.strip_prefix(MARK).and_then(|r| r.split_once(':')) else {
            self.title = s;
            return false;
        };
        self.prompts = n.parse().unwrap_or(self.prompts);
        self.title.clear();
        let over = self.running() && self.prompts >= self.until;
        if let Some(t) = self.task.as_mut().filter(|_| over) {
            t.how = match ok {
                _ if self.stopped => How::Stopped,
                "1" => How::Done,
                _ => How::Failed,
            };
            self.stopped = false;
        }
        over
    }

    // What goes in.

    /// What was typed goes to the end of all, wherever one has scrolled.
    fn enter(&self, b: impl Into<Cow<'static, [u8]>>) {
        {
            let mut g = self.grid.lock();
            g.selection = None;
            g.scroll_display(Scroll::Bottom);
        }
        self.write(b);
    }
    /// A key that is no letter. `false`: it means nothing here, and may come as a letter.
    pub fn key(&self, k: VIRTUAL_KEY, held: Held) -> bool {
        let page = match k {
            VK_PRIOR if held.shift => Some(Scroll::PageUp),
            VK_NEXT if held.shift => Some(Scroll::PageDown),
            _ => None,
        };
        if let Some(p) = page {
            self.grid.lock().scroll_display(p);
            return true;
        }
        let app = self.grid.lock().mode().contains(TermMode::APP_CURSOR);
        let Some(b) = key_bytes(k, held, app) else { return false };
        self.enter(b);
        true
    }
    pub fn letter(&mut self, c: char) {
        if c == '\r' && !self.running() && self.prompts > 0 {
            self.begin("");
        }
        self.stopped |= c == '\u{3}' && self.running();
        let b = match c {
            // Backspace and Ctrl+Backspace arrive the other way round.
            '\u{8}' => vec![0x7f],
            '\u{7f}' => vec![0x08],
            c => c.to_string().into_bytes(),
        };
        self.enter(b);
    }
    pub fn text(&self, s: &str) {
        self.enter(s.to_string().into_bytes());
    }
    /// One line, as if it had been typed.
    pub fn run(&mut self, line: &str) {
        self.begin(line);
        self.enter(format!("{}\r", pasted(line, false)).into_bytes());
    }
    pub fn paste(&self, s: &str) {
        let whole = self.grid.lock().mode().contains(TermMode::BRACKETED_PASTE);
        self.enter(pasted(s, whole).into_bytes());
    }

    // What is chosen with the pointer. Places count in cells from the top left corner.

    fn point(&self, x: f32, y: f32, back: usize) -> (Point, Side) {
        let col = x.clamp(0.0, self.size.cols as f32 - 0.01);
        let row = y.clamp(0.0, self.size.rows as f32 - 0.01) as i32;
        (Point::new(Line(row - back as i32), Column(col as usize)), if col.fract() < 0.5 { Side::Left } else { Side::Right })
    }
    pub fn choose(&self, x: f32, y: f32, begin: bool) {
        let mut g = self.grid.lock();
        let (p, side) = self.point(x, y, g.grid().display_offset());
        match &mut g.selection {
            Some(s) if !begin => s.update(p, side),
            s => *s = Some(Selection::new(SelectionType::Simple, p, side)),
        }
    }
    /// What is chosen; it is let go by asking.
    pub fn take_chosen(&self) -> Option<String> {
        let mut g = self.grid.lock();
        let s = g.selection_to_string().filter(|s| !s.is_empty());
        g.selection = None;
        s
    }
    /// The wheel: back through what was said, or for a program that fills the whole grid, to that.
    pub fn wheel(&self, lines: i32, x: f32, y: f32) {
        let mut g = self.grid.lock();
        let mode = *g.mode();
        if mode.intersects(TermMode::MOUSE_MODE) && mode.contains(TermMode::SGR_MOUSE) {
            let (p, _) = self.point(x, y, 0);
            let one = format!("\x1b[<{};{};{}M", if lines > 0 { 64 } else { 65 }, p.column.0 + 1, p.line.0 + 1);
            drop(g);
            self.write(one.repeat(lines.unsigned_abs() as usize).into_bytes());
        } else if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) {
            drop(g);
            let one = key_bytes(if lines > 0 { VK_UP } else { VK_DOWN }, Held::default(), mode.contains(TermMode::APP_CURSOR)).unwrap_or_default();
            self.write(one.repeat(lines.unsigned_abs() as usize));
        } else {
            g.scroll_display(Scroll::Delta(lines));
        }
    }

    /// What the last command has written, once it is over.
    pub fn output(&self) -> Option<Extra> {
        let t = self.task.as_ref().filter(|_| !self.running())?;
        let said = {
            let g = self.grid.lock();
            written(&g, self.from, &t.line)
        };
        Some(Extra::output(&t.line, &said, t.how == How::Failed))
    }
    pub fn sight(&self) -> Sight {
        see(&self.grid.lock())
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Held {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}
/// What stands between the line with the command and the prompt after it, or the end of that. `from`: how many lines were above the
/// command, and how wide they were. That only helps as long as no line was broken anew or has fallen out of the history.
fn written<T>(g: &term::Term<T>, (from, cols): (usize, u16), line: &str) -> String {
    let (above, now) = (g.grid().history_size(), g.grid().cursor.point.line.0);
    let known = g.columns() == cols as usize && above < HISTORY && from as i32 <= above as i32 + now;
    let first = if known { from as i32 - above as i32 } else { (now - LOOKED).max(-(above as i32)) };
    let first = first.max(now - LOOKED);
    let all = g.bounds_to_string(Point::new(Line(first), Column(0)), Point::new(Line(now), g.last_column()));
    between(&all, line, known)
}
/// `known`: it begins with the command.
fn between(all: &str, line: &str, known: bool) -> String {
    let mut all: Vec<&str> = all.lines().map(str::trim_end).collect();
    // The next prompt.
    all.pop();
    let is = |l: &&str| !line.is_empty() && l.ends_with(line.trim_end());
    let at = if known { all.iter().take(3).position(is) } else { all.iter().rposition(is) };
    let all = &all[at.map_or(0, |i| i + 1)..];
    let from = all.iter().position(|l| !l.is_empty()).unwrap_or(all.len());
    let to = all.iter().rposition(|l| !l.is_empty()).map_or(from, |i| i + 1);
    let all = &all[from..to];
    let out = all.len().saturating_sub(SAID);
    let end = all[out..].join("\n");
    if out > 0 {
        format!("[… {out} lines left out here …]\n{end}")
    } else {
        end
    }
}
/// What a terminal sends for a key. Letters, also those with Ctrl, come as letters.
fn key_bytes(k: VIRTUAL_KEY, h: Held, app: bool) -> Option<Vec<u8>> {
    let m = 1 + h.shift as u8 + 2 * h.alt as u8 + 4 * h.ctrl as u8;
    let letter = |c: char| if m > 1 { format!("\x1b[1;{m}{c}") } else { format!("\x1b{}{c}", if app { 'O' } else { '[' }) };
    let number = |n: u8| if m > 1 { format!("\x1b[{n};{m}~") } else { format!("\x1b[{n}~") };
    let s = match k {
        VK_UP => letter('A'),
        VK_DOWN => letter('B'),
        VK_RIGHT => letter('C'),
        VK_LEFT => letter('D'),
        VK_HOME => letter('H'),
        VK_END => letter('F'),
        VK_INSERT => number(2),
        VK_DELETE => number(3),
        VK_PRIOR => number(5),
        VK_NEXT => number(6),
        VK_F1 | VK_F2 | VK_F3 | VK_F4 => {
            let c = (b'P' + (k.0 - VK_F1.0) as u8) as char;
            if m > 1 {
                format!("\x1b[1;{m}{c}")
            } else {
                format!("\x1bO{c}")
            }
        }
        k if (VK_F5.0..=VK_F12.0).contains(&k.0) => number([15, 17, 18, 19, 20, 21, 23, 24][(k.0 - VK_F5.0) as usize]),
        VK_TAB if h.shift => "\x1b[Z".into(),
        // A new line in what is being written, instead of sending it.
        VK_RETURN if h.shift || h.alt => "\x1b\r".into(),
        // Windows keeps letters with Alt for menus. Those with AltGr come as what they are.
        k if h.alt && !h.ctrl && (VK_A.0..=VK_Z.0).contains(&k.0) => {
            let c = k.0 as u8 as char;
            format!("\x1b{}", if h.shift { c } else { c.to_ascii_lowercase() })
        }
        _ => return None,
    };
    Some(s.into_bytes())
}
/// `whole`: the program wants to know where it begins and ends.
fn pasted(s: &str, whole: bool) -> String {
    // Nothing in it may end it early, or press keys.
    let clean: String = s.replace("\r\n", "\r").chars().map(|c| if c == '\n' { '\r' } else { c }).filter(|c| !c.is_control() || matches!(c, '\r' | '\t')).collect();
    if whole {
        format!("\x1b[200~{clean}\x1b[201~")
    } else {
        // The break at the end of a copied line does not start it.
        clean.trim_end_matches('\r').into()
    }
}

fn to_rgb(c: Color) -> Rgb {
    let b = |v: f32| (v * 255.0).round() as u8;
    Rgb { r: b(c.r), g: b(c.g), b: b(c.b) }
}
fn of_rgb(c: Rgb) -> Color {
    rgb((c.r as u32) << 16 | (c.g as u32) << 8 | c.b as u32)
}
/// The colour with that number, as long as no program has changed it.
pub fn standard(i: usize) -> Color {
    const STEPS: [u32; 6] = [0, 95, 135, 175, 215, 255];
    match i {
        0..16 => rgb(ANSI[i]),
        16..232 => {
            let n = i - 16;
            rgb(STEPS[n / 36] << 16 | STEPS[n / 6 % 6] << 8 | STEPS[n % 6])
        }
        232..256 => rgb((8 + 10 * (i as u32 - 232)) * 0x010101),
        i if i == NamedColor::Background as usize => GROUND,
        i if (NamedColor::DimBlack as usize..=NamedColor::DimWhite as usize).contains(&i) => rgb(ANSI[i - NamedColor::DimBlack as usize]).mix(GROUND, 0.35),
        i if i == NamedColor::DimForeground as usize => TEXT.mix(GROUND, 0.35),
        _ => TEXT,
    }
}
fn ink(c: Ink, own: &Colors) -> Color {
    let known = |i: usize| own[i].map_or_else(|| standard(i), of_rgb);
    match c {
        Ink::Spec(c) => of_rgb(c),
        Ink::Indexed(i) => known(i as usize),
        Ink::Named(n) => known(n as usize),
    }
}
/// Letters that the typeface of the grid has itself, so that many of them in a row stay in their cells.
fn even(c: char) -> bool {
    matches!(c as u32, 0x20..0x7f | 0xa0..0x250 | 0x1e00..0x1f00 | 0x2500..0x25a0)
}
fn see<T: EventListener>(t: &term::Term<T>) -> Sight {
    let all = t.renderable_content();
    let back = all.display_offset;
    let mut runs: Vec<Run> = vec![];
    // Whether more may join the last one.
    let mut open = false;
    for cell in all.display_iter {
        let row = (cell.point.line.0 + back as i32).max(0) as usize;
        let col = cell.point.column.0;
        let f = cell.flags;
        if f.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
            continue;
        }
        let (mut fg, mut bg) = (ink(cell.fg, all.colors), (cell.bg != Ink::Named(NamedColor::Background)).then(|| ink(cell.bg, all.colors)));
        if f.contains(Flags::INVERSE) {
            (fg, bg) = (bg.unwrap_or(GROUND), Some(fg));
        }
        if f.contains(Flags::DIM) {
            fg = fg.mix(bg.unwrap_or(GROUND), 0.4);
        }
        if all.selection.is_some_and(|s| s.contains(cell.point)) {
            bg = Some(CHOSEN);
        }
        let c = if f.contains(Flags::HIDDEN) || cell.c.is_control() { ' ' } else { cell.c };
        let more = cell.zerowidth().unwrap_or_default();
        let (cells, plain) = (if f.contains(Flags::WIDE_CHAR) { 2 } else { 1 }, even(c) && more.is_empty());
        let (bold, under, through) = (f.contains(Flags::BOLD), f.intersects(Flags::ALL_UNDERLINES), f.contains(Flags::STRIKEOUT));
        match runs.last_mut() {
            Some(r) if open && plain && r.row == row && r.col + r.cells == col && (r.ink, r.ground, r.bold, r.under, r.through) == (fg, bg, bold, under, through) => {
                r.text.push(c);
                r.cells += cells;
            }
            _ => {
                let text = std::iter::once(c).chain(more.iter().copied()).collect();
                runs.push(Run { row, col, cells, text, ink: fg, ground: bg, bold, under, through });
                open = plain;
            }
        }
    }
    runs.retain(|r| r.ground.is_some() || r.under || r.through || !r.text.trim().is_empty());
    let at = all.cursor.point;
    let row = at.line.0 + back as i32;
    let cursor = (all.cursor.shape != CursorShape::Hidden && (0..t.screen_lines() as i32).contains(&row)).then_some((row as usize, at.column.0));
    Sight { runs, cursor, back: (back, t.history_size()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::vte::ansi::Processor;
    use std::sync::mpsc::channel;
    use std::time::{Duration, Instant};

    fn shown(cols: u16, rows: u16, said: &str) -> term::Term<VoidListener> {
        let mut t = term::Term::new(Default::default(), &Grid { cols, rows }, VoidListener);
        Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new().advance(&mut t, said.as_bytes());
        t
    }
    #[test]
    fn letters_that_look_the_same_are_drawn_together() {
        let s = see(&shown(20, 3, "ab \x1b[1;31mcd\x1b[0m\r\nTiếng Việt 字x"));
        let got: Vec<_> = s.runs.iter().map(|r| (r.row, r.col, r.cells, r.text.trim_end(), r.bold)).collect();
        assert_eq!(got, [(0, 0, 3, "ab", false), (0, 3, 2, "cd", true), (1, 0, 11, "Tiếng Việt", false), (1, 11, 2, "字", false), (1, 13, 7, "x", false)]);
        assert_eq!((s.cursor, s.back), (Some((1, 14)), (0, 0)));
        assert_eq!(s.runs[0].ink, TEXT);
        // Turned round, and in a colour of its own.
        let s = see(&shown(4, 1, "\x1b[7ma\x1b[0;48;2;1;2;3m \x1b[0m\x1b[?25l"));
        assert_eq!((s.runs[0].ink, s.runs[0].ground, s.runs[1].ground, s.cursor), (GROUND, Some(TEXT), Some(rgb(0x010203)), None));
    }
    #[test]
    fn what_a_command_has_written_is_found() {
        let said = "old\r\nPS C:\\> ping x\r\n\r\nReply 1  \r\nReply 2\r\n\r\nPS C:\\> ";
        for (rows, from) in [(20, 1), (3, 1)] {
            let t = shown(30, rows, said);
            assert_eq!(written(&t, (from, 30), "ping x"), "Reply 1\nReply 2", "{rows}");
            // The panel has another width by now, so the command is looked for.
            assert_eq!(written(&t, (17, 44), "ping x"), "Reply 1\nReply 2", "{rows}");
        }
        // The screen was wiped meanwhile.
        assert_eq!(written(&shown(30, 5, "PS C:\\> "), (40, 30), "cls"), "");
        // Typed by hand: the line itself says what it was.
        assert_eq!(written(&shown(30, 9, "PS> dir\r\na\r\nPS> "), (0, 30), ""), "PS> dir\na");
        let many: String = (0..500).map(|i| format!("{i}\r\n")).collect();
        let s = written(&shown(30, 9, &format!("PS> x y\r\n{many}PS> ")), (0, 30), "x y");
        assert!(s.starts_with("[… 300 lines left out here …]\n300\n") && s.ends_with("\n499"), "{s}");
        // A line that was broken is one.
        let t = shown(10, 9, "PS> x y\r\n0123456789abc\r\nPS> ");
        assert_eq!(written(&t, (0, 10), "x y"), "0123456789abc");
    }
    #[test]
    fn scrolls_back() {
        let mut t = shown(5, 2, "1\r\n2\r\n3\r\n4");
        t.scroll_display(Scroll::Delta(1));
        let s = see(&t);
        assert_eq!((s.runs[0].text.trim(), s.runs[0].row, s.back, s.cursor), ("2", 0, (1, 2), None));
    }
    #[test]
    fn keys_are_what_programs_expect() {
        let key = |k, ctrl, shift, alt, app| key_bytes(k, Held { ctrl, shift, alt }, app).map(|b| String::from_utf8(b).unwrap());
        assert_eq!(key(VK_UP, false, false, false, false).as_deref(), Some("\x1b[A"));
        assert_eq!(key(VK_UP, false, false, false, true).as_deref(), Some("\x1bOA"));
        assert_eq!(key(VK_LEFT, true, false, false, true).as_deref(), Some("\x1b[1;5D"));
        assert_eq!(key(VK_DELETE, false, false, false, false).as_deref(), Some("\x1b[3~"));
        assert_eq!(key(VK_F1, false, false, false, false).as_deref(), Some("\x1bOP"));
        assert_eq!(key(VK_F12, false, true, false, false).as_deref(), Some("\x1b[24;2~"));
        assert_eq!(key(VK_TAB, false, true, false, false).as_deref(), Some("\x1b[Z"));
        assert_eq!(key(VK_RETURN, false, true, false, false).as_deref(), Some("\x1b\r"));
        assert_eq!(key(VK_B, false, false, true, false).as_deref(), Some("\x1bb"));
        for k in [VK_RETURN, VK_TAB, VK_BACK, VK_ESCAPE, VK_A] {
            assert_eq!(key(k, false, false, false, false), None);
        }
        assert_eq!(key(VK_Q, true, false, true, false), None, "AltGr");
    }
    #[test]
    fn what_is_pasted_cannot_press_keys() {
        assert_eq!(pasted("a\r\nb\nc\n", false), "a\rb\rc");
        assert_eq!(pasted("x\x1b[201~\x03y\t", true), "\x1b[200~x[201~y\t\x1b[201~");
    }
    #[test]
    fn a_shell_answers_and_ends() {
        let ((to, from), (name, titles)) = (channel(), channel());
        let to = std::sync::Mutex::new((to, name));
        let mut t = Terminal::start(1, Grid { cols: 80, rows: 24 }, std::env::temp_dir(), move |n| {
            let to = to.lock().unwrap();
            let _ = match n {
                News::Title(s) => to.1.send(s).is_ok(),
                n => to.0.send(matches!(n, News::End)).is_ok(),
            };
        })
        .unwrap();
        let until = Instant::now() + Duration::from_secs(60);
        let text = |t: &Terminal| t.sight().runs.iter().map(|r| r.text.clone()).collect::<String>();
        let wait = |t: &Terminal, what: &str| {
            while !text(t).contains(what) {
                assert!(Instant::now() < until, "{what}: {}", text(t));
                std::thread::sleep(Duration::from_millis(30));
            }
        };
        wait(&t, "PS ");
        t.resize(Grid { cols: 100, rows: 30 });
        t.text("'sm' + 'ooth ' + $Host.UI.RawUI.WindowSize.Width\r");
        wait(&t, "smooth 100");
        // Whoever listens tells it the titles.
        let settle = |t: &mut Terminal| {
            while t.running() {
                assert!(Instant::now() < until, "ends: {}", text(t));
                if let Ok(s) = titles.recv_timeout(Duration::from_millis(100)) {
                    t.titled(s);
                }
            }
            t.task.as_ref().map(|t| t.how)
        };
        t.run("1..80 | % { \"n$_\" }");
        assert!(t.running());
        assert_eq!(settle(&mut t), Some(How::Done));
        wait(&t, "n80");
        let all = t.sight().back;
        t.wheel(3, 5.0, 5.0);
        assert!(all.0 == 0 && all.1 > 40 && t.sight().back.0 == 3, "{all:?} {:?}", t.sight().back);
        // Whoever runs the tests may have told them not to listen.
        t.run("ping -t 127.0.0.1");
        wait(&t, "TTL=");
        t.letter('\u{3}');
        assert_eq!(settle(&mut t), Some(How::Stopped));
        t.run("cmd /c exit 3");
        assert_eq!(settle(&mut t), Some(How::Failed));
        std::thread::sleep(Duration::from_millis(300));
        t.text("exit\r");
        while !from.recv_timeout(until.saturating_duration_since(Instant::now())).expect("it says when it ends") {}
    }
}
