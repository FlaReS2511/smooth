//! A conversation with Claude, as Claude Code passes it on: one JSON object per line in both directions.
use crate::change::Change;
use crate::letter::{blocks, Extra, Past, Waiting};
use crate::worklist::{self, Task};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum By {
    #[default]
    User,
    Claude,
    /// Something it did on the way.
    Step,
    /// What went wrong.
    Trouble,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Turn {
    pub by: By,
    pub text: String,
    /// What this step has changed in a file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change: Option<Change>,
    /// All the steps that begin here are shown.
    #[serde(skip)]
    pub all: bool,
    /// The names of what went along with it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub with: Vec<String>,
}
/// The conversation that belongs to a folder.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Talk {
    pub turns: Vec<Turn>,
    /// What Claude Code calls it, to go on with it.
    pub session: Option<String>,
    /// That one is somebody else's: it goes on under another name.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub copy: bool,
    /// Counts up, so that the folders used last are known.
    pub used: u64,
    /// What it has written down to do.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tasks: Vec<Task>,
    /// When something was asked last, in seconds of UTC.
    pub at: i64,
    /// What is asked next, one after the other.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub waiting: Vec<Waiting>,
    /// How many tokens it has in mind, and how many there is room for. 0: not known.
    pub tokens: u64,
    pub room: u64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub text: String,
    pub options: Vec<String>,
}
/// Claude Code waits for a word of the user before it goes on.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    id: String,
    input: Value,
    /// What would make it not ask for the same again.
    rules: Vec<Value>,
    pub title: String,
    /// Everything it is about to do. Nobody can agree to what is not shown.
    pub detail: String,
    /// What it would write, all of it.
    pub change: Option<Change>,
    /// It does not ask for permission but wants to know something.
    pub questions: Vec<Question>,
    /// The answers so far.
    picked: Vec<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    Yes,
    Always,
    No,
}
/// One the plan of the user has.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Model {
    pub id: String,
    /// With its version.
    pub name: String,
    pub efforts: Vec<String>,
}
/// What can be asked for with a slash in front.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Command {
    pub name: String,
    pub about: String,
    /// What else it wants to know.
    pub wants: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chat {
    /// Where it works. Empty: the folder of the user.
    pub folder: String,
    /// As Claude Code calls them. Empty: what it would take by itself.
    pub model: String,
    pub effort: String,
    pub mode: String,
    /// The panel stays open next to other windows.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    /// It has more room for code.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub large: bool,
    /// What Claude Code has told about them.
    pub models: Vec<Model>,
    pub commands: Vec<Command>,
    pub now: Talk,
    /// The conversations in other folders.
    pub others: BTreeMap<String, Talk>,
    /// The conversations that were left for new ones, the last one at the end.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub past: Vec<Past>,
    /// The names Claude Code has for those that were deleted.
    pub gone: Vec<String>,
    /// An answer is on its way.
    #[serde(skip)]
    pub busy: bool,
    /// What it is doing.
    #[serde(skip)]
    pub step: String,
    #[serde(skip)]
    pub asks: Vec<Ask>,
    /// Which model has answered last.
    #[serde(skip)]
    pub(crate) by: String,
    /// Which question is being answered. News about an older one comes too late.
    #[serde(skip)]
    pub run: u32,
    /// The steps that write a file, until it is known what they have changed.
    #[serde(skip)]
    pub(crate) writes: Vec<(String, usize)>,
    /// Somebody has opened or closed something. The list stays where it is until there is more to read.
    #[serde(skip)]
    pub still: bool,
}
/// What a line says.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    Session(String),
    Models(Vec<Model>),
    Commands(Vec<Command>),
    /// So many tokens it has in mind now, and which model that is. 0: nobody knows.
    Tokens(u64, String),
    /// How many there is room for, by model.
    Room(Vec<(String, u64)>),
    /// Another paragraph begins.
    Break,
    /// The next piece of the answer.
    Text(String),
    Step(String),
    /// The step just told writes a file, and is known by this name.
    Writes(String),
    /// What the step with that name has changed.
    Changed(String, Box<Change>),
    Tasks(worklist::News),
    Ask(Box<Ask>),
    /// The question with that number has become pointless.
    Withdraw(String),
    /// That was all, or what went wrong.
    End(Option<String>),
}

pub const ASK: &str = "";
pub const EDITS: &str = "acceptEdits";
pub const AUTO: &str = "auto";
pub const PLAN: &str = "plan";
/// Names for Claude Code and for people.
pub const MODES: [(&str, &str); 4] = [(ASK, "Ask first"), (EDITS, "Edit freely"), (AUTO, "Auto"), (PLAN, "Plan only")];
/// Until Claude Code has told what there is.
const MODELS: [(&str, &str); 5] = [("", "Default model"), ("fable", "Fable"), ("opus", "Opus"), ("sonnet", "Sonnet"), ("haiku", "Haiku")];
pub const EFFORTS: [(&str, &str); 6] = [("", "Default effort"), ("low", "Low"), ("medium", "Medium"), ("high", "High"), ("xhigh", "Extra high"), ("max", "Maximum")];
/// So many turns and folders are kept.
const TURNS: usize = 200;
const FOLDERS: usize = 8;
/// So many bytes of changed lines are kept in one conversation, the latest ones.
const CHANGES: usize = 128 * 1024;

/// What programs that lead a conversation say first. The answer tells about the models, and costs nothing.
pub const HELLO: &str = r#"{"type":"control_request","request_id":"hello","request":{"subtype":"initialize"}}"#;

