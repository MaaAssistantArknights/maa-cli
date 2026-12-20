use crate::{
    primitive::{Float, Int, MAAPrimitive},
    value::{MAAValueTemplate, Value},
};

pub trait TryAs<'a, V> {
    fn try_as(&'a self) -> Option<V>;
}

pub trait AsPrimitive {
    /// Get the value if the value is primitive
    ///
    /// A primitive value can be a bool, int, float or string.
    /// It can not be an array, object or others.
    fn as_primitive(&self) -> Option<&MAAPrimitive>;

    fn as_bool(&self) -> Option<bool> {
        match self.as_primitive()? {
            MAAPrimitive::Bool(v) => Some(*v),
            _ => None,
        }
    }

    fn as_int(&self) -> Option<Int> {
        match self.as_primitive()? {
            MAAPrimitive::Int(v) => Some(*v),
            _ => None,
        }
    }

    fn as_float(&self) -> Option<Float> {
        match self.as_primitive()? {
            MAAPrimitive::Float(v) => Some(*v),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self.as_primitive()? {
            MAAPrimitive::String(v) => Some(v),
            _ => None,
        }
    }
}

impl AsPrimitive for MAAPrimitive {
    fn as_primitive(&self) -> Option<&MAAPrimitive> {
        Some(self)
    }
}

impl AsPrimitive for MAAValueTemplate {
    fn as_primitive(&self) -> Option<&MAAPrimitive> {
        match self {
            MAAValueTemplate::Primitive(v) => Some(v),
            _ => None,
        }
    }
}

impl TryAs<'_, bool> for Value {
    fn try_as(&self) -> Option<bool> {
        self.as_bool()
    }
}

impl TryAs<'_, Int> for Value {
    fn try_as(&self) -> Option<Int> {
        self.as_i64()?.try_into().ok()
    }
}

impl TryAs<'_, Float> for Value {
    fn try_as(&self) -> Option<Float> {
        if !self.is_f64() {
            return None;
        }
        let float = self.as_f64()? as Float;
        float.is_finite().then_some(float)
    }
}

impl<'a> TryAs<'a, &'a str> for Value {
    fn try_as(&'a self) -> Option<&'a str> {
        self.as_str()
    }
}

impl<T: AsPrimitive> TryAs<'_, bool> for T {
    fn try_as(&self) -> Option<bool> {
        self.as_bool()
    }
}

impl<T: AsPrimitive> TryAs<'_, Int> for T {
    fn try_as(&self) -> Option<Int> {
        self.as_int()
    }
}

impl<T: AsPrimitive> TryAs<'_, Float> for T {
    fn try_as(&self) -> Option<Float> {
        self.as_float()
    }
}

impl<'a, T: AsPrimitive> TryAs<'a, &'a str> for T {
    fn try_as(&'a self) -> Option<&'a str> {
        self.as_str()
    }
}

macro_rules! impl_from_by_from_primitive {
    ($($p:ty),*) => {
        $(
            impl From<$p> for MAAValueTemplate {
                fn from(v: $p) -> Self {
                    let primitive = $crate::primitive::MAAPrimitive::from(v);
                    Self::from(primitive)
                }
            }
        )*
    };
}

macro_rules! impl_try_from_by_from_primitive {
    ($($p:ty),*) => {
        $(
            impl TryFrom<$p> for MAAValueTemplate {
                type Error = $crate::error::Error;

                fn try_from(v: $p) -> Result<Self, Self::Error> {
                    let primitive = $crate::primitive::MAAPrimitive::try_from(v)?;
                    Ok(Self::from(primitive))
                }
            }
        )*
    };
}

impl_from_by_from_primitive!(bool, Int, Float, &str, String);
impl_try_from_by_from_primitive!(
    &std::path::Path,
    std::path::PathBuf,
    &std::ffi::OsStr,
    std::ffi::OsString
);

/// Fallible conversions used by the `?` and `??` forms of the value macros.
pub trait TryIntoValue<V> {
    type Error;
    fn try_into_value(self) -> Result<V, Self::Error>;
}

