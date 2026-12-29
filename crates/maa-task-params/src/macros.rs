// Each task declares the injected fields it accepts. Their wire types and the names
// reserved in all templates come from the same list.
macro_rules! injected_fields {
    ($($name:ident: $ty:ty),* $(,)?) => {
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
    ([$($excluded:expr,)*] $(($($keep:tt)*))* @checked $($rest:tt)*) => {
        task_inputs!([$($excluded,)*] $(($($keep)*))* $($rest)*);
    };
    ([$($excluded:expr,)*] $(($($keep:tt)*))* @path $($rest:tt)*) => {
        task_inputs!([$($excluded,)*] $(($($keep)*))* $($rest)*);
    };
    ([$($excluded:expr,)*] $(($($keep:tt)*))* @no_input ($(#[$doc:meta])* $field:ident: $ty:ty $(=> $key:literal)?) $($rest:tt)*) => {
        task_inputs!([$($excluded,)* wire_name!($field $(=> $key)?),] $(($($keep)*))* $($rest)*);
    };
    ([$($excluded:expr,)*] $(($(#[$doc:meta])* $field:ident: $ty:ty $(=> $key:literal)?))*) => {
        const NO_INPUT: &[&str] = &[$($excluded,)*];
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
            pub fn prepare(&mut self, params: &Template) -> Result<(), String> {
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
                params: &mut Template,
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
        params { $($(#[$doc:meta])* $(@$marker:ident)* $field:ident: $ty:ty $(=> $key:literal)?),* $(,)? }
        $(checked $group:ident: $group_ty:ident)?
        $(injected { $($(#[$context_doc:meta])* $context:ident),* $(,)? })?
    }) => {
        task!(@params $name $module [$($group)?] {
            $($(#[$doc])* $field: $ty $(=> $key)?,)*
            $($($(#[$context_doc])* $context: injected_type!($context),)*)?
        });

        impl From<$name> for TaskParams {
            fn from(params: $name) -> Self {
                Self::$name(Box::new(params))
            }
        }

        #[doc = concat!("Known fields in a `", stringify!($name), "` task template.")]
        pub mod $module {
            use super::*;

            parameter_struct! { @values
                /// Fixed parameters a task file can set.
                #[cfg_attr(all(feature = "template", feature = "schema"), schemars(transform = crate::field::parameter_keys))]
                Template {
                    /// Whether to execute the task.
                    enable: bool,
                    $($(#[$doc])* $field: $ty $(=> $key)?,)*
                }
                /// Parameters supported by newer versions of MaaCore.
                #[serde(flatten)]
                pub extra: Map<String, Value>,
            }
            task!(@partition [$($name $module $group: $group_ty)?] [] []
                $( ([$($marker)*] ($(#[$doc])* $field: $ty $(=> $key)?)) )*
            );

            task!(@resolved $name { $($field,)* } $(injected { $($context,)* })?);

            #[cfg(feature = "template")]
            task_inputs! {
                [] (enable: bool)
                $($(@$marker)* ($(#[$doc])* $field: $ty $(=> $key)?))*
            }

            #[cfg(feature = "template")]
            impl crate::Template for Template {
                type Inputs = Inputs;
                type Resolved = Resolved;

                fn merge(&mut self, other: &Self) {
                    use crate::field::{FieldType, merge};
                    merge(&mut self.enable, &other.enable);
                    $(merge(&mut self.$field, &other.$field);)*
                    self.extra.merge(&other.extra);
                }

                fn extra(&self) -> &Map<String, Value> {
                    &self.extra
                }

                fn resolve(
                    mut self,
                    inputs: &Inputs,
                    resolver: &mut maa_question::Resolver<'_>,
                    config_dir: &std::path::Path,
                    answered: impl FnMut(&str, Option<&str>),
                ) -> Result<Option<Resolved>, crate::ResolveError> {
                    if !inputs.resolve(&mut self, resolver, answered)? {
                        return Ok(None);
                    }
                    let _base = std::cell::LazyCell::new(|| {
                        config_dir.join(<Self as crate::Template>::KIND.to_str().to_lowercase())
                    });
                    $(task!(@resolve self.$field, _base; $($marker)*);)*
                    task!(@finish self { $($field,)* } $(checked $group)? $(injected { $($context,)* })?)
                }
            }

            #[cfg(feature = "template")]
            fn extra_inputs<'de, D, T>(deserializer: D) -> Result<BTreeMap<String, T>, D::Error>
            where
                D: serde::Deserializer<'de>,
                T: serde::Deserialize<'de>,
            {
                crate::field::extra_inputs(deserializer, NO_INPUT)
            }

            #[cfg(all(feature = "template", feature = "schema"))]
            fn input_keys(schema: &mut schemars::Schema) {
                crate::field::input_keys(schema, NO_INPUT);
            }
        }
    };
    // Keep the declaration order for prompts. Only the final task groups dependent fields.
    (@partition [] $($rest:tt)*) => {};
    (@partition $task:tt [$($checked:tt)*] $plain:tt ([checked $($markers:ident)*] $field:tt) $($rest:tt)*) => {
        task!(@partition $task [$($checked)* $field] $plain $($rest)*);
    };
    (@partition $task:tt $checked:tt [$($plain:tt)*] ([$($markers:ident)*] $field:tt) $($rest:tt)*) => {
        task!(@partition $task $checked [$($plain)* $field] $($rest)*);
    };
    (@partition [$name:ident $module:ident $group:ident: $group_ty:ident]
        [$(($(#[$doc:meta])* $field:ident: $ty:ty $(=> $key:literal)?))*]
        [$(($(#[$param_doc:meta])* $param:ident: $param_ty:ty $(=> $param_key:literal)?))*]
    ) => {
        #[doc = concat!("Interdependent fields of the `", stringify!($name), "` task.")]
        #[derive(Clone, Debug, PartialEq, serde::Serialize)]
        pub struct $group_ty {
            $(
                $(#[serde(rename = $key)])?
                #[serde(skip_serializing_if = "Option::is_none")]
                pub(crate) $field: Option<$ty>,
            )*
        }

        #[doc = concat!("Parameters of the MaaCore `", stringify!($name), "` task.")]
        #[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema), schemars(with = "Template"))]
        #[serde(try_from = "Template")]
        pub struct $name {
            /// Whether to execute the task.
            #[serde(skip_serializing_if = "Option::is_none")]
            pub enable: Option<bool>,
            #[serde(flatten)]
            pub $group: $group_ty,
            $(
                $(#[$param_doc])*
                $(#[serde(rename = $param_key)])?
                #[serde(skip_serializing_if = "Option::is_none")]
                pub $param: Option<$param_ty>,
            )*
            /// Parameters supported by newer versions of MaaCore.
            #[serde(flatten)]
            pub extra: Map<String, Value>,
        }

        impl TryFrom<Template> for $name {
            type Error = &'static str;

            fn try_from(params: Template) -> Result<Self, Self::Error> {
                let $group = $group_ty { $($field: params.$field,)* };
                crate::constraints::$module(&$group)?;
                Ok(Self {
                    enable: params.enable,
                    $group,
                    $($param: params.$param,)*
                    extra: params.extra,
                })
            }
        }
    };
    (@params $name:ident $module:ident [$group:ident] { $($fields:tt)* }) => {
        pub use $module::$name;
    };
    (@params $name:ident $module:ident [] { $($fields:tt)* }) => {
        parameter_struct! { @values
            #[doc = concat!("Parameters of the MaaCore `", stringify!($name), "` task.")]
            $name {
                /// Whether to execute the task.
                enable: bool,
                $($fields)*
            }
            /// Additional parameters supported by newer versions of MaaCore.
            #[serde(flatten)]
            pub extra: serde_json::Map<String, serde_json::Value>,
        }
    };
    (@resolved $name:ident { $($fields:tt)* }) => {
        /// This task has no profile settings.
        pub type Resolved = $name;

        impl crate::Resolved for $name {
            const KIND: maa_types::TaskType = maa_types::TaskType::$name;

            fn inject(self, _: &crate::TaskContext) -> TaskParams {
                self.into()
            }
        }
    };
    (@resolved $name:ident { $($field:ident,)* } injected { $($context:ident,)* }) => {
        /// Task parameters before the profile supplies client and reporting settings.
        pub type Resolved = Template;

        impl $name {
            /// Combines resolved parameters with this task's profile settings.
            pub fn new(params: Resolved, context: &crate::TaskContext) -> Self {
                Self {
                    enable: params.enable,
                    $($field: params.$field,)*
                    $($context: context.$context(),)*
                    extra: params.extra,
                }
            }
        }

        impl crate::Resolved for Resolved {
            const KIND: maa_types::TaskType = maa_types::TaskType::$name;

            fn inject(self, context: &crate::TaskContext) -> TaskParams {
                $name::new(self, context).into()
            }
        }
    };
    (@finish $this:ident $fields:tt checked $group:ident) => {
        Resolved::try_from($this).map(Some).map_err(crate::ResolveError::Parameters)
    };
    (@finish $this:ident $fields:tt injected $context:tt) => {
        Ok(Some($this))
    };
    (@finish $this:ident { $($field:ident,)* }) => {
        Ok(Some(Resolved {
            enable: $this.enable,
            $($field: $this.$field,)*
            extra: $this.extra,
        }))
    };
    (@resolve $value:expr, $base:ident; $(checked)? path $(no_input)?) => {
        $value = $value.map(|v| crate::field::ResolvePaths::resolve_paths(v, &$base)).transpose()?;
    };
    (@resolve $value:expr, $base:ident; $(checked)? $(no_input)?) => {};
}

macro_rules! task_params {
    ($($name:ident $(($detail:ident))?,)*) => {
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
            /// Returns an error if a field or combination of fields is invalid.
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
    };
}

macro_rules! task_definitions {
    ($($name:ident => $module:ident [$($alias:literal),+] { $($params:tt)* })*) => {
        $(task!($name $module { $($params)* });)*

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
