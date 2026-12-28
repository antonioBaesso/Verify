# Verify: project rules

App for Arch Linux and its derivatives that crosses pacman updates with new errors in the journal. Rust core, future
interface in Flutter. `docs/SCOPE.md` rules; the rest is in `docs/ARCHITECTURE.md` and `docs/SECURITY_RULES.md`.

## How to work
1. Do only the stage that was asked for. What the scope leaves for later stays out.
2. Look for context before assuming: `python3 scripts/rag.py search "terms"`. For pacman and systemd use
   `--source arch`: those are the manuals installed on this machine.
3. Start with the test that proves the acceptance criterion.
4. Run `./scripts/verify.sh quick`. Before closing a stage, `full`.
5. Ask for the reviews the change needs, in parallel, and fix what is confirmed:

| Subagent | When |
|---|---|
| `tester` | Every behavior change |
| `architect` | New file, new layer or moved code |
| `security` | Outside input, processes, SQL, permissions, dependencies or systemd units |
| `data-protection` | Collecting, keeping, showing or exporting data; `fixtures/` |
| `committer` | Last, when the person asks for the commit |

A text-only change needs no review.

## Language
- The project is in English: code, comments, tests, documents, commits and pull requests.
- `README.md` and everything in `docs/` have a Portuguese translation next to them (`X.pt-BR.md`). Change both together;
  `scripts/check_docs.py` compares their structure.
- Every text the app shows exists in both languages and follows the system language.
- Talk to the person in the language they use.

## Limits
- The system is read only. Do not install packages, turn on services or use `sudo`: ask the person.
- Do not read the real journal without need. Do not copy real data to `fixtures/` without cleaning it.
- Do not work around a hook. If it is wrong, say which rule and why.
- Do not weaken a test to make it pass.
