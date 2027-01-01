# Contributing

Thank you for helping. Write in English or Russian, whichever is easier for you.

## Ways to help

- **Code that is read wrongly.** A call that is missing, extra or points to the wrong place. Attach the smallest BSL sample that
  shows it and say what you expected.
- **Bugs.** A crash, a wrong number, a broken page or comment.
- **Ideas.** A rule or a view you miss. Describe the question about your architecture that it should answer.
- **Pull requests.** Fixes and documentation can come right away. For a new rule or a larger change, open an issue first, so that
  we agree on the behaviour before you spend time on it.

**Do not post your clients' or employer's code, names or data.** Rewrite the sample with invented names. Look through
`architecture.html`, `architecture.json` and `mr-comment.md` before attaching them: they contain names and paths from your project.

## Build and test

You need [rustup](https://rustup.rs); the toolchain version is pinned in `rust-toolchain.toml`.

```sh
cargo build --locked -p bsla-cli
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
node --test fixtures/fixtures.test.cjs
```

These commands do not need Java. Tests that run BSL Language Server are marked `#[ignore]`; CI runs the main ones for every pull
request.

## Where to start

- `fixtures/` holds small 1C projects with expected results. A new fixture is a good first pull request:
  [fixtures/README.md](fixtures/README.md) describes the format.
- `crates/bsla-bsl` finds calls in BSL code, `crates/bsla-rules` turns facts into findings, `crates/bsla-report` draws the map and
  writes the comment. The full list is in the [README](README.md#contributing).
- [docs/GUIDE.md](docs/GUIDE.md) explains every finding. Update it, and [docs/SETTINGS.md](docs/SETTINGS.md), when behaviour changes.

Add a test with every fix. Contributions are accepted under the [MIT license](LICENSE) of the project.
