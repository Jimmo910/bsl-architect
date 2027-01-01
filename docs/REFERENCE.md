# Command and report reference

See [Settings](SETTINGS.md) for configuration and rule levels and the [guide](GUIDE.md)
for interpreting findings.

## Requirements

- Java 21 or later on the path as `java`, or specified with `--java`.
- The executable BSL Language Server JAR, version **1.1.0-rc.10**. Set `BSL_LS_JAR` or pass
  `--bsl-ls-jar`. The CLI neither downloads the JAR nor verifies its checksum. The SHA-256
  of `bsl-language-server-1.1.0-rc.10-exec.jar` is
  `ea6ebb5bcb46d92a6afd44db07d9ea5bb2c60f1f4c5ce77e1c79097004fd8ae7`.
- EDT sources including `src/Configuration/Configuration.mdo`, object `.mdo` files and
  `.bsl` files. Analysis needs neither the 1C platform nor an infobase.
- Git for revision comparisons, history and SHA-based caching. Without Git or outside
  a repository, `analyze` and `query` warn about the unknown revision and continue.
  Directory comparisons work without Git.
- Enough memory for the analyzer and concurrent Java processes. For a large extension
  on a memory-constrained runner, reduce concurrency to `--lsp-jobs 1` or set
  `BSL_ARCHITECT_LSP_JOBS=1`. This can increase runtime.

On Linux the analyzer checks Java's filename encoding (`sun.jnu.encoding` via
`-XshowSettings:properties -version`) once per process in the server environment.
If necessary it retries with `LC_ALL=C.UTF-8`. If the result still differs from UTF-8,
it warns once about non-ASCII paths and continues. If the probe itself fails, the first
nonempty value of `LC_ALL`, `LC_CTYPE` and `LANG` decides whether to set `LC_ALL=C.UTF-8`.
A value containing `UTF-8` or `UTF8` needs no override.

## Commands

### analyze

Build a snapshot of one revision. The summary describes the project, metrics, existing
issues and exit decision. Comparison-only rules still supply data to the summary, JSON
and architecture map.

```sh
bsl-architect analyze --repo . --out build/analysis
```

### diff

Compare the current working tree, including uncommitted changes, with a base.
The CLI uses `--base` first, then a nonempty `CI_MERGE_REQUEST_DIFF_BASE_SHA`, then
`git merge-base origin/main HEAD`. To compare two directories, use `--base-dir`
instead of `--base`.

```sh
bsl-architect diff --repo . --base origin/main --out build/comparison
bsl-architect diff --repo fixtures/diff-removed-module/head \
  --base-dir fixtures/diff-removed-module/base --out build/example --no-cache --lsp-jobs 1
```

The fixture has three calls to two removed modules. Both findings keep their blocking
severity. The default warn mode returns 74. Add `--mode block` to get exit code 1.

### query

Build a full snapshot, then explore one or more modules or methods. Pass each pattern
as a separate argument. Patterns match `Module.name` case-insensitively. The last dot
can separate a method pattern. Use `*` for any sequence and `?` for one character.

```sh
bsl-architect query 'Сервис*' --repo fixtures/multiline-call/head --direction callers
bsl-architect query 'Сервис*.Обработать' --repo fixtures/multiline-call/head \
  --depth 0 --format json --pretty-json
```

Traversal follows `Call` and `ByName`. External targets appear as sites only.
`callers` follows incoming edges, `callees` follows outgoing edges and `both` combines
two independent traversals from the roots. Roots start at depth 0. At `--depth 0`
there are no sites, but each root still has reference metrics after the tree.

These include global depth and chain (each cycle appears as one node with its members),
distinct calling modules for shotgun surgery, the share of wide commits when history
is available and feature envy candidates. JSON stores these in `query.reference`.
`--format json` writes the entire report with `query` populated. The command skips
rules, leaves `findings` empty and omits both the findings summary and MR comment.

### mr-comment

Create or update a GitLab MR comment from an existing Markdown file. Supply the name
of the environment variable containing the token. The token needs permission to write
MR notes.

