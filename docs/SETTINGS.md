# Settings reference

Place `bsl-architect.toml` at the extension root. Without it, the analyzer uses the built-in defaults.
Override only the keys you need. **Lists replace the entire default list.** An unknown section,
key, rule or level stops analysis with exit code 1. JSON records all overrides that differ from
defaults in `settings.deviations`. The MR comment lists them under "Details". A shortened comment
shows the first three and the total.

## Rules

Set each rule independently in `[rules]`. Use `off` to disable a rule, `info` to report without
changing the exit code, `warn` for exit code 74 and `block` for exit code 1 in block mode or
74 in warn mode. The [guide](GUIDE.md) explains the risks and suggested fixes.

| Rule | When it applies | Default |
|---|---|---|
| `removed-call` | A call still uses a removed or renamed module or export, or a method that lost export status. | `block` |
| `new-cycle` | A production cycle gains members or forms anew. Shrinking a cycle is safe. The comparison lists entrants and new internal calls. Whole-project analysis lists all cycles. | `warn` |
| `ce` | An existing production module gains a dependency at a new site above half the threshold, or coupling grows because a target split. A new module exceeds the threshold. Existing test module growth is exempt. | `warn` |
| `module-size` | A new module exceeds the line limit. An existing one crosses it or grows by at least a tenth of the threshold while over it. | `warn` |
| `unused-export` | A new export has no callers or only test callers. Whole-project analysis checks all eligible exports. Calls through variables or strings and library handlers can escape detection. | `info` |
| `topics` | Reliable topics increase. Interface areas must exceed both the base count and the threshold in an existing module. | `warn` |
| `export-changed` | An export's contract or body changes with callers present, or a public name appears. | `info` |
| `dynamic-call` | A new dynamic call cannot be resolved statically. Whole-project data includes all unresolved calls. | `info` |
| `unparsed-file` | A file cannot be read or parsed. Only new failures appear in an MR. | `warn` |
| `source-discrepancy` | The two sources disagree without a known explanation. | `warn` |
| `api-visibility` | A new or existing call first violates an internal method boundary across families without a shared component. | `warn` |
| `overridable-call` | A call to an own overridable module first crosses its library boundary. Membership requires the same family or a matching stem followed by uppercase, underscore or end of name. | `warn` |
| `overridable-shape` | A private method or exported function first violates the structure of an overridable module. | `warn` |
| `overridable-dependency` | An overridable module gains an outside dependency at a new site. | `warn` |
| `external-internal-api` | A new call to a base configuration internal module lacks an exception. | `warn` |
| `export-outside-api` | An own common module or manager with standard regions gains an export outside interface regions. | `info` |
| `api-break` | An incompatible signature has head callers or public status, or a public qualified name moves. Public removals and withdrawn exports qualify without head callers. Remaining calls trigger `removed-call`. | `warn` |
| `hook-replace` | A new `&Вместо` fully replaces a standard method without forwarding. | `warn` |
| `hook-modifying` | A modifying interceptor appears or changes kind or target outside `hook-replace`. | `info` |
| `sdp` | A new site introduces a dependency from a more stable module to a less stable one beyond the configured gap. | `info` |
| `export-usage` | An export joins an interface with distinct caller groups, or a donor with such groups splits. | `info` |
| `god-module` | A module meets all four overload conditions for the first time or grows by a tenth of the line limit, gains exports or adds a dependency while overloaded. | `warn` |
| `server-api` | A new exported server name appears or the server call flag is enabled. | `info` |
| `server-calls` | An added or changed client method exceeds the server site limit or calls the server inside a loop. | `info` |
| `complexity-growth` | A changed method already exceeded the complexity threshold in the base and grows more complex. | `info` |
| `hotspot` | BSL code changes in a hotspot. | `info` |
| `pain-zone` | BSL code changes in a pain zone outside a hotspot, regardless of the hotspot rule level. | `info` |
| `change-coupling` | One member of a strong pair changes alone. Mere call target rewrites neither trigger a hint nor count as missing changes. | `off` |
| `subsystem-cycle` | A new mutual dependency or cycle forms between components. | `warn` |
| `architecture` | A new or existing site first violates an architecture constraint. | `warn` |
| `subsystem-cohesion` | An unrelated object joins a cohesive component, large groups split, a new component mixes groups or a component with a large module share grows. The finding lists consumers, interface shares and an action. | `warn` |
| `subsystem-suggestion` | A confirmed group forms or gains an object. Broad groups can split by the next word. Generic single words and existing component names suppress suggestions. | `info` |
| `no-subsystem` | A new own object with a module lacks a component in a project with own subsystems, subject to container policy. The hint explains its basis or reports no clear candidate. | `warn` |

