# EDT mini projects

Each fixture is a small, independent repository with hand-written expectations.
The end-to-end comparison discovers directories containing `expected*.json` and
checks each expectation file. Adding a fixture requires no change to a global count.

## Layout

- `head/` is the repository root for analysis. Comparison fixtures also have a `base/` root.
- `expected.json` specifies selected parts of the report. Additional files such as
  `expected-block.json` are complete, independent cases for other modes.
- Paths start at the appropriate revision root and use `/` and Unicode NFC.
  Lines start at 1. An edge points to the start of its expression, including the receiver.
- `Рабочий` is a production project. The default test pattern matches `yaxunit`.
  The English dialect fixture sets `scriptVariant` to `English`.
- EDT metadata declares objects in `Configuration.mdo` and forms in their owner's
  `.mdo`. A form keeps `Form.form` beside `Module.bsl`. Adopted objects carry
  `Adopted` and extension metadata. UUIDs persist across revisions and renames.
- BSL files use UTF-8 without a BOM and LF endings. The `unparsed-file` fixture
  deliberately leaves a BSL string open.

## What the comparison checks

The case selects `analyze` or `diff`, the run mode and the exact exit code.
Expectations describe a projection of `architecture.json`. The full report has a separate
schema check. Omitted sections impose no check. Empty sections require empty results.

- Internal, external and unresolved sites must match as multisets. Extra duplicates
  fail. Internal edges include calls, references by name and metadata. Source and
  columns are checked when specified. Unparsed files match by file and line.
- Head and base metrics match the requested modules and fields, including complete
  nested values. Method declarations preserve source order and same-name branches.
  Component lists preserve order and the direction of module pairs.
- Cycles match sets of member keys. Unused exports match module, method and state.
  Findings match unique rule, severity and module triples. An empty findings list
  excludes informational findings too.
- Each specified diff list is checked in full. Method additions and changes preserve
  declaration multiplicity. Added and removed sites preserve edge multiplicity.
- Settings deviations match key, default and value regardless of order. Comment
  checks require literal text and matching cells in the same deviations table row.

JSON reproducibility and unexplained source discrepancies are checked separately.
