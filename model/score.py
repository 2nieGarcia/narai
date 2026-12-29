"""Score a local model on test.jsonl.

    python score.py http://127.0.0.1:8080 --out replies.jsonl

The server is a llama-server (or any OpenAI-compatible one) that takes a JSON schema.
"""

import argparse
import collections
import datetime
import difflib
import json
import pathlib
import re
import statistics
import time
import urllib.request

import prompt

HERE = pathlib.Path(__file__).resolve().parent
OUTCOMES = ["right", "wrong", "missed", "asked", "unreadable"]


# ---- reading a reply, as prompt::parse does ----

def fits(value, spec):
    kind = spec["type"]
    if kind == "string":
        return isinstance(value, str) and value in spec.get("enum", [value])
    if kind == "boolean":
        return isinstance(value, bool)
    if kind == "integer":
        return isinstance(value, int) and not isinstance(value, bool) and value >= 0
    if kind == "number":
        return isinstance(value, (int, float)) and not isinstance(value, bool)
    return isinstance(value, list) and all(isinstance(v, str) for v in value)


def parse(reply, actions):
    """(changes, question), or None when the app would call the reply unreadable."""
    decoder = json.JSONDecoder()
    found = None
    for hit in list(re.finditer(r"\{", reply or ""))[:50]:
        try:
            value = decoder.raw_decode(reply, hit.start())[0]
        except (ValueError, RecursionError):
            continue
        if isinstance(value, dict) and "changes" in value:
            found = value
            break
    if found is None or set(found) - {"changes", "question"}:
        return None
    changes, question = found["changes"], found.get("question")
    if not isinstance(changes, list) or len(changes) > prompt.MAX_CHANGES:
        return None
    if not isinstance(question, (str, type(None))):
        return None
    out = []
    for change in changes:
        if not isinstance(change, dict) or change.get("action") not in actions:
            return None
        spec = actions[change["action"]]["schema"]
        fields = {k: v for k, v in change.items() if k != "action" and v is not None}
        if set(change) - set(spec["properties"]) - {"action"} or set(spec["required"]) - set(fields):
            return None
        if not all(fits(v, spec["properties"][k]) for k, v in fields.items()):
            return None
        out.append({"action": change["action"], **fields})
    return out, (question or "").strip() or None


# ---- names and dates, as the app reads them ----

def fold(name):
    return " ".join(name.split()).lower()


def find_one(wanted, items, names):
    """keel_core::matching::find_one: the index of the one item meant, else None."""
    wanted = fold(wanted)
    if not wanted:
        return None
    for fit in (lambda n: n == wanted, lambda n: wanted in n):
        hits = [i for i, item in enumerate(items) if any(fit(fold(n)) for n in names(item))]
        if hits:
            return hits[0] if len(hits) == 1 else None
    return None


def find_bucket(day, wanted):
    every = ["Tasks", *day["buckets"]]
    for b in every:
        if b.lower() == wanted.strip().lower():
            return b
    i = find_one(wanted, every, lambda b: [b, b.rsplit("/", 1)[-1]])
    return None if i is None else every[i]


def due_word(word, today):
    """keel_core::dates::due_word."""
    word = word.strip().lower()
    today = datetime.date.fromisoformat(today)
    if re.fullmatch(r"\d{4}-\d{2}-\d{2}", word):
        try:
            return datetime.date.fromisoformat(word).isoformat()
        except ValueError:
            return None
    if word == "today":
        return today.isoformat()
    if word in ("tomorrow", "tmr"):
        return (today + datetime.timedelta(1)).isoformat()
    for i, name in enumerate(["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"]):
        if len(word) >= 3 and name.startswith(word):
            return (today + datetime.timedelta((i - today.weekday() - 1) % 7 + 1)).isoformat()
    return None


def clock(value):
    hit = re.fullmatch(r"\s*(\d{1,2}):(\d{2})\s*", value)
    if not hit or int(hit[1]) > 23 or int(hit[2]) > 59:
        return None
    return f"{int(hit[1]):02}:{hit[2]}"


