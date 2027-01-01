<!-- bsl-architect:report -->
🟢 **No findings**

🟢 **Passed checks**

- 🟢 No calls to removed methods or modules.
- 🟢 No new dependency cycles.
- 🟢 No new or removed modules.
- 🟢 All files parsed. No unexplained discrepancies between sources.

<details><summary>For information: 1</summary>

- Module `Заплаты`, line 4: new dynamic call - Eval.

</details>

<details><summary>Coupling and Cohesion of affected modules</summary>

| Module | In MR | Lines | Outgoing coupling | Incoming coupling (modules / sites) | Instability | Cohesion (parts) |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `Заплаты` | changed | 5 | 🟢 0 = | 0 / 0 | — | 🟢 1 = |

Key: 🔴 poor, 🟡 worth checking, 🟢 good. Compared with the target branch, ↑ means worse, ↓ better and = unchanged. Only modules with module variables get a Cohesion rating. For stateless modules the value is for reference.

- **Outgoing coupling** counts the other modules this module calls. More dependencies make it more fragile.
- **Incoming coupling** counts modules that call this module and their call sites. Higher counts mean changes may affect more code.
- **Instability** ranges from 0 to 1. At 0, other modules rely on this one and it has no dependencies. Change it carefully. At 1, it depends on others and has no callers, so changes are easier.
- **Cohesion** counts independent parts based on calls between methods. One part means a unified module. Check modules with 2–3 parts and consider splitting those with 4 or more. This metric alone never produces a finding.
- **Affected** means the MR changed the metrics of a module without editing it.

</details>

<details><summary>Details</summary>

Unresolved by static analysis: 1 new dynamic call.
Analyzer 0.2.0, BSL Language Server 1.1.0-rc.10, comparison 01234567 → fedcba98.
[Architecture map (HTML)](https://example.test/artifacts/architecture.html) · [Data (JSON)](https://example.test/artifacts/architecture.json) · [Metrics guide](https://example.test/artifacts/architecture.html#guide)

</details>