```sh
bsl-architect mr-comment --file build/comparison/mr-comment.md \
  --api-url "$CI_API_V4_URL" --project "$CI_MERGE_REQUEST_PROJECT_ID" \
  --mr "$CI_MERGE_REQUEST_IID" --token-env MR_TOKEN --token-kind private
```

The command scans all note pages for bodies beginning with `<!-- bsl-architect:report -->`.
It updates the marked note with the lowest ID and deletes other marked duplicates.
**Reserve this prefix for analyzer reports.** The command does not check authorship.
It leaves all other notes alone. Success returns 0 and an API error returns 1.

### schema

Print the embedded JSON Schema without running Java or analyzing a project.

```sh
bsl-architect schema > report.schema.json
```

## Options

### Shared by analyze, diff and query

| Option | Purpose | Default |
|---|---|---|
| `--repo <dir>` | Repository root | `.` |
| `--config <file>` | TOML file relative to the repository. Explicit files must exist. | `bsl-architect.toml`, built-in settings if absent |
| `--out <dir>` | Write reports | `bsl-architect-out` for analyze and diff, stdout and log only for query |
| `--mode <mode>` | Handle blocking findings in `warn` or `block` mode | `warn` |
| `--bsl-ls-jar <file>` | Executable server JAR | `BSL_LS_JAR`, required if option omitted |
| `--java <file>` | JVM launcher | `java` |
| `--cache-dir <dir>` | Source and history cache | `bsl-architect-cache` in the system temporary directory |
| `--no-cache` | Skip cache reads and writes | Off |
| `--lsp-jobs <N>` | Positive limit on concurrent servers. Explicit option takes priority. | `BSL_ARCHITECT_LSP_JOBS`, otherwise 2 |
| `--project <pattern>` | Select EDT projects, repeatable | All discovered projects |
| `--pretty-json` | Indent JSON including query stdout | Compact JSON with trailing LF |
| `--comment-max-chars <N>` | MR comment budget in Unicode characters, minimum 4000 | 60000 |
| `--no-history` | Skip Git history and its metrics | Off |
| `--artifacts-url <URL>` | Base URL for HTML and JSON links in the comment | Unset |
| `--keep-temp` | Retain temporary files and server logs and print their location | Off |

Only relative `--config` paths resolve against the repository. Other relative CLI paths
resolve against the current working directory. A shortened comment keeps the verdict,
the first five blocking items and "Details". Counts replace omitted items and sites.
The map and JSON preserve the full data.

### Command-specific options

| Command | Option or argument | Purpose | Default |
|---|---|---|---|
| diff | `--base <ref>` | Git SHA or ref | CI variable, then merge base |
| diff | `--base-dir <dir>` | Filesystem base | Unset |
| query | `<pattern>...` | Module and method patterns | At least one required |
| query | `--depth <N>` | Traversal limit | 1 |
| query | `--direction <direction>` | `callers`, `callees` or `both` | `both` |
| query | `--format <format>` | `text` or `json` on stdout | `text` |
| mr-comment | `--file <file>` | Prepared Markdown | Required |
| mr-comment | `--api-url <URL>` | GitLab API URL including `/api/v4` | Required |
| mr-comment | `--project <project>` | MR project ID or path | Required |
| mr-comment | `--mr <iid>` | Project-local MR number | Required |
| mr-comment | `--token-env <name>` | Environment variable holding the token | Required |
| mr-comment | `--token-kind <kind>` | `private` uses `PRIVATE-TOKEN`, `job` uses `JOB-TOKEN` | `private` |
| All | `-h`, `--help` | Print help without analysis | |
| Top level | `-V`, `--version` | Print analyzer version without analysis | |

## Output files and exit codes

| File | Contents |
|---|---|
| `architecture.json` | Full model, metrics, settings, findings and comparison or query |
| `architecture.html` | Offline interactive map with search, filters, before/after views, call matrix and details |
| `mr-comment.md` | Marked MR comment with verdict, changes and settings deviations, omitted for query |
| `timings.json` | Nondeterministic durations in seconds and peak resident memory, separate from the model |

