//! The mark of Claude while it thinks, works, waits and is done. Every arm moves by itself, in a few pictures a second, as if somebody
//! had drawn them by hand. The compositor shows them one after the other.
use super::marks;
use crate::ui::Ui;
use smooth_compose::{Align, Painter};
use smooth_core::chat::{By, Chat};
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::Rect;
use std::array::from_fn;
use std::f32::consts::TAU;

/// What is going on, as far as the mark tells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    /// All arms breathe slowly.
    Thinking,
    /// Every arm has a beat of its own.
    Working,
    /// It is the user's turn: the mark stands still, and one arm taps.
    Waiting,
    /// It opens up once, and rests.
    Done,
    Rest,
}
impl Mood {
    /// Whether it goes on until something else happens.
    pub fn busy(self) -> bool {
        matches!(self, Mood::Thinking | Mood::Working | Mood::Waiting)
    }
}
pub fn mood(chat: &Chat) -> Mood {
    if !chat.asks.is_empty() {
        Mood::Waiting
    } else if !chat.busy {
        Mood::Rest
    } else if chat.step.is_empty() && chat.now.turns.last().is_none_or(|t| t.by != By::Claude) {
        Mood::Thinking
    } else {
        Mood::Working
    }
}
/// The same beside the news that it is done, or that it needs somebody.
pub fn news(chat: &Chat) -> Mood {
    match mood(chat) {
        Mood::Rest if chat.now.turns.last().is_none_or(|t| t.by != By::Trouble) => Mood::Done,
        m => m,
    }
}

const ARMS: usize = 12;
/// The corners of the outline between the arms: each arm begins after one of them and ends before the next.
const BETWEEN: [usize; ARMS] = [2, 10, 18, 31, 38, 48, 56, 66, 74, 83, 91, 100];
/// When the turn of each arm comes, in twelfths of a beat. In this order the mark is balanced all the time, and nothing seems to go around.
const TURN: [u8; ARMS] = [0, 5, 8, 2, 11, 6, 3, 10, 7, 1, 4, 9];
/// The arm that taps, up on the right.
const FINGER: usize = 4;
/// In so many pictures it thinks or works until it begins anew. Each of them is shown so many milliseconds.
const PICTURES: usize = 26;
const EACH: u16 = 100;
/// How far an arm may reach beyond the place of the mark, as a part of its size.
pub const REACH: f32 = 0.1;

/// How long each arm is, 1 at rest, and how far it leans, in degrees.
pub type Pose = [(f32, f32); ARMS];
const REST: Pose = [(1.0, 0.0); ARMS];

/// What makes one arm a little different from the others, as by hand: -0.5 to 0.5.
fn own(arm: usize, kind: usize) -> f32 {
    ((arm * 7 + kind * 5) % ARMS) as f32 / (ARMS - 1) as f32 - 0.5
}
/// From 0 to 1 and back within one turn. Getting there takes the part `out` of the time.
fn swing(turn: f32, out: f32) -> f32 {
    let t = turn.rem_euclid(1.0);
    let x = if t < out { t / out } else { (1.0 - t) / (1.0 - out) };
    x * x * (3.0 - 2.0 * x)
}
fn turn(arm: usize) -> f32 {
    TURN[arm] as f32 / ARMS as f32
}
/// They draw in and stretch out together, only not all at the very same time.
fn thinking(t: f32) -> Pose {
    from_fn(|i| {
        let far = 0.36 + 0.12 * own(i, 0);
        (1.03 - far * swing(t - turn(i) * 0.25, 0.45), 2.0 * ((t + turn(i)) * TAU).sin())
    })
}
/// Each stretches out when it is its turn, twice until all begins anew, and not equally far.
fn working(t: f32) -> Pose {
    from_fn(|i| {
        let beat = t * 2.0 - turn(i);
        let second = (beat.floor() as i32).rem_euclid(2) as usize;
        let (short, long) = (0.6 + 0.1 * own(i, 0), 1.07 + 0.1 * own(i, 1 + second));
        (short + (long - short) * swing(beat, 0.42), 4.0 * ((t + turn(i)) * TAU).sin())
    })
}
/// The pictures of a mood, how many milliseconds each is shown, and whether they are shown only once.
pub fn pictures(mood: Mood) -> (Vec<Pose>, Vec<u16>, bool) {
    let round = |pose: fn(f32) -> Pose| -> Vec<(Pose, u16)> { (0..PICTURES).map(|n| (pose(n as f32 / PICTURES as f32), EACH)).collect() };
    let tap = |long: f32| -> Pose { from_fn(|i| if i == FINGER { (long, 0.0) } else { REST[i] }) };
    let open = |long: f32, uneven: f32| -> Pose { from_fn(|i| (long + uneven * own(i, 0), uneven * 50.0 * own(i, 2))) };
    let film = match mood {
        Mood::Thinking => round(thinking),
        Mood::Working => round(working),
        Mood::Waiting => vec![(REST, 1500), (tap(0.76), 90), (tap(0.52), 90), (tap(0.88), 80), (tap(1.12), 120), (tap(0.72), 90), (tap(0.58), 80), (tap(1.1), 110), (tap(0.96), 90)],
        // It gathers itself for a moment, bursts open, and settles.
        Mood::Done => vec![(open(0.36, 0.0), 180), (open(0.66, 0.16), 60), (open(1.02, 0.16), 60), (open(1.16, 0.1), 100), (open(1.09, 0.08), 80), (open(0.97, 0.05), 80), (REST, 80)],
        Mood::Rest => vec![(REST, 1)],
    };
    let (poses, times) = film.into_iter().unzip();
    (poses, times, !mood.busy())
}

