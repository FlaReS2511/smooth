//! Around the field of the chat: what goes along with a question, what waits for its turn, and the earlier conversations.
use crate::letter::Carry;
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::plural;
use smooth_core::letter::{is_pasted, is_words, Extra, Past, Waiting};
use smooth_core::session::Session;
use smooth_core::{rect, Rect};

const CHIP: f32 = 38.0;
const WAIT: f32 = 32.0;
const GAP: f32 = 6.0;
const ROW: f32 = 54.0;
/// The height of a name below the words of the user, and how far below them the first one is.
const NAME: f32 = 20.0;
const BELOW: f32 = 4.0;
pub const EARLIER: &str = "Earlier chats";

fn per(st: &State) -> usize {
    if st.docked() || st.chat.large {
        4
    } else {
        3
    }
}
/// How many rows there are.
pub fn rows(st: &State) -> usize {
    st.letter.with.len().div_ceil(per(st)) + st.chat.now.waiting.len()
}
/// Above the field, from the bottom of `a` upwards.
pub fn above(ui: &mut Ui, a: &mut Rect) {
    let st = ui.st;
    let with = &st.letter.with;
    if !with.is_empty() {
        let per = per(st);
        for row in with.chunks(per).rev() {
            let mut r = a.cut_bottom(CHIP);
            let w = (r.w - GAP * (per - 1) as f32) / per as f32;
            for c in row {
                chip(ui, r.cut_left(w), c);
                r.cut_left(GAP);
            }
            a.cut_bottom(GAP);
        }
    }
    for w in st.chat.now.waiting.iter().rev() {
        waiting(ui, a.cut_bottom(WAIT), w);
        a.cut_bottom(GAP);
    }
}
fn glyph(e: &Extra) -> char {
    match e {
        Extra::File(_) | Extra::Words { .. } => g::FILE,
        Extra::Picture { .. } => g::PICTURE,
    }
}
fn chip(ui: &mut Ui, r: Rect, carry: &Carry) {
    let c = ui.c;
    ui.plate(r, 11.0, c.well);
    let mut a = r.inset(4.0, 4.0);
    let face = a.cut_left(a.h);
    match (&carry.face, &carry.what) {
        (Some(b), _) => ui.p.image(b, face, 8.0, 1.0),
        (None, Some(e)) => ui.p.icon(glyph(e), face, 14.0, c.dim),
        (None, None) => ui.p.icon(g::MORE, face, 14.0, c.faint),
    }
    a.cut_left(6.0);
    let x = a.cut_right(24.0);
    let name = carry.what.as_ref().map_or("…", Extra::name);
    // What it is can be seen, how much it is has to fit.
    let short = if is_pasted(name) { name.split_once(", ").map_or(name, |n| n.1) } else { name };
    ui.text(short, a, 12.0, 400, c.text);
    if let Some(Extra::Words { text, .. }) = &carry.what {
        let s = ui.spot(r, name, 11.0, Act::None);
        (s.glow, s.tip) = (None, Some(text.trim_start().chars().take(240).collect()));
    }
    ui.icon_button(x.center(24.0, 24.0), g::CLOSE, &format!("Leave out {name}"), Act::Unattach(carry.id));
}
/// One line of a question that has not been asked yet.
fn waiting(ui: &mut Ui, r: Rect, w: &Waiting) {
    let c = ui.c;
    ui.plate(r, 11.0, c.well);
    let mut a = r.inset(10.0, 0.0);
    a.w += 6.0;
    // One that is held stands still until it is sent.
    ui.p.icon(if w.held { g::PAUSE } else { g::CLOCK }, a.cut_left(14.0), 12.0, c.faint);
    a.cut_left(8.0);
    ui.icon_button(a.cut_right(26.0).center(26.0, 26.0), g::CLOSE, "Don't ask this", Act::Unwait(w.id));
    if w.held {
        let label = if ui.st.chat.busy { "Ask this afterwards" } else { "Ask this now" };
        ui.icon_button(a.cut_right(26.0).center(26.0, 26.0), g::UP, label, Act::Release(w.id));
    }
    let names = w.with.iter().map(|e| if e.lost() { format!("{} (gone)", e.name()) } else { e.name().into() });
    let first = w.text.lines().next().filter(|l| !l.is_empty()).map(String::from);
    ui.text(&first.into_iter().chain(names).collect::<Vec<_>>().join(" · "), a, 12.5, 400, c.dim);
}
pub fn names_height(with: &[String]) -> f32 {
    if with.is_empty() {
        0.0
    } else {
        BELOW + with.len() as f32 * NAME
    }
}
/// The names of what went along, below the words of the user.
pub fn names(ui: &Ui, with: &[String], mut r: Rect) {
    r.cut_top(BELOW);
    for name in with {
        let mut a = r.cut_top(NAME);
        ui.p.icon(if smooth_core::stash::is_picture(name) && !is_words(name) || !name.contains('.') && !is_words(name) { g::PICTURE } else { g::FILE }, a.cut_left(14.0), 12.0, ui.c.dim);
        a.cut_left(6.0);
        ui.text(name, a, 12.0, 400, ui.c.dim);
    }
}