The CLI writes the summary, exit reason and timings to stderr. Early failure may leave no
report. Use a fresh output directory because the CLI does not remove old files.

| Code | Meaning for analyze and diff |
|---|---|
| 0 | No warnings or blockers. Informational findings are allowed. |
| 74 | A warning in either mode or a blocking finding in warn mode |
| 1 | A blocking finding in block mode or an analyzer failure in either mode, including settings, Java, JAR, LSP, Git or output errors |

A successful query returns 0 even with no matches. Failures return 1. Query never returns 74.

### Memory measurements

Analysis commands sample resident memory every 250 ms and once before completion.
Peaks use units of 1,048,576 bytes rounded to one decimal place.

- `memory.analyzer_peak_mb` covers the analyzer process.
- `memory.lsp_peak_mb` covers the sum of concurrent servers, zero on a cache hit without server startup.
- `memory.total_peak_mb` covers the whole process tree, including Git, grandchildren and Java wrappers. Wrappers count only here.
- `memory.samples` counts samples. Peaks occur independently and need not add up.

The log reports peaks or a measurement failure reason. If sampling fails, `timings.json`
omits `memory.*` and the analysis result and exit code stand. Without `--out`, query
reports measurements only on stderr. Process access can be restricted. Linux counts
processes without address space as zero bytes. On Windows and macOS, zero memory for
a live child is indistinguishable from denied access and fails measurement.

## Metrics

The production graph contains direct calls between distinct production modules.
It excludes tests, internal calls, references by name, metadata and external targets.

| Metric and JSON fields | Interpretation |
|---|---|
| Outgoing coupling, `ce` | Distinct other modules called, regardless of repetition |
| `ce_sites`, `callees` | Outgoing call site count and targets |
| Incoming coupling, `ca_files` / `ca_sites` | Production callers and sites potentially affected by a change |
| `ca_test_files` / `ca_test_sites` | Test callers and sites, counted separately |
| Instability, `instability` | Outgoing divided by total incoming and outgoing dependencies, undefined if both are zero |
| `sdp_violations` | All edges from more stable to less stable modules. The rule filters new edges by gap. |
| Cohesion, `lcom4`, `lcom4_groups` | Count and membership of method groups linked by internal calls, references by name or shared module variables |
| `topics`, `topic_count`, `topic_source`, `region_topics` | Export purposes from settings, split, interface areas or cohesion groups in priority order. Area count is independent. |
| `callers`, `caller_groups` | Methods and interface share by caller, plus exports grouped by shared production callers |
| `cycles` | Mutually reachable modules with edges and sites |
| `lines`, `methods`, `exports` | Physical lines, declarations and distinct exported names across branches |
| `ce_external`, `externals` | External base configuration modules outside Outgoing coupling |
| `ce_by_name` | Distinct other modules referenced by string name |
| `unused_exports` | No calls, test calls only or internal calls only. Self-recursion does not count as usage. |
| `god` | Lines exceed the threshold and exports, Cohesion and Outgoing coupling reach their minima |
| Server entry points | Exported names in server-call common modules, with privileged status identified separately |
| `hooks` | Interceptor counts by kind and full replacements without forwarding |
| Feature envy, `envy` | At least five calls to one other module, at least 70% of outgoing calls and more than twice the internal call count |
| `depth`, `depth_next` | Longest downstream path after collapsing cycles and its next step. Isolated modules have depth 0. |
| `server_calls` | Direct server sites in client methods and the subset in repeating loop regions |
| `pass_through` | Exported names whose every exported declaration has complexity 1, one direct outgoing call and at most five body lines |
| `complexity` | Cyclomatic complexity starting at 1 and increasing with branches, loops, logical operators and other decisions |

Low Incoming coupling or high Instability alone does not imply improvement. The report rates
Outgoing coupling, Cohesion and over-limit size. Only stateful modules get Cohesion colors.
Stateless libraries can have many independent functions. Only the overload rule uses Cohesion.
Tests have separate coupling, size and topic thresholds.

