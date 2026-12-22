#!/usr/bin/env python3
"""Check hand-written functions against the translated original on generated machine states."""
import argparse
import concurrent.futures
import hashlib
import json
import os
import re
import secrets
import shutil
import struct
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))


ROM = os.path.join(ROOT, "rom", "ristar.md")
NAMES_DIR = os.path.join(ROOT, "build", "gen")
NAMES_HEADER = os.path.join(NAMES_DIR, "names.h")
WORK_ROOT = os.path.join(ROOT, "build", "work", "verify_leaf")
HAND_DIR = os.path.join(ROOT, "src", "game", "hand")
REPLACEMENTS = os.path.join(ROOT, "src", "game", "replacements.txt")
PLATFORM = os.path.join(ROOT, "src", "platform")
GAME_MK = os.path.join(ROOT, "Makefile")
PLATFORM_HEADERS = ("m68k.h", "m68k_hand.h", "bus.h")
HEADER_DEPS = [os.path.join(PLATFORM, name) for name in PLATFORM_HEADERS]

DEFAULT_STATES = 20000
CONSTANT_POOL_CAP = 64

RAM_BASE = 0x00E00000


ALLOWED_RDWR = frozenset({"rd8", "rd16", "rd32", "wr8", "wr16", "wr32"})
ALLOWED_DIVIDE_TRAP = frozenset({"m68k_divide_by_zero"})
COMPILER_RUNTIME = frozenset({"memset", "memcpy", "__stack_chk_fail"})
UNDEFINED_GAME = frozenset({
    "m68k_sync", "m68k_jump", "m68k_trap", "rom", "rom_size", "ram",
    "io_read8", "io_read16", "io_write8", "io_write16",
}) | COMPILER_RUNTIME
UNDEFINED_HARNESS = ALLOWED_RDWR | {"m68k_sync", "m68k_jump", "m68k_trap"} \
    | COMPILER_RUNTIME
UBSAN_HANDLERS = (
    "add_overflow", "sub_overflow", "mul_overflow", "negate_overflow",
    "divrem_overflow", "shift_out_of_bounds", "out_of_bounds",
    "type_mismatch_v1", "pointer_overflow", "load_invalid_value",
    "builtin_unreachable", "implicit_conversion", "nonnull_arg",
    "vla_bound_not_positive", "float_cast_overflow", "alignment_assumption",
    "invalid_builtin", "function_type_mismatch", "missing_return",
    "nonnull_return_v1", "nullability_arg", "nullability_return_v1",
)
UNDEFINED_SANITIZER = UNDEFINED_HARNESS | {
    "__ubsan_handle_%s_abort" % name for name in UBSAN_HANDLERS
} | {
    "__asan_init", "__asan_version_mismatch_check_v8",
    "__asan_register_elf_globals", "__asan_unregister_elf_globals",
    "__asan_register_globals", "__asan_unregister_globals",
    "__asan_before_dynamic_init", "__asan_after_dynamic_init",
    "__asan_handle_no_return", "__asan_option_detect_stack_use_after_return",
    "__asan_memcpy", "__asan_memset", "__asan_memmove",
    "__asan_alloca_poison", "__asan_allocas_unpoison",
    "__asan_report_load_n", "__asan_report_store_n",
    "__asan_loadN", "__asan_storeN",
    "__sanitizer_cov_trace_pc_guard", "__sanitizer_cov_trace_pc_guard_init",
    # ubsan's check that the _Noreturn m68k_trap does not return; it has no
    # _abort variant.
    "__ubsan_handle_builtin_unreachable",
} | {
    "__asan_report_%s%d" % (kind, size)
    for kind in ("load", "store") for size in (1, 2, 4, 8, 16)
} | {
    "__asan_%s%d" % (kind, size)
    for kind in ("load", "store") for size in (1, 2, 4, 8, 16)
} | {
    "__asan_stack_malloc_%d" % index for index in range(11)
} | {
    "__asan_stack_free_%d" % index for index in range(11)
} | {
    "__asan_set_shadow_%02x" % value for value in (0, 0xf1, 0xf2, 0xf3,
                                                    0xf5, 0xf8)
}
SANITIZER_DEFINED = frozenset({
    "___asan_globals_registered", "__start_asan_globals",
    "__stop_asan_globals", "__start___sancov_guards",
    "__stop___sancov_guards",
})


class VerifyError(Exception):
    pass


def address(text):
    try:
        value = int(text, 16)
    except (TypeError, ValueError):
        raise VerifyError("invalid address %r" % (text,))
    return value & 0xFFFFFF


class Candidate:
    __slots__ = ("source_path", "source", "sync")


def sync_list(text):
    points = []
    for item in (text or "").split(","):
        item = item.strip()
        if item:
            points.append(address(item))
    if len(set(points)) != len(points):
        raise VerifyError("duplicate sync address in %r" % text)
    return sorted(points)


def replacements():
    rows = {}
    with open(REPLACEMENTS, "r", encoding="utf-8") as handle:
        for line in handle:
            fields = line.split()
            if len(fields) == 3:
                rows[address(fields[0])] = sync_list(fields[2][len("sync="):])
    return rows


def load_candidate(fn):
    rows = replacements()
    if fn not in rows:
        raise VerifyError("add '%06X hand_%06X sync=...' to src/game/replacements.txt"
                          % (fn, fn))
    candidate = Candidate()
    candidate.source_path = os.path.join(HAND_DIR, "fn_%06X.c" % fn)
    try:
        with open(candidate.source_path, "r", encoding="utf-8") as handle:
            candidate.source = handle.read()
    except (OSError, UnicodeDecodeError) as error:
        raise VerifyError("cannot read %s: %s" % (candidate.source_path, error))
    candidate.sync = rows[fn]
    return candidate


C_KEYWORDS = frozenset((
    "auto break case char const continue default do double else enum extern "
    "float for goto if inline int long register restrict return short signed "
    "sizeof static struct switch typedef union unsigned void volatile while "
    "_Bool asm typeof typeof_unqual"
).split())
PUNCTUATORS = (
    "...", "<<=", ">>=", "->", "++", "--", "<<", ">>", "<=", ">=", "==",
    "!=", "&&", "||", "*=", "/=", "%=", "+=", "-=", "&=", "^=", "|=", "##",
    "[", "]", "(", ")", "{", "}", ".", "&", "*", "+", "-", "~", "!", "/",
    "%", "<", ">", "^", "|", "?", ":", ";", "=", ",", "#",
)
DIGRAPHS = ("<:", ":>", "<%", "%>", "%:")
IDENT_RE = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
NUMBER_RE = re.compile(r"\.?[0-9](?:[eEpP][+-]|[A-Za-z0-9_.])*")
HEX_SYNC_RE = re.compile(r"0x[0-9A-Fa-f]+")


class Token:
    __slots__ = ("kind", "text", "line", "start", "end", "first")

    def __init__(self, kind, text, line, start, end, first):
        self.kind = kind
        self.text = text
        self.line = line
        self.start = start
        self.end = end
        self.first = first


class LintError(Exception):
    pass


def lex_c(text, strict):
    tokens = []
    index = 0
    length = len(text)
    line = 1
    first = True
    while index < length:
        char = text[index]
        if char == "\n":
            line += 1
            first = True
            index += 1
            continue
        if char in " \t\r\f\v":
            index += 1
            continue
        if not strict and text.startswith("\\\n", index):
            index += 2
            continue
        if text.startswith("//", index):
            end = text.find("\n", index)
            index = length if end < 0 else end
            continue
        if text.startswith("/*", index):
            end = text.find("*/", index + 2)
            if end < 0:
                raise LintError("line %d: unterminated comment" % line)
            line += text.count("\n", index, end)
            index = end + 2
            continue
        if strict:
            if text.startswith("??", index):
                raise LintError("line %d: '??' (a trigraph in strict C "
                                "modes)" % line)
            for digraph in DIGRAPHS:
                if text.startswith(digraph, index):
                    raise LintError("line %d: digraph %r" % (line, digraph))
            if ord(char) > 127:
                raise LintError("line %d: non-ASCII character outside a "
                                "comment" % line)
        match = IDENT_RE.match(text, index)
        if match:
            word = match.group(0)
            end = match.end()
            if not (word in ("L", "u", "U", "u8") and end < length
                    and text[end] in "\"'"):
                tokens.append(Token("id", word, line, index, end, first))
                first = False
                index = end
                continue
            index = end
            char = text[index]
        match = NUMBER_RE.match(text, index)
        if match:
            tokens.append(Token("num", match.group(0), line, index,
                                match.end(), first))
            first = False
            index = match.end()
            continue
        if char in "\"'":
            end = index + 1
            while end < length and text[end] != char:
                if text[end] == "\n":
                    raise LintError("line %d: unterminated literal" % line)
                end += 2 if text[end] == "\\" else 1
            tokens.append(Token("str" if char == '"' else "chr",
                                text[index:end + 1], line, index, end + 1,
                                first))
            first = False
            index = end + 1
            continue
        for punctuator in PUNCTUATORS:
            if text.startswith(punctuator, index):
                tokens.append(Token("punct", punctuator, line, index,
                                    index + len(punctuator), first))
                first = False
                index += len(punctuator)
                break
        else:
            raise LintError("line %d: unexpected character %r"
                            % (line, char))
    return tokens