class Refused(Exception):
    """The app would show this change as a problem instead of running it."""


def need(value):
    if value is None:
        raise Refused
    return value


def resolve(change, day):
    """A change with every name turned into the thing it means."""
    c = {k: v for k, v in change.items() if k != "optional"}
    kind = c["action"]
    tasks = day["tasks"]
    if "task" in c:
        if kind == "set_task_done" and not c["done"]:
            c["task"] = fold(c["task"])  # ticked tasks are not in the day's data
            c.pop("bucket", None)
        else:
            bucket = need(find_bucket(day, c.pop("bucket"))) if "bucket" in c else None
            open_ = [i for i, t in enumerate(tasks) if bucket in (None, t["bucket"])]
            hit = need(find_one(c["task"], open_, lambda i: [tasks[i]["text"]]))
            c["task"] = open_[hit]
    if kind == "add_task":
        c["bucket"] = need(find_bucket(day, c.get("bucket", "Tasks")))
        if "due" in c:
            c["due"] = need(due_word(c["due"], day["date"]))
    if kind == "edit_task":
        if not {"new_text", "new_due", "new_bucket"} & set(c):
            raise Refused
        task = tasks[c["task"]]
        if "new_due" in c:
            word = c["new_due"].strip().lower()
            c["new_due"] = "none" if word in ("", "none") else need(due_word(word, day["date"]))
        if "new_bucket" in c:
            c["new_bucket"] = need(find_bucket(day, c["new_bucket"]))
            if c["new_bucket"] == task["bucket"]:
                del c["new_bucket"]
        if fold(c.get("new_text", "")) == fold(task["text"]):
            del c["new_text"]
    if kind == "add_steps" and not 1 <= len(c["steps"]) <= 20:
        raise Refused
    if kind == "set_habit_done":
        c["habit"] = need(find_one(c["habit"], day["habits"], lambda h: [h["name"]]))
    if kind == "add_to_counter":
        c["counter"] = need(find_one(c["counter"], day["counters"], lambda x: [x["name"]]))
        milli = c["amount"] * 1000
        if not 0 < abs(c["amount"]) <= 1e9 or abs(milli - round(milli)) > 1e-3:
            raise Refused
    if kind == "start_timer" and "bucket" in c:
        c["bucket"] = need(find_bucket(day, c["bucket"]))
    if "minutes" in c and not 1 <= c["minutes"] <= 600:
        raise Refused
    if "start" in c:
        c["start"] = need(clock(c["start"]))
    if kind == "edit_session":
        if [s["start"] for s in day["sessions"]].count(c["start"]) != 1 or not {"minutes", "label"} & set(c):
            raise Refused
    return c


# ---- comparing ----

SMALL = set("a an the my to for of about on in at with and ng yung ang sa na po pa mo ko si ni".split())
DAYS = set(
    "monday tuesday wednesday thursday friday saturday sunday today tomorrow tonight "
    "lunes martes miyerkules huwebes biyernes sabado linggo bukas mamaya".split()
)


def words(text):
    return [w for w in re.findall(r"\w+", text.lower()) if w not in SMALL]


def same_text(want, got):
    """Every word asked for is there, little else is, and no day slipped into the name."""
    left = words(got)
    for w in words(want):
        hit = next((g for g in left if difflib.SequenceMatcher(None, w, g).ratio() >= 0.8), None)
        if hit is None:
            return False
        left.remove(hit)
    return len(left) <= 3 and not DAYS & set(left)


FREE_TEXT = {"text", "new_text", "label", "steps"}


def same_field(key, want, got, day):
    if isinstance(want, dict):
        return any(same_field(key, w, got, day) for w in want["any"])
    if want is None or got is None:
        return want is None and got is None
    if key == "steps":
        return len(want) == len(got) and all(same_field("text", w, g, day) for w, g in zip(want, got))
    if key in FREE_TEXT:
        return same_text(want, got)
    return want == got