Export checks cover production common modules and managers, including methods added to
adopted modules. Forms, objects and commands are excluded. `unused-export` covers no calls
or test calls only. Internal-only usage stays in metrics. Variable dispatch, string calls
and library handlers can escape detection, so the default level is informational.
Interceptors, recognized name references, metadata and `public_api.methods` protect exports.

The analyzer recognizes names in configured functions, handler properties and
`ОписаниеОповещения`. Arbitrary exact literals require opt-in for the built-in parser.
Dynamic module retrieval, `Вычислить` and `Выполнить` remain unresolved and add no dependency.
`Запрос.Выполнить()` is an ordinary method call.

### Subsystems as components

An own production subsystem without own children is a component. A parent is a container.
Container membership does not imply membership in a child. Adopted subsystems describe
the base UI. Every module of an object inherits all its memberships.

Coverage counts own objects with modules and own production modules by placement in own
subsystems, one or several components, containers only, adopted subsystems only or none.
Objects without components stay outside the graph. A shared component makes calls internal.
Other production calls connect the source and target components. The report includes a
matrix, mutual pairs, cycles, interface method and module usage, cohesion groups, broad
containers, subsystem suggestions and placement hints.

### Git history

Use a full clone (`GIT_DEPTH: "0"` in CI). Fetch complete history for existing shallow
clones. A larger time window cannot recover missing commits. Shallow clones, missing Git
or SHA, directory comparisons, `--no-history` and `history.enabled = false` leave history
unavailable with a reason. The rest of the analysis continues.

The window covers `history.months` calendar months ending at the base commit in diff
(excluding MR commits) or head in analyze and query. Only non-merge commits touching
production BSL files within the configured size limits count. Task numbers come from
subjects or merged branch names, excluding dates, versions, times and MR references.
Distinct task counts suggest why code changed.

Hotspots combine frequency and size. Pain zones combine frequency and Incoming coupling.
Co-change strength is twice the shared commits divided by the sum of both modules' changes.
Strong pairs meet both shared-count and strength thresholds. A missing static edge suggests
a hidden relationship. Component pairs use commits independently of module thresholds.
Within-component and within-family shares describe where strong pairs reside. Query shows
the fraction of commits touching at least the configured number of objects.

The raw index lives in `<cache-dir>/history/<sha256>.json`, with a head index in
`history/heads/`. Keys include index version, Git roots and window. A descendant head
needs only new commits. A divergent branch requires a full read. The analyzer remaps
cached history to current modules on each run. `--no-cache` disables this cache too.

## How the analyzer builds a report

### Collecting calls

The analyzer runs BSL Language Server over standard input and output. The LSP client
requests `documentSymbol`, then `references` at each method name. The built-in parser
extracts structure, exports, local and intermodule calls, external dependencies, dynamic
calls, references by name and metadata. Each edge records `source` as `lsp`, `own` or `both`.

With test projects, each revision has two passes. The production pass uses the sole
production project's root or, for several projects, the revision root with tests excluded.
The test pass uses the revision root and keeps only test sites. It skips targets whose
owner and part collide across projects. Their built-in references get the explanation
`test-collision`. Without tests there is no second pass. Empty request sets start no server.

A server workspace may contain many extensions and at most one main configuration.
The server combines extensions but selects only the first main configuration in filesystem
order, silently losing references to others. The analyzer therefore rejects multiple main
configurations before startup and names the projects. Even excluded directories count
when visible to the server. Separate production and test extensions are supported.

The client waits for `Workspace <root> is ready` or, as a fallback, completion of all
progress notifications followed by one second of silence. Two successive full symbol
and reference passes must agree within `lsp.max_passes`. Timeouts, JSON-RPC errors,
disconnects or an unstable index fail analysis. The server receives settings through
`-Dapp.configuration.path`. A temporary directory isolates `HOME`, `USERPROFILE`,
`user.home` and `java.io.tmpdir`. Keep it with `--keep-temp` for troubleshooting.

