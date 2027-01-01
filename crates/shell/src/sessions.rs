//! Finding the conversations Claude Code has kept for a folder, whoever led them. They are only read, and only when the list is opened.
use crate::app::App;
use crate::jobs::Msg;
use crate::near::folder;
use crate::views::topic;
use smooth_core::chat::Talk;
use smooth_core::session::{self, Session};
use smooth_platform::util;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// So many are looked at, the last ones first.
const MOST: usize = 60;
/// So much of each to list it: a title stands at the end, the first question at the beginning.
const PEEK: u64 = 192 << 10;
/// So much of the end of one that is opened. The rest is more than the panel shows.
const READ: u64 = 32 << 20;

fn part(f: &mut File, from: u64, most: u64) -> Option<String> {
    let mut b = vec![];
    f.seek(SeekFrom::Start(from)).ok()?;
    f.take(most).read_to_end(&mut b).ok()?;
    Some(String::from_utf8_lossy(&b).into_owned())
}
fn places(root: &Path, of: &str, below: bool) -> Vec<PathBuf> {
    let all = std::fs::read_dir(root).into_iter().flatten().flatten();
    all.filter(|d| d.file_name().to_str().is_some_and(|n| session::place(n, of, below))).map(|d| d.path()).collect()
}
/// `below`: also of the folders inside it, as a repository has them.
fn list(root: &Path, of: &str, below: bool) -> Vec<Session> {
    let files = places(root, of, below).into_iter().flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten());
    let mut all: Vec<_> = files
        .filter(|f| f.path().extension().is_some_and(|e| e == "jsonl"))
        .filter_map(|f| {
            let m = f.metadata().ok()?;
            Some((m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64, m.len(), f.path()))
        })
        .collect();
    all.sort_by_key(|f| std::cmp::Reverse(f.0));
    let one = |(at, len, path): (i64, u64, PathBuf)| {
        let mut f = File::open(&path).ok()?;
        let head = part(&mut f, 0, PEEK)?;
        let tail = if len > PEEK { part(&mut f, len.saturating_sub(PEEK), PEEK)? } else { String::new() };
        session::of(path.file_stem()?.to_str()?, of, below, at, &head, &tail)
    };
    all.into_iter().take(MOST).filter_map(one).collect()
}
fn read(root: &Path, s: &Session) -> Option<Talk> {
    let path = places(root, &s.folder, false).into_iter().map(|d| d.join(format!("{}.jsonl", s.id))).find(|p| p.is_file())?;
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let all = part(&mut f, len.saturating_sub(READ), READ)?;
    Some(session::read(&s.id, s.at, all.lines())).filter(|t| !t.turns.is_empty())
}
fn root() -> PathBuf {
    folder("").join(r".claude\projects")
}

impl App {
    /// Only where they are to be seen: in the list, and before anything has been said.
    pub fn look_for_sessions(&mut self) {
        if !self.st.letter.past && !self.st.chat.now.turns.is_empty() {
            return;
        }
        let (link, of) = (self.link.clone(), self.st.chat.folder.clone());
        if self.st.letter.of != of {
            self.st.letter.sessions.clear();
            self.st.letter.of.clone_from(&of);
        }
        util::thread("sessions", move || {
            // Everything is below the folder of the user, so there it is only what was led in it.
            let all = list(&root(), &folder(&of).to_string_lossy(), !of.is_empty());

            link.send(Msg::Sessions(of, all));
        });
    }
    pub fn sessions_heard(&mut self, of: String, all: Vec<Session>) {
        if of == self.st.chat.folder {
            self.st.letter.sessions = all;
            self.dirty |= topic::VIEW;
        }
    }
    pub fn open_session(&mut self, id: &str) {
        let Some(s) = self.st.letter.sessions.iter().find(|s| s.id == id).cloned() else { return };
        let (link, of, run) = (self.link.clone(), self.st.chat.folder.clone(), self.st.chat.run);
        util::thread("session", move || {
            let talk = read(&root(), &s).map(|t| Box::new((s.folder, t)));
            link.send(Msg::Session(of, run, talk));
        });
    }
    /// `run`: what was going on when it was chosen. Whoever has gone on to something else stays there.
    pub fn session_heard(&mut self, of: String, run: u32, found: Option<Box<(String, Talk)>>) {
        if of != self.st.chat.folder || run != self.st.chat.run || !crate::views::letter::lists(&self.st) {
            return;
        }
        let Some((there, talk)) = found.map(|f| *f) else { return self.say("It could not be read", "") };
        // It goes on where it was led.
        if session::inside(&there, &folder(&of).to_string_lossy()).is_some_and(|rest| !rest.is_empty()) {
            self.st.chat.go(&there);
        }
        if self.st.chat.enter(talk) {
            self.show_past(false);
            self.near_files();
            self.chat_changed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_and_reads_what_was_said_in_a_folder() {
        let root = std::env::temp_dir().join(format!("smooth-sessions-{}", std::process::id()));
        let dir = root.join("C--Code-notes");
        std::fs::create_dir_all(&dir).unwrap();
        let line = |t: &str| format!(r#"{{"type":"user","cwd":"C:\\Code\\notes","message":{{"content":"{t}"}}}}"#);
        std::fs::write(dir.join("a.jsonl"), line("Một")).unwrap();
        // One that is larger than what is looked at, cut in the middle of a letter or not.
        let filler = format!("{{\"type\":\"blob\",\"x\":\"{}\"}}\n", "ế".repeat(100)).repeat(1500);
        std::fs::write(dir.join("b.jsonl"), format!("{}\n{filler}{}\n{{\"type\":\"custom-title\",\"customTitle\":\"Hai\"}}\n", line("x"), line("y"))).unwrap();
        std::fs::write(dir.join("c.txt"), line("no")).unwrap();
        let mut all = list(&root, r"C:\Code\notes", false);
        all.sort_by(|a, b| a.id.cmp(&b.id));
        assert_eq!(all.iter().map(|s| (s.id.as_str(), s.title.as_str())).collect::<Vec<_>>(), [("a", "Một"), ("b", "Hai")]);
        assert_eq!(read(&root, &all[1]).unwrap().turns.len(), 2);
        assert!(list(&root, r"C:\Code", false).is_empty() && list(&root, r"C:\Code", true).len() == 2);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
