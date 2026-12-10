"""Check that the key map ./play prints is the one the SDL backend binds.

usage: keys_match.py <backend_sdl.c> <play output>
"""

import re
import sys

KEY_LABELS = {
    "SDLK_RETURN": "Return",
    "SDLK_ESCAPE": "Escape",
    "SDLK_F11": "F11",
}
ARROWS = {"SDLK_UP", "SDLK_DOWN", "SDLK_LEFT", "SDLK_RIGHT"}
DPAD = {"PAD_UP", "PAD_DOWN", "PAD_LEFT", "PAD_RIGHT"}
BUTTON_LABELS = {"PAD_A": "A", "PAD_B": "B", "PAD_C": "C", "PAD_START": "Start"}


def key_label(sym):
    if sym in KEY_LABELS:
        return KEY_LABELS[sym]
    match = re.fullmatch(r"SDLK_([a-z0-9])", sym)
    if not match:
        sys.exit(f"keys_match: no label for {sym}; extend KEY_LABELS")
    return match.group(1).upper()


def expected_phrases(source):
    table = re.search(r"key_bindings\[\]\s*=\s*\{(.*?)\};", source, re.S)
    if not table:
        sys.exit("keys_match: key_bindings[] not found in the backend")
    pairs = re.findall(r"\{\s*(SDLK_\w+)\s*,\s*(PAD_\w+)\s*\}", table.group(1))
    if not pairs:
        sys.exit("keys_match: key_bindings[] has no entries")
    keys_by_button = {}
    for sym, button in pairs:
        keys_by_button.setdefault(button, []).append(sym)
    phrases = []
    if DPAD & keys_by_button.keys():
        dpad_keys = {sym for button in DPAD for sym in keys_by_button.pop(button, [])}
        if dpad_keys != ARROWS:
            sys.exit(f"keys_match: the D-pad is bound to {sorted(dpad_keys)}, not the arrows")
        phrases.append("arrows = D-pad")
    for button, syms in keys_by_button.items():
        if button not in BUTTON_LABELS:
            sys.exit(f"keys_match: no label for {button}; extend BUTTON_LABELS")
        phrases.append(f"{' or '.join(key_label(s) for s in syms)} = {BUTTON_LABELS[button]}")
    if "SDLK_F11" in source and re.search(r"SDLK_RETURN\s*&&\s*\(e\.key\.keysym\.mod\s*&\s*KMOD_ALT\)", source):
        phrases.append("F11 or Alt+Return = fullscreen")
    if "SDLK_ESCAPE" in source and "SDL_WINDOWEVENT_CLOSE" in source:
        phrases.append("Escape or closing the window = quit")
    return phrases, len(pairs)


def main():
    backend, output = sys.argv[1], sys.argv[2]
    phrases, binding_count = expected_phrases(open(backend).read())
    printed = open(output).read()
    lines = [line for line in printed.splitlines() if line.startswith("Ristar keys:")]
    if len(lines) != 1:
        sys.exit("keys_match: ./play printed no 'Ristar keys:' line")
    missing = [p for p in phrases if p not in printed]
    if missing:
        sys.exit(f"keys_match: ./play does not print {missing}")
    printed_buttons = lines[0].count(" = ")
    wanted_buttons = sum(1 for p in phrases if not p.endswith(("fullscreen", "quit")))
    if printed_buttons != wanted_buttons:
        sys.exit(f"keys_match: ./play prints {printed_buttons} pad bindings, the backend has {wanted_buttons}")
    print(f"  keys: {binding_count} bindings in the backend, all {len(phrases)} phrases printed")


main()
