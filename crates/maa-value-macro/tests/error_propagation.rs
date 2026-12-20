//! Error propagation from `@try_into` conversions.

use std::path::PathBuf;

use maa_value::{error::Result, prelude::*};

#[cfg(unix)]
pub fn invalid_utf8_path() -> PathBuf {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};
    PathBuf::from(OsString::from_vec(vec![0xFF, 0xFE, 0xFD]))
}

#[test]
#[cfg(unix)]
fn object_try_conversion_failure_early_return() {
    fn create_object() -> Result<Value> {
        let invalid_path = invalid_utf8_path();

        Ok(object!(
            "before" => "this should not be present",
            "invalid" => @try_into invalid_path,
            "after" => "this should not be present either"
        ))
    }

    let result = create_object();
    assert!(
        result.is_err(),
        "Expected error from invalid UTF-8 conversion"
    );
}

#[test]
#[cfg(unix)]
fn object_try_conversion_failure_multiple() {
    fn create_object() -> Result<Value> {
        let valid_path = PathBuf::from("/valid/path");
        let invalid_path = invalid_utf8_path();

        Ok(object!(
            "valid" => @try_into valid_path,
            "invalid" => @try_into invalid_path,
            "after" => "should not reach here"
        ))
    }

    let result = create_object();
    assert!(
        result.is_err(),
        "Expected error from second invalid conversion"
    );
}

#[test]
#[cfg(unix)]
fn object_maybe_try_conversion_failure_early_return() {
    fn create_object() -> Result<Value> {
        let some_invalid: Option<PathBuf> = Some(invalid_utf8_path());

        Ok(object!(
            "before" => "should not be present",
            "invalid" =>? @try_into some_invalid,
            "after" => "should not be present"
        ))
    }

    let result = create_object();
    assert!(
        result.is_err(),
        "Expected error from =>? with invalid UTF-8"
    );
}

#[test]
#[cfg(unix)]
fn object_conditional_try_conversion_failure() {
    fn create_object() -> Result<MAAValueTemplate> {
        let invalid_path = invalid_utf8_path();

        Ok(template!(
            "flag" => true,
            "before" => "should not be present",
            "conditional" if "flag" == true => @try_into invalid_path,
            "after" => "should not be present"
        ))
    }

    let result = create_object();
    assert!(
        result.is_err(),
        "Expected error from conditional with invalid conversion"
    );
}

#[test]
#[cfg(unix)]
fn object_conditional_maybe_try_conversion_failure() {
    fn create_object() -> Result<MAAValueTemplate> {
        let some_invalid: Option<PathBuf> = Some(invalid_utf8_path());

        Ok(template!(
            "flag" => true,
            "before" => "should not be present",
            "conditional" if "flag" == true =>? @try_into some_invalid,
            "after" => "should not be present"
        ))
    }

    let result = create_object();
    assert!(
        result.is_err(),
        "Expected error from conditional =>? with invalid conversion"
    );
}

#[test]
#[cfg(unix)]
fn insert_try_conversion_failure_early_return() {
    fn modify_object() -> Result<MAAValueTemplate> {
        let mut obj = template!("existing" => "value");
        let invalid_path = invalid_utf8_path();

        insert!(obj,
            "before" => "should not be inserted",
            "invalid" => @try_into invalid_path,
            "after" => "should not be inserted"
        );

        Ok(obj)
    }

    let result = modify_object();
    assert!(
        result.is_err(),
        "Expected error from insert! with invalid conversion"
    );
}

#[test]
#[cfg(unix)]
fn insert_maybe_try_conversion_failure() {
    fn modify_object() -> Result<MAAValueTemplate> {
        let mut obj = template!("existing" => "value");
        let some_invalid: Option<PathBuf> = Some(invalid_utf8_path());

        insert!(obj,
            "before" => "should not be inserted",
            "invalid" =>? @try_into some_invalid,
            "after" => "should not be inserted"
        );

        Ok(obj)
    }

    let result = modify_object();
    assert!(
        result.is_err(),
        "Expected error from insert! =>? with invalid conversion"
    );
}

#[test]
#[cfg(unix)]
fn insert_conditional_try_conversion_failure() {
    fn modify_object() -> Result<MAAValueTemplate> {
        let mut obj = template!(
            "flag" => true,
            "existing" => "value"
        );
        let invalid_path = invalid_utf8_path();

        insert!(obj,
            "before" => "should not be inserted",
            "conditional" if "flag" == true => @try_into invalid_path,
            "after" => "should not be inserted"
        );

        Ok(obj)
    }

    let result = modify_object();
    assert!(
        result.is_err(),
        "Expected error from insert! conditional with invalid conversion"
    );
}

#[test]
#[cfg(unix)]
fn mixed_success_and_failure() {
    fn create_object() -> Result<Value> {
        let valid1 = PathBuf::from("/valid/one");
        let valid2 = PathBuf::from("/valid/two");
        let invalid = invalid_utf8_path();

        Ok(object!(
            "first" => @try_into valid1,
            "second" => @try_into valid2,
            "third" => @try_into invalid,
            "fourth" => "should never reach"
        ))
    }

    let result = create_object();
    assert!(
        result.is_err(),
        "Expected error when third conversion fails"
    );
}

#[test]
#[cfg(unix)]
fn error_propagation_through_nested_objects() {
    fn create_object() -> Result<Value> {
        let invalid = invalid_utf8_path();

        Ok(object!(
            "outer" => object!(
                "inner" => object!(
                    "invalid" => @try_into invalid
                )
            )
        ))
    }

    let result = create_object();
    assert!(
        result.is_err(),
        "Expected error to propagate through nested objects"
    );
}

#[test]
fn conditional_optional_paths() -> Result<()> {
    let mut obj = template!(
        "flag" => true,
        "present" if "flag" == true =>? @try_into Some(PathBuf::from("first")),
        "absent" if "flag" == true =>? @try_into None::<PathBuf>,
    );
    insert!(obj,
        "inserted" if "flag" == true =>? @try_into Some(PathBuf::from("second")),
    );

    let resolved = obj.resolve()?;
    assert_eq!(resolved["present"], "first");
    assert!(resolved.get("absent").is_none());
    assert_eq!(resolved["inserted"], "second");
    Ok(())
}

#[cfg(unix)]
#[test]
fn insert_conditional_maybe_try_conversion_failure() {
    fn insert_path(obj: &mut MAAValueTemplate) -> Result<()> {
        insert!(*obj,
            "conditional" if "flag" == true =>? @try_into Some(invalid_utf8_path()),
        );
        Ok(())
    }

    let mut obj = template!("flag" => true);
    assert!(matches!(
        insert_path(&mut obj),
        Err(maa_value::error::Error::InvalidUtf8(_))
    ));
    assert!(obj.get("conditional").is_none());
}

#[cfg(unix)]
#[test]
fn invalid_path_in_list_is_an_error() {
    fn create_object() -> Result<Value> {
        let paths = vec![PathBuf::from("valid"), invalid_utf8_path()];
        Ok(object!("paths" => @try_into paths))
    }
    assert!(matches!(
        create_object(),
        Err(maa_value::error::Error::InvalidUtf8(_))
    ));
}
