#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Construct and merge ordered JSON objects using [`serde_json::Value`].

mod array;
mod convert;
mod macros;
mod map;

pub use array::ArrayOps;
pub use convert::{TryAs, TryIntoValue};
pub use map::MapOps;
pub use serde_json::Value;

/// Represents the result of attempting to convert or extract a value.
///
/// This enum is similar to [`Result`] but used when the operation isn't truly an error case—
/// instead, it represents whether a conversion succeeded or whether the original value should
/// be preserved. This is commonly used in methods that attempt to extract inner values from
/// wrapper types.
///
/// # Variants
///
/// - [`Value(V)`](Outcome::Value): The operation succeeded and produced a value of type `V`.
/// - [`Original(O)`](Outcome::Original): The operation couldn't proceed (e.g., wrong variant), so
///   the original value of type `O` is returned unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Outcome<V, O> {
    /// The operation succeeded, producing a value of type `V`.
    Value(V),
    /// The operation couldn't proceed; the original value of type `O` is returned.
    Original(O),
}