def same_change(want, got, day):
    """want is as written in test.jsonl, got is resolved."""
    want = {k: v for k, v in want.items() if k != "optional"}
    kind = want["action"]
    if got["action"] != kind:
        return False
    # Names and dates in an expected change may be alternatives too.
    keys = set(want) | set(got)
    if "task" in want and not (kind == "set_task_done" and not want["done"]):
        keys.discard("bucket")
    for key in keys - {"action"}:
        options = want.get(key)
        options = options["any"] if isinstance(options, dict) else [options]
        if key not in FREE_TEXT and key != "amount":
            resolved = []
            for o in options:
                if o is None:
                    # Left out means Tasks for a new task.
                    o = "Tasks" if (kind, key) == ("add_task", "bucket") else None
                elif key in ("due", "new_due") and o != "none":
                    o = need(due_word(o, day["date"]))
                elif key == "bucket" or key == "new_bucket":
                    o = need(find_bucket(day, o))
                elif key == "task":
                    if kind == "set_task_done" and not want["done"]:
                        o = fold(o)
                    else:
                        o = need(find_one(o, day["tasks"], lambda t: [t["text"]]))
                elif key in ("habit", "counter"):
                    o = need(find_one(o, day[key + "s"], lambda x: [x["name"]]))
                resolved.append(o)
            options = resolved
        if not same_field(key, {"any": options}, got.get(key), day):
            return False
    return True


def merge(changes):
    """Two changes that do the work of one count as one."""
    out = []
    for c in changes:
        for d in out:
            if d["action"] != c["action"]:
                continue
            if c["action"] == "add_to_counter" and d["counter"] == c["counter"]:
                d["amount"] += c["amount"]
            elif c["action"] == "add_steps" and d["task"] == c["task"]:
                d["steps"] = d["steps"] + c["steps"]
            elif c["action"] == "edit_task" and d["task"] == c["task"] and "new_text" not in d:
                d.update(c)
            elif d != c:
                continue
            break
        else:
            out.append(dict(c))
    return out


def in_order(changes):
    stop = start = None
    for i, c in enumerate(changes):
        if c["action"] == "control_timer" and c["command"] == "stop":
            stop = i
        if c["action"] == "start_timer":
            start = i
    if stop is not None and start is not None and start < stop:
        return False
    rank = {"add_steps": 0, "edit_task": 1, "set_task_done": 2}
    seen = {}
    for c in changes:
        if c["action"] in rank:
            if rank[c["action"]] < seen.get(c["task"], 0):
                return False
            seen[c["task"]] = rank[c["action"]]
    return True


def score(case, reply, actions=None):
    """(outcome, why) for one reply. outcome is one of OUTCOMES."""
    actions = actions or {a["name"]: a for a in prompt.actions()}
    read = parse(reply, actions)
    if read is None:
        return "unreadable", "not a list of changes"
    changes, question = read
    want = case["expect"]
    # With a question the app shows only the question: nothing is written.
    if question:
        return ("right", "") if want == "ask" else ("asked", question)
    if not changes:
        return "unreadable", "no change and no question"
    if want == "ask":
        # "also" holds changes that are as right as asking.
        if "also" not in case:
            return "wrong", "changed instead of asking"
        outcome, why = score({**case, "expect": case["also"]}, reply, actions)
        return (outcome, why) if outcome == "right" else ("wrong", "changed instead of asking")
    day = case["day"]
    try:
        got = merge([resolve(c, day) for c in changes])
    except Refused:
        return "wrong", "a change the app would refuse"
    left = list(want)
    extra = []
    # Required ones first, so an optional one never takes a required one's match.
    for g in got:
        hits = sorted((w for w in left if same_change(w, g, day)), key=lambda w: w.get("optional", False))
        if hits:
            left.remove(hits[0])
        elif g["action"] == "set_habit_done" and day["habits"][g["habit"]]["done"] == g["done"]:
            continue  # writes nothing
        else:
            extra.append(g)
    if extra:
        return "wrong", "unexpected: " + json.dumps(extra, ensure_ascii=False)
    if not in_order(got):
        return "wrong", "order would fail"
    missing = [w for w in left if not w.get("optional")]
    if missing:
        return "missed", "missing: " + json.dumps(missing, ensure_ascii=False)
    return "right", ""


