# Verify

[Leia em português](README.pt-BR.md)

[![CI](https://github.com/antonioBaesso/Verify/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/antonioBaesso/Verify/actions/workflows/ci.yml)

**My computer worked yesterday. What changed?**

A Linux app that will cross system updates with the errors that appeared after them and show the main suspects, always
with the evidence.

> Status: stage 1 of 5. Today it lists the pacman history. See the [scope](docs/SCOPE.md).

## Use

It needs Rust and a distribution with pacman.

```sh
cargo run -- history             # the 10 newest transactions
cargo run -- history --details   # with each package and its versions
cargo run -- history --all
```

Verify only reads the log. It does not change the system or use the network. Its texts follow the system language.

## Develop

```sh
git config core.hooksPath .githooks   # once, after cloning
./scripts/verify.sh quick             # rules, translations, format, clippy and tests
./scripts/verify.sh full              # also builds a release and compares it with the real log
python3 scripts/rag.py search "journal field unit" --source arch
```

The project uses Claude Code, with rules in `CLAUDE.md`, five subagents and hooks in `.claude/`. The search (`rag.py`)
is local and covers the documents, the code and the installed pacman and systemd manuals.

## License

[MIT](LICENSE)
