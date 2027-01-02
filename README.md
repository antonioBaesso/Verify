# Verify

[Leia em português](README.pt-BR.md)

[![CI](https://github.com/antonioBaesso/Verify/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/antonioBaesso/Verify/actions/workflows/ci.yml)

**My computer worked yesterday. What changed?**

A Linux app that crosses system updates with the errors that appeared after them. It points at the main suspects,
always with the evidence.

![The errors, the report, the history and the light theme, with made-up data](docs/verify.gif)

> Status: stage 5 of 6, the launch for Arch. Today it lists the pacman history, tells new errors from old ones, points at suspects and writes a
> report to share, in the terminal and in a window. See the [scope](docs/SCOPE.md).

## Install

Verify is in the AUR as two packages: [`verify`](https://aur.archlinux.org/packages/verify), for the terminal, and
[`verify-app`](https://aur.archlinux.org/packages/verify-app), the window. This builds and installs both:

```sh
git clone https://aur.archlinux.org/verify.git
cd verify
makepkg -si
```

To remove them: `sudo pacman -Rs verify verify-app`.

Or build it from this folder. It needs Rust, SQLite and a distribution with pacman and systemd:

```sh
cargo install --path crates/cli --locked   # the terminal: verify
cargo install --path crates/app --locked   # the window: verify-app; needs GTK 4.12 or newer and pkgconf
```

Both go to `~/.cargo/bin`. To remove them: `cargo uninstall verify-cli verify-app`.

## Use

These run from this folder, without installing. With it installed, use `verify` in place of `cargo run --`.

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
| What failed loads kernel modules, and the running kernel belongs to the package | Medium |
| The error appeared up to 1 hour after the computer or the service first started with the change | Medium |
| The service did not restart after the change | Lowers the confidence |
| 20 or more packages changed together | Lowers the confidence |

A new kernel is only a suspect after the computer restarts, even if other packages changed in between. Without a link, Verify says "no clear suspect". That is what
happens with Flatpak programs, containers and drivers kept outside the kernel package.

A known limit: an error of a service of a user counts as the same as one of the system if both services have the same
description. The suspect may then be the wrong one, or a new error may appear as an old one.

### Tested by breaking things

On 2026-12-28, an Arch in a virtual machine was broken on purpose, one way at a time, and restarted. Verify was
right in 3 of the 7 breakages caused by a package. In the other 4 it named nobody, and it never blamed the wrong package.

| What was done | What Verify said |
|---|---|
| Program: a new `nginx` that asks for a library that does not exist | **Right:** `nginx`, high confidence |
| Library: a new `pcre2` without the file `nginx` needs | **Right:** `pcre2`, medium confidence |
| The same `pcre2` inside an update of 28 packages | **Right:** only `pcre2`, low confidence |
| Library that pacman itself needs (`libnghttp3`) | **Missed:** shows the error, and warns that it could not ask pacman |
| Python module removed by force (`python-yaml`) | **Missed:** shows the errors, "no clear suspect" |
| New kernel with a damaged module, loaded by a system service | **Missed:** shows the error, "no clear suspect" |
| The same module, loaded only if the hardware asks for it | **Missed:** nothing was written to the journal, so no error appears |
| Mistake in the configuration of `nginx`, after an update of `nano` | **Right:** "no clear suspect", since no package is to blame |
| Nothing, only a restart | **Right:** "no clear suspect" for the errors of the system itself |

These results are from version 0.1.0. Since then, a service that fails to load a module points at the new kernel. That is
tested with the messages of this machine, but the breakages were not repeated.

These are few cases, chosen by who wrote the program, so they show how it behaves and are not a success rate.

## Your data

The journal erases old entries, so Verify keeps its own history of errors and of when the
computer started, with which kernel, for 90 days, readable only by you. Equal
errors become one, and only their first line is kept, without your name, the name of the computer, home folders, email
addresses, IP addresses or other numbers. This cleaning only recognizes known
formats: Wi-Fi names, names of other people and a password typed in the wrong place may stay. Verify also keeps the
theme you chose for the window, the position where it stopped reading the journal, the identifier of each start of the computer and, for each error, the path of the program and the unit that failed.
The path of a program in your home folder is not kept, but its name and its message are. What is past the
90 days goes away the next time Verify opens the history. What was kept while the clock of the computer was ahead may stay longer. The theme stays until you go back to "System" or delete the data.

`verify report` hides the same data and shows everything before you copy it. Names and
versions of packages appear in it, without your user name or the name of the computer. The exception is a computer named
after the distribution, as in `linux-cachyos`. A clipboard manager may keep what you copy.

```sh
cargo run -- data            # where the history is and what it holds
cargo run -- data --delete   # deletes everything
```

## Collect every hour

This is optional and off until you turn it on. Without it, the history only grows when you run `verify errors` or
`verify report`, or open the interface.

```sh
cargo install --path crates/cli --locked
install -Dm644 -t ~/.config/systemd/user systemd/verify-collect.service systemd/verify-collect.timer
systemctl --user daemon-reload
systemctl --user enable --now verify-collect.timer
```

To turn it off: `systemctl --user disable --now verify-collect.timer`.

## Interface

It has three pages: **Errors** (new and recurring ones, with evidence, suspects and the report), **History** (packages,
restarts, kernels and errors in order, by period and package) and **Local data** (what is kept, and how to delete it).
The theme follows the system, or you pick light or dark, and Verify remembers it. To open it without installing:

```sh
cargo run --release -p verify-app
```

## Develop

```sh
git config core.hooksPath .githooks   # once, after cloning
./scripts/verify.sh quick             # rules, translations, format, clippy and tests
./scripts/verify.sh full              # also builds a release and compares it with the real log
./scripts/make_gif.sh                 # makes the pictures of this page again
python3 scripts/rag.py search "journal field unit" --source arch
```

The project uses Claude Code, with rules in `CLAUDE.md`, five subagents and hooks in `.claude/`. The search (`rag.py`)
is local and covers the documents, the code and the installed pacman and systemd manuals.

## License

[MIT](LICENSE)
