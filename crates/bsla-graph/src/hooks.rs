//! Interceptor statistics from parsed annotations and method bodies.
use bsla_core::*;

/// Count each declaration, including conditional branches, without changing the call graph.
pub fn stats(snapshot: &Snapshot) -> HookStats {
    let mut result = HookStats::default();
    for module in &snapshot.modules {
        for method in &module.methods {
            let Some(state) = HookState::of(method) else {
                continue;
            };
            match state.kind {
                HookKind::Before => result.before += 1,
                HookKind::After => result.after += 1,
                HookKind::ChangeAndValidate => result.change_and_validate += 1,
                HookKind::Around => {
                    result.around += 1;
                    if !state.proceeds {
                        result.around_without_proceed.push(HookChange {
                            module: module.key.clone(),
                            method: method.name.clone(),
                            line: method.name_line,
                            base: None,
                            head: state,
                        });
                    }
                }
            }
        }
    }
    result.around_without_proceed.sort();
    result
}
