//! What Claude has written down to do, and how far it is.
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Nobody reads more than that.
const MOST: usize = 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    #[default]
    Waits,
    Now,
    Done,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Task {
    /// Until it has been told, the call that has made it.
    id: String,
    pub name: String,
    /// The same while it is being done.
    doing: String,
    pub stage: Stage,
}
impl Task {
    pub fn doing(&self) -> &str {
        if self.doing.is_empty() {
            &self.name
        } else {
            &self.doing
        }
    }
}
/// What has become of the list.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Add(Task),
    /// What a call has made is known by this name from now on.
    Named(String, String),
    /// Only what is told is different.
    Change {
        id: String,
        name: Option<String>,
        doing: Option<String>,
        stage: Option<Stage>,
    },
    Gone(String),
    /// All of it anew.
    All(Vec<Task>),
}

fn stage(v: &Value) -> Option<Stage> {
    Some(match v.as_str()? {
        "pending" => Stage::Waits,
        "in_progress" => Stage::Now,
        "completed" => Stage::Done,
        _ => return None,
    })
}
/// Whether this tool only keeps the list, or looks for other tools: nothing one would call a step.
pub fn quiet(tool: &str) -> bool {
    matches!(tool, "TaskCreate" | "TaskUpdate" | "TaskList" | "TaskGet" | "TodoWrite" | "ToolSearch")
}
/// What a call does to the list.
pub fn called(tool: &str, call: &str, input: &Value) -> Option<News> {
    let of = |v: &Value, k: &str| v[k].as_str().filter(|s| !s.trim().is_empty()).map(str::to_string);
    match tool {
        "TaskCreate" => Some(News::Add(Task { id: call.into(), name: of(input, "subject")?, doing: of(input, "activeForm").unwrap_or_default(), stage: Stage::Waits })),
        "TaskUpdate" => {
            let id = of(input, "taskId")?;
            Some(if input["status"] == "deleted" { News::Gone(id) } else { News::Change { id, name: of(input, "subject"), doing: of(input, "activeForm"), stage: stage(&input["status"]) } })
        }
        "TodoWrite" => {
            let one =
                |(n, t): (usize, &Value)| Some(Task { id: n.to_string(), name: of(t, "content")?, doing: of(t, "activeForm").unwrap_or_default(), stage: stage(&t["status"]).unwrap_or_default() });
            Some(News::All(input["todos"].as_array()?.iter().enumerate().filter_map(one).collect()))
        }
        _ => None,
    }
}
/// The answer to a call that has made a task.
pub fn answered(call: &str, result: &Value) -> Option<News> {
    Some(News::Named(call.into(), result["task"]["id"].as_str()?.into()))
}

/// `false` if nothing is different.
pub fn take(all: &mut Vec<Task>, news: News) -> bool {
    let was = all.clone();
    match news {
        News::Add(t) if all.len() < MOST => all.push(t),
        News::Add(_) => {}
        News::Named(call, id) => {
            // Numbers begin anew in a new conversation, but none is there twice.
            if all.iter().any(|t| t.id == call) {
                all.retain(|t| t.id != id);
            }
            all.iter_mut().filter(|t| t.id == call).for_each(|t| t.id.clone_from(&id));
        }
        News::Change { id, name, doing, stage } => {
            if let Some(t) = all.iter_mut().find(|t| t.id == id) {
                if let Some(n) = name {
                    t.name = n;
                }
                if let Some(d) = doing {
                    t.doing = d;
                }
                t.stage = stage.unwrap_or(t.stage);
            }
        }
        News::Gone(id) => all.retain(|t| t.id != id),
        News::All(mut now) => {
            now.truncate(MOST);
            *all = now;
        }
    }
    *all != was
}
pub fn over(all: &[Task]) -> bool {
    all.iter().all(|t| t.stage == Stage::Done)
}
/// Which one it is at, counted from one, and how many there are.
pub fn now(all: &[Task]) -> Option<(usize, usize, &Task)> {
    let t = all.iter().find(|t| t.stage == Stage::Now)?;
    Some((1 + all.iter().filter(|t| t.stage == Stage::Done).count(), all.len(), t))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_list_goes_on_step_by_step() {
        let mut all = vec![];
        let mut call = |tool: &str, id: &str, v: Value| take(&mut all, called(tool, id, &v).unwrap());
        assert!(call("TaskCreate", "x", json!({"subject": "Read", "activeForm": "Reading"})) && call("TaskCreate", "y", json!({"subject": "Write"})));
        take(&mut all, answered("x", &json!({"task": {"id": "1"}})).unwrap());
        take(&mut all, answered("y", &json!({"task": {"id": "2"}})).unwrap());
        assert_eq!(now(&all), None);
        let mut call = |v: Value| take(&mut all, called("TaskUpdate", "z", &v).unwrap());
        assert!(call(json!({"taskId": "1", "status": "in_progress"})) && !call(json!({"taskId": "1", "status": "in_progress"})) && !call(json!({"taskId": "9", "status": "completed"})));
        assert_eq!(now(&all).map(|(n, of, t)| (n, of, t.doing())), Some((1, 2, "Reading")));
        take(&mut all, called("TaskUpdate", "z", &json!({"taskId": "1", "status": "completed"})).unwrap());
        take(&mut all, called("TaskUpdate", "z", &json!({"taskId": "2", "status": "in_progress", "subject": "Write it"})).unwrap());
        assert_eq!(now(&all).map(|(n, of, t)| (n, of, t.doing())), Some((2, 2, "Write it")));
        assert!(!over(&all));
        take(&mut all, called("TaskUpdate", "z", &json!({"taskId": "2", "status": "deleted"})).unwrap());
        assert!(all.len() == 1 && over(&all));
    }
    #[test]
    fn the_older_way_tells_all_at_once() {
        let mut all = vec![];
        let v = json!({"todos": [{"content": "A", "status": "completed", "activeForm": "Doing A"}, {"content": "B", "status": "in_progress", "activeForm": "Doing B"}, {"status": "pending"}]});
        assert!(take(&mut all, called("TodoWrite", "x", &v).unwrap()));
        assert_eq!(now(&all).map(|(n, of, t)| (n, of, t.doing())), Some((2, 2, "Doing B")));
        assert!(take(&mut all, called("TodoWrite", "x", &json!({"todos": []})).unwrap()) && all.is_empty());
        assert!(called("TodoWrite", "x", &json!({})).is_none() && called("Read", "x", &v).is_none());
        for n in 0..200 {
            take(&mut all, called("TaskCreate", &n.to_string(), &json!({"subject": "x"})).unwrap());
        }
        assert_eq!(all.len(), MOST);
    }
}