From `api-visibility` onward, the rules in this table report findings only in MR comparisons.
Whole-project analysis still provides metrics and summaries. A rename or move can preserve
method identity even when the public name changes. See `exports_changed` in JSON.

## Core defaults

```toml
# Built-in defaults for core settings
# Keep the empty topic list at the TOML root.
topics = []

[projects]
test_masks = ["yaxunit", "*tests*", "*тест*"]
exclude = []

[thresholds]
ce = 6
module_lines = 1000
topics = 1
cohesion_yellow = 2
cohesion_red = 4
sdp_gap = 0.1
god_lines = 1000
god_exports = 20
god_cohesion = 5
god_ce = 4
server_calls = 3
complexity = 20

[thresholds.test]
ce = 9
module_lines = 0
# Omit topics to inherit thresholds.topics (1).

[rules]
removed-call = "block"
new-cycle = "warn"
ce = "warn"
module-size = "warn"
unused-export = "info"
topics = "warn"
export-changed = "info"
dynamic-call = "info"
unparsed-file = "warn"
source-discrepancy = "warn"
api-visibility = "warn"
overridable-call = "warn"
overridable-shape = "warn"
overridable-dependency = "warn"
external-internal-api = "warn"
export-outside-api = "info"
api-break = "warn"
hook-replace = "warn"
hook-modifying = "info"
sdp = "info"
export-usage = "info"
god-module = "warn"
server-api = "info"
server-calls = "info"
complexity-growth = "info"
hotspot = "info"
pain-zone = "info"
change-coupling = "off"
subsystem-cycle = "warn"
architecture = "warn"
subsystem-cohesion = "warn"
subsystem-suggestion = "info"
no-subsystem = "warn"

[public_api]
methods = []

[dynamic]
module_accessors = [
  "ОбщегоНазначения.ОбщийМодуль",
  "ОбщегоНазначенияКлиент.ОбщийМодуль",
  "ОбщегоНазначенияКлиентСервер.ОбщийМодуль",
  "CommonUse.CommonModule",
  "Common.CommonModule",
  "CommonClient.CommonModule",
]

[by_name]
functions = [
  { function = "ОбщегоНазначения.ВыполнитьМетодКонфигурации", argument = 0 },
  { function = "ДлительныеОперации.ВыполнитьВФоне", argument = 0 },
  { function = "ДлительныеОперации.ВыполнитьФункцию", argument = 1 },
  { function = "ДлительныеОперации.ВыполнитьПроцедуру", argument = 1 },
  { function = "ФоновыеЗадания.Выполнить", argument = 0 },
]
properties = ["Процедура", "Procedure", "ИмяМетода"]
any_literal = false

[external]
modules = []

[lsp]
jvm_args = []
# Timeouts in seconds, with room for slow startups and requests.
startup_timeout_s = 600
request_timeout_s = 120
max_passes = 5
pipeline = 32
```

### Projects and thresholds

The analyzer searches depths 0 through 3 for `src/Configuration/Configuration.mdo`.
`projects.test_masks` matches the final EDT directory name even at the repository root.
`projects.exclude` matches paths. Patterns ignore case and support `*` for any sequence and
`?` for one character. Cyrillic `ё` and `е` remain distinct.

`thresholds.test` overrides only Outgoing coupling (`ce`), physical lines (`module_lines`)
and reliable topic count (`topics`). Omitting the first two preserves test defaults 9 and 0.
Omitting test topics inherits the production setting. JSON calls this section `thresholds_test`.
Zero disables each of these three checks individually. Interface area topics require growth
relative to the base as well as exceeding the threshold.

