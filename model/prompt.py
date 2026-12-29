"""What Narai sends a model, read out of the app's own source so the two cannot drift.

The instruction text and the action list are taken from the Rust files. The few lines of Rust that
are rewritten here (the message and the reply's JSON schema) are pinned by a hash.
"""

import datetime
import hashlib
import json
import pathlib
import re

SRC = pathlib.Path(__file__).resolve().parent.parent / "apps/desktop/src-tauri/src"

# Update after checking that message(), schema() and get_today() still match what is written below.
PINNED = "5f0d0b9d4c43fece"

MAX_CHANGES = 20


def _between(text, start, end):
    a = text.index(start)
    return text[a : text.index(end, a)]


def _sources():
    prompt = (SRC / "prompt.rs").read_text(encoding="utf-8").replace("\r\n", "\n")
    actions = (SRC / "actions.rs").read_text(encoding="utf-8").replace("\r\n", "\n")
    return prompt, actions


def shape():
    """Hash of the Rust that this file and score.py copy by hand."""
    prompt, actions = _sources()
    parts = [
        _between(prompt, "pub const MAX_CHANGES", "const MAX_QUESTION"),
        _between(prompt, "pub fn message(", "#[derive(Debug)]\npub struct Reply"),
        _between(prompt, "pub fn parse(", "#[cfg(test)]"),
        _between(actions, "pub enum Action {", "#[derive(Debug)]\npub struct Answer"),
        _between(actions, "pub fn get_today(", "fn add("),
    ]
    return hashlib.sha256("\0".join(parts).encode()).hexdigest()[:16]


def check_shape():
    got = shape()
    if got != PINNED:
        raise SystemExit(
            f"prompt.rs or actions.rs changed shape ({got}, expected {PINNED}). "
            "Check model/prompt.py and model/score.py against them, then update PINNED."
        )


def actions():
    """actions::schemas() without get_today, read from actions.rs."""
    source = _sources()[1]
    body = _between(source, "pub fn schemas() -> Value {", "/// What one change of a list")
    array = body[body.index("json!([") : body.rindex("])") + 2].replace("json!", "").replace("&[", "[")
    limit = lambda name: int(re.search(rf"const {name}: usize = (\d+);", source)[1])
    text = lambda about: {"type": "string", "description": about}
    env = {
        "__builtins__": {},
        "one": lambda name, about, fields, required: {
            "name": name,
            "description": about,
            "schema": {"type": "object", "properties": fields, "required": required, "additionalProperties": False},
        },
        "text": text,
        "flag": lambda about: {"type": "boolean", "description": about},
        "minutes": lambda about: {"type": "integer", "minimum": 1, "maximum": 600, "description": about},
        "task": lambda: text("The name of the task, or a part of it."),
        "in_bucket": lambda: text("The list the task is in, to tell two tasks apart."),
        "MAX_STEPS": limit("MAX_STEPS"),
    }
    return [a for a in eval(array, env) if a["name"] != "get_today"]


def compact(value):
    # serde_json writes keys in order and no spaces.
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"), sort_keys=True)


def instructions():
    source = _sources()[0]
    literal = re.search(r'pub fn instructions\(\) -> String \{\s*format!\(\s*"(.*?)",\s*changes\(\)', source, re.S)
    if not literal:
        raise SystemExit("prompt.rs: instructions() is not where prompt.py looks for it.")
    escapes = {"n": "\n", '"': '"', "\\": "\\"}
    out = re.sub(r"\\(\n\s*|.)", lambda m: "" if m[1][0] == "\n" else escapes[m[1]], literal[1])
    listed = "".join(compact(a) + "\n" for a in actions())
    braces = {"{{": "{", "}}": "}", "{MAX_CHANGES}": str(MAX_CHANGES), "{}": listed}
    return re.sub(r"\{\{|\}\}|\{MAX_CHANGES\}|\{\}", lambda m: braces[m[0]], out)


def message(today, sentence, earlier=()):
    date = datetime.date.fromisoformat(today["date"])
    days = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"]
    out = f"Today is {days[date.weekday()]} {date}.\nToday's tasks, habits and counters, as data:\n{compact(today)}\n"
    for said, asked in earlier:
        out += f"\nThe person typed: {said}\nYou asked: {asked}"
    lead = "They answered" if earlier else "The person typed"
    return out + f"\n{lead}: {sentence}\n"


def schema():
    variants = []
    for a in actions():
        fields = {"action": {"const": a["name"]}}
        for name, field in a["schema"]["properties"].items():
            fields[name] = {k: v for k, v in field.items() if k not in ("minimum", "maximum", "maxItems")}
        variants.append(
            {"type": "object", "properties": fields, "required": ["action", *a["schema"]["required"]], "additionalProperties": False}
        )
    return {
        "type": "object",
        "properties": {
            "changes": {"type": "array", "items": {"anyOf": variants}},
            "question": {"type": ["string", "null"]},
        },
        "required": ["changes", "question"],
        "additionalProperties": False,
    }
