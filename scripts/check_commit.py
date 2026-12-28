#!/usr/bin/env python3
"""Checks the commit message. Usage: check_commit.py FILE"""
import re, sys
from pathlib import Path

TYPES = "feat|fix|refactor|test|docs|chore|perf|style|build|ci"
FORMAT = re.compile(rf"^({TYPES})(\([a-z0-9-]+\))?!?: \S.{{4,}}$")


def problem(message):
    lines = [l for l in message.splitlines() if not l.startswith("#")]
    subject = lines[0].strip() if lines else ""
    if re.match(r"^(Merge|Revert) ", subject):
        return None
    if not FORMAT.match(subject):
        return f"'{subject}' does not follow type(scope): description. Types: {TYPES.replace('|', ', ')}"
    if len(subject) > 72:
        return f"the subject has {len(subject)} characters (limit is 72)"
    return None


if __name__ == "__main__":
    if reason := problem(Path(sys.argv[1]).read_text()):
        sys.exit(f"Commit refused: {reason}")
