"""Pure action-sequence logic: condition evaluation and variable substitution.

Everything here is screen-free and unit-testable: the caller injects a
``finder`` callable for the actual image/OCR lookup and passes a plain
variables dict for placeholder substitution.  No cv2 / Tk imports on purpose.
"""

import logging
import re
from typing import Any, Callable, Dict, List, Optional

from .models import Action

logger = logging.getLogger(__name__)

#: Maximum nesting depth at which a ``condition`` action is still executed.
#: A condition at depth >= this value is ignored by the worker (and the
#: action editor stops offering the type at this depth).
MAX_CONDITION_DEPTH = 3

#: Placeholder names accepted by :func:`substitute_variables`.
_VAR_PATTERN = re.compile(r"\{([A-Za-z_][A-Za-z0-9_]*)\}")

#: Callable that performs the real screen lookup for a condition check.
#: Arguments: ``(check, template_path, target_text, confidence, context)``.
ConditionFinder = Callable[[str, str, str, float, Dict[str, Any]], Any]


def substitute_variables(text: str, variables: Dict[str, str]) -> str:
    """Replace ``{name}`` placeholders in *text* from *variables*.

    - Unknown variable names substitute as an empty string.
    - A literal ``{{`` escapes to a single ``{``.
    - Unmatched braces are left untouched.
    """
    if not text:
        return ""
    variables = variables or {}
    out: List[str] = []
    i = 0
    n = len(text)
    while i < n:
        ch = text[i]
        if ch == "{":
            if i + 1 < n and text[i + 1] == "{":
                out.append("{")
                i += 2
                continue
            m = _VAR_PATTERN.match(text, i)
            if m:
                out.append(str(variables.get(m.group(1), "")))
                i = m.end()
                continue
        out.append(ch)
        i += 1
    return "".join(out)


def evaluate_condition(
    params: Dict[str, Any],
    context: Dict[str, Any],
    finder: ConditionFinder,
) -> Any:
    """Normalize a ``condition`` action's params and delegate the screen check.

    *params* is the raw params dict of the condition action; *context* carries
    macro-level defaults (e.g. ``template_path``, ``confidence``).  *finder*
    performs the actual lookup and must return ``(found: bool, info)``; the
    pair is returned unchanged so callers can use *info* (match tuple, OCR
    text, ...) for logging or match visualization.
    """
    params = params or {}
    context = context or {}
    raw_check = str(params.get("check") or context.get("check") or "image")
    check = "text" if raw_check.lower() in ("text", "ocr") else "image"
    template_path = str(params.get("template_path") or "") or str(
        context.get("template_path") or ""
    )
    target_text = str(params.get("target_text") or "")
    try:
        confidence = float(params.get("confidence", context.get("confidence", 0.85)))
    except (TypeError, ValueError):
        confidence = 0.85
    return finder(check, template_path, target_text, confidence, context)


def branch_key(found: bool) -> str:
    """Return the params key of the sub-action list for the taken branch."""
    return "then" if found else "else"


def webhook_color_int(hex_color: Any) -> Optional[int]:
    """Parse an embed color like ``"#5865F2"`` into the int Discord expects.

    Accepts an optional leading ``#`` and returns ``None`` for blank or
    malformed input (the field is then omitted, so Discord uses its default).
    """
    text = str(hex_color or "").strip().lstrip("#")
    if not text:
        return None
    try:
        value = int(text, 16)
    except ValueError:
        return None
    if not 0 <= value <= 0xFFFFFF:
        return None
    return value


def build_webhook_payload(
    params: Dict[str, Any], variables: Optional[Dict[str, str]] = None
) -> Dict[str, Any]:
    """Build the JSON body for a ``webhook`` action from its raw params.

    Blank fields are omitted entirely (Discord rejects empty strings for
    e.g. ``username``), ``{var}`` placeholders are substituted from
    *variables*, and the embed is only included when it has a title or a
    description.  Returns an empty dict when there is nothing to send.
    """
    params = params or {}
    variables = variables or {}

    def sub(key: str) -> str:
        return substitute_variables(str(params.get(key, "") or ""), variables).strip()

    payload: Dict[str, Any] = {}
    content = sub("content")
    if content:
        payload["content"] = content
    username = sub("username")
    if username:
        payload["username"] = username

    title = sub("embed_title")
    description = sub("embed_description")
    if title or description:
        embed: Dict[str, Any] = {}
        if title:
            embed["title"] = title
        if description:
            embed["description"] = description
        color = webhook_color_int(params.get("embed_color"))
        if color is not None:
            embed["color"] = color
        payload["embeds"] = [embed]
    return payload


def actions_from_raw(raw_actions: Any) -> List[Action]:
    """Convert raw action dicts (as stored inside condition params) into
    :class:`~mimic.models.Action` objects.

    Malformed entries are skipped with a warning instead of aborting the
    whole branch.
    """
    actions: List[Action] = []
    if not isinstance(raw_actions, (list, tuple)):
        return actions
    for raw in raw_actions:
        if isinstance(raw, Action):
            actions.append(raw)
            continue
        if not isinstance(raw, dict):
            logger.warning("Ignoring malformed sub-action: %r", raw)
            continue
        try:
            actions.append(
                Action(type=str(raw.get("type") or ""), params=dict(raw.get("params") or {}))
            )
        except Exception as exc:  # defensive: never kill a run over one entry
            logger.warning("Ignoring malformed sub-action %r: %s", raw, exc)
    return actions
