#!/usr/bin/env python3
"""Looks for secrets and personal data. Usage: check_data.py --staged | --all
Never prints the value it found, only the file, the line and the kind."""
import getpass, re, socket, subprocess, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MAX_BYTES = 2_000_000
UNITS = r"service|timer|socket|target|scope|slice|mount|path|device|swap"
ALWAYS = {
    "Anthropic key": r"sk-ant-[A-Za-z0-9_-]{16,}",
    "Google key": r"AIza[0-9A-Za-z_-]{35}",
    "GitHub token": r"(gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,})",
    "AWS key": r"AKIA[0-9A-Z]{16}",
    "private key": r"-----BEGIN [A-Z ]*PRIVATE KEY-----",
    # Units such as app@autostart.service look like an email address, but are not.
    "email address": rf"\b[\w.+-]+@(?!(?:[\w-]+\.)*(?:{UNITS})\b)(?!(?:[\w-]+\.)*(?:example|noreply)\.)(?!noreply\b)"
              r"(?:[\w-]+\.)+[a-z]{2,}\b",
    "home folder": r"/home/(?!(?:usuario|user|pessoa)\b)[a-z_][\w.-]*",
}
# Only in sample logs: in code, 1.2.3.4 may be a version.
FIXTURES = {
    "IP address": r"(?<![\w.:-])(?!127\.0\.0\.1|0\.0\.0\.0|192\.0\.2\.|198\.51\.100\.|203\.0\.113\.)(?:\d{1,3}\.){3}\d{1,3}(?![\w.-])",
    "MAC address": r"\b(?:[0-9a-fA-F]{2}:){5}[0-9a-fA-F]{2}\b",
    "machine or boot ID": r"\b(?!0{32})[0-9a-f]{32}\b",
}


def identity():
    """The current user and host names, looked up at run time so they never sit in the code."""
    names = {getpass.getuser(), socket.gethostname().split(".")[0]} - {"", "root", "localhost"}
    return {"user or host name": r"\b(?:" + "|".join(map(re.escape, sorted(names))) + r")\b"} if names else {}


def find(name, text):
    rules = dict(ALWAYS)
    if "fixtures/" in name:
        rules |= FIXTURES | identity()
    return [f"{name}:{text.count(chr(10), 0, m.start()) + 1}: {kind}"
            for kind, pattern in rules.items() for m in re.finditer(pattern, text)]


def git(*a):
    return subprocess.run(["git", *a], cwd=ROOT, capture_output=True, check=True).stdout


def files(mode):
    if mode == "--staged":
        names = git("diff", "--cached", "--name-only", "-z", "--diff-filter=ACMR")
    else:
        names = git("ls-files", "-co", "--exclude-standard", "-z")
    for name in filter(None, names.decode().split("\0")):
        if mode == "--staged":
            yield name, git("show", f":{name}")
        elif (ROOT / name).is_file():
            yield name, (ROOT / name).read_bytes()


def main(mode):
    found = []
    for name, data in files(mode):
        base = name.rsplit("/", 1)[-1]
        if base.startswith(".env") and base != ".env.example" or base.endswith((".pem", ".key", ".sqlite", ".db", ".journal")):
            found.append(f"{name}: this kind of file does not belong in git")
        if len(data) > MAX_BYTES:
            found.append(f"{name}: is over 2 MB")
        found += find(name, data.decode(errors="replace"))
    print("\n".join(found) or "data ok")
    return bool(found)


if __name__ == "__main__":
    if sys.argv[1:] not in (["--staged"], ["--all"]):
        sys.exit(__doc__)
    sys.exit(main(sys.argv[1]))
