"""Tests for condition actions and run variables (proposal #13).

The pure logic (branch selection, variable substitution, raw-dict
conversion) is tested directly from ``mimic.actions_logic`` — no cv2 screen
mocking is needed.  Worker tests stub the injected ``_condition_finder``
callable and the OCR helper instead of touching the screen.
"""

import logging

import pytest

from mimic.actions_logic import (
    MAX_CONDITION_DEPTH,
    actions_from_raw,
    branch_key,
    evaluate_condition,
    substitute_variables,
)
from mimic.models import Action, Macro, MacroTrigger
from mimic.worker import MacroWorker


# ------------------------------------------------------------ helpers
def make_worker(actions):
    macro = Macro(
        name="cond-test",
        trigger=MacroTrigger(mode="delay", delay_seconds=0.0),
        actions=actions,
    )
    return MacroWorker(macro, lambda msg: None, lambda *a: None)


def raw(action_type, **params):
    return {"type": action_type, "params": params}


def ctx():
    return {
        "matched_pos": (0, 0),
        "target_win": "Full Monitor",
        "method": "pyautogui",
        "hwnd": None,
        "focus_each": False,
        "origin": (0, 0),
        "scale": (1.0, 1.0),
        "to_screen": lambda vx, vy: (vx, vy),
    }


# ------------------------------------------------- substitute_variables
def test_substitute_known_and_unknown_vars():
    variables = {"name": "Bob"}
    assert substitute_variables("hello {name}", variables) == "hello Bob"
    assert substitute_variables("hello {missing}!", variables) == "hello !"


def test_substitute_double_brace_escape():
    assert substitute_variables("{{literal", {}) == "{literal"
    assert substitute_variables("a {{ b {name} c", {"name": "X"}) == "a { b X c"


def test_substitute_leaves_unmatched_braces_alone():
    assert substitute_variables("a{b", {}) == "a{b"
    assert substitute_variables("a {1x} b", {}) == "a {1x} b"
    assert substitute_variables("plain text", {"name": "X"}) == "plain text"


def test_substitute_empty_inputs():
    assert substitute_variables("", {"a": "b"}) == ""
    assert substitute_variables("text", None) == "text"


# ---------------------------------------------------- evaluate_condition
def test_evaluate_condition_passes_result_through():
    finder = lambda *a: (True, "info")  # noqa: E731
    assert evaluate_condition({"check": "image"}, {}, finder) == (True, "info")


def test_evaluate_condition_normalizes_params():
    seen = {}

    def finder(check, template_path, target_text, confidence, context):
        seen.update(
            check=check,
            template_path=template_path,
            target_text=target_text,
            confidence=confidence,
        )
        return False, None

    evaluate_condition(
        {"check": "TEXT", "target_text": " Play ", "confidence": "0.7"},
        {"template_path": "macro.png", "confidence": 0.9},
        finder,
    )
    assert seen["check"] == "text"
    assert seen["target_text"] == " Play "
    assert seen["confidence"] == pytest.approx(0.7)
    # Empty params template_path falls back to the macro's own image.
    assert seen["template_path"] == "macro.png"


def test_evaluate_condition_defaults_and_bad_confidence():
    seen = {}

    def finder(check, template_path, target_text, confidence, context):
        seen.update(check=check, confidence=confidence)
        return True, None

    evaluate_condition({}, {"template_path": "m.png"}, finder)
    assert seen["check"] == "image"
    assert seen["confidence"] == pytest.approx(0.85)

    evaluate_condition({"confidence": "not-a-number"}, {}, finder)
    assert seen["confidence"] == pytest.approx(0.85)


def test_branch_key():
    assert branch_key(True) == "then"
    assert branch_key(False) == "else"


# ------------------------------------------------------ actions_from_raw
def test_actions_from_raw_converts_dicts():
    raw_list = [
        raw("key_write", text="hi"),
        {"type": "wait", "params": {"seconds": 0.5}},
    ]
    acts = actions_from_raw(raw_list)
    assert [a.type for a in acts] == ["key_write", "wait"]
    assert acts[0].params["text"] == "hi"
    assert acts[1].params["seconds"] == 0.5


def test_actions_from_raw_skips_malformed():
    acts = actions_from_raw([None, 42, raw("key_press", key="enter"), "junk"])
    assert [a.type for a in acts] == ["key_press"]


def test_actions_from_raw_non_list_and_action_passthrough():
    assert actions_from_raw(None) == []
    assert actions_from_raw("nope") == []
    act = Action(type="wait", params={"seconds": 1.0})
    assert actions_from_raw([act]) == [act]


