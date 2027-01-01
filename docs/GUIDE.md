# Understanding the metrics

The MR comment shows how a change affects dependencies in your 1C code. Open "Architecture map (HTML)" in "Details" to explore all modules, call sites and findings. "Data (JSON)" contains the full machine-readable report. These links appear when the pipeline supplies the artifact URL. If GitLab shows HTML source or prompts for a download, save `architecture.html` and open it in a browser. The file works offline. The comment shortens long lists, but the artifacts retain every entry.

## Where to start

Read the verdict and warnings first. Inspect the call sites and assess the risk. On the map, look for "What to do" on the finding card when advice is available. Match the rule ID in parentheses at the end of the card title to a heading in this guide, for example `ce` or `removed-call`. The MR comment omits IDs. JSON stores them in each finding's `rule` field. The "Metrics guide" link opens this guide in the offline map. For example, the card "high Outgoing coupling (ce)" corresponds to the section ending in `(ce)`.

### Quick glossary

- MR means merge request. The base is the target branch revision used for comparison. The head is the working tree under analysis.
- An extension owns its own objects and adopts others from the base configuration. Production projects contain application code. Test projects contain tests.
- A leaf subsystem has no children. An extension's own production leaf subsystem is a component. If the extension owns a subsystem with children, that subsystem counts as a container.
- A family groups common modules with the same name after removing context suffixes, such as `ОбменКлиент`, `ОбменСервер` and `ОбменПереопределяемый`. Other modules form a family with their owner object's manager, object, forms and commands.
- An interface area groups methods by purpose. It is a first-level region such as `Печать` inside `ПрограммныйИнтерфейс` or `СлужебныйПрограммныйИнтерфейс`.
- A cohesion group connects methods through internal calls, references by name to methods in the same module or shared module variables. No such connections cross groups.
- A topic groups exports by purpose. The module card labels the source "settings", "split", "interface areas" or "Cohesion components". Settings, a module split and interface areas provide reliable topics for `topics`. Cohesion groups supply a fallback for information only. For example, a project scan might count three groups in `Заплаты`, while an MR splitting it in two would report two topics. The summary counts modules with assigned topics only when a reliable source is available.
- A donor module is one the MR splits into parts. See `diff.modules_split` in JSON. The comment groups increases in Outgoing coupling caused solely by the same split.
- A change in Git history is a non-merge commit touching a production BSL file within both `history.max_files_per_commit` and `history.max_objects_per_commit`. A plain `git log` can count more commits.
- Each BSL file is one module. A common module has one file. An object can have separate manager, object, form and command modules. Three calling files with six call sites on the map correspond to `3 / 6` in the comment.
- Feature envy suggests moving a method closer to its data when most calls go to one other module. It produces no MR finding.
- Depth is the longest chain of intermodule calls downstream in the production graph. Isolated modules have depth 0. The summary gives the median, p90 and maximum. At least 90 percent of modules have depth at or below p90. See the additional metrics section for details.

The MR comment describes changes from the base. Whole-project analysis works differently.

- `analyze` describes a single revision. A project summary replaces the changes table.
- Interface boundaries, compatibility, interceptors, dependency stability, caller groups, overload, server entry points and calls, history and subsystems appear in the summary and map without MR findings. Complexity growth appears only on the map and in JSON. Interface area growth requires a base.
- Size, outgoing dependencies, cycles and export usage checks cover the whole project.
- Each family of metrics in the summary gets up to ten entries across its lists. Headers and counts of remaining entries are extra.
- Each nonempty list gets one entry per round, up to five per list. The map has the full lists.

The last section explains how the analyzer matches renames.

### Module names

Findings, summaries and the MR table use the same labels. A common module appears by name, for example `Заплаты`. Other labels include the object kind and part, such as `Document.ЗаказКлиента/Manager`, `Catalog.Товары/Object` or `DataProcessor.Обмен/Form.Форма`. A project prefix appears when there are multiple production projects or another project has a module with the same name and part in either revision. JSON retains the technical keys.

### Grouping findings by cause

If several callers gain dependencies solely because one donor split, the comment combines findings of the same severity. The item names the donor, counts parts and callers, and lists up to five callers by decreasing growth, then by name. It counts the rest and contributes once to the verdict. A single finding stays separate, as do callers with other new dependencies. JSON keeps one finding per module with a shared `cause`. The map shows that cause. Check whether each caller really needs all the parts it now uses.

## Verdict and labels

- 🔴 "Merge blocked" means a blocking finding in `block` mode. Fix the listed sites.
- 🔴 "Fix required" flags the same severity in `warn` mode. The analyzer allows the merge.
- 🟡 "Safe to merge. Findings to check" means you should review warnings before merging.
- 🟢 "No findings" means no warnings or blockers. Informational findings can still appear under "For information".

Color reflects a threshold. Arrows compare values with the target branch. Read `↑ worse`, `↓ better` and `=` as deterioration, improvement and no change. An improved value can still exceed its threshold.

