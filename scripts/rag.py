#!/usr/bin/env python3
"""Local search that gives Claude context: Verify's docs and code, and the Arch manuals installed here.
Uses SQLite FTS5 (BM25). Nothing leaves the machine and there is no embedding model.

Usage: rag.py search "terms" [--source project|arch] [-n 5]
       rag.py index"""
import argparse, os, re, shutil, sqlite3, subprocess, sys, unicodedata
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DATABASE = ROOT / ".harness" / "run" / "search.sqlite"
VERSION = "1"
SUFFIXES = {".md", ".rs", ".toml", ".py", ".sh"}
MANUALS = ["pacman.8", "pacman.conf.5", "alpm-hooks.5", "PKGBUILD.5", "makepkg.8", "vercmp.8", "journalctl.1",
           "systemd.journal-fields.7", "journald.conf.5", "systemctl.1", "systemd.unit.5", "systemd.service.5",
           "systemd.timer.5", "systemd.exec.5", "snapper.8"]
MAX_CHUNK = 50
# Common words in both languages of the docs.
STOPWORDS = set("""a ao aos as com como da das de do dos e em entre essa esse esta este eu foi isso ja mais mas me meu
minha na nao nas no nos o os ou para pela pelo por porque quais qual quando que quem se sem ser seu sua tem um uma voce
fazer faz the and for with from what how why which this that are was were has have does did not you your can its into
when where who will should would""".split())


def plain(text):
    return "".join(c for c in unicodedata.normalize("NFD", text.lower()) if not unicodedata.combining(c))


def terms(query):
    seen = dict.fromkeys(re.findall(r"\w+", plain(query)))
    return [t for t in seen if len(t) > 2 and t not in STOPWORDS]


def split(text, heading):
    """Cuts at headings and every MAX_CHUNK lines. Yields (line, title, text)."""
    title, start, block, fenced = "", 1, [], False
    for n, line in enumerate(text.splitlines(), 1):
        fenced ^= line.startswith("```")
        m = heading.match(line) if heading and not fenced else None
        if m or len(block) >= MAX_CHUNK:
            if any(l.strip() for l in block):
                yield start, title, "\n".join(block)
            block, start = [], n
        if m:
            title = m.group(1).strip()
        block.append(line)
    if any(l.strip() for l in block):
        yield start, title, "\n".join(block)


def project_chunks():
    names = subprocess.run(["git", "ls-files", "-co", "--exclude-standard", "-z"], cwd=ROOT,
                           capture_output=True, text=True, check=True).stdout.split("\0")
    for name in filter(None, names):
        file = ROOT / name
        if file.suffix not in SUFFIXES or not file.is_file() or name.startswith(".harness/"):
            continue
        heading = re.compile(r"#{1,6} (.+)") if file.suffix == ".md" else None
        for line, title, text in split(file.read_text(errors="replace"), heading):
            yield "project", name, line, title, text


def manual_paths():
    if not shutil.which("man"):
        return
    for manual in MANUALS:
        name, section = manual.rsplit(".", 1)
        r = subprocess.run(["man", "--locale=C", "-w", section, name], capture_output=True, text=True)
        if r.returncode == 0:
            yield name, section, r.stdout.splitlines()[0]


def arch_chunks(manuals):
    env = {**os.environ, "MANWIDTH": "110", "MANROFFOPT": "-c", "MAN_KEEP_FORMATTING": ""}
    for name, section, _ in manuals:
        r = subprocess.run(["man", "--locale=C", section, name], capture_output=True, text=True, env=env)
        text = re.sub(r".\x08|\x1b\[[0-9;]*m", "", r.stdout)
        for line, title, chunk in split(text, re.compile(r"([A-Z][A-Z0-9 ,/_-]+)$")):
            yield "arch", f"{name}({section})", line, title, chunk


def index():
    DATABASE.parent.mkdir(parents=True, exist_ok=True)
    db = sqlite3.connect(DATABASE, timeout=10)
    with db:
        db.execute("CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT)")
        db.execute("CREATE VIRTUAL TABLE IF NOT EXISTS chunks USING fts5(source UNINDEXED, path, line UNINDEXED,"
                   " title, text, tokenize=\"unicode61 remove_diacritics 2 tokenchars '_'\")")
        db.execute("DELETE FROM chunks WHERE source = 'project'")
        insert = "INSERT INTO chunks VALUES (?, ?, ?, ?, ?)"
        db.executemany(insert, project_chunks())
        manuals = list(manual_paths())
        # The manuals are only read again when their packages change.
        key = VERSION + "|".join(f"{p}:{os.stat(p).st_mtime_ns}" for _, _, p in manuals if os.path.exists(p))
        if db.execute("SELECT value FROM meta WHERE key = 'arch'").fetchone() != (key,):
            db.execute("DELETE FROM chunks WHERE source = 'arch'")
            db.executemany(insert, arch_chunks(manuals))
            db.execute("INSERT OR REPLACE INTO meta VALUES ('arch', ?)", (key,))
    return db


def search(query, source=None, limit=5, minimum=1):
    """Returns (source, path, line, title, text). `minimum` is how many different terms a chunk must have."""
    words = terms(query)
    if len(words) < minimum or not words:
        return []
    db = index()
    # The prefix covers plurals and simple inflections.
    expression = " OR ".join(f'"{w}"' + ("*" if len(w) > 4 else "") for w in words)
    # The documents rule, and the code repeats their words more often: a match in them counts double.
    rows = db.execute(
        "SELECT source, path, line, title, text FROM chunks WHERE chunks MATCH ? AND (? IS NULL OR source = ?)"
        " ORDER BY bm25(chunks, 0, 2, 0, 4, 1) * iif(path LIKE '%.md', 2, 1) LIMIT 40",
        (expression, source, source)).fetchall()
    db.close()
    good = [r for r in rows if sum(w in plain(f"{r[1]} {r[3]} {r[4]}") for w in words) >= minimum]
    return good[:limit]


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="action", required=True)
    sub.add_parser("index")
    s = sub.add_parser("search")
    s.add_argument("query")
    s.add_argument("--source", choices=["project", "arch"])
    s.add_argument("-n", type=int, default=5)
    a = p.parse_args()
    if a.action == "index":
        for source, total in index().execute("SELECT source, count(*) FROM chunks GROUP BY source"):
            print(f"{source}: {total} chunks")
        return
    found = search(a.query, a.source, a.n)
    for source, path, line, title, text in found:
        print(f"## [{source}] {path}:{line} {title}\n{text.strip()}\n")
    if not found:
        sys.exit("Nothing found. For the Arch manuals, search with English terms.")


if __name__ == "__main__":
    main()
