# Releasing (maintainers)

The version in `Cargo.toml` is the only switch. There is no release branch, no release pull request, no changelog
file to maintain and no tag to push by hand.

## How to release

1. Open a pull request that sets `version` in `Cargo.toml` to the new version (run `cargo check` once so
   `Cargo.lock` follows) and merge it into `main`.
2. That is all. The `Release` workflow sees a version without a `vX.Y.Z` tag and then:
   1. runs the format check, Clippy and the tests again;
   2. publishes the crate to crates.io;
   3. creates the tag `vX.Y.Z` and a GitHub release whose notes are generated from the merged pull requests.

Every other push to `main` runs the same workflow, which sees that the version is already tagged and stops.

The version bump can be its own pull request or ride along with the last change of the release.

## Which version

The crate follows [Semantic Versioning](https://semver.org/):

| Change | Bump |
|---|---|
| Bug fix, documentation | patch |
| New resource, method, optional parameter or response field | minor |
| Anything that can break code that compiled before | major, or minor while the version is below 1.0.0 |

A version with a suffix (`1.0.0-rc.1`) is published as a pre-release: Cargo never picks it unless asked for by
its exact version, and the GitHub release is marked as a pre-release.

## Why it can be trusted

- **No stored registry token.** The workflow proves its identity to crates.io with OpenID Connect
  ([Trusted Publishing](https://crates.io/docs/trusted-publishing)) and gets a token that lives 30 minutes.
  crates.io accepts it only from `hsrcpay/rust-sdk`, the workflow file `release.yaml` and the `release` environment.
- **Nothing unverified ships.** The release job runs the checks itself, on the exact commit it publishes.
- **Reruns are safe.** If a run stops halfway, run it again: it skips the upload when the version is already on
  crates.io and still creates the tag and release.
- **Optional manual gate.** Add required reviewers to the `release` environment (repository settings,
  Environments) and every release waits for an approval.

A published version cannot be replaced. If a release is broken, fix it and release the next patch version; use
`cargo yank` for a version nobody should pick up any more.

## One-time setup

crates.io requires the very first upload of a crate to be done with a personal token. After that the workflow
takes over.

1. Log in to [crates.io](https://crates.io) and create an API token with the `publish-new` scope.
2. From a clean checkout of `main`: `cargo publish`. This reserves the name `hsrcpay` and uploads the first version.
   Revoke the token afterwards.
3. On crates.io open the crate, Settings, Trusted Publishing, Add, GitHub, and enter:
   repository owner `hsrcpay`, repository name `rust-sdk`, workflow filename `release.yaml`, environment `release`.
4. Push `main`. The workflow finds the version on crates.io already, skips the upload and creates the first tag
   and GitHub release.

## What CI checks

Formatting, Clippy with warnings as errors, the unit and API tests, the documentation build, a packaging dry run
(`cargo publish --dry-run`), a build with the `native-tls` feature and a build on the minimum supported Rust version.