The comment heading counts items. Findings with a common cause and warnings about new objects without a subsystem that share the same placement and suggestion each form groups. The map and JSON count individual findings, so their totals can be higher. The comparison map explains this under "Findings by severity", above "Passed checks".

Only checks that ran can report success. An unparsed file in either revision suppresses all success statements. A green verdict still leaves behavior to be tested.

## Coupling and Cohesion of affected modules

Rows group modules in this order - added, renamed, changed, removed and affected. Each group sorts by name. Added and removed modules show the value from the relevant revision without an arrow.

**Affected** means another module changed the metrics of an untouched file. Removing a caller, for example, reduces incoming calls to its unchanged target.

### Outgoing coupling

Count the distinct other modules this module calls. Each dependency exposes it to changes elsewhere. Repeated calls to the same module count once. The full report tracks external base configuration modules separately.

With the default threshold of 6, values through 3 are green, 4 through 6 yellow and above 6 red. Tests default to 9. Zero disables both colors and the check. Examples include `9 ↑ worse (was 8)` and `0 ↓ better (was 1)`.

### Incoming coupling

Read `3 / 6 (was 4 / 8)` as three modules calling at six sites, down from four at eight. More callers increase the impact of an interface change. A useful shared module can legitimately have many callers, so there is no color or better/worse rating. The full report counts test callers separately.

### Instability

Divide outgoing dependencies by the sum of incoming and outgoing dependencies. Near 0, other modules rely on this one and it has few dependencies of its own. Change its interface carefully. Near 1, it depends on others and has few callers, so changes are usually easier. There is no universal target.

Values use two decimal places, for example `0.90 (was 0.89)`. With no dependencies in either direction there is no value. Transitions appear as `— (was 1.00)` or `0.50 (was —)`.

### Cohesion

Cohesion counts independent groups of methods connected by internal calls, local references by name or shared module variables. One group indicates a cohesive module. Review two or three groups. Four or more can indicate several responsibilities. A module without methods shows `—`.

Only modules with module variables get colors. By default 1 is green, 2 and 3 yellow and 4 or more red. Adjust `thresholds.cohesion_yellow` and `thresholds.cohesion_red`. Stateless libraries often contain independent functions, so the report keeps the arrow without color, for example `5 ↑ worse (was 3)`.

**Cohesion alone never triggers a finding or changes the verdict.** Only `god-module` uses it, alongside size, export count and Outgoing coupling. All four conditions must hold. The finding reports all four values.

### Lines and topics

Size counts physical lines including comments. The default threshold is 1000, with the check disabled for tests. Below the threshold the report shows a delta, for example `688 (+2)`. If either revision exceeded the threshold, it shows direction, as in `999 ↓ better (was 1002)`. A head above the threshold stays red even without growth, as in `🔴 1019 =`.

Topics group exports by purpose using settings, MR splits, interface areas or, as a fallback, cohesion groups. The comment reports topic growth as a separate finding and omits the topics column. See the full report for details.

## Call to a removed method or module (removed-call)

The MR removed or renamed a method or module but callers still use its old name. A separate message identifies methods that lost `Экспорт`. Even unqualified calls to a global common module can fail at runtime. Restore the module, method or export, or update all listed calls. The report groups test sites by test module and lists production sites separately. This rule blocks by default.

## New dependency cycle (new-cycle)

Every module in a cycle can reach every other through calls. Changing one requires considering all the others and makes reuse harder. Remove a reverse dependency, extract shared logic or pass a handler.

The default warning appears only if no single base cycle contained all members of the head cycle. Shrinking or splitting a cycle by removing calls is fine. Adding a member triggers the rule. Matching accounts for renames. If an existing cycle grew, start with the new internal calls and line numbers listed alongside the old and new sizes and new members.

## Increase in Outgoing coupling (ce)

The warning lists new dependencies and their first new sites. A new module triggers the warning if it exceeds the threshold. For an existing production module, look for a rise above half the threshold (yellow or red) with a new line calling a previously unused module. Moving target methods alone or growth in a test module does not trigger this warning. A donor split can produce a grouped item.

Check whether each dependency is necessary, whether an existing interface would work or whether to extract a responsibility. For example, splitting `Заплаты` into query libraries can leave a caller using both. Inspect the sites and each library's purpose. High Cohesion counts in stateless libraries carry little weight on their own.

## Large module (module-size)

A new module exceeds the line threshold or a large module has grown. Existing modules trigger a warning when they first cross the threshold or stay above it and grow by at least a tenth of the threshold (100 lines at 1000). Small edits to an already large module and unchanged files do not trigger it. Extract independent responsibilities to make the code easier to read and change.

## New export with no callers (unused-export)

A new export has no callers or only test callers. Remove `Экспорт` for an internal method or list intentional external interfaces in `public_api.methods`. Extra exports add maintenance work.

This finding defaults to information because the analyzer can miss calls through variables such as `Менеджер.Метод(`, strings such as `"Обработки.Х.Метод"` or `Команда.Обработчик = "..."`, and required Standard Subsystems Library handlers. To make it a warning, use the following setting.

