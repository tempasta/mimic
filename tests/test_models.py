"""Tests for mimic.models."""

from mimic.models import (
    Action,
    Macro,
    MacroTrigger,
    Profile,
    iter_image_paths,
)


def make_macro(name="macro1"):
    return Macro(
        name=name,
        trigger=MacroTrigger(
            mode="image",
            template_path="data/assets/p/one.png",
            template_paths=["data/assets/p/two.png"],
            region=(1, 2, 3, 4),
            confidence=0.9,
        ),
        actions=[
            Action(type="mouse_click", params={"x": 10, "y": 20, "button": "left", "clicks": 2}),
            Action(type="wait", params={"seconds": 1.5}),
        ],
        hotkey="ctrl+f5",
    )


def test_macro_dict_round_trip():
    macro = make_macro()
    restored = Macro.from_dict(macro.to_dict())
    assert restored.name == macro.name
    assert restored.trigger.region == (1, 2, 3, 4)
    assert restored.trigger.confidence == 0.9
    assert restored.trigger.template_paths == ["data/assets/p/two.png"]
    assert [a.type for a in restored.actions] == ["mouse_click", "wait"]
    assert restored.hotkey == "ctrl+f5"


def test_macro_from_dict_ignores_unknown_trigger_keys():
    data = make_macro().to_dict()
    data["trigger"]["future_option"] = True
    data["trigger"]["mode"] = ""  # empty mode falls back to "image"
    restored = Macro.from_dict(data)
    assert "future_option" not in restored.trigger.__dict__
    assert restored.trigger.mode == "image"


def test_macro_from_dict_defaults():
    macro = Macro.from_dict({"name": "bare"})
    assert macro.enabled is True
    assert macro.actions == []
    assert macro.trigger.mode == "image"


def test_all_templates_dedupes():
    trigger = MacroTrigger(template_path="a.png", template_paths=["a.png", "b.png", ""])
    assert trigger.all_templates() == ["a.png", "b.png"]


def test_action_summary():
    action = Action(type="key_press", params={"key": "f"})
    assert action.summary() == "Press key 'f'"
    action = Action(type="wait", params={"random": True, "random_min": 0.2, "random_max": 0.9})
    assert "random" in action.summary()


def test_profile_round_trip():
    profile = Profile(name="Game", macros=[make_macro("a"), make_macro("b")])
    restored = Profile.from_dict(profile.to_dict())
    assert restored.name == "Game"
    assert [m.name for m in restored.macros] == ["a", "b"]


def test_iter_image_paths_dedupes():
    macro = make_macro()
    macro.actions.append(Action(type="mouse_click", params={"scan_image": "data/assets/p/one.png"}))
    paths_list = iter_image_paths([macro])
    assert paths_list == ["data/assets/p/one.png", "data/assets/p/two.png"]