def directive_lines(tokens):
    lines = {}
    for token in tokens:
        lines.setdefault(token.line, []).append(token)
    return {line: items for line, items in lines.items()
            if items[0].first and items[0].text == "#"}


def sync_and_register_errors(source, fn, declared_sync, registers):
    tokens = lex_c(source, strict=True)
    directives = directive_lines(tokens)
    code = [token for token in tokens if token.line not in directives]
    errors = []
    for kind, index in sorted(set(re.findall(r"c->([da])\[(\w+)\]", source))):
        if not re.fullmatch(r"[0-7]", index) \
                or (kind, int(index)) not in registers:
            errors.append("uses %s%s, a register the original never reads or "
                          "writes (its value in the game is not what the "
                          "harness generates)" % (kind, index))

    hand_name = "hand_%06X" % fn
    found = []
    for position, token in enumerate(code):
        if token.text != "SYNC":
            continue
        argument = code[position + 2] if position + 2 < len(code) else None
        closing = code[position + 3] if position + 3 < len(code) else None
        if position + 1 >= len(code) or code[position + 1].text != "(" \
                or argument is None or closing is None \
                or closing.text != ")" \
                or not HEX_SYNC_RE.fullmatch(argument.text):
            errors.append("line %d: SYNC argument is not a hexadecimal "
                          "address literal" % token.line)
            continue
        found.append(int(argument.text, 16) & 0xFFFFFF)
    declared = set(declared_sync) | {fn}
    for point in sorted(set(found) - declared):
        errors.append("SYNC(0x%06X) is not declared in the sync list"
                      % point)
    for point in sorted(declared - set(found)):
        errors.append("declared sync point 0x%06X has no SYNC" % point)
    for position, token in enumerate(code):
        if token.text == hand_name and position + 1 < len(code) \
                and code[position + 1].text == "(":
            body = position
            while body < len(code) and code[body].text != "{":
                body += 1
            expected = ["SYNC", "(", None, ")", ";"]
            window = code[body + 1:body + 6]
            if len(window) != 5 or any(
                    want is not None and item.text != want
                    for want, item in zip(expected, window)) \
                    or not HEX_SYNC_RE.fullmatch(window[2].text) \
                    or int(window[2].text, 16) & 0xFFFFFF != fn:
                errors.append("the first statement is not SYNC(0x%06X);"
                              % fn)
            break
    return errors


def candidate_lines_of_expansion(expanded, copy_path):
    lines = []
    current = None
    target = os.path.realpath(copy_path)
    marker = re.compile(r'^#\s*(?:line\s+)?(\d+)\s+"([^"]*)"')
    number = 0
    for raw in expanded.splitlines():
        match = marker.match(raw)
        if match:
            number = int(match.group(1))
            name = match.group(2)
            current = os.path.realpath(name) if name and not name.startswith(
                "<") else name
            continue
        if raw.lstrip().startswith("#"):
            if current == target:
                lines.append((number, raw))
            number += 1
            continue
        if current == target:
            lines.append((number, raw))
        number += 1
    return lines


_JUMP_TO_PREFIX = ["do", "{", "(", "c", ")", "->", "pc", "=", "("]
_JUMP_TO_MIDDLE = ["&", "0xFFFFFFu", ";", "(", "c", ")", "->", "jump_from",
                   "=", "("]
_JUMP_TO_SUFFIX = [";", "(", "c", ")", "->", "jump_kind", "="]
_JUMP_TO_TAIL = [";", "__attribute__", "(", "(", "musttail", ")", ")",
                 "return", "m68k_jump", "(", "(", "c", ")", ")", ";", "}",
                 "while", "(", "0", ")", ";"]


def _balanced_close(tokens, open_index):
    depth = 0
    for position in range(open_index, len(tokens)):
        text = tokens[position].text
        if text == "(":
            depth += 1
        elif text == ")":
            depth -= 1
            if depth == 0:
                return position
    return None


def _match_texts(tokens, start, texts):
    if start + len(texts) > len(tokens):
        return False
    return all(tokens[start + offset].text == text
               for offset, text in enumerate(texts))


def strip_jump_to_expansions(tokens):
    kept = []
    index = 0
    while index < len(tokens):
        if _match_texts(tokens, index, _JUMP_TO_PREFIX):
            target_open = index + 8
            target_close = _balanced_close(tokens, target_open)
            middle = target_close + 1 if target_close is not None else -1
            if middle >= 0 and _match_texts(tokens, middle,
                                            _JUMP_TO_MIDDLE):
                origin_open = middle + len(_JUMP_TO_MIDDLE) - 1
                origin_close = _balanced_close(tokens, origin_open)
                suffix = origin_close + 1 if origin_close is not None else -1
                if suffix >= 0 and _match_texts(tokens, suffix,
                                                _JUMP_TO_SUFFIX):
                    jump_kind = suffix + len(_JUMP_TO_SUFFIX)
                    tail = jump_kind + 1
                    if (jump_kind < len(tokens)
                            and tokens[jump_kind].kind == "chr"
                            and _match_texts(tokens, tail, _JUMP_TO_TAIL)):
                        end = tail + len(_JUMP_TO_TAIL)
                        target_tokens = tokens[target_open + 1:target_close]
                        if not (len(target_tokens) == 1
                                and target_tokens[0].kind == "num"):
                            kept.extend(target_tokens)
                        index = end
                        continue
        kept.append(tokens[index])
        index += 1
    return kept


def hand_seed_literals(expanded, copy_path):
    tokens = preprocessed_code_tokens(expanded, copy_path)
    exempt = call_argument_indices(tokens, ("CHARGE", "m68k_charge",
                                            "m68k_refresh_skip"))
    values = set()
    for index, token in enumerate(tokens):
        if token.kind != "num" or index in exempt:
            continue
        value = integer_literal_value(token.text)
        if value is not None:
            values.add(value)
    return values