- `cohesion_yellow` and `cohesion_red` control colors only. Zero disables that boundary.
- Lines must exceed `god_lines`. Export count, Cohesion and Outgoing coupling must reach `god_exports`, `god_cohesion` and `god_ce` respectively. Cohesion growth alone never triggers a finding.
- `sdp_gap` is the minimum Instability gap that a new dependency must exceed.
- Direct server sites must exceed `server_calls` unless a site occurs in a loop.
- Base cyclomatic complexity must exceed `complexity` before further growth qualifies.

Use a decimal point for fractions. To disable a rule generally, set its level to `off`.

### Call resolution and public interfaces

`public_api.methods` accepts `Module.Method` patterns. Matching methods skip unused export
checks and retain compatibility checks even without callers in the repository.
`dynamic.module_accessors` identifies functions that retrieve modules dynamically.
`by_name.functions` identifies calls whose specified argument names a method. The index
`argument` is **zero-based**. `by_name.properties` lists handler properties. With
`any_literal = false`, an arbitrary string like `"Module.Method"` alone creates no edge
in the built-in parser. An exact literal reported by LSP can still become `ByName`
during merging. `external.modules` lists trusted external common module patterns.

This example overrides defaults. Replace the root `topics = []` and keep only one
`[public_api]` table. Each topic requires all three keys. Patterns match module and method
names separately. The first matching topic wins.

```toml
[[topics]]
name = "Processing"
modules = ["Сервис*"]
methods = ["Обработать*"]

[public_api]
methods = ["Сервис*.Публичный*"]
```

### Language server

`lsp.jvm_args` passes options to the JVM. `startup_timeout_s` and `request_timeout_s`
allow 600 and 120 seconds respectively by default. These are conservative limits.
`max_passes` caps full index stabilization passes. `pipeline` limits simultaneous requests
per server (1 sends them sequentially). The CLI option `--lsp-jobs` limits server processes.

## Interface boundaries, caller groups and history

```toml
# Built-in defaults for boundaries, caller groups and history
[boundaries]
internal_modules = ["*Служебный*", "*Internal*"]
allowed = []

[usage]
min_exports = 8
min_callers = 3
exclude = []

[history]
enabled = true
months = 12
max_files_per_commit = 50
max_objects_per_commit = 20
task_digits_min = 4
task_digits_max = 6
coupling_min_shared = 5
coupling_min_degree = 0.5
coupling_same_family = false
wide_commit_objects = 5
hotspot_min_commits = 40
hotspot_min_lines = 1000
pain_min_callers = 10
pain_min_commits = 10
```

- `boundaries.internal_modules` matches internal modules in the base configuration. `allowed` exempts module or qualified method patterns.
- `usage.min_exports` and `usage.min_callers` set minimum export and production caller counts for interface growth hints. `exclude` matches module names.
- `history.enabled` controls Git history. `months` sets the window in calendar months. Commits exceeding `max_files_per_commit` BSL files or `max_objects_per_commit` production objects are skipped.
- `task_digits_min` and `task_digits_max` bound task number length. Set both to 5 for exactly five digits.
- `coupling_min_shared` and `coupling_min_degree` set minimum shared commits and co-change strength. Enable `coupling_same_family` to include same-family hints.
- `wide_commit_objects` sets the minimum object count for a wide commit. Hotspots require `hotspot_min_commits` changes and `hotspot_min_lines` lines. Pain zones require `pain_min_callers` callers and `pain_min_commits` changes. All minima are inclusive.

## Components and placement

```toml
# Built-in defaults for components and placement
[components]
shared_data_max_users = 5
min_objects = 4
min_group = 2
cohesive_share = 0.6
dump_share = 0.4
interface_only = []
suggest_min_objects = 5
suggest_min_shared_callers = 2
suggest_min_sites = 5
suggest_min_share = 0.3
suggest_covered_share = 0.8
ignore_suggestions = []
generic_stems = [
  "Настройки", "Настройка", "Обработка", "Обновление", "Выгрузка", "Загрузка",
  "Обмен", "Работа", "Получение", "Создание", "Заполнение", "Проверка",
  "Общий", "Общие", "Общего", "Сервис", "Утилиты", "Интеграция",
]
hint_min_sites = 3
exempt = []
container_is_placement = false
```

