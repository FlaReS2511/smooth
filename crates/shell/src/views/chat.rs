//! A small conversation with Claude, through the Claude Code of the user.
use crate::state::*;
use crate::ui::*;
use smooth_core::chat::Turn;
use smooth_core::i18n::tr;
use smooth_core::rect;

const PAD: f32 = 18.0;
const SIZE: f32 = 13.5;
const GAP: f32 = 12.0;
/// Around the words of the user.
const IN: (f32, f32) = (13.0, 9.0);
pub const TITLE: &str = "Chat with Claude";

pub fn size(ctx: Ctx) -> (f32, f32) {
    (460.0f32.min(ctx.w - 24.0), 580.0f32.min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut top = a.cut_top(32.0);
    if !st.chat.turns.is_empty() {
        ui.icon_button(top.cut_right(32.0), g::ADD, "New chat", Act::ChatNew);
    }
    ui.text(TITLE, top, 15.0, 600, c.text);
    a.cut_top(8.0);
    let foot = a.cut_bottom(16.0);
    ui.center("Counts towards your Claude plan. It cannot open files or run anything.", foot, 11.0, 400, c.faint);
    a.cut_bottom(8.0);
    let mut line = a.cut_bottom(44.0);
    a.cut_bottom(GAP);
    let b = line.cut_right(44.0);
    line.cut_right(8.0);
    ui.field(line, Field::Chat, "Ask something", None, 14.0);
    if st.chat.busy {
        ui.button(b, Some(g::STOP), "", Kind::Normal, Act::ChatStop).label = "Stop".into();
    } else {
        ui.button(b, Some(g::UP), "", Kind::Primary, Act::Submit(Field::Chat)).label = "Send".into();
    }
    if st.chat.turns.is_empty() {
        return ui.empty(a, g::EDIT, "Ask away", "The answer comes from the Claude Code on this PC");
    }
    let whole = st.chat.turns.iter().map(|t| height(ui, t, a.w) + GAP).sum::<f32>() - GAP;
    ui.out.body = Some((a, whole.max(a.h)));
}

/// How wide the words of the user may get. An answer has all the room there is, but for the button that copies it.
fn room(t: &Turn, w: f32) -> f32 {
    if t.mine {
        w * 0.8 - IN.0 * 2.0
    } else {
        w - 36.0
    }
}
fn words(t: &Turn) -> &str {
    if t.text.is_empty() {
        "…"
    } else {
        &t.text
    }
}
fn height(ui: &Ui, t: &Turn, w: f32) -> f32 {
    ui.p.height(words(t), SIZE, 400, room(t, w)).ceil() + if t.mine { IN.1 * 2.0 } else { 4.0 }
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let area = ui.p.area();
    let mut y = 0.0;
    for (n, t) in st.chat.turns.iter().enumerate() {
        let h = height(ui, t, area.w);
        if t.mine {
            // One line is only as wide as it has to be.
            let w = (ui.p.measure(&t.text, SIZE, 400) + 2.0).min(room(t, area.w)) + IN.0 * 2.0;
            let r = rect(area.right() - w, y, w, h);
            ui.plate(r, 14.0, c.track);
            ui.para(&t.text, r.inset(IN.0, IN.1), SIZE, c.text);
        } else {
            ui.para(words(t), rect(area.x + 2.0, y, room(t, area.w), h), SIZE, if t.failed || t.text.is_empty() { c.dim } else { c.text });
            let done = !(st.chat.busy && n + 1 == st.chat.turns.len());
            if done && !t.failed {
                ui.icon_button(rect(area.right() - 28.0, (y - 4.0).max(0.0), 28.0, 28.0), g::COPY, tr("Copy"), Act::Copy(t.text.clone()));
            }
        }
        y += h + GAP;
    }
    // The newest words stay in sight.
    ui.out.centre = Some(rect(area.x, area.h - 1.0, area.w, 1.0));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::{screen, state, Easel};

    #[test]
    fn a_long_answer_scrolls_and_can_be_copied_when_it_is_whole() {
        let (easel, mut st, ctx) = (Easel::new(), state(), screen(1080.0));
        let see = |st: &State| easel.draw(st, ctx, size(ctx), draw);
        assert!(see(&st).body.is_none());
        st.chat.ask("Why?");
        st.chat.take(1, smooth_core::chat::Said::Text("Because of many words. ".repeat(200)));
        let has = |st: &State, f: fn(&Act) -> bool| {
            let out = see(st);
            let (a, whole) = out.body.unwrap();
            assert!(whole > a.h);
            let list = easel.draw(st, ctx, (a.w, whole), body);
            out.spots.iter().chain(&list.spots).any(|s| f(&s.act))
        };
        assert!(has(&st, |a| matches!(a, Act::ChatStop)) && !has(&st, |a| matches!(a, Act::Copy(_))));
        st.chat.take(1, smooth_core::chat::Said::End(None));
        assert!(!has(&st, |a| matches!(a, Act::ChatStop)) && has(&st, |a| matches!(a, Act::Copy(_))));
    }
}
