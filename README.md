# Verify

[Leia em português](README.pt-BR.md)

[![CI](https://github.com/antonioBaesso/Verify/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/antonioBaesso/Verify/actions/workflows/ci.yml)

**My computer worked yesterday. What changed?**

A Linux app that crosses system updates with the errors that appeared after them. It points at the main suspects,
always with the evidence.

> Status: stage 3 of 5. Today it lists the pacman history, tells new errors from old ones, points at suspects and writes a
> report to share. See the [scope](docs/SCOPE.md).

## Use

It needs Rust, SQLite and a distribution with pacman and systemd.

```sh
cargo run -- errors              # errors that appeared after the last change
cargo run -- errors --since 2026-12-20 --all
cargo run -- report              # a Markdown summary to share
cargo run -- report --copy       # asks before copying; needs wl-clipboard or xclip
cargo run -- history             # the 10 newest transactions
cargo run -- history --details   # with each package and its versions
cargo run -- history --all
```

Verify only reads the system. It does not change packages or services or use the network. Its texts follow the system
language.

## How a suspect is chosen

Fixed rules, without AI. A package is only a suspect if it has a link to what failed, and each error lists up to 3:

| Evidence | Effect |
|---|---|
| The program, the unit or the running kernel that failed belongs to the package | Strong |
| What failed directly depends on the package. On a tie, the one fewer packages need comes first | Medium |
| The error appeared up to 1 hour after the computer or the service first started with the change | Medium |
| The service did not restart after the change | Lowers the confidence |
| 20 or more packages changed together | Lowers the confidence |

A new kernel is only a suspect after the computer restarts, even if other packages changed in between. Without a link, Verify says "no clear suspect". That is what
happens with Flatpak programs, containers and drivers kept outside the kernel package.

## Your data

The journal erases old entries, so Verify keeps its own history of errors for 90 days, readable only by you. Equal
errors become one, and only their first line is kept, without your name, the name of the computer, home folders, email
addresses, IP addresses or other numbers. This cleaning only recognizes known
formats: Wi-Fi names, names of other people and a password typed in the wrong place may stay. Verify also keeps the
position where it stopped reading the journal and, for each error, the path of the program and the unit that failed.
The path of a program in your home folder is not kept, but its name and its message are.

`verify report` hides the same data and shows everything before you copy it. Names and
versions of packages appear in it, without your user name or the name of the computer. The exception is a computer named
after the distribution, as in `linux-cachyos`. A clipboard manager may keep what you copy.

```sh
cargo run -- data            # where the history is and what it holds
cargo run -- data --delete   # deletes everything
```

## Collect every hour

This is optional and off until you turn it on. Without it, the history only grows when you run `verify errors`.

```sh
cargo install --path crates/cli --locked
install -Dm644 -t ~/.config/systemd/user systemd/verify-collect.service systemd/verify-collect.timer
systemctl --user daemon-reload
systemctl --user enable --now verify-collect.timer
```

To turn it off: `systemctl --user disable --now verify-collect.timer`.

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