```toml
[rules]
unused-export = "warn"
```

Extension interceptors and metadata handlers are tracked separately. They need no artificial direct calls.

## Increase in topic count (topics)

The module now covers more tasks. Consider separating methods by purpose. The rule warns by default and ignores fallback cohesion groups. Define topics in settings as follows.

```toml
[[topics]]
name = "Printing"
modules = ["Печать*"]
methods = ["Напечатать*", "СформироватьМакет*"]
```

If interface areas increased, check the new methods. Combine areas split by mistake or extract a distinct responsibility. Keep the structure meaningful even if the warning remains.

### Topics from interface areas

An export inherits the first-level area inside `ПрограммныйИнтерфейс` or `СлужебныйПрограммныйИнтерфейс` (also `Public` and `Internal`). Deeper nesting has no effect. Area names ignore case. Exports outside areas contribute no area topic. Priority per method runs from settings to split, interface areas and finally cohesion groups.

For area topics, only `diff` warns. An existing module must exceed both its base count and `thresholds.topics` (default 1). New modules and whole-project scans receive no such finding.

## Changed export (export-changed)

Read "signature changed (compatible)" or "signature changed (incompatible)" alongside the old and new signatures. Other labels include "only the body changed", "moved" for a nonpublic method, "removed" and "no longer exported". A new public method appears as "public interface expanded". Compatible signature and body changes appear when callers remain. The data also records nonpublic moves and removals with previous callers.

Look for incompatible signatures and broken public interfaces under `api-break`. Remaining calls to deleted or closed methods trigger `removed-call`. JSON retains the duplicate export information that the comment hides. Counts for both revisions include tests and identify test sites separately. The comment lists up to ten sites together. The map shows the rest and JSON preserves all calls, even several on one line. Run caller tests after body changes too.

## New dynamic call (dynamic-call)

The target depends on a runtime string, a module lookup, `Вычислить` or `Выполнить`. Static analysis cannot verify it. Check the name, add a test or use a direct call. Only new MR sites get this informational finding.

## Unparsed file (unparsed-file)

A read or structural error leaves partial results. Fix the problem at the reported file and line and rerun. The MR warns only about newly unparsed files. Earlier failures remain visible in whole-project analysis and on the map. Any unparsed file suppresses the list of successful checks.

## Unexplained source discrepancy (source-discrepancy)

The built-in parser and BSL Language Server disagree about methods or calls. Inspect the line and confirm version `1.1.0-rc.10` under "Details". If the code is correct, send the maintainer a report and a minimal example. The warning may indicate a source limitation or a code issue. Known differences contribute only to the count in "Details".

## Settings and full report

Place `bsl-architect.toml` at the extension root. Of the twelve keys in `thresholds`, this section covers `ce`, `module_lines`, `topics`, `cohesion_yellow` and `cohesion_red`. See the individual rules for `sdp_gap`, `god_lines`, `god_exports`, `god_cohesion`, `god_ce`, `server_calls` and `complexity`. Tests have separate `ce`, `module_lines` and `topics` in `thresholds.test`.

Zero disables each of the first three checks or the corresponding Cohesion color boundary. With both colors disabled the number and arrow remain. To disable other rules use `off`. Each entry in `rules` accepts `off`, `info`, `warn` or `block`. Unknown keys and invalid values such as fractions above 1 cause exit code 1. See `docs/SETTINGS.md` for ranges. "Details" lists deviations from defaults. A shortened comment shows the first three and the total. The map and JSON retain all deviations.

For example, set `ce = 8` in `[thresholds]`, `new-cycle = "block"` in `[rules]` or `methods = ["Сервис.Получить*"]` in `[public_api]`.

The case-insensitive `components.generic_stems` list filters single-word subsystem suggestions. Multiword names pass this filter. In `[components]`, `generic_stems = ["Настройки", "Сервис"]` replaces the entire default list and `generic_stems = []` disables the filter. See the subsystem sections below for placement hints.

## Call to another module's internal method (api-visibility)

An export in `СлужебныеПроцедурыИФункции` exposes implementation details that may change without notice. A new direct call from outside the family warns unless both objects share a leaf component. A shared container or missing subsystem provides no exemption. Test calls appear separately. Calls to `СлужебныйПрограммныйИнтерфейс` are allowed. Move shared methods to the public interface or remove the call. The MR groups new calls by target method. JSON includes every site and any family or component exemption.

A site is new if it has no base match. Matching first pairs calls from corresponding methods to the same target across renames and moves, then pairs remaining sites within a module. Split parts belong to their donor for matching. Each match consumes one call. A second call to the same target remains new. Line shifts, method renames, moves and helper extraction preserve matches. Unrelated modules cannot cancel each other's calls.

Existing sites that first violate a boundary get a separate warning. A method may move to a different family or an internal region, a module may change names or an object may gain or lose subsystem membership. The comparison treats new subsystems as present in the base too. Creating, renaming or reparenting a subsystem alone does not flag old calls. Moving or renaming a method preserves prior violations.

