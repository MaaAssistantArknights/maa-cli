//! Fallible conversions with `@try_into`.

use std::path::PathBuf;

use maa_json_ext::{Value, object};
use maa_str_ext::Result;

#[test]
fn try_insert_success() -> Result<()> {
    let path = PathBuf::from("/valid/utf8/path");

    let obj = object!("path" => @try_into path);

    assert_eq!(obj.get("path").unwrap().as_str(), Some("/valid/utf8/path"));
    Ok(())
}

#[test]
fn try_insert_multiple() -> Result<()> {
    let path1 = PathBuf::from("/path/one");
    let path2 = PathBuf::from("/path/two");

    let obj = object!(
        "path1" => @try_into path1,
        "regular" => "value",
        "path2" => @try_into path2
    );

    assert_eq!(obj.get("path1").unwrap().as_str(), Some("/path/one"));
    assert_eq!(obj.get("regular").unwrap().as_str(), Some("value"));
    assert_eq!(obj.get("path2").unwrap().as_str(), Some("/path/two"));
    Ok(())
}

#[test]
fn question_mark_propagates_expression_errors() -> Result<()> {
    fn build(count: Result<i32>, path: Result<PathBuf>) -> Result<Value> {
        Ok(object!(
            "count" => count?,
            "path" => @try_into path?,
        ))
    }

    let value = build(Ok(2), Ok(PathBuf::from("daily.json")))?;
    assert_eq!(value["count"], 2);
    assert_eq!(value["path"], "daily.json");

    // A lone 0xff byte is invalid UTF-8.
    let invalid = || maa_str_ext::ToUtf8String::to_utf8_string(vec![0xff]).unwrap_err();
    assert!(build(Err(invalid()), Ok(PathBuf::new())).is_err());
    assert!(build(Ok(1), Err(invalid())).is_err());
    Ok(())
}

#[test]
fn try_insert_path_list() -> Result<()> {
    let paths = vec![PathBuf::from("alpha"), PathBuf::from("beta")];
    let value = object!("paths" => @try_into paths);
    assert_eq!(value["paths"], Value::from(["alpha", "beta"]));
    Ok(())
}

#[test]
fn os_strings_use_their_utf8_contents() -> Result<()> {
    let name = std::ffi::OsString::from("明日方舟");
    let obj = object!("borrowed" => @try_into name.as_os_str(), "owned" => @try_into name);
    assert_eq!(
        obj,
        serde_json::json!({"borrowed": "明日方舟", "owned": "明日方舟"})
    );
    Ok(())
}
