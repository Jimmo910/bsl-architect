# bsl-architect

A tool for the architecture of 1C:Enterprise (BSL) code. It reads the sources of an EDT project, builds a map of who calls whom,
checks the map against your architecture rules, and shows what a merge request changes in it.

It is a single command-line program written in Rust. It does not need the 1C platform or an infobase: it reads source files.

Help is welcome: ideas, bug reports, samples of code it reads wrongly, pull requests. See [Contributing](#contributing).

## Why

Text search does not answer architecture questions about BSL code. A call can span several lines, a module can be reached
through a string name, a local variable can shadow a module. Linters check a line or a method; they do not show that a change
adds a dependency cycle, calls a removed method, or bypasses a module's public interface.

bsl-architect answers questions such as:

- Who calls this module, from how many places, and what does it call?
- Does the code follow the layers and contracts we agreed on?
- Does this merge request add a cycle, a forbidden dependency, or a call to an internal method of another module?
- Does it call something that it removes or renames? Does it break a public interface?
- Which modules are too large, do several unrelated jobs, or change too often?

## What it checks

- **Call map:** direct calls, calls by name, calls of removed methods, dynamic calls, exports that nobody uses.
- **Layers and contracts:** layers, independent groups, forbidden directions, "only through the interface" rules from the
  settings file.
- **Cycles:** between modules and between subsystems.
- **Public interfaces:** incompatible changes, calls to internal methods, overridable modules, interceptors.
- **Subsystems:** unrelated parts inside one subsystem, objects without a subsystem and where they could belong.
- **Hotspots:** modules that change often and modules that usually change together, from git history.
- **Coupling and cohesion:** outgoing and incoming coupling, instability, cohesion (LCOM4), module size, number of topics.

Every rule has a level: `off`, `info`, `warn` or `block`. The [guide](docs/GUIDE.md) explains each finding and what to do about it.

Two sources are compared with each other: the analyzer's own parser and
[BSL Language Server](https://github.com/1c-syntax/bsl-language-server). A difference that has no known explanation is
reported and is not hidden.

## Requirements

- Java 21 or later.
- BSL Language Server **1.1.0-rc.10**, the `-exec.jar` file from its
  [release page](https://github.com/1c-syntax/bsl-language-server/releases/tag/v1.1.0-rc.10). Other versions are not tested.
- Git, for comparing revisions and for history metrics.
- Sources in the 1C:EDT format (`src/Configuration/Configuration.mdo`, `.mdo` and `.bsl` files).
- Memory: a large extension takes about 1.5 GB per language server process. Two processes run by default; `--lsp-jobs 1`
  uses less memory and more time.

Linux is checked in CI. The code also supports macOS and Windows.

## Install

There are no prebuilt binaries yet. Build from source with [rustup](https://rustup.rs); the toolchain version is pinned in
`rust-toolchain.toml`.

```sh
git clone https://github.com/Jimmo910/bsl-architect.git
cd bsl-architect
cargo build --release --locked -p bsla-cli
```

The program is `target/release/bsl-architect`.

## Usage

Tell the analyzer where the language server is, then run it in the root of your repository:

```sh
export BSL_LS_JAR=/path/to/bsl-language-server-1.1.0-rc.10-exec.jar

# The whole project
bsl-architect analyze --repo . --out build/architecture

# The working tree against a base revision
bsl-architect diff --repo . --base origin/main --out build/architecture

# Who calls the modules whose names match a mask
bsl-architect query 'Сервис*' --repo . --direction callers --depth 2
```

`analyze` and `diff` write these files to the `--out` directory:

| File | Contents |
|---|---|
| `architecture.html` | Interactive map: modules, call sites, findings. One file, works offline |
| `mr-comment.md` | Short Markdown report for a merge request |
| `architecture.json` | Complete data; `bsl-architect schema` prints its JSON Schema |
| `timings.json` | Stage times and peak memory |

Exit codes: `0` - no warnings, `74` - there are warnings, `1` - a blocking rule is broken in `--mode block`, or the analysis
failed. The default `--mode warn` never blocks a merge because of findings.

`bsl-architect mr-comment` creates or updates the report as a comment of a GitLab merge request. All commands, options and a CI
example are in the [reference](docs/REFERENCE.md).

### Try it on a sample

The repository has small sample projects. In this one the new revision removes two modules that are still called:

```sh
bsl-architect diff --repo fixtures/diff-removed-module/head --base-dir fixtures/diff-removed-module/base --out build/sample
```

The program exits with code 74, and `build/sample/mr-comment.md` contains this report:

> 🔴 **Fix required: removed module still called (2 call sites) and 1 more**
>
> Warning mode allows merging.
>
> This MR removes or renames Module `Старый`, but these calls remain:
>
> - 🔴 `DataProcessor.Экран/Form.Форма`, line 2
> - 🔴 `Вызовы`, line 2
>
> **What to do:** restore the module or fix these calls.
>
> This MR removes or renames Module `ТолькоФорма`, but these calls remain:
>
> - 🔴 `DataProcessor.Экран/Form.Форма`, line 5
>
> **What to do:** restore the module or fix these calls.
>
> 🟢 **Passed checks**
>
> - 🟢 No new dependency cycles.
> - 🟢 All files parsed. No unexplained discrepancies between sources.
> - 🟢 No new calls to internal methods of other modules.
> - 🟢 No new calls to internal modules of the base configuration.
> - 🟢 No breaking public interface changes.
> - 🟢 No new interceptors fully replace a standard method.
> - 🟢 No new overloaded modules.
> - 🟢 No new dependencies from stable modules to less stable ones.
>
> <details><summary>Coupling and Cohesion of affected modules</summary>
>
> | Module | In MR | Lines | Outgoing coupling | Incoming coupling (modules / sites) | Instability | Cohesion (parts) |
> | --- | --- | ---: | ---: | ---: | ---: | ---: |
> | `Старый` | removed | 3 | 🟢 0 | 2 / 2 | 0.00 | 1 |
> | `ТолькоФорма` | removed | 3 | 🟢 0 | 1 / 1 | 0.00 | 1 |
> | `DataProcessor.Экран/Form.Форма` | affected | 6 | 🟢 0 ↓ better (was 2) | 0 / 0 | — (was 1.00) | 1 = |
> | `Вызовы` | affected | 4 | 🟢 0 ↓ better (was 1) | 0 / 0 | — (was 1.00) | 1 = |
>
> Key: 🔴 poor, 🟡 worth checking, 🟢 good. Compared with the target branch, ↑ means worse, ↓ better and = unchanged. Only modules with module variables get a Cohesion rating. For stateless modules the value is for reference.
>
> - **Outgoing coupling** counts the other modules this module calls. More dependencies make it more fragile.
> - **Incoming coupling** counts modules that call this module and their call sites. Higher counts mean changes may affect more code.
> - **Instability** ranges from 0 to 1. At 0, other modules rely on this one and it has no dependencies. Change it carefully. At 1, it depends on others and has no callers, so changes are easier.
> - **Cohesion** counts independent parts based on calls between methods. One part means a unified module. Check modules with 2–3 parts and consider splitting those with 4 or more. This metric alone never produces a finding.
> - **Affected** means the MR changed the metrics of a module without editing it.
>
> </details>
>
> <details><summary>Details</summary>
>
> Module changes: removed 2.
> History unavailable when comparing directories (--base-dir).
>
> Analyzer 0.2.0, BSL Language Server 1.1.0-rc.10, comparison unavailable → unavailable.
>
> </details>

## Settings

Settings are read from `bsl-architect.toml` in the root of the analyzed repository. Without this file the built-in defaults
apply. For example:

```toml
[thresholds]
ce = 8

[rules]
unused-export = "warn"

[[architecture.groups]]
name = "Sales"
modules = ["Продажи*"]

[[architecture.groups]]
name = "Reports"
modules = ["Отчеты*"]

[[architecture.forbidden]]
name = "Sales do not depend on reports"
from = "Sales"
to = "Reports"
```

All keys and their defaults are in the [settings reference](docs/SETTINGS.md).

## Limits

- The analysis is static. A module name that is computed at run time cannot be resolved; such places are listed separately.
- Modules of a base configuration that are not in the repository are counted as external, without checking their methods.
- Names of platform global properties and manager methods come from built-in tables for platform version 8.3.27. A newer
  platform can add names the tables do not have.
- Only the EDT source format is a supported input.
- Comments are posted to GitLab only. On other platforms use `mr-comment.md` directly.
- The metrics show where to look. A high number is not a proof of bad design.

## Contributing

Ideas, bug reports, samples of code that the analyzer reads wrongly, and pull requests are welcome, in English or Russian.
A wrong or missing call with a few lines of BSL that reproduce it is the most useful report. Please write a small invented
example: do not post your clients' code. [CONTRIBUTING.md](CONTRIBUTING.md) explains where to start.

To build and test:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

Tests that need the language server are marked `#[ignore]`. Normal CI runs the live pipeline tests and five fixtures.
To compare all fixtures, start "Full BSL LS comparison" from the Actions tab.
Set `BSLA_FIXTURE_ONLY` to a comma-separated list of fixture directories (for example, `by-name,diff-api-compat`)
to select all `expected*.json` files in those directories before sharding.

Some tests of the HTML map need Node.js and jsdom: without them they are skipped locally and fail in CI.

| Crate | Purpose |
|---|---|
| `bsla-core` | Shared types, settings, names, text helpers |
| `bsla-model` | Reads EDT metadata: projects, objects, subsystems |
| `bsla-bsl` | Lexer, module structure and call extraction for BSL |
| `bsla-lsp` | Talks to BSL Language Server |
| `bsla-graph` | Merges both sources, builds the graph and metrics |
| `bsla-diff` | Compares two revisions |
| `bsla-history` | Reads git history |
| `bsla-rules` | Settings and rules |
| `bsla-report` | JSON, HTML map, Markdown comment |
| `bsla-cli` | The `bsl-architect` program |

## License

[MIT](LICENSE). BSL Language Server is a separate program with its own licence; it is not included here.

1C:Enterprise and 1C:EDT are products of the 1C company. This project is not affiliated with it.
