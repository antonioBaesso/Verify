# Verify: scope

[Leia em português](SCOPE.pt-BR.md)

Written on 2026-12-28. This document rules: what is not in version 1 comes later.

## Problem

On rolling release distributions, one update replaces dozens of packages at once. When something stops working, the
answer is spread across the pacman log, the journal and systemd, and the person has to cross them by hand.

**For whom:** people who use Arch, CachyOS and derivatives on the desktop and can open a terminal, but do not want to dig
through logs at every breakage.

**Promise:** in less than a minute, see what changed, which errors are new and which packages are suspects.

## Principles

1. **A suspect is not guilty.** The app shows evidence and never claims to have found the cause.
2. **Only facts.** Without enough data, it says "I don't know" and explains what is missing.
3. **Read only.** Version 1 does not change packages, services or snapshots and does not ask for an administrator password.
4. **All local.** Logs hold personal data. Version 1 does not use the network.
5. **Two languages.** The app follows the system language: Portuguese or English.

## Version 1

### Features and acceptance criteria

**F1. History of changes**
- Reads `/var/log/pacman.log` and groups by transaction: installed, upgraded, removed and downgraded.
- Shows the old and new versions. An interrupted transaction appears as incomplete.
- An unknown line is skipped and counted, without stopping the reading.

**F2. New errors**
- By default, compares with the last transaction that touched packages, even an interrupted one.
- Reads the journal as JSON (priority `err` or worse) and the failed units, from the system and the user.
- Groups equal messages, ignoring PIDs, addresses and changing numbers.
- An error is only "new" if it was not in the history before the change. If that history is short, the screen warns.

**F3. Timeline**
- Shows transactions, reboots, kernel changes and new errors in order.
- Filters by period and by package.

**F4. Suspects**
- For each new error, lists up to 3 packages, with the reasons spelled out.
- Without a plausible link, shows "no clear suspect".

**F5. Report**
- Copies a Markdown summary to use in forums and issues.
- Hides the user name, the host name and IP addresses, and shows a preview before copying.

### How a suspect is chosen

Fixed rules that can be explained, without AI:

| Signal | Weight |
|---|---|
| The executable or unit that failed belongs to the changed package | Strong |
| The changed package is a direct dependency of what failed | Medium |
| The error appeared shortly after the change took effect | Medium |
| Many packages changed in the same transaction | Lowers the confidence |

**Taking effect is not the same as being installed.** A new kernel only counts after a reboot, and a running service may
keep the old library. The clock starts at the boot or at the restart of the service, not when pacman ran.

### Out of version 1

- Downgrading packages or restoring snapshots
- AI, accounts, cloud or telemetry
- apt, dnf and other package managers
- CPU/RAM monitor, notifications and a Plasma widget

## What was checked on the development machine

| Fact | Consequence |
|---|---|
| `pacman.log` is readable without root and goes from 2026-07-16 to 2026-12-27, with 153 transactions and 3,710 upgrades | F1 is viable and there is real data to test with |
| The user can read the journal, for being in the `wheel` and `sys` groups | F2 works without a password here. On another machine, the app must notice the lack of access |
| **The journal only keeps 2 boots, since 2026-12-26** | The biggest risk: there is no way to compare with weeks ago. Verify must keep its own history |
| There are 35 error lines in the current boot | Without grouping and comparing, the list is noise |
| There is one real failure: the Vesktop autostart | A good first test case |
| The system uses btrfs, snapper and two kernels | Downgrading is viable in a future version |
| Rust and CMake are not installed | They are needed for the core and to build Flutter on Linux |

## Architecture

```mermaid
flowchart LR
    L["pacman.log"] --> C
    J["journal"] --> C
    S["systemd"] --> C
    C["Collector (Rust)<br>user timer"] --> DB[("SQLite<br>local history")]
    DB --> N["Core (Rust)<br>pure rules"]
    N --> CLI["CLI"]
    N --> B["Session<br>D-Bus service"]
    B --> UI["Interface (Flutter)"]
```

| Decision | Why |
|---|---|
| Rust in the core | Light program, good at reading large logs, and a new skill in the portfolio |
| Flutter in the interface | Reuses the experience from Kairos |
| A systemd timer, not a process that is always running | Collecting now and then is enough, with minimal cost while idle |
| Its own SQLite file | The journal erases the past; without it there is no "before" to compare with |
| CLI before the interface | Proves the rules early and is already useful on its own |
| D-Bus only in stage 4 | The CLI does not need it |

Planned structure:

```text
Verify/
├── crates/
│   ├── core/       pure rules, with no access to the system
│   ├── collector/  pacman, journal, systemd and SQLite
│   ├── cli/        terminal command
│   └── service/    D-Bus
├── app/            Flutter interface
├── fixtures/       real logs, without personal data
└── docs/
```

## Stages

Each stage ends with something that works.

1. **History.** The CLI lists the transactions in `pacman.log`.
2. **Errors.** Collector, SQLite, timer and grouping of messages.
3. **Suspects.** Rules, reasons and report. *The CLI can already be published.*
4. **Interface.** D-Bus service, timeline, details and light/dark theme.
5. **Launch.** AUR package, README with a GIF, CI and a release.

## Done when

- The listed transactions match the count in the real `pacman.log`.
- In breakages caused on purpose in a virtual machine, the right package is among the 3 suspects. The README publishes
  the result, including the misses.
- On a system without changes, no suspect is made up.
- The tests run in CI with sample logs, without depending on the machine.
- The package installs and uninstalls without leaving a service running.

## Risks

| Risk | Response |
|---|---|
| Little history right after installing | Import what the journal has and show since when there is data |
| False suspects | Show the reasons, lower the confidence of large transactions and accept "I don't know" |
| A failure that writes no log | Say so and show only what changed |
| Personal data in samples or reports | Hide by default and review before publishing |
| "Verify" is a common name and hard to find in searches | Check AUR, Flathub and GitHub before publishing; if needed, use a more specific package name |

## After version 1

1. Downgrade with confirmation, through snapper or the pacman cache.
2. Optional explanation by AI, limited to the collected facts.
3. A warning when a new error appears after an update.
4. Other distributions.
