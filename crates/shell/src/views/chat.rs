//! A conversation with Claude, who can work in a folder through the Claude Code of the user.
use super::{diff, letter, prose, spark, worklist};
use crate::state::*;
use crate::ui::*;
use smooth_core::change::Change;
use smooth_core::chat::{folder_name, named, pieces, Ask, By, Piece, Word, MODES};
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};

const PAD: f32 = 18.0;
const SIZE: f32 = 13.5;
const SMALL: f32 = 12.5;
const GAP: f32 = 12.0;
/// Around the words of the user.
const IN: (f32, f32) = (13.0, 9.0);
/// So many of the newest turns are shown, and of the steps between two answers.
const SHOWN: usize = 80;
const STEPS: usize = 4;
const STEP: f32 = 22.0;
const OPTION: f32 = 36.0;
const FIELD: f32 = 44.0;
const AGAIN: f32 = 32.0;
/// How wide the panel is with a shell in it, how high that is, and the line above it.
const WIDE: f32 = 640.0;
const DOCK: f32 = 244.0;
/// Its size when there is to be more room, on a screen that has as much.
const LARGE: (f32, f32) = (720.0, 860.0);
const HEAD: f32 = 32.0;
/// The size of code, and the room for its buttons.
const CODE: f32 = 12.0;
const BUTTONS: f32 = 60.0;
/// The conversation and its mark never have less room than this because of the tasks.
const LEFT: f32 = 160.0;
pub const TITLE: &str = "Chat with Claude";

/// How much of a conversation there is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub turns: usize,
    bytes: usize,
    pub asks: usize,
    /// Lines of backticks: a block looks different once it has ended.
    pub ticks: usize,
    /// What steps have changed, and how much of it is open.
    pub changes: usize,
    pub open: usize,
    /// Steps that are only counted since their answer is there.
    pub folded: usize,
}
pub fn seen(st: &State) -> Seen {
    if letter::lists(st) {
        return Seen { turns: 0, bytes: 0, asks: 0, ticks: usize::MAX, changes: 0, open: 0, folded: 0 };
    }
    let turns = &st.chat.now.turns;
    let (changes, open) = turns.iter().fold((0, 0), |(n, o), t| (n + t.change.is_some() as usize, o + t.all as usize + t.change.as_ref().is_some_and(|c| c.open) as usize));
    Seen {
        turns: turns.len(),
        bytes: turns.last().map_or(0, |t| t.text.len()),
        asks: st.chat.asks.len(),
        ticks: turns.last().map_or(0, |t| t.text.matches("```").count()),
        changes,
        open,
        folded: folded(st),
    }
}
/// Whether the steps before turn `n` are over, and something was said after them.
fn over(chat: &smooth_core::chat::Chat, n: usize) -> bool {
    let after = chat.now.turns.get(n..).unwrap_or_default();
    after.first().is_some_and(|t| t.by == By::Claude) && (!chat.busy || after.iter().any(|t| t.by == By::User))
}
fn folded(st: &State) -> usize {
    let turns = &st.chat.now.turns;
    let asked = if st.chat.busy { turns.iter().rposition(|t| t.by == By::User).unwrap_or(0) } else { turns.len() };
    turns[..asked].iter().filter(|t| t.by == By::Step).count()
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let h = if st.docked() { 580.0 + dock_high(st) + GAP } else { 580.0 };
    (width(st, ctx, st.docked()), if st.chat.large { h.max(LARGE.1) } else { h }.min(ctx.h - 90.0))
}
/// `shell`: there is one in it.
fn width(st: &State, ctx: Ctx, shell: bool) -> f32 {
    if st.chat.large {
        LARGE.0
    } else if shell {
        WIDE
    } else {
        460.0
    }
    .min(ctx.w - 24.0)
}
fn dock_high(st: &State) -> f32 {
    if st.folded {
        HEAD
    } else {
        DOCK
    }
}
/// The ground of the letters of a shell below the conversation.
pub fn dock(st: &State, ctx: Ctx) -> (f32, f32) {
    (width(st, ctx, true) - PAD * 2.0, DOCK - HEAD)
}
/// A shell beside the conversation, to see how far a command has got.
fn shell(ui: &mut Ui, mut a: Rect) {
    let mut top = a.cut_top(HEAD);
    top.cut_bottom(4.0);
    ui.icon_button(top.cut_right(28.0), g::CLOSE, "End the terminal", Act::TermEnd);
    top.cut_right(4.0);
    ui.icon_button(top.cut_right(28.0), g::ENLARGE, "Larger", Act::Open(What::Terminal));
    top.cut_right(8.0);
    if ui.st.term.as_ref().is_some_and(|t| t.task.is_some() && !t.running()) {
        let label = "Show it to Claude";
        let w = ui.p.measure(label, 13.0, 600).ceil() + 24.0;
        ui.button(top.cut_right(w), None, label, Kind::Normal, Act::TermShow);
        top.cut_right(8.0);
    }
    let shut = ui.st.folded;
    let label = if shut { "Open the terminal again" } else { "Leave only this line" };
    ui.p.icon(if shut { g::UP } else { g::DOWN }, top.cut_right(14.0), 8.0, ui.c.dim);
    ui.spot(rect(top.x, top.y, top.w + 14.0, top.h), label, 8.0, Act::TermFold).tip = Some(label.into());
    top.cut_right(6.0);
    top.cut_left(4.0);
    super::terminal::task(ui, top);
    if !shut {
        super::terminal::pane(ui, a);
    }
}

