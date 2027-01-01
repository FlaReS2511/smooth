//! Asks Claude Code and Codex how much of their limits is used. What they write down by themselves only changes while they are used in a
//! terminal. They sign in by themselves; Smooth sees percentages and times.
use smooth_core::chat::{self, Said};
use smooth_core::usage::{self, Plan, Report};
use smooth_platform::ask::{converse, talk, Next};
use smooth_platform::util;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// They take one or two seconds.
const PATIENCE: Duration = Duration::from_secs(30);
/// Seconds between two questions, and the age at which numbers are worth a new one, while somebody looks at all of them.
const AGAIN: i64 = 600;
/// The same while they are only on the bar.
const WATCH: i64 = 1800;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Claude,
    Codex,
}
/// How the last question went.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Outcome {
    #[default]
    None,
    Limits,
    /// It is not on this computer, or only one that is too old.
    Missing,
    Old,
    /// It did not start, or did not answer in time.
    Silent,
    /// An answer without limits in it.
    Nothing,
    /// The question counted towards the limits.
    Spent,
}
/// Who would see new numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Audience {
    Nobody,
    /// They are on the bar, among other things.
    Bar,
    /// Somebody has opened them.
    Panel,
}

struct Memory {
    /// When it was last asked, however that went.
    at: Option<i64>,
    outcome: Outcome,
    plan: Option<Plan>,
}
static MEMORY: [Mutex<Memory>; 2] = [const { Mutex::new(Memory::NEW) }; 2];

impl Memory {
    const NEW: Memory = Memory { at: None, outcome: Outcome::None, plan: None };
    /// Whether to ask now. `seen`: how old the newest numbers are, whoever they come from.
    fn due(&self, now: i64, seen: Option<i64>, by: Audience) -> bool {
        let within = |time: i64| [self.at, seen].into_iter().flatten().any(|t| (0..time).contains(&(now - t)));
        self.outcome != Outcome::Spent
            && match by {
                Audience::Nobody => false,
                Audience::Bar => !within(WATCH),
                Audience::Panel => !within(AGAIN),
            }
    }
    fn heard(&mut self, answer: Result<Report, Outcome>) {
        self.outcome = match answer {
            Ok(Report::Limits(p)) => {
                self.plan = Some(p);
                Outcome::Limits
            }
            Ok(Report::Nothing) => Outcome::Nothing,
            Ok(Report::Spent) => Outcome::Spent,
            Err(o) => o,
        };
    }
}

/// What is known from asking so far.
pub fn known(who: Who) -> (Option<Plan>, Outcome) {
    let m = MEMORY[who as usize].lock().unwrap();
    (m.plan.clone(), m.outcome)
}
/// It was switched off, or somebody else has signed in: the next question is the first again. Unless questions cost something.
pub fn forget(who: Who) {
    let mut m = MEMORY[who as usize].lock().unwrap();
    if m.outcome != Outcome::Spent {
        *m = Memory::NEW;
    }
}
/// Ask if it is time to, which takes a moment. `true` if there is something new to tell.
pub fn ask(who: Who, seen: Option<i64>, by: Audience) -> bool {
    {
        let mut m = MEMORY[who as usize].lock().unwrap();
        let now = util::now();
        if !m.due(now, seen, by) {
            return false;
        }
        // Nobody else asks while this one waits for the answer.
        m.at = Some(now);
    }
    let answer = match who {
        Who::Claude => find_claude().and_then(|exe| claude(&exe, &util::data_dir(), PATIENCE)),
        Who::Codex => find_codex().ok_or(Outcome::Missing).and_then(|exe| codex(&exe, &util::data_dir(), PATIENCE)),
    };
    MEMORY[who as usize].lock().unwrap().heard(answer);
    true
}

/// Claude Code answers `/usage` by itself, and that costs nothing. Anything else in its place would be a question to the model, so these go to
/// the program as they are, never through a shell. Versions without `--safe-mode` refuse to start with it, before they send anything; it also
/// keeps out hooks, plugins and servers of the user, which have no business here. Without the settings of the user it is the sign-in with the plan
/// that answers, and not some other server those may name, which knows nothing of the plan.
const QUESTION: [&str; 11] = ["-p", "/usage", "--output-format", "stream-json", "--verbose", "--safe-mode", "--no-session-persistence", "--tools", "", "--setting-sources", ""];
/// The first version with `--safe-mode`.
const OLDEST: Version = [2, 1, 169];
type Version = [u32; 3];

