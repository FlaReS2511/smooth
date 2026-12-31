//! Lines that were changed in a file, or are about to be.
use crate::ui::*;
use smooth_core::change::Change;
use smooth_core::rect;

const CODE: f32 = 12.0;
/// Around the lines, and between them and the edge.
const PAD: (f32, f32) = (10.0, 8.0);
/// Between two places in a file.
const REST: f32 = 20.0;

/// All of it from there on, and how high that gets. `plate`: on a ground of its own.
pub fn lines(ui: &Ui, ch: &Change, (x, y, w): (f32, f32, f32), plate: bool, paint: bool) -> f32 {
    let c = ui.c;
    let (sh, room) = (ui.p.shared(), w - PAD.0 * 2.0);
    let blocks = ch.blocks();
    let high = |sign: char, s: &str| match sign {
        '@' | '…' => REST,
        _ => sh.code_height(s, CODE, room) + 2.0,
    };
    let all: Vec<_> = blocks.iter().map(|(sign, s)| high(*sign, s)).collect();
    let whole = all.iter().sum::<f32>() + PAD.1 * 2.0;
    if !paint {
        return whole;
    }
    if plate {
        ui.plate(rect(x, y, w, whole), 12.0, c.well);
    }
    let mut at = y + PAD.1;
    for ((sign, s), h) in blocks.into_iter().zip(all) {
        let r = rect(x + PAD.0, at, room, h);
        at += h;
        if !ui.p.sees(rect(x, r.y, w, h)) {
            continue;
        }
        let tint = match sign {
            '+' => Some(c.good),
            '-' => Some(c.bad),
            '@' => {
                ui.text(&format!("Line {}", &s[1..]), r, 11.0, 400, c.dim);
                continue;
            }
            '…' => {
                ui.text("More lines are not shown", r, 11.0, 400, c.dim);
                continue;
            }
            _ => None,
        };
        if let Some(t) = tint.filter(|_| c.edge.is_none()) {
            let r = rect(x, r.y, w, h);
            ui.p.fill(r, 0.0, t.alpha(if c.dark { 0.15 } else { 0.13 }));
            ui.p.fill(rect(x, r.y, 2.5, h), 0.0, t);
        }
        ui.p.code(s, rect(r.x, r.y + 1.0, room, h), CODE, if tint.is_some() { c.text } else { c.dim });
    }
    whole
}
/// How many lines have come and gone, from the right edge of `r`. What is left of it.
pub fn count(ui: &Ui, ch: &Change, r: smooth_core::Rect, size: f32) -> smooth_core::Rect {
    let mut left = r;
    for (n, sign, col) in [(ch.removed, '−', ui.c.bad), (ch.added, '+', ui.c.good)] {
        if n > 0 {
            let s = format!("{sign}{n}");
            let w = ui.p.measure(&s, size, 600).ceil() + 1.0;
            ui.text(&s, left.cut_right(w), size, 600, if ui.c.edge.is_some() { ui.c.text } else { col });
            left.cut_right(6.0);
        }
    }
    left
}
