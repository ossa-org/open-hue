# Open Hue

Open Hue is a plugin of [Open Home](https://github.com/ossa-org/open-home) for Philips Hue lights behind a bridge on the LAN. The map of the system is [ARCHITECTURE.md](ARCHITECTURE.md). What a plugin can do is in the [Open Home SDK](https://github.com/ossa-org/open-home-sdk).

## Map

Nested `AGENTS.md` files hold area rules and the closest one wins. This repo has none.

| Path | What | Stack | Skill | Risk |
| --- | --- | --- | --- | --- |
| `crates/domain` | Lights, rooms, scenes, colors, and what a change may do | Rust | | |
| `crates/app` | Bridges kept connected, changes paced, behind ports | Rust | | secrets, concurrency |
| `crates/infrastructure` | Discovery, TLS, the API of the bridge, documents | Rust | | secrets |
| `crates/plugin` | Things and widgets of Open Home, rights, the requests of the page | Rust | | secrets, auth |
| `crates/pretend` | A made-up bridge for tests and the workbench. Not shipped | Rust | | |
| `web` | The page, the widgets, the icon and the languages | JavaScript | | screen |
| `e2e` | The plugin in a real Open Home | TypeScript | | |

## Commands

```bash
cargo run -p open-hue-plugin --example workbench
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo llvm-cov --workspace --fail-under-lines 92
pnpm install
pnpm licenses:check
pnpm test:e2e
docker buildx build --output type=local,dest=package .
```

The workbench is the page with a made-up bridge and no portal. `empty` at the end starts it without a bridge. The test command is the gate for a change, and `pnpm licenses:check` for a changed dependency. The last command builds the package for Open Home.

## Rules

**Stay on the LAN.** Do not add a Hue account, the cloud of the maker, or its discovery address. [Local bridges only](docs/decisions/local-bridges-only.md).

**Keep the hexagon.** `crates/domain` and `crates/app` do not depend on HTTP, TLS, a database or Open Home.

**Treat the key of a bridge as a secret.** Do not log it, print it, put it in an error, or send it before the certificate was compared with the pinned one.

**Check who asks.** Every route of the view takes a `Person` and goes through `rights.rs`. The portal checks actions by itself, but not the requests of the page.

**Ask no faster than a bridge can answer.** Every change goes through `Pace`. Do not send one from anywhere else.

**Read abilities from what the bridge reports.** Do not branch on a model name.

**Keep the page without a build.** `web` is plain modules, addresses are relative, and there are no cookies and no `localStorage`.

**Keep the interface grey and symmetric.** Colors are the variables of Open Home. Only a light, a scene and the sliders for them have colors of their own. A control on the left has one on the right.

**Start a widget with a drawing.** A new widget or a new look of one is agreed on as a picture in an issue, then built.

**Write titles in English.** A file in `web/languages` holds the words of each other language, with the English text as the key. A test compares the files.

**Name the same version in `Cargo.toml` and `open-home.json`.** A test compares them, and the release compares the tag.

**Do not comment code.** Documentation comments on functions, types and modules are fine. Enum variants, fields, and lines inside a body get none.

**Test what broke.** A fix comes with a test that fails without it. Tests talk to `crates/pretend`, never to a bridge of a person.

## Boundaries

Do not read the documents of the plugin or a backup into a chat, a log or a commit. Do not pair with or change a bridge unless its owner asks. Do not force-push `main`.

## Git

Commit only when the person asks. Use a conventional commit subject. The path of a change from issue to merge is [CONTRIBUTING.md](CONTRIBUTING.md).
