//! The words of an answer as they are meant: headings, lists, code between the words, and links.
use crate::state::*;
use crate::ui::*;
use smooth_compose::Dress;
use smooth_core::prose::{read, settled, Block, Goal, Kind};
use smooth_core::{rect, Rect};

const SIZE: f32 = 13.5;
/// How far an item is moved in for each one it is in.
const DEEP: f32 = 16.0;

fn size(b: &Block) -> (f32, u16) {
    match b.kind {
        Kind::Head(1) => (16.5, 600),
        Kind::Head(2) => (15.0, 600),
        Kind::Head(_) => (SIZE, 600),
        Kind::Row(true) => (12.5, 600),
        Kind::Row(false) => (12.5, 400),
        _ => (SIZE, 400),
    }
}
/// The room above a block.
fn gap(above: &Block, b: &Block) -> f32 {
    match (&above.kind, &b.kind) {
        (_, Kind::Head(_)) => 12.0,
        (Kind::Item(_), Kind::Item(_)) => 4.0,
        (_, Kind::Line) | (Kind::Line, _) => 6.0,
        _ if b.gap => 9.0,
        (Kind::Head(_), _) => 5.0,
        _ => 4.0,
    }
}
/// Where the words of a block begin, counted from its left edge.
fn indent(ui: &Ui, b: &Block) -> f32 {
    match &b.kind {
        Kind::Item(sign) => b.deep as f32 * DEEP + if sign.ends_with('.') { (ui.p.measure(sign, SIZE, 400).ceil() + 6.0).max(18.0) } else { 16.0 },
        Kind::Quote => 12.0,
        _ => 0.0,
    }
}
/// Whether there is such a file, and where.
fn there<'a>(st: &'a State, goal: &'a Option<Goal>) -> Option<(&'a str, Act)> {
    match goal.as_ref()? {
        Goal::Web(u) => Some((u, Act::Url(u.clone()))),
        Goal::File(f) => st.near.file(f).map(|p| (p, Act::ChatFile(p.into()))),
    }
}

