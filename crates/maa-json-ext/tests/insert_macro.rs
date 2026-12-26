//! insert! macro tests

use std::path::PathBuf;

use maa_json_ext::{Map, Value, insert, object};
use maa_str_ext::Result;

#[test]
fn insert_basic() {
    let mut obj = object!("existing" => "value");
    insert!(obj, "new_key" => "new_value");

    assert_eq!(obj.get("existing").unwrap().as_str(), Some("value"));
    assert_eq!(obj.get("new_key").unwrap().as_str(), Some("new_value"));
}

#[test]
fn insert_multiple() {
    let mut obj = object!("key1" => 1);
    insert!(obj,
        "key2" => 2,
        "key3" => "three",
        "key4" => true
    );

    assert_eq!(obj.get("key1").unwrap().as_i64(), Some(1));
    assert_eq!(obj.get("key2").unwrap().as_i64(), Some(2));
    assert_eq!(obj.get("key3").unwrap().as_str(), Some("three"));
    assert_eq!(obj.get("key4").unwrap().as_bool(), Some(true));
}

#[test]
fn insert_with_try() -> Result<()> {
    let mut obj = object!("base" => "value");
    let path = PathBuf::from("/test/path");
    insert!(obj, "path" => @try_into path);

    assert_eq!(obj.get("path").unwrap().as_str(), Some("/test/path"));
    Ok(())
}

#[test]
fn insert_into_map() {
    let mut map = Map::new();
    insert!(map, "a" => 1, "b" => @if_some None::<i32>, "c" => object!("d" => true));

    let expected = object!("a" => 1, "c" => object!("d" => true));
    assert_eq!(Value::Object(map), expected);
}

#[test]
fn insert_maybe() {
    let mut obj = object!("base" => "value");
    let some_value: Option<i32> = Some(42);
    let none_value: Option<i32> = None;

    insert!(obj,
        "some" => @if_some some_value,
        "none" => @if_some none_value
    );

    assert_eq!(obj.get("some").unwrap().as_i64(), Some(42));
    assert!(obj.get("none").is_none());
}

#[test]
fn insert_overwrite() {
    let mut obj = object!("key" => "old");
    insert!(obj, "key" => "new");

    assert_eq!(obj.get("key").unwrap().as_str(), Some("new"));
}

#[test]
fn insert_mixed_operations() -> Result<()> {
    let mut obj = object!("base" => "value");
    let path = PathBuf::from("/path");
    let optional: Option<i32> = Some(10);

    insert!(obj,
        "regular" => "test",
        "try" => @try_into path,
        "maybe" => @if_some optional,
        "base" => @if_some None::<String>,
    );

    assert_eq!(obj.get("regular").unwrap().as_str(), Some("test"));
    assert_eq!(obj.get("try").unwrap().as_str(), Some("/path"));
    assert_eq!(obj.get("maybe").unwrap().as_i64(), Some(10));
    assert_eq!(obj["base"], "value");
    Ok(())
}

#[test]
fn evaluate_destination_and_fields_once_in_order() {
    let mut values = [object!()];
    let mut index = 0;
    let mut fields = [Some(1), None, Some(3)].into_iter().flatten();
    insert!(values[{ index += 1; index - 1 }],
        "first" => @if_some fields.next(),
        "second" => @if_some fields.next(),
        "zero" => @if_some Some(0),
        "disabled" => @if_some Some(false),
        "base" => @if_some None::<i32>,
    );
    assert_eq!(index, 1);
    assert_eq!(
        values[0].to_string(),
        r#"{"first":1,"second":3,"zero":0,"disabled":false}"#
    );
}