fn claude(exe: &Path, dir: &Path, time: Duration) -> Result<Report, Outcome> {
    let mut all = String::new();
    let done = talk(exe, &QUESTION, dir, time, None, |line| {
        all += line;
        all.push('\n');
        Next::Listen
    });
    match (usage::claude_report(&all, util::now()), done) {
        (Report::Nothing, Err(_) | Ok(false)) => Err(Outcome::Silent),
        (r, _) => Ok(r),
    }
}
/// Codex brings a server for programs like editors, which talks through its input and output, one JSON object per line.
fn codex(exe: &Path, dir: &Path, time: Duration) -> Result<Report, Outcome> {
    let hello = format!(r#"{{"id":1,"method":"initialize","params":{{"clientInfo":{{"name":"smooth","title":"Smooth","version":"{}"}},"capabilities":null}}}}"#, env!("CARGO_PKG_VERSION"));
    let mut answer = None;
    let done = talk(exe, &["app-server"], dir, time, Some(&hello), |line| {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { return Next::Listen };
        // It tells news in between, which have no number.
        match v.get("id").and_then(|i| i.as_i64()) {
            Some(1) if v.get("result").is_some() => Next::Say("{\"method\":\"initialized\"}\n{\"id\":2,\"method\":\"account/rateLimits/read\"}".into()),
            Some(1 | 2) => {
                answer = Some(usage::codex_report(&v["result"], util::now()));
                Next::End
            }
            _ => Next::Listen,
        }
    });
    done.ok().and(answer).ok_or(Outcome::Silent)
}

/// Even the longest work has an end, and somebody may take hours to say yes.
const CHAT: Duration = Duration::from_secs(24 * 3600);
/// The words of an answer come in lumps. They are shown a few at a time, this far apart.
const BEAT: Duration = Duration::from_millis(33);
const HOW: &str = "The user talks to you through a small chat panel on the desktop. It shows simple Markdown: bold, italics, headings, lists, links and inline code, but no pictures, and tables only as plain lines, so do without them. \
    Keep answers short unless asked for more. Write the names of files in inline code, with their path from the folder you work in: the panel opens them on a click. \
    Put code in a fenced block with its language. When there is a command for the user to run, give each one a fenced block of its own tagged powershell, \
    on a single line and complete, without a prompt sign: the panel shows a button there that runs it in Windows PowerShell 5.1, in the folder you work in. For work in three steps or more keep a task list with TaskCreate and TaskUpdate, one task in progress at a time: the panel shows it.";

/// Told with every question. A conversation that began somewhere else goes on in its old ways otherwise, and sends the user to another window.
const HERE: &str = ". This is the chat panel of Smooth. Whenever the user should run a command, put it in a fenced powershell block of its own, on one line: \
    the panel has a button on it that runs it right here, in a terminal below. Do not tell them to open PowerShell or to paste it";

/// What to ask, and how.
pub struct Job {
    pub text: String,
    /// What goes along with it.
    pub with: Vec<smooth_core::letter::Extra>,
    pub session: Option<String>,
    /// Leave that one as it is, and go on with a copy.
    pub copy: bool,
    pub folder: String,
    pub model: String,
    pub effort: String,
    pub mode: String,
}
impl Job {
    /// The settings of the user are left out, as they may lead to another server, and so are those of a project if its folder is that of the user:
    /// they are in the same file.
    fn sources(&self, home: &str) -> &'static str {
        let same = |a: &str, b: &str| a.trim_end_matches('\\').eq_ignore_ascii_case(b.trim_end_matches('\\'));
        if self.folder.is_empty() || same(&self.folder, home) {
            ""
        } else {
            "project,local"
        }
    }
    fn args(&self, home: &str) -> Vec<&str> {
        let sources = self.sources(home);
        let mut args = vec!["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--include-partial-messages"];
        args.extend(["--permission-prompt-tool", "stdio", "--setting-sources", sources, "--append-system-prompt", HOW]);
        // With newer models Claude Code leaves these out unless they are named. They only write the list the panel shows.
        args.extend(["--allowedTools", "TaskCreate,TaskUpdate"]);
        args.extend(["--permission-mode", if self.mode.is_empty() { "default" } else { &self.mode }]);
        for (name, value) in [("--model", self.model.as_str()), ("--effort", &self.effort), ("--resume", self.session.as_deref().unwrap_or_default())] {
            if !value.is_empty() {
                args.extend([name, value]);
            }
        }
        if self.copy && self.session.is_some() {
            args.push("--fork-session");
        }
        args
    }
}

