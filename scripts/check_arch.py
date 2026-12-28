#!/usr/bin/env python3
"""Checks the rules in docs/ARCHITECTURE.md that can be automated. Usage: check_arch.py [ROOT]"""
import re, sys, tomllib
from pathlib import Path

# Which layer may depend on which.
LAYERS = {
    "core": set(),
    "collector": {"core"},
    "words": {"core", "collector"},
    "cli": {"core", "collector", "words"},
    "app": {"core", "collector", "words"},
}
MAX_LINES = 400
NETWORK = {"reqwest", "hyper", "ureq", "curl", "isahc", "surf", "attohttpc", "minreq", "rustls", "native-tls",
           "openssl", "tungstenite", "quinn", "axum", "actix-web", "warp"}

IMPURE = "fs|net|process|env|io|thread|os"
CORE_ONLY = [
    (rf"\bstd::({IMPURE})\b", "core does not touch the system"),
    (rf"\bstd::\{{[^;]*\b({IMPURE})\b", "core does not touch the system"),
    (r"\b(println|eprintln|print|eprint|dbg)!", "core does not print"),
    (r"\b(SystemTime|Instant)::now\b", "core receives the time as a parameter"),
]
EVERYWHERE = [
    (r"\bstd::(net\b|\{[^;]*\bnet\b)", "version 1 does not use the network"),
    (r"\bgio::(\{[^;]*\b)?(Socket|Tcp|Tls|Network|Resolver|Inet)", "version 1 does not use the network"),
    (r"\bunsafe\b", "unsafe is forbidden"),
    (r"Command::new\(\s*\"(\S*/)?(sudo|su|doas|pkexec|run0)\"", "Verify never raises its privileges"),
    (r"Command::new\(\s*\"(\S*/)?(sh|bash|zsh|fish|dash)\"", "run the program directly, without a shell"),
]


def code_only(text):
    """Drops the test module and the comments, keeping line numbers."""
    text = re.split(r"^#\[cfg\(test\)\]\s*\nmod ", text, maxsplit=1, flags=re.M)[0]
    return re.sub(r"(?<!:)//.*", "", text)


def problems(root):
    root, found = Path(root), []
    for manifest in sorted(root.glob("crates/*/Cargo.toml")):
        layer, folder = manifest.parent.name, manifest.parent
        if layer not in LAYERS:
            found.append(f"crates/{layer}: layer missing from docs/ARCHITECTURE.md")
            continue
        data = tomllib.loads(manifest.read_text())
        deps = set(data.get("dependencies", {})) | set(data.get("build-dependencies", {}))
        internal = {d.removeprefix("verify-") for d in deps if d.startswith("verify-")}
        for extra in sorted(internal - LAYERS[layer]):
            found.append(f"crates/{layer}/Cargo.toml: {layer} may not depend on {extra}")
        rules = EVERYWHERE + (CORE_ONLY if layer == "core" else [])
        for file in sorted((folder / "src").rglob("*.rs")):
            name, raw = file.relative_to(root), file.read_text()
            if (total := len(raw.splitlines())) > MAX_LINES:
                found.append(f"{name}: {total} lines (limit is {MAX_LINES})")
            clean = code_only(raw)
            for pattern, reason in rules:
                for m in re.finditer(pattern, clean):
                    found.append(f"{name}:{clean.count(chr(10), 0, m.start()) + 1}: {reason}")
    lock = root / "Cargo.lock"
    if lock.exists():
        names = {p["name"] for p in tomllib.loads(lock.read_text()).get("package", [])}
        for name in sorted(names & NETWORK):
            found.append(f"Cargo.lock: {name} uses the network, which version 1 does not")
    return found


if __name__ == "__main__":
    result = problems(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).resolve().parents[1])
    print("\n".join(result) or "architecture ok")
    sys.exit(bool(result))
