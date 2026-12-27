"""Reads each file named on standard input with json.loads and answers with one line: "accept" and the value as JSON,
"refuse", or "limit" where the language and not the text is the reason."""

import json
import sys


def refuse_constant(name):
    """json.loads accepts NaN, Infinity and -Infinity, which are no JSON."""
    raise ValueError(name)


def answer(path):
    with open(path, "rb") as file:
        data = file.read()
    try:
        value = json.loads(data.decode("utf-8"), parse_constant=refuse_constant)
    except RecursionError:
        return b"limit"
    except ValueError as error:
        # An int from a text of more than 4,300 digits is refused.
        return b"limit" if "integer string conversion" in str(error) else b"refuse"
    try:
        text = json.dumps(value, ensure_ascii=False, allow_nan=False, separators=(",", ":"))
    except (RecursionError, ValueError):
        # A number past the range of a double is read as an infinity.
        return b"limit"
    try:
        # json.loads accepts an escape of half a surrogate pair, which UTF-8 cannot hold.
        return b"accept " + text.encode("utf-8")
    except UnicodeEncodeError:
        return b"refuse"


for line in sys.stdin.read().splitlines():
    sys.stdout.buffer.write(answer(line) + b"\n")
