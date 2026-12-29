import json
import unittest

import prompt
import score

DAY = {
    "date": "2027-01-04",  # a Monday
    "habits": [{"name": "Gym", "done": False}, {"name": "Meditate", "done": True}],
    "tasks": [
        {"text": "Math homework", "bucket": "School", "due": None, "steps": []},
        {"text": "Math quiz", "bucket": "School", "due": None, "steps": []},
        {"text": "Buy rice", "bucket": "Tasks", "due": "2027-01-06", "steps": []},
    ],
    "counters": [{"name": "Water", "count": "1", "unit": "glasses", "target": "8"}],
    "buckets": ["School"],
    "sessions": [{"start": "08:00", "minutes": 30, "label": None}],
    "timer": {"running": False, "paused": False, "label": None, "elapsed_minutes": 0, "planned_minutes": None},
}
GYM = {"action": "set_habit_done", "habit": "Gym", "done": True}
WATER = {"action": "add_to_counter", "counter": "Water", "amount": 2}


def outcome(expect, changes, question=None, raw=None):
    case = {"day": DAY, "expect": expect}
    reply = raw if raw is not None else json.dumps({"changes": changes, "question": question})
    return score.score(case, reply)[0]


class Score(unittest.TestCase):
    def test_order_of_independent_changes_and_extra_words_do_not_matter(self):
        self.assertEqual(outcome([GYM, WATER], [WATER, GYM]), "right")
        one = dict(WATER, amount=1)
        self.assertEqual(outcome([WATER], [one, one]), "right")

    def test_a_change_that_was_not_expected_is_wrong(self):
        self.assertEqual(outcome([GYM], [GYM, WATER]), "wrong")
        self.assertEqual(outcome([GYM], [GYM, {"action": "set_habit_done", "habit": "Meditate", "done": False}]), "wrong")
        self.assertEqual(outcome([WATER], [dict(WATER, amount=3)]), "wrong")
        # Matches two tasks, so the app would not run it.
        self.assertEqual(outcome([GYM], [{"action": "set_task_done", "task": "Math", "done": True}]), "wrong")

    def test_names_and_dates_are_read_as_the_app_reads_them(self):
        want = [{"action": "edit_task", "task": "Buy rice", "new_due": "fri"}]
        got = {"action": "edit_task", "task": "rice", "bucket": "tasks", "new_due": "2027-01-08"}
        self.assertEqual(outcome(want, [got]), "right")
        self.assertEqual(outcome(want, [dict(got, new_due="2027-01-09")]), "wrong")

    def test_new_task_text_may_be_worded_freely_but_keeps_the_day_out(self):
        want = [{"action": "add_task", "text": "return calculator", "due": "thu"}]
        got = {"action": "add_task", "text": "Return the calculator", "due": "thursday", "bucket": "Tasks"}
        self.assertEqual(outcome(want, [got]), "right")
        self.assertEqual(outcome(want, [dict(got, text="Return calculator Thursday")]), "wrong")
        self.assertEqual(outcome(want, [dict(got, text="Buy calculator")]), "wrong")

    def test_a_missing_change_and_a_harmless_one(self):
        self.assertEqual(outcome([GYM, WATER], [GYM]), "missed")
        already = {"action": "set_habit_done", "habit": "Meditate", "done": True}
        self.assertEqual(outcome([GYM], [GYM, already]), "right")
        self.assertEqual(outcome([GYM, dict(WATER, optional=True)], [GYM]), "right")

    def test_questions(self):
        self.assertEqual(outcome("ask", [], "Which one?"), "right")
        self.assertEqual(outcome("ask", [GYM], "Which one?"), "right")
        self.assertEqual(outcome("ask", [GYM]), "wrong")
        self.assertEqual(outcome([GYM], [], "Which one?"), "asked")

    def test_a_case_may_accept_a_change_as_well_as_a_question(self):
        case = {"day": DAY, "expect": "ask", "also": [dict(WATER, amount=1)]}
        for amount, want in ((1, "right"), (3, "wrong")):
            reply = json.dumps({"changes": [dict(WATER, amount=amount)], "question": None})
            self.assertEqual(score.score(case, reply)[0], want)

    def test_unreadable(self):
        for raw in ["", "Sure!", '{"changes":[{"action":"delete_task"}],"question":null}', '{"changes":[],"question":null}']:
            self.assertEqual(outcome([GYM], None, raw=raw), "unreadable", raw)

    def test_the_prompt_is_read_from_the_app(self):
        prompt.check_shape()
        system = prompt.instructions()
        self.assertIn('{"changes": [...], "question": null}', system)
        self.assertIn('"name":"edit_session"', system)
        self.assertNotIn("get_today\",", system)
        self.assertNotIn("{MAX_CHANGES}", system)


if __name__ == "__main__":
    unittest.main()
