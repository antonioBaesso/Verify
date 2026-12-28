#!/usr/bin/env python3
"""Claude Code hooks. Exit code 2 blocks and gives the reason to Claude.
They guard against mistakes and are not a sandbox: a disguised command can get through."""
import hashlib, json, os, re, shutil, subprocess, sys, time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
RUN = ROOT / ".harness" / "run"
sys.path.insert(0, str(ROOT / "scripts"))
os.environ["PATH"] += f":{Path.home()}/.cargo/bin"

HARNESS = (".claude/", ".githooks/", ".github/", ".harness/", "scripts/", "CLAUDE.md", "docs/SCOPE", "docs/ARCHITECTURE",
           "docs/SECURITY_RULES")
START = r"(?:^|[|;&(]\s*)(?:\w+=\S*\s+)*"
GIT = r"\bgit\b[^|;&\n]*\s"
DENY = [
    (START + r"(sudo|su|doas|pkexec|run0)\b", "This project does not use administrator rights. Ask the person to run it."),
    (START + r"(pacman|paru|yay)\s+(-\S+\s+)*(-[RUD]\w*|-S(?![a-z]*[silgp])\w*|--(sync|remove|upgrade|database))",
     "Do not change system packages."),
    (START + r"snapper\b[^|;&]*\b(undochange|rollback|delete|create|modify)\b", "Do not change snapshots."),
    (GIT + r"(filter-branch|update-ref)\b|" + GIT + r"push\b[^|;&]*\s(-f|--force)", "Do not rewrite history."),
    (GIT + r"reset\b[^|;&]*--hard|" + GIT + r"clean\b[^|;&]*\s-\w*f", "That deletes unsaved work."),
    (GIT + r"[^|;&]*(--no-verify|core\.hooksPath)|" + GIT + r"commit\b[^|;&]*\s-[a-mo-z]*n[a-z]*\b", "Do not skip the git checks."),
    (r"\b(curl|wget)\b[^;&]*\|\s*(ba|z|da|fi)?sh\b", "Do not run a script straight from the internet."),
    (r"\bcargo\s+(publish|yank|login)\b", "Publishing is the person's decision."),
    (r"(^|[\s\"'=/<])\.env(?!\.example)\b", "Do not read or write .env."),
    (r"\brm\s+(-\S+\s+)*[\"']?(/|~|\$HOME|\.\.|\.git\b|\.\s*$|\*)", "That removal is too broad or outside the project."),
]
ASK = [
    (GIT + r"(push|merge|rebase)\b|" + START + r"gh\s", "This publishes or joins history."),
    (START + r"systemctl\b[^|;&]*\s(start|stop|restart|enable|disable|mask|unmask|edit|daemon-reload)\b", "This changes services."),
    (r"\bjournalctl\b(?![^|;&]*--(list-boots|disk-usage|version|help))",
     "The journal may hold personal data, and the output goes to the model."),
    (r"\bcargo\s+install\b", "This installs a program in your account."),
    (r"(>>?|\btee\b[^|;&]*|\bsed\b[^|;&]*\s-i[^|;&]*|\b(rm|mv|cp|chmod|truncate|ln)\b[^|;&]*)\s*[\"']?(\./)?"
     r"(\.claude/|\.githooks/|\.github/|\.harness/(?!run/)|scripts/|CLAUDE\.md|docs/(SCOPE|ARCHITECTURE|SECURITY_RULES))",
     "This changes the project rules."),
]


def block(reason):
    print(reason, file=sys.stderr)
    sys.exit(2)


def answer(event, **fields):
    print(json.dumps({"hookSpecificOutput": {"hookEventName": event, **fields}}, ensure_ascii=False))


def ask(reason):
    answer("PreToolUse", permissionDecision="ask", permissionDecisionReason=reason)


def relative(path):
    p = Path(path)
    p = (p if p.is_absolute() else ROOT / p).resolve()
    return p.relative_to(ROOT).as_posix() if p.is_relative_to(ROOT) else None


def before_bash(d):
    # The text of a commit message is not a command.
    command = re.sub(r"(-m|--message)[ =]?(\"(?:[^\"\\`$]|\\.)*\"|'[^']*')", r"\1 MSG", d["tool_input"].get("command", ""))
    for pattern, reason in DENY:
        if re.search(pattern, command, re.M):
            block("Blocked: " + reason)
    for pattern, reason in ASK:
        if re.search(pattern, command, re.M):
            return ask(reason)


