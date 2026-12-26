"""Tests for the Discord webhook action.

Payload building and the embed color parser are pure functions in
``mimic.actions_logic`` and tested directly.  The worker-level tests stub
``mimic.worker.send_webhook_payload`` so nothing ever touches the network.
"""

import urllib.error

import pytest

from mimic.actions_logic import build_webhook_payload, webhook_color_int
from mimic.importexport import build_payload
from mimic.models import Action, Macro, MacroTrigger
from mimic.worker import MacroWorker


# ------------------------------------------------------------ helpers
def make_worker(actions):
    macro = Macro(
        name="hook-test",
        trigger=MacroTrigger(mode="delay", delay_seconds=0.0),
        actions=actions,
    )
    return MacroWorker(macro, lambda msg: None, lambda *a: None)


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


# ------------------------------------------------------ webhook_color_int
def test_color_int_parses_hex_with_and_without_hash():
    assert webhook_color_int("#5865F2") == 0x5865F2
    assert webhook_color_int("5865F2") == 0x5865F2
    assert webhook_color_int("  #FF0000 ") == 0xFF0000


def test_color_int_blank_or_bad_hex_is_none():
    for bad in ("", "   ", None, "zzz", "#12g4", "not-hex"):
        assert webhook_color_int(bad) is None, bad


def test_color_int_rejects_out_of_range_values():
    assert webhook_color_int("#1234567") is None
    assert webhook_color_int("FFFFFFFF") is None


# --------------------------------------------------- build_webhook_payload
def test_payload_content_only_omits_empty_fields():
    payload = build_webhook_payload({"content": "hello"})
    assert payload == {"content": "hello"}
    assert "username" not in payload
    assert "embeds" not in payload


def test_payload_full_shape():
    payload = build_webhook_payload(
        {
            "url": "https://example.invalid/hook",
            "content": "hi",
            "username": "Mimic",
            "embed_title": "Title",
            "embed_description": "Body",
            "embed_color": "#5865F2",
        }
    )
    assert payload == {
        "content": "hi",
        "username": "Mimic",
        "embeds": [{"title": "Title", "description": "Body", "color": 0x5865F2}],
    }
    # The URL is request metadata, never part of the JSON body.
    assert "url" not in payload


def test_payload_whitespace_only_fields_are_omitted():
    assert build_webhook_payload({"content": "   ", "username": " "}) == {}
    payload = build_webhook_payload({"content": "x", "embed_title": " ", "embed_color": ""})
    assert payload == {"content": "x"}


def test_payload_bad_color_omits_color_key():
    for bad in ("", "zzz", "#1234567"):
        payload = build_webhook_payload({"embed_title": "T", "embed_color": bad})
        assert payload == {"embeds": [{"title": "T"}]}, bad


def test_payload_embed_only_description():
    payload = build_webhook_payload({"embed_description": "just a body"})
    assert payload == {"embeds": [{"description": "just a body"}]}


def test_payload_substitutes_variables():
    payload = build_webhook_payload(
        {
            "content": "{name} scored {score} {{literal",
            "username": "bot-{missing}",
            "embed_title": "Run for {name}",
            "embed_description": "done at {missing}",
        },
        {"name": "Bob", "score": "42"},
    )
    assert payload["content"] == "Bob scored 42 {literal"
    assert payload["username"] == "bot-"
    assert payload["embeds"] == [{"title": "Run for Bob", "description": "done at"}]


def test_payload_empty_params_gives_empty_dict():
    assert build_webhook_payload({}) == {}
    assert build_webhook_payload(None) == {}


# ------------------------------------------------------------- summary()
def test_summary_with_content_and_username():
    act = Action(type="webhook", params={"content": "hello world", "username": "Mimic"})
    assert act.summary() == 'Send Discord webhook "hello world" as Mimic'


def test_summary_truncates_long_content():
    act = Action(type="webhook", params={"content": "x" * 40})
    assert act.summary() == 'Send Discord webhook "xxxxxxxxxxxxxxxxxxxxxxxxx..."'


