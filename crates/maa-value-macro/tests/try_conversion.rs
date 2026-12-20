//! Fallible conversions with `@try_into`.

use std::path::PathBuf;

use maa_value::{
    error::{Error, Result},
    prelude::*,
};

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

    assert!(matches!(
        build(Err(Error::NoDefaultInBatchMode), Ok(PathBuf::new())),
        Err(Error::NoDefaultInBatchMode)
    ));
    assert!(matches!(
        build(Ok(1), Err(Error::EmptyInput)),
        Err(Error::EmptyInput)
    ));
    Ok(())
}

#[test]
fn maybe_with_try() -> Result<()> {
    let some_path: Option<PathBuf> = Some(PathBuf::from("/test/path"));
    let none_path: Option<PathBuf> = None;

    let obj = object!(
        "present" =>? @try_into some_path,
        "absent" =>? @try_into none_path
    );

    assert_eq!(obj.get("present").unwrap().as_str(), Some("/test/path"));
    assert!(obj.get("absent").is_none());
    Ok(())
}

#[test]
fn try_insert_path_list() -> Result<()> {
    let paths = vec![PathBuf::from("alpha"), PathBuf::from("beta")];
    let value = object!("paths" => @try_into paths);
    assert_eq!(value["paths"], Value::from(["alpha", "beta"]));
    Ok(())
}
