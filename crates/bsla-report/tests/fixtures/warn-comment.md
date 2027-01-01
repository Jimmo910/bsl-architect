<!-- bsl-architect:report -->
🔴 **Fix required: removed method still called (5 call sites)**

Warning mode allows merging.

This MR removes or renames `ПадьЛуг_ЗаплатыСборкаРезультат.ДобавитьКлючевоеСловоНеобходимые`, but these calls remain:

- 🔴 `ОбработкаВСправочникахСервер`, line 94
- 🔴 `ОбработкаВСправочникахСервер`, line 388
- 🔴 `ПадьЛуг_Завалы`, line 660
- 🔴 tests `ОМ_ПадьЛуг_ЗаплатыСборкаРезультат`, lines 75 and 106

**What to do:** restore the method or fix these calls.

🟡 **Worth checking (non-blocking)**

- 🟡 `ПадьЛуг_Завалы` now depends on one more module (`ПадьЛуг_ЗаплатыПакеты`, line 345). Outgoing coupling 8 → 9.
- 🟡 New exported method `ПадьЛуг_ЗаплатыСборкаРезультат.ДобавитьКлючевоеСловоНеобходимыеПробное` (line 16) has no calls. Export may be unnecessary.

🟢 **Passed checks**

- 🟢 No new dependency cycles.
- 🟢 No new or removed modules.
- 🟢 All files parsed. No unexplained discrepancies between sources.

<details><summary>Coupling and Cohesion of affected modules</summary>

| Module | In MR | Lines | Outgoing coupling | Incoming coupling (modules / sites) | Instability | Cohesion (parts) |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `ПадьЛуг_Завалы` | changed | 688 (+2) | 🔴 9 ↑ worse (was 8) | 1 / 2 | 0.90 (was 0.89) | 3 = |
| `ПадьЛуг_ЗаплатыСборкаРезультат` | changed | 123 | 🟢 0 = | 3 / 6 (was 4 / 8) | 0.00 | 3 = |
| `ОбработкаВСправочникахСервер` | affected | 🔴 1019 = | 🟢 0 ↓ better (was 1) | 0 / 0 | — (was 1.00) | 1 = |
| `ПадьЛуг_ЗаплатыПакеты` | affected | 197 | 🟢 0 = | 15 / 36 (was 14 / 35) | 0.00 | 5 = |

Key: 🔴 poor, 🟡 worth checking, 🟢 good. Compared with the target branch, ↑ means worse, ↓ better and = unchanged. Only modules with module variables get a Cohesion rating. For stateless modules the value is for reference.

- **Outgoing coupling** counts the other modules this module calls. More dependencies make it more fragile.
- **Incoming coupling** counts modules that call this module and their call sites. Higher counts mean changes may affect more code.
- **Instability** ranges from 0 to 1. At 0, other modules rely on this one and it has no dependencies. Change it carefully. At 1, it depends on others and has no callers, so changes are easier.
- **Cohesion** counts independent parts based on calls between methods. One part means a unified module. Check modules with 2–3 parts and consider splitting those with 4 or more. This metric alone never produces a finding.
- **Affected** means the MR changed the metrics of a module without editing it.

</details>

<details><summary>Details</summary>

Call detection discrepancies between the built-in parser and BSL Language Server: 3, all explained.
Analyzer 0.2.0, BSL Language Server 1.1.0-rc.10, comparison 1a2b3c4d → 5e6f7a8b.
[Architecture map (HTML)](https://example.test/artifacts/architecture.html) · [Data (JSON)](https://example.test/artifacts/architecture.json) · [Metrics guide](https://example.test/artifacts/architecture.html#guide)

</details>