Merging matches file, target and LSP position within a method token or literal.
Known false positives receive explanations. An LSP-only site in a matching literal
becomes `ByName/NameLiteral`. Other unexplained LSP-only sites remain `Call/Unrecognized`.

### Caching and comparing revisions

The source cache stores paired parser and server results. Its key includes revision SHA,
analyzer and pipeline versions, server version, project selection and the `projects`,
`dynamic`, `by_name` and `external` settings. Thresholds and severity changes reuse the
index. Merging, metrics and rules run again. The analyzer still checks Java and the JAR.

Changes in discovered EDT projects set `revision.dirty`. Dirty snapshots and directories
without a SHA bypass the source cache. Generations are written atomically. Corrupt entries
count as misses. Cache cleanup is manual.

For a Git diff, the analyzer extracts base EDT sources and settings into a temporary
directory. It retains base parser and project settings, skips base architecture settings
and applies head component and architecture settings to both revisions. Only new violations
qualify, including old sites that first violate a constraint in this MR.

Project, UUID and module kind identify module renames. A shared declaration mapping uses
name and body, unique names, similar names, token similarity and common callers to detect
moves and local renames. Declaration positions distinguish same-name branches. Line shifts
alone leave sites matched. Analyze and diff share the same head snapshot. A separate step
uses the base and unmatched head references to find calls to removed code.

## Known differences between sources

The following identifiers in `discrepancies[].explained` come from
`bsla-graph::KNOWN_DIFFERENCES`.

| Identifier | Description |
|---|---|
| `local-name` | The receiver is a local name or module variable. |
| `deleted-block` | The reference is in a deletion block. |
| `dynamic-accessor` | The reference uses a dynamically resolved module. |
| `global-unqualified` | Unqualified call to a global common module. |
| `this-object` | Internal call via ThisObject. |
| `non-export-target` | Call to a non-exported method of another module. |
| `object-form-module` | The target is an object, form or command module. |
| `test-collision` | A test references a module excluded from queries because project objects collide. |
| `unparsed-file` | Discrepancy in a file with a parse error. |

The first three explanations discard a false LSP edge. Dynamic access stays in
`unresolved`. Other explanations cover retained parser edges or file discrepancies.
`unparsed-file` also covers symbols because the file already has a dedicated rule.

The server can read metadata in excluded projects and resolve a duplicate name by
directory order. In test analysis, `test-collision` preserves the built-in reference
while excluding the other project from the snapshot, metrics and report.

Unexplained differences have `explained = null` and trigger `source-discrepancy`.
Inspect the source and both analyses for `lsp_only`, `own_only`, `symbol_lsp_only`
and `symbol_own_only`. External and metadata edges need no LSP confirmation. Matching
literals supplied by LSP become references by name without a discrepancy.

## Limits

- Boundary checks and architecture constraints compare violations against the base.
  A move between families, a newly internal method, a module rename or a membership change
  can make existing calls violate a rule. Applying head constraints and patterns to both
  revisions and treating new subsystems as present in both avoids reporting old calls
  solely because of a policy change. Use whole-project analysis to inspect those calls.
- Similar names, bodies or callers can make a deletion and addition look like a rename.
  Body similarity alone needs roughly 18 significant tokens per body.
- There is no type inference for `Объект.Метод()`, `Форма.Метод()` or
  `Менеджер = Документы.X; Менеджер.Метод()`. Missing edges cannot prove nonuse.
- External dependencies are estimates. Trusted contexts include common modules, managers,
  commands and forms, objects and record sets of own objects after known context names
  are excluded. Names also qualify through trusted evidence elsewhere in the snapshot
  or `external.modules`. An unconfirmed `Имя.Метод()` in an adopted form may refer to
  a base attribute. It only increments `unclassified_receivers`. The built-in platform
  tables cover 8.3.27.2490. New names can require table updates.
