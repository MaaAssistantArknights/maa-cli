// Each task declares the injected fields it accepts. Their wire types and the names
// reserved in all templates come from the same list.
macro_rules! injected_fields {
    ($($name:ident: $ty:ty),* $(,)?) => {
        #[cfg(feature = "template")]
        /// Parameters supplied by the profile, reserved in all task files.
        pub const PROFILE_PARAMS: [&str; [$(stringify!($name)),*].len()] = [$(stringify!($name)),*];

        macro_rules! injected_type {
            $(($name) => { $ty };)*
        }
    };
}

macro_rules! parameter_struct {
    ($(#[$attr:meta])* $name:ident {
        $($(#[$doc:meta])* $field:ident: $ty:ty $(=> $key:literal)?,)*
    } $($extra:tt)*) => {
        #[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        $(#[$attr])*
        pub struct $name {
            $(
                $(#[$doc])*
                $(#[serde(rename = $key)])?
                #[serde(default, deserialize_with = "crate::present", skip_serializing_if = "Option::is_none")]
                // Optional via serde(default), but not nullable.
                #[cfg_attr(feature = "schema", schemars(required))]
                pub $field: Option<$ty>,
            )*
            $($extra)*
        }
    };
}

#[cfg(feature = "template")]
macro_rules! wire_name {
    ($field:ident => $name:literal) => {
        $name
    };
    ($field:ident) => {
        stringify!($field)
    };
}

// Filter out each marked field before expanding the two input structs.
#[cfg(feature = "template")]
macro_rules! task_inputs {
    ($(($($keep:tt)*))* @no_input ($($skip:tt)*) $($rest:tt)*) => {
        task_inputs!($(($($keep)*))* $($rest)*);
    };
    ($(($(#[$doc:meta])* $field:ident: $ty:ty $(=> $key:literal)?))*) => {
        parameter_struct! {
            /// Questions a task file can assign to known parameters.
            #[serde(deny_unknown_fields)]
            Inputs {
                $($(#[$doc])* $field: crate::InputFields<$ty, false> $(=> $key)?,)*
            }
        }
        parameter_struct! {
            /// Partial changes to questions in an override.
            #[serde(deny_unknown_fields)]
            InputChanges {
                $($(#[$doc])* $field: crate::InputFields<$ty, true> $(=> $key)?,)*
            }
        }
    };
}

macro_rules! task {
    ($name:ident $module:ident {
        params { $($(#[$doc:meta])* $(@$marker:ident)? $field:ident: $ty:ty $(=> $key:literal)?),* $(,)? }
        $(injected { $($(#[$context_doc:meta])* $context:ident),* $(,)? })?
    }) => {
        parameter_struct! {
            #[doc = concat!("Parameters of the MaaCore `", stringify!($name), "` task.")]
            $name {
                /// Whether to execute the task.
                enable: bool,
                $($(#[$doc])* $field: $ty $(=> $key)?,)*
                $($($(#[$context_doc])* $context: injected_type!($context),)*)?
            }
            /// Additional parameters supported by newer versions of MaaCore.
            #[serde(flatten)]
            pub extra: serde_json::Map<String, serde_json::Value>,
        }

        impl crate::Task for $name {
            const KIND: maa_types::TaskType = maa_types::TaskType::$name;
        }

        impl From<$name> for TaskParams {
            fn from(params: $name) -> Self {
                Self::$name(Box::new(params))
            }
        }

        #[cfg(feature = "template")]
        #[doc = concat!("Known fields in a `", stringify!($name), "` task template.")]
        pub mod $module {
            use super::*;

            parameter_struct! {
                /// Fixed parameters a task file can set.
                #[serde(deny_unknown_fields)]
                Params {
                    /// Whether to execute the task.
                    enable: bool,
                    $($(#[$doc])* $field: $ty $(=> $key)?,)*
                }
            }
            task_inputs! {
                (enable: bool)
                $($(@$marker)? ($(#[$doc])* $field: $ty $(=> $key)?))*
            }

            pub(super) const FIELDS: &[Field] = &[
                Field::new::<bool>("enable", true),
                $(Field::new::<$ty>(
                    wire_name!($field $(=> $key)?), task!(@input $($marker)?),
                ),)*
            ];
        }
    };
    (@input) => { true };
    (@input no_input) => { false };
}

macro_rules! task_params {
    ($($name:ident => $module:ident { $($params:tt)* })*) => {
        $(task!($name $module { $($params)* });)*

        /// A MaaCore task and the parameters that belong to it.
        #[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[serde(tag = "type", content = "params", deny_unknown_fields)]
        pub enum TaskParams {
            $($name(Box<$name>),)*
        }

        impl TaskParams {
            /// Returns the task type for the MaaCore API.
            pub const fn kind(&self) -> maa_types::TaskType {
                match self {
                    $(Self::$name(_) => maa_types::TaskType::$name,)*
                }
            }

            /// Parses a parameter object of a known task type.
            ///
            /// # Errors
            ///
            /// Returns an error if a known field has the wrong type.
            pub fn from_params(
                kind: maa_types::TaskType,
                params: serde_json::Map<String, serde_json::Value>,
            ) -> serde_json::Result<Self> {
                let object = serde_json::Value::Object(params);
                match kind {
                    $(maa_types::TaskType::$name => serde_json::from_value(object).map(Self::$name),)*
                }
            }

            /// Returns the serializable parameter object expected by MaaCore, without its type tag.
            pub fn as_params(&self) -> impl serde::Serialize + '_ {
                struct Params<'a>(&'a TaskParams);

                impl serde::Serialize for Params<'_> {
                    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                        match self.0 {
                            $(TaskParams::$name(params) => params.serialize(serializer),)*
                        }
                    }
                }

                Params(self)
            }
        }

        #[cfg(feature = "template")]
        pub(crate) fn fields(kind: maa_types::TaskType) -> &'static [crate::field::Field] {
            match kind {
                $(maa_types::TaskType::$name => $module::FIELDS,)*
            }
        }

        #[cfg(all(feature = "schema", feature = "template"))]
        impl crate::Block {
            /// Returns the properties imposed on this block by the task type.
            pub fn schema_for(
                self,
                kind: maa_types::TaskType,
                generator: &mut schemars::SchemaGenerator,
            ) -> schemars::Schema {
                match kind {
                    $(maa_types::TaskType::$name => self.properties::<
                        $module::Params, $module::Inputs, $module::InputChanges,
                    >($module::FIELDS, generator),)*
                }
            }
        }
    };
}
