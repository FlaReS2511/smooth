//! A conversation with Claude, who can work in a folder through the Claude Code of the user.
use crate::state::*;
use crate::ui::*;
use smooth_core::chat::{folder_name, named, Ask, By, Word, MODES};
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
pub const TITLE: &str = "Chat with Claude";

pub fn size(ctx: Ctx) -> (f32, f32) {
    (460.0f32.min(ctx.w - 24.0), 580.0f32.min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let chat = &st.chat;
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut top = a.cut_top(32.0);
    if !chat.now.turns.is_empty() {
        ui.icon_button(top.cut_right(32.0), g::ADD, "New chat", Act::ChatNew);
    }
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
    a.cut_bottom(GAP);
    match chat.asks.first() {
        Some(ask) if ask.questions.is_empty() => allow(ui, line, ask),
        asked => write(ui, line, asked.is_some()),
    }
    if chat.busy && chat.asks.is_empty() {
        let mut r = a.cut_bottom(20.0);
        a.cut_bottom(8.0);
        ui.out.spark = Some(r.cut_left(20.0).center(16.0, 16.0));
        r.cut_left(8.0);
        ui.doing(chat.doing(), r.center(r.w, 18.0), SMALL, false);
    }
    if chat.now.turns.is_empty() {
        return ui.empty(a, g::EDIT, "What shall we do?", "Claude works in the folder below, and asks before it changes anything");
    }
    let whole = list(ui, a.w, false);
    ui.out.body = Some((a, whole.max(a.h)));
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
fn write(ui: &mut Ui, mut line: Rect, asked: bool) {
    let b = line.cut_right(44.0);
    line.cut_right(8.0);
    ui.field(line, Field::Chat, if asked { "Or another answer" } else { "Ask or tell it something" }, None, 14.0);
    if ui.st.chat.busy && !asked {
        ui.button(b, Some(g::STOP), "", Kind::Normal, Act::ChatStop).label = "Stop".into();
    } else {
        ui.button(b, Some(g::UP), "", Kind::Primary, Act::Submit(Field::Chat)).label = "Send".into();
    }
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
    let area = ui.p.area();
    list(ui, area.w, true);
    // The newest words stay in sight, and a new question brings one back to them. Its number is only there to tell it from the one before.
    ui.out.centre = Some(rect(ui.st.chat.run as f32, area.h, area.w, 0.0));
}
/// Everything from top to bottom. The height, and with `paint` the picture too.
fn list(ui: &mut Ui, w: f32, paint: bool) -> f32 {
    let (st, c) = (ui.st, ui.c);
    let chat = &st.chat;
    let turns = &chat.now.turns[chat.now.turns.len().saturating_sub(SHOWN)..];
    let mut y = 0.0;
    let mut n = 0;
    while let Some(t) = turns.get(n) {
        n += 1;
        let tall = |ui: &Ui, text: &str, room: f32| ui.p.height(text, SIZE, 400, room).ceil();
        match t.by {
            By::User => {
                let room = w * 0.8 - IN.0 * 2.0;
                let h = tall(ui, &t.text, room) + IN.1 * 2.0;
                if paint {
                    // One line is only as wide as it has to be.
                    let wide = (ui.p.measure(&t.text, SIZE, 400) + 2.0).min(room) + IN.0 * 2.0;
                    let r = rect(w - wide, y, wide, h);
                    ui.plate(r, 14.0, c.track);
                    ui.para(&t.text, r.inset(IN.0, IN.1), SIZE, c.text);
                }
                y += h;
            }
            By::Claude | By::Trouble => {
                let text = t.text.trim();
                let h = tall(ui, text, w - 36.0) + 4.0;
                if paint {
                    ui.para(text, rect(2.0, y, w - 36.0, h), SIZE, if t.by == By::Trouble { c.warn } else { c.text });
                    let done = !(chat.busy && n == turns.len());
                    if done && t.by == By::Claude {
                        ui.icon_button(rect(w - 28.0, (y - 4.0).max(0.0), 28.0, 28.0), g::COPY, tr("Copy"), Act::Copy(text.into()));
                    }
                }
                y += h;
            }
            By::Step => {
                let all = 1 + turns[n..].iter().take_while(|t| t.by == By::Step).count();
                let first = n - 1;
                n = first + all;
                let hidden = all.saturating_sub(STEPS);
                if hidden > 0 {
                    step(ui, rect(2.0, y, w, STEP), &format!("{hidden} earlier"), paint);
                    y += STEP;
                }
                for t in &turns[first + hidden..n] {
                    step(ui, rect(2.0, y, w, STEP), &t.text, paint);
                    y += STEP;
                }
            }
        }
        y += GAP;
    }
    if let Some(a) = chat.asks.first() {
        y += asking(ui, a, y, w, paint) + GAP;
    }
    y - GAP
}
fn step(ui: &Ui, mut r: Rect, text: &str, paint: bool) {
    if paint {
        ui.p.circle(r.x + 4.0, r.cy(), 2.5, ui.c.faint);
        r.cut_left(16.0);
        ui.text(text, r, SMALL, 400, ui.c.dim);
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
    let h = head + detail + more + options + IN.1 * 2.0;
    if !paint {
        return h;
    }
    let r = rect(0.0, y, w, h);
    ui.plate(r, 14.0, c.well);
    let mut r = r.inset(IN.0, IN.1);
    ui.para(title, r.cut_top(head), SIZE, c.warn);
    if detail > 0.0 {
        ui.para(&a.detail, r.cut_top(detail), SMALL, c.text);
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
    fn shows_what_can_be_done_now() {
        let (easel, mut st, ctx) = (Easel::new(), state(), screen(1080.0));
        let see = |st: &State| {
            let out = easel.draw(st, ctx, size(ctx), draw);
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
}
