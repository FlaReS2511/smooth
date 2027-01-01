//! Writing to Claude: what goes along with a question, and questions asked while an answer is on its way.
//!
//! What is sent meanwhile waits in its conversation, and goes out by itself once the answer is finished. After a stop or an
//! error it stays where it is until the user sends it. As long as something wants a permission, nothing can be sent; and
//! words that were already being written when Claude began to ask something are no answer to that, but wait as well.
use crate::app::App;
use crate::jobs::Msg;
use crate::state::*;
use crate::surface::Turned;
use crate::views::topic;
use smooth_compose::Bitmap;
use smooth_core::chat::By;
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::letter::{base64, Extra, Image, Waiting};
use smooth_core::stash::is_picture;
use smooth_platform::image::{self, Pixels};
use smooth_platform::{clipboard, util, vault};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// So much goes along with one question.
pub const MOST: usize = 6;
/// Claude looks at no more pixels than this on the longer side.
const SIDE: u32 = 1568;
/// Up to here a picture goes as it is, or as a PNG. Above, it becomes a JPEG, and never more than `LARGEST`.
const LIGHT: usize = 1_500_000;
const LARGEST: usize = 3_500_000;
/// Files above this are not even opened to look for a picture.
const HEAVY: u64 = 64 << 20;
/// For the small picture in the panel.
const FACE: u32 = 72;
/// Whoever goes to fetch a file for the chat clicks somewhere else and closes it. So long it opens again under what is dragged.
const FETCHING: Duration = Duration::from_secs(60);

/// A key answers Claude only once one has had the time to see what it asks.
const SEEN: Duration = Duration::from_millis(600);

/// Something beside the field of the chat.
pub struct Carry {
    pub id: u64,
    /// `None` while it is being read.
    pub what: Option<Extra>,
    pub face: Option<Rc<Bitmap>>,
}
/// What belongs to the question that is being written.
#[derive(Default)]
pub struct Letter {
    pub with: Vec<Carry>,
    last: u64,
    /// It was sent while something was still being read.
    eager: bool,
    /// The question of Claude that was seen last.
    asked: Option<String>,
    /// There were words in the field already when that came.
    late: bool,
    /// The list of the earlier conversations is open.
    pub past: bool,
    /// What Claude Code has kept for the folder `of`. It is looked for when the list is seen.
    pub sessions: Vec<smooth_core::session::Session>,
    pub of: String,
    /// Those that were taken off the list just now. They are gone once it is left.
    pub dropped: Vec<u64>,
    /// What is known of the answers that do not change any more.
    pub laid: crate::views::chat::Laid,
    /// What Claude waits for, and since when that can be seen.
    waits: Option<String>,
    pub since: Option<Instant>,
    /// The last question, with the number of its answer and its folder. Only until that has gone well.
    pub sent: Option<(u32, String, Waiting)>,
    /// The newest words are out of sight.
    pub away: bool,
    /// When the chat was closed by a click somewhere else.
    pub left: Option<Instant>,
}
pub enum Source {
    Clipboard,
    Files(Vec<String>),
    /// Pictures that are no files.
    Bytes(Vec<Vec<u8>>),
}
/// What was read, with something to show of it.
pub type Found = (Extra, Option<Pixels>);

impl State {
    /// Whether what is in the field answers the question of Claude.
    pub fn answers(&self) -> bool {
        self.chat.asks.first().is_some_and(|a| a.question().is_some()) && !self.letter.late && self.letter.with.is_empty()
    }
    /// Whether there is something to be sent.
    pub fn has_letter(&self) -> bool {
        !self.draft(Field::Chat).trim().is_empty() || !self.letter.with.is_empty()
    }
    /// Claude waits for a permission. The field is gone meanwhile, and what is typed belongs nowhere.
    pub fn may(&self) -> bool {
        self.chat.asks.first().is_some_and(|a| a.question().is_none())
    }
    /// Whether a key may answer what Claude asks.
    fn ready(&self) -> bool {
        self.letter.since.is_some_and(|t| t.elapsed() >= SEEN)
    }
    /// The answer with that number, while nothing else has been written.
    fn picked(&self, c: char) -> Option<String> {
        let n = c.to_digit(10)?.checked_sub(1)? as usize;
        let q = self.chat.asks.first()?.question()?;
        q.options.get(n).filter(|_| self.ready() && self.answers() && self.draft(Field::Chat).is_empty()).cloned()
    }
    /// What can be asked once more, as its answer went wrong.
    pub fn again(&self) -> Option<&Waiting> {
        let c = &self.chat;
        let (run, folder, w) = self.letter.sent.as_ref()?;
        (!c.busy && *run == c.run && *folder == c.folder && c.now.turns.last().is_some_and(|t| t.by == By::Trouble)).then_some(w)
    }
    /// Take note of a new question. Nobody can have written an answer before it was there.
    pub fn note_question(&mut self) {
        let waits = self.chat.asks.first().map(|a| format!("{} {}", a.id(), a.picked()));
        if waits != self.letter.waits {
            (self.letter.waits, self.letter.since) = (waits, Some(Instant::now()));
            // The field goes away, and what was being put together stays as it is. Its end is not heard any more.
            if let Some(t) = self.drafts.get_mut(&Field::Chat).filter(|_| self.chat.asks.first().is_some_and(|a| a.question().is_none())) {
                if let Some(p) = t.preedit.take() {
                    t.commit_preedit(&p.text);
                }
            }
        }
        let now = self.chat.asks.first().and_then(|a| Some(a.question()?.text.clone()));
        if now != self.letter.asked {
            self.letter.late = now.is_some() && self.has_letter();
            self.letter.asked = now;
        }
    }
    pub fn letter_edited(&mut self) {
        if self.draft(Field::Chat).trim().is_empty() {
            self.letter.late = false;
        }
    }
}

