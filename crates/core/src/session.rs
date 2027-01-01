//! The conversations Claude Code keeps for itself: a file for each, with a JSON object per line, in a folder named after the one it worked in.
use crate::chat::{self, By, Chat, Said, Talk, Turn};
use serde_json::Value;

/// One of them, as it is listed.
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub id: String,
    pub title: String,
    /// Where it was led: the folder it was looked for in, or one below.
    pub folder: String,
    /// When something was last said, in seconds of UTC.
    pub at: i64,
    /// Whether it was led in the Claude app.
    pub app: bool,
}

/// Names longer than this are cut there, and something that cannot be foreseen follows.
const NAME: usize = 200;
fn dashed(folder: &str) -> String {
    folder.trim_end_matches(['\\', '/']).encode_utf16().map(|u| char::from_u32(u as u32).filter(char::is_ascii_alphanumeric).unwrap_or('-')).collect()
}
/// Whether the conversations of a folder may be there, or with `below` those of one inside it. Different folders may share a name: see `of`.
pub fn place(name: &str, folder: &str, below: bool) -> bool {
    let all = dashed(folder);
    let start = &all[..all.len().min(NAME - 1)];
    if below && name.get(..start.len()).is_some_and(|n| n.eq_ignore_ascii_case(start)) && name[start.len()..].starts_with('-') {
        return true;
    }
    match all.get(..NAME) {
        Some(start) if all.len() > NAME => name.get(..NAME).is_some_and(|n| n.eq_ignore_ascii_case(start)),
        _ => name.eq_ignore_ascii_case(&all),
    }
}
/// What is left of `path` below `folder`. Empty: it is that one.
pub fn inside<'a>(path: &'a str, folder: &str) -> Option<&'a str> {
    let folder = folder.trim_end_matches(['\\', '/']);
    let mut left = path.chars();
    for f in folder.chars() {
        let p = left.next()?;
        if p != f && !p.to_lowercase().eq(f.to_lowercase()) && !(matches!(p, '\\' | '/') && matches!(f, '\\' | '/')) {
            return None;
        }
    }
    let rest = left.as_str();
    (rest.is_empty() || rest.starts_with(['\\', '/'])).then(|| rest.trim_matches(['\\', '/']))
}

/// What the user said in a line, without what programs have added, and how many pictures were with it.
fn said(v: &Value) -> Option<(String, usize)> {
    let is = |k: &str| v[k] == true;
    let kind = v["origin"]["kind"].as_str().or(v["origin"].as_str());
    if v["type"] != "user" || is("isMeta") || is("isSidechain") || is("isCompactSummary") || kind.is_some_and(|k| k != "human") {
        return None;
    }
    let content = &v["message"]["content"];
    let blocks = content.as_array().map_or(&[][..], |a| a);
    let texts = content.as_str().into_iter().chain(blocks.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()));
    let text = texts.map(plain).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n");
    let pictures = blocks.iter().filter(|b| b["type"] == "image").count();
    (!text.is_empty() || pictures > 0).then_some((text, pictures))
}
fn between<'a>(s: &'a str, tag: &str) -> Option<&'a str> {
    let (_, rest) = s.split_once(&format!("<{tag}>"))?;
    Some(rest.split_once(&format!("</{tag}>"))?.0)
}
fn plain(s: &str) -> String {
    let mut t = s.to_string();
    const NOTE: (&str, &str) = ("<system-reminder>", "</system-reminder>");
    while let Some(from) = t.find(NOTE.0) {
        let to = t[from..].find(NOTE.1).map_or(t.len(), |n| from + n + NOTE.1.len());
        t.replace_range(from..to, "");
    }
    let t = t.trim();
    if let Some(name) = between(t, "command-name") {
        return format!("{} {}", name.trim(), between(t, "command-args").unwrap_or_default().trim()).trim().into();
    }
    // The time Smooth tells, what an editor has open, and what commands have answered.
    let added = ["(Sent at ", "<ide_", "<local-command-", "<command-", "<bash-", "<task-notification>", "[Request interrupted", "Caveat: The messages below"];
    if added.iter().any(|a| t.starts_with(a)) {
        String::new()
    } else {
        t.into()
    }
}

