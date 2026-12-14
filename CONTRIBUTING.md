# Contributing

Thank you for helping. A report from a bridge or a lamp nobody here owns is worth as much as code.

## Ways to help

| You have | What helps |
| --- | --- |
| A bridge | A [bridge report](https://github.com/ossa-org/open-hue/issues/new?template=bridge-report.yml): what works and what does not with your lights |
| No bridge | The page and the widgets. The workbench runs them with a made-up bridge |
| Another language | A look at the words in [web/languages](web/languages), or a new file there |
| An idea | An issue before the code, so nobody builds something that cannot be merged |

Questions and ideas are issues too. A vulnerability is not: follow [SECURITY.md](SECURITY.md).

## Setting up

You need [Rust](https://rustup.rs). This starts the page with a made-up bridge, without Open Home and without lights:

```bash
cargo run -p open-hue-plugin --example workbench
```

The plugin builds on Linux and macOS. [Node.js](https://nodejs.org) and [pnpm](https://pnpm.io) are only for the licences and the end-to-end test, [Docker](https://docs.docker.com/get-docker/) only for the package.

## Before you share a log

Remove the key of the bridge, its id and address, and the names of people from anything you post, pictures included. Never attach a backup.

## Making a change

1. Fork the repository and make a branch from `main`.
2. Read [ARCHITECTURE.md](ARCHITECTURE.md) for the part you change, and the rules in [AGENTS.md](AGENTS.md). They are the same for people and for coding agents.
3. Make the change with a test. A small pull request with one purpose is reviewed first.
4. Run the checks below.
5. Open a pull request and fill in the template.

A change to the page or a widget needs a look in both themes and on a phone, and a screenshot in the pull request. A change to how the plugin talks to a bridge needs the model and software it was tried on.

A change that is hard to reverse, adds a service outside the LAN, or goes against a record in [docs/decisions](docs/decisions/README.md) starts as an issue.

## Checks

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm licenses:check
```

The same checks run on every pull request, and a test that installs the plugin in a real Open Home. To run that one here, build [Open Home](https://github.com/ossa-org/open-home) in the folder next to this one, then run `pnpm test:e2e`. After a dependency changes, run `pnpm licenses:update` and commit the result.

## Commits

Use a [conventional commit](https://www.conventionalcommits.org) subject, such as `fix(scenes): show the active one first`. Say why in the body when the change does not show it.

## Coding agents

You may use one. You answer for what it wrote: read it, run it, and say in the pull request that you used it.

## Licence of your contribution

Your contribution is licensed as the project is, under [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE) at the user's choice. There is no agreement to sign. Do not copy code from the official app, its firmware, or a project whose licence does not allow it.
