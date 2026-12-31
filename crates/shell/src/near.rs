//! What is near a conversation: the files in its folder, and what the words in its field may become. Folders are read on a thread of
//! their own, and only when somebody asks.
use crate::acts::launch;
use crate::app::App;
use crate::jobs::Msg;
use crate::state::*;
use crate::views::topic;
use smooth_core::chat::{By, Command};
use smooth_core::config::Tools;
use smooth_core::edit::TextBox;
use smooth_core::prose;
use smooth_platform::util;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// So many files are known by name, so long is looked for them, and so long is that good.
const MOST: usize = 20_000;
const PATIENCE: Duration = Duration::from_secs(2);
const GOOD: Duration = Duration::from_secs(30);
/// So many suggestions can be gone through.
const HINTS: usize = 40;
/// Full of files nobody has written, or secret.
const LEFT_OUT: [&str; 13] = [".git", ".hg", ".svn", "node_modules", "target", "dist", "__pycache__", ".venv", "venv", ".next", ".gradle", ".cache", "appdata"];
/// Nothing runs when Windows opens one of these. All others are only shown where they are: a script would be started.
const HARMLESS: [&str; 57] = [
    "txt", "md", "markdown", "log", "csv", "tsv", "json", "jsonc", "toml", "yaml", "yml", "xml", "ini", "cfg", "conf", "lock", "rs", "c", "h", "cc", "cpp", "hpp", "cs", "go", "java", "kt", "swift",
    "css", "scss", "less", "ts", "tsx", "jsx", "vue", "sql", "proto", "graphql", "tex", "srt", "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "pdf", "docx", "xlsx", "pptx", "mp3", "wav", "flac",
    "ogg", "mp4", "mkv", "mov",
];

