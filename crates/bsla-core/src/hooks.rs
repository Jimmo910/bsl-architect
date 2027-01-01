//! Extension interceptor state and statistics.
use crate::{Method, ModuleKey, name};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum HookKind {
    Before,
    After,
    Around,
    ChangeAndValidate,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct HookState {
    pub kind: HookKind,
    #[serde(deserialize_with = "crate::required::value")]
    pub target: Option<String>,
    pub proceeds: bool,
}
impl HookState {
    /// Compare targets while preserving the original spelling.
    pub fn same_target(&self, other: &Self) -> bool {
        self.target.as_deref().map(name::fold) == other.target.as_deref().map(name::fold)
    }
    /// Read either dialect and compare the target as a 1C name.
    pub fn of(method: &Method) -> Option<Self> {
        method.annotations.iter().find_map(|annotation| {
            let kind = match name::fold(&annotation.name).as_str() {
                "перед" | "before" => HookKind::Before,
                "после" | "after" => HookKind::After,
                "вместо" | "around" => HookKind::Around,
                "изменениеиконтроль" | "changeandvalidate" => HookKind::ChangeAndValidate,
                _ => return None,
            };
            Some(Self {
                kind,
                target: annotation.argument.clone(),
                proceeds: method.calls_proceed,
            })
        })
    }
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct HookChange {
    pub module: ModuleKey,
    pub method: String,
    pub line: u32,
    #[serde(deserialize_with = "crate::required::value")]
    pub base: Option<HookState>,
    pub head: HookState,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct HookStats {
    pub before: u32,
    pub after: u32,
    pub around: u32,
    pub change_and_validate: u32,
    pub around_without_proceed: Vec<HookChange>,
}