def test_summary_missing_params_is_safe():
    assert Action(type="webhook", params={}).summary() == "Send Discord webhook"
    act = Action(type="webhook", params={"embed_title": "Only embed"})
    assert act.summary() == "Send Discord webhook"


def test_webhook_info_is_registered():
    from mimic.models import ACTION_INFO, action_color_key, action_icon, action_label

    assert action_label("webhook") == "Discord Webhook"
    assert action_icon("webhook") == "💬"
    assert action_color_key("webhook") == "action_system"
    assert "webhook" in ACTION_INFO


# ----------------------------------------------- serialization round trip
def test_webhook_action_survives_to_dict_from_dict():
    params = {
        "url": "https://discord.com/api/webhooks/123/token",
        "content": "hello {user}",
        "username": "Mimic",
        "embed_title": "Run finished",
        "embed_description": "score: {score}",
        "embed_color": "#5865F2",
    }
    act = Action(type="webhook", params=dict(params))
    restored = Macro.from_dict(Macro(name="m", trigger=MacroTrigger(), actions=[act]).to_dict())
    assert len(restored.actions) == 1
    back = restored.actions[0]
    assert back.type == "webhook"
    assert back.params == params


def test_webhook_params_survive_importexport_payload():
    params = {
        "url": "https://discord.com/api/webhooks/123/token",
        "content": "hello",
        "embed_title": "Title",
        "embed_color": "#5865F2",
    }
    macro = Macro(name="hook macro", trigger=MacroTrigger(), actions=[Action("webhook", params)])
    payload = build_payload("macro", macro.name, [macro])
    raw = payload["macros"][0]["actions"][0]
    assert raw["type"] == "webhook"
    assert raw["params"] == params


# ------------------------------------------------------- worker execution
def _run_hook(worker, act):
    logs = []
    worker.log = logs.append
    ok = worker._run_single_action(act, 1, 1, ctx(), 0)
    return ok, logs


def test_worker_webhook_success(monkeypatch):
    sent = []

    def fake_send(url, payload, timeout=5.0):
        sent.append((url, payload, timeout))

    monkeypatch.setattr("mimic.worker.send_webhook_payload", fake_send)
    worker = make_worker([])
    worker._variables = {"user": "Bob"}
    act = Action(
        type="webhook",
        params={
            "url": "https://discord.com/api/webhooks/123/{user}",
            "content": "hi {user}",
            "embed_description": "run done",
            "embed_color": "#5865F2",
        },
    )
    ok, logs = _run_hook(worker, act)
    assert ok is True
    assert sent == [
        (
            "https://discord.com/api/webhooks/123/Bob",
            {"content": "hi Bob", "embeds": [{"description": "run done", "color": 0x5865F2}]},
            5.0,
        )
    ]
    assert any("Discord webhook sent." in msg for msg in logs)
    # The webhook URL (which embeds a secret token) is never logged.
    assert all("discord.com/api/webhooks" not in msg for msg in logs)


def test_worker_webhook_failure_returns_false_without_url(monkeypatch):
    def fake_send(url, payload, timeout=5.0):
        raise urllib.error.HTTPError(
            "https://discord.com/api/webhooks/123/SECRET", 404, "Not Found", None, None
        )

    monkeypatch.setattr("mimic.worker.send_webhook_payload", fake_send)
    worker = make_worker([])
    act = Action(type="webhook", params={"url": "https://x/SECRET", "content": "hi"})
    ok, logs = _run_hook(worker, act)
    assert ok is True  # the action loop continues, like other system actions
    assert worker._run_system_action(act, "Full Monitor") is False
    assert any("Webhook send failed: HTTP 404: Not Found" in msg for msg in logs)
    assert all("SECRET" not in msg for msg in logs)


