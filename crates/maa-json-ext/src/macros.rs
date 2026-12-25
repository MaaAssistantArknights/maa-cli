/// Builds an ordered JSON object. See [`crate::insert!`] for the field syntax.
///
/// ```
/// use maa_json_ext::object;
///
/// let value = object!(
///     "items" => [1, 2],
///     "nested" => object!("enabled" => false),
///     "missing" => @if_some None::<i32>,
/// );
/// assert_eq!(value.to_string(), r#"{"items":[1,2],"nested":{"enabled":false}}"#);
/// ```
#[macro_export]
macro_rules! object {
    () => { $crate::Value::Object(::core::default::Default::default()) };
    ($($fields:tt)+) => {{
        let mut object = $crate::object!();
        $crate::insert!(object, $($fields)+);
        object
    }};
}

/// Inserts fields in order, evaluating the destination once.
///
/// Plain values use [`Into`]. `@if_some` skips `None`, preserving any existing field.
/// `@try_into` propagates [`TryIntoValue`](crate::TryIntoValue) errors with `?`.
/// Earlier writes remain in place if an expression or conversion fails.
///
/// # Panics
///
/// Panics if a field is inserted into a non-object.
///
/// ```
/// use std::path::Path;
/// use maa_json_ext::{insert, object};
///
/// let mut value = object!("count" => 3);
/// insert!(value,
///     "count" => @if_some None::<i32>,
///     "file" => @try_into Path::new("daily.json"),
/// );
/// assert_eq!(value["count"], 3);
/// assert_eq!(value["file"], "daily.json");
/// # Ok::<(), maa_str_ext::Error>(())
/// ```
///
/// A field accepts at most one modifier.
///
/// ```compile_fail
/// use maa_json_ext::{insert, object};
/// let mut value = object!();
/// insert!(value, "file" => @if_some @try_into Some(std::path::Path::new("daily.json")));
/// # Ok::<(), maa_str_ext::Error>(())
/// ```
#[macro_export]
macro_rules! insert {
    ($object:expr, $($key:literal => $(@$mode:ident)? $value:expr),* $(,)?) => {{
        let object: &mut $crate::Value = &mut ($object);
        $(
            $crate::insert!(@field object, $key, $(@$mode)? $value);
        )*
    }};
    (@field $object:ident, $key:literal, @if_some $value:expr) => {
        if let ::core::option::Option::Some(value) = $value {
            $crate::insert!(@field $object, $key, value);
        }
    };
    (@field $object:ident, $key:literal, @try_into $value:expr) => {
        $crate::MapOps::insert($object, $key, $crate::TryIntoValue::try_into_value($value)?);
    };
    (@field $object:ident, $key:literal, $value:expr) => {
        $crate::MapOps::insert($object, $key, ::core::convert::Into::into($value));
    };
}
