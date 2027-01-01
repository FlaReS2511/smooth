//! A shell in a panel: a line of buttons, and below it the grid of letters.
use crate::state::*;
use crate::term::{Grid, How, Sight, GROUND};
use crate::ui::{g, Ctx, Ui};
use smooth_compose::painter::Shared;
use smooth_core::color::Color;
use smooth_core::{rect, Rect};

const PAD: f32 = 14.0;
const HEAD: f32 = 32.0;
const SIZE: f32 = 13.0;
/// Between the letters and the edge of their ground.
const IN: (f32, f32) = (12.0, 9.0);
pub const TITLE: &str = "Terminal";

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let r = crate::layout::desk(st, ctx);
    (r.w, r.h)
}
/// Where the letters go on a ground of that size, how large one is, and how many there are.
fn cells(sh: &Shared, a: Rect) -> (Rect, (f32, f32), Grid) {
    let a = a.inset(IN.0, IN.1);
    let (cw, ch) = sh.cell(SIZE);
    let count = |all: f32, one: f32| (all / one).clamp(2.0, 500.0) as u16;
    (a, (cw, ch), Grid { cols: count(a.w, cw), rows: count(a.h, ch) })
}
/// As many letters as there is room for, in the panel that is open.
pub fn grid(st: &State, sh: &Shared, ctx: Ctx, w: &What) -> Grid {
    let (w, h) = if *w == What::Chat { super::chat::dock(st, ctx) } else { ground(size(st, ctx)) };
    cells(sh, rect(0.0, 0.0, w, h)).2
}
fn ground((w, h): (f32, f32)) -> (f32, f32) {
    (w - PAD * 2.0, h - PAD * 2.0 - HEAD - 8.0)
}
/// How what was started is getting on, in a word.
pub fn how(ui: &Ui, h: How) -> (&'static str, Color) {
    match h {
        How::Running => ("Running", ui.c.dim),
        How::Done => ("Done", ui.c.good),
        How::Failed => ("It did not work", ui.c.warn),
        How::Stopped => ("Stopped", ui.c.dim),
    }
}
/// The command, and how it is getting on.
pub fn task(ui: &Ui, mut r: Rect) {
    let Some(t) = &ui.st.term else { return };
    if ui.st.sure == Some(Sure::Term) {
        return ui.text("Still running. Press × again to end it", r, 12.5, 600, ui.c.warn);
    }
    if let Some(k) = &t.task {
        let (word, col) = how(ui, k.how);
        ui.p.circle(r.x + 4.0, r.cy(), 3.5, col);
        r.cut_left(15.0);
        let w = ui.p.measure(word, 12.5, 600).ceil() + 1.0;
        ui.text(word, r.cut_left(w), 12.5, 600, ui.c.text);
        r.cut_left(10.0);
    }
    let line = t.task.as_ref().map_or("", |k| &k.line);
    ui.text(if line.is_empty() { &t.title } else { line }, r, 12.5, 400, ui.c.dim);
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut top = a.cut_top(HEAD);
    a.cut_top(8.0);
    ui.icon_button(top.cut_right(32.0), g::CLOSE, "End", Act::TermEnd);
    top.cut_right(4.0);
    ui.icon_button(top.cut_right(32.0), g::DOWN, "Hide", Act::Close);
    top.cut_right(4.0);
    if st.cfg.ai.chat {
        ui.icon_button(top.cut_right(32.0), g::EDIT, super::chat::TITLE, Act::Open(What::Chat));
        top.cut_right(4.0);
    }
    top.cut_left(6.0);
    let w = ui.p.measure(TITLE, 15.0, 600).ceil() + 1.0;
    ui.text(TITLE, top.cut_left(w), 15.0, 600, c.text);
    top.cut_left(14.0);
    task(ui, top);
    pane(ui, a);
}
/// The letters on their ground.
pub fn pane(ui: &mut Ui, a: Rect) {
    ui.p.fill(a, 14.0, GROUND);
    let Some(t) = &ui.st.term else { return };
    let (r, cell, _) = cells(ui.p.shared(), a);
    ui.out.cells = Some((r, cell));
    let s = t.sight();
    // Whatever changes from here on is painted next time.
    t.looked();
    letters(ui, r, cell, &s, &t.preedit, t.awake);
}
/// Programs count from the left in every language, so only the whole grid may change sides.
fn letters(ui: &mut Ui, r: Rect, (cw, ch): (f32, f32), s: &Sight, preedit: &str, awake: bool) {
    let mirrored = ui.p.mirrored();
    let page = ui.p.size.0;
    let r = if mirrored { r.mirror(page) } else { r };
    ui.p.mirror(false);
    let k = ui.p.scale;
    let snap = |v: f32| (v * k).round() / k;
    let place = |row: usize, col: usize, n: usize| {
        let (x, y) = (snap(r.x + col as f32 * cw), snap(r.y + row as f32 * ch));
        rect(x, y, snap(r.x + (col + n) as f32 * cw) - x, snap(r.y + (row + 1) as f32 * ch) - y)
    };
    for run in &s.runs {
        if let Some(g) = run.ground {
            ui.p.fill(place(run.row, run.col, run.cells), 0.0, g);
        }
    }
    for run in &s.runs {
        let a = place(run.row, run.col, run.cells);
        ui.p.mono(&run.text, (a.x, a.y), SIZE, run.bold, run.ink);
        if run.under {
            ui.p.fill(rect(a.x, a.bottom() - 2.0, a.w, 1.0), 0.0, run.ink);
        }
        if run.through {
            ui.p.fill(rect(a.x, snap(a.cy()), a.w, 1.0), 0.0, run.ink);
        }
    }
    if let Some((row, col)) = s.cursor {
        let mut a = place(row, col, 1);
        if !preedit.is_empty() {
            let n = preedit.chars().count();
            let b = place(row, col, n);
            ui.p.fill(b, 0.0, GROUND);
            ui.p.mono(preedit, (b.x, b.y), SIZE, false, ui.c.accent);
            ui.p.fill(rect(b.x, b.bottom() - 2.0, b.w, 1.0), 0.0, ui.c.accent);
            a = place(row, col + n, 1);
        }
        if awake {
            let bar = rect(a.x, a.y + 1.0, 1.6, a.h - 2.0);
            ui.out.caret = Some(if mirrored { bar.mirror(page) } else { bar });
        } else {
            ui.p.stroke(a, 1.0, 1.0, crate::term::standard(7));
        }
    }
    // How far back this is, on the edge of the ground.
    let (back, all) = s.back;
    if back > 0 {
        let rows = (r.h / ch).floor();
        let whole = all as f32 + rows;
        let h = (r.h * rows / whole).max(24.0);
        let y = r.y + (r.h - h) * (1.0 - back as f32 / all as f32);
        ui.p.fill(rect(r.right() + 4.0, y, 3.0, h), 1.5, crate::term::standard(8));
    }
    ui.p.mirror(mirrored);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::{screen, state};
    #[test]
    fn as_many_letters_as_fit() {
        let (st, sh) = (state(), smooth_compose::Gfx::fonts().unwrap());
        for (h, least) in [(1080.0, (100, 30)), (600.0, (40, 12))] {
            let (w, high) = ground(size(&st, screen(h)));
            let (r, one, g) = cells(&sh, rect(0.0, 0.0, w, high));
            assert!(g.cols >= least.0 && g.rows >= least.1, "{g:?}");
            assert!(g.cols as f32 * one.0 <= r.w && g.rows as f32 * one.1 <= r.h);
            assert_eq!(grid(&st, &sh, screen(h), &What::Terminal), g);
            let g = grid(&st, &sh, screen(h), &What::Chat);
            assert!(g.cols >= 70 && g.rows >= 10, "{g:?}");
        }
    }
}