impl App {
    /// Enter in the chat, or the button next to the field.
    pub fn send_letter(&mut self) {
        let text = self.st.draft(Field::Chat).trim().to_string();
        // The field is not there while it wants a permission, nor in the list of the earlier conversations.
        if self.st.letter.past || !self.st.has_letter() || self.st.chat.asks.first().is_some_and(|a| a.question().is_none()) {
            return;
        }
        if self.st.answers() {
            let answer = self.st.chat.pick(&text);
            self.clear_letter();
            return self.chat_say(answer);
        }
        if self.st.letter.with.iter().any(|c| c.what.is_none()) {
            self.st.letter.eager = true;
            return;
        }
        let with: Vec<Extra> = self.st.letter.with.iter().filter_map(|c| c.what.clone()).collect();
        if !self.st.chat.busy {
            self.clear_letter();
            self.ask_claude(Waiting { text, with, ..Default::default() });
        } else if self.st.chat.wait(&text, with) {
            self.clear_letter();
            self.chat_changed();
        } else {
            self.say("Enough is waiting", "Send this one later");
        }
    }
    fn clear_letter(&mut self) {
        self.st.drafts.insert(Field::Chat, TextBox::default());
        self.st.letter.with.clear();
        (self.st.letter.late, self.st.letter.eager) = (false, false);
        self.dirty |= topic::EDIT;
    }
    pub fn ask_claude(&mut self, w: Waiting) {
        self.drop_past();
        if self.st.chat.ask_with(&w.text, &w.with) {
            self.st.chat.now.at = util::now();
            self.st.letter.sent = Some((self.st.chat.run, self.st.chat.folder.clone(), w.clone()));
            self.chat_begin(w.text, w.with);
        }
    }