/// Which corners belong to an arm, in an outline with so many of them.
fn arm(i: usize, corners: usize) -> impl Iterator<Item = usize> {
    let (from, to) = (BETWEEN[i], BETWEEN[(i + 1) % ARMS]);
    (1..(to + corners - from) % corners).map(move |n| (from + n) % corners)
}
/// The outline with its arms in that pose.
fn bend(mark: &[(f32, f32)], pose: &Pose) -> Vec<(f32, f32)> {
    let mut out = mark.to_vec();
    for (i, &(long, lean)) in pose.iter().enumerate() {
        // An arm grows from the middle of its root, and leans around it.
        let (a, b) = (mark[BETWEEN[i]], mark[BETWEEN[(i + 1) % ARMS]]);
        let root = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        let off = |n: usize| (mark[n].0 - root.0, mark[n].1 - root.1);
        let far = |n: usize| off(n).0.hypot(off(n).1);
        let Some(tip) = arm(i, mark.len()).max_by(|m, n| far(*m).total_cmp(&far(*n))) else { continue };
        let (x, y) = (off(tip).0 / far(tip), off(tip).1 / far(tip));
        let (sin, cos) = lean.to_radians().sin_cos();
        let to = (x * cos - y * sin, x * sin + y * cos);
        // One that has drawn itself in is a little thicker.
        let wide = 1.0 + 0.15 * (1.0 - long);
        for n in arm(i, mark.len()) {
            let p = off(n);
            let (along, across) = ((p.0 * x + p.1 * y) * long, (p.1 * x - p.0 * y) * wide);
            out[n] = (root.0 + along * to.0 - across * to.1, root.1 + along * to.1 + across * to.0);
        }
    }
    out
}
pub fn paint(p: &Painter, r: Rect, pose: &Pose, col: Color) {
    p.contours(&[bend(&marks::claude(r.h), pose)], r, col);
}
/// One picture that tells the mood, where nothing can move.
pub fn still(p: &Painter, r: Rect, mood: Mood, col: Color) {
    let all = pictures(mood).0;
    let at = if mood.busy() { all.len() * 2 / 3 } else { all.len() - 1 };
    paint(p, r, &all[at], col);
}

