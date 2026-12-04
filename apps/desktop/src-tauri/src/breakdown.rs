//! Suggesting first steps for a task with a small language model running on this PC (Ollama).
//!
//! The model only suggests. Nothing reaches the vault until the user has read, edited and
//! accepted the steps, so a bad suggestion costs a glance, never a file.

use std::time::Duration;

use serde_json::{Value, json};

/// Breaking a large task into steps small enough to start is a core skill in CBT for adult ADHD
/// (Safren et al., 2010); the prompt asks for exactly that, and for a first step too small to skip.
const SYSTEM: &str = "You help people with ADHD start tasks. Break the task into 3 to 5 tiny \
first steps. Each step starts with a verb, takes under five minutes, is concrete and physical \
where possible, and has at most 8 words. The first step must be so small it feels silly to skip. \
Reply only with the steps.";

/// The body for Ollama's `/api/generate`, asking for `{"steps": [...]}` via a JSON schema.
pub fn request(model: &str, task: &str) -> String {
    json!({
        "model": model,
        "system": SYSTEM,
        "prompt": format!("Task: {task}"),
        "stream": false,
        "format": {
            "type": "object",
            "properties": { "steps": { "type": "array", "items": { "type": "string" } } },
            "required": ["steps"]
        },
        "options": { "temperature": 0.3 }
    })
    .to_string()
}

/// Read Ollama's reply into 1-5 clean, single-line steps: no numbering or bullets, no repeats.
pub fn parse_steps(body: &str) -> Result<Vec<String>, String> {
    let unclear = || "The model's answer didn't read as a list of steps. Try again.".to_string();
    let reply: Value = serde_json::from_str(body).map_err(|_| unclear())?;
    let answer: Value = serde_json::from_str(reply["response"].as_str().unwrap_or_default())
        .map_err(|_| unclear())?;
    let mut steps: Vec<String> = Vec::new();
    for raw in answer["steps"].as_array().ok_or_else(unclear)? {
        let text = raw
            .as_str()
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let text = strip_marker(&text).trim().to_string();
        if !text.is_empty() && !steps.iter().any(|s| s.eq_ignore_ascii_case(&text)) {
            steps.push(text);
        }
    }
    steps.truncate(5);
    if steps.is_empty() {
        Err(unclear())
    } else {
        Ok(steps)
    }
}

/// Drop a list marker the model added (`1.`, `2)`, `-`, `*`, `•`), but keep a number that is
/// part of the step, as in "3 deep breaths".
fn strip_marker(text: &str) -> &str {
    let digits = text.trim_start_matches(|c: char| c.is_ascii_digit());
    let numbered =
        digits.len() < text.len() && (digits.starts_with(". ") || digits.starts_with(") "));
    if numbered {
        return &digits[2..];
    }
    ["- ", "* ", "• "]
        .iter()
        .find_map(|m| text.strip_prefix(m))
        .unwrap_or(text)
}

/// Ask the local model. Blocking, so callers run it off the main thread.
pub fn suggest(url: &str, model: &str, task: &str) -> Result<Vec<String>, String> {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(90)))
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let reply = agent
        .post(format!("{url}/api/generate"))
        .header("Content-Type", "application/json")
        .send(request(model, task));
    let mut reply = match reply {
        Ok(reply) => reply,
        Err(ureq::Error::StatusCode(404)) => {
            return Err(format!(
                "The model {model} isn't downloaded yet. In a terminal, run: ollama pull {model}"
            ));
        }
        Err(ureq::Error::Timeout(_)) => {
            return Err(
                "The model took too long. A smaller one (like llama3.2:1b) answers faster.".into(),
            );
        }
        Err(_) => {
            return Err(format!(
                "Narai can't reach a local model at {url}. Install Ollama from ollama.com, then run: ollama pull {model}"
            ));
        }
    };
    let body = reply
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    parse_steps(&body)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(steps: Value) -> String {
        json!({ "model": "m", "response": json!({ "steps": steps }).to_string(), "done": true })
            .to_string()
    }

    #[test]
    fn parse_steps_cleans_numbering_bullets_spacing_and_repeats_and_keeps_at_most_five() {
        let body = reply(json!([
            "1. Open the  doc",
            "- Write\none sentence",
            "open the doc",
            "* Pick a title",
            "",
            "2) Save it",
            "3 deep breaths",
            "Stretch"
        ]));
        assert_eq!(
            parse_steps(&body).unwrap(),
            vec![
                "Open the doc",
                "Write one sentence",
                "Pick a title",
                "Save it",
                "3 deep breaths"
            ]
        );
    }

    #[test]
    fn parse_steps_refuses_answers_that_are_not_a_list_of_steps() {
        assert!(parse_steps("not json").is_err());
        assert!(parse_steps(&json!({ "response": "Sure! Here you go" }).to_string()).is_err());
        assert!(parse_steps(&reply(json!([]))).is_err());
    }

    #[test]
    fn request_asks_for_a_json_list_without_streaming() {
        let body: Value = serde_json::from_str(&request("llama3.2:1b", "Write essay")).unwrap();
        assert_eq!(body["model"], "llama3.2:1b");
        assert_eq!(body["stream"], false);
        assert_eq!(body["prompt"], "Task: Write essay");
        assert_eq!(body["format"]["required"][0], "steps");
    }
}