fn models(v: &Value) -> Vec<Model> {
    let one = |m: &Value| {
        let id = m["value"].as_str()?;
        // The description begins with the full name.
        let full = m["description"].as_str().and_then(|d| d.split(" · ").next()).filter(|n| n.len() < 30);
        let name = full.or(m["displayName"].as_str()).unwrap_or(id);
        let efforts = m["supportedEffortLevels"].as_array().into_iter().flatten().filter_map(|e| Some(e.as_str()?.to_string())).collect();
        Some(if id == "default" { Model { id: String::new(), name: format!("Default · {name}"), efforts } } else { Model { id: id.into(), name: name.into(), efforts } })
    };
    v.as_array().into_iter().flatten().filter_map(one).collect()
}

fn commands(v: &Value) -> Vec<Command> {
    let one = |c: &Value| {
        let of = |k: &str| c[k].as_str().map(line).unwrap_or_default();
        // To begin anew there is a button, which clears the panel too.
        Some(Command { name: of("name"), about: of("description"), wants: of("argumentHint") }).filter(|c| !c.name.is_empty() && c.name != "clear" && !c.name.contains(char::is_whitespace))
    };
    v.as_array().into_iter().flatten().filter_map(one).collect()
}
/// What it has read and written until then is what it has in mind.
fn tokens(v: &Value) -> Option<Said> {
    let all = ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens", "output_tokens"].iter().filter_map(|k| v["usage"][*k].as_u64()).sum();
    // What Claude Code says itself costs nothing.
    (all > 0).then(|| Said::Tokens(all, v["model"].as_str().unwrap_or_default().into()))
}

/// The question as Claude Code reads it, on one line whatever is in it. `now` is only told with what is no command.
pub fn question(text: &str, with: &[Extra], now: &str) -> String {
    let content = if text.starts_with('/') && with.is_empty() { json!(text) } else { blocks(text, with, now) };
    json!({ "type": "user", "message": { "role": "user", "content": content } }).to_string()
}

fn file(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}
fn line(s: &str) -> String {
    let first = s.trim().lines().next().unwrap_or_default();
    let short: String = first.chars().take(90).collect();
    if short.len() < s.trim().len() {
        short + "…"
    } else {
        short
    }
}
/// What a tool is used for, in a few words.
fn step(tool: &str, input: &Value) -> String {
    let of = |k: &str| input[k].as_str().unwrap_or_default();
    match tool {
        "Read" => format!("Read {}", file(of("file_path"))),
        "Edit" => format!("Edit {}", file(of("file_path"))),
        "Write" => format!("Write {}", file(of("file_path"))),
        "NotebookEdit" => format!("Edit {}", file(of("notebook_path"))),
        "Glob" | "Grep" => format!("Look for {}", line(of("pattern"))),
        "WebSearch" => format!("Search the web for {}", line(of("query"))),
        "WebFetch" => format!("Open {}", line(of("url"))),
        "Task" | "Agent" => format!("Helper: {}", line(of("description"))),
        "AskUserQuestion" => "A question for you".into(),
        "ExitPlanMode" => "The plan is ready".into(),
        _ if !of("description").is_empty() => line(of("description")),
        _ => match [of("command"), of("skill")].into_iter().find(|t| !t.is_empty()) {
            Some(t) => format!("Run {}", line(t)),
            None => tool.into(),
        },
    }
}
/// All of it, as it is going to happen.
fn detail(tool: &str, input: &Value, reason: &str) -> String {
    let of = |k: &str| input[k].as_str().unwrap_or_default();
    let mut all = match tool {
        "Bash" | "PowerShell" => of("command").to_string(),
        // The lines follow, see `wanted`.
        "Edit" | "Write" => of("file_path").to_string(),
        "ExitPlanMode" => of("plan").to_string(),
        _ => serde_json::to_string_pretty(input).unwrap_or_default(),
    };
    if tool == "Edit" && input["replace_all"] == true {
        all += "\n\nEverywhere in the file.";
    }
    if (tool == "Bash" || tool == "PowerShell") && input["dangerouslyDisableSandbox"] == true {
        all += "\n\nOutside the sandbox.";
    }
    if !reason.is_empty() {
        all = format!("{all}\n\n({reason})");
    }
    all
}

/// What it would write.
fn wanted(tool: &str, input: &Value) -> Option<Change> {
    let of = |k: &str| input[k].as_str();
    match tool {
        "Edit" => Some(Change::wanted(of("file_path")?, of("old_string"), of("new_string")?)),
        "Write" => Some(Change::wanted(of("file_path")?, None, of("content")?)),
        _ => None,
    }
}

/// What a call of a tool says.
fn called(b: &Value) -> Vec<Said> {
    let Some(tool) = b["name"].as_str() else { return vec![] };
    let (id, input) = (b["id"].as_str().unwrap_or_default(), &b["input"]);
    if worklist::quiet(tool) {
        return worklist::called(tool, id, input).map(Said::Tasks).into_iter().collect();
    }
    let writes = matches!(tool, "Edit" | "Write") && !id.is_empty();
    [Some(Said::Step(step(tool, input))), writes.then(|| Said::Writes(id.into()))].into_iter().flatten().collect()
}
/// What has come of one.
fn done(v: &Value) -> Option<Said> {
    let result = &v["tool_use_result"];
    let id = v["message"]["content"].as_array()?.iter().find_map(|b| b["tool_use_id"].as_str())?;
    worklist::answered(id, result).map(Said::Tasks).or_else(|| Some(Said::Changed(id.into(), Box::new(Change::told(result)?))))
}