pub enum News {
    /// Where the files of that folder are that an answer has named, if they are there.
    Known(String, Vec<(String, Option<String>)>),
    /// All files of that folder.
    Tree(String, Vec<String>),
}
struct Tree {
    /// From the folder on, with slashes, and the same in small letters.
    all: Vec<(String, String)>,
    since: Instant,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Hint {
    pub name: String,
    pub about: String,
    /// What it puts in the place of what was typed.
    into: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Hints {
    pub list: Vec<Hint>,
    /// The one that Enter takes.
    pub at: usize,
    /// The word that is meant, in characters, and the whole text it is in.
    word: (usize, usize),
    of: String,
}
#[derive(Default)]
pub struct Near {
    folder: String,
    files: HashMap<String, Option<String>>,
    tree: Option<Tree>,
    looking: bool,
    hints: Option<Hints>,
    /// The user does not want any for the word that begins there.
    shut: Option<usize>,
}
impl Near {
    /// Where a file is that an answer has named.
    pub fn file(&self, name: &str) -> Option<&str> {
        self.files.get(name)?.as_deref()
    }
    #[cfg(test)]
    pub fn knowing(all: &[(&str, &str)]) -> Near {
        Near { files: all.iter().map(|a| (a.0.into(), Some(a.1.into()))).collect(), ..Default::default() }
    }
    /// What the pictures of the interface show.
    pub fn staged(files: &[&str], tree: &[&str]) -> Near {
        let tree = Tree { all: tree.iter().map(|f| (f.to_string(), f.to_lowercase())).collect(), since: Instant::now() };
        Near { files: files.iter().map(|f| (f.to_string(), Some(format!(r"C:\Code\notes\{f}")))).collect(), tree: Some(tree), ..Default::default() }
    }
}
impl State {
    /// What is suggested for what stands in the field now.
    pub fn hints(&self) -> Option<&Hints> {
        let h = self.near.hints.as_ref()?;
        (self.field == Some(Field::Chat) && self.chat.asks.is_empty() && self.draft(Field::Chat) == h.of && !h.list.is_empty()).then_some(h)
    }
    /// Look for suggestions anew. `true` if the files of the folder are needed for that.
    pub fn suggest(&mut self) -> bool {
        let empty = TextBox::default();
        let t = self.drafts.get(&Field::Chat).unwrap_or(&empty);
        let of = t.text.clone();
        let Some((from, to, sign, word)) = word(&of, t.caret) else {
            (self.near.hints, self.near.shut) = (None, None);
            return false;
        };
        if self.near.shut == Some(from) {
            self.near.hints = None;
            return false;
        }
        self.near.shut = None;
        let list = match sign {
            '/' => commands(&self.chat.commands, &word),
            _ => self.near.tree.as_ref().map_or(vec![], |t| files(&t.all, &word)),
        };
        // What is there already needs no help.
        let done = list.len() == 1 && of.chars().skip(from).take(to - from).collect::<String>() == list[0].into.trim_end();
        let was = self.near.hints.take().filter(|h| h.of == of).map_or(0, |h| h.at);
        self.near.hints = (!list.is_empty() && !done).then(|| Hints { at: was.min(list.len() - 1), list, word: (from, to), of });
        sign == '@'
    }
}

/// The word before the caret that begins with a sign: from where to where it goes, that sign, and the rest. A command is all that is there.
fn word(text: &str, caret: usize) -> Option<(usize, usize, char, String)> {
    let all: Vec<char> = text.chars().collect();
    let caret = caret.min(all.len());
    let from = all[..caret].iter().rposition(|c| c.is_whitespace()).map_or(0, |i| i + 1);
    let (from, sign) = match all.get(from)? {
        '/' if from == 0 => (0, '/'),
        '@' => (from, '@'),
        '(' if all.get(from + 1) == Some(&'@') => (from + 1, '@'),
        _ => return None,
    };
    if from >= caret {
        return None;
    }
    let to = all[caret..].iter().position(|c| c.is_whitespace()).map_or(all.len(), |i| caret + i);
    Some((from, to, sign, all[from + 1..caret].iter().collect::<String>().to_lowercase()))
}
/// Those that begin with it, then those of which another part does, then those that tell about it.
fn commands(all: &[Command], word: &str) -> Vec<Hint> {
    let rank = |c: &Command| {
        let name = c.name.to_lowercase();
        match name.find(word) {
            Some(0) => Some(0),
            Some(i) if name[..i].ends_with(['-', ':', '_']) => Some(1),
            _ => (word.chars().count() > 2 && c.about.to_lowercase().contains(word)).then_some(2),
        }
    };
    let mut found: Vec<_> = all.iter().filter_map(|c| Some((rank(c)?, c))).collect();
    found.sort_by_key(|f| f.0);
    let hint = |c: &Command| {
        let about = [c.wants.as_str(), &c.about].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
        Hint { name: format!("/{}", c.name), about, into: format!("/{} ", c.name) }
    };
    found.into_iter().take(HINTS).map(|f| hint(f.1)).collect()
}
/// The nearest ones first. What is typed may be a part of the path.
fn files(all: &[(String, String)], word: &str) -> Vec<Hint> {
    let word = word.trim_start_matches('"').replace('\\', "/");
    let rank = |low: &str| {
        let name = low.rsplit('/').next().unwrap_or(low);
        match name.find(&word) {
            Some(0) => Some(0),
            Some(_) => Some(1),
            None => low.contains(&word).then_some(2),
        }
    };
    let mut found: Vec<_> = all.iter().filter_map(|(f, low)| Some((rank(low)?, low.matches('/').count(), low.len(), low, f))).collect();
    let key = |f: &(i32, usize, usize, &String, &String)| (f.0, f.1, f.2);
    if found.len() > HINTS {
        found.select_nth_unstable_by(HINTS, |a, b| key(a).cmp(&key(b)).then(a.3.cmp(b.3)));
        found.truncate(HINTS);
    }
    found.sort_by(|a, b| key(a).cmp(&key(b)).then(a.3.cmp(b.3)));
    let hint = |f: &str| {
        let (dir, name) = f.rsplit_once('/').unwrap_or(("", f));
        let into = if f.contains(char::is_whitespace) { format!("@\"{f}\" ") } else { format!("@{f} ") };
        Hint { name: name.into(), about: dir.into(), into }
    };
    found.into_iter().map(|f| hint(f.4)).collect()
}

/// The folder a conversation is about.
pub fn folder(folder: &str) -> PathBuf {
    let home = || std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_else(util::data_dir);
    if folder.is_empty() {
        home()
    } else {
        folder.into()
    }
}
/// All files below it, the nearest first, as long as there is time.
fn tree(dir: &Path) -> Vec<String> {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN_OR_SYSTEM_OR_LINK: u32 = 0x2 | 0x4 | 0x400;
    let (end, mut all, mut next) = (Instant::now() + PATIENCE, vec![], VecDeque::from([(dir.to_path_buf(), String::new())]));
    while let Some((dir, path)) = next.pop_front() {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if all.len() >= MOST || Instant::now() > end {
                return all;
            }
            let (Ok(m), Ok(name)) = (e.metadata(), e.file_name().into_string()) else { continue };
            // What a link leads to may be anywhere.
            if m.file_attributes() & HIDDEN_OR_SYSTEM_OR_LINK != 0 {
                continue;
            }
            if m.is_file() {
                all.push(format!("{path}{name}"));
            } else if m.is_dir() && next.len() < MOST && !LEFT_OUT.contains(&name.to_lowercase().as_str()) {
                next.push_back((e.path(), format!("{path}{name}/")));
            }
        }
    }
    all
}
/// The file of that name, if it is one and in the folder, wherever links may lead.
fn inside(dir: &Path, name: &str) -> Option<PathBuf> {
    let name = prose::file_name(name)?;
    let path = Path::new(name);
    let low = |p: &Path| p.to_string_lossy().to_lowercase().replace('/', "\\");
    let within = |p: &str, dir: &str| p.strip_prefix(dir.trim_end_matches('\\')).is_some_and(|r| r.starts_with('\\'));
    // Not even looked at if it is somewhere else.
    if path.is_absolute() && !within(&low(path), &low(dir)) {
        return None;
    }
    let real = dir.join(path).canonicalize().ok()?;
    (real.is_file() && within(&low(&real), &low(&dir.canonicalize().ok()?))).then_some(real)
}
/// As people and other programs write it.
fn plain(p: &Path) -> String {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\UNC\") {
        Some(far) => format!(r"\\{far}"),
        None => s.strip_prefix(r"\\?\").unwrap_or(&s).into(),
    }
}
/// Where the files are that somebody has named. One without its folder is looked for if `deep`, and is meant only if there is no other one like it.
fn find(dir: &Path, names: Vec<String>, deep: bool) -> Vec<(String, Option<String>)> {
    let mut all: Option<Vec<String>> = None;
    let mut one = |n: &str| {
        if let Some(p) = inside(dir, n) {
            return Some(plain(&p));
        }
        if !deep || Path::new(n).is_absolute() {
            return None;
        }
        let end = format!("/{}", n.to_lowercase().replace('\\', "/").trim_start_matches("./"));
        let mut like = all.get_or_insert_with(|| tree(dir)).iter().filter(|f| f.to_lowercase().ends_with(&end));
        let f = like.next().filter(|_| like.next().is_none())?;
        inside(dir, f).map(|p| plain(&p))
    };
    names.into_iter().map(|n| (one(&n), n)).map(|(p, n)| (n, p)).collect()
}
/// Look at a file an answer has named. The answer may be anybody's work, so nothing is ever started by that.
pub fn open(tools: &Tools, dir: &Path, name: &str) {
    let Some(real) = inside(dir, name) else { return };
    let path = plain(&real);
    if harmless(&real) {
        launch(tools, &path);
    } else {
        util::reveal(&path);
    }
}
fn harmless(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| HARMLESS.contains(&e.to_lowercase().as_str()))
}