# ---- running ----

def ask(url, system, user, shape):
    body = {
        "messages": [{"role": "system", "content": system}, {"role": "user", "content": user}],
        "temperature": 0,
        "seed": 0,
        "max_tokens": 1500,
        "response_format": {"type": "json_schema", "json_schema": {"name": "reply", "strict": True, "schema": shape}},
        "chat_template_kwargs": {"enable_thinking": False},
    }
    request = urllib.request.Request(
        url.rstrip("/") + "/v1/chat/completions",
        json.dumps(body, sort_keys=True).encode(),
        {"Content-Type": "application/json"},
    )
    try:
        with urllib.request.urlopen(request, timeout=300) as response:
            return json.load(response)["choices"][0]["message"].get("content") or ""
    except urllib.error.HTTPError as error:
        return f"HTTP {error.code}: {error.read()[:500]!r}"


def load(path=HERE / "test.jsonl"):
    with open(path, encoding="utf-8") as f:
        return [json.loads(line) for line in f if line.strip()]


def report(rows):
    """rows: (case, outcome, seconds)."""
    groups = collections.defaultdict(collections.Counter)
    for case, outcome, _ in rows:
        for tag in ["all", *case["tags"]]:
            groups[tag][outcome] += 1
    print(f"{'tag':<16}{'cases':>6}" + "".join(f"{o:>12}" for o in OUTCOMES))
    for tag, got in sorted(groups.items(), key=lambda g: (-sum(g[1].values()), g[0])):
        n = sum(got.values())
        print(f"{tag:<16}{n:>6}" + "".join(f"{100 * got[o] / n:>11.1f}%" for o in OUTCOMES))
    times = [s for *_, s in rows if s]
    if times:
        print(f"seconds per message: median {statistics.median(times):.2f}, mean {statistics.mean(times):.2f}, max {max(times):.2f}")


def main():
    args = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    args.add_argument("url", nargs="?", help="address of the server, e.g. http://127.0.0.1:8080")
    args.add_argument("--out", help="write each reply and outcome here (JSON lines)")
    args.add_argument("--rescore", help="score the replies in a file written by --out, without a server")
    args.add_argument("--limit", type=int, help="only this many cases, spread over the set")
    args = args.parse_args()
    if not args.url and not args.rescore:
        raise SystemExit("Give the server's address, or --rescore.")
    prompt.check_shape()
    cases = load()
    if args.limit:
        cases = cases[:: max(1, len(cases) // args.limit)][: args.limit]
    if args.rescore:
        old = {r["id"]: r for r in load(args.rescore)}
        cases = [c for c in cases if c["id"] in old]
    actions = {a["name"]: a for a in prompt.actions()}
    system, shape = prompt.instructions(), prompt.schema()
    rows, out = [], open(args.out, "w", encoding="utf-8", newline="\n") if args.out else None
    for case in cases:
        if args.rescore:
            reply, seconds = old[case["id"]]["reply"], old[case["id"]]["seconds"]
        else:
            began = time.monotonic()
            reply = ask(args.url, system, prompt.message(case["day"], case["message"], case.get("earlier", [])), shape)
            seconds = round(time.monotonic() - began, 3)
        outcome, why = score(case, reply, actions)
        rows.append((case, outcome, seconds))
        if out:
            row = {"id": case["id"], "outcome": outcome, "why": why, "seconds": seconds, "message": case["message"], "reply": reply}
            out.write(json.dumps(row, ensure_ascii=False) + "\n")
            out.flush()
    report(rows)


if __name__ == "__main__":
    main()
