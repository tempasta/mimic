"""Tests for mimic.importexport: encode/decode round-trips and legacy import."""

import base64
import json
import zlib

import pytest

from mimic import importexport, paths
from mimic.models import Action, Macro, MacroTrigger, Profile


@pytest.fixture()
def asset_file(data_dirs):
    """A captured template image inside the profile asset folder."""
    rel = "data/assets/Game/one.png"
    absolute = data_dirs / "data" / "assets" / "Game"
    absolute.mkdir(parents=True)
    (absolute / "one.png").write_bytes(b"PNGDATA")
    return rel


def make_macro(name="macro1", template=""):
    return Macro(name=name, trigger=MacroTrigger(mode="image", template_path=template))


def test_export_import_profile_round_trip(data_dirs, asset_file):
    profile = Profile(
        name="Game", macros=[make_macro("m1", asset_file), make_macro("m2", asset_file)]
    )

    encoded = importexport.export_profile_b64(profile)
    assert encoded.startswith(importexport.PREFIX)

    payload = importexport.decode_import(encoded)
    assert payload["type"] == "profile"
    assert payload["name"] == "Game"
    macros = importexport.materialize_macros("Imported", payload)
    assert [m.name for m in macros] == ["m1", "m2"]
    # The embedded image was written into the target profile's asset folder
    # and the trigger now points at it.
    assert macros[0].trigger.template_path != asset_file
    absolute = paths.abs_path(macros[0].trigger.template_path)
    with open(absolute, "rb") as fh:
        assert fh.read() == b"PNGDATA"


def test_export_import_macro_round_trip(data_dirs, asset_file):
    macro = make_macro("solo", asset_file)
    encoded = importexport.export_macro_b64(macro)

    payload = importexport.decode_import(encoded)
    assert payload["type"] == "macro"
    macros = importexport.materialize_macros("Solo", payload)
    assert len(macros) == 1 and macros[0].name == "solo"


def test_decode_accepts_raw_json(data_dirs):
    payload = importexport.build_payload("macro", "m", [make_macro("m")])
    raw = json.dumps(payload)
    decoded = importexport.decode_import(raw)
    assert decoded["name"] == "m"


def test_decode_accepts_uncompressed_base64(data_dirs):
    payload = importexport.build_payload("macro", "m", [])
    raw = json.dumps(payload).encode("utf-8")
    encoded = base64.b64encode(raw).decode("ascii")
    assert importexport.decode_import(encoded)["type"] == "macro"


def test_decode_rejects_foreign_format():
    bogus = base64.b64encode(zlib.compress(b'{"format": "other", "type": "macro"}')).decode()
    with pytest.raises(ValueError):
        importexport.decode_import(bogus)
    with pytest.raises(ValueError):
        importexport.decode_import("")
    with pytest.raises(ValueError):
        importexport.decode_import(None)


def test_decode_strips_legacy_prefix(data_dirs):
    payload = importexport.build_payload("macro", "m", [])
    payload["format"] = "universal-macro-creator"
    legacy = "UMC1:" + base64.b64encode(zlib.compress(json.dumps(payload).encode())).decode()
    assert importexport.decode_import(legacy)["type"] == "macro"


def test_iter_image_paths_recurses_into_condition_branches():
    from mimic.models import iter_image_paths

    macro = Macro(
        name="cond",
        actions=[
            Action(
                type="condition",
                params={
                    "template_path": "data/assets/p/cond.png",
                    "then": [
                        {
                            "type": "mouse_click",
                            "params": {"x": 1, "scan_image": "data/assets/p/inner.png"},
                        },
                        {
                            "type": "condition",
                            "params": {
                                "then": [
                                    {
                                        "type": "wait",
                                        "params": {"template_path": "data/assets/p/deep.png"},
                                    }
                                ],
                            },
                        },
                    ],
                    "else": [{"type": "wait", "params": {"seconds": 1}}],
                },
            )
        ],
    )
    paths_list = iter_image_paths([macro])
    assert paths_list == [
        "data/assets/p/cond.png",
        "data/assets/p/inner.png",
        "data/assets/p/deep.png",
    ]


def test_export_remaps_condition_template_paths(data_dirs, asset_file):
    """A condition's custom template must be embedded and re-pointed on import."""
    cond_rel = "data/assets/Game/cond.png"
    (data_dirs / "data" / "assets" / "Game" / "cond.png").write_bytes(b"CONDDATA")
    macro = Macro(
        name="with_cond",
        trigger=MacroTrigger(mode="image", template_path=asset_file),
        actions=[
            Action(
                type="condition",
                params={
                    "check": "image",
                    "template_path": cond_rel,
                    "then": [{"type": "wait", "params": {"seconds": 1}}],
                    "else": [],
                },
            )
        ],
    )
    encoded = importexport.export_macro_b64(macro)
    payload = importexport.decode_import(encoded)
    # Both images were embedded.
    assert len(payload["images"]) == 2

    macros = importexport.materialize_macros("Fresh", payload)
    cond_params = macros[0].actions[0].params
    assert cond_params["template_path"] != cond_rel
    with open(paths.abs_path(cond_params["template_path"]), "rb") as fh:
        assert fh.read() == b"CONDDATA"


def test_unique_names(data_dirs):
    existing = ["A", "A (2)"]
    assert importexport.unique_profile_name("A", existing) == "A (3)"
    assert importexport.unique_macro_name("New", existing) == "New"
    assert importexport.unique_profile_name("", []) == "Imported Profile"


def test_export_schema_is_pinned(data_dirs):
    """Guards the wire format: exports must stay readable by older releases.

    If this test fails you are changing the MIMIC1 payload shape. Bump
    FORMAT_VERSION and make decode_import keep accepting the old shape.
    """
    macro = make_macro("pin")
    encoded = importexport.export_macro_b64(macro)
    assert encoded.startswith("MIMIC1:")

    raw = zlib.decompress(base64.b64decode(encoded[len(importexport.PREFIX) :]))
    payload = json.loads(raw.decode("utf-8"))
    assert payload["format"] == "mimic"
    assert payload["version"] == 1
    assert payload["type"] == "macro"
    assert set(payload.keys()) == {
        "format",
        "version",
        "type",
        "name",
        "macros",
        "images",
        "image_map",
    }
    assert payload["macros"][0]["name"] == "pin"
    assert importexport.FORMAT_VERSION == 1
