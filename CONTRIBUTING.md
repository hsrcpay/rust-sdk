# Contributing to hsrcpay (Rust)

Thanks for helping improve the HSRCPay Rust SDK. Please read the [Code of Conduct](CODE_OF_CONDUCT.md) first.

## Ground rules

- **Tests required.** Bug fixes need a regression test, features need tests.
- **The API is the contract.** Request and response types mirror the HSRCPay API. The SDK checks the text patterns of
  the API document before sending; the other value rules (minimums, lengths) are left to the API.
- **Never break reading.** Response structs ignore unknown fields, and string enums are declared with `string_enum!`
  so that a new API value lands in `Unknown` instead of failing.
- **No `unsafe`.** The crate forbids it.
- **Document public items.** `missing_docs` is on and CI treats warnings as errors.

## Development

```sh
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
```

## Layout

- `src/client.rs`, `src/http.rs`, `src/error.rs`, `src/key.rs`: the core (clients, retries, error mapping).
- `src/macros.rs`: `string_enum!` and `params!`, used by every resource.
- `src/resources/<name>.rs`: one module per API resource. `refunds.rs` is the smallest complete example.
- `tests/api/<name>.rs`: tests of the public API against a local mock server.

## Branching and releases

`main` is the only long-lived branch. Open pull requests against `main`; they are squash merged.

Pushes and pull requests run CI. A release happens when a pull request that changes `version` in `Cargo.toml` is
merged: the release workflow publishes to crates.io and creates the tag and the GitHub release. Nobody tags or
publishes by hand. See [docs/releasing.md](docs/releasing.md).

## Pull request process

1. Open an issue first for large changes or new API surface.
2. Create a topic branch from `main`, keep the pull request small and focused.
3. Fill in the pull request template and make sure CI is green.
4. A maintainer review (see `.github/CODEOWNERS`) is required before merge.

## Licensing

This repository is under the [HSRCPAY API Client License](LICENSE). By submitting a contribution you confirm that you
have the right to submit it and that it is provided under the same license.

## Security

Do not open public issues for vulnerabilities. See [SECURITY.md](SECURITY.md).
