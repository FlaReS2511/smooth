//! What was changed in a file, line by line.
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// So much of one change is kept.
const LINES: usize = 200;
const BYTES: usize = 12 * 1024;
const LINE: usize = 400;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Change {
    pub path: String,
    pub added: u32,
    pub removed: u32,
    /// The lines, each with a sign before it: added `+`, removed `-`, neither ` `, and `@` with the number of the next one where some are left out.
    /// It ends with `…` if there are more. Empty: too long ago.
    pub text: String,
    /// Somebody wants to see them.
    #[serde(skip)]
    pub open: bool,
}

/// The lines as they are, without what ends them.
fn lines(s: &str) -> impl Iterator<Item = &str> {
    s.split('\n')
}

impl Change {
    fn add(&mut self, sign: char, line: &str, limit: bool) {
        match sign {
            '+' => self.added += 1,
            '-' => self.removed += 1,
            _ => {}
        }
        if limit {
            if self.text.ends_with('…') {
                return;
            }
            if self.text.len() > BYTES || self.text.matches('\n').count() >= LINES {
                self.text += "…";
                return;
            }
        }
        self.text.push(sign);
        match line.char_indices().nth(LINE).filter(|_| limit) {
            Some((end, _)) => {
                self.text += &line[..end];
                self.text.push('…');
            }
            None => self.text += line,
        }
        self.text.push('\n');
    }
    /// What Claude Code tells once it has written a file. `None`: it is about something else.
    pub fn told(v: &Value) -> Option<Change> {
        let mut c = Change { path: v["filePath"].as_str()?.into(), ..Change::default() };
        for (n, part) in v["structuredPatch"].as_array()?.iter().enumerate() {
            let at = part["newStart"].as_u64().unwrap_or(0);
            if n > 0 || at > 1 {
                c.add('@', &at.to_string(), true);
            }
            for l in part["lines"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                let mut rest = l.chars();
                match rest.next() {
                    Some(sign @ ('+' | '-' | ' ')) => c.add(sign, rest.as_str().trim_end_matches('\r'), true),
                    // It says that no line ends there.
                    Some(_) => {}
                    None => c.add(' ', "", true),
                }
            }
        }
        if v["type"] == "create" {
            // The last line ends, and none comes after it.
            let all = v["content"].as_str().unwrap_or_default();
            lines(all.strip_suffix('\n').unwrap_or(all)).filter(|_| !all.is_empty()).for_each(|l| c.add('+', l.trim_end_matches('\r'), true));
        }
        Some(c)
    }
    /// What is about to be written in the place of something. All of it is there: nobody can agree to what is not shown.
    pub fn wanted(path: &str, was: Option<&str>, new: &str) -> Change {
        let mut c = Change { path: path.into(), ..Change::default() };
        let (was, new): (Vec<_>, Vec<_>) = (was.into_iter().flat_map(lines).collect(), lines(new).collect());
        let before = was.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let after = was[before..].iter().rev().zip(new[before..].iter().rev()).take_while(|(a, b)| a == b).count();
        new[..before].iter().for_each(|l| c.add(' ', l, false));
        was[before..was.len() - after].iter().for_each(|l| c.add('-', l, false));
        new[before..new.len() - after].iter().for_each(|l| c.add('+', l, false));
        new[new.len() - after..].iter().for_each(|l| c.add(' ', l, false));
        c
    }
    /// The lines of one kind that stand together, with their signs.
    pub fn blocks(&self) -> Vec<(char, &str)> {
        let mut all: Vec<(char, usize, usize)> = vec![];
        let mut at = 0;
        for l in self.text.split_inclusive('\n') {
            let sign = l.chars().next().unwrap_or(' ');
            match all.last_mut() {
                Some(b) if b.0 == sign && !matches!(sign, '@' | '…') => b.2 = at + l.len(),
                _ => all.push((sign, at, at + l.len())),
            }
            at += l.len();
        }
        all.into_iter().map(|(sign, from, to)| (sign, self.text[from..to].trim_end_matches('\n'))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn hears_what_was_changed() {
        let v = json!({"filePath": r"C:\a.rs", "structuredPatch": [
            {"newStart": 1, "lines": [" a", "-b\r", "+c", "+d", "\\ No newline at end of file"]}, {"newStart": 40, "lines": ["", "+x"]}]});
        let c = Change::told(&v).unwrap();
        assert_eq!((c.added, c.removed, c.text.as_str()), (3, 1, " a\n-b\n+c\n+d\n@40\n \n+x\n"));
        assert_eq!(c.blocks(), [(' ', " a"), ('-', "-b"), ('+', "+c\n+d"), ('@', "@40"), (' ', " "), ('+', "+x")]);
        let new = Change::told(&json!({"type": "create", "filePath": "a", "content": "one\n\ntwo\n", "structuredPatch": []})).unwrap();
        assert_eq!((new.added, new.text.as_str()), (3, "+one\n+\n+two\n"));
        assert_eq!(Change::told(&json!({"type": "create", "filePath": "a", "content": "", "structuredPatch": []})).unwrap().added, 0);
        for other in [json!("Error: no such file"), json!({"file": {"filePath": "a"}}), json!({"filePath": "a"}), json!(null)] {
            assert_eq!(Change::told(&other), None, "{other}");
        }
    }
    #[test]
    fn keeps_only_so_much() {
        let many = Change::told(&json!({"type": "create", "filePath": "a", "content": "x\n".repeat(5000), "structuredPatch": []})).unwrap();
        assert_eq!((many.added, many.text.lines().count(), many.blocks().len()), (5000, LINES + 1, 2));
        let wide = Change::told(&json!({"type": "create", "filePath": "a", "content": format!("{}\n", "ệ".repeat(9000)).repeat(100), "structuredPatch": []})).unwrap();
        assert!(wide.text.len() < BYTES + LINE * 4 && wide.text.ends_with("\n…") && wide.added == 100);
        // A line that is nothing but that sign ends nothing.
        let dots = Change::told(&json!({"type": "create", "filePath": "a", "content": "…\nb", "structuredPatch": []})).unwrap();
        assert_eq!(dots.text, "+…\n+b\n");
    }
    #[test]
    fn shows_all_that_is_wanted() {
        let c = Change::wanted("a", Some("one\ntwo\nthree"), "one\n2\nthree");
        assert_eq!((c.text.as_str(), c.added, c.removed), (" one\n-two\n+2\n three\n", 1, 1));
        let long = "word ".repeat(9000);
        assert!(Change::wanted("a", None, &long).text.contains(&long));
        assert_eq!(Change::wanted("a", None, &"x\n".repeat(900)).added, 901);
        // Also what is hard to see, and what comes twice.
        assert_eq!(Change::wanted("a", Some("a"), "a\n").text, " a\n+\n");
        assert_eq!(Change::wanted("a", Some("a"), "a\na").text, " a\n+a\n");
        assert_eq!(Change::wanted("a", Some("a\na"), "a").text, " a\n-a\n");
        assert!(Change::wanted("a", Some("a"), "a\r").text.starts_with("-a\n+a"));
        assert_eq!(Change::wanted("a", Some("x"), "").text, "-x\n+\n");
    }
}
