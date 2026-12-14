# Security

## Reporting a vulnerability

Use [private vulnerability reporting](https://github.com/ossa-org/open-hue/security/advisories/new). Do not open an issue or a pull request for it.

Say what an attacker can do, what they need for it, and how to repeat it. Do not send a real key of a bridge or a backup.

You get an answer within a week. A fix is published together with an advisory that names you, unless you prefer not to be named.

## Supported versions

Only the newest version and `main` get fixes.

## What matters most

- A key of a bridge that leaves the home, or shows up in a log or an error
- A key that is sent to a device other than the paired bridge
- A person who sees or changes a light they have no right to
- Anything that makes the plugin talk to a host outside the LAN

The key is stored in the documents of Open Home, and its backups contain it. That is known and described in [ARCHITECTURE.md](ARCHITECTURE.md#data-stores). Weaknesses in the bridge itself belong to its maker.
