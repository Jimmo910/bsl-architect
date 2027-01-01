//! Extension interceptor state and page listing.
use super::context::Context;
use bsla_core::label::LabelContext;
use bsla_core::{HookState, Method, ModuleKey};
use serde_json::{Value, json};

/// Method interceptor state or `None` for ordinary methods.
pub(super) fn hook_model(labels: &LabelContext, key: &ModuleKey, method: &Method) -> Option<Value> {
    let hook = HookState::of(method)?;
    let target = hook.target.as_deref().map(|target| {
        let original = method
            .annotations
            .iter()
            .filter_map(|a| a.argument.as_deref())
            .find(|a| bsla_core::name::fold(a) == target)
            .unwrap_or(target);
        labels.method(key, original)
    });
    Some(json!({"kind":hook.kind,"target":target,"proceeds":hook.proceeds}))
}

/// List interceptors in all head modules.
pub(super) fn section(context: &Context) -> Vec<Value> {
    let labels = &context.labels;
    context
        .report
        .head
        .modules
        .iter()
        .flat_map(|m| {
            m.methods.iter().filter_map(|method| {
                hook_model(labels, &m.key, method).map(|hook| {
                    json!({"module":m.key,"label":labels.method(&m.key,&method.name),"file":m.path,"line":method.name_line,"hook":hook})
                })
            })
        })
        .collect()
}