pub fn draw(ui: &mut Ui) {
    // Last, so that a click goes to what lies on top.
    if let Some(line) = panel(ui) {
        hints(ui, line);
    }
}
/// All but what may lie upon it. Returns where one writes.
fn panel(ui: &mut Ui) -> Option<Rect> {
    let (st, c) = (ui.st, ui.c);
    let chat = &st.chat;
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut top = a.cut_top(32.0);
    if st.letter.past {
        a.cut_top(8.0);
        letter::past(ui, a, top);
        return None;
    }
    // At the end, where nothing moves it when the others come and go.
    let (glyph, label, ink) = if chat.pinned { (g::UNPIN, "Close it again when another window is used", c.accent) } else { (g::PIN, "Keep it open next to other windows", c.dim) };
    let pin = top.cut_right(32.0);
    ui.p.icon(glyph, pin, 15.0, ink);
    ui.spot(pin, label, 16.0, Act::ChatPin).tip = Some(label.into());
    top.cut_right(4.0);
    let label = if chat.large { "Smaller" } else { "Larger" };
    ui.icon_button(top.cut_right(32.0), if chat.large { g::SHRINK } else { g::ENLARGE }, label, Act::ChatLarge);
    top.cut_right(4.0);
    if !chat.now.turns.is_empty() || !chat.now.waiting.is_empty() {
        let label = if chat.busy { "Stop, and begin a new chat" } else { "New chat" };
        ui.icon_button(top.cut_right(32.0), g::ADD, label, Act::ChatNew);
        top.cut_right(4.0);
    }
    full(ui, &mut top);
    if st.sure == Some(Sure::New) {
        ui.text("Press + again to stop Claude", top, 13.5, 600, c.warn);
    } else {
        title(ui, top);
    }
    a.cut_top(8.0);
    let mut foot = a.cut_bottom(28.0);
    let model = chat.using();
    // What it works with now cannot change under it.
    let menu = |m| if chat.busy { Act::None } else { Act::Open(What::Menu(m)) };
    let mode = named(&MODES, &chat.mode);
    let third = (foot.w - 16.0) / 3.0;
    chip(ui, foot.cut_left(third), g::FOLDER, folder_name(&chat.folder), "Folder", menu(Menu::ChatFolder));
    foot.cut_left(8.0);
    chip(ui, foot.cut_left(third), g::CODE, &model, "Model", menu(Menu::ChatModel));
    foot.cut_left(8.0);
    chip(ui, foot, g::SHIELD, mode, "What it may do", menu(Menu::ChatMode));
    a.cut_bottom(10.0);
    let line = a.cut_bottom(field_high(st, ui.p.shared(), a.w));
    a.cut_bottom(10.0);
    letter::above(ui, &mut a);
    a.cut_bottom(2.0);
    let field = match chat.asks.first() {
        Some(ask) if ask.questions.is_empty() => {
            allow(ui, line, ask);
            None
        }
        asked => Some(write(ui, line, asked.is_some())),
    };
    // What it asks for needs the room, and with many questions waiting there has to be some left for the words.
    let tasks = if chat.asks.is_empty() { worklist::height(&chat.now.tasks) } else { 0.0 };
    let words = a.h - if st.docked() { dock_high(st) + GAP } else { 0.0 } - tasks - GAP;
    if tasks > 0.0 && words >= LEFT {
        worklist::card(ui, a.cut_bottom(tasks));
        a.cut_bottom(GAP);
    }
    if st.docked() {
        shell(ui, a.cut_bottom(dock_high(st)));
        a.cut_bottom(GAP);
    }
    if letter::lists(st) {
        letter::before(ui, a);
        return field;
    }
    if chat.now.turns.is_empty() {
        ui.empty(a, g::EDIT, "What shall we do?", "Claude works in the folder below, and asks before it changes anything");
        return field;
    }
    // The mark stays below the last words when all is done, so nothing moves when it begins or ends.
    let mut row = a.cut_bottom(20.0);
    a.cut_bottom(10.0);
    ui.out.spark = Some((row.cut_left(20.0), spark::mood(chat)));
    if st.letter.away {
        // Somebody reads further up, and may miss that there is more.
        let w = ui.p.measure("Latest", SMALL, 600).ceil() + 1.0;
        let r = row.cut_right(w + 32.0).inset(0.0, -2.0);
        ui.plate(r, r.h / 2.0, c.track);
        let mut b = r.inset(10.0, 0.0);
        ui.text("Latest", b.cut_left(w), SMALL, 600, c.text);
        ui.p.icon(g::DOWN, b, 8.0, c.dim);
        ui.spot(r, "Latest", r.h / 2.0, Act::ChatLatest).tip = Some("Ctrl+End".into());
        row.cut_right(8.0);
    }
    if chat.busy {
        row.cut_left(9.0);
        spark::doing(ui, row, SMALL);
    }
    let whole = list(ui, a.w, false);
    ui.out.body = Some((a, whole.max(a.h)));
    field
}
/// Which conversation this is. It leads to the others, once Claude is done with this one.
fn title(ui: &mut Ui, mut top: Rect) {
    let (chat, c) = (&ui.st.chat, ui.c);
    let now = if chat.now.turns.is_empty() { TITLE } else { chat.now.title() };
    top.cut_right(6.0);
    let w = (ui.p.measure(now, 15.0, 600).ceil() + 1.0).min(top.w - 22.0);
    ui.text(now, rect(top.x, top.y, w, top.h), 15.0, 600, if chat.busy { c.dim } else { c.text });
    let r = rect(top.x - 6.0, top.y, w + 28.0, top.h);
    if chat.busy {
        let s = ui.spot(r, now, 8.0, Act::None);
        (s.glow, s.tip) = (None, Some(format!("{}: once Claude is done", letter::EARLIER)));
        return;
    }
    ui.p.icon(g::DOWN, rect(top.x + w + 6.0, top.y, 12.0, top.h), 8.0, c.dim);
    let s = ui.spot(r, &format!("{}. This one: {now}", letter::EARLIER), 8.0, Act::Past(true));
    s.tip = Some(letter::EARLIER.into());
}
/// How much of what it can have in mind is used, once that is known.
fn full(ui: &mut Ui, top: &mut Rect) {
    let (now, c) = (&ui.st.chat.now, ui.c);
    let Some(n) = now.full() else { return };
    let text = format!("{n}%");
    let w = ui.p.measure(&text, 11.5, 400).ceil() + 1.0;
    let r = top.cut_right(w + 32.0);
    let mut a = r.inset(6.0, 0.0);
    let col = if n >= 85 { c.warn } else { c.dim };
    let ring = a.cut_left(14.0);
    ui.p.ring(ring.cx(), ring.cy(), 5.5, 2.0, n as f32 / 100.0, col, c.track);
    a.cut_left(5.0);
    ui.text(&text, a, 11.5, 400, col);
    let k = |n: u64| format!("{}k", n.div_ceil(1000));
    let label = format!("Context used: {} of {}", k(now.tokens), k(now.room));
    let s = ui.spot(r, &label, 8.0, Act::None);
    (s.glow, s.tip) = (None, Some(label.clone()));
}

