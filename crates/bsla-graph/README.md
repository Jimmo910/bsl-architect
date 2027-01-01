# bsla-graph

This crate merges analysis sources and computes graph metrics using only `bsla-core`
data. It reads no files and launches no processes.

- `merge(own, lsp, projects, revision, collisions)` matches targets and token ranges,
  preserves the built-in parser's edge form, explains known differences and normalizes
  the snapshot. LSP references inside matching literals become `ByName`.
- `metrics(snapshot, settings, hints)` computes production and test dependencies separately,
  along with LCOM4, topics, export usage, cycles and SDP violations. The rules crate applies thresholds.
- `query(snapshot, masks, direction, depth)` traverses `Call` and `ByName` edges breadth first.
  Roots appear in `nodes` at depth 0. A depth limit of 0 returns no sites.
  Patterns match the full `Module.name`, including dotted manager names. The final dot
  can also separate module and method patterns. A root without a method selects the
  whole module including initialization. A reached node without a method represents
  initialization alone. `Both` combines independent caller and callee traversals from
  the roots and keeps the minimum depths. External targets appear only in sites.
- `neighbors(snapshot, modules)` returns immediate neighbors in the production graph.
  Selected modules that neighbor one another also appear in the result.

`CallerUsage`, `CalleeUsage`, Ce and Ca describe direct intermodule `Call` edges.
Internal calls contribute to LCOM4 and export usage states. LCOM4 also includes
references by name between methods in the same module. `ce_by_name` counts distinct
`ByName` targets outside the calling module. External module names ignore case.
Ce for test modules includes targets in both production and test projects.

LCOM4 covers all methods. Exports determine topic counts, with settings taking
precedence over splits, interface areas and finally LCOM4. The LCOM4 topic name
comes first alphabetically under `name::fold`, with preference given to exports.
When sources assign the same name, `Topic` keeps separate groups for each name and
source pair. `topic_count` counts distinct names. SDP compares exact Instability
fractions before rounding. The report retains four decimal places.

A `SymbolLspOnly` site points to the start of the file because the symbol index
contains names without positions. For `this-object` the method name starts after
the call expression begins, unlike an unqualified internal call. Duplicate LSP sites
produce no extra edges. Positions inside a single literal with the same target merge
by token range. The expression start and `method_col..method_end_col` cover the entire
quoted literal regardless of the position LSP returned.

Files outside `own.modules` produce no edges. Known `own.unparsed` files retain an
`unparsed-file` explanation. Other files outside the model are ignored. All edge and
symbol discrepancies in an unparsed file get this explanation even for partial modules.

An LSP-only `Unrecognized` call retains its original `Location` range regardless of name
length. `LiteralSite.text` excludes surrounding quotes and decodes doubled quotes.
For a reference by name, the folded text must match a local method name or
`<short target module name>.<method>`. A mismatch leaves a `Call/Unrecognized` edge
and an unexplained `LspOnly` discrepancy.

`query` builds incoming and outgoing indexes and a declaration map once. Each direction
visits an edge at most twice, once for a whole-module root and once for a method or
initialization body. This avoids scanning all edges at every node. Deterministic
`BTreeMap` and `BTreeSet` operations add a logarithmic factor. Topic hints are grouped
once by exact module key. Method names use `name::fold`.

## Known differences

`known_differences_markdown()` builds this table from `KNOWN_DIFFERENCES`.
The crate tests compare the table with this README.

| ID | Description |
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

Run the crate tests with `cargo test -p bsla-graph --locked`.