## Unexpected call to an overridable module (overridable-call)

An extension's own common module ending in `Переопределяемый` or `Overridable` is an extension point for its library. A new direct call from outside that library bypasses its public interface and triggers the warning "another library calls an overridable module". Call the library and let it invoke the extension point. The check includes test callers and excludes adopted targets.

For common modules, remove context suffixes such as `Клиент`, `Сервер` and `Переопределяемый` to get the stem. For managers, forms and other object modules, use the object name. Strip each project's `namePrefix` only if something remains. A caller belongs to the library if it shares the family or its stem starts with the overridable stem at a word boundary. Matching ignores case, but the next character in the caller must be uppercase, an underscore or the end of the name. For example, `ПечатьЯрлыков` belongs to `Печать`, while `Заказы` falls outside `Заказ`. Adopted callers qualify too.

A form of `Обмен` can call `ОбменКлиентПереопределяемый` within the library. A call from `Заплаты` crosses the boundary. A move or rename that changes library membership or overridable status can turn an existing site into a violation. That earns a separate warning here because the dependency already existed. Prior violations stay old.

## Structure of an overridable module (overridable-shape)

Only exported procedures belong in an own overridable module. Adding a private method or an exported function, moving one in from an ordinary module or changing a valid procedure into either triggers a warning. Renaming an ordinary module to make it overridable subjects existing methods to the same check.

A matched declaration that already violated this rule stays exempt from new warnings through renames, moves between overridable modules or changes from a private function to a private procedure. Move calculations and helpers to the main library. Leave an exported procedure for implementers to fill in.

## Dependency of an overridable module (overridable-dependency)

This warning covers the reverse direction. An own overridable module gains a dependency outside its library (see `overridable-call`) with at least one new site. Pass the required results from the main library. Moving an existing call from the main library or adding a site to an existing dependency does not qualify.

A call between overridable modules gets only the outgoing warning for a new dependency. For an existing dependency the incoming check applies to new sites. Disabling the outgoing rule leaves the incoming check active if enabled.

## Internal interface of the base configuration (external-internal-api)

New calls to external modules matching `boundaries.internal_modules` warn once per target module. This includes tests and recognized references by name, such as background jobs. Defaults are `*Служебный*` and `*Internal*`. Matching ignores case. `*` matches a sequence and `?` one character. Base configuration updates can change these interfaces without notice. Use a public interface or agree on an exception.

List allowed module or qualified method patterns in `boundaries.allowed`. A pattern without a dot matches only modules. For example, `*Клиент` cannot allow `ПолучитьКлиент` in any arbitrary internal module. With a dot, both parts must match. Lists replace defaults. Empty `internal_modules` disables detection. The report retains allowed sites, exemption reasons and settings deviations. The rule skips the extension's own internal modules.

The report omits the success statement when detection is disabled or a new site has an exemption. Old exemptions do not suppress it. Both revisions use head patterns, so changing patterns alone leaves old calls out of the MR. Inspect them in whole-project analysis.

## Export outside interface regions (export-outside-api)

An informational finding marks a newly exported method outside an interface region in an own production common module or manager with at least one standard region. This includes existing methods gaining `Экспорт`, even outside all regions. Move the method to `ПрограммныйИнтерфейс` or `СлужебныйПрограммныйИнтерфейс`, or remove `Экспорт`.

The check skips interceptors, metadata handlers, forms, commands, adopted modules and modules without standard regions. It complements BSL Language Server diagnostics by comparing revisions and recognizing metadata references. In whole-project mode all six boundary rules provide data and summaries only. Counts of exports outside interface regions also appear per module.

## Breaking interface change (api-break)

Removing a public method, withdrawing its export, moving it under a new qualified name or changing its signature incompatibly can break callers. Public methods qualify through the base `ПрограммныйИнтерфейс` region or `[public_api].methods`. Even methods without local callers may serve client extensions.

Each module gets one item grouped by change type with up to three names per list and a count of the rest. Old and new signatures appear as space permits. The map holds the remainder. Site counts cover both revisions and identify tests when present. Remaining call locations appear once together. See JSON for all methods and sites.

1C passes arguments by position. Renaming a parameter in place, adding or changing a default or appending an optional parameter is compatible. Removing a parameter, adding a required one, inserting an optional one in the middle, reordering parameters, removing a default or changing `Знач`, method kind or `Асинх` breaks compatibility. Matching retained names detects reordering even when other parameters change.

Moving a nonpublic method is informational. Renaming a common module with the same UUID changes public qualified names. One finding gives both names and the method count. Consolidating identical declarations across preprocessor branches preserves the interface. Test-only callers still count for incompatible signatures. Keep a wrapper or coordinate changes with callers. The default is `warn`. Disabling the rule produces no substitute finding.

## Full replacement of standard behavior (hook-replace)