- `shared_data_max_users` caps the number of users for a shared data object to count as a connection. `min_objects` sets the minimum component size checked and `min_group` the minimum size of a large group.
- `cohesive_share` sets the minimum fraction in a cohesive core. `dump_share` sets the share of own production modules beyond which a subsystem is too broad. `interface_only` excludes matching UI subsystem paths from mixing checks.
- `suggest_min_objects` applies both to candidate groups and to each part of a split group. `suggest_min_shared_callers` sets the minimum shared caller count. Call-based suggestions require at least `suggest_min_sites` internal sites and a share of at least `suggest_min_share`.
- `suggest_covered_share` suppresses a suggestion when one component already contains at least this fraction of the group. `ignore_suggestions` accepts exact case-insensitive NFC names. Use `Заплаты` to exclude that name. A pattern like `Запрос*` has no wildcard effect here.
- `generic_stems` filters single-word suggestions and excludes generic words as evidence for name-based placement. Matching ignores case. Multiword names pass. An empty list disables this filter.
- `hint_min_sites` sets the minimum site count for call-based placement hints. `exempt` matches exempt objects. Set `container_is_placement = true` to permit container-only placement.

The map shows group consumers and the basis for placement hints (group membership, name or
mutual calls). Without a clear candidate, choose by purpose. To keep only two generic words
and suppress one suggestion, edit the keys in your existing `[components]` table.

```toml
[components]
generic_stems = ["Сервис", "Обмен"]
ignore_suggestions = ["Заплаты"]
```

## Architecture constraints

Both revisions use head `[components]` settings. Changing thresholds or patterns alone creates
no new finding. The analyzer also applies head architecture constraints to both revisions and
skips the base architecture section. It validates group membership against the head, so a
group can include a module added in the MR. By default there are no constraints.

This example uses all four kinds. Substitute module names and subsystem paths from your project.

```toml
[[architecture.groups]]
name = "UI"
modules = ["*Клиент"]

[[architecture.groups]]
name = "Logic"
subsystems = ["Расширение/ОбработкаЗаказов"]

[[architecture.groups]]
name = "Data"
modules = ["Заплаты*"]

[[architecture.layers]]
name = "Application layers"
order = ["UI", "Logic", "Data"]

[[architecture.forbidden]]
name = "Data cannot call UI"
from = "Data"
to = "UI"

[[architecture.independent]]
name = "Independent UI and data"
groups = ["UI", "Data"]

[[architecture.only_through]]
name = "Data access"
group = "Data"
modules = ["ЗаплатыПубличныйИнтерфейс"]
```

Each group combines matching modules with members of listed subsystems and their descendants.
Use slash-separated paths from the top-level subsystem without the project name. Copy paths
from the HTML map or EDT subsystem tree. Every group and constraint needs a unique name.
Empty groups, patterns or paths matching no modules, unknown groups and duplicate names
are configuration errors.

- `layers` permits calls within a layer or down the `order` list.
- `forbidden` blocks calls from `from` to `to`.
- `independent` blocks calls in both directions between distinct listed groups.
- `only_through` limits outside calls to listed modules. An empty list closes external access.

Constraints apply together. Independence here prevents a direct UI call to Data even though
the layer order allows it. Findings identify the constraint, groups and actual calling modules.

## Valid values

The loader reports the key and reason and exits with code 1 for an invalid value.
Ranges include both endpoints.

| Key | Accepted values |
|---|---|
| `thresholds.sdp_gap`, `history.coupling_min_degree` | Number from 0 to 1 |
| `history.task_digits_min` | Integer from 1 through `history.task_digits_max` |
| `history.months` | Integer from 0 through 119987 within calendar years 0001-9999 |
| `components.cohesive_share`, `components.dump_share`, `components.suggest_min_share`, `components.suggest_covered_share` | Number from 0 to 1 |
| `components.min_objects`, `components.min_group`, `components.suggest_min_objects` | Integer of at least 2 |
| `lsp.pipeline` | Integer of at least 1 |
| `rules.<id>` | `off`, `info`, `warn` or `block` |

All other numeric settings require nonnegative integers. Negative numbers and fractions
for those settings are type errors.