pub fn hear(line: &str) -> Vec<Said> {
    serde_json::from_str(line).map_or(vec![], |v| seen(&v))
}
pub(crate) fn seen(v: &Value) -> Vec<Said> {
    let text = |p: &str| v.pointer(p).and_then(Value::as_str);
    // What helpers do is their own business, but for what they need a permission for.
    let helper = text("/parent_tool_use_id").is_some();
    let one = match text("/type").unwrap_or_default() {
        "system" if text("/subtype") == Some("init") => text("/session_id").map(|s| Said::Session(s.into())),
        "stream_event" if helper => None,
        "stream_event" if text("/event/content_block/type") == Some("text") => Some(Said::Break),
        "stream_event" if text("/event/delta/type") == Some("text_delta") => text("/event/delta/text").map(|t| Said::Text(t.into())),
        "assistant" if !helper => {
            let all = v.pointer("/message/content").and_then(Value::as_array).map_or(&[][..], |a| a);
            let steps = all.iter().filter(|b| b["type"] == "tool_use").flat_map(called);
            return tokens(&v["message"]).into_iter().chain(steps).collect();
        }
        "user" if !helper => done(v),
        "control_request" if text("/request/subtype") == Some("can_use_tool") => {
            let (tool, input) = (text("/request/tool_name").unwrap_or_default(), v["request"]["input"].clone());
            let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
            let questions = if tool == "AskUserQuestion" { list(&input["questions"]) } else { vec![] };
            let questions = questions.iter().filter_map(|q| {
                let options = list(&q["options"]).iter().filter_map(|o| Some(o["label"].as_str()?.to_string())).collect();
                Some(Question { text: q["question"].as_str()?.into(), options })
            });
            let questions: Vec<_> = questions.collect();
            Some(Said::Ask(Box::new(Ask {
                id: text("/request_id").unwrap_or_default().into(),
                rules: list(&v["request"]["permission_suggestions"]),
                title: step(tool, &input),
                detail: if questions.is_empty() {
                    detail(tool, &input, text("/request/decision_reason").filter(|r| *r != "This command requires approval").unwrap_or_default())
                } else {
                    String::new()
                },
                change: wanted(tool, &input),
                input,
                questions,
                picked: vec![],
            })))
        }
        // Until the next answer nobody knows how much is left of it.
        "system" if text("/subtype") == Some("compact_boundary") => Some(Said::Tokens(0, String::new())),
        "control_response" => {
            let r = &v["response"]["response"];
            let (models, commands) = (models(&r["models"]), commands(&r["commands"]));
            let models = (!models.is_empty()).then_some(Said::Models(models));
            return models.into_iter().chain((!commands.is_empty()).then_some(Said::Commands(commands))).collect();
        }
        "control_cancel_request" => text("/request_id").map(|i| Said::Withdraw(i.into())),
        "result" => {
            let bad = v.get("is_error").and_then(Value::as_bool) == Some(true);
            let errors = || v["errors"].as_array().and_then(|e| e.first()?.as_str());
            let end = Said::End(bad.then(|| text("/result").filter(|t| !t.is_empty()).or_else(errors).unwrap_or("Something went wrong").into()));
            let room: Vec<_> = v["modelUsage"].as_object().into_iter().flatten().filter_map(|(m, u)| Some((m.clone(), u["contextWindow"].as_u64()?))).collect();
            return (!room.is_empty()).then_some(Said::Room(room)).into_iter().chain([end]).collect();
        }
        _ => None,
    };
    one.into_iter().collect()
}

impl Ask {
    fn reply(&self, answer: Value) -> String {
        json!({ "type": "control_response", "response": { "subtype": "success", "request_id": self.id, "response": answer } }).to_string()
    }
    /// The question to answer now.
    pub fn id(&self) -> &str {
        &self.id
    }
    /// How many of its questions have an answer.
    pub fn picked(&self) -> usize {
        self.picked.len()
    }
    pub fn question(&self) -> Option<&Question> {
        self.questions.get(self.picked.len())
    }
    /// Whether it would from now on do every edit without asking.
    pub fn frees_edits(&self) -> bool {
        self.rules.iter().any(|r| r["type"] == "setMode" && r["mode"] == EDITS)
    }
    /// What the button that stops it from asking says, and what exactly that allows.
    pub fn always(&self) -> Option<(&'static str, String)> {
        if self.frees_edits() {
            return Some(("Allow all edits", "Every edit in this folder, until you change the mode below".into()));
        }
        let rules = self.rules.iter().filter(|r| r["type"] == "addRules" && r["behavior"] == "allow").flat_map(|r| r["rules"].as_array().into_iter().flatten());
        let names: Vec<_> = rules.map(|r| [r["toolName"].as_str().unwrap_or_default(), r["ruleContent"].as_str().unwrap_or_default()].join(" ").trim().to_string()).collect();
        (!names.is_empty() && names.len() == self.rules.iter().map(|r| r["rules"].as_array().map_or(1, |a| a.len())).sum::<usize>()).then(|| ("Always allow", names.join("\n")))
    }
}