A new `&Вместо` without a real `ПродолжитьВызов()` or `ProceedWithCall()` replaces the standard method entirely. Comments and strings do not count. The warning also covers wrappers that stop forwarding, replacements that change target and other interceptors converted to a replacement without forwarding.

Check whether replacement is necessary and compatible with configuration updates. The report preserves target spelling from the annotation and ignores case-only changes. All four levels are available.

## Modifying interceptor (hook-modifying)

A new forwarding `&Вместо` or `&ИзменениеИКонтроль` produces an informational reminder to check the interceptor after configuration updates. Changing kind or target qualifies. Unchanged interceptors, `&Перед` and `&После` produce no finding. Only `hook-replace` covers full replacement. The two rules work independently and accept all four levels.

Whole-project analysis issues no findings for either interceptor rule or `api-break`. The summary counts interceptors by kind and lists some replacements without forwarding. See `head_metrics.hooks.around_without_proceed` for all of them.

## Stability of new dependencies (sdp)

A new dependency with a new site points from a more stable module to a less stable one when source Instability plus `thresholds.sdp_gap` (0.1) is less than target Instability. Comparison uses unrounded values and skips missing values. Existing dependencies receive no finding. Check the direction and consider extracting a shared interface. A complete comparison with no new violations reports success. Project data and the summary cover all stability violations regardless of the gap. The default level is informational.

## Distinct groups of interface callers (export-usage)

A new method or a method gaining `Экспорт` can trigger this informational hint. Moves do not count. The module needs at least `usage.min_exports` exports (8), `usage.min_callers` production callers (3) and two disconnected groups. A common production caller connects exports into one group. Test callers and exports without production calls form no groups.

The hint gives method counts, short method and caller lists and each group's share of exports based on the union of methods used. It shows the first groups in full and counts the remainder. The map lists all groups. JSON retains individual caller shares, groups and usage. Inspect disjoint caller groups for separate interface needs and extract independent methods where useful.

For a split donor with multiple groups, confirmed moves map groups to parts independently of topic labels or growth thresholds. Methods left behind retain the donor label. Check that each group uses the intended part. Use `usage.exclude` to omit modules such as constant registries. Low usage alone produces no finding. The default level leaves the verdict and exit code unchanged.

## Overloaded module (god-module)

All four conditions must hold under `thresholds`. Lines exceed `god_lines` (1000), exports reach `god_exports` (20), Cohesion reaches `god_cohesion` (5) and Outgoing coupling reaches `god_ce` (4). The warning shows values and changes. **Only this rule uses Cohesion.**

Both production and test modules have an overload flag. Warnings and success statements cover production only. In `diff`, a module qualifies when it first meets all four conditions. An already overloaded module must grow by at least a tenth of the line threshold (100 lines), gain exports or add a dependency on a new line.

Minor edits, unchanged or shrinking modules, coupling growth solely from splits or moves, and Cohesion growth alone do not qualify. Removing a connecting method can increase the group count while shrinking the module. Split parts inherit overload without a warning. Other new modules show absolute values. Use caller groups to identify separate responsibilities. Whole-project analysis lists overloaded production modules and counts test modules separately. A complete clean comparison reports success.

## Server entry points (server-api)

This informational rule tracks new exported names in production common modules with the server call flag in metadata. It covers existing methods gaining `Экспорт` and moves from unflagged modules. Enabling the flag gives one finding with the export count. Moving between flagged modules or renaming a module or matched method preserves the entry point.

Same-name declarations across branches count once. The finding points to the first exported declaration. Exporting another branch adds no entry point. Declaration locations identify renames. The module name has no bearing on eligibility. Unflagged server modules and private methods receive no finding.

Clients can reach any such entry point. Validate permissions and inputs before acting, especially in privileged modules, which bypass ordinary permission checks and carry a separate label. Whole-project analysis summarizes distinct entry points by module without findings. The module total includes adopted production common modules with the flag and exports. The separate count of own flagged modules covers only the extension's own modules.

## Git history - hotspots (`hotspot`)

A hotspot is a production module with at least 40 changes and 1000 lines. Set `hotspot_min_commits`, `hotspot_min_lines` and `months` in `[history]`. The default window spans 12 calendar months back from the revision date. Comparisons use base history, excluding MR commits. The informational hint gives base changes, distinct tasks and size. Test the modified logic. A manager never inherits a form's change frequency.

All three history rules count BSL content changes including comments and initialization. LF, CRLF and CR are equivalent. Pure renames and metadata-only changes such as toggling a server flag in `.mdo` do not count.

If rewriting call targets makes base text identical to head, the module gets no history hints. This covers qualified calls to renamed common modules, renamed methods and moves between common modules. It preserves unchanged method spelling and whitespace around the dot, including line breaks. Managers and forms lack the same qualified address, so moves involving them do not qualify. For example, changing only `Заплаты.Найти` to `ЗаплатыПоиск.Найти` after a split still counts as presence in the MR for another module's co-change check.

## Git history - pain zones (`pain-zone`)