const HINT: f32 = 30.0;
/// So many are seen at once.
const HINTS: usize = 6;
/// What the words in the field may become, above it.
fn hints(ui: &mut Ui, line: Rect) {
    let Some(h) = ui.st.hints() else { return };
    let high = h.list.len().min(HINTS) as f32 * HINT + 12.0;
    let r = rect(line.x, line.y - 6.0 - high, line.w, high);
    ui.out.cover = Some(r);
    choices(ui, r);
}
/// The list itself. It is opaque, as words may be below.
pub fn choices(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(h) = st.hints() else { return };
    ui.p.fill(r, 14.0, c.solid);
    ui.plate(r, 14.0, c.well);
    ui.p.stroke(r, 14.0, 1.0, c.edge.unwrap_or(c.line));
    let mut a = r.inset(6.0, 6.0);
    let first = h.at.saturating_sub(HINTS - 1).min(h.list.len().saturating_sub(HINTS));
    for (i, one) in h.list.iter().enumerate().skip(first).take(HINTS) {
        let row = a.cut_top(HINT);
        if i == h.at {
            ui.chosen(row, 9.0, 0.22);
        }
        let mut q = row.inset(10.0, 0.0);
        let w = (ui.p.measure(&one.name, 13.0, 600).ceil() + 2.0).min(q.w * if one.about.is_empty() { 1.0 } else { 0.7 });
        ui.text(&one.name, q.cut_left(w), 13.0, 600, c.text);
        q.cut_left(10.0);
        ui.text(&one.about, q, 12.0, 400, c.dim);
        let s = ui.spot(row, &one.name, 9.0, Act::ChatHint(i));
        (s.detail, s.role) = (one.about.clone(), Role::Radio(i == h.at));
    }
}
fn chip(ui: &mut Ui, r: Rect, glyph: char, text: &str, label: &str, act: Act) {
    let c = ui.c;
    let off = matches!(act, Act::None);
    ui.plate(r, 10.0, c.well);
    let mut a = r.inset(9.0, 0.0);
    ui.p.icon(glyph, a.cut_left(16.0), 12.5, c.dim);
    a.cut_left(6.0);
    ui.text(text, a, 12.0, 400, if off { c.faint } else { c.dim });
    ui.spot(r, &format!("{label}: {text}"), 10.0, act);
}
fn write(ui: &mut Ui, mut line: Rect, asked: bool) -> Rect {
    // The buttons stay at the bottom when it grows.
    let b = line.cut_right(44.0).cut_bottom(FIELD);
    line.cut_right(8.0);
    let busy = ui.st.chat.busy;
    // What is written while it works waits for its turn, unless it answers a question.
    let later = busy && !ui.st.answers();
    let send = if busy && !asked { line.cut_right(44.0).cut_bottom(FIELD) } else { b };
    if busy && !asked {
        line.cut_right(8.0);
        ui.button(b, Some(g::STOP), "", Kind::Normal, Act::ChatStop).label = "Stop".into();
    }
    ui.paper(
        line,
        Field::Chat,
        if asked {
            "Or another answer"
        } else if busy {
            "Ask something else afterwards"
        } else {
            "Ask or tell it something"
        },
        14.0,
    );
    if later {
        ui.button(send, Some(g::CLOCK), "", Kind::Normal, Act::Submit(Field::Chat)).label = "Send afterwards".into();
    } else {
        ui.button(send, Some(g::UP), "", Kind::Primary, Act::Submit(Field::Chat)).label = "Send".into();
    }
    line
}
/// How high the field is, in a panel with so much room from side to side.
fn field_high(st: &State, sh: &smooth_compose::painter::Shared, w: f32) -> f32 {
    if st.may() {
        return FIELD;
    }
    let w = w - if st.chat.busy && st.chat.asks.is_empty() { 104.0 } else { 52.0 };
    Ui::paper_high(sh, st, Field::Chat, w, 14.0, smooth_core::letter::LINES).max(FIELD)
}
/// In the place of the field: may it do that?
fn allow(ui: &mut Ui, mut line: Rect, ask: &Ask) {
    let always = ask.always();
    let w = (line.w - 44.0 - 8.0 * if always.is_some() { 3.0 } else { 2.0 }) / if always.is_some() { 3.0 } else { 2.0 };
    ui.button(line.cut_left(w), None, "Allow", Kind::Primary, Act::ChatAllow(Word::Yes)).tip = Some("Ctrl+Enter".into());
    line.cut_left(8.0);
    if let Some((name, _)) = always {
        ui.button(line.cut_left(w), None, name, Kind::Normal, Act::ChatAllow(Word::Always));
        line.cut_left(8.0);
    }
    ui.button(line.cut_left(w), None, "Don't", Kind::Normal, Act::ChatAllow(Word::No));
    line.cut_left(8.0);
    ui.button(line, Some(g::STOP), "", Kind::Normal, Act::ChatStop).label = "Stop".into();
}