/// The colour of the mark: one, and flat. A contrast theme wants only its own.
pub fn colour(c: &Palette) -> Color {
    c.edge.unwrap_or(marks::CLAUDE)
}
/// The words beside it: what it is about, what it does, and that it is the user's turn. Ivory and warm black go with the mark.
pub fn words(c: &Palette) -> [Color; 3] {
    if c.edge.is_some() {
        [c.text, c.dim, c.warn]
    } else if c.dark {
        [rgb(0xfaf9f5), rgb(0xd1cfc5), marks::CLAUDE]
    } else {
        // On white the colour of the mark is too light to be read.
        [rgb(0x141413), rgb(0x5e5d59), rgb(0xa2482a)]
    }
}
/// What it does. Every step gives way to the next one.
pub fn doing(ui: &mut Ui, r: Rect, size: f32) {
    let now = ui.st.chat.doing().to_string();
    line(ui, r, size, now);
}
/// The same where its list is out of sight: how far it is with that.
pub fn far(ui: &mut Ui, r: Rect, size: f32) {
    let now = ui.st.chat.progress().unwrap_or_else(|| ui.st.chat.doing().into());
    line(ui, r, size, now);
}
fn line(ui: &mut Ui, r: Rect, size: f32, now: String) {
    let chat = &ui.st.chat;
    let [_, does, asks] = words(&ui.c);
    let col = if !chat.asks.is_empty() {
        asks
    } else if !chat.busy || ui.c.edge.is_some() {
        does
    } else {
        // As in Claude Code: the words are calm, and a light passes over them.
        ui.out.shine = Some(words(&ui.c)[0]);
        rgb(if ui.c.dark { 0x8f8d86 } else { 0x73726c })
    };
    ui.out.verse = Some((r, now, Ui::style(size, 400, col, Align::Left)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::chat::Said;

    const ALL: [Mood; 5] = [Mood::Thinking, Mood::Working, Mood::Waiting, Mood::Done, Mood::Rest];

    #[test]
    fn every_arm_is_found() {
        let mark = marks::claude(240.0);
        let far = |n: usize| (mark[n].0 - 125.0).hypot(mark[n].1 - 122.0);
        for (i, &corner) in BETWEEN.iter().enumerate() {
            let tip = arm(i, mark.len()).map(far).fold(0.0, f32::max);
            assert!(far(corner) < 60.0 && tip > 110.0, "{i}: {} {tip}", far(corner));
        }
        // Each corner belongs to one arm, or lies between two.
        assert_eq!((0..ARMS).flat_map(|i| arm(i, mark.len())).count() + ARMS, mark.len());
    }
    #[test]
    fn at_rest_it_is_the_mark_itself() {
        let mark = marks::claude(240.0);
        assert!(bend(&mark, &REST).iter().zip(&mark).all(|(a, b)| (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01));
        assert_eq!(pictures(Mood::Done).0.last(), Some(&REST), "it ends like that");
        assert_eq!(pictures(Mood::Waiting).0.first(), Some(&REST));
        assert_eq!(pictures(Mood::Rest).0, [REST]);
    }
    #[test]
    fn no_arm_is_cut_off() {
        let mark = marks::claude(1.0);
        let room = -REACH..=1.0 + REACH;
        for m in ALL {
            let (poses, times, _) = pictures(m);
            assert_eq!(poses.len(), times.len());
            assert!(poses.iter().flat_map(|p| bend(&mark, p)).all(|p| room.contains(&p.0) && room.contains(&p.1)), "{m:?}");
        }
    }
    #[test]
    fn what_goes_on_has_no_seam() {
        for m in [Mood::Thinking, Mood::Working] {
            let all = pictures(m).0;
            for (n, now) in all.iter().enumerate() {
                let next = &all[(n + 1) % all.len()];
                assert!(now.iter().zip(next).all(|(a, b)| (a.0 - b.0).abs() < 0.2 && (a.1 - b.1).abs() < 2.0), "{m:?} after {n}");
            }
        }
    }
    #[test]
    fn the_mood_is_that_of_the_chat() {
        let mut chat = Chat::default();
        assert_eq!(mood(&chat), Mood::Rest);
        chat.ask("Why?");
        assert_eq!(mood(&chat), Mood::Thinking);
        chat.take(1, Said::Step("Read a.txt".into()));
        assert_eq!(mood(&chat), Mood::Working);
        chat.take(1, Said::Text("Because".into()));
        assert_eq!(mood(&chat), Mood::Working, "it writes");
        chat.take(1, Said::End(None));
        assert_eq!((mood(&chat), news(&chat)), (Mood::Rest, Mood::Done));
        chat.ask("And?");
        chat.take(2, Said::End(Some("No connection".into())));
        assert_eq!((mood(&chat), news(&chat)), (Mood::Rest, Mood::Rest), "nothing to be glad about");
    }
    #[test]
    fn the_words_are_readable() {
        for h in (0..360).step_by(15) {
            for dark in [true, false] {
                let p = Palette::new(dark, smooth_core::color::vivid(Color::from_hsl(h as f32, 0.9, 0.4)), 0.7);
                let on = |c: Color, below: Color| below.mix(c.alpha(1.0), c.a);
                for below in [p.solid, on(p.well, p.solid)] {
                    for col in words(&p) {
                        assert!(on(col, below).contrast(below) >= 4.5, "hue {h} dark {dark}: {}", on(col, below).contrast(below));
                    }
                }
            }
        }
    }
}