- Parameters, locals, assignments and loop variables shadow names throughout a method.
  Even a late assignment can affect an earlier call. Module variables are excluded as
  receivers and assigning to one does not make it local.
- The analyzer considers all preprocessor branches except `#Удаление` without evaluating
  conditions. With alternative full headers sharing a body, the first supplies method properties.
- Same-name objects in multiple production projects can confuse the server despite
  separate test analysis. The built-in parser prefers the caller's project.
- Only server version 1.1.0-rc.10 is supported here. Other versions can run but need
  independent verification. Built-in-only analysis is unavailable.
- EDT discovery stops at depth 3. Designer XML exports cannot substitute for EDT sources.
  Web, HTTP and integration service modules retain their metadata with kind `unknown`.
- Per-file errors preserve partial data and populate `unparsed`. Reports can be incomplete.
  With `panic=abort`, destructor-based child process cleanup is not guaranteed.
- A comment budget limits presentation. JSON keeps the full data. A GitLab `resource_group`
  serializes jobs within one pipeline project only. Fork and target pipelines can still race
  when updating the same note.

## JSON and determinism

The [report schema](../schema/report.schema.json) matches the embedded schema printed by
`schema`. Version **1.1.0** uses major changes for removal, renaming, type or meaning changes,
minor changes for added fields, sections or enum values and patch changes for descriptions.
Consumers should check the major version and tolerate unfamiliar enum values on minor updates.
The analyzer itself requires the exact version and all required fields when reading saved
reports. Regenerate incomplete reports. Missing values never silently become zeros or lists.
`Method.params` lists names and `parameters` contains structured parameter data.

| Top-level field | Contents |
|---|---|
| `schema_version` | Format version |
| `tool` | Analyzer, BSL Language Server and Java versions |
| `mode`, `run_mode` | `project`, `diff` or `query` and `warn` or `block` |
| `settings` | File, effective settings and deviations |
| `head`, `head_metrics` | Current snapshot and metrics |
| `base`, `base_metrics` | Base snapshot and metrics, null outside comparisons |
| `diff` | Modules, moves, edges, sites, cycles, deltas, calls to removed code and export changes, null outside comparisons |
| `query` | Patterns, direction, depth, roots, nodes, sites and reference metrics, null outside queries |
| `checks`, `history`, `history_note` | Checks performed, history or reason for its absence |
| `findings`, `summary` | Findings and outcome including `exit_code` and `exit_reason` |

Snapshots contain `revision`, `projects`, `modules`, `edges`, `unresolved`, `unparsed`,
`discrepancies`, `unclassified_receivers`, `subsystems` and `object_belongings`.
In both snapshots `modules[].methods[].body_sketch` is empty in reports. Matching uses it
internally and in the cache. JSON field names use snake_case. Example module keys include
`Рабочий:CommonModule.Сервис` and `Рабочий:Document.Заказ/ManagerModule`.
Paths use Unicode NFC and `/` relative to the revision root. Lines start at 1 and
UTF-16 columns at 0.

Identical inputs, versions, settings and formatting produce identical `architecture.json`
regardless of server concurrency or cache hits. Timings stay in the log and `timings.json`,
outside the model, map and comment. `--pretty-json` changes formatting bytes only.

## GitLab CI

Make the CLI, Git and Java available in the job environment and set `BSL_LS_JAR` to the
local executable JAR. This MR job uses the GitLab comparison base, keeps reports even on
failure and allows only warning exit code 74. Blocking findings and analyzer failures
fail the job.

```yaml
architecture:
  stage: test
  rules:
    - if: '$CI_PIPELINE_SOURCE == "merge_request_event"'
  variables:
    GIT_DEPTH: "0"
  script:
    - bsl-architect diff --mode block --out "architecture-$CI_JOB_ID"
  allow_failure:
    exit_codes: [74]
  artifacts:
    when: always
    paths:
      - "architecture-$CI_JOB_ID/"
```

The job saves the comment as an artifact. To publish it, run `mr-comment` separately
with the generated file and an authorized token. Supply `--artifacts-url` during analysis
to include links in the comment.
