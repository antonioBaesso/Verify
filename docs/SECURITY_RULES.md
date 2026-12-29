# Security and data protection

[Leia em português](SECURITY_RULES.pt-BR.md)

## Security

Verify reads data that other programs write. Every log is untrusted input.

1. It runs as a regular user. It never asks for or uses administrator rights.
2. It is read only on the system. It only writes to its own data folder.
3. Outside programs are run directly, with separate arguments and `--` before values that come from outside.
4. SQL always uses parameters.
5. Control characters from logs are neutralized before reaching the terminal: a message may carry ANSI sequences.
6. Reading has limits: a huge line or log does not exhaust the memory.
7. A new dependency needs a reason, active maintenance and a compatible license.
8. The systemd unit uses the restrictions that work in user mode (`NoNewPrivileges=`, for example).

## Personal data

Logs may hold user names, host names, IP addresses, file paths, Wi-Fi networks and even mistyped passwords.

1. **Collect the minimum.** Only fields a feature uses. Never keep the whole line "just in case".
2. **Keep it for a set time.** The limit is documented, and what is past it is deleted.
3. **Protect it.** The folder has mode `0700` and the files in it `0600`, in `$XDG_STATE_HOME/verify`.
4. **Give control.** The person can see where the data is and delete everything with one command.
5. **Nothing leaves the machine.** No network, telemetry or automatic error reports.
6. **Redact before sharing.** The report replaces personal data with markers and shows a preview. Automatic redaction can
   fail, and the screen says so.
7. **Clean samples.** Nothing in `fixtures/` identifies a person or a machine. Use `user`, `host` and `192.0.2.1`.

These principles follow the ideas of necessity, transparency and security in Brazil's data protection law (LGPD). They
are not legal advice.

## When developing with AI

What Claude reads goes to the model. The hook asks before opening the real journal; prefer the samples in `fixtures/`.