pub fn body(ui: &mut Ui) {
    if letter::lists(ui.st) {
        return letter::past_body(ui);
    }
    let area = ui.p.area();
    list(ui, area.w, true);
    // The newest words stay in sight, and a new question brings one back to them. Its number is only there to tell it from the one before, and
    // so are the rows above the field and its lines, which take room from below.
    let room = letter::rows(ui.st) as f32 + field_high(ui.st, ui.p.shared(), area.w);
    ui.out.centre = Some(rect(ui.st.chat.run as f32, area.h, area.w + room, 0.0));
}
/// The height of an answer, and its buttons.
type One = (f32, Option<Vec<Spot>>);
/// How high answers are that no longer change, and what there is to click in them while they are out of sight. Only what is seen, and
/// the one that is being written, has to be laid out anew then.
#[derive(Default)]
pub struct Laid(std::cell::RefCell<std::collections::HashMap<u64, One>>);
impl Laid {
    const MOST: usize = 400;
    fn key(st: &State, t: &smooth_core::chat::Turn, w: f32) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::hash::DefaultHasher::new();
        let runs = st.term.as_ref().is_some_and(|t| t.running());
        (&t.text, t.by == By::Trouble, w.to_bits(), &st.cfg.look.font, runs).hash(&mut h);
        h.finish()
    }
    fn keep(&self, key: u64, h: f32, spots: Option<Vec<Spot>>) {
        let mut all = self.0.borrow_mut();
        if all.len() > Self::MOST {
            all.clear();
        }
        let one = all.entry(key).or_default();
        one.0 = h;
        if spots.is_some() {
            one.1 = spots;
        }
    }
}
/// Everything from top to bottom. The height, and with `paint` the picture too. Without it, it is told where begins what `ui.seen` does not know.
fn list(ui: &mut Ui, w: f32, paint: bool) -> f32 {
    let (st, c) = (ui.st, ui.c);
    let chat = &st.chat;
    let skipped = chat.now.turns.len().saturating_sub(SHOWN);
    let turns = &chat.now.turns[skipped..];
    let was = ui.seen.filter(|_| !paint);
    let mut tail = None;
    let mut y = 0.0;
    let mut n = 0;
    while let Some(t) = turns.get(n) {
        n += 1;
        let fresh = was.is_some_and(|s| s.turns == skipped + n - 1);
        let tall = |ui: &Ui, text: &str, room: f32| ui.p.height(text, SIZE, 400, room).ceil();
        match t.by {
            By::User => {
                let room = w * 0.8 - IN.0 * 2.0;
                let words = if t.text.is_empty() { 0.0 } else { tall(ui, &t.text, room) };
                let h = words + letter::names_height(&t.with) + IN.1 * 2.0;
                if fresh {
                    tail = Some(rect(0.0, y, w, h));
                }
                if paint {
                    // One line is only as wide as it has to be.
                    let names = t.with.iter().map(|n| ui.p.measure(n, 12.0, 400) + 20.0).fold(0.0, f32::max);
                    let wide = (ui.p.measure(&t.text, SIZE, 400).max(names) + 2.0).min(room) + IN.0 * 2.0;
                    let r = rect(w - wide, y, wide, h);
                    ui.plate(r, 14.0, c.track);
                    let mut r = r.inset(IN.0, IN.1);
                    ui.para(&t.text, r.cut_top(words), SIZE, c.text);
                    letter::names(ui, &t.with, r);
                }
                y += h;
            }
            By::Claude | By::Trouble => {
                let text = t.text.trim();
                let lead = t.text.len() - t.text.trim_start().len();
                // The button beside it does not belong to the words.
                let known = was.filter(|s| !fresh && s.turns == skipped + n && s.bytes < t.text.len()).map(|s| s.bytes.saturating_sub(lead));
                let (top, room) = (y, w - 36.0);
                let writing = chat.busy && n == turns.len();
                let key = (!writing && !fresh && known.is_none()).then(|| Laid::key(st, t, w));
                if let Some((h, spots)) = key.and_then(|k| Some(st.letter.laid.0.borrow().get(&k)?.clone())) {
                    let there = match spots {
                        _ if !paint => Some(vec![]),
                        s => s.filter(|_| !ui.p.sees(rect(0.0, top, w, h))),
                    };
                    if let Some(there) = there {
                        ui.out.spots.extend(there.into_iter().map(|s| Spot { r: s.r.offset(0.0, top), ..s }));
                        y += h + GAP;
                        continue;
                    }
                }
                let before = ui.out.spots.len();
                let parts = pieces(text);
                for (i, p) in parts.iter().enumerate() {
                    if i > 0 {
                        y += 8.0;
                    }
                    // While it is written its last words may still become something else.
                    let open = writing && i + 1 == parts.len();
                    // New in here, unless something before it was already.
                    let at = known.filter(|k| tail.is_none() && *k < p.at + p.text.len()).map(|k| k.saturating_sub(p.at));
                    if p.code.is_some() {
                        let h = block(ui, p, (0.0, y, room), paint);
                        // It comes as a whole. Layers of new words would lie on its plate, one upon the other.
                        tail = tail.or(at.filter(|at| *at == 0).map(|_| rect(0.0, y, room, h)));
                        y += h;
                        continue;
                    }
                    if t.by == By::Trouble {
                        let h = tall(ui, p.text, room);
                        if paint {
                            ui.para(p.text, rect(2.0, y, room, h + 4.0), SIZE, c.warn);
                        }
                        y += h;
                        continue;
                    }
                    let (h, new) = prose::words(ui, p.text, open, (2.0, y, room), at, paint);
                    tail = tail.or(new.map(|r| rect(r.x, r.y, w - 32.0 - r.x, r.h)));
                    y += h;
                }
                y += 4.0;
                if fresh {
                    tail = Some(rect(0.0, top, w - 32.0, y - top));
                }
                if paint && t.by == By::Claude && !writing {
                    ui.icon_button(rect(w - 28.0, (top - 4.0).max(0.0), 28.0, 28.0), g::COPY, tr("Copy"), Act::Copy(text.into()));
                }
                if let Some(k) = key {
                    let away = paint && !ui.p.sees(rect(0.0, top, w, y - top));
                    let spots = away.then(|| ui.out.spots[before..].iter().map(|s| Spot { r: s.r.offset(0.0, -top), ..s.clone() }).collect());
                    st.letter.laid.keep(k, y - top, spots);
                }
            }
            By::Step => {
                let all = 1 + turns[n..].iter().take_while(|t| t.by == By::Step).count();
                let first = n - 1;
                n = first + all;
                let open = turns[first].all;
                // Once it has said something about them, only what has changed a file is worth a line of its own. Until then
                // the last ones are seen. Nothing is put away to save a single line.
                let over = over(chat, skipped + n);
                let most = if over { turns[first..n].iter().filter(|t| t.change.is_none()).count() } else { all.saturating_sub(STEPS) };
                let hidden = if open || most < 2 { 0 } else { most };
                let away = |i: usize, t: &smooth_core::chat::Turn| hidden > 0 && if over { t.change.is_none() } else { i < first + hidden };
                if most >= 2 {
                    let r = rect(2.0, y, w - 2.0, STEP);
                    let text = if open {
                        "Show less".to_string()
                    } else if over {
                        format!("{hidden} steps")
                    } else {
                        format!("{hidden} earlier")
                    };
                    step(ui, r, &text, paint);
                    if paint {
                        ui.p.icon(if open { g::UP } else { g::DOWN }, rect(r.x + 22.0 + ui.p.measure(&text, SMALL, 400), y, 12.0, STEP), 8.0, c.faint);
                        ui.spot(r, &text, 8.0, Act::ChatSteps(skipped + first));
                    }
                    y += STEP;
                }
                for (i, t) in turns[..n].iter().enumerate().skip(first).filter(|(i, t)| !away(*i, t)) {
                    // Where the ones before it move up, none can come by itself.
                    if hidden == 0 && was.is_some_and(|s| s.turns == skipped + i) {
                        tail = Some(rect(0.0, y, w, STEP));
                    }
                    let r = rect(2.0, y, w - 2.0, STEP);
                    y += STEP;
                    match &t.change {
                        Some(ch) => y += changed(ui, r, &t.text, ch, skipped + i, paint),
                        None => step(ui, r, &t.text, paint),
                    }
                }
            }
        }
        y += GAP;
    }
    if st.again().is_some() {
        if paint {
            ui.button(rect(0.0, y - 4.0, 104.0, AGAIN), None, "Try again", Kind::Normal, Act::ChatAgain);
        }
        y += AGAIN - 4.0 + GAP;
    }
    if let Some(a) = chat.asks.first() {
        if was.is_some_and(|s| s.asks == 0) {
            tail = Some(rect(0.0, y, w, STEP));
        }
        y += asking(ui, a, y, w, paint) + GAP;
    }
    if !paint {
        ui.out.tail = tail;
    }
    y - GAP
}
/// Code on a plate of its own, and a line for the shell with a button that runs it.
fn block(ui: &mut Ui, p: &Piece, (x, y, w): (f32, f32, f32), paint: bool) -> f32 {
    let c = ui.c;
    let room = w - IN.0 * 2.0 - BUTTONS;
    let sh = ui.p.shared();
    let h = sh.code_height(p.text, CODE, room).max(28.0 - IN.1) + IN.1 * 2.0;
    let r = rect(x, y, w, h);
    if paint {
        ui.plate(r, 12.0, c.well);
        ui.p.code(p.text, rect(x + IN.0, y + IN.1, room, h), CODE, c.text);
        // Half a line is nobody's command.
        if !p.open {
            let mut b = rect(r.right() - BUTTONS - 6.0, y + 4.0, BUTTONS, 28.0);
            ui.icon_button(b.cut_right(28.0), g::COPY, tr("Copy"), Act::Copy(p.text.into()));
            b.cut_right(4.0);
            // One after the other.
            if p.runs() && !ui.st.term.as_ref().is_some_and(|t| t.running()) {
                ui.icon_button(b.cut_right(28.0), g::PLAY, "Run in the terminal", Act::Run(p.text.into()));
            }
        }
    }
    h
}
fn step(ui: &Ui, mut r: Rect, text: &str, paint: bool) {
    if paint {
        ui.p.circle(r.x + 4.0, r.cy(), 2.5, ui.c.faint);
        r.cut_left(16.0);
        ui.text(text, r, SMALL, 400, ui.c.dim);
    }
}
/// A step that has written a file, with what is different there. How high that is below its line.
fn changed(ui: &mut Ui, r: Rect, text: &str, ch: &Change, n: usize, paint: bool) -> f32 {
    let (c, folds) = (ui.c, !ch.text.is_empty());
    if paint {
        ui.p.circle(r.x + 4.0, r.cy(), 2.5, c.faint);
        let mut a = r;
        a.cut_left(16.0);
        a.cut_right(4.0);
        if folds {
            ui.p.icon(if ch.open { g::UP } else { g::DOWN }, a.cut_right(14.0), 8.0, c.dim);
            a.cut_right(6.0);
        }
        let a = diff::count(ui, ch, a, 11.5);
        ui.text(text, a, SMALL, 400, c.dim);
        if folds {
            ui.spot(r, &format!("{text}, +{} −{}", ch.added, ch.removed), 8.0, Act::ChatChange(n)).detail.clone_from(&ch.path);
        }
    }
    if ch.open && folds {
        4.0 + diff::lines(ui, ch, (r.x, r.bottom() + 2.0, r.w), true, paint) + 4.0
    } else {
        0.0
    }
}
/// What it wants to do, or to know.
fn asking(ui: &mut Ui, a: &Ask, y: f32, w: f32, paint: bool) -> f32 {
    let c = ui.c;
    let room = w - IN.0 * 2.0;
    let question = a.question();
    let title = question.map_or(a.title.as_str(), |q| &q.text);
    let always = a.always().filter(|_| question.is_none()).map(|(name, what)| format!("{name}: {what}"));
    let high = |ui: &Ui, t: &str, size: f32, weight| ui.p.height(t, size, weight, room).ceil();
    let head = high(ui, title, SIZE, 400) + 6.0;
    let detail = if a.detail.is_empty() { 0.0 } else { high(ui, &a.detail, SMALL, 400) + 6.0 };
    let more = always.as_ref().map_or(0.0, |t| high(ui, t, 11.5, 400) + 6.0);
    let options = question.map_or(0.0, |q| q.options.len() as f32 * (OPTION + 6.0));
    let lines = a.change.as_ref().map_or(0.0, |ch| diff::lines(ui, ch, (0.0, 0.0, w), false, false));
    let h = head + detail + lines + more + options + IN.1 * 2.0;
    if !paint {
        return h;
    }
    let r = rect(0.0, y, w, h);
    ui.plate(r, 14.0, c.well);
    let mut r = r.inset(IN.0, IN.1);
    let mut top = r.cut_top(head);
    if let Some(ch) = &a.change {
        top = diff::count(ui, ch, top, SMALL);
    }
    ui.para(title, top, SIZE, spark::words(&c)[2]);
    if detail > 0.0 {
        ui.para(&a.detail, r.cut_top(detail), SMALL, c.text);
    }
    if let Some(ch) = &a.change {
        diff::lines(ui, ch, (0.0, r.cut_top(lines).y, w), false, true);
    }
    if let Some(t) = always {
        ui.para(&t, r.cut_top(more), 11.5, c.dim);
    }
    for (i, o) in question.map_or(&[][..], |q| &q.options).iter().enumerate() {
        // The number is a key.
        let text = if i < 9 { format!("{}   {o}", i + 1) } else { o.clone() };
        ui.button(r.cut_top(OPTION), None, &text, Kind::Normal, Act::ChatPick(o.clone()));
        r.cut_top(6.0);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::{screen, state, Easel};
    use smooth_core::chat::{hear, Said};

    #[test]
    fn knows_where_new_words_begin() {
        let (easel, mut st, ctx) = (Easel::new(), state(), screen(1080.0));
        let tail = |st: &State, was: Seen| {
            let see = |ui: &mut Ui| {
                ui.seen = Some(was);
                list(ui, 400.0, false);
            };
            easel.draw(st, ctx, (400.0, 400.0), see).tail
        };
        let none = seen(&st);
        assert!(st.chat.ask("One"));
        assert_eq!(tail(&st, none).map(|r| (r.x, r.y)), Some((0.0, 0.0)));
        let asked = seen(&st);
        st.chat.take(st.chat.run, Said::Text("Two words ".into()));
        let first = tail(&st, asked).unwrap();
        assert!(first.x == 0.0 && first.y > 20.0);
        let one = seen(&st);
        assert_eq!(tail(&st, one), None);
        st.chat.take(st.chat.run, Said::Text("more".into()));
        let more = tail(&st, one).unwrap();
        assert!(more.x > 30.0 && more.y == first.y && more.h < 30.0, "{more:?}");
        // On another line.
        let two = seen(&st);
        st.chat.take(st.chat.run, Said::Text(format!("\n{}", "long ".repeat(60))));
        let down = tail(&st, two).unwrap();
        assert!(down.y >= more.y, "{down:?}");
    }
    #[test]
    fn a_command_has_a_button_once_it_is_whole() {
        let (easel, mut st, ctx) = (Easel::new(), state(), screen(1080.0));
        let see = |st: &State| easel.draw(st, ctx, (424.0, 600.0), body).spots;
        let runs = |st: &State| see(st).iter().filter_map(|s| if let Act::Run(l) = &s.act { Some(l.clone()) } else { None }).collect::<Vec<_>>();
        st.chat.ask("How?");
        st.chat.take(1, Said::Text("Run this:\n```powershell\ncargo ".into()));
        assert!(runs(&st).is_empty());
        let was = seen(&st);
        st.chat.take(1, Said::Text("test".into()));
        let tail = easel.draw(&st, ctx, (424.0, 600.0), |ui| {
            ui.seen = Some(was);
            list(ui, 424.0, false);
        });
        assert_eq!(tail.tail, None, "it is on the plate at once");
        st.chat.take(1, Said::Text("\n```\nand look.".into()));
        assert_eq!(runs(&st), ["cargo test"]);
        let all = see(&st);
        assert!(all.iter().any(|s| matches!(&s.act, Act::Copy(t) if t == "cargo test")) && all.iter().all(|s| s.r.right() <= 424.0));
    }
    #[test]
    fn suggestions_lie_over_the_conversation() {
        let (easel, mut st, ctx) = (Easel::new(), state(), screen(1080.0));
        let see = |st: &State| easel.draw(st, ctx, size(st, ctx), draw);
        st.chat.ask("Why?");
        st.chat.commands = (0..9).map(|i| smooth_core::chat::Command { name: format!("c{i}"), ..Default::default() }).collect();
        st.field = Some(Field::Chat);
        let body = see(&st).body;
        st.drafts.insert(Field::Chat, smooth_core::edit::TextBox::new("/"));
        st.suggest();
        let out = see(&st);
        let (cover, field) = (out.cover.unwrap(), out.spots.iter().find(|s| matches!(s.act, Act::Field(_))).unwrap().r);
        let rows: Vec<_> = out.spots.iter().filter(|s| matches!(s.act, Act::ChatHint(_))).collect();
        assert!(rows.len() == HINTS && rows.iter().all(|s| cover.contains(s.r.cx(), s.r.cy())) && cover.bottom() < field.y);
        assert_eq!(out.body, body, "the words below stay where they are");
        // With a question to answer there is no such list.
        st.chat.take(1, hear(r#"{"type":"control_request","request_id":"r","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{}}}"#).remove(0));
        assert!(see(&st).cover.is_none());
    }
    #[test]
    fn tells_how_full_it_is_only_when_that_is_known() {
        let (easel, mut st, ctx) = (Easel::new(), state(), screen(1080.0));
        let see = |st: &State| easel.draw(st, ctx, size(st, ctx), draw).spots.iter().find(|s| s.label.starts_with("Context")).map(|s| s.label.clone());
        st.chat.now.tokens = 46_300;
        assert_eq!(see(&st), None);
        st.chat.now.room = 200_000;
        assert_eq!(see(&st).as_deref(), Some("Context used: 47k of 200k"));
    }
    #[test]
    fn shows_what_can_be_done_now() {
        let (easel, mut st, ctx) = (Easel::new(), state(), screen(1080.0));
        let see = |st: &State| {
            let out = easel.draw(st, ctx, size(st, ctx), draw);
            let Some((a, whole)) = out.body else { return (0.0, out.spots) };
            let list = easel.draw(st, ctx, (a.w, whole), body);
            (whole / a.h, out.spots.into_iter().chain(list.spots).collect::<Vec<_>>())
        };
        let has = |st: &State, f: fn(&Act) -> bool| see(st).1.iter().any(|s| f(&s.act));
        assert!(see(&st).0 == 0.0 && has(&st, |a| matches!(a, Act::Open(What::Menu(Menu::ChatFolder)))));
        st.chat.ask("Why?");
        st.chat.take(1, Said::Text("Because of many words. ".repeat(200)));
        assert!(see(&st).0 > 1.0);
        assert!(has(&st, |a| matches!(a, Act::ChatStop)) && !has(&st, |a| matches!(a, Act::Copy(_) | Act::Open(_))), "nothing changes under it");
        let ask = |tool: &str, input: &str| hear(&format!(r#"{{"type":"control_request","request_id":"r","request":{{"subtype":"can_use_tool","tool_name":"{tool}","input":{input}}}}}"#)).remove(0);
        st.chat.take(1, ask("Bash", r#"{"command":"dir"}"#));
        assert!(has(&st, |a| matches!(a, Act::ChatAllow(Word::Yes))) && !has(&st, |a| matches!(a, Act::ChatAllow(Word::Always) | Act::Field(_))));
        st.chat.allow(Word::No);
        st.chat.take(1, ask("AskUserQuestion", r#"{"questions":[{"question":"A?","options":[{"label":"One"}]}]}"#));
        assert!(has(&st, |a| matches!(a, Act::ChatPick(p) if p == "One")) && has(&st, |a| matches!(a, Act::Submit(Field::Chat))));
        st.chat.take(1, Said::End(None));
        assert!(!has(&st, |a| matches!(a, Act::ChatStop | Act::ChatPick(_))) && has(&st, |a| matches!(a, Act::Copy(_))));
    }
    #[test]
    fn a_step_shows_what_it_has_changed() {
        let (easel, mut st, ctx) = (Easel::new(), state(), screen(1080.0));
        let whole = |st: &State| {
            let mut h = 0.0;
            easel.draw(st, ctx, (424.0, 600.0), |ui| h = list(ui, 424.0, false));
            h
        };
        let fold = |a: &Act| match a {
            Act::ChatChange(n) => Some(("change", *n)),
            Act::ChatSteps(n) => Some(("steps", *n)),
            _ => None,
        };
        let folds = |st: &State| easel.draw(st, ctx, (424.0, 600.0), body).spots.iter().filter_map(|s| fold(&s.act)).collect::<Vec<_>>();
        st.chat.ask("x");
        let calls = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"e","name":"Edit","input":{"file_path":"a.rs"}}]}}"#;
        for s in hear(calls) {
            st.chat.take(1, s);
        }
        let was = seen(&st);
        assert!(folds(&st).is_empty(), "nothing is known yet");
        for s in
            hear(r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"e"}]},"tool_use_result":{"filePath":"a.rs","structuredPatch":[{"newStart":1,"lines":["-a","+b"]}]}}"#)
        {
            st.chat.take(1, s);
        }
        assert!(seen(&st) != was, "it is painted anew");
        let (closed, act) = (whole(&st), folds(&st));
        assert_eq!(act, [("change", 1)]);
        st.chat.unfold(1);
        assert!(whole(&st) > closed + 40.0);
        st.chat.unfold(1);
        for n in 0..6 {
            st.chat.take(1, Said::Step(format!("Read {n}")));
        }
        assert_eq!(folds(&st), [("steps", 1)], "it is among the earlier ones");
        st.chat.unfold_steps(1);
        assert_eq!(folds(&st), [("steps", 1), ("change", 1)]);
    }
    /// A long conversation, the last answer of which is being written.
    fn long(st: &mut State, questions: usize) {
        let words = "Mình đã xem `src/settings.rs`, có **ba chỗ** cần sửa, kèm [trang này](https://a.vn).\n\n- Một mục khá dài để nó phải xuống dòng ở đâu đó trong bảng\n- Mục hai\n\n```powershell\ncargo test\n```\n\nXong phần này.";
        st.chat = Default::default();
        for i in 0..questions {
            st.chat.ask(&format!("Câu hỏi số {i} dài vừa phải để nó chiếm hơn một dòng trong bảng"));
            for part in 0..2 {
                st.chat.take(st.chat.run, Said::Text(format!("{i}.{part} {words}")));
                st.chat.take(st.chat.run, Said::Step(format!("Read {i}.rs")));
            }
            if i + 1 < questions {
                st.chat.take(st.chat.run, Said::End(None));
            }
        }
        st.chat.take(st.chat.run, Said::Text("Và".into()));
    }
    #[test]
    fn what_is_remembered_looks_the_same() {
        let (easel, mut st, ctx) = (Easel::new(), state(), screen(1080.0));
        long(&mut st, 12);
        let see = |st: &State| {
            let mut h = 0.0;
            easel.draw(st, ctx, (424.0, 400.0), |ui| h = list(ui, 424.0, false));
            let spots = easel.draw(st, ctx, (424.0, 400.0), body).spots;
            (h, spots.into_iter().map(|s| (s.label, s.r.x, s.r.y, s.r.w, s.r.h)).collect::<Vec<_>>())
        };
        let first = see(&st);
        assert!(first.1.len() > 40);
        assert_eq!(see(&st), first);
        // Another width is another matter.
        let mut h = 0.0;
        easel.draw(&st, ctx, (200.0, 400.0), |ui| h = list(ui, 200.0, false));
        assert!(h > first.0, "{h} {}", first.0);
        assert_eq!(see(&st), first);
    }
    /// `cargo test --profile fast -p smooth-shell quickly -- --ignored --nocapture`
    #[test]
    #[ignore = "tells how long it takes"]
    fn a_long_chat_is_drawn_quickly() {
        let (easel, mut st, ctx) = (Easel::new(), state(), screen(1080.0));
        for n in [5, 20, 40, 80] {
            long(&mut st, n);
            let (mut tell, mut draw) = (vec![], vec![]);
            for k in 0..40 {
                let was = seen(&st);
                st.chat.take(st.chat.run, Said::Text(format!(" từ{k}")));
                let (mut h, t) = (0.0, std::time::Instant::now());
                easel.draw(&st, ctx, (424.0, 400.0), |ui| {
                    ui.seen = Some(was);
                    h = list(ui, 424.0, false);
                });
                tell.push(t.elapsed().as_secs_f64() * 1e3);
                // Its end is in sight.
                let t = std::time::Instant::now();
                easel.draw(&st, ctx, (424.0, 400.0), |ui| ui.p.inner(rect(0.0, 400.0 - h, 424.0, h), |p| _ = list(&mut Ui::new(p, &st, ctx), 424.0, true)));
                draw.push(t.elapsed().as_secs_f64() * 1e3);
            }
            tell.sort_by(f64::total_cmp);
            draw.sort_by(f64::total_cmp);
            let mut none: Vec<_> = (0..40)
                .map(|_| {
                    let t = std::time::Instant::now();
                    easel.draw(&st, ctx, (424.0, 400.0), |_| ());
                    t.elapsed().as_secs_f64() * 1e3
                })
                .collect();
            none.sort_by(f64::total_cmp);
            println!("{n:3} questions: {:.2} ms to measure, {:.2} ms to paint, {:.2} ms for an empty picture", tell[20], draw[20], none[20]);
        }
    }
    #[test]
    fn says_so_when_it_has_to_be_pressed_again() {
        let (easel, mut st, ctx) = (Easel::new(), state(), screen(1080.0));
        st.chat.ask("x");
        let label = |st: &State| easel.draw(st, ctx, size(st, ctx), draw).spots.iter().find(|s| matches!(s.act, Act::ChatNew)).map(|s| s.label.clone());
        assert_eq!(label(&st).as_deref(), Some("Stop, and begin a new chat"));
        assert!(st.at_work());
        st.chat.take(1, Said::End(None));
        assert!(!st.at_work() && label(&st).as_deref() == Some("New chat"));
    }
    #[test]
    fn the_title_leads_to_the_other_conversations() {
        let (easel, mut st, ctx) = (Easel::new(), state(), screen(1080.0));
        let spots = |st: &State| easel.draw(st, ctx, size(st, ctx), draw).spots;
        let opens = |st: &State| spots(st).into_iter().find(|s| matches!(s.act, Act::Past(true))).map(|s| s.label);
        assert!(opens(&st).unwrap().contains(TITLE));
        st.chat.ask(&"Một câu hỏi rất dài ".repeat(20));
        assert!(opens(&st).is_none() && spots(&st).iter().any(|s| s.tip.as_deref().is_some_and(|t| t.ends_with("once Claude is done"))));
        st.chat.take(1, Said::End(None));
        assert!(opens(&st).unwrap().contains("Một câu hỏi"));
        // However long it is, it stays clear of the buttons.
        let all = spots(&st);
        let r = all.iter().find(|s| matches!(s.act, Act::Past(true))).unwrap().r;
        assert!(all.iter().filter(|s| matches!(s.act, Act::ChatNew | Act::ChatPin | Act::ChatLarge)).all(|s| s.r.x >= r.right() - 0.5));
    }
    #[test]
    fn more_room_for_it() {
        let (mut st, ctx) = (state(), screen(1080.0));
        let sh = Easel::new();
        let small = size(&st, ctx);
        st.chat.large = true;
        let large = size(&st, ctx);
        assert!(large.0 > small.0 && large.1 > small.1);
        // The shell has as many letters as there is room for, in both.
        assert_eq!(dock(&st, ctx).0, large.0 - PAD * 2.0);
        st.chat.large = false;
        assert_eq!(dock(&st, ctx).0, WIDE - PAD * 2.0);
        st.chat.large = true;
        let low = size(&st, screen(700.0));
        assert!(low.1 <= 610.0, "it never leaves the screen");
        st.chat.ask("x");
        let out = sh.draw(&st, ctx, large, draw);
        assert!(out.spots.iter().all(|s| s.r.right() <= large.0 && s.r.bottom() <= large.1));
    }
    #[test]
    fn the_field_grows_with_its_lines() {
        let (easel, mut st, ctx) = (Easel::new(), state(), screen(1080.0));
        st.field = Some(Field::Chat);
        let see = |st: &State| {
            let out = easel.draw(st, ctx, size(st, ctx), draw);
            let r = out.spots.iter().find(|s| matches!(s.act, Act::Field(_))).unwrap().r;
            let send = out.spots.iter().find(|s| matches!(s.act, Act::Submit(_))).unwrap().r;
            assert_eq!(send.bottom(), r.bottom(), "the button stays at the bottom");
            (r, out.caret.unwrap())
        };
        let write = |st: &mut State, s: &str| {
            let mut t = smooth_core::edit::TextBox { many: true, ..Default::default() };
            t.insert(s);
            st.drafts.insert(Field::Chat, t);
        };
        let (one, caret) = see(&st);
        assert!(one.h == FIELD && (caret.cy() - one.cy()).abs() < 2.0, "{caret:?} in {one:?}");
        write(&mut st, "một");
        assert_eq!(see(&st).0, one);
        write(&mut st, "một\n");
        let (two, below) = see(&st);
        assert!(two.h > one.h + 10.0 && two.bottom() == one.bottom() && below.x < caret.x + 1.0 && below.cy() > two.cy(), "{below:?} in {two:?}");
        // Without a break of its own, too.
        write(&mut st, &"chữ ".repeat(40));
        assert!(see(&st).0.h > one.h + 10.0);
        let mut most = 0.0;
        for n in [6, 30] {
            write(&mut st, &"a\n".repeat(n));
            let (r, caret) = see(&st);
            assert!(r.contains(caret.cx(), caret.y) && caret.bottom() <= r.bottom(), "{caret:?} in {r:?}");
            assert!(most == 0.0 || most == r.h);
            most = r.h;
        }
        // What an input method puts together counts as well, and its list opens where it is.
        write(&mut st, "một\nhai ");
        let was = see(&st).1;
        st.drafts.get_mut(&Field::Chat).unwrap().set_preedit("tiếng", 5);
        let now = see(&st).1;
        assert!(now.x > was.x + 20.0 && now.y == was.y);
    }
    #[test]
    fn steps_that_are_over_are_counted() {
        let (easel, mut st, ctx) = (Easel::new(), state(), screen(1080.0));
        let steps = |st: &State| {
            let mut h = 0.0;
            easel.draw(st, ctx, (424.0, 900.0), |ui| h = list(ui, 424.0, false));
            (h, easel.draw(st, ctx, (424.0, 900.0), body).spots.into_iter().filter(|s| matches!(s.act, Act::ChatSteps(_))).map(|s| s.label).collect::<Vec<_>>())
        };
        st.chat.ask("x");
        let add = |st: &mut State, n: usize| (0..n).for_each(|i| _ = st.chat.take(st.chat.run, Said::Step(format!("Read {i}"))));
        add(&mut st, 5);
        assert!(steps(&st).1.is_empty(), "it would save nothing");
        add(&mut st, 1);
        assert_eq!(steps(&st).1, ["2 earlier"]);
        st.chat.take(1, Said::Text("Done".into()));
        let (high, all) = steps(&st);
        assert_eq!(all, ["2 earlier"], "nothing jumps while it writes");
        let was = seen(&st);
        st.chat.take(1, Said::End(None));
        let (less, all) = steps(&st);
        assert!(all == ["6 steps"] && less < high - 50.0 && seen(&st).folded > was.folded);
        st.chat.unfold_steps(1);
        assert_eq!(steps(&st).1, ["Show less"]);
        st.chat.unfold_steps(1);
        // They stay so when the next question is asked. A single one is not worth it.
        st.chat.ask("y");
        add(&mut st, 1);
        st.chat.take(2, Said::Text("Done".into()));
        st.chat.take(2, Said::End(None));
        assert_eq!(steps(&st).1, ["6 steps"]);
    }
    #[test]
    fn the_pin_is_always_in_the_same_place() {
        let (easel, mut st, ctx) = (Easel::new(), state(), screen(1080.0));
        let pin = |st: &State| easel.draw(st, ctx, size(st, ctx), draw).spots.iter().find(|s| matches!(s.act, Act::ChatPin)).map(|s| (s.r, s.label.clone())).unwrap();
        let empty = pin(&st);
        st.chat.ask("x");
        assert_eq!(pin(&st), empty);
        st.chat.take(1, Said::End(None));
        assert_eq!(pin(&st), empty);
        st.chat.pinned = true;
        let on = pin(&st);
        assert!(on.0 == empty.0 && on.1 != empty.1);
        st.chat.clear();
        st.chat.go("C:/elsewhere");
        assert!(st.chat.pinned);
    }
    #[test]
    fn what_is_suggested_lies_on_top() {
        let (easel, mut st, ctx) = (Easel::new(), state(), screen(1080.0));
        st.chat.ask("One");
        for t in ["a", "b", "c", "d"] {
            st.chat.wait(t, vec![]);
        }
        st.chat.commands = vec![smooth_core::chat::Command { name: "compact".into(), about: "x".into(), wants: String::new() }];
        st.drafts.insert(Field::Chat, smooth_core::edit::TextBox::new("/co"));
        st.field = Some(Field::Chat);
        st.suggest();
        let out = easel.draw(&st, ctx, size(&st, ctx), draw);
        let r = out.cover.unwrap();
        let top = out.spots.iter().rfind(|s| s.r.contains(r.x + r.w - 20.0, r.y + r.h / 2.0)).unwrap();
        assert!(matches!(top.act, Act::ChatHint(0)), "{:?}", top.label);
    }
}