impl Talk {
    /// How full its mind is, in percent, if that is known.
    pub fn full(&self) -> Option<u32> {
        (self.tokens > 0 && self.room > 0).then(|| (self.tokens as f64 / self.room as f64 * 100.0).round().clamp(1.0, 100.0) as u32)
    }
}
impl Chat {
    /// Begin with a question. `false` while the last one is being answered, or if nothing was asked.
    pub fn ask(&mut self, text: &str) -> bool {
        self.ask_with(text, &[])
    }
    /// `false` if it changes nothing that can be seen.
    pub fn take(&mut self, run: u32, said: Said) -> bool {
        if run != self.run || !self.busy {
            return false;
        }
        self.still = false;
        let turns = &mut self.now.turns;
        match said {
            Said::Session(id) => {
                self.now.session = Some(id);
                self.now.copy = false;
                return false;
            }
            Said::Models(m) => self.models = m,
            Said::Commands(c) => self.commands = c,
            Said::Tokens(n, by) => {
                let was = self.now.full();
                (self.now.tokens, self.by) = (n, by);
                return self.now.full() != was;
            }
            Said::Room(all) => {
                // Helpers may have used other models. The one with more room has something behind its name.
                let own = all.iter().find(|m| m.0 == self.by).or(all.iter().find(|m| !self.by.is_empty() && m.0.starts_with(&self.by)));
                let was = self.now.full();
                self.now.room = own.map_or(0, |m| m.1);
                return self.now.full() != was;
            }
            Said::Break => match turns.last_mut() {
                Some(t) if t.by == By::Claude => t.text += "\n\n",
                _ => return false,
            },
            Said::Text(t) => {
                self.step.clear();
                match turns.last_mut() {
                    Some(last) if last.by == By::Claude => last.text += &t,
                    _ => turns.push(Turn { by: By::Claude, text: t.trim_start().into(), ..Turn::default() }),
                }
            }
            Said::Step(t) => {
                self.step.clone_from(&t);
                turns.push(Turn { by: By::Step, text: t, ..Turn::default() });
            }
            Said::Writes(id) => {
                self.writes.extend(turns.len().checked_sub(1).map(|n| (id, n)));
                return false;
            }
            Said::Changed(id, change) => {
                let Some(n) = self.writes.iter().position(|w| w.0 == id).map(|i| self.writes.remove(i).1) else { return false };
                turns[n].change = Some(*change);
                let mut left = CHANGES;
                for c in turns.iter_mut().rev().filter_map(|t| t.change.as_mut()) {
                    left = left.saturating_sub(c.text.len());
                    if left == 0 {
                        c.text = String::new();
                    }
                }
            }
            Said::Tasks(n) => return worklist::take(&mut self.now.tasks, n),
            Said::Ask(a) => self.asks.push(*a),
            Said::Withdraw(id) => self.asks.retain(|a| a.id != id),
            Said::End(wrong) => {
                self.busy = false;
                self.step.clear();
                self.asks.clear();
                self.writes.clear();
                if let Some(text) = wrong.filter(|w| turns.last().is_none_or(|t| t.text.trim() != w.trim())) {
                    turns.push(Turn { by: By::Trouble, text, ..Turn::default() });
                }
                turns.drain(..turns.len().saturating_sub(TURNS));
            }
        }
        true
    }
    /// The answer to what it waits for, as Claude Code reads it.
    pub fn allow(&mut self, word: Word) -> Option<String> {
        if self.asks.is_empty() {
            return None;
        }
        let a = self.asks.remove(0);
        Some(match word {
            Word::No => a.reply(json!({ "behavior": "deny", "message": "The user does not want this. Ask what to do instead, or go on without it." })),
            Word::Always if a.always().is_some() => {
                if a.frees_edits() {
                    self.mode = EDITS.into();
                }
                a.reply(json!({ "behavior": "allow", "updatedInput": a.input, "updatedPermissions": a.rules }))
            }
            _ => a.reply(json!({ "behavior": "allow", "updatedInput": a.input })),
        })
    }
    /// Take back a question that went wrong before anything came of it, to ask it once more.
    pub fn unask(&mut self, text: &str) {
        let turns = &mut self.now.turns;
        if !self.busy && turns.last().is_some_and(|t| t.by == By::Trouble) {
            turns.pop();
            if turns.last().is_some_and(|t| t.by == By::User && t.text == text.trim()) {
                turns.pop();
            }
        }
    }
    /// An answer to the question it has asked. `None` while there is another one.
    pub fn pick(&mut self, answer: &str) -> Option<String> {
        let a = self.asks.first_mut()?;
        a.question()?;
        a.picked.push(answer.trim().into());
        if a.question().is_some() {
            return None;
        }
        let mut a = self.asks.remove(0);
        let answers: serde_json::Map<_, _> = a.questions.iter().zip(&a.picked).map(|(q, p)| (q.text.clone(), json!(p))).collect();
        self.now.turns.push(Turn { by: By::User, text: a.picked.join("\n"), ..Turn::default() });
        a.input["answers"] = answers.into();
        Some(a.reply(json!({ "behavior": "allow", "updatedInput": a.input })))
    }
    /// Begin a new conversation in this folder. The one before is kept.
    pub fn clear(&mut self) {
        let used = self.now.used;
        let was = std::mem::replace(&mut self.now, Talk { used, ..Talk::default() });
        self.leave(self.folder.clone(), was);
        self.busy = false;
        self.step.clear();
        self.asks.clear();
        self.writes.clear();
        self.still = false;
        self.run += 1;
    }
    /// Go to another folder, and on with what was talked about there.
    pub fn go(&mut self, folder: &str) {
        if self.busy || folder == self.folder {
            return;
        }
        self.hold();
        let next = self.others.values().map(|t| t.used).max().unwrap_or(0).max(self.now.used) + 1;
        let there = self.others.remove(folder).unwrap_or_default();
        let was = std::mem::replace(&mut self.now, Talk { used: next, ..there });
        self.others.insert(std::mem::replace(&mut self.folder, folder.into()), was);
        while self.others.len() > FOLDERS {
            let Some(oldest) = self.others.iter().min_by_key(|t| t.1.used).map(|t| t.0.clone()) else { break };
            if let Some(t) = self.others.remove(&oldest) {
                self.leave(oldest, t);
            }
        }
    }
    /// The other folders, the last one first.
    pub fn folders(&self) -> Vec<&str> {
        let mut all: Vec<_> = self.others.iter().filter(|o| !o.0.is_empty()).collect();
        all.sort_by_key(|o| std::cmp::Reverse(o.1.used));
        all.into_iter().map(|o| o.0.as_str()).collect()
    }
    /// The models to choose from, and their names.
    pub fn choices(&self) -> Vec<(&str, &str)> {
        if self.models.is_empty() {
            MODELS.to_vec()
        } else {
            self.models.iter().map(|m| (m.id.as_str(), m.name.as_str())).collect()
        }
    }
    /// How much the chosen one can be told to think.
    pub fn efforts(&self) -> Vec<(&'static str, &'static str)> {
        let own = self.models.iter().find(|m| m.id == self.model);
        EFFORTS.into_iter().filter(|e| e.0.is_empty() || own.is_none_or(|m| m.efforts.iter().any(|x| x == e.0))).collect()
    }
    /// Model and effort in short.
    pub fn using(&self) -> String {
        let all = self.choices();
        let name = named(&all, &self.model).trim_start_matches("Default · ");
        if self.effort.is_empty() {
            name.into()
        } else {
            format!("{name} · {}", named(&EFFORTS, &self.effort))
        }
    }
    /// Show what a step has changed, or no more.
    pub fn unfold(&mut self, n: usize) {
        if let Some(c) = self.now.turns.get_mut(n).and_then(|t| t.change.as_mut()).filter(|c| !c.text.is_empty()) {
            c.open ^= true;
            self.still = true;
        }
    }
    /// Show all the steps that begin with that one, or only the last ones.
    pub fn unfold_steps(&mut self, n: usize) {
        if let Some(t) = self.now.turns.get_mut(n) {
            t.all ^= true;
            self.still = true;
        }
    }
    /// How far it is with its list, and what it does there. What it waits for matters more.
    pub fn progress(&self) -> Option<String> {
        let (n, of, task) = worklist::now(&self.now.tasks).filter(|_| self.busy && self.asks.is_empty())?;
        Some(format!("{n}/{of} · {}", task.doing()))
    }
    /// What it is doing, in a few words.
    pub fn doing(&self) -> &str {
        match self.asks.first() {
            Some(a) if a.questions.is_empty() => "Needs your OK",
            Some(_) => "Has a question",
            None if self.step.is_empty() && self.now.turns.last().is_some_and(|t| t.by == By::Claude) => "Writing",
            None if self.step.is_empty() => "Thinking",
            None => &self.step,
        }
    }
}

