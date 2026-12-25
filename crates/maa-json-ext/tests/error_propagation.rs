#![cfg(unix)]

use std::{ffi::OsString, os::unix::ffi::OsStringExt, path::PathBuf};

use maa_json_ext::{Value, insert, object};
use maa_str_ext::Result;

fn invalid_path() -> PathBuf {
    PathBuf::from(OsString::from_vec(vec![0xFF]))
}

#[test]
fn conversion_stops_at_the_first_error() {
    fn update(value: &mut Value) -> Result<()> {
        insert!(*value,
            "before" => @try_into PathBuf::from("first"),
            "invalid" => @try_into invalid_path(),
            "after" => "unreachable",
        );
        Ok(())
    }

    let mut value = object!("existing" => 1);
    assert!(update(&mut value).is_err());
    assert_eq!(value, serde_json::json!({"existing": 1, "before": "first"}));
}

#[test]
fn nested_path_list_propagates_invalid_utf8() {
    fn build() -> Result<Value> {
        let paths = vec![PathBuf::from("valid"), invalid_path()];
        Ok(object!("nested" => object!("paths" => @try_into paths)))
    }
    assert!(build().is_err());
}