    pub fn chat_turn(&mut self, to: Turned) {
        let Some((n, slot)) = self.front() else { return };
        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
            let what = s.what.clone();
            s.page.turned(cx, &what, to)
        });
        self.rests();
    }
    /// Ctrl+Enter allows what Claude wants to do. "Always" has no key.
    pub fn allow_key(&mut self) -> bool {
        if self.panel() != Some(&What::Chat) || self.st.letter.past || !self.st.may() {
            return false;
        }
        if self.st.ready() {
            self.act(Act::ChatAllow(smooth_core::chat::Word::Yes), self.keyboard());
        }
        true
    }
    /// A number chooses one of the answers.
    pub fn pick_key(&mut self, c: char) -> bool {
        if self.panel() != Some(&What::Chat) || self.st.letter.past {
            return false;
        }
        let Some(p) = self.st.picked(c) else { return false };
        self.act(Act::ChatPick(p), self.keyboard());
        true
    }

    // What goes along.

    pub fn attach(&mut self, from: Source) {
        self.st.letter.past = false;
        self.dirty |= topic::VIEW;
        let room = MOST.saturating_sub(self.st.letter.with.len());
        if room == 0 {
            return self.full();
        }
        self.st.letter.last += 1;
        let id = self.st.letter.last;
        self.st.letter.with.push(Carry { id, what: None, face: None });
        let link = self.link.clone();
        util::thread("attach", move || link.send(Msg::Attached(id, read(from))));
    }
    /// Text that is too much for the field, or would lose its lines there.
    pub fn attach_words(&mut self, text: &str) {
        self.carry(Extra::pasted(text));
    }
    fn carry(&mut self, what: Extra) {
        if self.st.letter.with.len() >= MOST {
            return self.full();
        }
        self.st.letter.last += 1;
        let id = self.st.letter.last;
        self.st.letter.with.push(Carry { id, what: Some(what), face: None });
        self.dirty |= topic::VIEW;
    }
    /// What the last command in the terminal has written.
    pub fn attach_output(&mut self) {
        let Some(what) = self.st.term.as_ref().and_then(|t| t.output()) else { return };
        self.set_field(Some(Field::Chat));
        // Pressed twice it does not go along twice.
        if self.st.letter.with.iter().any(|c| c.what.as_ref() == Some(&what)) {
            return;
        }
        self.carry(what);
    }
    fn full(&mut self) {
        self.say(&format!("No more than {MOST} at a time"), "");
    }
    pub fn attached(&mut self, id: u64, found: Vec<Found>) {
        let l = &mut self.st.letter;
        // It may have been taken away meanwhile.
        let Some(at) = l.with.iter().position(|c| c.id == id) else { return };
        l.with.remove(at);
        let nothing = found.is_empty();
        let too_many = l.with.len() + found.len() > MOST;
        for (i, (what, face)) in found.into_iter().take(MOST - l.with.len()).enumerate() {
            l.last += 1;
            l.with.insert(at + i, Carry { id: l.last, what: Some(what), face: face.map(|p| Bitmap::new(p.w, p.h, p.bgra)) });
        }
        self.dirty |= topic::VIEW;
        if nothing || too_many {
            // It is not what was meant to be sent.
            l.eager = false;
        }
        if nothing {
            self.say(tr("Picture"), "It could not be read");
        } else if too_many {
            self.full();
        }
        if self.st.letter.eager && self.st.letter.with.iter().all(|c| c.what.is_some()) {
            self.st.letter.eager = false;
            self.send_letter();
        }
    }
    pub fn unattach(&mut self, id: u64) {
        self.st.letter.with.retain(|c| c.id != id);
        self.st.letter.eager = false;
        self.dirty |= topic::VIEW;
    }
    /// Files are dragged over the pill: does the user come back to the chat with them?
    pub fn fetches(&self) -> bool {
        self.st.cfg.ai.chat && self.st.letter.left.is_some_and(|t| t.elapsed() < FETCHING)
    }

    // The earlier conversations.

    /// What was taken off the list does not come back.
    pub fn drop_past(&mut self) {
        let all = std::mem::take(&mut self.st.letter.dropped);
        if !all.is_empty() {
            all.into_iter().for_each(|id| self.st.chat.forget(id));
            self.chat_changed();
        }
    }
    pub fn show_past(&mut self, on: bool) {
        self.drop_past();
        self.st.letter.past = on && !self.st.chat.busy;
        if self.st.letter.past {
            self.look_for_sessions();
        }
        self.show_focus(None);
        self.set_field((!self.st.letter.past).then_some(Field::Chat));
        self.dirty |= topic::VIEW;
    }
}

/// Slow; not on the thread with the windows.
fn read(from: Source) -> Vec<Found> {
    let picture = |b: &[u8]| one(b, tr("Picture"), "");
    match from {
        Source::Files(all) => all.into_iter().take(MOST + 1).map(file).collect(),
        Source::Bytes(all) => all.iter().take(MOST + 1).filter_map(|b| picture(b)).collect(),
        Source::Clipboard => match clipboard::read_things(clipboard::reader()) {
            Some(clipboard::Clip::Files(all)) => read(Source::Files(all)),
            Some(clipboard::Clip::Png(b)) => picture(&b).into_iter().collect(),
            Some(clipboard::Clip::Image(p)) => {
                let k = (SIDE as f64 / p.w.max(p.h).max(1) as f64).min(1.0);
                let p = if k < 1.0 { p.shrink((p.w as f64 * k) as u32, (p.h as f64 * k) as u32) } else { p };
                packed(&p).map(|i| found(i, &p, tr("Picture"), "")).into_iter().collect()
            }
            _ => vec![],
        },
    }
}
/// A picture is looked at. Everything else, and what only looks like one, Claude reads for itself.
fn file(path: String) -> Found {
    let light = || std::fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= HEAVY);
    let bytes = || if vault::ours(&path) { vault::read(&path).ok() } else { std::fs::read(&path).ok() };
    let seen = is_picture(&path).then_some(()).filter(|_| light()).and_then(|_| bytes()).and_then(|b| one(&b, Extra::File(path.clone()).name(), &path));
    seen.unwrap_or((Extra::File(path), None))
}
fn one(b: &[u8], name: &str, path: &str) -> Option<Found> {
    let p = image::decode(b, SIDE).ok()?;
    // One that reaches the limit may have been larger.
    let as_it_is = media(b).filter(|_| b.len() <= LIGHT && p.w.max(p.h) < SIDE).map(|media| Image { media, data: base64(b) });
    Some(found(as_it_is.or_else(|| packed(&p))?, &p, name, path))
}
/// The kinds Claude can look at, by how they begin.
fn media(b: &[u8]) -> Option<&'static str> {
    match b {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}