def _fold_apply(op, left, right):
    if op == "+":
        return (left + right) & 0xFFFFFFFF
    if op == "-":
        return (left - right) & 0xFFFFFFFF
    if op == "*":
        return (left * right) & 0xFFFFFFFF
    if op in ("/", "%"):
        if right == 0:
            return None
        return (left // right if op == "/" else left % right) & 0xFFFFFFFF
    if op in ("<<", ">>"):
        if right >= 32:
            return None
        return ((left << right) & 0xFFFFFFFF) if op == "<<" \
            else (left >> right)
    if op == "&":
        return left & right
    if op == "|":
        return left | right
    if op == "^":
        return left ^ right
    if op == "==":
        return int(left == right)
    if op == "!=":
        return int(left != right)
    if op == "<":
        return int(left < right)
    if op == "<=":
        return int(left <= right)
    if op == ">":
        return int(left > right)
    if op == ">=":
        return int(left >= right)
    if op == "&&":
        return int(bool(left) and bool(right))
    if op == "||":
        return int(bool(left) or bool(right))
    return None


def preprocessed_code_tokens(expanded, copy_path):
    lines = candidate_lines_of_expansion(expanded, copy_path)
    by_line = {}
    for number, raw in lines:
        if raw.lstrip().startswith("#"):
            continue
        by_line[number] = by_line.get(number, "") + " " + raw
    last = max(by_line) if by_line else 0
    text = "\n".join(by_line.get(number, "")
                     for number in range(1, last + 1))
    try:
        tokens = lex_c(text, strict=False)
    except LintError:
        return []
    return strip_jump_to_expansions(tokens)


def _matching_close(tokens, open_index):
    opening = tokens[open_index].text
    closing = {"(": ")", "{": "}", "[": "]"}[opening]
    depth = 0
    for pos in range(open_index, len(tokens)):
        text = tokens[pos].text
        if text == opening:
            depth += 1
        elif text == closing:
            depth -= 1
            if depth == 0:
                return pos
    return None


FOLD_CAST_WORDS = frozenset({
    "int", "unsigned", "signed", "long", "short", "char", "const",
    "int8_t", "int16_t", "int32_t", "int64_t", "uint8_t", "uint16_t",
    "uint32_t", "uint64_t", "intptr_t", "uintptr_t", "size_t",
})


def _split_args(tokens, open_index, close_index):
    segments = []
    start = open_index + 1
    depth = 0
    for pos in range(open_index + 1, close_index):
        text = tokens[pos].text
        if text in "([{":
            depth += 1
        elif text in ")]}":
            depth -= 1
        elif text == "," and depth == 0:
            segments.append((start, pos))
            start = pos + 1
    segments.append((start, close_index))
    return segments


def _strip_arg_tokens(items):
    kept = []
    for token in items:
        if token.text in ("(", ")"):
            continue
        if token.kind == "id" and token.text in FOLD_CAST_WORDS:
            continue
        kept.append(token)
    return kept


def clock_accumulator_contexts(tokens):
    scopes = []
    i = 0
    header_start = 0
    while i < len(tokens):
        token = tokens[i]
        if token.text == "{":
            close = _matching_close(tokens, i)
            if close is None:
                break
            header = tokens[header_start:i]
            open_paren = None
            close_paren = None
            if i > 0 and tokens[i - 1].text == ")":
                depth = 0
                for pos in range(i - 1, header_start - 1, -1):
                    if tokens[pos].text == ")":
                        depth += 1
                    elif tokens[pos].text == "(":
                        depth -= 1
                        if depth == 0:
                            open_paren = pos
                            close_paren = i - 1
                            break
            name = None
            if open_paren is not None and open_paren > header_start:
                candidate = tokens[open_paren - 1]
                if candidate.kind == "id":
                    name = candidate.text
            is_static = any(item.text == "static" for item in header)
            params = []

            if open_paren is not None:
                for index, (start, end) in enumerate(
                        _split_args(tokens, open_paren, close_paren)):
                    segment = tokens[start:end]
                    if not segment:
                        continue
                    has_int = any(item.text == "int" for item in segment)
                    has_star = any(item.text == "*" for item in segment)
                    if has_int and has_star and segment[-1].kind == "id":
                        params.append({
                            "name": segment[-1].text,
                            "index": start + len(segment) - 1,
                            "param_index": index,
                        })
            scopes.append({
                "name": name,
                "name_index": open_paren - 1 if open_paren else None,
                "static": is_static,
                "body_start": i,
                "body_end": close,
                "params": params,
            })
            i = close + 1
            header_start = i
            continue
        if token.text == ";":
            header_start = i + 1
        i += 1

    variables = []
    for scope in scopes:
        for param in scope["params"]:
            variables.append({
                "name": param["name"], "scope": scope,
                "decl": {param["index"]}, "param": True,
                "helper": scope, "param_index": param["param_index"],
            })
        for pos in range(scope["body_start"] + 1, scope["body_end"]):
            token = tokens[pos]
            if token.text != "int" or pos + 1 >= scope["body_end"]:
                continue
            nxt = tokens[pos + 1]
            if nxt.kind != "id" or nxt.text in C_KEYWORDS:
                continue
            if pos + 2 < scope["body_end"] and tokens[pos + 2].text == "(":
                continue
            variables.append({
                "name": nxt.text, "scope": scope, "decl": {pos + 1},
                "param": False, "helper": None, "param_index": None,
            })

    occ_to_var = {}
    for index, var in enumerate(variables):
        scope = var["scope"]
        occurrences = set(var["decl"])
        for pos in range(scope["body_start"] + 1, scope["body_end"]):
            if tokens[pos].kind == "id" and tokens[pos].text == var["name"]:
                occurrences.add(pos)
        var["occurrences"] = occurrences
        for pos in occurrences:
            occ_to_var[pos] = index

    helper_by_name = {}
    for scope in scopes:
        if scope["static"] and scope["name"]:
            helper_by_name[scope["name"]] = scope
    helper_scopes = {id(scope) for scope in helper_by_name.values()}
    helper_param_vars = {}
    for var_index, var in enumerate(variables):
        if var["param"] and var["helper"] is not None and \
                id(var["helper"]) in helper_scopes:
            helper_param_vars[(id(var["helper"]), var["param_index"])] = \
                var_index
    helper_param_set = set(helper_param_vars.values())

    call_arg_to_param = {}
    helper_param_callers = {}
    for index, token in enumerate(tokens):
        if token.kind != "id" or token.text not in helper_by_name:
            continue
        helper = helper_by_name[token.text]
        if index == helper["name_index"] or index + 1 >= len(tokens) or \
                tokens[index + 1].text != "(":
            continue
        close = _matching_close(tokens, index + 1)
        if close is None:
            continue
        for arg_index, (start, end) in enumerate(
                _split_args(tokens, index + 1, close)):
            param = next(
                (item for item in helper["params"]
                 if item["param_index"] == arg_index), None)
            if param is None:
                continue
            target_var = helper_param_vars.get((id(helper), arg_index))
            if target_var is None:
                continue
            items = tokens[start:end]
            if len(items) == 1 and items[0].kind == "id":
                name_index = start
            elif len(items) == 2 and items[0].text == "&" and \
                    items[1].kind == "id":
                name_index = start + 1
            else:
                helper_param_callers.setdefault(target_var, []).append(None)
                continue
            caller_var = occ_to_var.get(name_index)
            call_arg_to_param[name_index] = target_var
            helper_param_callers.setdefault(target_var, []).append(caller_var)

    charge_tokens = set()
    for index, token in enumerate(tokens):
        if token.kind != "id" or token.text not in ("m68k_charge", "CHARGE"):
            continue
        if index + 1 >= len(tokens) or tokens[index + 1].text != "(":
            continue
        close = _matching_close(tokens, index + 1)
        if close is None:
            continue
        args = _split_args(tokens, index + 1, close)
        if not args:
            continue
        start, end = args[-1]
        kept = _strip_arg_tokens(tokens[start:end])
        if len(kept) == 1 and kept[0].kind == "id":
            for pos in range(start, end):
                if tokens[pos] is kept[0]:
                    charge_tokens.add(pos)
                    break

    base_ok = {}
    arg_deps = {}
    for var_index, var in enumerate(variables):
        ok = not (var["param"] and var_index not in helper_param_set)
        deps = set()
        if ok:
            for pos in var["occurrences"]:
                if pos in var["decl"]:
                    continue
                if pos + 1 < len(tokens) and \
                        tokens[pos + 1].text in ("=", "+="):
                    continue
                if pos in charge_tokens:
                    continue
                if pos in call_arg_to_param:
                    deps.add(call_arg_to_param[pos])
                    continue
                ok = False
                break
        base_ok[var_index] = ok
        arg_deps[var_index] = deps

    qualified = {index for index in range(len(variables))
                 if base_ok[index]}
    while True:
        keep = set()
        for index in qualified:
            if any(dep not in qualified for dep in arg_deps[index]):
                continue
            if index in helper_param_set:
                callers = helper_param_callers.get(index, [])
                if not callers or any(caller is None or caller not in qualified
                                      for caller in callers):
                    continue
            keep.add(index)
        if keep == qualified:
            break
        qualified = keep

    paren_depth = 0
    depths = []
    for token in tokens:
        if token.text in (")", "]"):
            paren_depth = max(0, paren_depth - 1)
        depths.append(paren_depth)
        if token.text in ("(", "["):
            paren_depth += 1

    boundaries = {";", "{", "}", ")", "else", "do"}

    contexts = set()
    for index, token in enumerate(tokens):
        if token.text not in ("=", "+=") or index == 0:
            continue
        lhs_pos = index - 1
        lhs = tokens[lhs_pos]
        var_index = occ_to_var.get(lhs_pos)
        if lhs.kind != "id" or var_index not in qualified:
            continue
        var = variables[var_index]
        rhs_start = index + 1
        depth = 0
        pos = rhs_start
        comma = False
        while pos < len(tokens):
            text = tokens[pos].text
            if text in ("(", "["):
                depth += 1
            elif text in (")", "]"):
                if depth == 0:
                    break
                depth -= 1
            elif text == ";" and depth == 0:
                break
            elif text == "}" and depth == 0:
                break
            elif text == "," and depth == 0:
                comma = True
                break
            pos += 1
        rhs_end = pos
        if rhs_end <= rhs_start or comma:
            continue
        if pos >= len(tokens) or tokens[pos].text != ";":
            continue
        expr_start = lhs_pos - 1 if lhs_pos > 0 and \
            tokens[lhs_pos - 1].text == "*" else lhs_pos
        if depths[expr_start] != 0:
            continue
        if expr_start == 0 or \
                tokens[expr_start - 1].text not in boundaries:
            continue
        question = None
        colon = None
        depth = 0
        for scan in range(rhs_start, rhs_end):
            text = tokens[scan].text
            if text in ("(", "[", "{"):
                depth += 1
            elif text in (")", "]", "}"):
                depth -= 1
            elif text == "?" and depth == 0 and question is None:
                question = scan
            elif text == ":" and depth == 0 and question is not None and \
                    colon is None:
                colon = scan
        if question is not None and colon is not None:
            contexts.add((question + 1, colon))
            contexts.add((colon + 1, rhs_end))
        else:
            contexts.add((rhs_start, rhs_end))
    return contexts

FOLD_BINARY = {
    "||": 4, "&&": 5, "|": 6, "^": 7, "&": 8,
    "==": 9, "!=": 9, "<": 10, "<=": 10, ">": 10, ">=": 10,
    "<<": 11, ">>": 11, "+": 12, "-": 12, "*": 13, "/": 13, "%": 13,
}
FOLD_ASSIGNMENTS = frozenset({"=", "+=", "-=", "*=", "/=", "%=", "<<=",
                              ">>=", "&=", "^=", "|="})
FOLD_CONDITIONAL = 3
FOLD_ASSIGNMENT = 2
FOLD_ASSOCIATIVE = frozenset({"*", "&", "|", "^"})
FOLD_CONTROL_HEADS = frozenset({"if", "while", "switch", "for"})


class FoldNode:
    __slots__ = ("kind", "op", "children", "value", "start", "end",
                 "compound")

    def __init__(self, kind, start, end, value=None, op=None, children=(),
                 compound=False):
        self.kind = kind
        self.op = op
        self.children = children
        self.value = value
        self.start = start
        self.end = end
        self.compound = compound


def _cast_value(words, value):
    bits = 32
    if "char" in words or "int8_t" in words or "uint8_t" in words:
        bits = 8
    elif "short" in words or "int16_t" in words or "uint16_t" in words:
        bits = 16
    unsigned = "unsigned" in words or any(
        word.startswith("uint") or word == "size_t" for word in words)
    value &= (1 << bits) - 1
    if not unsigned and bits < 32 and value & (1 << (bits - 1)):
        value -= 1 << bits
    return value & 0xFFFFFFFF


class FoldParser:
    def __init__(self, tokens):
        self.tokens = tokens

    def text(self, pos, limit):
        return self.tokens[pos].text if pos < limit else None

    def matching(self, open_pos, limit):
        depth = 0
        for pos in range(open_pos, limit):
            text = self.tokens[pos].text
            if text in ("(", "["):
                depth += 1
            elif text in (")", "]"):
                depth -= 1
                if depth == 0:
                    return pos
        return None

    def cast_words(self, pos, limit):
        close = None
        words = []
        for cursor in range(pos + 1, limit):
            token = self.tokens[cursor]
            if token.text == ")":
                close = cursor
                break
            if token.text == "*" or (token.kind == "id" and (
                    token.text in FOLD_CAST_WORDS or token.text == "struct"
                    or (words and words[-1] == "struct"))):
                words.append(token.text)
                continue
            return None
        if close is None or not words or words == ["struct"]:
            return None
        return words, close

    def primary(self, pos, limit):
        if pos >= limit:
            return None
        token = self.tokens[pos]
        if token.kind == "num":
            value = integer_literal_value(token.text)
            return FoldNode("num", pos, pos + 1, value)
        if token.kind == "id" and token.text not in C_KEYWORDS:
            return FoldNode("name", pos, pos + 1)
        if token.kind in ("str", "chr"):
            return FoldNode("name", pos, pos + 1)
        if token.text == "(":
            inner = self.expression(pos + 1, limit, 0)
            if inner is None or self.text(inner.end, limit) != ")":
                return None
            return FoldNode("paren", pos, inner.end + 1, inner.value,
                            children=(inner,), compound=inner.compound)
        return None

    def postfix(self, node, limit):
        while node is not None:
            text = self.text(node.end, limit)
            if text in ("(", "["):
                close = self.matching(node.end, limit)
                if close is None:
                    return node
                arguments = []
                start = node.end + 1
                while start < close:
                    argument = self.expression(start, close, FOLD_ASSIGNMENT)
                    if argument is None:
                        break
                    arguments.append(argument)
                    if self.text(argument.end, close) != ",":
                        break
                    start = argument.end + 1
                node = FoldNode("call", node.start, close + 1,
                                children=(node,) + tuple(arguments))
            elif text in (".", "->") and node.end + 1 < limit \
                    and self.tokens[node.end + 1].kind == "id":
                node = FoldNode("member", node.start, node.end + 2,
                                children=(node,))
            elif text in ("++", "--"):
                node = FoldNode("update", node.start, node.end + 1,
                                children=(node,))
            else:
                return node
        return node

    def unary(self, pos, limit):
        text = self.text(pos, limit)
        if text is None:
            return None
        if text == "sizeof":
            if self.text(pos + 1, limit) == "(":
                close = self.matching(pos + 1, limit)
                if close is None:
                    return None
                return FoldNode("name", pos, close + 1)
            operand = self.unary(pos + 1, limit)
            return None if operand is None else FoldNode(
                "name", pos, operand.end, children=(operand,))
        if text == "(":
            cast = self.cast_words(pos, limit)
            if cast is not None:
                words, close = cast
                operand = self.unary(close + 1, limit)
                if operand is None:
                    return None
                value = None
                if operand.value is not None and "*" not in words:
                    value = _cast_value(words, operand.value)
                # A cast of one literal is that literal at another width, as
                # a names.h address cast to its word form is; the literal is
                # linted as written and the cast only folds inside a larger
                # constant expression.
                return FoldNode("cast", pos, operand.end, value,
                                children=(operand,),
                                compound=operand.compound)
        if text in ("+", "-", "~", "!", "*", "&", "++", "--"):
            operand = self.unary(pos + 1, limit)
            if operand is None:
                return None
            value = None
            if operand.value is not None:
                value = {"+": operand.value,
                         "-": (-operand.value) & 0xFFFFFFFF,
                         "~": (~operand.value) & 0xFFFFFFFF,
                         "!": int(not operand.value)}.get(text)
            return FoldNode("unary", pos, operand.end, value, op=text,
                            children=(operand,), compound=True)
        return self.postfix(self.primary(pos, limit), limit)

    def expression(self, pos, limit, minimum):
        left = self.unary(pos, limit)
        while left is not None:
            text = self.text(left.end, limit)
            if text in FOLD_ASSIGNMENTS and minimum <= FOLD_ASSIGNMENT:
                right = self.expression(left.end + 1, limit, FOLD_ASSIGNMENT)
                if right is None:
                    return left
                left = FoldNode("assign", left.start, right.end, op=text,
                                children=(left, right))
                continue
            if text == "?" and minimum <= FOLD_CONDITIONAL:
                first = self.expression(left.end + 1, limit, 0)
                if first is None or self.text(first.end, limit) != ":":
                    return left
                second = self.expression(first.end + 1, limit,
                                         FOLD_CONDITIONAL)
                if second is None:
                    return left
                value = None
                if None not in (left.value, first.value, second.value):
                    value = first.value if left.value else second.value
                left = FoldNode("conditional", left.start, second.end, value,
                                children=(left, first, second), compound=True)
                continue
            precedence = FOLD_BINARY.get(text)
            if precedence is None or precedence < minimum:
                return left
            right = self.expression(left.end + 1, limit, precedence + 1)
            if right is None:
                return left
            value = None
            if left.value is not None and right.value is not None:
                value = _fold_apply(text, left.value, right.value)
            left = FoldNode("binary", left.start, right.end, value, op=text,
                            children=(left, right), compound=True)
        return left

    def statements(self):
        found = []
        pos = 0
        count = len(self.tokens)
        while pos < count:
            text = self.tokens[pos].text
            if text in FOLD_CONTROL_HEADS and pos + 1 < count \
                    and self.tokens[pos + 1].text == "(":
                close = self.matching(pos + 1, count)
                if close is not None:
                    start = pos + 2
                    while start < close:
                        node = self.expression(start, close, 0)
                        if node is None:
                            start += 1
                            continue
                        found.append(node)
                        start = node.end
                    pos = close + 1
                    continue
            node = self.expression(pos, count, 0)
            if node is None:
                pos += 1
                continue
            found.append(node)
            pos = node.end
        return found


def _chain_operands(node, family):
    if node.kind == "binary" and (
            node.op == family or (family == "+" and node.op in ("+", "-"))):
        left = _chain_operands(node.children[0], family)
        right = _chain_operands(node.children[1], family)
        if node.op == "-":
            right = [(-sign, operand) for sign, operand in right]
        return left + right
    return [(1, node)]


def fold_records(node, found):
    if node.value is not None:
        if node.compound:
            wide = None
            inner = node
            while inner.kind == "cast":
                inner = inner.children[0]
            if inner is not node:
                wide = inner.value & 0xFFFFFFFF
            found.append((node.start, node.end, node.value, wide))
        return
    family = None
    if node.kind == "binary" and node.op in ("+", "-"):
        family = "+"
    elif node.kind == "binary" and node.op in FOLD_ASSOCIATIVE:
        family = node.op
    if family is None:
        for child in node.children:
            fold_records(child, found)
        return
    operands = _chain_operands(node, family)
    index = 0
    while index < len(operands):
        if operands[index][1].value is None:
            fold_records(operands[index][1], found)
            index += 1
            continue
        last = index
        while last + 1 < len(operands) and \
                operands[last + 1][1].value is not None:
            last += 1
        if last == index:
            fold_records(operands[index][1], found)
        else:
            run = operands[index:last + 1]
            if family == "+":
                value = sum(sign * operand.value for sign, operand in run)
            else:
                value = run[0][1].value
                for _sign, operand in run[1:]:
                    value = _fold_apply(family, value, operand.value)
            found.append((run[0][1].start, run[-1][1].end,
                          value & 0xFFFFFFFF, None))
        index = last + 1


def folded_constants(expanded, copy_path, excluded_calls):
    tokens = preprocessed_code_tokens(expanded, copy_path)
    if not tokens:
        return []
    contexts = clock_accumulator_contexts(tokens)
    exempt = call_argument_indices(tokens, excluded_calls)
    found = []
    for node in FoldParser(tokens).statements():
        fold_records(node, found)
    results = []
    for start, end, value, wide in found:
        if start in exempt:
            continue
        token_list = tuple(tokens[start:end])
        results.append({
            "value": value,
            "wide": wide,
            "line": token_list[0].line,
            "tokens": token_list,
            "d1_context": (start, end) in contexts,
        })
    return results


def costs_only_plus(tokens, costs):
    saw_plus = False
    for token in tokens:
        if token.kind == "num":
            value = integer_literal_value(token.text)
            if value not in costs:
                return False
        elif token.text == "+":
            saw_plus = True
        elif token.text in ("(", ")"):
            continue
        else:
            return False
    return saw_plus


def folded_d2_allowed(value, tokens, written_allowed):
    masks = set()
    operators = set()
    for token in tokens:
        if token.kind == "num":
            literal = integer_literal_value(token.text)
            if literal in (0xFF, 0xFFFF):
                masks.add(literal)
        else:
            operators.add(token.text)
    if "&" not in operators or "-" not in operators or not masks:
        return False
    for mask in masks:
        width = 8 if mask == 0xFF else 16
        for number in written_allowed:
            if value == ((-number) & ((1 << width) - 1)):
                return True
    return False


def ristar_dev(*arguments):
    tool = os.path.join(ROOT, "build", "cargo", "release", "ristar-dev")
    answer = subprocess.run([tool, *map(str, arguments)], cwd=ROOT, capture_output=True, text=True)
    if answer.returncode:
        raise VerifyError(answer.stderr.strip().removeprefix("Error: "))
    return answer.stdout


SHF_WRITE = 0x1
SHF_MERGE = 0x10
SHF_STRINGS = 0x20
# m68k_divide_by_zero passes the translator's own report to m68k_trap.
DIVIDE_TRAP_STRING = b"division by zero\0"
SHF_TLS = 0x400
SHT_SYMTAB = 2
SHT_RELA = 4
STT_OBJECT = 1
STT_FUNC = 2
STT_SECTION = 3
STT_FILE = 4
STB_LOCAL = 0
SHN_UNDEF = 0
SHN_COMMON = 0xFFF2
R_X86_64_64 = 1
R_X86_64_PC32 = 2


class ElfSection:
    __slots__ = ("index", "name", "type", "flags", "offset", "size", "link",
                 "info", "entsize", "data")


class ElfSymbol:
    __slots__ = ("name", "bind", "type", "shndx", "value", "size")


def read_elf(path):
    with open(path, "rb") as handle:
        data = handle.read()
    if data[:4] != b"\x7fELF" or data[4] != 2 or data[5] != 1:
        raise VerifyError("%s is not a little-endian ELF64 object" % path)
    shoff, = struct.unpack_from("<Q", data, 0x28)
    shentsize, shnum, shstrndx = struct.unpack_from("<HHH", data, 0x3A)
    sections = []
    for index in range(shnum):
        fields = struct.unpack_from("<IIQQQQIIQQ", data,
                                    shoff + index * shentsize)
        section = ElfSection()
        section.index = index
        (name_offset, section.type, section.flags, _addr, section.offset,
         section.size, section.link, section.info, _align,
         section.entsize) = fields
        section.name = name_offset
        section.data = (data[section.offset:section.offset + section.size]
                        if section.type != 8 else b"")
        sections.append(section)
    names = sections[shstrndx].data

    def string(table, offset):
        end = table.find(b"\0", offset)
        return table[offset:end].decode("ascii", "replace")

    for section in sections:
        section.name = string(names, section.name)
    symbols = []
    relocations = {}
    for section in sections:
        if section.type == SHT_SYMTAB:
            strings = sections[section.link].data
            for offset in range(0, len(section.data), 24):
                name, info, _other, shndx, value, size = struct.unpack_from(
                    "<IBBHQQ", section.data, offset)
                symbol = ElfSymbol()
                symbol.name = string(strings, name)
                symbol.bind = info >> 4
                symbol.type = info & 0xF
                symbol.shndx = shndx
                symbol.value = value
                symbol.size = size
                symbols.append(symbol)
        elif section.type == SHT_RELA:
            entries = []
            for offset in range(0, len(section.data), 24):
                where, info, addend = struct.unpack_from("<QQq", section.data,
                                                         offset)
                entries.append((where, info & 0xFFFFFFFF, info >> 32, addend))
            relocations[section.info] = entries
    return sections, symbols, relocations


def jump_table_error(section, sections, symbols, relocations):
    entries = relocations.get(section.index, [])
    if not entries:
        return "has no relocations (constant data)"
    width = section.size // len(entries) if section.size else 0
    if width not in (4, 8) or width * len(entries) != section.size:
        return "is not a table of code addresses"
    kind = R_X86_64_PC32 if width == 4 else R_X86_64_64
    text = next((item.index for item in sections if item.name == ".text"),
                None)
    offsets = sorted(entry[0] for entry in entries)
    if offsets != list(range(0, section.size, width)):
        return "has bytes no relocation covers"
    for _where, rtype, symbol_index, _addend in entries:
        symbol = symbols[symbol_index]
        if rtype != kind or symbol.shndx != text:
            return "has an entry that is not a code address"
    if any(section.data):
        return "carries non-zero bytes"
    return None


def object_errors(path, fn, allowed_undefined, instrumented):
    sections, symbols, relocations = read_elf(path)
    errors = []
    constant_bytes = 0
    if not instrumented:
        for section in sections:
            name = section.name
            if section.flags & (SHF_WRITE | SHF_TLS):
                errors.append("section %s is writable or thread-local data"
                              % name)
                continue
            if name in ("", ".strtab", ".symtab", ".shstrtab", ".text",
                        ".rela.text", ".comment", ".note.GNU-stack",
                        ".llvm_addrsig", ".eh_frame", ".rela.eh_frame",
                        ".rela.rodata"):
                continue
            if name.startswith((".debug_", ".rela.debug_")):
                continue
            match = re.fullmatch(r"\.rodata\.cst(4|8|16|32)", name)
            if match:
                width = int(match.group(1))
                if section.entsize != width or not section.flags & SHF_MERGE:
                    errors.append("section %s is not a mergeable constant "
                                  "pool" % name)
                constant_bytes += section.size
                continue
            if re.fullmatch(r"\.rodata\.str1\.\d+", name):
                if section.flags & (SHF_MERGE | SHF_STRINGS) != \
                        SHF_MERGE | SHF_STRINGS \
                        or section.data != DIVIDE_TRAP_STRING:
                    errors.append("section %s holds strings other than the "
                                  "division-by-zero report" % name)
                continue
            if name == ".rodata":
                problem = jump_table_error(section, sections, symbols,
                                           relocations)
                if problem is not None:
                    errors.append("section .rodata %s; a candidate emits no "
                                  "data other than switch jump tables and "
                                  "compiler constant pools" % problem)
                continue
            errors.append("section %s (data or code the candidate may not "
                          "emit)" % name)
        if constant_bytes > CONSTANT_POOL_CAP:
            errors.append("compiler constant pools hold %d bytes, more than "
                          "the %d-byte cap" % (constant_bytes,
                                               CONSTANT_POOL_CAP))
    by_index = {section.index: section for section in sections}
    hand = "hand_%06X" % fn
    defined_hand = False
    for symbol in symbols[1:]:
        name = symbol.name
        if symbol.shndx == SHN_UNDEF:
            if not name:
                continue
            if name in allowed_undefined:
                continue
            if instrumented and name in SANITIZER_DEFINED:
                continue
            errors.append("references undefined symbol %s" % name)
            continue
        if symbol.shndx == SHN_COMMON:
            if instrumented and name in SANITIZER_DEFINED:
                continue
            errors.append("defines common data %s" % name)
            continue
        section = by_index.get(symbol.shndx)
        section_name = section.name if section is not None else ""
        if symbol.bind != STB_LOCAL:
            if name == hand and symbol.type == STT_FUNC \
                    and (section_name == ".text"
                         or (instrumented
                             and section_name == ".text." + hand)):
                defined_hand = True
                continue
            if instrumented and name in SANITIZER_DEFINED:
                continue
            errors.append("defines global symbol %s" % name)
            continue
        if instrumented:
            continue
        if symbol.type in (STT_SECTION, STT_FILE):
            continue
        if symbol.type == STT_FUNC and section_name == ".text":
            continue
        if symbol.type == STT_OBJECT and name.startswith(".L") \
                and re.fullmatch(r"\.rodata\.str1\.\d+", section_name):
            continue
        if symbol.type == STT_OBJECT:
            errors.append("defines data object %s in %s" % (name,
                                                            section_name))
            continue
        if name.startswith(".L") and (section_name == ".text"
                                      or section_name.startswith(".rodata")):
            continue
        errors.append("defines local symbol %s in %s" % (name, section_name))
    if not defined_hand:
        errors.append("does not define %s in .text" % hand)
    return errors, constant_bytes


def game_cflags():
    try:
        with open(GAME_MK, "r", encoding="utf-8") as handle:
            text = handle.read()
    except OSError as error:
        raise VerifyError("cannot read %s: %s" % (GAME_MK, error))
    match = re.search(r"^GAME_CFLAGS\s*:?=\s*((?:.*\\\n)*.*)$", text, re.M)
    if match is None:
        raise VerifyError("Makefile has no GAME_CFLAGS")
    words = match.group(1).replace("\\\n", " ").split()
    flags = [word for word in words if not word.startswith("-I")]
    if "-O2" not in flags:
        raise VerifyError("GAME_CFLAGS in Makefile has no -O2: %s"
                          % " ".join(words))
    return flags


SANITIZER_FLAGS = ["-O1", "-g", "-fsanitize=undefined,address",
                   "-fno-sanitize-recover=all",
                   "-fsanitize-coverage=trace-pc-guard",
                   "-Wall", "-Wextra", "-Werror"]


def candidate_builds(include_dir):
    game = game_cflags() + ["-Werror", "-I" + include_dir]
    return [
        ("game", game, UNDEFINED_GAME, False),
        ("harness-O2", game + ["-DM68K_BUS_EXTERN"], UNDEFINED_HARNESS,
         False),
        ("harness-sanitizer", SANITIZER_FLAGS
         + ["-DM68K_BUS_EXTERN", "-I" + include_dir], UNDEFINED_SANITIZER,
         True),
    ]


def run_command(command, cwd=ROOT, env=None):
    result = subprocess.run(command, cwd=cwd, capture_output=True, text=True,
                            env=env)
    if result.returncode != 0:
        detail = (result.stderr or result.stdout or "").strip()
        if len(detail) > 6000:
            detail = detail[-6000:]
        raise VerifyError("command failed: %s\n%s"
                          % (" ".join(command), detail))
    return result


def compile_object(source, output, flags, includes, standard=True):
    command = ["clang"] + (["-std=c11"] if standard else []) + list(flags) \
        + list(includes) + ["-c", source, "-o", output]
    return run_command(command)


def link_objects(output, objects, flags):
    command = ["clang", *flags, *objects, "-o", output]
    return run_command(command)


def prepare_isolation(work, candidate):
    include_dir = os.path.join(work, "include")
    source_dir = os.path.join(work, "source")
    for path in (include_dir, source_dir):
        shutil.rmtree(path, ignore_errors=True)
        os.makedirs(path)
    for name in PLATFORM_HEADERS:
        shutil.copyfile(os.path.join(PLATFORM, name),
                        os.path.join(include_dir, name))
    shutil.copyfile(NAMES_HEADER, os.path.join(include_dir, "names.h"))
    copy = os.path.join(source_dir, os.path.basename(candidate.source_path))
    with open(copy, "w", encoding="utf-8", newline="") as handle:
        handle.write(candidate.source)
    with open(candidate.source_path, "r", encoding="utf-8") as handle:
        if handle.read() != candidate.source:
            raise VerifyError("%s changed while it was being verified"
                              % candidate.source_path)
    return include_dir, copy


def compiler_env(sanitized):
    env = dict(os.environ)
    if sanitized:
        env["ASAN_OPTIONS"] = "detect_leaks=0:abort_on_error=1"
        env["UBSAN_OPTIONS"] = "halt_on_error=1:print_stacktrace=0"
    return env


def cached_compile(source, dependencies, output, flags, includes):
    digest = hashlib.sha1()
    inputs = list(dependencies) + HEADER_DEPS
    for path in inputs:
        try:
            with open(path, "rb") as handle:
                digest.update(handle.read())
        except OSError as error:
            raise VerifyError("cannot read %s: %s" % (path, error))
    digest.update(" ".join(flags + includes).encode())
    stamp = output + ".stamp"
    if os.path.isfile(output) and os.path.isfile(stamp):
        with open(stamp, "r", encoding="utf-8") as handle:
            if handle.read().strip() == digest.hexdigest():
                return output
    temporary = output + ".%d.tmp" % os.getpid()
    compile_object(source, temporary, flags, includes)
    os.replace(temporary, output)
    with open(stamp, "w", encoding="utf-8", newline="\n") as handle:
        handle.write(digest.hexdigest() + "\n")
    return output


def check_candidate_objects(work, fn, copy, include_dir):
    objects = {}
    lines = []
    for name, flags, undefined, instrumented in candidate_builds(include_dir):
        output = os.path.join(work, "candidate_%s.o" % name)
        try:
            compile_object(copy, output, flags, [], standard=False)
        except VerifyError as error:
            raise VerifyError("the candidate does not compile (%s build):\n%s"
                              % (name, error))
        errors, constant_bytes = object_errors(output, fn, undefined,
                                               instrumented)
        if errors:
            raise VerifyError("%s object: %s" % (name, "; ".join(errors)))
        objects[name] = output
        lines.append("object %s: clean (constant pool bytes %d)"
                     % (name, constant_bytes))
    return objects, lines


def build_harness(work, fn, candidate_object, sanitized):
    suffix = "san" if sanitized else "o2"
    sanitizer = (["-O1", "-fsanitize=undefined,address",
                  "-fno-sanitize-recover=all"] if sanitized else ["-O2"])
    warning = ["-Wall", "-Wextra", "-Werror"]
    cache = os.path.join(work, "cache")
    os.makedirs(cache, exist_ok=True)
    objects = [candidate_object] if candidate_object is not None else []
    original_path = os.path.join(work, "original.c")
    objects.append(cached_compile(
        original_path, [original_path],
        os.path.join(cache, "original_%s.o" % suffix),
        [*sanitizer, "-w", "-DM68K_BUS_EXTERN"],
        ["-I" + PLATFORM, "-I" + work]))
    bus_path = os.path.join(PLATFORM, "bus.c")
    objects.append(cached_compile(
        bus_path, [bus_path], os.path.join(cache, "bus_%s.o" % suffix),
        [*sanitizer, "-w", "-DM68K_BUS_EXTERN"], ["-I" + PLATFORM]))
    harness_path = os.path.join(HERE, "harness.c")
    case_path = os.path.join(work, "case_data.h")
    objects.append(cached_compile(
        harness_path, [harness_path, case_path],
        os.path.join(cache, "harness_%s.o" % suffix),
        [*sanitizer, *warning, "-DM68K_BUS_EXTERN"],
        ["-I" + PLATFORM, "-I" + work]))
    binary = os.path.join(work, "harness_%s" % suffix)
    link_objects(binary, objects, sanitizer)
    return binary


def run_harness(binary, seed, states, min_edge, sanitized):
    command = [binary, ROM, str(seed),
               str(states), str(min_edge)]
    try:
        result = subprocess.run(command, cwd=ROOT, capture_output=True,
                                text=True, env=compiler_env(sanitized),
                                timeout=1800)
    except subprocess.TimeoutExpired:
        raise VerifyError("harness timed out (the candidate did not "
                          "terminate)")
    output = result.stdout
    if result.stderr:
        output += result.stderr
    marker = None
    for line in output.splitlines():
        if line.startswith("RESULT "):
            marker = line
    if result.returncode != 0 and marker is None:
        detail = output.strip()
        if len(detail) > 6000:
            detail = detail[-6000:]
        raise VerifyError("harness aborted (exit %d)\n%s"
                          % (result.returncode, detail))
    return marker, output


def min_edge_states(states):
    return max(2, states // 1000)


def preprocess(copy, include_dir):
    flags = game_cflags() + ["-I" + include_dir]
    result = run_command(["clang", "-E", *flags, copy])
    return result.stdout


READABILITY_ERRORS = ("R3", "R4", "R10", "R11")
GENERIC_NUMBERS = frozenset({
    0, 1, 2, 3, 4, 7, 8, 15, 16, 24, 31, 32, 0x7F, 0x80, 0xFF, 0x7FFF,
    0x8000, 0xFFFF, 0xFF00, 0xFFFFFF, 0xFFFF0000, 0xFFFFFF00, 0x7FFFFFFF,
    0x80000000, 0xFFFFFFFF,
})
ADDRESS_MASKS = frozenset({0xFFFFFFFF, 0xFFFF0000, 0xFFFFFF00})
R4_DATA_DEFINES = os.path.join(HERE, "r4_data_defines.txt")


def r4_data_defines(fn):
    allowed = set()
    with open(R4_DATA_DEFINES, "r", encoding="utf-8") as handle:
        for number, text in enumerate(handle, 1):
            text = text.split("#", 1)[0].strip()
            if not text:
                continue
            fields = text.split()
            if len(fields) != 3:
                raise VerifyError("%s:%d: expected ADDR NAME VALUE"
                                  % (R4_DATA_DEFINES, number))
            if int(fields[0], 16) == fn:
                allowed.add((fields[1], int(fields[2], 16)))
    return frozenset(allowed)


def looks_like_ram_address(number):
    return RAM_BASE <= number <= 0xFFFFFF or number >= 0xFF000000 | RAM_BASE
NAMES_DEFINE_VALUE_RE = re.compile(
    r"^#define\s+([A-Za-z_]\w*)\s+(0x[0-9A-Fa-f]+|\d+)[uU]?\s*$", re.M)


class NamesView:
    def __init__(self, header_text):
        self.identifiers = frozenset(re.findall(
            r"^(?:#define|static inline \w+)\s+([A-Za-z_]\w*)", header_text,
            re.M)) - {"RISTAR_NAMES_H"}
        self.addresses = {}
        for name, value in NAMES_DEFINE_VALUE_RE.findall(header_text):
            number = int(value, 0)
            if name.endswith(("_size", "_addr")) or number < RAM_BASE:
                continue
            self.addresses.setdefault(number & 0xFFFFFF, name)


def literal_value(tokens):
    texts = [token.text for token in tokens if token.text not in "()"]
    if len(texts) != 1:
        return None
    match = re.fullmatch(r"(0[xX][0-9A-Fa-f]+|\d+)[uUlL]*", texts[0])
    return int(match.group(1), 0) if match else None


def integer_literal_value(text):
    digits = text.rstrip("uUlL")
    try:
        if digits.lower().startswith("0x"):
            value = int(digits[2:], 16)
        elif len(digits) > 1 and digits.startswith("0"):
            value = int(digits, 8)
        else:
            value = int(digits, 10)
    except ValueError:
        return None
    return value & 0xFFFFFFFF


def sign_extend_byte(value):
    value &= 0xFF
    return value | 0xFFFFFF00 if value & 0x80 else value


def sign_extend_word(value):
    value &= 0xFFFF
    return value | 0xFFFF0000 if value & 0x8000 else value


CYCLE_COUNT_CALLS = frozenset({
    "INSN", "SYNC", "CHARGE", "m68k_charge", "m68k_sync_point",
    "m68k_refresh_skip", "m68k_muls_extra_cycles", "m68k_divu_cycles",
    "m68k_divs_cycles",
})


def call_argument_indices(tokens, names):
    indices = set()
    for index, token in enumerate(tokens):
        if token.kind != "id" or token.text not in names:
            continue
        if index + 1 >= len(tokens) or tokens[index + 1].text != "(":
            continue
        depth = 0
        for end in range(index + 1, len(tokens)):
            text = tokens[end].text
            if text == "(":
                depth += 1
            elif text == ")":
                depth -= 1
                if depth == 0:
                    indices.update(range(index + 2, end))
                    break
    return indices


def translated_number_sets(body, fn):
    tokens = lex_c(body, strict=False)
    literal_values = set()
    cost_values = set()
    ignored = set()
    cost_indices = set()
    for index, token in enumerate(tokens):
        if token.kind != "id" or token.text not in CYCLE_COUNT_CALLS:
            continue
        if index + 1 >= len(tokens) or tokens[index + 1].text != "(":
            continue
        depth = 0
        comma = None
        close = None
        for end in range(index + 1, len(tokens)):
            text = tokens[end].text
            if text == "(":
                depth += 1
            elif text == ")":
                depth -= 1
                if depth == 0:
                    close = end
                    break
            elif text == "," and depth == 1 and comma is None:
                comma = end
        if close is None:
            continue
        if token.text == "INSN" and comma is not None:
            ignored.update(range(index + 2, comma))
            cost_indices.update(range(comma + 1, close))
        else:
            cost_indices.update(range(index + 2, close))
    for index, token in enumerate(tokens):
        if token.kind != "num":
            continue
        value = integer_literal_value(token.text)
        if value is None or value == (fn & 0xFFFFFF):
            continue
        if index in ignored:
            continue
        if index in cost_indices:
            cost_values.add(value)
        else:
            literal_values.add(value)
    return literal_values, cost_values


def allowed_number_values(translated, costs=frozenset()):
    allowed = set(GENERIC_NUMBERS) | set(costs)
    literals = sorted(translated)
    for value in literals:
        derived = {value, (-value) & 0xFFFFFFFF, value & 0xFF,
                   value & 0xFFFF, value & 0xFFFFFF,
                   sign_extend_byte(value), sign_extend_word(value)}
        allowed |= derived
        allowed |= {(-item) & 0xFFFFFFFF for item in derived}
        for delta in (1, -1):
            neighbor = (value + delta) & 0xFFFFFFFF
            allowed.add(neighbor)
            if value <= 0xFFFF:
                allowed.add(neighbor & 0xFFFF)
            if value <= 0xFF:
                allowed.add(neighbor & 0xFF)
    for first in literals:
        for second in literals:
            difference = (first - second) & 0xFFFFFFFF
            allowed.add(difference)
            allowed.add(difference & 0xFFFF)
    for index, first in enumerate(literals):
        for second in literals[index:]:
            product = first * second
            if product < 0x10000:
                allowed.add(product & 0xFFFFFFFF)
                allowed.add((-product) & 0xFFFFFFFF)
    return allowed

def sync_charge_arguments(tokens):
    exempt = call_argument_indices(tokens, ("SYNC", "CHARGE"))
    positions = {id(token): index for index, token in enumerate(tokens)}
    for index, token in enumerate(tokens):
        if token.kind != "id" or token.text != "m68k_jump_to":
            continue
        if index + 1 >= len(tokens) or tokens[index + 1].text != "(":
            continue
        arguments, _end = call_arguments(tokens, index + 1)
        if len(arguments) != 3:
            continue
        exempt.update(positions[id(item)] for item in arguments[2])
        if literal_value(arguments[1]) is not None:
            exempt.update(positions[id(item)] for item in arguments[1])
    for index, token in enumerate(tokens):
        if token.kind != "id" or token.text not in ALLOWED_DIVIDE_TRAP:
            continue
        if index + 1 >= len(tokens) or tokens[index + 1].text != "(":
            continue
        arguments, _end = call_arguments(tokens, index + 1)
        if len(arguments) == 2 and literal_value(arguments[1]) is not None:
            exempt.update(positions[id(item)] for item in arguments[1])
    return exempt


def is_small_shift_count(tokens, index):
    if index == 0 or tokens[index - 1].text not in ("<<", ">>"):
        return False
    value = integer_literal_value(tokens[index].text)
    return value is not None and value < 32


def call_arguments(tokens, open_index):
    arguments = [[]]
    depth = 0
    for index in range(open_index, len(tokens)):
        text = tokens[index].text
        if text in "([{":
            depth += 1
            if depth == 1:
                continue
        elif text in ")]}":
            depth -= 1
            if depth == 0:
                return arguments, index
        elif text == "," and depth == 1:
            arguments.append([])
            continue
        arguments[-1].append(tokens[index])
    return arguments, len(tokens) - 1


def readability_findings(source, insn_count, names, translated_body, fn,
                         folded=(), data_defines=frozenset()):
    tokens = lex_c(source, strict=False)
    directives = directive_lines(tokens)
    code = [token for token in tokens if token.line not in directives]
    findings = []

    def add(rule, detail):
        kind = "error" if rule in READABILITY_ERRORS else "warning"
        findings.append((rule, kind, detail))

    defines = {}
    for line, items in sorted(directives.items()):
        if len(items) >= 3 and items[1].text == "define":
            defines[items[2].text] = (line, items[3:])

    for name, (line, value) in sorted(defines.items()):
        if name.lower() in names.identifiers:
            add("R3", "line %d: #define %s redefines names.h %s"
                % (line, name, name.lower()))
            continue
        number = literal_value(value)
        if number is None or not looks_like_ram_address(number) or number in ADDRESS_MASKS:
            continue
        if (name, number) in data_defines:
            continue
        known = names.addresses.get(number & 0xFFFFFF)
        if known:
            add("R3", "line %d: #define %s is the RAM address names.h "
                "calls %s" % (line, name, known))
        else:
            add("R4", "line %d: #define %s is a RAM address with no "
                "names.h name; add one to db/names" % (line, name))

    if insn_count > 2:
        exits = sum(1 for token in code
                    if token.text in ("m68k_rts", "m68k_jump_to"))
        syncs = sum(1 for token in code if token.text == "SYNC")
        flag_calls = sum(1 for token in code
                         if token.text.startswith("m68k_flags_"))
        if flag_calls > 2 * (exits + syncs):
            add("R10", "%d m68k_flags_ calls for %d exits and %d SYNC; set "
                "the flags once per exit" % (flag_calls, exits, syncs))

    numbers, costs = translated_number_sets(translated_body, fn)
    allowed = allowed_number_values(numbers, costs)
    exempt = sync_charge_arguments(tokens)
    for index, token in enumerate(tokens):
        if token.kind != "num" or index in exempt:
            continue
        value = integer_literal_value(token.text)
        if value is None or value in allowed or is_small_shift_count(tokens,
                                                                     index):
            continue
        add("R11", "the number %s (line %d) does not appear in the translated "
            "body" % (token.text, token.line))
    written_allowed = set()
    for token in tokens:
        if token.kind != "num":
            continue
        value = integer_literal_value(token.text)
        if value is not None and value in allowed:
            written_allowed.add(value)
    for record in folded:
        value = record["value"]
        if value in allowed:
            continue
        # A cast narrows the value it is given, as `t & 0xFF` narrows a
        # written number: `(uint8_t)~(A | B)` is judged by ~(A | B).
        if record["wide"] is not None and record["wide"] in allowed:
            continue
        if record["d1_context"] and costs_only_plus(record["tokens"], costs):
            continue
        if folded_d2_allowed(value, record["tokens"], written_allowed):
            continue
        add("R11", "the folded value 0x%X (line %d) does not appear in "
            "the translated body" % (value, record["line"]))
    return findings


def static_verification(candidate, registers, fn, work):
    include_dir, copy = prepare_isolation(work, candidate)
    try:
        errors = sync_and_register_errors(candidate.source, fn, candidate.sync,
                                          registers)
        expanded = preprocess(copy, include_dir)
    except LintError as error:
        raise VerifyError("lint: %s" % error)
    except VerifyError as error:
        raise VerifyError("the candidate does not preprocess:\n%s" % error)
    if errors:
        raise VerifyError("lint: " + "; ".join(errors))
    hand_literals = hand_seed_literals(expanded, copy)
    folded_lint = folded_constants(
        expanded, copy, ("SYNC", "CHARGE", "m68k_sync_point", "m68k_charge",
                         "m68k_refresh_skip"))
    folded_seed = folded_constants(
        expanded, copy, ("CHARGE", "m68k_charge", "m68k_refresh_skip"))
    objects, lines = check_candidate_objects(work, fn, copy, include_dir)
    return (objects, lines, include_dir, hand_literals,
            folded_lint, folded_seed)


def verify(fn, states, seed):
    started = time.monotonic()
    work = os.path.join(WORK_ROOT, "%06X" % fn)
    os.makedirs(work, exist_ok=True)
    facts = json.loads(ristar_dev("facts", "%06X" % fn))
    if facts["problems"]:
        raise VerifyError("not eligible: %s" % "; ".join(facts["problems"]))
    body = facts["body"]
    registers = {(name[0], int(name[1])) for name in facts["registers"]}
    candidate = load_candidate(fn)
    (objects, _object_lines, include_dir, hand_literals,
     folded_lint, folded_seed) = static_verification(candidate, registers, fn, work)
    _translated, translated_costs = translated_number_sets(body, fn)
    seed_literals = set(hand_literals)
    for item in folded_seed:
        if item["d1_context"] and costs_only_plus(item["tokens"],
                                                  translated_costs):
            continue
        seed_literals.add(item["value"])
    with open(os.path.join(include_dir, "names.h"), "r",
              encoding="utf-8") as handle:
        findings = readability_findings(
            candidate.source, facts["instructions"], NamesView(handle.read()),
            body, fn, folded_lint, r4_data_defines(fn))
    unreadable = ["%s: %s" % (rule, detail)
                  for rule, kind, detail in findings if kind == "error"]
    ristar_dev("case", "%06X" % fn, seed, work, *sorted(seed_literals))

    for name, sanitized in (("harness-O2", False), ("harness-sanitizer", True)):
        marker, output = run_harness(
            build_harness(work, fn, objects[name], sanitized), seed, states,
            min_edge_states(states), sanitized)
        if marker is None:
            raise VerifyError("%s produced no result" % name)
        fields = dict(re.findall(r"(\w+)=(\S+)", marker))
        if fields.get("status") != "PASS":
            detail = [line for line in output.splitlines()
                      if not line.startswith("RESULT ")]
            raise VerifyError("\n".join(
                ["%s: %s" % (name, fields.get("reason", "comparison failed"))]
                + detail[:300]))
        if not sanitized:
            first = fields
    if unreadable:
        raise VerifyError("readability:\n" + "\n".join(unreadable))
    return ("PASS: verify %06X states=%s coverage=%s/%s edges=%s/%s "
            "rarest_edge=%s seed=%d %.1fs"
            % (fn, first["valid"], first["insns"], first["insns_total"],
               first["edges"], first["edges_total"], first["rarest_edge"],
               seed, time.monotonic() - started))


def changed_functions():
    listing = subprocess.run(
        ["git", "status", "--porcelain", "-uall", "--", HAND_DIR], cwd=ROOT,
        capture_output=True, text=True, check=True).stdout
    return sorted({int(item, 16) for item in
                   re.findall(r"fn_([0-9A-F]{6})\.", listing)})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    verify_parser = sub.add_parser("verify")
    verify_parser.add_argument("fn", nargs="*",
                               help="addresses, or all; default: changed files")
    verify_parser.add_argument("--states", type=int, default=DEFAULT_STATES)
    verify_parser.add_argument("--seed", type=int)
    verify_parser.add_argument("--jobs", type=int, default=4)
    args = parser.parse_args()
    if args.fn == ["all"]:
        functions = sorted(replacements())
    else:
        functions = [address(item) for item in args.fn] or changed_functions()
    seed = secrets.randbits(63) if args.seed is None else args.seed
    failed = 0
    with concurrent.futures.ProcessPoolExecutor(args.jobs) as pool:
        running = {pool.submit(verify, fn, args.states, seed): fn
                   for fn in functions}
        for done in concurrent.futures.as_completed(running):
            try:
                print(done.result(), flush=True)
            except VerifyError as error:
                failed += 1
                print("FAIL: verify %06X seed=%d %s"
                      % (running[done], seed, error), flush=True)
    print("%s: verify functions=%d failed=%d"
          % ("FAIL" if failed else "PASS", len(functions), failed))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