A module with at least 10 production callers and 10 changes in the window deserves a caller impact check. Adjust `pain_min_callers` and `pain_min_commits` in `[history]`. Call target rewrites alone do not count. A hotspot receives a single combined informational hint.

## Git history - co-changed modules (`change-coupling`)

This hint defaults to off. Set `change-coupling = "info"` under `[rules]` to enable it.

A strong pair shares at least 5 commits (`coupling_min_shared`) with a degree of at least 0.5 (`coupling_min_degree`). Divide twice the shared commit count by the sum of both change counts. When only one module changes, inspect the other for a related edit. Leave it alone if the relationship is incidental. A target-only rewrite counts as presence without triggering its own hint. A pure rename still allows a reminder under the new name. New modules belong to the MR file set. Frequencies and risks come from the base.

Up to three co-changed modules appear per module, ordered by shared changes, exact degree and module keys. Same-family pairs are hidden by default (`coupling_same_family = false`). JSON records direct calls separately. The summary highlights cross-family pairs without a direct edge.

By default, ordinary commits can touch up to 50 BSL files and 20 current production objects. Deleted files and excluded projects supply no production modules. Task counts use distinct numbers in subjects and merged branch names. `task_digits_min` and `task_digits_max` default to 4 and 6. Dates, versions and times such as `05.12.2026`, `8.3.24.1548` and `12:30` are excluded. Forms such as `12345-fix`, `feature/12345`, `#12345` and `[12345]` qualify.

Only modules with identified tasks enter the task ranking and its totals. An empty ranking gets one line. The summary gives the share of commits without numbers. `wide_commit_share` measures the fraction of a module's changes touching at least `wide_commit_objects` objects (5). It creates no MR finding.

Use a full clone in CI. Disable history with `--no-history` or `[history].enabled = false`. When disabled or unavailable, the project summary and MR "Details" explain why and omit history metrics and hints. Configure the window, `max_files_per_commit` and `max_objects_per_commit` as needed. The summary reports coverage and up to five entries per ranking, ten overall, with counts of omitted entries. The map has full rankings. Regenerate saved reports if the analyzer identifies a missing required schema field.

## Components and subsystems

An extension's own production subsystem without own children is a component. Parents are containers. Adopted subsystems place objects in the UI. Only own leaves form extension components. Metadata assigns all modules of an object the same memberships. All memberships count. Objects without components stay outside the component graph.

A shared component makes a call internal. Other direct production calls connect every source component to every target component. References by name, metadata and tests are excluded. Outgoing coupling counts distinct dependencies and Incoming coupling counts dependents. Instability divides outgoing by total dependencies and is not defined for isolated components.

Component co-changes use every eligible commit, even without strong module pairs. Shares within a component or family use only strong cross-object pairs and are not defined without them.

## New mutual dependency between subsystems (subsystem-cycle)

A mutual pair has calls in both directions. A cycle can span three or more components. Ancestors and descendants cannot form a mutual pair. The MR warns only about new pairs or new groups whose members can all reach each other. A two-component cycle and its mutual pair count once.

Matching uses UUID first, then a key with case-insensitive path comparison. Renames and reparenting preserve matches. If one base cycle contained all head members, shrinking or splitting it creates no finding. Sites appear once and only for new calls on new dependencies. A membership change can create a dependency without new sites. The message explains this case.

On the map, find the call that closed the cycle. For example, printing might start calling orders when orders already calls printing. Remove the reverse call or extract shared logic into a third component. Recheck the direction on the map.

### Component interface usage

A component's interface includes exports called from outside and exports in the public interface region. Each dependency shows methods used over total interface methods and modules used over total interface modules. Using 1/10 methods in 1/2 modules suggests a narrow need. These ratios have no effect on findings or exit codes. The `subsystem-cohesion` message includes method fractions beside each consumer.

Shared membership makes calls internal only for dependency detection. If an object in A calls one in both A and B, that method still counts toward usage of B by A when an A to B dependency exists.

## Architecture constraints (architecture)

Define uniquely named constraints on call direction. A group combines module name patterns with objects in named subsystems and their descendants. Patterns support `*` and `?`, ignore case and use Unicode NFC. Copy a path such as `Расширение/ОбработкаЗаказов` from the map or EDT subsystem tree. Start at the top-level subsystem and omit the EDT project name.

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

Each constraint applies independently. Layers allow calls within a layer and down the list. A prohibition blocks one direction. Independence blocks both directions between groups. An entry restriction limits outside callers to named modules and leaves internal calls alone. An empty `modules = []` closes the group. Remove outside calls or specify an interface module. In this example independence blocks direct UI calls to data even though the layer order permits them.

Empty groups, unmatched patterns or paths, unknown groups and duplicate names are settings errors (exit 1). Constraints appear among deviations. Both `architecture` and `subsystem-cycle` accept `off`, `info`, `warn` (default) and `block` under `[rules]`. Whole-project analysis shows existing violations and cycles in summaries and JSON without findings.

