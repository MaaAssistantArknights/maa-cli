pub use maa_json_ext::ArrayOps;

use crate::{Outcome, value::MAAValueTemplate};

impl ArrayOps for MAAValueTemplate {
    fn as_slice(&self) -> Option<&[Self]> {
        match self {
            Self::Array(arr) => Some(arr),
            _ => None,
        }
    }

    fn as_mut_vec(&mut self) -> Option<&mut Vec<Self>> {
        match self {
            Self::Array(arr) => Some(arr),
            _ => None,
        }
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

    #[test]
    fn template_elements() {
        let mut value = MAAValueTemplate::from([1, 2, 3]);
        assert!(matches!(value.as_slice(), Some([_, _, _])));
        assert!(value.as_mut_vec().is_some());
        assert!(matches!(value.into_vec(), Outcome::Value(items) if items.len() == 3));
    }
}
