
Key: 🔴 poor, 🟡 worth checking, 🟢 good. Compared with the target branch, ↑ means worse, ↓ better and = unchanged. Only modules with module variables get a Cohesion rating. For stateless modules the value is for reference.

- **Outgoing coupling** counts the other modules this module calls. More dependencies make it more fragile.
- **Incoming coupling** counts modules that call this module and their call sites. Higher counts mean changes may affect more code.
- **Instability** ranges from 0 to 1. At 0, other modules rely on this one and it has no dependencies. Change it carefully. At 1, it depends on others and has no callers, so changes are easier.
- **Cohesion** counts independent parts based on calls between methods. One part means a unified module. Check modules with 2–3 parts and consider splitting those with 4 or more. This metric alone never produces a finding.
- **Affected** means the MR changed the metrics of a module without editing it.
