#!/usr/bin/env python3
"""Checks that every document has its Portuguese translation, with the same structure."""
import re, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def shape(text):
    """Heading levels, table rows, list items and code blocks, in order."""
    kinds, fenced = [], False
    for line in text.splitlines():
        if line.startswith("```"):
            fenced = not fenced
            kinds.append(line)
        elif not fenced and (m := re.match(r"(#{1,6}) |(\|)|\s*(-|\d+\.) ", line)):
            kinds.append(m.group(1) or m.group(2) or "item")
    return kinds


def problems(root=ROOT):
    found = []
    files = [f for f in [root / "README.md", *sorted((root / "docs").glob("*.md"))] if ".pt-BR." not in f.name]
    for file in files:
        name, other = file.relative_to(root), file.with_suffix(".pt-BR.md")
        if not other.exists():
            found.append(f"{name}: missing {other.name}")
            continue
        for i, (a, b) in enumerate(zip(shape(file.read_text()) + ["end"], shape(other.read_text()) + ["end"])):
            if a != b:
                found.append(f"{name}: structure differs from {other.name} at element {i + 1} ({a} / {b})")
                break
    return found


if __name__ == "__main__":
    result = problems()
    print("\n".join(result) or "docs ok")
    sys.exit(bool(result))
