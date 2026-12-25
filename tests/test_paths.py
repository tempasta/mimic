"""Tests for mimic.paths."""

import os

from mimic import paths


def test_abs_rel_round_trip(data_dirs):
    target = data_dirs / "data" / "assets" / "img.png"
    target.parent.mkdir(parents=True)
    target.write_bytes(b"x")

    rel = paths.rel_path(str(target))
    assert not os.path.isabs(rel)
    assert rel.replace("\\", "/").startswith("data/")
    assert os.path.normpath(paths.abs_path(rel)) == os.path.normpath(str(target))


def test_abs_path_passes_through_absolute(data_dirs):
    absolute = str(data_dirs / "elsewhere.png")
    assert paths.abs_path(absolute) == absolute


def test_abs_path_empty(data_dirs):
    assert paths.abs_path("") == ""


def test_slugify():
    assert paths.slugify("My Game!") == "My_Game"
    assert paths.slugify("  ") == "profile"
    assert paths.slugify("clean-name_1") == "clean-name_1"


def test_sanitize_filename_strips_directories():
    assert paths.sanitize_filename(r"..\evil/img.png") == "img.png"
    assert paths.sanitize_filename("") == "image.png"


def test_unique_path_avoids_collisions(tmp_path):
    first = paths.unique_path(str(tmp_path), "shot.png")
    assert first == os.path.join(str(tmp_path), "shot.png")
    open(first, "w").close()
    second = paths.unique_path(str(tmp_path), "shot.png")
    assert second.endswith("shot_1.png")


def test_atomic_write_json_round_trip(tmp_path):
    target = tmp_path / "out.json"
    payload = {"a": 1, "b": ["x", "y"]}
    paths.atomic_write_json(str(target), payload)
    assert target.read_text(encoding="utf-8") == paths.json.dumps(payload, indent=2)
    assert not (tmp_path / "out.json.tmp").exists()
