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

// Only parameters that can be asked for have corresponding input fields.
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
                $($(#[$doc])* $field: crate::InputFields<$ty> $(=> $key)?,)*
            }
            /// Questions about parameters from newer versions of MaaCore.
            #[serde(flatten, deserialize_with = "extra_inputs")]
            pub extra: BTreeMap<String, crate::AnyInput>,
        }
        impl Inputs {
            /// Checks for conflicts with fixed parameters and fills in missing descriptions.
            pub fn prepare(&mut self, params: &Params) -> Result<(), String> {
                let conflict = |key: &str| format!("`{key}`: a parameter cannot be in both `params` and `inputs`");
                $(if let Some(input) = &mut self.$field {
                    let key = wire_name!($field $(=> $key)?);
                    if params.$field.is_some() {
                        return Err(conflict(key));
                    }
                    input.set_default_description(key);
                })*
                for (key, input) in &mut self.extra {
                    if params.extra.contains_key(key) {
                        return Err(conflict(key));
                    }
                    input.set_default_description(key);
                }
                Ok(())
            }

            /// IDs which can be answered by a preset.
            pub fn ids(&self) -> impl Iterator<Item = &str> {
                [$(self.$field.as_ref().and_then(|input| input.id())),*]
                    .into_iter().flatten()
                    .chain(self.extra.values().filter_map(crate::AnyInput::id))
            }

            fn resolve(
                &self,
                params: &mut Params,
                resolver: &mut maa_question::Resolver<'_>,
                mut answered: impl FnMut(&str, Option<&str>),
            ) -> Result<bool, maa_question::Error> {
                $(if params.$field.is_none() && let Some(input) = &self.$field {
                    params.$field = Some(input.resolve(resolver)?);
                    answered(wire_name!($field $(=> $key)?), input.id());
                }
                task_inputs!(@check_enabled params $field);)*
                for (key, input) in &self.extra {
                    if !params.extra.contains_key(key) {
                        params.extra.insert(key.clone(), input.resolve(resolver)?);
                        answered(key, input.id());
                    }
                }
                Ok(true)
            }
        }
    };
    (@check_enabled $params:ident enable) => {
        if $params.enable == Some(false) {
            return Ok(false);
        }
    };
    (@check_enabled $params:ident $field:ident) => {};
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

            impl From<Params> for TaskParams {
                fn from(params: Params) -> Self {
                    $name {
                        enable: params.enable,
                        $($field: params.$field,)*
                        $($($context: None,)*)?
                        extra: params.extra,
                    }.into()
                }
            }

            impl crate::Parameters for Params {
                type Inputs = Inputs;
                const KIND: maa_types::TaskType = maa_types::TaskType::$name;

                fn merge(&mut self, other: &Self) {
                    use crate::field::{FieldType, merge};
                    merge(&mut self.enable, &other.enable);
                    $(merge(&mut self.$field, &other.$field);)*
                    self.extra.merge(&other.extra);
                }

                fn extra(&self) -> &Map<String, Value> {
                    &self.extra
                }

                fn filename_mut(&mut self) -> Option<&mut String> {
                    task!(@filename self $($field)*)
                }

                fn resolve(
                    &mut self,
                    inputs: &Inputs,
                    resolver: &mut maa_question::Resolver<'_>,
                    answered: impl FnMut(&str, Option<&str>),
                ) -> Result<bool, maa_question::Error> {
                    inputs.resolve(self, resolver, answered)
                }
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
    (@filename $this:ident filename $($rest:ident)*) => { $this.filename.as_mut() };
    (@filename $this:ident $field:ident $($rest:ident)*) => { task!(@filename $this $($rest)*) };
    (@filename $this:ident) => {
        match $this.extra.get_mut("filename") {
            Some(Value::String(path)) => Some(path),
            _ => None,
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
