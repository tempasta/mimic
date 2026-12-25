"""Tests for multi-scale template matching (P12) in mimic.capture.

Scenes/templates are built synthetically with numpy + cv2 — no file
fixtures.  Every test restores the module-level multi-scale flag via
try/finally so state never leaks between tests.
"""

import cv2
import numpy as np
import pytest

from mimic import capture

# Confidence used by the scale-sensitivity tests.  Seeded noise decorrelates
# hard under resize (~0.17 cross-scale) while the correctly rescaled template
# still matches at ~1.0, so 0.8 leaves a wide margin in both directions.
CONFIDENCE = 0.8


def make_scene() -> tuple:
    """400x300 BGR scene with a distinctive 40x40 noise patch at (200, 100)."""
    rng = np.random.default_rng(1234)
    patch = rng.integers(0, 256, size=(40, 40, 3), dtype=np.uint8)
    scene = rng.integers(0, 256, size=(300, 400, 3), dtype=np.uint8)
    scene[100:140, 200:240] = patch
    return scene, patch


def set_flag(value: bool):
    """Set the multi-scale flag, returning the previous value for restore()."""
    previous = capture.get_multi_scale()
    capture.set_multi_scale(value)
    return previous


@pytest.fixture()
def restore_flag():
    """Guarantee the multi-scale flag is restored after each test."""
    previous = capture.get_multi_scale()
    yield
    capture.set_multi_scale(previous)


def test_same_scale_match_found(restore_flag):
    """(a) A native-size template matches its scene with the flag off."""
    previous = set_flag(False)
    assert previous is False  # default must be OFF (pre-change behavior)
    try:
        scene, patch = make_scene()
        match = capture.match_template(scene, patch, CONFIDENCE, grayscale=True)
        assert match is not None
        x, y, score = match
        assert (x, y) == (200, 100)
        assert score >= CONFIDENCE
    finally:
        capture.set_multi_scale(previous)


def test_scaled_scene_needs_multi_scale(restore_flag):
    """(b) A ~10% larger scene defeats single-scale but not multi-scale."""
    scene, patch = make_scene()
    big_scene = cv2.resize(scene, (440, 330), interpolation=cv2.INTER_LINEAR)

    previous = set_flag(False)
    try:
        single = capture.match_template(big_scene, patch, CONFIDENCE, grayscale=True)
        assert single is None, f"expected single-scale miss, got {single}"
    finally:
        capture.set_multi_scale(previous)

    previous = set_flag(True)
    try:
        multi = capture.match_template(big_scene, patch, CONFIDENCE, grayscale=True)
        assert multi is not None
        x, y, score = multi
        # 1.1x-resized template top-left inside the scaled scene.
        assert (x, y) == (220, 110)
        assert score >= CONFIDENCE
        # Match rect must be inside the original screen's pixel space.
        assert 0 <= x and x + 44 <= big_scene.shape[1]
        assert 0 <= y and y + 44 <= big_scene.shape[0]
    finally:
        capture.set_multi_scale(previous)


def test_flag_off_matches_underlying_single_scale_path(restore_flag):
    """(c) Flag off == pre-change behavior, exactly, on a small scene."""
    previous = set_flag(False)
    try:
        scene, patch = make_scene()
        result = capture.match_template(scene, patch, CONFIDENCE, grayscale=True)

        # Recompute the underlying single-scale path by hand (pre-P12 logic).
        expected = None
        gray_screen = cv2.cvtColor(scene, cv2.COLOR_BGR2GRAY)
        gray_tpl = cv2.cvtColor(patch, cv2.COLOR_BGR2GRAY)
        res = cv2.matchTemplate(gray_screen, gray_tpl, cv2.TM_CCOEFF_NORMED)
        _, max_val, _, max_loc = cv2.minMaxLoc(res)
        if max_val >= CONFIDENCE:
            expected = (int(max_loc[0]), int(max_loc[1]), float(max_val))
        assert result == expected
    finally:
        capture.set_multi_scale(previous)


def test_flag_off_coarse_path_unchanged(restore_flag):
    """(c) Flag off == pre-change behavior through the P3 coarse refine too."""
    rng = np.random.default_rng(4321)
    patch = rng.integers(0, 256, size=(40, 40, 3), dtype=np.uint8)
    scene = rng.integers(0, 256, size=(600, 800, 3), dtype=np.uint8)  # > 400k px
    scene[300:340, 400:440] = patch

    previous = set_flag(False)
    try:
        result = capture.match_template(scene, patch, CONFIDENCE, coarse=True, grayscale=True)
        expected = capture._match_single_scale(
            cv2.cvtColor(scene, cv2.COLOR_BGR2GRAY),
            cv2.cvtColor(patch, cv2.COLOR_BGR2GRAY),
            CONFIDENCE,
            coarse=True,
        )
        assert result == expected
        assert result is not None
        assert result[0] == 400 and result[1] == 300
    finally:
        capture.set_multi_scale(previous)


def test_flag_read_at_match_time(restore_flag):
    """The flag is consulted per call, not baked in at import."""
    scene, patch = make_scene()
    previous = set_flag(False)
    try:
        off = capture.match_template(scene, patch, CONFIDENCE, grayscale=True)
        capture.set_multi_scale(True)
        on = capture.match_template(scene, patch, CONFIDENCE, grayscale=True)
        # Same scene/template: whichever path runs, the answer must agree.
        assert off == on
    finally:
        capture.set_multi_scale(previous)


def test_smaller_scene_also_matched(restore_flag):
    """A ~10% smaller scene is recovered via the 0.9 retry scale."""
    scene, patch = make_scene()
    small_scene = cv2.resize(scene, (360, 270), interpolation=cv2.INTER_AREA)

    previous = set_flag(False)
    try:
        assert capture.match_template(small_scene, patch, CONFIDENCE, grayscale=True) is None
    finally:
        capture.set_multi_scale(previous)

    previous = set_flag(True)
    try:
        multi = capture.match_template(small_scene, patch, CONFIDENCE, grayscale=True)
        assert multi is not None
        x, y, score = multi
        assert score >= CONFIDENCE
        assert x == pytest.approx(180, abs=2)  # 200 * 0.9
        assert y == pytest.approx(90, abs=2)  # 100 * 0.9
    finally:
        capture.set_multi_scale(previous)


def test_best_score_across_scales_wins(restore_flag):
    """Among the retried scales, the highest-scoring match is returned."""
    scene, patch = make_scene()
    small_scene = cv2.resize(scene, (360, 270), interpolation=cv2.INTER_AREA)
    previous = set_flag(True)
    try:
        multi = capture.match_template(small_scene, patch, CONFIDENCE, grayscale=True)
        assert multi is not None
        # The exact 0.9 scale scores ~1.0; nothing better may exist, but the
        # winner must be the max over what the retries produced.
        candidates = []
        gray_scene = cv2.cvtColor(small_scene, cv2.COLOR_BGR2GRAY)
        gray_patch = cv2.cvtColor(patch, cv2.COLOR_BGR2GRAY)
        for factor in capture._MULTI_SCALE_FACTORS:
            # Mirror the real pipeline: convert to gray first, then resize
            # the grayscale template (gray(resize(x)) != resize(gray(x))).
            resized = capture._resize_template(gray_patch, factor)
            m = capture._match_single_scale(gray_scene, resized, CONFIDENCE, coarse=True)
            if m is not None:
                candidates.append(m)
        assert candidates, "expected at least one retry scale to hit"
        best = max(candidates, key=lambda m: m[2])
        assert multi[2] == pytest.approx(best[2])
    finally:
        capture.set_multi_scale(previous)
