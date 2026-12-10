"""Check that the key map ./play prints is the one the SDL backend binds.

usage: keys_match.py <backend_sdl.c> <play output>
"""

import re
import sys

KEY_LABELS = {
    "SDLK_RETURN": "Return",
    "SDLK_F11": "F11",
}
ARROWS = {"SDLK_UP", "SDLK_DOWN", "SDLK_LEFT", "SDLK_RIGHT"}
DPAD = {"PAD_UP", "PAD_DOWN", "PAD_LEFT", "PAD_RIGHT"}
CONTROLLER_DPAD = {"DPAD_UP": "PAD_UP", "DPAD_DOWN": "PAD_DOWN", "DPAD_LEFT": "PAD_LEFT", "DPAD_RIGHT": "PAD_RIGHT"}
BUTTON_LABELS = {"PAD_A": "A", "PAD_B": "B", "PAD_C": "C", "PAD_START": "Start"}
CONTROLLER_LABELS = {"A": "A", "B": "B", "X": "X", "Y": "Y", "START": "Start", "BACK": "Back"}


def key_label(sym):
    if sym in KEY_LABELS:
        return KEY_LABELS[sym]
    match = re.fullmatch(r"SDLK_([a-z0-9])", sym)
    if not match:
        sys.exit(f"keys_match: no label for {sym}; extend KEY_LABELS")
    return match.group(1).upper()


def table(source, name, entry):
    found = re.search(name + r"\[\]\s*=\s*\{(.*?)\};", source, re.S)
    if not found:
        sys.exit(f"keys_match: {name}[] not found in the backend")
    pairs = re.findall(entry, found.group(1))
    if not pairs:
        sys.exit(f"keys_match: {name}[] has no entries")
    return pairs


def keyboard_phrases(source):
    pairs = table(source, "key_bindings", r"\{\s*(SDLK_\w+)\s*,\s*(PAD_\w+)\s*\}")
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
    return phrases, len(pairs)


def command_phrases(source):
    phrases = []
    if "SDLK_F11" in source and re.search(r"SDLK_RETURN\s*&&\s*\(e\.key\.keysym\.mod\s*&\s*KMOD_ALT\)", source):
        phrases.append("F11 or Alt+Return = fullscreen")
    if re.search(r"SDLK_q\s*&&\s*\(e\.key\.keysym\.mod\s*&\s*KMOD_CTRL\)", source) and "SDL_WINDOWEVENT_CLOSE" in source:
        phrases.append("Ctrl+Q or closing the window = quit")
    else:
        sys.exit("keys_match: the backend no longer quits on Ctrl+Q and window close; update the printed key map")
    if "SDLK_ESCAPE" in source:
        sys.exit("keys_match: the backend handles SDLK_ESCAPE again; the key map says Escape does nothing")
    phrases.append("Escape does nothing")
    return phrases


def controller_phrases(source):
    pairs = table(source, "pad_bindings", r"\{\s*SDL_CONTROLLER_BUTTON_(\w+)\s*,\s*(PAD_\w+)\s*\}")
    phrases = []
    dpad = {button: pad for button, pad in pairs if button in CONTROLLER_DPAD}
    if dpad:
        if dpad != CONTROLLER_DPAD:
            sys.exit(f"keys_match: the controller D-pad binds {dpad}, not the pad's D-pad")
        if not re.search(r"SDL_CONTROLLER_AXIS_LEFTX", source):
            sys.exit("keys_match: the key map says the left stick works, the backend never reads it")
        phrases.append("D-pad or left stick = D-pad")
    for button, pad in pairs:
        if button in CONTROLLER_DPAD:
            continue
        if button not in CONTROLLER_LABELS or pad not in BUTTON_LABELS:
            sys.exit(f"keys_match: no label for {button} or {pad}; extend the label tables")
        phrases.append(f"{CONTROLLER_LABELS[button]} = {BUTTON_LABELS[pad]}")
    return phrases, len(pairs)


def only_line(printed, prefix):
    lines = [line for line in printed.splitlines() if line.startswith(prefix)]
    if len(lines) != 1:
        sys.exit(f"keys_match: ./play printed {len(lines)} '{prefix}' lines, expected one")
    return lines[0]


def main():
    backend, output = sys.argv[1], sys.argv[2]
    source = open(backend).read()
    printed = open(output).read()
    keys, key_count = keyboard_phrases(source)
    commands = command_phrases(source)
    pad, pad_count = controller_phrases(source)
    missing = [p for p in keys + commands + pad if p not in printed]
    if missing:
        sys.exit(f"keys_match: ./play does not print {missing}")
    key_line = only_line(printed, "Ristar keys:")
    if key_line.count(" = ") != len(keys):
        sys.exit(f"keys_match: ./play prints {key_line.count(' = ')} key bindings, the backend has {len(keys)}")
    pad_line = only_line(printed, "Controller:")
    if pad_line.count(" = ") != len(pad):
        sys.exit(f"keys_match: ./play prints {pad_line.count(' = ')} controller bindings, the backend has {len(pad)}")
    print(f"  keys: {key_count} key and {pad_count} controller bindings in the backend, "
          f"all {len(keys) + len(commands) + len(pad)} phrases printed")


main()