/// Which models the plan has. Nothing is asked of any of them.
pub fn models(hear: impl FnOnce(Vec<chat::Model>, Vec<chat::Command>)) {
    let Ok(exe) = find_claude() else { return };
    let args = ["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--safe-mode", "--no-session-persistence", "--tools", "", "--setting-sources", ""];
    let (mut found, mut commands) = (vec![], vec![]);
    let _ = talk(&exe, &args, &util::data_dir(), PATIENCE, Some(chat::HELLO), |line| {
        for s in chat::hear(line) {
            match s {
                Said::Models(m) => found = m,
                Said::Commands(c) => commands = c,
                _ => {}
            }
        }
        if found.is_empty() {
            Next::Listen
        } else {
            Next::End
        }
    });
    if !found.is_empty() {
        hear(found, commands);
    }
}
fn now_text(t: i64) -> String {
    let d = smooth_core::date::Date::of(t);
    let m = t.rem_euclid(86_400) / 60;
    format!("{:02}:{:02} on {}-{:02}-{:02}", m / 60, m % 60, d.y, d.m, d.d)
}
/// How much of the waiting text comes next: whole words, and more of them the more there are. Nothing while the only word may go on.
fn next_words(text: &str, last: bool) -> usize {
    // So little at a time that nothing flashes, and all that waits in about a second. Only a very long wait makes it hurry.
    let most = if text.len() > 4000 { 64 } else { 16 };
    let goal = (text.len() / if last { 18 } else { 36 }).min(most);
    let mut end = 0;
    let mut all = text.char_indices().peekable();
    while let Some((i, c)) = all.next() {
        if c.is_whitespace() && all.peek().is_none_or(|n| !n.1.is_whitespace()) {
            end = i + c.len_utf8();
            if end > goal {
                return end;
            }
        }
    }
    match end {
        _ if last => text.len(),
        // Not every language has spaces.
        0 if text.len() > 90 => text.char_indices().map(|c| c.0).find(|i| *i > goal).unwrap_or(0),
        end => end,
    }
}
/// Pass on what is said, with the words in an even flow. Everything keeps its order, and without words it waits for nothing.
pub fn pace(said: Receiver<Said>, mut show: impl FnMut(Said)) {
    let (mut text, mut next, mut open, mut due) = (String::new(), None, true, Instant::now());
    loop {
        let left = due.saturating_duration_since(Instant::now());
        if open && next.is_none() {
            let got = if next_words(&text, false) == 0 { said.recv().map_err(|_| RecvTimeoutError::Disconnected) } else { said.recv_timeout(left) };
            match got {
                Ok(Said::Text(t)) => {
                    text += &t;
                    continue;
                }
                Ok(s) => next = Some(s),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => open = false,
            }
        } else {
            std::thread::sleep(left);
        }
        let last = next.is_some() || !open;
        let n = next_words(&text, last);
        if n > 0 {
            show(Said::Text(text.drain(..n).collect()));
            due = Instant::now() + BEAT;
        }
        if last && text.is_empty() {
            match next.take() {
                Some(s) => show(s),
                None => return,
            }
        }
    }
}
/// One question and its answer, with everything Claude Code does for it. What the user says in between comes through `more`; without anybody there
/// it is stopped. The last thing said is always an end.
pub fn chat(job: &Job, more: &Receiver<String>, mut hear: impl FnMut(Said)) {
    let exe = match find_claude() {
        Ok(exe) => exe,
        Err(Outcome::Old) => return hear(Said::End(Some("This Claude Code is too old. Update it first.".into()))),
        Err(_) => return hear(Said::End(Some("Claude Code is not on this PC.".into()))),
    };
    let home = var("USERPROFILE").unwrap_or_else(util::data_dir);
    let dir = if job.folder.is_empty() { home.clone() } else { PathBuf::from(&job.folder) };
    if !dir.is_dir() {
        return hear(Said::End(Some("This folder is not there any more. Choose another one.".into())));
    }
    let home = home.to_string_lossy();
    let mut end = None;
    let done = converse(&exe, &job.args(&home), &dir, CHAT, &format!("{}\n{}", chat::HELLO, chat::question(&job.text, &job.with, &(now_text(util::local_now()) + HERE))), more, |line| {
        for said in chat::hear(line) {
            match said {
                Said::End(e) => {
                    end = Some(e);
                    return Next::Bye;
                }
                s => hear(s),
            }
        }
        Next::Listen
    });
    hear(Said::End(match (end, done) {
        (Some(e), _) => e,
        (None, Err(e)) => Some(format!("Claude Code did not start: {e}")),
        (None, Ok(true)) => Some("No answer came. A new chat may help.".into()),
        // Whoever has stopped it knows.
        (None, Ok(false)) => (!matches!(more.try_recv(), Err(TryRecvError::Disconnected))).then(|| "No answer came. A new chat may help.".into()),
    }));
}

