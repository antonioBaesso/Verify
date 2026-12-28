# Architecture

[Leia em português](ARCHITECTURE.pt-BR.md)

The reason for each choice is in [SCOPE.md](SCOPE.md). These are the rules. The ones marked with ⚙ are checked by
`scripts/check_arch.py`.

| Layer | Does | May depend on |
|---|---|---|
| `core` | Pure rules: parse, group, compare, pick suspects | nothing |
| `collector` | Reads pacman, the journal and systemd; writes the SQLite file | `core` |
| `cli` | Arguments and text in the terminal | `core`, `collector` |
| `service` | D-Bus | `core`, `collector` |
| `app` | Flutter interface | only the D-Bus contract |

1. ⚙ Dependencies follow the table.
2. ⚙ `core` does not touch files, processes, the environment, the network or the clock, and does not print. It receives
   text and time ready to use.
3. ⚙ No network, no `unsafe`, no shell and no raised privileges.
4. ⚙ Files in `src` have up to 400 lines.
5. Business rules live in `core`. `cli` and `service` only translate input and output.
6. Journal, SQLite and D-Bus formats do not appear in `core` types.
7. Malformed input is counted and reported. It does not cause a `panic` or vanish silently.
8. No abstraction before its second real use.
9. `core` and `collector` hold no text for people: they return values, and whoever shows them picks the language.