pub fn named<'a>(all: &[(&str, &'a str)], id: &str) -> &'a str {
    all.iter().find(|m| m.0 == id).map_or(all[0].1, |m| m.1)
}
/// How a folder is called where there is little room.
pub fn folder_name(folder: &str) -> &str {
    if folder.is_empty() {
        "Your folder"
    } else {
        Some(file(folder.trim_end_matches('\\'))).filter(|n| !n.is_empty()).unwrap_or(folder)
    }
}

/// A piece of an answer: words, or what stands between two lines of backticks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece<'a> {
    /// Where it begins in the answer.
    pub at: usize,
    pub text: &'a str,
    /// The language of code, if it has one.
    pub code: Option<&'a str>,
    /// More of it may come.
    pub open: bool,
}
impl Piece<'_> {
    /// Whether it is one line that a PowerShell can run as it is.
    pub fn runs(&self) -> bool {
        let shell = self.code.is_some_and(|l| ["powershell", "pwsh", "ps1", "shell"].iter().any(|s| l.eq_ignore_ascii_case(s)));
        shell && !self.open && !self.text.is_empty() && !self.text.contains(char::is_control)
    }
}
pub fn pieces(answer: &str) -> Vec<Piece<'_>> {
    let mut all = vec![];
    let mut add = |from: usize, to: usize, code: Option<&'_ str>, open: bool| {
        let raw = &answer[from..to];
        // The first line of code may be indented.
        let text = if code.is_some() { raw.trim_end().trim_start_matches(['\r', '\n']) } else { raw.trim() };
        if !text.is_empty() {
            let code = code.map(|c| &answer[c.as_ptr() as usize - answer.as_ptr() as usize..][..c.len()]);
            all.push(Piece { at: text.as_ptr() as usize - answer.as_ptr() as usize, text, code, open });
        }
    };
    let (mut from, mut code, mut at) = (0, None, 0);
    for line in answer.split_inclusive('\n') {
        let end = at + line.len();
        if let Some(rest) = line.trim().strip_prefix("```") {
            match code {
                Some(_) if rest.is_empty() => {
                    add(from, at, code, false);
                    (from, code) = (end, None);
                }
                None if !rest.contains('`') => {
                    add(from, at, None, false);
                    (from, code) = (end, Some(rest.split_whitespace().next().unwrap_or("")));
                }
                _ => {}
            }
        }
        at = end;
    }
    add(from, answer.len(), code, code.is_some());
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn code_is_told_from_words() {
        let see = |t: &'static str| pieces(t).into_iter().map(|p| (p.at, p.text, p.code, p.runs())).collect::<Vec<_>>();
        assert_eq!(see("Chạy:\n\n```powershell\ncargo test\n```\nXong."), [(0, "Chạy:", None, false), (23, "cargo test", Some("powershell"), true), (38, "Xong.", None, false)]);
        // While it is written it cannot run, nor can more than a line, or something else.
        assert_eq!(see("```powershell\ncargo te"), [(14, "cargo te", Some("powershell"), false)]);
        assert_eq!(see("```powershell"), []);
        assert_eq!(see("```powershell\na\nb\n```"), [(14, "a\nb", Some("powershell"), false)]);
        assert_eq!(see("```rust\n  x\n```"), [(8, "  x", Some("rust"), false)]);
        assert_eq!(see("Say ```x``` here"), [(0, "Say ```x``` here", None, false)]);
        assert_eq!(see("  "), []);
    }

    #[test]
    fn a_question_stays_on_one_line() {
        let q = question("a \"b\"\nc", &[], "9:00");
        assert!(!q.contains('\n'));
        assert_eq!(serde_json::from_str::<Value>(&q).unwrap().pointer("/message/content/0/text").unwrap(), "a \"b\"\nc");
        assert_eq!(serde_json::from_str::<Value>(&question("/compact", &[], "9:00")).unwrap().pointer("/message/content").unwrap(), "/compact");
    }
    #[test]
    fn hears_what_matters() {
        assert_eq!(hear(r#"{"type":"system","subtype":"init","session_id":"s"}"#), [Said::Session("s".into())]);
        assert_eq!(hear(r#"{"type":"stream_event","event":{"delta":{"type":"text_delta","text":"Hi"}},"parent_tool_use_id":null}"#), [Said::Text("Hi".into())]);
        for other in [
            "",
            "no",
            "[]",
            r#"{"type":"assistant"}"#,
            r#"{"type":"stream_event","event":{"delta":{"type":"thinking_delta","thinking":"x"}}}"#,
            r#"{"type":"stream_event","event":{"delta":{"type":"text_delta","text":"Hi"}},"parent_tool_use_id":"a"}"#,
        ] {
            assert_eq!(hear(other), [], "{other}");
        }
        let two = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"x"},{"type":"tool_use","name":"Edit","input":{"file_path":"C:\\a\\b.rs"}},{"type":"tool_use","name":"Bash","input":{"command":"dir\nx"}}]}}"#;
        assert_eq!(hear(two), [Said::Step("Edit b.rs".into()), Said::Step("Run dir…".into())]);
        assert_eq!(hear(r#"{"type":"result","is_error":false,"result":"Hi"}"#), [Said::End(None)]);
        assert_eq!(hear(r#"{"type":"result","is_error":true,"errors":["No conversation"]}"#), [Said::End(Some("No conversation".into()))]);
    }
    #[test]
    fn goes_on_with_a_conversation() {
        let mut c = Chat::default();
        assert!(!c.ask("  ") && c.ask(" One ") && !c.ask("Two"), "one at a time");
        assert_eq!(c.doing(), "Thinking");
        c.take(1, Said::Session("s".into()));
        c.take(1, Said::Break);
        c.take(1, Said::Text("A".into()));
        c.take(1, Said::Step("Read x".into()));
        assert_eq!(c.doing(), "Read x");
        c.take(1, Said::Text("B".into()));
        assert!(c.take(1, Said::End(None)) && !c.take(1, Said::Text("late".into())));
        let all = |c: &Chat| c.now.turns.iter().map(|t| (t.by, t.text.clone())).collect::<Vec<_>>();
        assert_eq!(all(&c), [(By::User, "One".into()), (By::Claude, "A".into()), (By::Step, "Read x".into()), (By::Claude, "B".into())]);
        assert!(c.ask("Two") && !c.take(1, Said::Text("of the first".into())) && c.take(2, Said::End(Some("Limit".into()))));
        assert_eq!((c.now.turns[5].by, c.now.session.as_deref()), (By::Trouble, Some("s")));
        // It is there again the next day, but not at work.
        c.ask("Three");
        let back: Chat = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert!(!back.busy && back.now == c.now);
        c.clear();
        assert!(c.now.turns.is_empty() && c.now.session.is_none() && !c.busy && !c.take(3, Said::Text("x".into())));
    }
    fn permission(extra: &str, tool: &str, input: &str) -> Said {
        let l = format!(r#"{{"type":"control_request","request_id":"r","request":{{"subtype":"can_use_tool","tool_name":"{tool}","input":{input}{extra}}}}}"#);
        hear(&l).remove(0)
    }
    fn answer(l: String) -> Value {
        let v: Value = serde_json::from_str(&l).unwrap();
        assert_eq!(v["response"]["request_id"], "r");
        v["response"]["response"].clone()
    }
    #[test]
    fn asks_before_it_does_something() {
        let mut c = Chat::default();
        c.ask("x");
        let long = "echo ".to_string() + &"a".repeat(3000);
        c.take(1, permission("", "Bash", &format!(r#"{{"command":"{long}"}}"#)));
        assert_eq!((c.asks[0].detail.as_str(), c.doing(), c.asks[0].always()), (long.as_str(), "Needs your OK", None), "all of the command can be read");
        assert_eq!(answer(c.allow(Word::No).unwrap())["behavior"], "deny");
        assert!(c.allow(Word::Yes).is_none(), "nothing is waiting");
        c.take(1, permission(r#","permission_suggestions":[{"type":"addRules","behavior":"allow","rules":[{"toolName":"Bash","ruleContent":"dir"}]}]"#, "Bash", r#"{"command":"dir"}"#));
        assert_eq!(c.asks[0].always().unwrap(), ("Always allow", "Bash dir".into()));
        let a = answer(c.allow(Word::Yes).unwrap());
        assert!(a["behavior"] == "allow" && a["updatedInput"]["command"] == "dir" && a.get("updatedPermissions").is_none());
        c.take(1, permission(r#","permission_suggestions":[{"type":"setMode","mode":"acceptEdits"}]"#, "Edit", r#"{"file_path":"a"}"#));
        assert!(answer(c.allow(Word::Always).unwrap())["updatedPermissions"].is_array() && c.mode == EDITS);
        c.take(1, permission("", "Edit", "{}"));
        c.take(1, Said::Withdraw("r".into()));
        assert!(c.asks.is_empty());
        // Something it wants to allow that we cannot name is not offered.
        c.take(1, permission(r#","permission_suggestions":[{"type":"addDirectories","directories":["C:\\"]}]"#, "Read", "{}"));
        assert_eq!(c.asks[0].always(), None);
    }
    #[test]
    fn knows_the_models_by_their_versions() {
        let l = r#"{"type":"control_response","response":{"subtype":"success","request_id":"hello","response":{"models":[{"value":"default","displayName":"Default (recommended)","description":"Opus 5.6 · For complex work","supportedEffortLevels":["low"]},{"value":"haiku","displayName":"Haiku"}]}}}"#;
        let mut c = Chat { effort: "low".into(), ..Default::default() };
        assert_eq!(c.using(), "Default model · Low");
        c.ask("x");
        c.take(1, hear(l).remove(0));
        assert_eq!((c.choices(), c.using()), (vec![("", "Default · Opus 5.6"), ("haiku", "Haiku")], "Opus 5.6 · Low".into()));
        assert_eq!(c.efforts().len(), 2);
        assert_eq!(hear(r#"{"type":"control_response","response":{"request_id":"other"}}"#), []);
    }
    #[test]
    fn knows_what_can_be_asked_for_with_a_slash() {
        let l = r#"{"type":"control_response","response":{"request_id":"hello","response":{"models":[{"value":"haiku"}],"commands":[{"name":"compact","description":"Free up\nroom","argumentHint":"<how>"},{"name":"clear"},{"name":""},{}]}}}"#;
        let mut c = Chat::default();
        c.ask("x");
        hear(l).into_iter().for_each(|s| assert!(c.take(1, s)));
        assert_eq!((c.models.len(), c.commands), (1, vec![Command { name: "compact".into(), about: "Free up…".into(), wants: "<how>".into() }]));
    }
    #[test]
    fn tells_how_full_its_mind_is() {
        let mut c = Chat::default();
        c.ask("x");
        let mut say = |l: &str| hear(l).into_iter().map(|s| c.take(1, s)).collect::<Vec<_>>();
        let used = |n: u64, helper: &str| {
            format!(
                r#"{{"type":"assistant","parent_tool_use_id":{helper},"message":{{"model":"claude-x","content":[],"usage":{{"input_tokens":10,"cache_creation_input_tokens":{n},"cache_read_input_tokens":27000,"output_tokens":4}}}}}}"#
            )
        };
        assert_eq!(say(&used(500, "null")), [false], "how much room there is comes with the end");
        assert!(say(&used(90000, "\"a\"")).is_empty(), "a helper has a mind of its own");
        assert!(say(r#"{"type":"assistant","message":{"model":"<synthetic>","content":[],"usage":{"input_tokens":0}}}"#).is_empty());
        assert_eq!(say(r#"{"type":"result","modelUsage":{"claude-haiku":{"contextWindow":200000},"claude-x[1m]":{"contextWindow":100000}}}"#), [true, true]);
        assert_eq!(c.now.full(), Some(28), "the last answer, not all of them together");
        c.ask("y");
        assert!(c.take(2, hear(&used(43000, "null")).remove(0)));
        assert_eq!(c.now.full(), Some(70));
        assert!(c.take(2, hear(r#"{"type":"system","subtype":"compact_boundary"}"#).remove(0)) && c.now.full().is_none());
    }
    #[test]
    fn answers_its_questions_one_after_the_other() {
        let mut c = Chat::default();
        c.ask("x");
        c.take(1, permission("", "AskUserQuestion", r#"{"questions":[{"question":"A?","options":[{"label":"1"},{"label":"2"}]},{"question":"B?","options":[]}]}"#));
        assert_eq!((c.asks[0].question().unwrap().options.len(), c.doing()), (2, "Has a question"));
        assert!(c.pick("2").is_none() && c.asks[0].question().unwrap().text == "B?");
        let a = answer(c.pick(" mine ").unwrap());
        assert_eq!((&a["updatedInput"]["answers"]["A?"], &a["updatedInput"]["answers"]["B?"]), (&json!("2"), &json!("mine")));
        assert!(c.asks.is_empty() && c.pick("late").is_none());
    }
    #[test]
    fn every_folder_has_its_own_conversation() {
        let mut c = Chat::default();
        c.ask("home");
        c.go(r"C:\a");
        assert_eq!(c.folder, "", "not while it works");
        c.take(1, Said::End(None));
        c.go(r"C:\a");
        assert!(c.now.turns.is_empty());
        c.ask("in a");
        c.take(2, Said::End(None));
        c.go(r"C:\b");
        c.go("");
        assert_eq!((c.now.turns[0].text.as_str(), c.folders()), ("home", vec![r"C:\b", r"C:\a"]));
        c.go(r"C:\a");
        assert_eq!((c.now.turns[0].text.as_str(), folder_name(&c.folder), folder_name(r"C:\")), ("in a", "a", "C:"));
        (0..20).for_each(|i| c.go(&format!(r"C:\{i}")));
        assert_eq!(c.others.len(), FOLDERS);
    }
    #[test]
    fn a_list_is_kept_beside_the_steps() {
        let mut c = Chat::default();
        c.ask("x");
        let run = c.run;
        let go = |c: &mut Chat, l: &str| {
            hear(l).into_iter().for_each(|s| {
                c.take(run, s);
            })
        };
        let call = |id: &str, tool: &str, input: &str| format!(r#"{{"type":"assistant","message":{{"content":[{{"type":"tool_use","id":"{id}","name":"{tool}","input":{input}}}]}}}}"#);
        let made = |id: &str, n: u32| {
            format!(r#"{{"type":"user","message":{{"content":[{{"tool_use_id":"{id}","type":"tool_result","content":"ok"}}]}},"tool_use_result":{{"task":{{"id":"{n}","subject":"s"}}}}}}"#)
        };
        for l in [
            call("s", "ToolSearch", r#"{"query":"select:TaskCreate"}"#),
            call("a", "TaskCreate", r#"{"subject":"Read","activeForm":"Reading"}"#),
            made("a", 1),
            call("b", "TaskCreate", r#"{"subject":"Write"}"#),
            made("b", 2),
            call("c", "TaskUpdate", r#"{"taskId":"1","status":"in_progress"}"#),
        ] {
            go(&mut c, &l);
        }
        assert!(c.now.turns.len() == 1 && c.now.tasks.len() == 2 && c.doing() == "Thinking", "{:?}", c.now);
        assert_eq!(c.progress().as_deref(), Some("1/2 · Reading"));
        go(&mut c, &call("d", "TaskUpdate", r#"{"taskId":"1","status":"completed"}"#));
        let helper = call("e", "TaskUpdate", r#"{"taskId":"2","status":"completed"}"#).replacen('{', r#"{"parent_tool_use_id":"h","#, 1);
        go(&mut c, &helper);
        assert_eq!(c.progress(), None, "nothing is told to go on");
        c.take(run, Said::End(None));
        // It is not done, so it stays, also until the next day.
        let mut c: Chat = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert!(c.ask("Go on") && c.now.tasks.len() == 2);
        c.take(c.run, hear(&call("f", "TaskUpdate", r#"{"taskId":"2","status":"completed"}"#)).remove(0));
        c.take(c.run, Said::End(None));
        assert!(c.now.tasks.len() == 2 && c.ask("Something else") && c.now.tasks.is_empty());
    }
    #[test]
    fn knows_which_step_has_changed_what() {
        let mut c = Chat::default();
        c.ask("x");
        let go = |c: &mut Chat, l: String| {
            hear(&l).into_iter().for_each(|s| {
                c.take(1, s);
            })
        };
        let edit = |id: &str| format!(r#"{{"type":"tool_use","id":"{id}","name":"Edit","input":{{"file_path":"C:\\a.rs"}}}}"#);
        let result = |id: &str, what: &str| format!(r#"{{"type":"user","message":{{"content":[{{"tool_use_id":"{id}","type":"tool_result"}}]}},"tool_use_result":{what}}}"#);
        go(&mut c, format!(r#"{{"type":"assistant","message":{{"content":[{},{}]}}}}"#, edit("1"), edit("2")));
        go(&mut c, result("1", r#""Error: it is not in there""#));
        go(&mut c, result("2", r#"{"filePath":"C:\\a.rs","structuredPatch":[{"newStart":1,"lines":["-a","+b"]}]}"#));
        go(&mut c, result("9", r#"{"filePath":"C:\\a.rs","structuredPatch":[]}"#));
        assert!(c.now.turns[1].change.is_none() && c.now.turns[2].change.as_ref().is_some_and(|c| c.added == 1 && !c.open));
        c.unfold(2);
        assert!(c.still && c.now.turns[2].change.as_ref().unwrap().open);
        // Only the latest are kept with all their lines.
        for n in 10..40 {
            go(&mut c, format!(r#"{{"type":"assistant","message":{{"content":[{}]}}}}"#, edit(&n.to_string())));
            go(&mut c, result(&n.to_string(), &json!({"type": "create", "filePath": "a", "content": format!("{}\n", "x".repeat(300)).repeat(60), "structuredPatch": []}).to_string()));
        }
        let kept: Vec<_> = c.now.turns.iter().filter_map(|t| t.change.as_ref()).map(|c| c.text.len()).collect();
        assert!(kept[0] == 0 && *kept.last().unwrap() > 9000 && kept.iter().sum::<usize>() <= CHANGES, "{kept:?}");
        assert!(serde_json::to_string(&c).unwrap().len() < CHANGES * 2);
    }
    #[test]
    fn shows_all_it_would_write() {
        let mut c = Chat::default();
        c.ask("x");
        c.take(1, permission("", "Edit", r#"{"file_path":"C:\\a.rs","old_string":"a","new_string":"b","replace_all":true}"#));
        let a = &c.asks[0];
        assert!(a.detail.contains("a.rs") && a.detail.contains("Everywhere") && a.change.as_ref().unwrap().text == "-a\n+b\n");
        let long = "y".repeat(50_000);
        c.take(1, permission("", "Write", &json!({"file_path": "b", "content": long}).to_string()));
        assert!(c.asks[1].change.as_ref().unwrap().text.contains(&long));
        // Without the usual words, all there is.
        c.take(1, permission("", "NotebookEdit", r#"{"new_source":"z"}"#));
        assert!(c.asks[2].change.is_none() && c.asks[2].detail.contains('z'));
    }
}
