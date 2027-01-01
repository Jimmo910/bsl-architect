//! Public interface compatibility classes.
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub enum Compatibility {
    Compatible,
    Incompatible,
    BodyOnly,
    #[default]
    NotApplicable,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SignatureChange {
    ParamAdded {
        name: String,
        index: usize,
        optional: bool,
    },
    ParamRemoved {
        name: String,
        index: usize,
    },
    ParamRenamed {
        from: String,
        to: String,
        index: usize,
    },
    ParamsReordered,
    DefaultAdded {
        name: String,
    },
    DefaultRemoved {
        name: String,
    },
    DefaultChanged {
        name: String,
    },
    ByValueChanged {
        name: String,
    },
    KindChanged,
    AsyncChanged,
}
