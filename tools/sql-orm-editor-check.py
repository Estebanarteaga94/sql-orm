#!/usr/bin/env python3
"""Forward Cargo JSON to rust-analyzer, narrowing sql! literal diagnostics."""

import json
import re
import subprocess
import sys
from pathlib import Path


MARKER = re.compile(r"^SQL \w+ at line \d+, column \d+ \[sql-orm:(\d+)\.\.(\d+)\]:")
ESCAPE = re.compile(rb"""\\(?:x[0-7][0-9a-fA-F]|u\{[0-9a-fA-F_]+\}|[nrt0'"\\])""")
CONTINUATION = re.compile(rb"\\\r?\n[ \t\r\n]*")


def source_range(literal, start, end):
    """Map decoded UTF-8 boundaries to byte offsets inside the Rust token."""
    opening = re.match(rb'(?:r(#*))?"', literal)
    if not opening:
        raise ValueError("expected a Rust string")
    hashes = opening[1]
    closing = b'"' + (hashes or b"")
    if not literal.endswith(closing):
        raise ValueError("incomplete literal")
    pos = opening.end()
    limit = len(literal) - len(closing)
    decoded = 0
    left = right = None
    while pos < limit:
        if hashes is None and literal[pos] == ord("\\"):
            skip = CONTINUATION.match(literal, pos)
            if skip:
                pos = skip.end()
                continue
            token = ESCAPE.match(literal, pos)
            if not token:
                raise ValueError("invalid escape")
            length = 1
            if token[0].startswith(b"\\u"):
                length = len(chr(int(token[0][3:-1].replace(b"_", b""), 16)).encode())
            following = token.end()
        elif literal.startswith(b"\r\n", pos):
            length, following = 1, pos + 2
        else:
            following = pos + 1
            while following < limit and literal[following] & 0xC0 == 0x80:
                following += 1
            length = following - pos
        if decoded == start:
            if start == end:
                return pos, pos
            left = pos
        decoded += length
        pos = following
        if decoded == end:
            right = pos
    if start == end == decoded:
        return limit, limit
    if left is None or right is None or left > right:
        raise ValueError("invalid SQL range")
    return left, right


def narrow(message):
    match = MARKER.match(message.get("message", ""))
    if not match:
        return
    for span in message["spans"]:
        if not span["is_primary"]:
            continue
        source = Path(span["file_name"]).read_bytes()
        base = span["byte_start"]
        token = source[base:span["byte_end"]]
        # Cargo may replay diagnostics while the editor has saved a newer file.
        lines = source.decode().split("\n")
        excerpt = span["text"]
        span_lines = lines[span["line_start"] - 1:span["line_end"]]
        if [line.rstrip("\r") for line in span_lines] != [
            entry["text"].rstrip("\r") for entry in excerpt
        ]:
            continue
        left, right = source_range(token, *map(int, match.groups()))

        def location(offset):
            before = source[:offset]
            return before.count(b"\n") + 1, len(before.rsplit(b"\n", 1)[-1].decode()) + 1

        first, col = location(base + left)
        last, stop = location(base + right)
        text = []
        for n in range(first, last + 1):
            line = lines[n - 1].rstrip("\r")
            text.append(dict(text=line, highlight_start=col if n == first else 1,
                             highlight_end=stop if n == last else len(line) + 1))
        span.update(byte_start=base + left, byte_end=base + right, line_start=first,
                    line_end=last, column_start=col, column_end=stop, text=text)
        # rendered is optional; its preformatted underline still covers the whole token.
        message["rendered"] = None


def main():
    with subprocess.Popen(["cargo", "check", "--message-format=json", *sys.argv[1:]],
                          stdout=subprocess.PIPE) as cargo:
        for line in cargo.stdout:
            try:
                event = json.loads(line)
                if event.get("reason") == "compiler-message" and MARKER.match(event["message"]["message"]):
                    narrow(event["message"])
                    line = json.dumps(event).encode() + b"\n"
            except (OSError, ValueError, KeyError):
                pass  # Keep rustc's original diagnostic if source is unavailable.
            sys.stdout.buffer.write(line)
            sys.stdout.buffer.flush()
        return cargo.wait()


if __name__ == "__main__":
    sys.exit(main())
