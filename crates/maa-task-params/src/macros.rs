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
    (@values $(#[$attr:meta])* $name:ident {
        $($(#[$doc:meta])* $field:ident: $ty:ty $(=> $key:literal)?,)*
    } $($extra:tt)*) => {
        parameter_struct! {
            $(#[$attr])*
            $name {
                $(
                    $(#[$doc])*
                    // Optional via serde(default), but not nullable.
                    #[cfg_attr(feature = "schema", schemars(required))]
                    $field: $ty $(=> $key)?,
                )*
            }
            $($extra)*
        }
    };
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
            #[cfg_attr(feature = "schema", schemars(transform = input_keys))]
            Inputs {
                $($(#[$doc])* $field: crate::InputFields<$ty, false> $(=> $key)?,)*
            }
            /// Questions about parameters from newer versions of MaaCore.
            #[serde(flatten, deserialize_with = "extra_inputs")]
            pub extra: BTreeMap<String, crate::AnyInput>,
        }
        impl From<Inputs> for BTreeMap<String, crate::Input> {
            fn from(inputs: Inputs) -> Self {
                let mut questions = inputs.extra;
                $(if let Some(input) = inputs.$field {
                    questions.insert(wire_name!($field $(=> $key)?).to_owned(), input.into());
                })*
                questions
            }
        }

        parameter_struct! {
            /// Partial changes to questions in an override.
            #[cfg_attr(feature = "schema", schemars(transform = input_keys))]
            InputChanges {
                $($(#[$doc])* $field: crate::InputFields<$ty, true> $(=> $key)?,)*
            }
            /// Questions about parameters from newer versions of MaaCore.
            #[serde(flatten, deserialize_with = "extra_inputs")]
            pub extra: BTreeMap<String, crate::AnyChange>,
        }
    };
}

macro_rules! task {
    ($name:ident $module:ident {
        params { $($(#[$doc:meta])* $(@$marker:ident)? $field:ident: $ty:ty $(=> $key:literal)?),* $(,)? }
        $(injected { $($(#[$context_doc:meta])* $context:ident),* $(,)? })?
    }) => {
        parameter_struct! { @values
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

            parameter_struct! { @values
                /// Fixed parameters a task file can set.
                #[cfg_attr(feature = "schema", schemars(transform = crate::field::parameter_keys))]
                Params {
                    /// Whether to execute the task.
                    enable: bool,
                    $($(#[$doc])* $field: $ty $(=> $key)?,)*
                }
                /// Parameters supported by newer versions of MaaCore.
                #[serde(flatten, deserialize_with = "crate::field::extra_params")]
                pub extra: Map<String, Value>,
            }
            task_inputs! {
                (enable: bool)
                $($(@$marker)? ($(#[$doc])* $field: $ty $(=> $key)?))*
            }

            fn extra_inputs<'de, D, T>(deserializer: D) -> Result<BTreeMap<String, T>, D::Error>
            where
                D: serde::Deserializer<'de>,
                T: serde::Deserialize<'de>,
            {
                crate::field::extra_inputs(deserializer, FIELDS)
            }

            #[cfg(feature = "schema")]
            fn input_keys(schema: &mut schemars::Schema) {
                crate::field::input_keys(schema, FIELDS);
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
    ($($name:ident => $module:ident [$($alias:literal),+] { $($params:tt)* })*) => {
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

        /// Calls a macro with each task name, template module and accepted aliases.
        #[cfg(feature = "template")]
        #[macro_export]
        macro_rules! for_each_task {
            ($callback:ident) => {
                $callback! { $($name => $module [$($alias),+],)* }
            };
        }
    };
}