An MR reports new violating sites and separately identifies old sites that first violate a constraint because methods moved between groups or subsystem membership changed. Adding a call to an already violating pair reports just that site. A prior violation survives a move or rename without a new finding.

The comparison applies head constraints and module names to the base, treating new subsystems as already present. Introducing constraints or patterns, renaming modules or creating, renaming or reparenting subsystems alone leaves old sites unflagged. The analyzer skips base architecture entries before validation while retaining base parsing and project settings.

Follow layer direction, remove forbidden calls, separate independent groups or call an allowed interface module. The comment shows the first ten sites and counts the rest. Multiple calls on a line count separately. JSON retains all head violations in `contract_violations`.

## Disconnected parts of a subsystem (subsystem-cohesion)

The rule warns when an unrelated object joins a cohesive subsystem, a large group breaks apart, a new subsystem mixes unrelated groups or an object joins a subsystem that already holds a large share of modules. For example, review an independent printing object added to three related exchange objects. Connections include calls, references by name, shared family and rarely shared data objects. Joining isolated objects is an improvement. Inherited groups remain in the full report without MR warnings.

Each large group lists up to three subsystems calling its exports and counts the rest. Fractions show how much of the entire subsystem interface each consumer uses. The unit appears once per item or summary entry. Fractions disappear with truncated names, missing graph dependencies or an empty interface. If at least two large groups have consumers and all consumer sets are disjoint, consider separating the groups. Even one shared consumer prevents this advice.

JSON stores site counts in `group_users`. The map shows consumers per group and the summary includes consumers even for a single large group. The comment fits up to five groups and retains the added object's name. The finding itself suggests moving an independent group to a proposed subsystem, removing an unrelated object or dividing a container among its children. It has no separate "What to do" line.

Tune `min_objects`, `min_group`, `shared_data_max_users`, `cohesive_share` and `dump_share` in `[components]`. Use `interface_only` patterns to exclude UI subsystems.

## Suggested subsystem (subsystem-suggestion)

A new group or an addition to an existing group can suggest a subsystem. With `suggest_min_objects = 3` (default 5), `ЗаплатыПакеты`, `ЗаплатыОтбор` and `ЗаплатыТекст` with shared callers could suggest `Заплаты`. Names omit the extension prefix. They need support from internal calls or shared callers.

A shared caller is an own or adopted object outside the original candidate whose production modules call at least two final members. Tests never count. The core includes the largest connected parts with at least two objects, including ties, and members called by a shared caller. Its name is the longest common sequence of leading words. The group retains the core and other candidates starting with those words. Confirmation and `shared_callers` use callers outside the original candidate. Close mutual calls among objects without components can independently suggest a group. Each object gets at most one suggestion.

Two or more independently qualifying parts split a broad group recursively by the next word. One- or two-letter words join the following word, as in `НаПеремещение` in `ЗаказНаПеремещение`. Each part must meet the size and confirmation tests. For example, `Заказ` may yield `ЗаказКлиента` and `ЗаказПоставщику`. Leftover objects, including names without another word, remain eligible for call-based suggestions and placement hints. With fewer than two qualifying parts the group stays intact.

Tune `suggest_min_objects`, `suggest_min_shared_callers`, `suggest_min_sites`, `suggest_min_share`, `suggest_covered_share`, `ignore_suggestions` and `generic_stems`. A single generic word such as `Обмен` cannot suggest a subsystem. More specific names such as `ОбменССайтом` and `ОбменЭксель` can. The list replaces all defaults.

```toml
[components]
generic_stems = ["Настройки", "Обмен", "Сервис"]
# generic_stems = [] disables the generic word filter.
```

After filtering generic words, the analyzer checks for an own leaf component of the same name in the project, ignoring case and the extension prefix. A match gives unplaced objects a name-based hint to join that component. `ignore_suggestions` and `suggest_covered_share` suppress new proposals while keeping this hint. An independent proposal based on close calls takes precedence even if the name-based proposal was suppressed.

Placing the group in one leaf component suppresses the proposal. A shared container alone does not. The default informational level leaves the exit code unchanged.

## New object without a subsystem (no-subsystem)

The rule checks new own production objects with modules in projects that already have an own subsystem. Placement hints follow this priority.

- Membership in a suggested group (`basis = group`).
- A name group matching an existing component (`basis = name`, no site minimum).
- A clear call-based candidate with at least `hint_min_sites` sites across both directions and at least twice the runner-up's count. Ties yield no hint.

The last option also requires a shared word between object and subsystem names outside `generic_stems`, or mutual calls (`basis = mutual`). Names of objects inside the subsystem cannot confirm its name. Name evidence wins if both qualify. Mutual calls require at least `hint_min_sites` sites each way, at least one even at zero, and at least half the object's calls with other project objects. Incoming calls alone cannot establish mutual use.

When the evidence is insufficient, the map says "No clear candidate. Choose a subsystem based on the purpose of the object." The whole-project list groups objects without hints first, then lists each object with a hint. The comment combines warnings of the same severity, placement, container and hint into one item. JSON retains individual findings and all placement types. The map labels each hint "belongs to the suggested group", "by name" or "by mutual calls".

