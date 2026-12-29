//! Validated Claude Code questions. Keep the original tool input intact for updatedInput.
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
pub struct OptionLabel {
    pub label: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub question: String,
    pub options: Vec<OptionLabel>,
    #[serde(default)]
    pub multi_select: bool,
    #[serde(skip)]
    selected: Vec<usize>,
}

impl Question {
    pub fn selected(&self, index: usize) -> bool {
        self.selected.contains(&index)
    }
}

pub struct Questions {
    input: Value,
    pub items: Vec<Question>,
}

impl Questions {
    pub fn parse(input: &Value) -> Option<Self> {
        let items: Vec<Question> = serde_json::from_value(input.get("questions")?.clone()).ok()?;
        if !(1..=4).contains(&items.len()) || input.get("answers").is_some() {
            return None;
        }
        for (index, item) in items.iter().enumerate() {
            if item.question.trim().is_empty()
                || items[..index].iter().any(|q| q.question == item.question)
                || !(2..=4).contains(&item.options.len())
                || item.options.iter().enumerate().any(|(i, o)| {
                    o.label.trim().is_empty() || item.options[..i].iter().any(|prev| prev.label == o.label)
                })
            {
                return None;
            }
        }
        Some(Self { input: input.clone(), items })
    }

    pub fn choose(&mut self, question: usize, index: usize) {
        let Some(item) = self.items.get_mut(question).filter(|item| index < item.options.len()) else { return };
        if !item.multi_select {
            item.selected.clear();
        }
        if item.selected(index) {
            item.selected.retain(|&i| i != index);
        } else {
            item.selected.push(index);
        }
    }

    pub fn ready(&self) -> bool {
        self.items.iter().all(|item| !item.selected.is_empty())
    }

    pub fn answered(&self) -> Option<Value> {
        if !self.ready() {
            return None;
        }
        let mut input = self.input.clone();
        let mut answers = json!({});
        for item in &self.items {
            let labels: Vec<_> = item.selected.iter().map(|&i| item.options[i].label.as_str()).collect();
            answers[&item.question] = json!(labels.join(", "));
        }
        input["answers"] = answers;
        Some(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::protocol::{Decision, EventKind, Reply, hook_output};

    #[test]
    fn a_complete_form_preserves_input_and_answers_each_question() {
        let input = json!({"extra":42, "questions":[
            {"question":"Where?", "header":"Place", "options":[{"label":"A"},{"label":"B"}]},
            {"question":"What?", "multiSelect":true, "options":[{"label":"X"},{"label":"Y"}]}
        ]});
        let mut form = Questions::parse(&input).unwrap();
        form.choose(0, 0);
        form.choose(0, 1);
        form.choose(1, 5);
        assert!(form.answered().is_none());
        form.choose(1, 0);
        form.choose(1, 1);
        form.choose(1, 1);
        assert_eq!(form.answered().unwrap()["answers"]["What?"], "X");
        form.choose(1, 1);
        let reply = Reply { decision: Decision::Allow, updated_input: form.answered(), ..Reply::default() };
        let wire = Reply::parse(&reply.line());
        let out: Value = serde_json::from_str(&hook_output(EventKind::PreToolUse, &wire).unwrap()).unwrap();
        let result = &out["hookSpecificOutput"];
        assert_eq!(result["permissionDecision"], "allow");
        assert_eq!(result["updatedInput"]["answers"], json!({"Where?":"B","What?":"X, Y"}));
        assert_eq!(result["updatedInput"]["questions"], input["questions"]);
        assert_eq!(result["updatedInput"]["extra"], 42);
        assert!(hook_output(EventKind::PreToolUse, &Reply::pass()).is_none());
    }

    #[test]
    fn ambiguous_or_empty_questions_go_back_to_claude() {
        assert!(Questions::parse(&json!({"questions":[]})).is_none());
        let question = json!({"question":"Where?", "options":[{"label":"A"},{"label":"B"}]});
        assert!(Questions::parse(&json!({"questions":[question,question]})).is_none());
    }
}