impl<T: TryInto<MAAValueTemplate>> TryIntoValue<MAAValueTemplate> for T {
    type Error = T::Error;

    fn try_into_value(self) -> Result<MAAValueTemplate, Self::Error> {
        self.try_into()
    }
}

impl<T: TryInto<MAAPrimitive>> TryIntoValue<Value> for T {
    type Error = T::Error;

    fn try_into_value(self) -> Result<Value, Self::Error> {
        self.try_into().map(Value::from)
    }
}

impl<T: TryIntoValue<Value>> TryIntoValue<Value> for Vec<T> {
    type Error = T::Error;

    fn try_into_value(self) -> Result<Value, Self::Error> {
        self.into_iter()
            .map(TryIntoValue::try_into_value)
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array)
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::userinput::{BoolInput, Input};

    #[test]
    fn value_from_others() {
        // Array
        assert_eq!(
            MAAValueTemplate::from([1, 2]),
            MAAValueTemplate::Array(vec![1.into(), 2.into()])
        );
        assert_eq!(
            MAAValueTemplate::try_from(vec![1, 2]).unwrap(),
            MAAValueTemplate::Array(vec![1.into(), 2.into()])
        );
    }

    #[test]
    fn try_as() {
        use crate::primitive::{Float, Int};

        // Bool
        let bool_val = MAAValueTemplate::from(true);
        assert_eq!(TryAs::<bool>::try_as(&bool_val), Some(true));
        assert_eq!(TryAs::<Int>::try_as(&bool_val), None);
        let bool_input_val = MAAValueTemplate::from(BoolInput::new(Some(true)));
        assert_eq!(TryAs::<bool>::try_as(&bool_input_val), None);

        // Int
        let int_val = MAAValueTemplate::from(1);
        assert_eq!(TryAs::<Int>::try_as(&int_val), Some(1));
        assert_eq!(TryAs::<Float>::try_as(&int_val), None);
        let int_input_val = MAAValueTemplate::from(Input::new(Some(1)));
        assert_eq!(TryAs::<Int>::try_as(&int_input_val), None);

        // Float
        let float_val = MAAValueTemplate::from(1.0);
        assert_eq!(TryAs::<Float>::try_as(&float_val), Some(1.0));
        assert_eq!(TryAs::<Int>::try_as(&float_val), None);
        let float_input_val = MAAValueTemplate::from(Input::new(Some(1.0)));
        assert_eq!(TryAs::<Float>::try_as(&float_input_val), None);

        // String
        let str_val = MAAValueTemplate::from("string");
        assert_eq!(TryAs::<&str>::try_as(&str_val), Some("string"));
        assert_eq!(TryAs::<bool>::try_as(&str_val), None);
    }

    mod as_methods {
        use super::*;

        #[test]
        fn as_bool() {
            // Test with bool value
            let true_value = MAAValueTemplate::from(true);
            assert_eq!(true_value.as_bool(), Some(true));

            let false_value = MAAValueTemplate::from(false);
            assert_eq!(false_value.as_bool(), Some(false));

            // Test with non-bool values (should return None)
            assert_eq!(MAAValueTemplate::from(1).as_bool(), None);
            assert_eq!(MAAValueTemplate::from(1.0).as_bool(), None);
            assert_eq!(MAAValueTemplate::from("string").as_bool(), None);
            assert_eq!(MAAValueTemplate::from([1, 2]).as_bool(), None);
            assert_eq!(MAAValueTemplate::default().as_bool(), None);

            // Test with input values (should return None)
            assert_eq!(
                MAAValueTemplate::from(BoolInput::new(Some(true))).as_bool(),
                None
            );
        }