def test_worker_webhook_generic_exception_is_contained(monkeypatch):
    def fake_send(url, payload, timeout=5.0):
        raise OSError("connection refused")

    monkeypatch.setattr("mimic.worker.send_webhook_payload", fake_send)
    worker = make_worker([])
    act = Action(type="webhook", params={"url": "https://x/SECRET", "content": "hi"})
    assert worker._run_system_action(act, "Full Monitor") is False


def test_worker_webhook_empty_url_skips(monkeypatch):
    sent = []
    monkeypatch.setattr("mimic.worker.send_webhook_payload", lambda *a, **k: sent.append(a))
    worker = make_worker([])
    act = Action(type="webhook", params={"url": "  ", "content": "hi"})
    assert worker._run_system_action(act, "Full Monitor") is False
    assert sent == []
    assert any("Empty webhook URL" in msg for msg in _run_hook(worker, act)[1])


def test_worker_webhook_empty_payload_skips(monkeypatch):
    sent = []
    monkeypatch.setattr("mimic.worker.send_webhook_payload", lambda *a, **k: sent.append(a))
    worker = make_worker([])
    act = Action(type="webhook", params={"url": "https://x"})
    assert worker._run_system_action(act, "Full Monitor") is False
    assert sent == []


def test_worker_webhook_variables_from_set_variable(monkeypatch):
    sent = []
    monkeypatch.setattr(
        "mimic.worker.send_webhook_payload",
        lambda url, payload, timeout=5.0: sent.append((url, payload)),
    )
    worker = make_worker(
        [
            Action(type="set_variable", params={"var": "score", "value": "42"}),
            Action(
                type="webhook",
                params={"url": "https://x/hook", "content": "score = {score}"},
            ),
        ]
    )
    logs = []
    worker.log = logs.append
    assert worker._run_action_list(worker.macro.actions, ctx()) is None
    assert sent == [("https://x/hook", {"content": "score = 42"})]
    assert any("Discord webhook sent." in msg for msg in logs)


def test_worker_webhook_timeout_default_is_5_seconds(monkeypatch):
    seen = {}
    monkeypatch.setattr(
        "mimic.worker.send_webhook_payload",
        lambda url, payload, timeout=5.0: seen.setdefault("timeout", timeout),
    )
    worker = make_worker([])
    act = Action(type="webhook", params={"url": "https://x", "content": "hi"})
    worker._run_system_action(act, "Full Monitor")
    assert seen["timeout"] == 5.0


# ------------------------------------------------ send_webhook_payload
def test_send_webhook_payload_json_shape(monkeypatch):
    """The real sender serializes the payload as JSON POST; request is mocked."""
    from mimic import worker as worker_mod

    captured = {}

    class FakeResp:
        def read(self):
            return b""

        def __enter__(self):
            return self

        def __exit__(self, *args):
            return False

    def fake_urlopen(req, timeout=None):
        captured["url"] = req.full_url
        captured["data"] = req.data
        captured["headers"] = dict(req.header_items())
        captured["method"] = req.get_method()
        captured["timeout"] = timeout
        return FakeResp()

    monkeypatch.setattr(worker_mod.urllib.request, "urlopen", fake_urlopen)
    worker_mod.send_webhook_payload("https://x/hook", {"content": "hi"}, timeout=2.5)
    assert captured["url"] == "https://x/hook"
    assert b'"content": "hi"' in captured["data"]
    assert captured["method"] == "POST"
    assert captured["timeout"] == 2.5
    assert captured["headers"].get("Content-type") == "application/json"


@pytest.mark.parametrize(
    "exc,expected",
    [
        (
            urllib.error.HTTPError("https://SECRET", 403, "Forbidden", None, None),
            "HTTP 403: Forbidden",
        ),
        (urllib.error.URLError("getaddrinfo failed"), "getaddrinfo failed"),
        (OSError("timed out"), "timed out"),
    ],
)
def test_webhook_error_reason_is_url_free(exc, expected):
    from mimic.worker import webhook_error_reason

    reason = webhook_error_reason(exc)
    assert expected in reason
    assert "SECRET" not in reason
