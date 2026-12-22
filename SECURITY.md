# Security policy

Skiff handles SSH credentials, so security reports are taken seriously.

## Reporting a vulnerability

**Please do not open a public issue.** Use GitHub's private reporting instead:
[Report a vulnerability](https://github.com/SakibSibly/skiff/security/advisories/new).

Include what you found, how to reproduce it, and the Skiff version. You can expect an acknowledgement within a
few days. We'll agree on a fix and a disclosure date with you, and credit you in the advisory unless you prefer not.

## Scope

In scope: credential handling (keyring, passphrases, memory), host key verification, SFTP path handling (for example
a malicious server writing outside the chosen folder), the webview/IPC boundary, and the packaging.

Out of scope: weaknesses in the SSH servers you connect to, or problems that need an attacker who already controls
your user account.

## Supported versions

Only the latest release receives security fixes while the project is on 0.x.

## Design notes

- Host keys are verified against `~/.ssh/known_hosts`; a changed key blocks the connection and is never saved.
- Secrets live only in the system keyring, are zeroized after use and are never returned to the UI.
- The webview loads bundled assets only, under a strict CSP.
- CBC and 3DES are disabled; AES-GCM and ChaCha20-Poly1305 are preferred.