/// How a conversation is listed, from the beginning and the end of its file. `None` if it belongs to another folder, or nobody has said anything.
pub fn of(id: &str, folder: &str, below: bool, at: i64, head: &str, tail: &str) -> Option<Session> {
    let lines = |s: &'_ str| s.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect::<Vec<_>>();
    let (head, tail) = (lines(head), lines(tail));
    let first = |k: &str| head.iter().chain(&tail).find_map(|v| v[k].as_str());
    let led = first("cwd")?;
    if inside(led, folder).is_none_or(|rest| !rest.is_empty() && !below) {
        return None;
    }
    let last = |kind: &str, k: &str| tail.iter().rev().chain(head.iter().rev()).filter(|v| v["type"] == kind).find_map(|v| v[k].as_str()).map(String::from);
    let asked = || head.iter().find_map(said).map(|s| s.0);
    let named = [last("custom-title", "customTitle"), last("ai-title", "aiTitle"), asked(), last("last-prompt", "lastPrompt")];
    let title = named.into_iter().flatten().find_map(|t| t.lines().map(str::trim).find(|l| !l.is_empty()).map(|l| l.chars().take(200).collect()))?;
    Some(Session { id: id.into(), title, folder: led.into(), at, app: first("entrypoint") == Some("claude-desktop") })
}

/// Whether a line is worth being read as a whole. Most of a large file is not.
pub fn counts(line: &str) -> bool {
    line.contains(r#""type":"user""#) || line.contains(r#""type":"assistant""#)
}
/// The conversation itself. It goes on as a copy, so whoever else has it open is not disturbed.
pub fn read<'a>(id: &str, at: i64, lines: impl Iterator<Item = &'a str>) -> Talk {
    let mut c = Chat { busy: true, ..Chat::default() };
    for mut v in lines.filter(|l| counts(l)).filter_map(|l| serde_json::from_str::<Value>(l).ok()) {
        if v["isSidechain"] == true {
            continue;
        }
        if let Some((text, pictures)) = said(&v) {
            c.now.turns.push(Turn { by: By::User, text, with: vec!["Picture".into(); pictures], ..Turn::default() });
            continue;
        }
        if v["type"] == "assistant" {
            for text in v["message"]["content"].as_array().into_iter().flatten().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()) {
                c.take(0, Said::Break);
                c.take(0, Said::Text(text.into()));
            }
        }
        // It is written down by another name than it is told.
        let result = v["toolUseResult"].take();
        v["tool_use_result"] = result;
        for s in chat::seen(&v) {
            c.take(0, s);
        }
    }
    c.take(0, Said::End(None));
    // The copy has a list of its own.
    Talk { session: Some(id.into()), copy: true, at, tasks: vec![], ..c.now }
}