# --------------------------------------- macro serialization round trip
def test_condition_macro_survives_round_trip_and_worker_conversion():
    macro = Macro(
        name="conditional",
        trigger=MacroTrigger(mode="image", template_path="data/assets/p/one.png"),
        actions=[
            Action(type="set_variable", params={"var": "score", "value": "5"}),
            Action(
                type="condition",
                params={
                    "check": "text",
                    "target_text": "Play",
                    "confidence": 0.9,
                    "template_path": "",
                    "then": [
                        raw("key_write", text="hi {score}"),
                        {
                            "type": "condition",
                            "params": {
                                "check": "image",
                                "then": [raw("key_press", key="enter")],
                                "else": [],
                            },
                        },
                    ],
                    "else": [raw("wait", seconds=0.2)],
                },
            ),
        ],
    )
    restored = Macro.from_dict(macro.to_dict())
    assert restored.actions[0].type == "set_variable"
    cond = restored.actions[1]
    assert cond.type == "condition"

    then_acts = actions_from_raw(cond.params["then"])
    assert [a.type for a in then_acts] == ["key_write", "condition"]
    assert then_acts[0].params["text"] == "hi {score}"
    nested = actions_from_raw(then_acts[1].params["then"])
    assert nested[0].type == "key_press"
    assert nested[0].params["key"] == "enter"

    else_acts = actions_from_raw(cond.params["else"])
    assert else_acts[0].type == "wait"
    assert else_acts[0].params["seconds"] == 0.2


# ------------------------------------------------------- worker execution
def test_worker_condition_branch_selection():
    worker = make_worker(
        [
            Action(
                type="condition",
                params={
                    "check": "text",
                    "target_text": "Play",
                    "then": [raw("set_variable", var="path", value="then-path")],
                    "else": [raw("set_variable", var="path", value="else-path")],
                },
            )
        ]
    )
    worker._condition_finder = lambda *a, **k: (True, None)
    worker._run_condition(worker.macro.actions[0], ctx(), 0)
    assert worker._variables == {"path": "then-path"}

    worker._variables.clear()
    worker._condition_finder = lambda *a, **k: (False, None)
    worker._run_condition(worker.macro.actions[0], ctx(), 0)
    assert worker._variables == {"path": "else-path"}


def test_worker_condition_finder_receives_normalized_args():
    worker = make_worker([])
    worker.macro.trigger.template_path = "macro.png"
    seen = {}

    def finder(check, template_path, target_text, confidence, context):
        seen.update(check=check, template_path=template_path, confidence=confidence)
        return False, None

    worker._condition_finder = finder
    worker._run_condition(Action(type="condition", params={"check": "text"}), ctx(), 0)
    assert seen == {"check": "text", "template_path": "macro.png", "confidence": 0.85}


def test_worker_condition_depth_limit(monkeypatch, caplog):
    # A chain of MAX_CONDITION_DEPTH + 1 conditions: the innermost one sits
    # beyond the depth limit and must be ignored with a warning.
    inner = Action(type="set_variable", params={"var": "deep", "value": "1"})
    for _ in range(MAX_CONDITION_DEPTH + 1):
        inner = Action(type="condition", params={"check": "image", "then": [inner], "else": []})
    worker = make_worker([inner])
    worker._condition_finder = lambda *a, **k: (True, None)

    with caplog.at_level(logging.WARNING, logger="mimic.worker"):
        worker._run_condition(worker.macro.actions[0], ctx(), 0)

    assert "deep" not in worker._variables
    assert any("nested deeper" in rec.message for rec in caplog.records)


def test_worker_condition_allows_three_levels(monkeypatch):
    # Exactly MAX_CONDITION_DEPTH nested conditions still run the leaf action.
    leaf = raw("set_variable", var="deep", value="1")
    for _ in range(MAX_CONDITION_DEPTH):
        leaf = {"type": "condition", "params": {"check": "image", "then": [leaf], "else": []}}
    worker = make_worker([Action(**leaf)])
    worker._condition_finder = lambda *a, **k: (True, None)
    worker._run_condition(worker.macro.actions[0], ctx(), 0)
    assert worker._variables == {"deep": "1"}


def test_worker_set_variable_and_key_write_substitution():
    worker = make_worker(
        [
            Action(type="set_variable", params={"var": "user", "value": "Bob"}),
            Action(
                type="key_write",
                params={"text": "hi {user} {missing}!{{"},
            ),
        ]
    )
    dispatched = []
    worker._dispatch_action = lambda act, x, y, hwnd, method, **k: dispatched.append(
        act.params["text"]
    )
    assert worker._run_action_list(worker.macro.actions, ctx()) is None
    assert worker._variables == {"user": "Bob"}
    assert dispatched == ["hi Bob !{"]


def test_worker_capture_text_stores_variable(monkeypatch):
    worker = make_worker([Action(type="capture_text", params={"var": "score", "confidence": 0.8})])
    worker._capture_ocr_text = lambda: "score 42"
    assert worker._run_single_action(worker.macro.actions[0], 1, 1, ctx(), 0) is True
    assert worker._variables["score"] == "score 42"


def test_worker_capture_text_without_var_is_noop(monkeypatch):
    worker = make_worker([Action(type="capture_text", params={})])
    worker._capture_ocr_text = lambda: "should not be needed"
    assert worker._run_single_action(worker.macro.actions[0], 1, 1, ctx(), 0) is True
    assert worker._variables == {}


def test_worker_run_action_list_stops_on_wait_interrupt():
    worker = make_worker(
        [
            Action(type="wait", params={"seconds": 5}),
            Action(type="set_variable", params={"var": "after", "value": "1"}),
        ]
    )
    worker.stop()  # pre-set the stop event
    worker._run_action_list(worker.macro.actions, ctx())
    assert "after" not in worker._variables