Container-only placement prompts a choice among children. Allow it with `container_is_placement = true` or set exception patterns in `exempt`. Adopted objects, test projects and existing unplaced objects receive no MR warning.

## Additional metrics - feature envy, shotgun surgery and depth

Feature envy suggests moving a method closer to its data. The method must call one other module at least five times. Calls to that target must account for at least 70 percent of direct outgoing calls and exceed twice the internal call count. The denominator includes calls to the base configuration. Same-family pairs and parts of one object are excluded. Inspect candidates in JSON, query details and the whole-project summary. They produce no MR findings.

Graph-based shotgun surgery counts distinct other modules calling the query root (method or module) directly or by name from production or tests. It estimates how widely interface changes can spread. The historical measure is the share of module commits touching at least `history.wide_commit_objects` objects. Missing history leaves the share unavailable.

Depth counts the longest downstream path in the production module graph. Collapse each cycle to one node represented by its smallest key. Break ties by the smallest next key. An isolated module has depth 0 and a four-module chain has depth 3. A method uses its module's depth. The chain describes dependencies. Runtime execution can follow a different path.

`depth_next` stores one step. Display builds the full chain on demand. The project summary ranks deep chains and shows all cycle members together to avoid implying a call from the representative. Long chains show the first three and last two nodes and count hidden nodes.

`--depth` limits traversal starting at 0 independently of global depth. For example, `bsl-architect query "ОбменКлиент.Отправить" --depth 0` still shows depth, chain, caller count, historical share and feature envy candidates. JSON stores these per root in `query.reference`.

## Server calls from a client method (server-calls)

The informational rule checks added or changed production methods marked `НаКлиенте` in an MR. It counts direct calls to local `НаСервере` and `НаСервереБезКонтекста` methods, own or adopted common modules with the server call flag and external common modules ending in `ВызовСервера` or `ServerCall`. English directives work too. Comments, client methods and indirect chains do not count. A form method without a directive defaults to server execution. Commands and common modules have no such default.

Declaration line and name distinguish same-name preprocessor branches. Local targets must be compatible with the caller's branch. Moving or renaming an unchanged method preserves old calls.

A finding requires more than `thresholds.server_calls` sites (default 3) or any site inside a loop. Line and column matter. A call after `КонецЦикла` on the same line falls outside. A `Пока` condition repeats. For `Для` and `Для Каждого`, repetition starts at `Цикл` because the header runs once. An inner loop header can still repeat inside an outer loop.

The finding gives total and in-loop sites. These are potential server round trips under standard 487. Actual traffic depends on runtime paths and iterations. Consider batching the data into one server operation. BSL Language Server checks specific form events. This rule compares all explicitly client-side methods against the base. Whole-project analysis ranks methods by call count without findings. The rule produces no success statements. Set `server-calls = "off"` under `[rules]` to disable it.

The report also ranks server-call modules by lines. `pass_through` counts exported names where every exported declaration has complexity 1, exactly one direct outgoing call and at most five body lines. Parser boundaries exclude the entire header and closing line. Branches with the same name count once. Private methods are excluded. The denominator is the number of exported names. A high share suggests a thin server entry layer. The ratio creates no finding.

## Increased complexity of a changed method (complexity-growth)

Cyclomatic complexity grows with branches, loops, logical operations and other decisions. More paths require more testing. Simplify conditions or extract independent operations while keeping behavior tests.

This informational finding shows both values when a production method already exceeded `thresholds.complexity` (20) in the base and grew again in the head. New, unchanged or simplified methods and base values at or below the threshold are exempt. Only positionally matched declarations qualify. Renaming a module or moving an unchanged method does not increase complexity.

BSL Language Server can report higher values for grouped conditions. The analyzer counts each `И` or `ИЛИ` once. The server adds a count per enclosing grouping parenthesis pair. Call parentheses and `?(` do not add counts. Both revisions use the same analyzer calculation. It excludes `#Удаление` and includes `#Вставка`. The server omits complexity for `&ИзменениеИКонтроль`.

BSL Language Server and SonarQube provide absolute and cognitive complexity diagnostics. This rule only compares a declaration with the base. Whole-project analysis produces neither findings nor success statements for it. Set `complexity = 20` under `[thresholds]` or disable with `complexity-growth = "off"` under `[rules]`.

## Rename matching and export names

Renamed and moved methods retain their identity. External callers rely on names, so JSON tracks export names separately in `exports_changed`. Losing the last exported declaration removes the name or withdraws export status if a private declaration remains. The first exported declaration adds a name. If the base already exported the new name with the same signature, renaming `РассчитатьСумму` to `РассчитатьСуммы` only removes the old name.

Local matching uses similar names, similar bodies of sufficient length or shared callers. Identical short bodies alone are insufficient. A deletion and a similar addition can look like a rename. If a new-method finding seems missing, check `diff.methods_renamed` in JSON. Compare `method` with `base_method`.