impl Chat {
    /// Those of Claude Code that are not here already, and were not taken off the list.
    pub fn unknown<'a>(&'a self, all: &'a [Session]) -> impl Iterator<Item = &'a Session> {
        let here = |id: &str| self.past.iter().map(|p| &p.talk).chain([&self.now]).any(|t| t.session.as_deref() == Some(id));
        all.iter().filter(move |s| !here(&s.id) && !self.gone.contains(&s.id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"{"type":"queue-operation","operation":"enqueue"}
{"type":"user","isMeta":true,"cwd":"C:\\Code\\notes","entrypoint":"claude-desktop","message":{"role":"user","content":"Caveat"}}
{"type":"user","cwd":"C:\\Code\\notes","origin":{"kind":"human"},"message":{"role":"user","content":[{"type":"text","text":"<system-reminder>x</system-reminder>\nSửa trang này\nnhé"},{"type":"image"},{"type":"text","text":"(Sent at 9:00)"}]}}
{"type":"assistant","message":{"role":"assistant","model":"m","usage":{"input_tokens":7,"output_tokens":3},"content":[{"type":"thinking","thinking":"hm"},{"type":"text","text":"Để mình xem."}]}}
{"type":"assistant","isSidechain":true,"message":{"content":[{"type":"text","text":"a helper"}]}}
{"type":"assistant","message":{"content":[{"type":"tool_use","id":"e","name":"Edit","input":{"file_path":"C:\\Code\\notes\\a.rs"}}]}}
{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"e","content":"ok"}]},"toolUseResult":{"filePath":"a.rs","structuredPatch":[{"oldStart":1,"oldLines":1,"newStart":1,"newLines":1,"lines":["-a","+b"]}]}}
{"type":"user","origin":{"kind":"task-notification"},"message":{"content":"<task-notification>"}}
{"type":"assistant","message":{"content":[{"type":"text","text":"Xong."}]}}
{"type":"user","message":{"content":"<command-name>/compact</command-name>\n<command-args>short</command-args>"}}
{"type":"ai-title","aiTitle":"Trang cài đặt"}
{"type":"assis"#;

    #[test]
    fn knows_the_folder_by_its_name() {
        let place = |n: &str, f: &str| super::place(n, f, false);
        assert!(place("C--Code-my-notes", r"C:\Code\my notes") && place("c--code-my-notes", r"C:\Code\my.notes\") && !place("C--Code", r"C:\Code\a") && place("C---nh", r"C:\ảnh"));
        assert!(!place("C--Code-a", r"C:\Code") && super::place("C--Code-a", r"C:\Code", true) && !super::place("C--Codes", r"C:\Code", true));
        assert_eq!([r"c:/code/A\b", r"C:\Code\", r"C:\Codes", r"C:\"].map(|p| inside(p, r"C:\Code")), [Some(r"A\b"), Some(""), None, None]);
        let long = format!(r"C:\{}", "a".repeat(300));
        assert!(place(&format!("C--{}-x1y2", "a".repeat(197)), &long) && !place("C--a", &long));
    }
    #[test]
    fn is_listed_by_its_title_or_what_was_asked_first() {
        let list = |folder: &str, s: &str| of("i", folder, false, 5, s, s);
        let one = list("c:/code/notes/", FILE).unwrap();
        assert_eq!((one.title.as_str(), one.app, one.at), ("Trang cài đặt", true, 5));
        assert_eq!(list(r"C:\Code\notes", &FILE.replace("ai-title", "x")).unwrap().title, "Sửa trang này");
        assert!(list(r"C:\Code-notes", FILE).is_none(), "another folder with the same name");
        assert_eq!(of("i", r"C:\Code", true, 5, FILE, "").unwrap().folder, r"C:\Code\notes");
        assert!(list(r"C:\Code", FILE).is_none());
        assert!(list(r"C:\a", "").is_none() && list(r"C:\a", r#"{"type":"user","isMeta":true,"cwd":"C:\\a","message":{"content":"x"}}"#).is_none());
    }
    #[test]
    fn is_read_as_it_was_seen() {
        let t = read("i", 5, FILE.lines());
        let all: Vec<_> = t.turns.iter().map(|t| (t.by, t.text.as_str())).collect();
        assert_eq!(all, [(By::User, "Sửa trang này\nnhé"), (By::Claude, "Để mình xem."), (By::Step, "Edit a.rs"), (By::Claude, "Xong."), (By::User, "/compact short")]);
        assert!(t.turns[0].with == ["Picture"] && t.turns[2].change.is_some());
        assert!(t.copy && t.session.as_deref() == Some("i") && t.tokens == 10);
    }
    #[test]
    fn goes_on_as_a_copy() {
        let mut c = Chat::default();
        c.ask("Before");
        c.take(c.run, Said::Session("own".into()));
        assert!(!c.enter(Talk::default()), "not while it works");
        c.take(c.run, Said::End(None));
        let all = ["own", "i"].map(|id| Session { id: id.into(), title: "t".into(), folder: String::new(), at: 0, app: false });
        assert_eq!(c.unknown(&all).map(|s| s.id.as_str()).collect::<Vec<_>>(), ["i"]);
        assert!(c.enter(read("i", 5, FILE.lines())) && c.past.len() == 1);
        // Looked at only: nothing of it has to be kept.
        let own = c.past[0].id;
        assert!(c.back(own) && c.past.is_empty());
        assert!(c.enter(read("i", 5, FILE.lines())));
        c.ask("On");
        c.take(c.run, Said::Session("new".into()));
        c.take(c.run, Said::End(None));
        assert!(!c.now.copy);
        c.clear();
        assert_eq!(c.past.len(), 2);
        c.forget(c.past[0].id);
        assert!(c.unknown(&all).all(|s| s.id == "i"), "what was deleted does not come back by another way");
    }
}
