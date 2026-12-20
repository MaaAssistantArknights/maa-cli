use crate::{Outcome, Value};

/// Array access shared by JSON values and types with a JSON-like array variant.
pub trait ArrayOps: Sized {
    /// Borrows the array elements, returning `None` for other values.
    fn as_slice(&self) -> Option<&[Self]>;

    /// Borrows the array mutably, returning `None` for other values.
    fn as_mut_vec(&mut self) -> Option<&mut Vec<Self>>;

    /// Takes the array elements or returns the original value.
    fn into_vec(self) -> Outcome<Vec<Self>, Self>;
}

impl ArrayOps for Value {
    fn as_slice(&self) -> Option<&[Self]> {
        self.as_array().map(Vec::as_slice)
    }

    fn as_mut_vec(&mut self) -> Option<&mut Vec<Self>> {
        self.as_array_mut()
    }

    fn into_vec(self) -> Outcome<Vec<Self>, Self> {
        match self {
            Self::Array(arr) => Outcome::Value(arr),
            _ => Outcome::Original(self),
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::object;

    #[test]
    fn into_vec() {
        // Test with array - extracts owned Vec
        let array_value = Value::from([1, 2, 3]);
        match array_value.into_vec() {
            Outcome::Value(vec) => {
                assert_eq!(vec.len(), 3);
                assert_eq!(vec[0].as_i64(), Some(1));
                assert_eq!(vec[2].as_i64(), Some(3));
            }
            Outcome::Original(_) => panic!("Expected Value, got Original"),
        }

        // Test with empty array
        let empty_array: [i32; 0] = [];
        let empty_value = Value::from(empty_array);
        match empty_value.into_vec() {
            Outcome::Value(vec) => {
                assert_eq!(vec.len(), 0);
            }
            Outcome::Original(_) => panic!("Expected Value, got Original"),
        }

        // Test with non-array value - returns original
        let non_array = Value::from(42);
        match non_array.clone().into_vec() {
            Outcome::Value(_) => panic!("Expected Original, got Value"),
            Outcome::Original(val) => {
                assert_eq!(val, non_array);
            }
        }

        // Test with object - returns original
        let obj_val = object!("key" => "value");
        match obj_val.clone().into_vec() {
            Outcome::Value(_) => panic!("Expected Original, got Value"),
            Outcome::Original(val) => {
                assert_eq!(val, obj_val);
            }
        }
    }

    #[test]
    fn as_slice() {
        // Test with array - returns correct slice
        let array_value = Value::from([1, 2, 3]);
        let slice = array_value.as_slice().unwrap();
        assert_eq!(slice.len(), 3);
        assert_eq!(slice[0].as_i64(), Some(1));
        assert_eq!(slice[1].as_i64(), Some(2));
        assert_eq!(slice[2].as_i64(), Some(3));

        // Test with empty array
        let empty_array: [i32; 0] = [];
        let empty_value = Value::from(empty_array);
        let empty_slice = empty_value.as_slice().unwrap();
        assert_eq!(empty_slice.len(), 0);

        // Test with non-array values (should return None)
        assert_eq!(Value::from(1).as_slice(), None);
        assert_eq!(Value::from(true).as_slice(), None);
        assert_eq!(Value::from("string").as_slice(), None);
        assert_eq!(Value::default().as_slice(), None);
        assert_eq!(object!("key" => "value").as_slice(), None);
    }

    #[test]
    fn as_mut_vec() {
        // Test with array - returns mutable reference
        let mut array_value = Value::from([1, 2, 3]);
        let vec = array_value.as_mut_vec().unwrap();
        assert_eq!(vec.len(), 3);
        assert_eq!(vec[0].as_i64(), Some(1));

        // Test modifications persist through the reference
        vec[0] = 10.into();
        vec.push(4.into());

        // Verify modifications persisted
        let slice = array_value.as_slice().unwrap();
        assert_eq!(slice.len(), 4);
        assert_eq!(slice[0].as_i64(), Some(10));
        assert_eq!(slice[3].as_i64(), Some(4));

        // Test with empty array
        let empty_array: [i32; 0] = [];
        let mut empty_value = Value::from(empty_array);
        let vec = empty_value.as_mut_vec().unwrap();
        assert_eq!(vec.len(), 0);
        vec.push(1.into());
        assert_eq!(empty_value.as_slice().unwrap().len(), 1);

        // Test with non-array values (should return None)
        assert_eq!(Value::from(1).as_mut_vec(), None);
        assert_eq!(Value::from(true).as_mut_vec(), None);
        assert_eq!(Value::from("string").as_mut_vec(), None);
        assert_eq!(Value::default().as_mut_vec(), None);
        assert_eq!(object!("key" => "value").as_mut_vec(), None);
    }
}
