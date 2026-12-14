# Maintainers

## People

| Who | Looks after |
| --- | --- |
| [@sonquer](https://github.com/sonquer) | Everything |

[.github/CODEOWNERS](.github/CODEOWNERS) asks the right person for a review.

## Roles

| Role | Can | How to become one |
| --- | --- | --- |
| Contributor | Open issues and pull requests, and review those of others | Open one |
| Triager | Also label, sort and close issues | Ask, after a few useful reports or reviews |
| Maintainer | Also merge, release, and change the rules | Invited by the maintainers after steady, careful work in an area |

A maintainer who has been away for six months moves to contributor and can come back by asking.

## What needs whom

| Change | Needs |
| --- | --- |
| Anything on `main` | A pull request, green checks, and one maintainer who did not write it. While there is a single maintainer, green checks are enough for that person |
| Pairing, keys, rights and storage | The owner of that area |
| A record in `docs/decisions`, the licence, this file, or `AGENTS.md` | An issue that stays open for a week, then every maintainer |
| A release | A maintainer |

## Decisions

Maintainers look for agreement in the issue. When there is none, the owner of the area decides and writes down why. A decision that is hard to reverse gets a record in [docs/decisions](docs/decisions/README.md).

## Releases

Versions follow [semantic versioning](https://semver.org). Before 1.0.0 a minor version may change how something works. The version is written in `Cargo.toml` and in `open-home.json`.

1. Open a pull request that changes both, with a subject such as `chore: release 0.1.1`. Run `cargo check` so that `Cargo.lock` follows.
2. Merge it and wait for CI on `main`.
3. Tag that commit and push the tag:

   ```bash
   git tag -a v0.1.1 -m "Open Hue 0.1.1"
   git push origin v0.1.1
   ```

4. [The release workflow](.github/workflows/release.yml) checks the tag, builds the packages for four kinds of machines, and publishes a release with notes and checksums.
5. Install the plugin in Open Home by the address of the repository, and try it with a bridge.

A tag such as `v0.1.1-beta.1` makes a pre-release. A published tag is never moved: a mistake gets a new version.
