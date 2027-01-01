//! Deserialize required fields including those allowing explicit null.
use serde::{Deserialize, Deserializer, de::Error};

pub(crate) fn value<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer)
}

pub(crate) fn line<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    let line = u32::deserialize(deserializer)?;
    if line == 0 {
        return Err(D::Error::custom("declaration line/base_line must be at least 1"));
    }
    Ok(line)
}

pub(crate) fn optional_line<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<u32>, D::Error> {
    let line = Option::<u32>::deserialize(deserializer)?;
    if line == Some(0) {
        return Err(D::Error::custom(
            "declaration head_line/base_line must be at least 1 or null",
        ));
    }
    Ok(line)
}