/// `open`: more of it may come. Returns how high it gets, and where that begins which is new from the byte `new` on.
pub fn words(ui: &mut Ui, text: &str, open: bool, (x, y0, w): (f32, f32, f32), new: Option<usize>, paint: bool) -> (f32, Option<Rect>) {
    let c = ui.c;
    let all = read(text, open);
    // What was held back when it was painted last is new as well.
    let new = new.and_then(|at| all.since(settled(text, at)));
    let (mut y, mut tail) = (y0, None);
    for (i, b) in all.blocks.iter().enumerate() {
        y += i.checked_sub(1).map_or(0.0, |k| gap(&all.blocks[k], b));
        let first = new.filter(|n| n.0 == i).map(|n| n.1);
        if b.kind == Kind::Line {
            if first.is_some() {
                tail = Some(rect(x, y, w, 1.0));
            }
            if paint {
                ui.p.fill(rect(x, y, w, 1.0), 0.0, c.line);
            }
            y += 1.0;
            continue;
        }
        let ((size, weight), left) = (size(b), indent(ui, b));
        let room = (w - left).max(40.0);
        let parts: Vec<Dress> =
            b.runs.iter().map(|r| Dress { from: r.from, to: r.to, bold: r.look.bold, italic: r.look.italic, even: r.look.code, ink: there(ui.st, &r.goal).map(|_| c.accent) }).collect();
        let sh = ui.p.shared();
        let h = sh.rich_height(&b.text, &parts, size, weight, room);
        if let Some(at) = first {
            // The sign in front belongs to the first word.
            tail = match at {
                0 => Some(rect(x, y, w, h)),
                at => sh.rich_spot(&b.text, &parts, size, weight, room, at).map(|(dx, down, high)| rect(x + left + dx, y + down, w - left - dx, high)),
            };
        }
        if paint {
            let col = if b.kind == Kind::Quote { c.dim } else { c.text };
            match &b.kind {
                Kind::Item(sign) if !sign.is_empty() => {
                    ui.para(sign, rect(x + b.deep as f32 * DEEP + 2.0, y, left, h), SIZE, c.dim);
                }
                Kind::Quote => ui.p.fill(rect(x, y, 2.0, h), 1.0, c.faint),
                _ => {}
            }
            let goals: Vec<_> = b.runs.iter().filter_map(|r| Some((r, there(ui.st, &r.goal)?))).collect();
            let ask: Vec<_> = goals.iter().map(|g| (g.0.from, g.0.to)).collect();
            let places = ui.p.rich(&b.text, &parts, rect(x + left, y, room, h), size, weight, col, c.track, &ask);
            for ((r, (to, act)), places) in goals.into_iter().zip(places) {
                for p in places {
                    // The space at the end of a line may stick out.
                    let from = p.x.max(x);
                    let p = rect(from, p.y, p.right().min(x + w) - from, p.h);
                    let s = ui.spot(p.inset(-2.0, 0.0), &b.text[r.from..r.to], 4.0, act.clone());
                    // The words may promise something else.
                    (s.detail, s.tip) = (to.into(), Some(to.into()));
                }
            }
        }
        y += h;
    }
    (y - y0, tail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::{screen, state, Easel};

    #[test]
    fn links_lead_where_they_say() {
        let (easel, mut st) = (Easel::new(), state());
        let see = |st: &State, text: &str| easel.draw(st, screen(1080.0), (300.0, 400.0), |ui| _ = words(ui, text, false, (0.0, 0.0, 300.0), None, true)).spots;
        let all = see(&st, "Ở [đây](https://a.vn/x) có `ghi chú.md`, không có `b.md`. [x](file:///c:/a.exe)");
        assert!(all.len() == 1 && matches!(&all[0].act, Act::Url(u) if u == "https://a.vn/x"));
        assert_eq!((all[0].label.as_str(), all[0].tip.as_deref()), ("đây", Some("https://a.vn/x")));
        let mut before = 0.0;
        easel.draw(&st, screen(1080.0), (10.0, 10.0), |ui| before = ui.p.measure("Ở ", SIZE, 400));
        assert!((all[0].r.x + 2.0 - before).abs() < 1.0, "{} is not {before}", all[0].r.x);
        st.near = crate::near::Near::knowing(&[("ghi chú.md", r"C:\n\ghi chú.md")]);
        let all = see(&st, "Ở [đây](https://a.vn/x) có `ghi chú.md`, không có `b.md`.");
        assert!(all.len() == 2 && matches!(&all[1].act, Act::ChatFile(f) if f == r"C:\n\ghi chú.md"));
        // One that goes on in the next line can be clicked in both, and in a mirrored layout it is where it is seen.
        let long = "[một liên kết dài hơn một dòng nên nó phải xuống dòng ở đâu đó](https://a.vn)";
        let left = see(&st, long);
        let left: Vec<_> = left.into_iter().filter(|s| s.r.w > 8.0).collect();
        assert!(left.len() >= 2 && left.iter().all(|s| s.r.x >= -3.0 && s.r.right() <= 303.0) && left[0].r.y < left[1].r.y, "{:?}", left.iter().map(|s| s.r).collect::<Vec<_>>());
        st.rtl = true;
        assert!((see(&st, "[đây](https://a.vn)")[0].r.right() - 302.0).abs() < 1.0);
    }
    #[test]
    fn while_it_is_written_nothing_moves() {
        let (easel, st) = (Easel::new(), state());
        let whole = "## Đã xong\n\nMình sửa **ba chỗ** trong `cài đặt.rs` và *một chỗ* nữa, xem [trang này](https://a.vn):\n- Nút **Lưu** đã chạy đúng\n1. Chạy lại\n\nHết.";
        let look = |text: &str, new, paint| {
            let mut out = (0.0, None);
            easel.draw(&st, screen(1080.0), (300.0, 600.0), |ui| out = words(ui, text, true, (2.0, 0.0, 260.0), new, paint));
            out
        };
        let (mut at, mut high, mut last) = (0, 0.0, rect(0.0, 0.0, 0.0, 0.0));
        for (i, _) in whole.match_indices(' ').map(|(i, s)| (i + s.len(), s)) {
            let (h, tail) = look(&whole[..i], Some(at), false);
            assert_eq!(h, look(&whole[..i], None, true).0, "measured and painted alike");
            assert!(h >= high, "it only grows");
            if let Some(t) = tail {
                assert!(t.y >= last.y && t.right() <= 263.0 && (t.y > last.y || t.x >= last.x), "{t:?} after {last:?} in {:?}", &whole[..i]);
                last = t;
            }
            (at, high) = (i, h);
        }
        assert!(high > 60.0);
    }
}