fn packed(p: &Pixels) -> Option<Image> {
    if let Some(b) = image::png(p).ok().filter(|b| b.len() <= LIGHT) {
        return Some(Image { media: "image/png", data: base64(&b) });
    }
    let b = image::jpeg(p).ok()?;
    if b.len() > LARGEST {
        return packed(&p.shrink(p.w / 2, p.h / 2));
    }
    Some(Image { media: "image/jpeg", data: base64(&b) })
}
fn found(image: Image, p: &Pixels, name: &str, path: &str) -> Found {
    (Extra::Picture { name: name.into(), path: path.into(), image: Some(Arc::new(image)) }, Some(face(p)))
}
/// The middle of a picture, small and square.
fn face(p: &Pixels) -> Pixels {
    let side = p.w.min(p.h);
    let (x, y) = ((p.w - side) / 2, (p.h - side) / 2);
    let row = |r: u32| ((r * p.w + x) * 4) as usize..((r * p.w + x + side) * 4) as usize;
    let bgra = (y..y + side).flat_map(|r| p.bgra[row(r)].iter().copied()).collect();
    Pixels { w: side, h: side, bgra }.shrink(FACE, FACE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::state;
    use smooth_core::chat::{hear, Said};

    fn noise(w: u32, h: u32) -> Pixels {
        let mut n = 7u32;
        let mut next = || {
            n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (n >> 24) as u8
        };
        Pixels { w, h, bgra: (0..w * h).flat_map(|_| [next(), next(), next(), 255]).collect() }
    }
    fn image_of(e: &Extra) -> &Image {
        match e {
            Extra::Picture { image: Some(i), .. } => i,
            other => panic!("{other:?}"),
        }
    }
    fn com(f: impl FnOnce() + Send + 'static) {
        let (tx, rx) = std::sync::mpsc::channel();
        util::thread("test", move || {
            f();
            let _ = tx.send(());
        });
        rx.recv().expect("it did not get to its end");
    }
    #[test]
    fn a_picture_fits_whatever_it_was() {
        com(|| {
            let small = image::png(&noise(40, 20)).unwrap();
            let (e, f) = one(&small, "a.png", r"C:\a.png").unwrap();
            assert_eq!((image_of(&e).media, image_of(&e).data == base64(&small), e.name()), ("image/png", true, "a.png"));
            assert_eq!(f.map(|f| (f.w, f.h)), Some((20, 20)));
            // Large, and nothing a PNG could make small.
            let large = image::png(&noise(2400, 1200)).unwrap();
            let (e, _) = one(&large, "b", "").unwrap();
            let i = image_of(&e);
            assert!(i.media == "image/jpeg" && i.data.len() <= LARGEST * 4 / 3 + 4, "{i:?}");
            assert!(one(b"no picture", "c", "").is_none());
        });
    }
    #[test]
    fn a_jpeg_has_paper_behind_it() {
        com(|| {
            let glass = Pixels { w: 32, h: 32, bgra: vec![0; 32 * 32 * 4] };
            let b = image::jpeg(&glass).unwrap();
            assert_eq!(media(&b), Some("image/jpeg"));
            assert!(image::decode(&b, 0).unwrap().bgra.iter().all(|v| *v > 250));
        });
    }
    #[test]
    fn other_files_are_only_named() {
        com(|| {
            let dir = std::env::temp_dir().join(format!("smooth-letter-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let put = |n: &str, b: &[u8]| {
                let p = dir.join(n);
                std::fs::write(&p, b).unwrap();
                p.to_string_lossy().into_owned()
            };
            let all = vec![put("a.rs", b"fn main() {}"), put("broken.png", b"no"), put("p.png", &image::png(&noise(8, 8)).unwrap()), dir.to_string_lossy().into_owned()];
            let got = read(Source::Files(all.clone()));
            assert!(got[0].0 == Extra::File(all[0].clone()) && got[1].0 == Extra::File(all[1].clone()) && got[3].0 == Extra::File(all[3].clone()));
            assert!(matches!(&got[2].0, Extra::Picture { path, .. } if *path == all[2]) && got[2].1.is_some());
            std::fs::remove_dir_all(&dir).unwrap();
        });
    }
    #[test]
    fn keys_answer_only_what_was_seen() {
        let long_ago = || Instant::now().checked_sub(Duration::from_secs(5));
        let mut st = state();
        st.chat.ask("x");
        st.chat.take(
            1,
            hear(r#"{"type":"control_request","request_id":"a","request":{"subtype":"can_use_tool","tool_name":"AskUserQuestion","input":{"questions":[{"question":"A?","options":[{"label":"One"},{"label":"Two"}]},{"question":"B?","options":[{"label":"Three"}]}]}}}"#)
                .remove(0),
        );
        st.note_question();
        assert!(!st.may() && st.picked('2').is_none(), "it has only just come");
        st.letter.since = long_ago();
        st.note_question();
        assert_eq!(st.picked('2').as_deref(), Some("Two"));
        assert!(['0', '3', 'a'].iter().all(|c| st.picked(*c).is_none()));
        // Something else is being written.
        st.drafts.insert(Field::Chat, TextBox::new("v"));
        assert!(st.picked('2').is_none());
        st.drafts.insert(Field::Chat, TextBox::default());
        // The next question is a new one.
        assert!(st.chat.pick("Two").is_none());
        st.note_question();
        assert!(st.picked('1').is_none());
        st.chat.take(1, Said::Withdraw("a".into()));
        st.chat.take(1, hear(r#"{"type":"control_request","request_id":"b","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"dir"}}}"#).remove(0));
        st.drafts.insert(Field::Chat, TextBox::new("một "));
        st.drafts.get_mut(&Field::Chat).unwrap().set_preedit("tiê", 3);
        st.note_question();
        assert!(st.may() && !st.ready() && st.picked('1').is_none());
        assert!(st.draft(Field::Chat) == "một tiê" && !st.drafts[&Field::Chat].composing());
    }
    #[test]
    fn what_went_wrong_can_be_asked_again() {
        let mut st = state();
        let w = Waiting { text: "One ".into(), with: vec![Extra::pasted("a\nb")], ..Default::default() };
        let ask = |st: &mut State| {
            assert!(st.chat.ask_with(&w.text, &w.with));
            st.letter.sent = Some((st.chat.run, st.chat.folder.clone(), w.clone()));
        };
        ask(&mut st);
        assert!(st.again().is_none(), "it is on its way");
        st.chat.take(st.chat.run, Said::End(Some("No network".into())));
        assert_eq!(st.again(), Some(&w));
        st.chat.unask(&w.text);
        assert!(st.chat.now.turns.is_empty());
        ask(&mut st);
        st.chat.take(st.chat.run, Said::Text("Half".into()));
        st.chat.take(st.chat.run, Said::End(Some("No network".into())));
        // What was said stays.
        st.chat.unask(&w.text);
        assert_eq!(st.chat.now.turns.len(), 2);
        ask(&mut st);
        st.chat.take(st.chat.run, Said::End(None));
        assert!(st.again().is_none());
        ask(&mut st);
        st.chat.take(st.chat.run, Said::End(Some("x".into())));
        st.chat.clear();
        assert!(st.again().is_none(), "another conversation");
    }
    #[test]
    fn what_was_being_written_is_no_answer() {
        let ask = |q: &str| {
            hear(&format!(
                r#"{{"type":"control_request","request_id":"{q}","request":{{"subtype":"can_use_tool","tool_name":"AskUserQuestion","input":{{"questions":[{{"question":"{q}","options":[]}}]}}}}}}"#
            ))
            .remove(0)
        };
        let mut st = state();
        let write = |st: &mut State, t: &str| {
            st.drafts.insert(Field::Chat, TextBox::new(t));
            st.letter_edited();
        };
        st.chat.ask("x");
        write(&mut st, "And also");
        st.chat.take(1, ask("A?"));
        st.note_question();
        assert!(!st.answers());
        // Once it is gone, what comes next is meant for the question.
        write(&mut st, "");
        write(&mut st, "Yes");
        st.note_question();
        assert!(st.answers());
        // The next question is another one.
        st.chat.take(1, Said::Withdraw("A?".into()));
        st.chat.take(1, ask("B?"));
        st.note_question();
        assert!(!st.answers());
        write(&mut st, "");
        assert!(st.answers());
        // An answer takes nothing along.
        st.letter.with.push(Carry { id: 1, what: None, face: None });
        assert!(!st.answers());
    }
}