        #[test]
        fn as_int() {
            // Test with int value
            let int_value = MAAValueTemplate::from(42);
            assert_eq!(int_value.as_int(), Some(42));

            let negative_value = MAAValueTemplate::from(-10);
            assert_eq!(negative_value.as_int(), Some(-10));

            let zero_value = MAAValueTemplate::from(0);
            assert_eq!(zero_value.as_int(), Some(0));

            // Test with non-int values (should return None)
            assert_eq!(MAAValueTemplate::from(true).as_int(), None);
            assert_eq!(MAAValueTemplate::from(1.0).as_int(), None);
            assert_eq!(MAAValueTemplate::from("42").as_int(), None);
            assert_eq!(MAAValueTemplate::from([1, 2]).as_int(), None);
            assert_eq!(MAAValueTemplate::default().as_int(), None);

            // Test with input values (should return None)
            assert_eq!(MAAValueTemplate::from(Input::new(Some(42))).as_int(), None);
        }

        #[test]
        fn as_float() {
            // Test with float value
            let float_value = MAAValueTemplate::from(2.14);
            assert_eq!(float_value.as_float(), Some(2.14));

            let negative_value = MAAValueTemplate::from(-2.5);
            assert_eq!(negative_value.as_float(), Some(-2.5));

            let zero_value = MAAValueTemplate::from(0.0);
            assert_eq!(zero_value.as_float(), Some(0.0));

            // Test with non-float values (should return None)
            assert_eq!(MAAValueTemplate::from(true).as_float(), None);
            assert_eq!(MAAValueTemplate::from(42).as_float(), None);
            assert_eq!(MAAValueTemplate::from("3.14").as_float(), None);
            assert_eq!(MAAValueTemplate::from([1.0, 2.0]).as_float(), None);
            assert_eq!(MAAValueTemplate::default().as_float(), None);

            // Test with input values (should return None)
            assert_eq!(
                MAAValueTemplate::from(Input::new(Some(2.14))).as_float(),
                None
            );
        }

        #[test]
        fn as_str() {
            // Test with string value
            let string_value = MAAValueTemplate::from("hello");
            assert_eq!(string_value.as_str(), Some("hello"));

            let empty_string = MAAValueTemplate::from("");
            assert_eq!(empty_string.as_str(), Some(""));

            let owned_string = MAAValueTemplate::from(String::from("world"));
            assert_eq!(owned_string.as_str(), Some("world"));

            // Test with non-string values (should return None)
            assert_eq!(MAAValueTemplate::from(true).as_str(), None);
            assert_eq!(MAAValueTemplate::from(42).as_str(), None);
            assert_eq!(MAAValueTemplate::from(2.14).as_str(), None);
            assert_eq!(MAAValueTemplate::from([1, 2]).as_str(), None);
            assert_eq!(MAAValueTemplate::default().as_str(), None);

            // Test with input values (should return None)
            assert_eq!(
                MAAValueTemplate::from(Input::new(Some(String::from("hello")))).as_str(),
                None
            );
        }

        #[test]
        fn as_primitive() {
            // Test with Primitive bool
            let bool_value = MAAValueTemplate::from(true);
            let primitive = bool_value.as_primitive().unwrap();
            assert_eq!(primitive.as_bool(), Some(true));

            // Test with Primitive int
            let int_value = MAAValueTemplate::from(42);
            let primitive = int_value.as_primitive().unwrap();
            assert_eq!(primitive.as_int(), Some(42));

            // Test with Primitive float
            let float_value = MAAValueTemplate::from(2.14);
            let primitive = float_value.as_primitive().unwrap();
            assert_eq!(primitive.as_float(), Some(2.14));

            // Test with Primitive string
            let string_value = MAAValueTemplate::from("hello");
            let primitive = string_value.as_primitive().unwrap();
            assert_eq!(primitive.as_str(), Some("hello"));

            // Test with non-Primitive values (should return None)
            assert_eq!(MAAValueTemplate::from([1, 2]).as_primitive(), None);
            assert_eq!(MAAValueTemplate::default().as_primitive(), None);
            assert_eq!(
                MAAValueTemplate::from(BoolInput::new(Some(true))).as_primitive(),
                None
            );
        }
    }
}
