#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Construction, conversion and merging of ordered JSON objects, based on [`serde_json::Value`].

mod convert;
mod macros;
mod map;

pub use convert::{TryAs, TryIntoValue};
pub use map::MapOps;
pub use serde_json::{Map, Value};

/// The result of an attempt to convert or extract a value.
///
/// Unlike a [`Result`], it returns the original value if the conversion is not possible, which is
/// not an error.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Outcome<V, O> {
    /// The operation succeeded, producing a value of type `V`.
    Value(V),
    /// The operation couldn't proceed; the original value of type `O` is returned.
    Original(O),
}
