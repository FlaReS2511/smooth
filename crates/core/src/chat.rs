//! A conversation with Claude, as Claude Code passes it on: one JSON object per line in both directions.
use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    /// By the user, and not the answer.
    pub mine: bool,
    pub text: String,
    /// Not an answer but what went wrong.
    pub failed: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chat {
    pub turns: Vec<Turn>,
    /// An answer is on its way.
    pub busy: bool,
    /// What Claude Code calls this conversation, to go on with it.
    pub session: Option<String>,
    /// Which question is being answered. News about an older one comes too late.
    pub run: u32,
}
/// What a line says.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    Session(String),
    /// The next piece of the answer.
    Text(String),
    /// That was all, or what went wrong.
    End(Option<String>),
}

/// The question as Claude Code reads it, on one line whatever is in it.
pub fn question(text: &str) -> String {
    json!({ "type": "user", "message": { "role": "user", "content": text } }).to_string()
}
pub fn hear(line: &str) -> Option<Said> {
    let v: Value = serde_json::from_str(line).ok()?;
    let text = |p: &str| v.pointer(p).and_then(Value::as_str);
    match text("/type")? {
        "system" if text("/subtype") == Some("init") => Some(Said::Session(text("/session_id")?.into())),
        "stream_event" if text("/event/delta/type") == Some("text_delta") => Some(Said::Text(text("/event/delta/text")?.into())),
        "result" => {
            let bad = v.get("is_error").and_then(Value::as_bool) == Some(true);
            Some(Said::End(bad.then(|| text("/result").filter(|t| !t.is_empty()).unwrap_or("Something went wrong").into())))
        }
        _ => None,
    }
}

impl Chat {
    /// Begin with a question. `false` while the last one is being answered, or if nothing was asked.
    pub fn ask(&mut self, text: &str) -> bool {
        if self.busy || text.trim().is_empty() {
            return false;
        }
        self.turns.push(Turn { mine: true, text: text.trim().into(), failed: false });
        self.turns.push(Turn { mine: false, text: String::new(), failed: false });
        self.busy = true;
        self.run += 1;
        true
    }
    /// `false` if it changes nothing that can be seen.
    pub fn take(&mut self, run: u32, said: Said) -> bool {
        if run != self.run || !self.busy {
            return false;
        }
        match said {
            Said::Session(id) => {
                self.session = Some(id);
                return false;
            }
            Said::Text(t) => {
                if let Some(last) = self.turns.last_mut() {
                    last.text += &t;
                }
            }
            Said::End(wrong) => {
                self.busy = false;
                // Nothing is left of an answer that never came.
                if self.turns.last().is_some_and(|t| !t.mine && t.text.trim().is_empty()) {
                    self.turns.pop();
                }
                if let Some(text) = wrong.filter(|w| self.turns.last().is_none_or(|t| t.text.trim() != w.trim())) {
                    self.turns.push(Turn { mine: false, text, failed: true });
                }
            }
        }
        true
    }
    pub fn clear(&mut self) {
        *self = Chat { run: self.run + 1, ..Chat::default() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_stays_on_one_line() {
        let q = question("a \"b\"\nc");
        assert!(!q.contains('\n'));
        assert_eq!(serde_json::from_str::<Value>(&q).unwrap().pointer("/message/content").unwrap(), "a \"b\"\nc");
    }
    #[test]
    fn hears_the_answer_and_not_the_thoughts() {
        assert_eq!(hear(r#"{"type":"system","subtype":"init","session_id":"s"}"#), Some(Said::Session("s".into())));
        assert_eq!(hear(r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Hi"}}}"#), Some(Said::Text("Hi".into())));
        for other in ["", "no", "[]", r#"{"type":"assistant"}"#, r#"{"type":"stream_event","event":{"delta":{"type":"thinking_delta","thinking":"x"}}}"#] {
            assert_eq!(hear(other), None, "{other}");
        }
        assert_eq!(hear(r#"{"type":"result","is_error":false,"result":"Hi"}"#), Some(Said::End(None)));
        assert_eq!(hear(r#"{"type":"result","is_error":true,"result":"Not logged in"}"#), Some(Said::End(Some("Not logged in".into()))));
    }
    #[test]
    fn goes_on_with_a_conversation() {
        let mut c = Chat::default();
        assert!(!c.ask("  ") && c.ask(" One ") && !c.ask("Two"), "one at a time");
        assert!(!c.take(1, Said::Session("s".into())) && c.take(1, Said::Text("A".into())) && c.take(1, Said::Text("B".into())));
        assert!(c.take(1, Said::End(None)) && !c.take(1, Said::Text("late".into())));
        assert_eq!(c.turns.iter().map(|t| (t.mine, t.text.as_str())).collect::<Vec<_>>(), [(true, "One"), (false, "AB")]);
        assert!(c.ask("Two") && !c.take(1, Said::Text("of the first".into())));
        assert!(c.take(2, Said::End(Some("Limit".into()))));
        assert_eq!((c.turns.len(), c.turns[3].failed, c.session.as_deref()), (4, true, Some("s")), "the empty answer has gone");
        c.clear();
        assert_eq!((c.turns.len(), c.session.is_none(), c.run), (0, true, 3), "what still comes belongs to nothing");
    }
}
