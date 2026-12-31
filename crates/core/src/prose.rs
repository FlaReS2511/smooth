//! The words of an answer, written in simple Markdown: what they look like, and where they lead to. Half an answer is read as if it went on
//! as it has begun, so nothing that is shown already looks different a moment later.
use crate::chat::pieces;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
}
/// Where a click leads.
#[derive(Clone, Debug, PartialEq)]
pub enum Goal {
    /// An address that begins with http:// or https://, nothing else.
    Web(String),
    /// What may be the name of a file. Only who looks into the folder can tell.
    File(String),
}
/// A part of a block that is not like the rest. Counted in bytes of what is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub from: usize,
    pub to: usize,
    pub look: Look,
    pub goal: Option<Goal>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Words,
    Head(u8),
    /// With the sign in front of it. Without one it goes on with the item above.
    Item(String),
    Quote,
    /// A row of a table; `true` for the one on top.
    Row(bool),
    /// A line across.
    Line,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub kind: Kind,
    /// How far an item is moved in.
    pub deep: u8,
    /// There is an empty line before it.
    pub gap: bool,
    /// What is shown, without the signs of Markdown.
    pub text: String,
    pub runs: Vec<Run>,
    /// Where it begins and ends in the answer.
    pub from: usize,
    pub to: usize,
    /// Places in the answer and in `text` from where on both go on alike.
    spots: Vec<(usize, usize)>,
}
impl Block {
    /// Where a place of the answer is in `text`.
    fn place(&self, at: usize) -> usize {
        let i = self.spots.partition_point(|s| s.0 <= at);
        let end = self.spots.get(i).map_or(self.text.len(), |s| s.1);
        i.checked_sub(1).map_or(0, |i| (self.spots[i].1 + at - self.spots[i].0).min(end))
    }
    fn put(&mut self, at: usize, s: &str, look: Look, goal: Option<&Goal>) {
        let from = self.text.len();
        if self.spots.last().is_none_or(|p| at.wrapping_sub(p.0) != from - p.1) {
            self.spots.push((at, from));
        }
        self.text.push_str(s);
        if look == Look::default() && goal.is_none() {
            return;
        }
        match self.runs.last_mut() {
            Some(r) if r.to == from && r.look == look && r.goal.as_ref() == goal => r.to = self.text.len(),
            _ => self.runs.push(Run { from, to: self.text.len(), look, goal: goal.cloned() }),
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Prose {
    pub blocks: Vec<Block>,
    /// From here on it cannot be told yet what it is going to be, so it is not shown.
    pub held: Option<usize>,
}
impl Prose {
    /// The first thing that is not from before that place of the answer: its block, and where in its text.
    pub fn since(&self, at: usize) -> Option<(usize, usize)> {
        let new = |b: &Block| if b.kind == Kind::Line { (b.from >= at).then_some(0) } else { Some(b.place(at)).filter(|p| b.to > at && *p < b.text.len()) };
        self.blocks.iter().enumerate().find_map(|(i, b)| Some((i, new(b)?)))
    }
}
/// How much of the words up to there was shown while they were being written.
pub fn settled(text: &str, at: usize) -> usize {
    text.get(..at).and_then(|t| read(t, true).held).unwrap_or(at)
}

/// An address that may be opened.
fn web(url: &str) -> bool {
    let host = url.strip_prefix("https://").or(url.strip_prefix("http://"));
    host.is_some_and(|h| h.starts_with(|c: char| c.is_alphanumeric() || c == '[')) && !url.contains(|c: char| c.is_whitespace() || c.is_control() || "\"<>`\\".contains(c))
}
/// The name of a file without the line behind it, as in `main.rs:12`. `None` for what cannot be one below the folder. Nothing here is on
/// another computer: only looking for it there would already tell that one who the user is.
pub fn file_name(s: &str) -> Option<&str> {
    let mut name = s.trim();
    for _ in 0..2 {
        if let Some((n, _)) = name.rsplit_once(':').filter(|p| !p.1.is_empty() && p.1.bytes().all(|b| b.is_ascii_digit())) {
            name = n;
        }
    }
    let drive = name.len() > 2 && name.as_bytes()[0].is_ascii_alphabetic() && name.as_bytes()[1] == b':' && matches!(name.as_bytes()[2], b'\\' | b'/');
    let rest = if drive { &name[2..] } else { name };
    let bad = |c: char| c.is_control() || ":*?\"<>|".contains(c);
    let far = !drive && rest.starts_with(['\\', '/']) || rest.starts_with(r"\\") || rest.starts_with("//");
    (!name.is_empty() && name.len() <= 250 && !far && !rest.contains(bad) && rest.split(['/', '\\']).all(|p| p != "..")).then_some(name)
}
/// Whether it ends like a file.
fn has_ending(name: &str) -> bool {
    let last = name.rsplit(['/', '\\']).next().unwrap_or(name);
    last.rsplit_once('.').is_some_and(|(_, e)| (1..=10).contains(&e.len()) && e.starts_with(|c: char| c.is_ascii_alphabetic()) && e.bytes().all(|b| b.is_ascii_alphanumeric()))
}
/// The files an answer may be talking about.
pub fn files(answer: &str) -> Vec<String> {
    let words = pieces(answer).into_iter().filter(|p| p.code.is_none());
    let runs = words.flat_map(|p| read(p.text, false).blocks).flat_map(|b| b.runs);
    runs.filter_map(|r| if let Some(Goal::File(f)) = r.goal { Some(f) } else { None }).collect()
}

/// What a line begins with, and where the rest of it begins.
fn begin(line: &str) -> (Kind, usize) {
    let t = line.trim_start();
    let pad = line.len() - t.len();
    let signs = t.bytes().take_while(|b| *b == b'#').count();
    if (1..=6).contains(&signs) && t[signs..].starts_with(' ') {
        return (Kind::Head(signs as u8), pad + signs + 1);
    }
    let bare: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    if bare.len() >= 3 && ["-", "*", "_"].iter().any(|s| bare.trim_matches(|c| s.starts_with(c)).is_empty()) {
        return (Kind::Line, line.len());
    }
    if t.starts_with('|') {
        return (Kind::Row(false), pad);
    }
    if let Some(q) = t.strip_prefix('>') {
        return (Kind::Quote, line.len() - q.trim_start().len());
    }
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    let (sign, n) = match t.chars().next() {
        Some(c @ ('-' | '*' | '+' | '•')) => ("•".to_string(), c.len_utf8()),
        _ if (1..=3).contains(&digits) && t[digits..].starts_with(['.', ')']) => (format!("{}.", &t[..digits]), digits + 1),
        _ => return (Kind::Words, pad),
    };
    let Some(rest) = t[n..].strip_prefix([' ', '\t']) else { return (Kind::Words, pad) };
    for (mark, sign) in [("[ ] ", "☐"), ("[x] ", "☑"), ("[X] ", "☑")] {
        if rest.starts_with(mark) {
            return (Kind::Item(sign.into()), pad + n + 1 + mark.len());
        }
    }
    (Kind::Item(sign), pad + n + 1)
}
/// A line of which nobody knows yet what it is going to be.
fn vague(line: &str) -> bool {
    let t = line.trim();
    let digits = t.trim_start_matches(|c: char| c.is_ascii_digit());
    !t.is_empty() && (t.bytes().all(|b| b"-*_+#>`~|: ".contains(&b)) || t.len() <= 4 && matches!(digits, "" | "." | ")") || matches!(t, "- [" | "- [ " | "- [ ]" | "- [x" | "- [x]" | "•"))
}

/// `open`: more of it may come.
pub fn read(src: &str, open: bool) -> Prose {
    let mut all = Prose::default();
    let blocks = &mut all.blocks;
    let (mut at, mut gap) = (0, false);
    // How far in the items above are.
    let mut steps: Vec<usize> = vec![];
    for raw in src.split_inclusive('\n') {
        let (from, line) = (at, raw.trim_end_matches(['\n', '\r']));
        at += raw.len();
        let end = from + line.len();
        if line.trim().is_empty() {
            gap = true;
            continue;
        }
        if open && at == src.len() && !raw.ends_with('\n') && vague(line) {
            all.held = Some(from);
            break;
        }
        let pad = line.len() - line.trim_start().len();
        let (kind, skip) = begin(line);
        let mut new = Block { kind, deep: 0, gap: std::mem::take(&mut gap), text: String::new(), runs: vec![], from: from + skip, to: end, spots: vec![] };
        match (&new.kind, blocks.last_mut()) {
            (Kind::Item(_), _) => {
                steps.retain(|s| *s < pad);
                new.deep = steps.len().min(4) as u8;
                steps.push(pad);
            }
            // The same paragraph, or the same item.
            (Kind::Words, Some(b)) if !new.gap && (b.kind == Kind::Words || pad > 0 && matches!(b.kind, Kind::Item(_))) => {
                b.to = end;
                continue;
            }
            (Kind::Words, Some(b)) if pad >= 2 && matches!(b.kind, Kind::Item(_)) => (new.kind, new.deep) = (Kind::Item(String::new()), b.deep),
            (Kind::Row(_), above) => {
                if line.bytes().all(|b| b"|-: \t".contains(&b)) {
                    if let Some(Block { kind: Kind::Row(top), .. }) = above {
                        *top = true;
                    }
                    continue;
                }
            }
            _ => steps.clear(),
        }
        blocks.push(new);
    }
    let last = blocks.len().saturating_sub(1);
    let held = all.held;
    for (i, b) in blocks.iter_mut().enumerate() {
        let open = open && held.is_none() && i == last && b.to == src.len();
        let mut w = Writer { src, open, held: None, b };
        if let Kind::Row(_) = w.b.kind {
            w.row();
        } else if w.b.kind != Kind::Line {
            w.words(w.b.from, w.b.to, Look::default(), None);
        }
        if let Some(h) = w.held {
            all.held = Some(h);
        }
    }
    all.blocks.retain(|b| !b.text.is_empty() || b.kind == Kind::Line);
    all
}

/// Where its words are, its goal, and where all of it ends.
type Link = ((usize, usize), Option<Goal>, usize);

/// Writes down what a block shows.
struct Writer<'a> {
    src: &'a str,
    /// More may come behind the end of the block.
    open: bool,
    held: Option<usize>,
    b: &'a mut Block,
}
impl Writer<'_> {
    fn row(&mut self) {
        let (mut from, to) = (self.b.from + 1, self.b.to);
        while from < to && self.held.is_none() {
            let mut before = ' ';
            let bar = self.src[from..to].char_indices().find(|(_, c)| std::mem::replace(&mut before, *c) != '\\' && *c == '|');
            let end = bar.map_or(to, |b| from + b.0);
            let cell = &self.src[from..end];
            let at = from + cell.len() - cell.trim_start().len();
            if !cell.trim().is_empty() {
                if !self.b.text.is_empty() {
                    self.b.put(at, "  ·  ", Look::default(), None);
                }
                self.words(at, at + cell.trim().len(), Look::default(), None);
            }
            from = end + 1;
        }
    }
    /// Where a run of `n` signs is that ends what such a run has begun.
    fn close(&self, sign: char, n: usize, from: usize, to: usize) -> Option<usize> {
        let s = self.src;
        let mut i = from;
        while i < to {
            let c = s[i..].chars().next()?;
            let long = s[i..to].chars().take_while(|x| *x == c).count();
            match c {
                '\\' => i += 1 + s[i + 1..to].chars().next().map_or(0, char::len_utf8),
                '`' if sign != '`' => {
                    let ends = self.close('`', long, i + long, to);
                    i = ends.unwrap_or(i) + long;
                }
                c if c == sign => {
                    let fits = if c == '`' { long == n } else { long == n || long == 3 };
                    let left = s[..i].chars().next_back().is_some_and(|p| !p.is_whitespace());
                    let right = c != '_' || !s[i + long..to].starts_with(|n: char| n.is_alphanumeric());
                    if fits && i > from && (c == '`' || left && right) {
                        return Some(i + long - n);
                    }
                    i += long;
                }
                c => i += c.len_utf8(),
            }
        }
        None
    }
    /// The place of the bracket that closes the one before `from`.
    fn bracket(&self, (opens, closes): (char, char), from: usize, to: usize) -> Option<usize> {
        let mut deep = 0;
        for (i, c) in self.src[from..to].char_indices() {
            match c {
                '\n' => return None,
                c if c == opens => deep += 1,
                c if c == closes && deep == 0 => return Some(from + i),
                c if c == closes => deep -= 1,
                _ => {}
            }
        }
        None
    }
    /// A link that begins at `at`. `Err(true)` if that is still to be seen.
    fn link(&self, at: usize, to: usize) -> Result<Link, bool> {
        let more = |from: usize| self.open && to == self.b.to && !self.src[from..to].contains('\n') && to - at < 600;
        let words = at + 1;
        let end = self.bracket(('[', ']'), words, to).ok_or(more(words))?;
        if end + 1 == to {
            return Err(more(end));
        }
        if !self.src[end + 1..to].starts_with('(') {
            return Err(false);
        }
        let close = self.bracket(('(', ')'), end + 2, to).ok_or(more(end))?;
        let goal = self.src[end + 2..close].trim();
        // Behind the address there may be a title.
        let goal = goal.split_once(" \"").map_or(goal, |g| g.0).trim_matches(['<', '>']);
        let goal = if web(goal) { Some(Goal::Web(goal.into())) } else { file_name(goal).map(|f| Goal::File(f.into())) };
        Ok(((words, end), goal, close + 1))
    }
    fn words(&mut self, from: usize, to: usize, look: Look, goal: Option<&Goal>) {
        let s = self.src;
        let mut i = from;
        // Whether a name or an address could begin here.
        let mut edge = true;
        while i < to && self.held.is_none() {
            let rest = &s[i..to];
            let Some(c) = rest.chars().next() else { return };
            let ends = self.open && to == self.b.to;
            let was_edge = std::mem::replace(&mut edge, !c.is_alphanumeric() && !"/\\._-@".contains(c));
            match c {
                '\r' => i += 1,
                '\n' => {
                    self.b.put(i, "\n", look, goal);
                    i += rest.len() - rest[1..].trim_start_matches([' ', '\t']).len();
                }
                '\\' if rest[1..].starts_with(['*', '_', '`', '[', ']', '#', '|', '~', '>']) => {
                    self.b.put(i + 1, &rest[1..2], look, goal);
                    i += 2;
                }
                '`' => {
                    let n = rest.bytes().take_while(|b| *b == b'`').count();
                    let code = Look { code: true, ..look };
                    if let Some(end) = self.close('`', n, i + n, to) {
                        let mut at = i + n;
                        let mut inside = &s[at..end];
                        if let Some(t) = inside.strip_prefix(' ').and_then(|t| t.strip_suffix(' ')).filter(|t| !t.trim().is_empty()) {
                            (inside, at) = (t, at + 1);
                        }
                        let file = file_name(inside).filter(|f| has_ending(f) || f.contains(['/', '\\'])).map(|f| Goal::File(f.into()));
                        self.b.put(at, inside, code, goal.or(file.as_ref()));
                        i = end + n;
                    } else if ends && rest.len() == n {
                        self.held = Some(i);
                    } else if ends {
                        let shown = rest[n..].trim_end_matches('`');
                        self.b.put(i + n, shown, code, goal);
                        self.held = (shown.len() < rest.len() - n).then_some(i);
                        i = to;
                    } else {
                        self.b.put(i, &rest[..n], look, goal);
                        i += n;
                    }
                }
                '*' | '_' => {
                    let n = rest.chars().take_while(|x| *x == c).count();
                    let next = rest[n..].chars().next();
                    let before = s[..i].chars().next_back().filter(|_| i > self.b.from);
                    // What is bold already does not become it once more.
                    let again = n > 1 && look.bold || n != 2 && look.italic;
                    let begins = n <= 3 && !again && next.is_some_and(|x| !x.is_whitespace()) && (c == '*' && n > 1 || !before.is_some_and(char::is_alphanumeric));
                    let inside = Look { bold: look.bold || n > 1, italic: look.italic || n != 2, ..look };
                    if let Some(end) = begins.then(|| self.close(c, n, i + n, to)).flatten() {
                        self.words(i + n, end, inside, goal);
                        i = end + n;
                    } else if ends && next.is_none() {
                        self.held = Some(i);
                    } else if ends && begins && (n > 1 || next.is_some_and(char::is_alphabetic)) && !rest.contains('\n') {
                        // It will be closed one day. What may be a part of that is not shown.
                        let shown = rest.trim_end_matches(c);
                        if shown.len() < rest.len() {
                            self.open = false;
                            self.words(i + n, i + shown.len(), inside, goal);
                            self.held = Some(i + shown.len());
                        } else {
                            self.words(i + n, to, inside, goal);
                        }
                        i = to;
                    } else {
                        self.b.put(i, &rest[..n], look, goal);
                        i += n;
                    }
                }
                '[' | '!' if goal.is_none() && (c == '[' || rest.starts_with("![")) => match self.link(i + (c == '!') as usize, to) {
                    Ok(((from, end), goal, next)) => {
                        self.words(from, end, look, goal.as_ref());
                        i = next;
                    }
                    Err(true) => self.held = Some(i),
                    Err(false) => {
                        self.b.put(i, &rest[..1], look, goal);
                        i += 1;
                    }
                },
                _ if goal.is_none() && (was_edge || c == '<') && ["http", "<http"].iter().any(|h| rest.starts_with(h)) && web(address(rest)) => {
                    let url = address(rest);
                    let skip = (c == '<') as usize;
                    // While it is written it leads nowhere.
                    let to_web = Goal::Web(url.into());
                    let whole = !(ends && skip + url.len() == rest.len());
                    self.b.put(i + skip, url, look, whole.then_some(&to_web));
                    i += skip + url.len();
                    i += (skip > 0 && s[i..to].starts_with('>')) as usize;
                }
                c if was_edge && goal.is_none() && c.is_alphanumeric() || was_edge && goal.is_none() && c == '.' => {
                    let word = rest.split(|c: char| c.is_whitespace() || c.is_control() || "\"'<>|*?()[]{},;`".contains(c)).next().unwrap_or(rest);
                    let word = word.trim_end_matches(['.', ':', '!', '_']);
                    match file_name(word).filter(|f| has_ending(f)) {
                        Some(f) => {
                            self.b.put(i, word, look, Some(&Goal::File(f.into())));
                            i += word.len();
                        }
                        None => {
                            self.b.put(i, &rest[..c.len_utf8()], look, goal);
                            i += c.len_utf8();
                        }
                    }
                }
                c => {
                    self.b.put(i, &rest[..c.len_utf8()], look, goal);
                    i += c.len_utf8();
                }
            }
        }
    }
}
/// The address at the beginning, without the signs that belong to the sentence around it.
fn address(s: &str) -> &str {
    let s = s.strip_prefix('<').unwrap_or(s);
    let mut url = s.split(|c: char| c.is_whitespace() || c.is_control() || "\"<>`*|\\".contains(c)).next().unwrap_or(s);
    loop {
        let shorter = url.trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '…']);
        let odd = |a: char, b: char| shorter.ends_with(b) && shorter.matches(b).count() > shorter.matches(a).count();
        let shorter = if odd('(', ')') || odd('[', ']') { &shorter[..shorter.len() - 1] } else { shorter };
        if shorter.len() == url.len() {
            return url;
        }
        url = shorter;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn runs(s: &str) -> Vec<(String, &'static str)> {
        let all = read(s, false).blocks.into_iter().flat_map(|b| b.runs.iter().map(|r| (b.text[r.from..r.to].to_string(), r.clone())).collect::<Vec<_>>());
        all.map(|(t, r)| {
            let k = match r {
                Run { goal: Some(Goal::Web(_)), .. } => "web",
                Run { goal: Some(Goal::File(_)), .. } => "file",
                Run { look: Look { bold: true, italic: true, .. }, .. } => "both",
                Run { look: Look { bold: true, .. }, .. } => "bold",
                Run { look: Look { italic: true, .. }, .. } => "italic",
                _ => "code",
            };
            (t, k)
        })
        .collect()
    }
    fn plain(s: &str, open: bool) -> String {
        read(s, open).blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>().join("/")
    }
    #[test]
    fn signs_become_looks() {
        let is = |s: &str, shown: &str, all: &[(&str, &'static str)]| {
            assert_eq!(plain(s, false), shown, "{s}");
            assert_eq!(runs(s), all.iter().map(|a| (a.0.to_string(), a.1)).collect::<Vec<_>>(), "{s}");
        };
        is("Sửa **trang cài đặt** xong", "Sửa trang cài đặt xong", &[("trang cài đặt", "bold")]);
        is("*nhẹ* và `mã code` ***cả hai***", "nhẹ và mã code cả hai", &[("nhẹ", "italic"), ("mã code", "code"), ("cả hai", "both")]);
        is("**a *b***", "a b", &[("a ", "bold"), ("b", "both")]);
        is("2 * 3 * 4, 2*3*4, a_b_c", "2 * 3 * 4, 2*3*4, a_b_c", &[]);
        is("**mở mãi", "**mở mãi", &[]);
        is(r"\*not\* `\*` x", "*not* \\* x", &[("\\*", "code")]);
        is("``a`b``", "a`b", &[("a`b", "code")]);
        is("`**x**`", "**x**", &[("**x**", "code")]);
    }
    #[test]
    fn only_the_web_and_files_below_the_folder_can_be_goals() {
        let goals = |s: &str| read(s, false).blocks.into_iter().flat_map(|b| b.runs).filter_map(|r| r.goal).collect::<Vec<_>>();
        let web = |u: &str| vec![Goal::Web(u.into())];
        let file = |u: &str| vec![Goal::File(u.into())];
        assert_eq!(goals("[đây](https://a.vn/x_(y))"), web("https://a.vn/x_(y)"));
        assert_eq!(goals("Xem https://a.vn/b_c?d=1."), web("https://a.vn/b_c?d=1"));
        assert_eq!(goals("(<http://a.vn>)"), web("http://a.vn"));
        assert_eq!(goals("(xem https://a.vn/x)"), web("https://a.vn/x"));
        assert_eq!(goals("mở `src/app.rs:12:3`"), file("src/app.rs"));
        assert_eq!(goals(r"mở `C:\Code\ghi chú\a.txt`"), file(r"C:\Code\ghi chú\a.txt"));
        assert_eq!(goals("sửa main_page.rs, rồi [đọc](docs/a.md)"), [file("main_page.rs"), file("docs/a.md")].concat());
        for s in [
            "[x](javascript:alert(1))",
            "[x](file:///C:/a.exe)",
            "[x](ms-settings:about)",
            r"`\\evil\share\a.txt`",
            "`//evil/share/a.txt`",
            "[x](//evil/a.txt)",
            "`../../a.txt`",
            r"`a\..\..\b.txt`",
            r"`\\?\C:\a.txt`",
            "`a.txt:hidden.exe`",
            "[x](https://)",
            "`cargo test`",
            "1.5 v2.1.195",
        ] {
            assert_eq!(goals(s), [], "{s}");
        }
        assert_eq!(plain("[x](javascript:alert(1))", false), "x");
        assert_eq!(files("`a.rs`\n```rust\nb.rs\n```\n[c](c.rs)"), ["a.rs", "c.rs"]);
    }
    #[test]
    fn lines_become_blocks() {
        let p = read("# Đầu\nmột\nhai\n\n- a\n  còn a\n  1. b\n- [x] c\n\nba\n---\n> lời\n| x | y |\n|---|---|\n| 1 | **2** |", false);
        let all: Vec<_> = p.blocks.iter().map(|b| (b.kind.clone(), b.deep, b.gap, b.text.as_str())).collect();
        let item = |s: &str| Kind::Item(s.into());
        assert_eq!(
            all,
            [
                (Kind::Head(1), 0, false, "Đầu"),
                (Kind::Words, 0, false, "một\nhai"),
                (item("•"), 0, true, "a\ncòn a"),
                (item("1."), 1, false, "b"),
                (item("☑"), 0, false, "c"),
                (Kind::Words, 0, true, "ba"),
                (Kind::Line, 0, false, ""),
                (Kind::Quote, 0, false, "lời"),
                (Kind::Row(true), 0, false, "x  ·  y"),
                (Kind::Row(false), 0, false, "1  ·  2"),
            ]
        );
        assert_eq!(plain("-not #no 1.5", false), "-not #no 1.5");
    }
    #[test]
    fn half_an_answer_looks_like_the_whole_one() {
        let whole = "## Đã xong\n\nMình sửa **ba chỗ** trong `src/cài đặt.rs` và *một chỗ* nữa:\n\n- Nút **Lưu**, xem [trang này](https://a.vn/b)\n- 2 * 3\n1. Chạy `cargo test`\n\n| Tên | Số |\n|---|---|\n| a | 1 |\nHết.";
        let end = read(whole, false);
        for (at, _) in whole.char_indices() {
            let p = read(&whole[..at], true);
            let n = p.blocks.len();
            for (i, (now, then)) in p.blocks.iter().zip(&end.blocks).enumerate() {
                assert!(then.text.starts_with(&now.text), "{:?} is not how {:?} begins", now.text, then.text);
                assert!(i + 1 == n || now.text == then.text);
                assert_eq!(std::mem::discriminant(&now.kind), std::mem::discriminant(&then.kind));
                for r in &now.runs {
                    let same = then.runs.iter().find(|t| t.from <= r.from && r.to <= t.to);
                    assert!(same.is_some_and(|t| t.look == r.look), "{r:?} in {:?}", then.text);
                }
            }
        }
        // Once it is certain that nothing comes, all is shown.
        assert_eq!((plain("a **", true), plain("a **", false)), ("a ".into(), "a **".into()));
        assert_eq!(plain("[a] b", true), "[a] b");
    }
    #[test]
    fn knows_what_is_new() {
        let t = "Mình **sửa xong** rồi\n\n- một\n- hai";
        let at = |s: &str| t.find(s).unwrap();
        let since = |n: usize| read(t, true).since(n);
        assert_eq!(since(0), Some((0, 0)));
        assert_eq!(since(at("xong")), Some((0, "Mình sửa ".len())));
        assert_eq!(since(at(" rồi")), Some((0, "Mình sửa xong".len())));
        assert_eq!(since(at("- một")), Some((1, 0)));
        assert_eq!(since(at("hai")), Some((2, 0)));
        assert_eq!(since(t.len()), None);
        // What was held back has not been seen yet.
        assert_eq!(settled("xem [đây](https", 15), 4);
        assert_eq!(settled("Đã xong", "Đã xong".len()), "Đã xong".len());
    }
    #[test]
    fn a_long_answer_is_read_in_no_time() {
        let t = "Một dòng **đậm** với `mã.rs` và [link](https://a.vn).\n- mục *nghiêng*\n".repeat(3000);
        let t0 = std::time::Instant::now();
        assert_eq!(read(&t, true).blocks.len(), 6000);
        assert!(t0.elapsed().as_millis() < 1500, "{:?}", t0.elapsed());
        // Signs that never end do not make it slow either.
        for s in ["*a ", "[a ", "`a ``", "**a _b "] {
            let t0 = std::time::Instant::now();
            read(&s.repeat(3000), true);
            assert!(t0.elapsed().as_millis() < 3000, "{s} {:?}", t0.elapsed());
        }
    }
}