impl App {
    /// See which of the files are there that the answers name.
    pub fn near_files(&mut self) {
        let chat = &self.st.chat;
        let near = &mut self.st.near;
        if near.folder != chat.folder {
            *near = Near { folder: chat.folder.clone(), ..Default::default() };
        }
        // What was not there may be there now.
        near.files.retain(|_, p| p.is_some());
        let answers = chat.now.turns.iter().rev().filter(|t| t.by == By::Claude).take(40);
        let names: HashSet<String> = answers.flat_map(|t| prose::files(&t.text)).filter(|n| !near.files.contains_key(n)).take(200).collect();
        if names.is_empty() {
            return;
        }
        let (link, of) = (self.link.clone(), chat.folder.clone());
        util::thread("near", move || {
            // Nobody wants the whole folder of the user to be searched.
            let found = find(&folder(&of), names.into_iter().collect(), !of.is_empty());
            link.send(Msg::Near(News::Known(of, found)));
        });
    }
    pub fn near_heard(&mut self, n: News) {
        let near = &mut self.st.near;
        match n {
            News::Known(of, found) if of == self.st.chat.folder => {
                near.files.extend(found);
                self.dirty |= topic::VIEW;
            }
            News::Tree(of, all) => {
                near.looking = false;
                if of == self.st.chat.folder {
                    let all = all.into_iter().map(|f| (f.to_lowercase(), f)).map(|(low, f)| (f, low)).collect();
                    (near.tree, near.folder) = (Some(Tree { all, since: Instant::now() }), of);
                    self.st.suggest();
                    self.dirty |= topic::EDIT;
                } else {
                    // Another one was chosen in the meantime.
                    self.look_for_hints();
                }
            }
            _ => {}
        }
    }
    /// The words in the field are different now.
    pub fn look_for_hints(&mut self) {
        if self.st.near.folder != self.st.chat.folder {
            self.st.near = Near { folder: self.st.chat.folder.clone(), looking: self.st.near.looking, ..Default::default() };
        }
        let files = self.st.suggest();
        self.dirty |= topic::EDIT;
        let near = &mut self.st.near;
        if files && !near.looking && near.tree.as_ref().is_none_or(|t| t.since.elapsed() > GOOD) {
            near.looking = true;
            let (link, of) = (self.link.clone(), self.st.chat.folder.clone());
            util::thread("near", move || {
                let all = tree(&folder(&of));
                link.send(Msg::Near(News::Tree(of, all)));
            });
        }
    }
    /// A key for the suggestions, while there are any.
    pub fn hint_key(&mut self, k: VIRTUAL_KEY) -> bool {
        if self.panel() != Some(&What::Chat) || self.keyboard_on_a_button() {
            return false;
        }
        let Some((n, at)) = self.st.hints().map(|h| (h.list.len(), h.at)) else { return false };
        let to = match k {
            VK_UP => (at + n - 1) % n,
            VK_DOWN => (at + 1) % n,
            VK_RETURN | VK_TAB => {
                self.take_hint(at);
                return true;
            }
            VK_ESCAPE => {
                let near = &mut self.st.near;
                near.shut = near.hints.take().map(|h| h.word.0);
                self.dirty |= topic::EDIT;
                return true;
            }
            _ => return false,
        };
        if let Some(h) = &mut self.st.near.hints {
            h.at = to;
        }
        self.dirty |= topic::EDIT;
        true
    }
    /// Put it in the place of what was typed.
    pub fn take_hint(&mut self, n: usize) {
        let Some(h) = self.st.hints() else { return };
        let Some(one) = h.list.get(n) else { return };
        let (text, caret) = fill(&h.of, h.word, &one.into);
        let mut t = TextBox::new(&text);
        t.place(caret, false);
        self.st.drafts.insert(Field::Chat, t);
        self.set_field(Some(Field::Chat));
        self.look_for_hints();
    }
}
/// The text with that word replaced, and where the caret goes.
fn fill(of: &str, (from, to): (usize, usize), into: &str) -> (String, usize) {
    let end: String = of.chars().skip(to).collect();
    // There may be a space behind it already.
    let into = if end.starts_with(char::is_whitespace) { into.trim_end() } else { into };
    let text = of.chars().take(from).chain(into.chars()).collect::<String>() + &end;
    (text, from + into.chars().count() + (into.trim_end() == into) as usize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::state;

    fn typed(st: &mut State, text: &str) -> Vec<String> {
        st.drafts.insert(Field::Chat, TextBox::new(text));
        st.field = Some(Field::Chat);
        st.suggest();
        st.hints().map_or(vec![], |h| h.list.iter().map(|h| h.name.clone()).collect())
    }
    #[test]
    fn suggests_commands_and_files() {
        let mut st = state();
        let c = |n: &str, about: &str| Command { name: n.into(), about: about.into(), wants: String::new() };
        st.chat.commands = vec![c("security-review", "Look for holes"), c("review", "Review a pull request"), c("compact", "Free up room")];
        st.near = Near::staged(&[], &["src/main.rs", "Ghi chú.md", "src/views/chat.rs", "docs/main.md"]);
        assert_eq!(typed(&mut st, "/"), ["/security-review", "/review", "/compact"]);
        assert_eq!(typed(&mut st, "/rev"), ["/review", "/security-review"]);
        assert_eq!(typed(&mut st, "/room"), ["/compact"]);
        for no in ["", "a /rev", "/review now", "/compact", "a@main", "@", "x"] {
            assert_eq!(typed(&mut st, no).len(), if no == "@" { 4 } else { 0 }, "{no}");
        }
        assert_eq!(typed(&mut st, "sửa @main"), ["main.rs", "main.md"]);
        assert_eq!(typed(&mut st, "sửa @GHI"), ["Ghi chú.md"]);
        assert_eq!(typed(&mut st, r"(@src\v"), ["chat.rs"]);
        // Another text than the one they are for, or something else to answer, and they are gone.
        assert!(!typed(&mut st, "/rev").is_empty());
        st.drafts.insert(Field::Chat, TextBox::new("/revi"));
        assert!(st.hints().is_none());
    }
    #[test]
    fn puts_it_where_the_word_was() {
        let text = "sửa @ma giúp mình";
        let w = word(text, 7).unwrap();
        assert_eq!(w, (4, 7, '@', "ma".into()));
        assert_eq!(fill(text, (w.0, w.1), "@src/main.rs "), ("sửa @src/main.rs giúp mình".into(), 17));
        assert_eq!(fill("/rev", (0, 4), "/review "), ("/review ".into(), 8));
        assert_eq!(files(&[("Ghi chú.md".into(), "ghi chú.md".into())], "")[0].into, "@\"Ghi chú.md\" ");
        assert_eq!(word("sửa @ma", 4), None, "the caret is in front of it");
    }
    #[test]
    fn finds_only_what_is_in_the_folder() {
        let top = std::env::temp_dir().join(format!("smooth-near-{}", std::process::id()));
        let dir = top.join("dự án");
        for d in ["src/deep", "node_modules/x", "a", "b"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        for f in ["Ghi chú.md", "src/deep/main.rs", "node_modules/x/no.js", "a/same.txt", "b/same.txt", "run.ps1"] {
            std::fs::write(dir.join(f), "x").unwrap();
        }
        std::fs::write(top.join("secret.txt"), "x").unwrap();
        let mut all = tree(&dir);
        all.sort();
        assert_eq!(all, ["Ghi chú.md", "a/same.txt", "b/same.txt", "run.ps1", "src/deep/main.rs"]);
        let whole = dir.join("a").join("same.txt").to_string_lossy().into_owned();
        let out = top.join("secret.txt").to_string_lossy().into_owned();
        let names = ["ghi chú.md", "main.rs", "deep/main.rs", "same.txt", "no.js", "../secret.txt", &out, "src", &whole].map(String::from);
        let found: Vec<_> = find(&dir, names.to_vec(), true).into_iter().map(|f| f.1.is_some()).collect();
        assert_eq!(found, [true, true, true, false, false, false, false, false, true]);
        assert!(find(&dir, vec!["main.rs".into()], false)[0].1.is_none());
        let p = inside(&dir, "Ghi chú.md").unwrap();
        assert!(!plain(&p).starts_with(r"\\") && Path::new(&plain(&p)).is_file());
        assert_eq!(plain(Path::new(r"\\?\UNC\pc\share\a.txt")), r"\\pc\share\a.txt");
        for (f, ok) in
            [("a.md", true), ("A.PNG", true), ("run.ps1", false), ("a.txt.exe", false), ("a.lnk", false), ("a.js", false), ("a.html", false), ("a.py", false), ("make", false), ("a.url", false)]
        {
            assert_eq!(harmless(Path::new(f)), ok, "{f}");
        }
        std::fs::remove_dir_all(&top).unwrap();
    }
}
