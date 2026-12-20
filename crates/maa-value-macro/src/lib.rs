use proc_macro::TokenStream;
use syn::parse_macro_input;

mod codegen;
mod parsing;

use codegen::TargetType;
use parsing::{InsertMacroInput, ObjectMacroInput};

/// A convenient macro to create a `serde_json::Value` object.
///
/// Builds an empty object when called without arguments. Use [`template!`] for inputs and
/// conditional fields. A trailing `?` or `??` uses `maa_value::convert::TryIntoValue`
/// for fallible values such as paths or lists of paths.
///
/// # Syntax
///
/// ```ignore
/// object!(
///     "key" => value,           // insert(key, value)
///     "key" => value?,          // convert and insert or return the error
///     "key" => value??,         // convert and insert or panic
///     "key" =>? value,          // maybe_insert(key, value.map(Into::into))
///     "key" =>? value?,         // maybe_insert with conversion, propagates error
///     "key" =>? value??,        // maybe_insert with conversion, panics on error
/// )
/// ```
///
/// # Examples
///
/// ```
/// use maa_value::prelude::*;
///
/// let value = object!(
///     "bool" => true,
///     "int" => 1,
///     "float" => 1.0,
///     "string" => "string",
///     "array" => [1, 2],
///     "nested" => object!(
///         "key1" => "value1",
///         "key2" => "value2",
///     ),
/// );
/// ```
///
/// With optional values (uses `maybe_insert`, skips if `None`):
///
/// ```
/// use maa_value::prelude::*;
///
/// let optional_value: Option<i32> = Some(10);
/// let value = object!(
///     "required" => "always",
///     "optional" =>? optional_value,
/// );
/// ```
///
/// With fallible conversion (propagates error with `?`):
///
/// ```
/// use maa_value::{error::Result, prelude::*};
///
/// fn example(some_path: &std::path::Path) -> Result<Value> {
///     Ok(object!(
///         "path" => some_path?,
///     ))
/// }
/// ```
#[proc_macro]
pub fn object(input: TokenStream) -> TokenStream {
    parse_macro_input!(input as ObjectMacroInput)
        .generate(TargetType::Value)
        .into()
}

/// Creates a `MAAValueTemplate` with inputs and conditional fields.
///
/// Call `MAAValueTemplate::resolve()` to evaluate the template into a `serde_json::Value`.
/// Use [`template!`] for nested templates and [`object!`] to build JSON directly.
///
/// # Syntax
///
/// ```ignore
/// template!(
///     "key" => value,                              // insert(key, value)
///     "key" => value?,                             // convert and insert or return the error
///     "key" => value??,                            // convert and insert or panic
///     "key" =>? value,                             // maybe_insert(key, value.map(Into::into))
///     "key" =>? value?,                            // maybe_insert with conversion, propagates error
///     "key" =>? value??,                           // maybe_insert with conversion, panics on error
///     "key" if "cond" == expected => value,        // conditional (Optional variant)
///     "key" if "c1" == e1 && "c2" == e2 => value, // multiple conditions
/// )
/// ```
///
/// # Examples
///
/// ```
/// use maa_value::prelude::*;
///
/// let tmpl = template!(
///     "bool" => true,
///     "optional" if "bool" == true => 1,
///     "optional_no_satisfied" if "bool" == false => 1,
///     "optional_no_exist" if "no_exist" == true => 1,
///     "optional_chain" if "optional" == true => 1,
/// );
///
/// let resolved = tmpl.resolve().unwrap();
/// assert_eq!(resolved.get("optional").unwrap().as_i64(), Some(1));
/// assert!(resolved.get("optional_no_satisfied").is_none());
/// ```
///
/// With user inputs (uses default in batch mode):
///
/// ```
/// use maa_value::prelude::*;
///
/// let tmpl = template!(
///     "name" => Input::new(Some("default_name".to_string())),
///     "enabled" => BoolInput::new(Some(true)),
/// );
///
/// let resolved = tmpl.resolve().unwrap();
/// assert_eq!(resolved.get("name").unwrap().as_str(), Some("default_name"));
/// ```
///
/// With fallible conversion (propagates error with `?`):
///
/// ```
/// use maa_value::{error::Result, prelude::*};
///
/// fn example(path: &std::path::Path) -> Result<MAAValueTemplate> {
///     Ok(template!(
///         "path" => path?,
///         "debug" if "path" == "/debug" => true,
///     ))
/// }
/// ```
#[proc_macro]
pub fn template(input: TokenStream) -> TokenStream {
    parse_macro_input!(input as ObjectMacroInput)
        .generate(TargetType::MAAValueTemplate)
        .into()
}

/// Insert entries into an existing object.
///
/// Insert fields into a JSON object or a template using the same syntax as
/// [`object!`] or [`template!`]. Only templates support conditional fields.
///
/// # Syntax
///
/// ```ignore
/// insert!(object_expr,
///     "key" => value,                              // insert(key, value)
///     "key" => value?,                             // convert and insert or return the error
///     "key" => value??,                            // convert and insert or panic
///     "key" =>? value,                             // maybe_insert(key, value.map(Into::into))
///     "key" =>? value?,                            // maybe_insert with conversion, propagates error
///     "key" =>? value??,                           // maybe_insert with conversion, panics on error
///     "key" if "cond" == expected => value,        // conditional (Optional variant)
///     "key" if "c1" == e1 && "c2" == e2 => value, // multiple conditions
/// )
/// ```
///
/// # Examples
///
/// ```
/// use maa_value::prelude::*;
///
/// let mut obj = object!("existing" => "value");
/// insert!(obj,
///     "new_key" => "new_value",
///     "number" => 42
/// );
///
/// assert_eq!(obj.get("existing").unwrap().as_str(), Some("value"));
/// assert_eq!(obj.get("new_key").unwrap().as_str(), Some("new_value"));
/// assert_eq!(obj.get("number").unwrap().as_i64(), Some(42));
/// ```
///
/// With optional values:
///
/// ```
/// use maa_value::prelude::*;
///
/// let mut obj = object!("base" => "value");
/// let optional: Option<i32> = Some(10);
/// insert!(obj,
///     "optional" =>? optional
/// );
/// assert_eq!(obj.get("optional").unwrap().as_i64(), Some(10));
/// ```
#[proc_macro]
pub fn insert(input: TokenStream) -> TokenStream {
    parse_macro_input!(input as InsertMacroInput)
        .generate()
        .into()
}