/// A conversation to go back to: one of the panel, or one Claude Code has kept.
enum Row<'a> {
    Own(&'a Past),
    Kept(&'a Session),
}
/// The last one first.
fn earlier(st: &State) -> Vec<Row<'_>> {
    let at = |r: &Row| match r {
        Row::Own(p) => p.talk.at,
        Row::Kept(s) => s.at,
    };
    let mut all: Vec<_> = st.chat.earlier().map(Row::Own).chain(st.chat.unknown(&st.letter.sessions).map(Row::Kept)).collect();
    all.sort_by_key(|r| std::cmp::Reverse(at(r)));
    all
}
/// Whether they are to be seen: when they were asked for, and where nothing has been said yet.
pub fn lists(st: &State) -> bool {
    st.letter.past || st.chat.now.turns.is_empty() && !earlier(st).is_empty()
}
/// In a new conversation, those before it.
pub fn before(ui: &mut Ui, mut a: Rect) {
    ui.text(EARLIER, a.cut_top(24.0), 12.5, 600, ui.c.dim);
    let n = earlier(ui.st).len();
    ui.out.body = Some((a, (n as f32 * ROW).max(a.h)));
}
/// The earlier conversations, in place of the one that goes on.
pub fn past(ui: &mut Ui, mut a: Rect, mut top: Rect) {
    ui.icon_button(top.cut_left(32.0), g::BACK, "Back to the chat", Act::Past(false));
    top.cut_left(6.0);
    ui.text(EARLIER, top, 15.0, 600, ui.c.text);
    let n = earlier(ui.st).len();
    if n == 0 {
        return ui.empty(a, g::HISTORY, "Nothing here yet", "What you and Claude do in this folder is listed here");
    }
    a.cut_bottom(4.0);
    ui.out.body = Some((a, (n as f32 * ROW).max(a.h)));
}
pub fn past_body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    // Begins at its top, wherever the conversation was.
    ui.out.centre = Some(rect(-1.0, 0.0, a.w, 0.0));
    for row in earlier(st) {
        let mut r = a.cut_top(ROW);
        let hit = rect(r.x, r.y + 1.0, r.w, r.h - 2.0);
        let (title, act) = match &row {
            Row::Own(p) if st.letter.dropped.contains(&p.id) => {
                let x = r.cut_right(76.0);
                ui.button(rect(x.x, r.cy() - 14.0, 70.0, 28.0), None, "Undo", Kind::Normal, Act::Forgotten(p.id)).label = format!("Undo: delete {}", p.title());
                r.cut_left(10.0);
                ui.text(&format!("Deleted: {}", p.title()), rect(r.x, r.cy() - 10.0, r.w - 6.0, 20.0), 13.0, 400, c.faint);
                continue;
            }
            Row::Own(p) => (p.title(), Act::Back(p.id)),
            Row::Kept(s) => (s.title.as_str(), Act::ChatSession(s.id.clone())),
        };
        ui.spot(hit, title, 12.0, act);
        r.cut_left(10.0);
        r.cut_right(6.0);
        let (at, mut sub) = match &row {
            Row::Own(p) => {
                let x = r.cut_right(30.0);
                ui.icon_button(x.center(30.0, 30.0), g::DELETE, &format!("Delete {title}"), Act::Forgotten(p.id)).tip = Some("Delete".into());
                r.cut_right(6.0);
                let asked = p.talk.turns.iter().filter(|t| t.by == smooth_core::chat::By::User).count();
                (p.talk.at, plural(asked as u64, "question", "questions"))
            }
            Row::Kept(s) => {
                let by = if s.app { "Claude app" } else { "Claude Code" };
                let below = smooth_core::session::inside(&s.folder, &st.chat.folder).filter(|b| !b.is_empty() && !st.chat.folder.is_empty());
                (s.at, below.map_or(by.into(), |b| format!("{by} · {b}")))
            }
        };
        // Older versions did not write down when.
        if at > 0 {
            sub = format!("{} · {sub}", super::home::ago(st, at));
        }
        let words = r.center(r.w, 38.0);
        ui.text(title, rect(words.x, words.y, words.w, 20.0), 13.5, 400, c.text);
        ui.text(&sub, rect(words.x, words.y + 20.0, words.w, 18.0), 12.0, 400, c.dim);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::{screen, state, Easel};
    use crate::views::chat;
    use smooth_core::chat::Said;

    fn has(all: &[Spot], f: impl Fn(&Act) -> bool) -> bool {
        all.iter().any(|s| f(&s.act))
    }
    #[test]
    fn what_waits_can_be_taken_back() {
        let (easel, mut st, ctx) = (Easel::new(), state(), screen(1080.0));
        let see = |st: &State| easel.draw(st, ctx, chat::size(st, ctx), chat::draw).spots;
        st.chat.ask("One");
        for t in ["Two", "Three"] {
            st.chat.wait(t, vec![Extra::File("a.rs".into())]);
        }
        st.letter.with.push(Carry { id: 7, what: None, face: None });
        let all = see(&st);
        assert!((1..3).all(|i| has(&all, |a| matches!(a, Act::Unwait(n) if *n == i))) && has(&all, |a| matches!(a, Act::Unattach(7))));
        assert!(has(&all, |a| matches!(a, Act::ChatStop)) && has(&all, |a| matches!(a, Act::Submit(Field::Chat))));
        assert!(!has(&all, |a| matches!(a, Act::Release(_))), "they go by themselves");
        st.chat.hold();
        st.chat.take(1, Said::End(None));
        assert!(has(&see(&st), |a| matches!(a, Act::Release(1))));
    }
    #[test]
    fn earlier_ones_are_listed_and_gone_back_to() {
        let (easel, mut st, ctx) = (Easel::new(), state(), screen(1080.0));
        let see = |st: &State| easel.draw(st, ctx, chat::size(st, ctx), chat::draw);
        let opens = |st: &State| has(&see(st).spots, |a| matches!(a, Act::Past(true)));
        assert!(opens(&st), "Claude Code may have some");
        st.chat.ask("One");
        st.chat.take(1, Said::End(None));
        st.chat.clear();
        assert!(opens(&st));
        st.letter.past = true;
        let out = see(&st);
        assert!(has(&out.spots, |a| matches!(a, Act::Past(false))) && !has(&out.spots, |a| matches!(a, Act::Submit(_) | Act::Field(_))));
        let (a, whole) = out.body.unwrap();
        let list = easel.draw(&st, ctx, (a.w, whole), chat::body).spots;
        assert!(has(&list, |a| matches!(a, Act::Back(1))) && has(&list, |a| matches!(a, Act::Forgotten(1))));
        // One that was taken off the list can be brought back, but not be opened.
        st.letter.dropped.push(1);
        let list = easel.draw(&st, ctx, (a.w, whole), chat::body).spots;
        assert!(!has(&list, |a| matches!(a, Act::Back(1))) && list.iter().any(|s| matches!(s.act, Act::Forgotten(1)) && s.label.starts_with("Undo")));
        st.letter.past = false;
        st.chat.ask("Two");
        assert!(!opens(&st), "nothing changes under it");
    }
}
