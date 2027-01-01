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
/// How wide the panel is with a shell in it, how high that is, and the line above it.
const WIDE: f32 = 640.0;
const DOCK: f32 = 244.0;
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
}
pub fn seen(st: &State) -> Seen {
    if letter::lists(st) {
        return Seen { turns: 0, bytes: 0, asks: 0, ticks: usize::MAX, changes: 0, open: 0 };
    }
    let turns = &st.chat.now.turns;
    let (changes, open) = turns.iter().fold((0, 0), |(n, o), t| (n + t.change.is_some() as usize, o + t.all as usize + t.change.as_ref().is_some_and(|c| c.open) as usize));
    Seen { turns: turns.len(), bytes: turns.last().map_or(0, |t| t.text.len()), asks: st.chat.asks.len(), ticks: turns.last().map_or(0, |t| t.text.matches("```").count()), changes, open }
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let (w, h) = if st.docked() { (WIDE, 580.0 + DOCK + GAP) } else { (460.0, 580.0) };
    (w.min(ctx.w - 24.0), h.min(ctx.h - 90.0))
}
/// The ground of the letters of a shell below the conversation.
pub fn dock(_: &State, ctx: Ctx) -> (f32, f32) {
    (WIDE.min(ctx.w - 24.0) - PAD * 2.0, DOCK - HEAD)
}
/// A shell beside the conversation, to see how far a command has got.
fn shell(ui: &mut Ui, mut a: Rect) {
    let mut top = a.cut_top(HEAD);
    top.cut_bottom(4.0);
    ui.icon_button(top.cut_right(28.0), g::CLOSE, "End the terminal", Act::TermEnd);
    top.cut_right(4.0);
    ui.icon_button(top.cut_right(28.0), g::ENLARGE, "Larger", Act::Open(What::Terminal));
    top.cut_right(8.0);
    top.cut_left(4.0);
    super::terminal::task(ui, top);
    super::terminal::pane(ui, a);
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
    if !chat.now.turns.is_empty() || !chat.now.waiting.is_empty() {
        ui.icon_button(top.cut_right(32.0), g::ADD, "New chat", Act::ChatNew);
        top.cut_right(4.0);
    }
    if !chat.busy {
        ui.icon_button(top.cut_right(32.0), g::HISTORY, letter::EARLIER, Act::Past(true));
        top.cut_right(4.0);
    }
    full(ui, &mut top);
    ui.text(TITLE, top, 15.0, 600, c.text);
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
    let line = a.cut_bottom(44.0);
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
    let words = a.h - if st.docked() { DOCK + GAP } else { 0.0 } - tasks - GAP;
    if tasks > 0.0 && words >= LEFT {
        worklist::card(ui, a.cut_bottom(tasks));
        a.cut_bottom(GAP);
    }
    if st.docked() {
        shell(ui, a.cut_bottom(DOCK));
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
    if chat.busy {
        row.cut_left(9.0);
        spark::doing(ui, row, SMALL);
    }
    let whole = list(ui, a.w, false);
    ui.out.body = Some((a, whole.max(a.h)));
    field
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
    let b = line.cut_right(44.0);
    line.cut_right(8.0);
    let busy = ui.st.chat.busy;
    // What is written while it works waits for its turn, unless it answers a question.
    let later = busy && !ui.st.answers();
    let send = if busy && !asked { line.cut_right(44.0) } else { b };
    if busy && !asked {
        line.cut_right(8.0);
        ui.button(b, Some(g::STOP), "", Kind::Normal, Act::ChatStop).label = "Stop".into();
    }
    ui.field(
        line,
        Field::Chat,
        if asked {
            "Or another answer"
        } else if busy {
            "Ask something else afterwards"
        } else {
            "Ask or tell it something"
        },
        None,
        14.0,
    );
    if later {
        ui.button(send, Some(g::CLOCK), "", Kind::Normal, Act::Submit(Field::Chat)).label = "Send afterwards".into();
    } else {
        ui.button(send, Some(g::UP), "", Kind::Primary, Act::Submit(Field::Chat)).label = "Send".into();
    }
    line
}
/// In the place of the field: may it do that?
fn allow(ui: &mut Ui, mut line: Rect, ask: &Ask) {
    let always = ask.always();
    let w = (line.w - 44.0 - 8.0 * if always.is_some() { 3.0 } else { 2.0 }) / if always.is_some() { 3.0 } else { 2.0 };
    ui.button(line.cut_left(w), None, "Allow", Kind::Primary, Act::ChatAllow(Word::Yes));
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
    // so are the rows above the field, which take room from below.
    ui.out.centre = Some(rect(ui.st.chat.run as f32, area.h, area.w + letter::rows(ui.st) as f32, 0.0));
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
                let parts = pieces(text);
                for (i, p) in parts.iter().enumerate() {
                    if i > 0 {
                        y += 8.0;
                    }
                    // While it is written its last words may still become something else.
                    let open = chat.busy && n == turns.len() && i + 1 == parts.len();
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
                if paint && t.by == By::Claude && !(chat.busy && n == turns.len()) {
                    ui.icon_button(rect(w - 28.0, (top - 4.0).max(0.0), 28.0, 28.0), g::COPY, tr("Copy"), Act::Copy(text.into()));
                }
            }
            By::Step => {
                let all = 1 + turns[n..].iter().take_while(|t| t.by == By::Step).count();
                let first = n - 1;
                n = first + all;
                let open = turns[first].all;
                let hidden = if open { 0 } else { all.saturating_sub(STEPS) };
                if all > STEPS {
                    let r = rect(2.0, y, w - 2.0, STEP);
                    let text = if open { "Show less".to_string() } else { format!("{hidden} earlier") };
                    step(ui, r, &text, paint);
                    if paint {
                        ui.p.icon(if open { g::UP } else { g::DOWN }, rect(r.x + 22.0 + ui.p.measure(&text, SMALL, 400), y, 12.0, STEP), 8.0, c.faint);
                        ui.spot(r, &text, 8.0, Act::ChatSteps(skipped + first));
                    }
                    y += STEP;
                }
                for (i, t) in turns[..n].iter().enumerate().skip(first + hidden) {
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
    for o in question.map_or(&[][..], |q| &q.options) {
        ui.button(r.cut_top(OPTION), None, o, Kind::Normal, Act::ChatPick(o.clone()));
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
