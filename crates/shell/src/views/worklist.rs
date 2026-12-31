//! What Claude does above the field one writes in: what is done, what it is at, and what waits.
use super::spark;
use crate::ui::*;
use smooth_core::worklist::{over, Stage, Task};
use smooth_core::Rect;

const ROW: f32 = 22.0;
const PAD: f32 = 8.0;
/// So many lines at most.
const ROWS: usize = 5;
const SIZE: f32 = 12.5;

/// A line of the card.
#[derive(Debug, PartialEq)]
enum Line<'a> {
    /// So many are done, and all of them if there are no more.
    Done(usize, bool),
    One(&'a Task),
    More(usize),
}
/// What there is room for: what goes on, with as much before and after it as fits.
fn lines(all: &[Task]) -> Vec<Line<'_>> {
    if all.is_empty() {
        return vec![];
    }
    if over(all) {
        return vec![Line::Done(all.len(), true)];
    }
    if all.len() <= ROWS {
        return all.iter().map(Line::One).collect();
    }
    let done = all.iter().filter(|t| t.stage == Stage::Done).count();
    // What goes on is never left out, wherever it stands.
    let (now, waits): (Vec<_>, Vec<_>) = all.iter().filter(|t| t.stage != Stage::Done).partition(|t| t.stage == Stage::Now);
    let open: Vec<_> = now.into_iter().chain(waits).collect();
    let room = ROWS - (done > 0) as usize;
    let shown = if open.len() > room { room - 1 } else { open.len() };
    let mut v = vec![];
    if done > 0 {
        v.push(Line::Done(done, false));
    }
    v.extend(open[..shown].iter().map(|t| Line::One(t)));
    if open.len() > shown {
        v.push(Line::More(open.len() - shown));
    }
    v
}
/// How high the card is. Nothing without a list.
pub fn height(all: &[Task]) -> f32 {
    match lines(all).len() {
        0 => 0.0,
        n => n as f32 * ROW + PAD * 2.0,
    }
}

pub fn card(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let [bright, calm, _] = spark::words(&c);
    ui.plate(r, 14.0, c.well);
    let mut a = r.inset(13.0, PAD);
    for l in lines(&st.chat.now.tasks) {
        let mut row = a.cut_top(ROW);
        let mark = row.cut_left(14.0);
        row.cut_left(9.0);
        let tick = |ui: &Ui| ui.p.icon(g::CHECK, mark, 11.5, c.good);
        match l {
            Line::Done(n, all) => {
                tick(ui);
                ui.text(&format!("{n} {}", if all { "tasks done" } else { "done" }), row, SIZE, 400, c.dim);
            }
            Line::One(t) if t.stage == Stage::Done => {
                tick(ui);
                ui.text(&t.name, row, SIZE, 400, c.dim);
            }
            Line::One(t) if t.stage == Stage::Now => {
                // One of them turns. Where nothing goes on any more, it only tells how far it got.
                let r = mark.center(13.0, 13.0);
                if st.chat.busy && ui.out.turn.is_none() {
                    ui.out.turn = Some((r, spark::colour(&c)));
                } else {
                    ring(ui.p, r, spark::colour(&c), c.faint);
                }
                ui.text(t.doing(), row, SIZE, 600, bright);
            }
            Line::One(t) => {
                ui.p.arc(mark.cx(), mark.cy(), 5.2, 1.3, 0.0, 1.0, c.faint);
                ui.text(&t.name, row, SIZE, 400, calm.alpha(calm.a * 0.62));
            }
            Line::More(n) => ui.text(&format!("{n} more"), row, SIZE, 400, c.dim),
        }
    }
}
/// The mark of what goes on, as it stands still.
pub fn ring(p: &smooth_compose::Painter, r: Rect, col: smooth_core::color::Color, track: smooth_core::color::Color) {
    p.ring(r.cx(), r.cy(), r.w / 2.0 - 1.3, 1.7, 0.3, col, track);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::{screen, state, Easel};
    use smooth_core::chat::{hear, Chat};
    use smooth_core::rect;

    fn write(c: &mut Chat, all: &[(&str, &str)]) {
        let one = |(n, s): &(&str, &str)| format!(r#"{{"content":"{n}","activeForm":"{n}ing","status":"{s}"}}"#);
        let l = format!(
            r#"{{"type":"assistant","message":{{"content":[{{"type":"tool_use","id":"t","name":"TodoWrite","input":{{"todos":[{}]}}}}]}}}}"#,
            all.iter().map(one).collect::<Vec<_>>().join(",")
        );
        hear(&l).into_iter().for_each(|s| {
            c.take(c.run, s);
        });
    }
    #[test]
    fn a_long_list_stays_small() {
        let mut c = Chat::default();
        assert_eq!(height(&c.now.tasks), 0.0);
        c.ask("x");
        write(&mut c, &[("a", "completed"), ("b", "in_progress"), ("c", "pending")]);
        assert_eq!(lines(&c.now.tasks).len(), 3);
        let long: Vec<_> = (0..20)
            .map(|n| {
                (
                    "t",
                    if n < 6 {
                        "completed"
                    } else if n == 12 {
                        "in_progress"
                    } else {
                        "pending"
                    },
                )
            })
            .collect();
        write(&mut c, &long);
        let v = lines(&c.now.tasks);
        assert!(v.len() == ROWS && v[0] == Line::Done(6, false) && matches!(v[1], Line::One(t) if t.stage == Stage::Now) && v[4] == Line::More(11), "{v:?}");
        write(&mut c, &[("t", "pending"); 9]);
        assert!(lines(&c.now.tasks).len() == ROWS && lines(&c.now.tasks)[4] == Line::More(5));
        write(&mut c, &[("t", "completed"); 9]);
        assert_eq!(lines(&c.now.tasks), [Line::Done(9, true)]);
        assert!(height(&c.now.tasks) < 40.0);
    }
    #[test]
    fn turns_only_while_it_works() {
        let (easel, mut st, ctx) = (Easel::new(), state(), screen(1080.0));
        let turns = |st: &crate::state::State| easel.draw(st, ctx, (400.0, 126.0), |ui| card(ui, rect(0.0, 0.0, 400.0, 126.0))).turn.is_some();
        st.chat.ask("x");
        write(&mut st.chat, &[("a", "in_progress"), ("b", "in_progress")]);
        assert!(turns(&st));
        st.chat.take(1, smooth_core::chat::Said::End(None));
        assert!(!turns(&st));
    }
}