def before_file(d):
    given = d["tool_input"]
    rel = relative(given.get("file_path") or given.get("notebook_path") or ".")
    if rel is None:
        return  # outside the project, the usual permissions apply
    if rel.rsplit("/", 1)[-1] == ".env" or rel.startswith(".git/"):
        block(f"Blocked: {rel} must not be edited.")
    import check_data
    new = given.get("content") or given.get("new_string") or ""
    if found := check_data.find(rel, new):
        block("Blocked, the new text has personal data or a secret:\n" + "\n".join(found))
    if rel.startswith(HARNESS):
        ask(f"{rel} is part of the project rules.")


def after_file(d):
    rel = relative(d["tool_input"].get("file_path") or ".")
    if rel is None or not rel.endswith((".rs", ".toml")):
        return
    if rel.endswith(".rs") and shutil.which("rustfmt"):
        r = subprocess.run(["rustfmt", "--edition", "2024", ROOT / rel], capture_output=True, text=True)
        if r.returncode:
            block("rustfmt could not read the file:\n" + r.stderr[-2000:])
    import check_arch
    if found := check_arch.problems(ROOT):
        block("This breaks docs/ARCHITECTURE.md:\n" + "\n".join(found))


def start_mark(d):
    session = re.sub(r"[^A-Za-z0-9-]", "", d.get("session_id", ""))
    return RUN / f"start-{session}" if session else None


def session_start(d):
    if mark := start_mark(d):
        RUN.mkdir(parents=True, exist_ok=True)
        for old in RUN.glob("start-*"):
            if time.time() - old.stat().st_mtime > 7 * 24 * 60 * 60:
                old.unlink(missing_ok=True)
        if not mark.exists():  # it also runs after a resume or a compaction
            mark.write_text(fingerprint())
    branch = subprocess.run(["git", "status", "-sb"], cwd=ROOT, capture_output=True, text=True).stdout.strip()
    notes = [] if shutil.which("cargo") else ["Rust is not installed: the tests will not run."]
    import rag
    rag.index().close()
    answer("SessionStart", additionalContext="\n".join(["Git status:", branch, *notes]))


def prompt(d):
    """RAG: points at the parts of the project related to the request. Claude opens what it needs."""
    import rag
    found = rag.search(d.get("prompt", "")[:2000], source="project", limit=3, minimum=2)
    if found:
        lines = [f"- {path}:{line} {title}".rstrip() for _, path, line, title, _ in found]
        answer("UserPromptSubmit", additionalContext="Parts of the project that may relate to the request:\n" + "\n".join(lines))


def fingerprint():
    """Identifies the current content, so a check that already passed does not run again."""
    names = subprocess.run(["git", "ls-files", "-co", "--exclude-standard", "-z"], cwd=ROOT,
                           capture_output=True, text=True).stdout.split("\0")
    total = hashlib.sha256()
    for name in sorted(filter(None, names)):
        if (ROOT / name).is_file():
            total.update(name.encode() + b"\0" + (ROOT / name).read_bytes() + b"\0")
    return total.hexdigest()


def stop(d):
    mark, current = RUN / "verified", fingerprint()
    if mark.exists() and mark.read_text() == current:
        return
    # Whoever only read the project, as a reviewer does, does not answer for its state.
    start = start_mark(d)
    if start and start.exists() and start.read_text() == current:
        return
    r = subprocess.run(["./scripts/verify.sh", "quick"], cwd=ROOT, capture_output=True, text=True)
    if r.returncode == 0:
        RUN.mkdir(parents=True, exist_ok=True)
        mark.write_text(current)
    elif r.returncode == 3:
        print(json.dumps({"systemMessage": "Verify: the Rust tests did not run, because cargo is not installed."}))
    elif d.get("stop_hook_active"):  # it already went back once: tell the person instead of looping
        print(json.dumps({"systemMessage": "Verify: the checks are still failing.\n" + r.stdout[-1500:]}))
    else:
        block("The checks failed. Fix them or explain what prevents it:\n" + r.stdout[-6000:])


if __name__ == "__main__":
    ACTIONS = {"session-start": session_start, "prompt": prompt, "before-bash": before_bash, "before-file": before_file,
               "after-file": after_file, "stop": stop}
    ACTIONS[sys.argv[1]](json.load(sys.stdin))
