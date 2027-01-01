//! What goes along with a question to Claude, the questions that wait for their turn, and the conversations that were left.
use crate::chat::{By, Chat, Talk, Turn};
use crate::worklist;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;

/// So many questions may wait: each of them is shown.
pub const WAITS: usize = 5;
/// So many conversations are kept in a folder, in all of them, and this many bytes of words.
const HERE: usize = 20;
const PAST: usize = 60;
const BYTES: usize = 2 << 20;
/// So many that were deleted are remembered.
const GONE: usize = 200;

/// A picture as Claude takes it.
#[derive(Clone, PartialEq, Eq)]
pub struct Image {
    pub media: &'static str,
    /// In base64.
    pub data: String,
}
impl std::fmt::Debug for Image {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} of {} bytes", self.media, self.data.len())
    }
}
/// Something that goes along with a question.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Extra {
    /// Claude reads it where it is.
    File(String),
    /// Only the name of a picture is written down. `path`: where it came from, if it is a file.
    Picture {
        name: String,
        #[serde(default)]
        path: String,
        #[serde(skip)]
        image: Option<Arc<Image>>,
    },
    /// Text that was pasted, as it was.
    Words { name: String, text: String },
}
const PASTED: &str = "Pasted text";
const OUTPUT: &str = "Output of ";
/// So many lines of the field are seen at once.
pub const LINES: usize = 6;
/// Of pasted text that is longer, in bytes, the middle is left out.
const WORDS: usize = 200 << 10;
/// Whether pasted text goes along on its own: the field shows a few lines, and has `room` for so many letters.
pub fn too_much(text: &str, room: usize) -> bool {
    let n = text.trim_end().chars().count();
    n > room || n > 600 || text.trim_end().lines().count() > LINES
}
/// Whether that is the name of pasted text.
pub fn is_pasted(name: &str) -> bool {
    name.starts_with(PASTED)
}
/// The same for all that is text and no file.
pub fn is_words(name: &str) -> bool {
    is_pasted(name) || name.starts_with(OUTPUT)
}
impl Extra {
    pub fn pasted(text: &str) -> Extra {
        let text = text.trim_end().replace("\r\n", "\n");
        let lines = text.lines().count();
        let size = if lines > 1 { format!("{lines} lines") } else { format!("{} letters", text.chars().count()) };
        let (text, out) = Self::fit(text);
        Extra::Words { name: [Some(format!("{PASTED}, {size}")), out].into_iter().flatten().collect::<Vec<_>>().join(", "), text }
    }
    /// What a command has written. `wrong`: it did not work.
    pub fn output(line: &str, said: &str, wrong: bool) -> Extra {
        let short: String = line.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(40).collect();
        let name = if short.is_empty() { format!("{OUTPUT}the terminal") } else { format!("{OUTPUT}{short}") };
        let said = if said.trim().is_empty() { "(nothing was written)" } else { said };
        let first = if line.is_empty() { String::new() } else { format!("> {line}\n") };
        let end = if wrong { "\n(It ended with an error.)" } else { "" };
        Extra::Words { name, text: Self::fit(format!("{first}{said}{end}")).0 }
    }
    /// The text, without its middle if it is too long, and a word about that.
    fn fit(text: String) -> (String, Option<String>) {
        if text.len() <= WORDS {
            return (text, None);
        }
        // Whole lines, where there are any.
        let (mut from, mut to) = (WORDS / 2, text.len() - WORDS / 2);
        while !text.is_char_boundary(from) {
            from -= 1;
        }
        while !text.is_char_boundary(to) {
            to += 1;
        }
        let from = text[..from].rfind('\n').filter(|i| *i > WORDS / 4).unwrap_or(from);
        let to = text[to..].find('\n').filter(|i| *i < WORDS / 4).map_or(to, |i| to + i + 1);
        let out = format!("{} KB left out", (to - from).div_ceil(1024));
        (format!("{}\n[… {out} here …]\n{}", &text[..from], &text[to..]), Some(out))
    }
    pub fn name(&self) -> &str {
        match self {
            Extra::File(p) => p.rsplit(['\\', '/']).find(|n| !n.is_empty()).unwrap_or(p),
            Extra::Picture { name, .. } | Extra::Words { name, .. } => name,
        }
    }
    /// A picture that was only in memory, and Smooth has been started anew since.
    pub fn lost(&self) -> bool {
        matches!(self, Extra::Picture { path, image: None, .. } if path.is_empty())
    }
}
/// A question that is sent once the answer before it is finished.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Waiting {
    pub id: u64,
    pub text: String,
    pub with: Vec<Extra>,
    /// Not before the user says so: the answer it waited for was stopped or went wrong, or Smooth was started anew.
    #[serde(skip, default = "held")]
    pub held: bool,
}
fn held() -> bool {
    true
}
/// A conversation that was left for a new one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Past {
    pub id: u64,
    pub folder: String,
    pub talk: Talk,
}
impl Talk {
    /// What was asked first.
    pub fn title(&self) -> &str {
        let first = self.turns.iter().find(|t| t.by == By::User);
        let words = first.map(|t| t.text.as_str()).or(self.waiting.first().map(|w| w.text.as_str())).unwrap_or_default();
        let line = words.trim().lines().next().unwrap_or_default();
        if line.is_empty() {
            first.and_then(|t| t.with.first()).map_or("…", String::as_str)
        } else {
            line
        }
    }
}
impl Past {
    pub fn title(&self) -> &str {
        self.talk.title()
    }
    fn bytes(&self) -> usize {
        self.talk.turns.iter().map(|t| t.text.len() + t.change.as_ref().map_or(0, |c| c.text.len())).sum()
    }
}

