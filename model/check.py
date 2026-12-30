"""Check test.jsonl against the action list and each case's own day, and count the tags."""

import collections
import datetime
import json
import sys

import prompt
import score


def check(case, actions):
    """What is wrong with one case."""
    day, want = case["day"], case["expect"]
    keys = {"date", "habits", "tasks", "counters", "buckets", "sessions", "timer"}
    if set(day) != keys:
        yield "the day is not the shape of get_today's data"
        return
    date = datetime.date.fromisoformat(day["date"])
    if case["weekday"] != date.strftime("%A"):
        yield "wrong weekday"
    for t in day["tasks"]:
        if t["bucket"] not in ["Tasks", *day["buckets"]]:
            yield f"task in an unknown list: {t['bucket']}"
    if ("ask" in case["tags"]) != (want == "ask"):
        yield "the ask tag does not match what is expected"
    if want == "ask":
        want = case.get("also")
        if want is None:
            return
    if not want or all(c.get("optional") for c in want):
        yield "nothing is expected"
    for change in want:
        spec = actions.get(change.get("action"))
        if not spec:
            yield f"unknown action: {change.get('action')}"
            continue
        fields = {k: v for k, v in change.items() if k not in ("action", "optional")}
        props, required = spec["schema"]["properties"], spec["schema"]["required"]
        for name in set(required) - set(fields):
            yield f"{change['action']} needs {name}"
        for name, value in fields.items():
            if name not in props:
                yield f"{change['action']} has no field {name}"
                continue
            values = value["any"] if isinstance(value, dict) else [value]
            for v in values:
                if name == "steps":
                    v = [x["any"][0] if isinstance(x, dict) else x for x in v]
                if v is None:
                    if name in required:
                        yield f"{name} may not be left out"
                elif not score.fits(v, props[name]):
                    yield f"bad value for {name}: {v!r}"
    # The expected changes must be ones the app would run.
    try:
        first = []
        for change in want:
            one = {k: (v["any"][0] if isinstance(v, dict) else v) for k, v in change.items() if k != "optional"}
            if "steps" in one:
                one["steps"] = [s["any"][0] if isinstance(s, dict) else s for s in one["steps"]]
            resolved = score.resolve({k: v for k, v in one.items() if v is not None}, day)
            first.append(resolved)
            if not score.same_change(change, resolved, day):
                yield f"does not match itself: {json.dumps(change)}"
    except score.Refused:
        yield f"a name or value the day does not allow: {json.dumps(want)}"
        return
    if not score.in_order(first):
        yield "expected changes are in an order that would fail"


def main():
    prompt.check_shape()
    cases = score.load()
    actions = {a["name"]: a for a in prompt.actions()}
    problems = [f"{c['id']}: {p}" for c in cases for p in check(c, actions)]
    seen = collections.Counter(c["id"] for c in cases)
    problems += [f"{i}: id used twice" for i, n in seen.items() if n > 1]
    said = collections.defaultdict(list)
    for c in cases:
        said[(score.fold(c["message"]), prompt.compact(c["day"]), str(c.get("earlier")))].append(c["id"])
    problems += [f"{' '.join(ids)}: same message on the same day" for ids in said.values() if len(ids) > 1]
    tags = collections.Counter(t for c in cases for t in c["tags"])
    print(f"{len(cases)} cases")
    for tag, n in tags.most_common():
        print(f"  {tag:<16}{n:>4}  {100 * n / len(cases):5.1f}%")
    for p in problems:
        print(p)
    print(f"{len(problems)} problems")
    sys.exit(1 if problems else 0)


if __name__ == "__main__":
    main()