/// The newest Claude Code on this computer.
fn find_claude() -> Result<PathBuf, Outcome> {
    newest(claude_places(), |p| {
        let says = |what| smooth_platform::wins::says(&p.to_string_lossy(), what);
        // The Claude app is called `claude.exe` too, and would open a window.
        says("ProductName").filter(|n| n == "Claude Code").and_then(|_| version(&says("ProductVersion")?))
    })
}
fn newest(all: Vec<PathBuf>, about: impl Fn(&Path) -> Option<Version>) -> Result<PathBuf, Outcome> {
    let (v, p) = all.into_iter().filter_map(|p| Some((about(&p)?, p))).max_by_key(|x| x.0).ok_or(Outcome::Missing)?;
    if v >= OLDEST {
        Ok(p)
    } else {
        Err(Outcome::Old)
    }
}
fn version(s: &str) -> Option<Version> {
    let mut n = s.split('.').map(|n| n.trim().parse().ok());
    Some([n.next()??, n.next()??, n.next()??])
}

fn var(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute())
}
fn list(dir: PathBuf) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path())
}
fn named(p: &Path, start: &str) -> bool {
    p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(start))
}
/// Where programs for the terminal are, those of npm too.
fn commands() -> Vec<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&path).filter(|d| d.is_absolute()).collect();
    dirs.extend(var("USERPROFILE").map(|h| h.join(r".local\bin")));
    dirs.extend(var("APPDATA").map(|d| d.join("npm")));
    dirs
}
/// The folders of an extension for VS Code, and for whatever is made from that.
fn extensions(start: &str) -> Vec<PathBuf> {
    let editors = var("USERPROFILE").into_iter().flat_map(list).filter(|p| named(p, "."));
    editors.flat_map(|e| list(e.join("extensions"))).filter(|p| named(p, start)).collect()
}
fn claude_places() -> Vec<PathBuf> {
    // npm puts a script on the path. The program it starts lies next to it.
    let mut all: Vec<PathBuf> = commands().iter().flat_map(|d| [d.join("claude.exe"), d.join(r"node_modules\@anthropic-ai\claude-code\bin\claude.exe")]).collect();
    all.extend(extensions("anthropic.claude-code-").iter().map(|p| p.join(r"resources\native-binary\claude.exe")));
    // The Claude app brings one of its own, in a folder for its version and there perhaps in one more.
    let editions = var("LOCALAPPDATA").into_iter().flat_map(|l| {
        let packages = list(l.join("Packages")).filter(|p| named(p, "Claude_")).map(|p| p.join(r"LocalCache\Roaming\Claude"));
        list(l.join("Claude-Data")).chain(packages).collect::<Vec<_>>()
    });
    for version in editions.chain(var("APPDATA").map(|d| d.join("Claude"))).flat_map(|d| list(d.join("claude-code"))) {
        all.extend(list(version.clone()).map(|d| d.join("claude.exe")));
        all.push(version.join("claude.exe"));
    }
    all.retain(|p| p.is_file());
    all
}
/// The Codex that was installed last. Its file does not say which version it is.
fn find_codex() -> Option<PathBuf> {
    let mut all: Vec<PathBuf> = commands().iter().map(|d| d.join("codex.exe")).filter(|p| p.is_file()).collect();
    // npm and the extensions keep one for each kind of processor, some folders down.
    for root in commands().iter().map(|d| d.join(r"node_modules\@openai")).chain(extensions("openai.chatgpt-").iter().map(|p| p.join("bin"))) {
        below(root, 8, &mut all);
    }
    all.into_iter().filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p))).max().map(|x| x.1)
}
fn below(dir: PathBuf, deep: u32, found: &mut Vec<PathBuf>) {
    for p in list(dir) {
        if p.is_dir() {
            if deep > 0 {
                below(p, deep - 1, found);
            }
        } else if p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("codex.exe")) {
            found.push(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// PowerShell alone can take half a minute to start on a busy machine.
    const LONG: Duration = Duration::from_secs(180);

    #[test]
    fn words_come_evenly_whole_and_in_order() {
        let (to, said) = std::sync::mpsc::channel();
        let text = "Sông Hồng chảy qua Hà Nội, rồi ra biển.  ".repeat(12);
        for s in [Said::Text(text.clone()), Said::Text("Hel".into()), Said::Text("lo".into()), Said::Step("Read".into()), Said::Text("字".repeat(200)), Said::End(None)] {
            to.send(s).unwrap();
        }
        drop(to);
        let mut got = vec![];
        pace(said, |s| got.push(s));
        let step = got.iter().position(|s| *s == Said::Step("Read".into())).unwrap();
        let words = |all: &[Said]| all.iter().map(|s| if let Said::Text(t) = s { t.clone() } else { String::new() }).collect::<Vec<_>>();
        let before = words(&got[..step]);
        assert_eq!(before.concat(), text + "Hello");
        assert!(before.len() > 8 && before[..before.len() - 1].iter().all(|t| t.ends_with(' ')), "{before:?}");
        assert_eq!(words(&got[step..]).concat(), "字".repeat(200));
        assert_eq!(got.last(), Some(&Said::End(None)));
        // A word that may go on is not shown yet.
        assert_eq!((next_words("Hel", false), next_words("Hel", true), next_words("", true)), (0, 3, 0));
    }

    #[test]
    fn asks_only_when_it_is_worth_it() {
        let due = |at, outcome, seen, by| Memory { at, outcome, plan: None }.due(5000, seen, by);
        assert!(due(None, Outcome::None, None, Audience::Bar) && due(None, Outcome::None, Some(4000), Audience::Panel));
        assert!(!due(None, Outcome::None, None, Audience::Nobody), "nobody sees it");
        assert!(!due(None, Outcome::None, Some(4500), Audience::Panel), "somebody else has just told");
        // A failure waits as long as an answer does.
        for o in [Outcome::Limits, Outcome::Missing, Outcome::Silent, Outcome::Nothing] {
            assert!(!due(Some(4500), o, None, Audience::Panel) && due(Some(4400), o, None, Audience::Panel), "{o:?}");
        }
        assert!(due(Some(3200), Outcome::Limits, None, Audience::Bar) && !due(Some(3201), Outcome::Limits, None, Audience::Bar), "every half hour on the bar");
        assert!(due(Some(9000), Outcome::Limits, Some(9000), Audience::Panel), "the clock was set back");
        assert!(!due(Some(0), Outcome::Spent, None, Audience::Panel), "never again");
    }
    #[test]
    fn takes_the_newest_program_that_knows_the_question() {
        let of = |all: &[&str]| newest(all.iter().map(PathBuf::from).collect(), |p| version(p.to_str()?));
        assert_eq!(of(&["2.1.99", "2.1.358.0", "2.1.217"]), Ok("2.1.358.0".into()));
        assert_eq!((of(&["2.1.168", "1.9.999"]), of(&["2.1.169"])), (Err(Outcome::Old), Ok("2.1.169".into())));
        assert_eq!((of(&[]), of(&["", "2.1", "2.x.400"])), (Err(Outcome::Missing), Err(Outcome::Missing)));
    }
    #[test]
    fn the_file_with_the_settings_of_the_user_is_never_read() {
        let mut j = Job { text: "x".into(), with: vec![], session: None, copy: false, folder: String::new(), model: String::new(), effort: String::new(), mode: String::new() };
        let sources = |j: &Job| {
            let a = j.args(r"C:\Users\Me");
            a[a.iter().position(|x| *x == "--setting-sources").unwrap() + 1].to_string()
        };
        assert_eq!(sources(&j), "");
        j.folder = r"c:\users\me\".into();
        assert_eq!(sources(&j), "");
        j.folder = r"C:\Users\Me\project".into();
        assert_eq!(sources(&j), "project,local");
        assert!(!j.args("").contains(&"--resume") && !j.args("").contains(&"--model"));
        (j.session, j.model) = (Some("s".into()), "opus".into());
        assert!(j.args("").ends_with(&["--model", "opus", "--resume", "s"]));
        // The conversation of somebody else is not written to.
        j.copy = true;
        assert!(j.args("").ends_with(&["--resume", "s", "--fork-session"]));
    }
    /// A program that does this, in a folder of its own.
    fn fake(name: &str, script: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("smooth-ask-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("fake.cmd");
        std::fs::write(&exe, format!("@echo off\r\n{script}\r\n")).unwrap();
        (exe, dir)
    }
    #[test]
    fn never_asks_again_once_it_cost_something() {
        for (name, says, outcome, times) in [
            ("spent", r#"{"type":"result","num_turns":1,"total_cost_usd":0.01}"#, Outcome::Spent, 1),
            ("free", r#"{"usage_report":{"rate_limits":{"limits":[{"group":"session","percent":7}]}}}"#, Outcome::Limits, 3),
        ] {
            let (exe, dir) = fake(name, &format!("echo %*>>\"%~dp0asked.txt\"\r\necho {says}"));
            let mut m = Memory::NEW;
            for now in [10_000, 20_000, 30_000] {
                if m.due(now, None, Audience::Panel) {
                    m.at = Some(now);
                    m.heard(claude(&exe, &dir, LONG));
                }
            }
            let asked = std::fs::read_to_string(dir.join("asked.txt")).unwrap();
            assert!(asked.lines().all(|l| l.trim() == "-p /usage --output-format stream-json --verbose --safe-mode --no-session-persistence --tools \"\" --setting-sources \"\""), "{asked}");
            assert_eq!((m.outcome, asked.lines().count()), (outcome, times));
            let _ = std::fs::remove_dir_all(dir);
        }
    }
    #[test]
    fn talks_with_codex() {
        // Batch files lose a line that comes together with another one.
        let script = r#"$in = [Console]::In
$a = $in.ReadLine()
'{"method":"news"}'
'{"id":1,"result":{}}'
$b = $in.ReadLine() + $in.ReadLine()
Set-Content "$PSScriptRoot\a.txt" $a
Set-Content "$PSScriptRoot\b.txt" $b
'{"id":2,"result":{"rateLimits":{"limitId":"codex","primary":{"usedPercent":19,"resetsAt":700}}}}'
Start-Sleep 300"#;
        let (exe, dir) = fake("codex", "powershell -NoProfile -ExecutionPolicy Bypass -File \"%~dp0fake.ps1\"");
        std::fs::write(dir.join("fake.ps1"), script).unwrap();
        let Ok(Report::Limits(p)) = codex(&exe, &dir, LONG) else { panic!("no limits") };
        assert_eq!((p.id.as_str(), p.windows[0].used), ("codex", 19.0));
        let said = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap();
        assert!(said("a.txt").contains(r#""method":"initialize""#));
        assert_eq!(said("b.txt").trim(), r#"{"method":"initialized"}{"id":2,"method":"account/rateLimits/read"}"#);
        let _ = std::fs::remove_dir_all(dir);
        // One that is not signed in, and one that hangs.
        let (exe, dir) = fake("codex-no", "set /p a=\r\necho {\"id\":1,\"error\":{\"message\":\"no\"}}");
        assert_eq!(codex(&exe, &dir, LONG), Ok(Report::Nothing));
        let _ = std::fs::remove_dir_all(dir);
        let (exe, dir) = fake("codex-hangs", "ping -n 300 127.0.0.1 >nul");
        assert_eq!(codex(&exe, &dir, Duration::from_secs(2)), Err(Outcome::Silent));
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn finds_codex_some_folders_down() {
        let (_, dir) = fake("below", "");
        let deep = dir.join(r"codex\node_modules\@openai\codex-win32-x64\vendor\x86_64-pc-windows-msvc\codex");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join("codex.exe"), "x").unwrap();
        let mut found = vec![];
        below(dir.clone(), 8, &mut found);
        assert_eq!(found, [deep.join("codex.exe")]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