pub fn base64(b: &[u8]) -> String {
    const ALL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - c.len()));
        for i in 0..4 {
            out.push(if i <= c.len() { ALL[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}
/// A question in pieces: the pictures come before the words about them.
pub fn blocks(text: &str, with: &[Extra], now: &str) -> Value {
    let say = |t: String| json!({ "type": "text", "text": t });
    let (mut all, mut notes) = (vec![], vec![]);
    for e in with {
        match e {
            Extra::Picture { image: Some(i), path, .. } => {
                all.push(json!({ "type": "image", "source": { "type": "base64", "media_type": i.media, "data": i.data } }));
                if !path.is_empty() {
                    notes.push(format!("The picture above is the file {path}"));
                }
            }
            Extra::Picture { path, .. } if !path.is_empty() => notes.push(format!("The user attached the file {path}")),
            Extra::File(path) => notes.push(format!("The user attached the file {path}")),
            Extra::Words { name, text } => all.push(say(format!("{name}:\n<pasted>\n{text}\n</pasted>"))),
            Extra::Picture { name, .. } => notes.push(format!("The user attached a picture, {name}, but it is no longer there")),
        }
    }
    if !text.is_empty() {
        all.push(say(text.into()));
    }
    notes.push(format!("Sent at {now}"));
    all.push(say(format!("({})", notes.join(".\n"))));
    all.into()
}

impl Chat {
    /// Begin with a question and what goes along with it. `false` while the last one is being answered, or if nothing was asked.
    pub fn ask_with(&mut self, text: &str, with: &[Extra]) -> bool {
        if self.busy || text.trim().is_empty() && with.is_empty() {
            return false;
        }
        self.now.turns.push(Turn { by: By::User, text: text.trim().into(), with: with.iter().map(|e| e.name().into()).collect(), ..Turn::default() });
        (self.busy, self.step) = (true, String::new());
        self.run += 1;
        self.still = false;
        // A list that is done belongs to what was asked before.
        if worklist::over(&self.now.tasks) {
            self.now.tasks.clear();
        }
        true
    }

    // What waits belongs to its conversation, so it never gets into the one of another folder.

    /// Ask that afterwards. `false` if there is no room.
    pub fn wait(&mut self, text: &str, with: Vec<Extra>) -> bool {
        let all = &mut self.now.waiting;
        if all.len() >= WAITS {
            return false;
        }
        let id = all.iter().map(|w| w.id).max().unwrap_or(0) + 1;
        all.push(Waiting { id, text: text.trim().into(), with, held: false });
        true
    }
    /// Nothing goes out by itself any more.
    pub fn hold(&mut self) {
        self.now.waiting.iter_mut().for_each(|w| w.held = true);
    }
    /// What is to be asked now.
    pub fn due(&mut self) -> Option<Waiting> {
        let i = self.now.waiting.iter().position(|w| !w.held).filter(|_| !self.busy)?;
        Some(self.now.waiting.remove(i))
    }
    /// It may go out: the next time, or at once if there is no answer on its way.
    pub fn release(&mut self, id: u64) -> Option<Waiting> {
        let i = self.now.waiting.iter().position(|w| w.id == id)?;
        self.now.waiting[i].held = false;
        (!self.busy).then(|| self.now.waiting.remove(i))
    }
    pub fn unwait(&mut self, id: u64) {
        self.now.waiting.retain(|w| w.id != id);
    }

    // The conversations before this one.

    /// Keep a conversation that is no longer the one of its folder. The oldest ones make room.
    pub(crate) fn leave(&mut self, folder: String, mut talk: Talk) {
        // One that was only looked at is still where it came from.
        if (talk.turns.is_empty() || talk.copy) && talk.waiting.is_empty() {
            return;
        }
        talk.waiting.iter_mut().for_each(|w| w.held = true);
        let id = self.past.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        self.past.push(Past { id, folder: folder.clone(), talk });
        let here = |p: &Past| p.folder == folder;
        while self.past.iter().filter(|p| here(p)).count() > HERE {
            let Some(i) = self.past.iter().position(here) else { break };
            self.past.remove(i);
        }
        // The one that has just come stays, however long it is.
        while self.past.len() > PAST || self.past.len() > 1 && self.past.iter().map(Past::bytes).sum::<usize>() > BYTES {
            self.past.remove(0);
        }
    }
    /// Those of this folder, the last one first.
    pub fn earlier(&self) -> impl Iterator<Item = &Past> {
        self.past.iter().rev().filter(|p| p.folder == self.folder)
    }
    /// Go on with one of them. `false` while an answer is on its way.
    pub fn back(&mut self, id: u64) -> bool {
        if self.busy {
            return false;
        }
        let Some(i) = self.past.iter().position(|p| p.id == id && p.folder == self.folder) else { return false };
        let there = self.past.remove(i).talk;
        self.enter(there)
    }
    /// Go on with a conversation in this folder, and keep the one before. `false` while an answer is on its way.
    pub fn enter(&mut self, there: Talk) -> bool {
        if self.busy {
            return false;
        }
        let used = self.now.used;
        let was = std::mem::replace(&mut self.now, Talk { used, ..there });
        self.leave(self.folder.clone(), was);
        self.step.clear();
        self.still = false;
        self.run += 1;
        true
    }
    pub fn forget(&mut self, id: u64) {
        let Some(i) = self.past.iter().position(|p| p.id == id) else { return };
        // Claude Code still has it, but nobody wants to see it again.
        self.gone.extend(self.past.remove(i).talk.session);
        self.gone.drain(..self.gone.len().saturating_sub(GONE));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::{question, Said};

    #[test]
    fn pasted_text_stays_as_it_is() {
        assert!(!too_much("một dòng\n", 2000) && too_much("một dòng", 3) && !too_much("a\nb\nc", 2000) && too_much(&"a\n".repeat(7), 2000) && too_much(&"a".repeat(601), 2000));
        let log = (0..300).map(|i| format!("  dòng {i}\tế")).collect::<Vec<_>>().join("\r\n");
        let e = Extra::pasted(&log);
        assert!(e.name() == "Pasted text, 300 lines" && is_pasted(e.name()) && !e.lost());
        let sent = blocks("Sao vậy?", std::slice::from_ref(&e), "9:00");
        assert!(sent[0]["text"].as_str().unwrap().contains(&log.replace("\r\n", "\n")) && sent[1]["text"] == "Sao vậy?");
        // It waits with its question, even while Smooth is started anew.
        let w = Waiting { with: vec![e], ..Default::default() };
        assert_eq!(serde_json::from_str::<Waiting>(&serde_json::to_string(&w).unwrap()).unwrap().with, w.with);
        for long in ["ế".repeat(WORDS), "một dòng ế\n".repeat(WORDS / 8)] {
            let Extra::Words { name, text } = Extra::pasted(&long) else { panic!() };
            assert!(name.ends_with("KB left out") && text.len() < WORDS + 100 && text.contains("left out here"), "{name}");
        }
    }

    #[test]
    fn what_a_command_has_written() {
        let Extra::Words { name, text } = Extra::output("cargo  test --workspace --profile fast --locked", "ok", true) else { panic!() };
        assert!(name == "Output of cargo test --workspace --profile fast --" && is_words(&name) && !is_pasted(&name), "{name}");
        assert_eq!(text, "> cargo  test --workspace --profile fast --locked\nok\n(It ended with an error.)");
        let Extra::Words { name, text } = Extra::output("", " \n", false) else { panic!() };
        assert_eq!((name.as_str(), text.as_str()), ("Output of the terminal", "(nothing was written)"));
    }

    fn picture(path: &str) -> Extra {
        Extra::Picture { name: "Picture".into(), path: path.into(), image: Some(Arc::new(Image { media: "image/png", data: "QUJD".into() })) }
    }
    #[test]
    fn bytes_become_letters() {
        assert_eq!(["", "f", "fo", "foo", "foob"].map(|s| base64(s.as_bytes())), ["", "Zg==", "Zm8=", "Zm9v", "Zm9vYg=="]);
        assert_eq!(base64(&[0xfb, 0xff, 0xfe]), "+//+");
    }
    #[test]
    fn a_question_takes_its_pictures_and_files_along() {
        let q = |text: &str, with: &[Extra]| serde_json::from_str::<Value>(&question(text, with, "9:00")).unwrap().pointer("/message/content").unwrap().clone();
        let all = q("Look", &[Extra::File(r"C:\a b\c.rs".into()), picture("")]);
        assert_eq!(all[0], json!({ "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": "QUJD" } }));
        assert_eq!(all[1]["text"], "Look");
        let note = all[2]["text"].as_str().unwrap();
        assert!(note.contains(r"C:\a b\c.rs") && note.contains("Sent at 9:00"));
        // Without words there is no empty piece, which would be refused.
        let all = q("", &[picture(r"C:\p.png")]);
        assert!(all.as_array().unwrap().len() == 2 && all[1]["text"].as_str().unwrap().contains(r"C:\p.png"));
        assert_eq!(q("/compact", &[]), "/compact");
    }
    #[test]
    fn the_next_question_waits_for_the_answer() {
        let mut c = Chat::default();
        c.ask("One");
        assert!(c.wait("Two", vec![picture("")]) && c.wait("Three", vec![]) && c.due().is_none());
        c.take(1, Said::End(None));
        let two = c.due().unwrap();
        assert!(c.ask_with(&two.text, &two.with) && c.due().is_none());
        assert_eq!(c.now.turns.last().unwrap().with, ["Picture"]);
        // It was stopped, or went wrong: only the user knows whether the others still make sense.
        c.hold();
        c.take(2, Said::End(None));
        assert!(c.due().is_none() && c.now.waiting.len() == 1);
        // A new one behind it does not take it along.
        c.ask("Else");
        c.wait("Then", vec![]);
        c.take(3, Said::End(None));
        assert_eq!(c.due().unwrap().text, "Then");
        let id = c.now.waiting[0].id;
        assert_eq!(c.release(id).unwrap().text, "Three");
        c.ask("x");
        assert!((0..WAITS).all(|_| c.wait("y", vec![])) && !c.wait("too many", vec![]));
        c.unwait(1);
        assert_eq!(c.now.waiting.len(), WAITS - 1);
    }
    #[test]
    fn what_waits_stays_in_its_folder() {
        let mut c = Chat::default();
        c.ask("One");
        c.wait("Two", vec![]);
        c.hold();
        c.take(1, Said::End(None));
        c.go(r"C:\a");
        assert!(c.now.waiting.is_empty() && c.due().is_none());
        c.go("");
        assert!(c.now.waiting.len() == 1 && c.due().is_none());
        // Nor does it go with a new conversation, or get lost there.
        c.clear();
        assert!(c.now.waiting.is_empty());
        let id = c.earlier().next().unwrap().id;
        assert!(c.back(id) && c.now.waiting[0].text == "Two" && c.due().is_none());
    }
    #[test]
    fn what_waits_is_there_the_next_day() {
        let mut c = Chat::default();
        c.ask("One");
        c.wait("Two", vec![picture(""), picture(r"C:\p.png")]);
        let text = serde_json::to_string(&c).unwrap();
        assert!(!text.contains("QUJD"), "no picture is written down");
        let mut c: Chat = serde_json::from_str(&text).unwrap();
        assert!(c.due().is_none(), "nothing is sent without being asked for");
        let w = c.release(1).unwrap();
        assert_eq!(w.with.iter().map(Extra::lost).collect::<Vec<_>>(), [true, false]);
        let q = question(&w.text, &w.with, "");
        assert!(!q.contains("base64") && q.contains("no longer there") && q.contains(r"C:\\p.png"));
    }
    #[test]
    fn goes_back_to_an_earlier_conversation() {
        let mut c = Chat::default();
        c.clear();
        assert!(c.past.is_empty(), "nothing was said");
        for (i, q) in ["First\nof all", "Second"].iter().enumerate() {
            c.ask(q);
            c.take(c.run, Said::Session(i.to_string()));
            c.take(c.run, Said::End(None));
            c.clear();
        }
        let list = |c: &Chat| c.earlier().map(|p| (p.id, p.title().to_string())).collect::<Vec<_>>();
        assert_eq!(list(&c), [(2, "Second".into()), (1, "First".into())]);
        let run = c.run;
        assert!(c.back(1) && c.run > run && c.now.session.as_deref() == Some("0"));
        assert_eq!(list(&c).len(), 1);
        assert!(c.back(2) && list(&c)[0].1 == "First", "the one before is still there");
        c.ask("x");
        let id = c.earlier().next().unwrap().id;
        assert!(!c.back(id), "not while it works");
        // It was left in the middle, and goes on where it was.
        c.clear();
        assert!(!c.busy && c.earlier().next().unwrap().talk.session.as_deref() == Some("1"));
        c.go(r"C:\a");
        assert!(c.earlier().next().is_none() && !c.back(id), "another folder has its own");
        c.go("");
        c.forget(id);
        assert_eq!(list(&c).len(), 1);
    }
    #[test]
    fn the_past_has_an_end() {
        let mut c = Chat::default();
        let say = |c: &mut Chat, t: &str| {
            c.ask(t);
            c.take(c.run, Said::End(None));
            c.clear();
        };
        (0..HERE + 3).for_each(|i| say(&mut c, &i.to_string()));
        assert_eq!((c.earlier().count(), c.earlier().last().unwrap().title()), (HERE, "3"));
        for f in 0..5 {
            c.go(&format!(r"C:\{f}"));
            (0..HERE).for_each(|i| say(&mut c, &i.to_string()));
        }
        assert_eq!(c.past.len(), PAST);
        say(&mut c, &"a".repeat(BYTES + 1));
        assert_eq!(c.past.len(), 1);
    }
    #[test]
    fn a_folder_that_makes_room_leaves_its_conversation() {
        let mut c = Chat::default();
        c.ask("home");
        c.take(1, Said::End(None));
        (0..20).for_each(|i| c.go(&format!(r"C:\{i}")));
        c.go("");
        assert!(c.now.turns.is_empty() && c.earlier().next().unwrap().title() == "home");
    }
    #[test]
    fn reads_what_older_versions_have_written() {
        let old = r#"{"folder":"C:\\a","model":"opus","effort":"high","mode":"plan","models":[{"id":"opus","name":"Opus","efforts":["low"]}],
            "now":{"turns":[{"by":"User","text":"One"},{"by":"Claude","text":"Two"},{"by":"Step","text":"Read x"}],"session":"s","used":4},
            "others":{"":{"turns":[{"by":"User","text":"home"}],"session":"h","used":3}}}"#;
        let mut c: Chat = serde_json::from_str(old).unwrap();
        assert_eq!((c.folder.as_str(), c.model.as_str(), c.mode.as_str(), c.models.len()), (r"C:\a", "opus", "plan", 1));
        assert_eq!((c.now.turns.len(), c.now.session.as_deref(), c.now.used), (3, Some("s"), 4));
        assert!(c.past.is_empty() && c.now.waiting.is_empty() && c.now.turns.iter().all(|t| t.with.is_empty()));
        c.go("");
        assert_eq!((c.now.turns[0].text.as_str(), c.now.session.as_deref()), ("home", Some("h")));
    }
}
