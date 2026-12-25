use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
};

use maa_str_ext::ToUtf8String;

use crate::Value;

/// Extraction of a typed scalar from a value, without coercing strings or rounding integers.
pub trait TryAs<'a, V> {
    fn try_as(&'a self) -> Option<V>;
}

impl TryAs<'_, bool> for Value {
    fn try_as(&self) -> Option<bool> {
        self.as_bool()
    }
}

impl TryAs<'_, i32> for Value {
    fn try_as(&self) -> Option<i32> {
        self.as_i64()?.try_into().ok()
    }
}

impl TryAs<'_, f32> for Value {
    fn try_as(&self) -> Option<f32> {
        if !self.is_f64() {
            return None;
        }
        let float = self.as_f64()? as f32;
        float.is_finite().then_some(float)
    }
}

impl<'a> TryAs<'a, &'a str> for Value {
    fn try_as(&'a self) -> Option<&'a str> {
        self.as_str()
    }
}

/// Conversion to JSON of types whose values cannot always be represented.
///
/// Path and OS string conversions reject invalid UTF-8. Lists propagate the first error.
pub trait TryIntoValue {
    type Error;

    fn try_into_value(self) -> Result<Value, Self::Error>;
}

macro_rules! impl_utf8_value {
    ($($ty:ty),+) => {
        $(
            impl TryIntoValue for $ty {
                type Error = maa_str_ext::Error;

                fn try_into_value(self) -> Result<Value, Self::Error> {
                    self.to_utf8_string().map(Value::String)
                }
            }
        )+
    };
}

impl_utf8_value!(&Path, PathBuf, &OsStr, OsString);

impl<T: TryIntoValue> TryIntoValue for Vec<T> {
    type Error = T::Error;

    fn try_into_value(self) -> Result<Value, Self::Error> {
        self.into_iter()
            .map(TryIntoValue::try_into_value)
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array)
    }
}
