/// Generates the task modules and both task enums from the declarations in `tasks.rs`.
/// The executor can run `@private` tasks, but task files cannot declare them.
macro_rules! define_tasks {
    (
        $(@private $private:ident => $private_module:ident $private_params:tt)*
        $($task:ident => $module:ident $params:tt)*
    ) => {
        $(define_task_module!(@private $private $private_module {} $private_params);)*
        $(define_task_module!($task $module {
            /// Whether to run this task. Defaults to true. Omit in overrides to keep the current setting.
            enable: bool,
        } $params);)*

        define_task_params!($($private => $private_module,)* $($task => $module,)*);

        #[cfg(feature = "template")]
        define_task_config!($($task => $module,)*);
    };
}

/// Builds one task module. Both `params` and `no_input` contribute to `Params` and `CoreParams`,
/// but only `params` contributes fields to `Inputs`. Task controls stay out of `CoreParams`.
macro_rules! define_task_module {
    ($(@$flag:ident)? $task:ident $module:ident { $($control:tt)* } {
        params { $($fields:tt)* }
        $(no_input { $($fixed:tt)* })?
        $(injected $context:tt)?
        $(validate $rule:ident)?
    }) => {
        #[doc = concat!("Parameters for a `", stringify!($task), "` task.")]
        pub mod $module {
            use super::*;

            define_params!($task { $($control)* $($fields)* $($($fixed)*)? });
            define_core_params!($task { $($fields)* $($($fixed)*)? } $(injected $context)? $(validate $rule)?);
            #[cfg(feature = "template")]
            define_inputs!($(@$flag)? { $($control)* $($fields)* });
            #[cfg(feature = "template")]
            impl_resolve_params!($(@$flag)? { $($fields)* } { $($($fixed)*)? });
        }
    };
}

/// Defines the `Params` that presets and task files can supply before profile settings are added.
macro_rules! define_params {
    ($task:ident { $($(#[$doc:meta])* $(@$marker:ident)? $field:ident: $ty:ty $(=> $name:literal)?),* $(,)? }) => {
        /// Parameters supplied by a preset or task file.
        #[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[serde(deny_unknown_fields)]
        pub struct Params {
            $(
                $(#[$doc])*
                $(#[serde(rename = $name)])?
                #[serde(skip_serializing_if = "Option::is_none")]
                pub $field: Option<$ty>,
            )*
        }

        impl crate::BuildParams for Params {
            const KIND: maa_types::TaskType = maa_types::TaskType::$task;

            fn build(self, context: &crate::TaskContext) -> Result<TaskParams, &'static str> {
                CoreParams::new(self, context).map(Into::into)
            }
        }
    };
}

/// Defines `Inputs` with an optional, typed question for each interactive field.
#[cfg(feature = "template")]
macro_rules! define_inputs {
    (@private $fields:tt) => {};
    ({
        $($(#[$doc:meta])* $(@$marker:ident)? $field:ident: $ty:ty $(=> $name:literal)?,)*
    }) => {
        use maa_question::{Input, Question};

        /// Questions a task file can assign to known parameters.
        #[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[serde(deny_unknown_fields)]
        pub struct Inputs {
            $(
                $(#[$doc])*
                $(#[serde(rename = $name)])?
                #[serde(skip_serializing_if = "Option::is_none")]
                pub $field: Option<Input<$ty>>,
            )*
        }

        impl Inputs {
            fn prepare(&mut self, params: &Params) -> Result<(), String> {
                $(if let Some(input) = &mut self.$field {
                    let name = param_name!($field $(=> $name)?);
                    if params.$field.is_some() {
                        return Err(format!("`{name}`: a parameter cannot be in both `params` and `inputs`"));
                    }
                    input.set_default_description(name);
                })*
                Ok(())
            }

            /// IDs which can be answered by a preset.
            pub fn ids(&self) -> impl Iterator<Item = &str> {
                let ids: [Option<&str>; _] = [$(self.$field.as_ref().and_then(Question::id)),*];
                ids.into_iter().flatten()
            }
        }
    };
}

/// Defines `CoreParams` and its constructor. The `injected` block names fields
/// supplied by the profile. A `validate` rule also runs when deserializing these parameters.
macro_rules! define_core_params {
    ($task:ident {
        $($(#[$doc:meta])* $(@$marker:ident)? $field:ident: $ty:ty $(=> $name:literal)?),* $(,)?
    }
        $(injected { $($(#[$context_doc:meta])* $context:ident: $context_ty:ty),* $(,)? })?
    ) => {
        #[doc = concat!("Execution parameters for the MaaCore `", stringify!($task), "` task.")]
        #[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[serde(deny_unknown_fields)]
        pub struct CoreParams {
            $(
                $(#[$doc])*
                $(#[serde(rename = $name)])?
                #[serde(skip_serializing_if = "Option::is_none")]
                pub(super) $field: Option<$ty>,
            )*
            $($(
                $(#[$context_doc])*
                #[serde(skip_serializing_if = "Option::is_none")]
                pub(super) $context: Option<$context_ty>,
            )*)?
        }

        impl CoreParams {
            /// Fills in the profile settings accepted by this task.
            #[allow(unused_variables, reason = "Only tasks with injected fields use the context")]
            pub fn new(params: Params, context: &crate::TaskContext) -> Result<Self, &'static str> {
                let Params { $($field,)* .. } = params;
                Ok(Self {
                    $($field,)*
                    $($($context: context.$context(),)*)?
                })
            }
        }
    };
    ($task:ident {
        $($(#[$doc:meta])* $(@$marker:ident)? $field:ident: $ty:ty $(=> $name:literal)?),* $(,)?
    } validate $rule:ident) => {
        #[doc = concat!("Execution parameters for the MaaCore `", stringify!($task), "` task.")]
        #[derive(Clone, Debug, PartialEq, serde::Serialize)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[serde(deny_unknown_fields)]
        pub struct CoreParams {
            $(
                $(#[$doc])*
                $(#[serde(rename = $name)])?
                #[serde(skip_serializing_if = "Option::is_none")]
                pub(super) $field: Option<$ty>,
            )*
        }

        impl CoreParams {
            /// # Errors
            ///
            /// Returns an error if the parameter combination is invalid.
            pub fn new(params: Params, _: &crate::TaskContext) -> Result<Self, &'static str> {
                params.try_into()
            }
        }

        impl<'de> serde::Deserialize<'de> for CoreParams {
            fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
                // Only task files can specify `enable`.
                #[derive(serde::Deserialize)]
                #[serde(deny_unknown_fields)]
                struct Fields {
                    $(
                        $(#[serde(rename = $name)])?
                        $field: Option<$ty>,
                    )*
                }
                let Fields { $($field,)* } = Fields::deserialize(de)?;
                Params { enable: None, $($field,)* }.try_into().map_err(serde::de::Error::custom)
            }
        }

        impl TryFrom<Params> for CoreParams {
            type Error = &'static str;

            fn try_from(params: Params) -> Result<Self, Self::Error> {
                crate::constraints::$rule(&params)?;
                let Params { $($field,)* .. } = params;
                Ok(Self {
                    $($field,)*
                })
            }
        }
    };
}

/// Implements `ResolveParams` for `Params`. Overrides take precedence over questions.
/// Fields marked `@path` are resolved after both, including those in `no_input`.
#[cfg(feature = "template")]
macro_rules! impl_resolve_params {
    (@private $fields:tt $fixed:tt) => {};
    ({
        $($(#[$doc:meta])* $(@$marker:ident)? $field:ident: $ty:ty $(=> $name:literal)?,)*
    } {
        $($(#[$fixed_doc:meta])* $(@$fixed_marker:ident)? $fixed:ident: $fixed_ty:ty $(=> $fixed_name:literal)?,)*
    }) => {
        impl crate::ResolveParams for Params {
            type Inputs = Inputs;

            fn prepare(&self, inputs: &mut Inputs) -> Result<(), String> {
                inputs.prepare(self)
            }

            fn merge(&mut self, other: &Self) {
                self.enable = other.enable.or(self.enable);
                $(if other.$field.is_some() { self.$field.clone_from(&other.$field); })*
                $(crate::field::merge(&mut self.$fixed, &other.$fixed);)*
            }

            #[allow(unused_mut, unused_variables, reason = "Some tasks have no inputs or paths")]
            fn resolve(
                mut self,
                inputs: &Inputs,
                resolver: &mut maa_question::Resolver<'_>,
                config_dir: &std::path::Path,
                mut answered: impl FnMut(&str, Option<&str>),
            ) -> Result<Option<Self>, crate::ResolveError> {
                if self.enable.is_none() && let Some(input) = &inputs.enable {
                    self.enable = Some(input.resolve(resolver)?);
                    answered("enable", input.id());
                }
                if !self.enable.unwrap_or(true) {
                    return Ok(None);
                }
                $(if self.$field.is_none() && let Some(input) = &inputs.$field {
                    self.$field = Some(input.resolve(resolver)?);
                    answered(param_name!($field $(=> $name)?), input.id());
                })*

                let base = std::cell::LazyCell::new(|| {
                    config_dir.join(<Self as crate::BuildParams>::KIND.to_str().to_lowercase())
                });
                $(impl_resolve_params!($(@$marker)? self.$field, base);)*
                $(impl_resolve_params!($(@$fixed_marker)? self.$fixed, base);)*
                Ok(Some(self))
            }
        }
    };
    ($value:expr, $base:ident) => {};
    (@path $value:expr, $base:ident) => {
        $value = $value.map(|v| crate::field::ResolvePaths::resolve_paths(v, &$base)).transpose()?;
    };
}

/// Defines `TaskParams` for execution plans and serializes each variant's parameters for MaaCore.
macro_rules! define_task_params {
    ($($task:ident => $module:ident,)*) => {
        /// The task type and the parameters to send to MaaCore.
        #[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[serde(tag = "type", content = "params", deny_unknown_fields)]
        pub enum TaskParams {
            $($task(Box<$module::CoreParams>),)*
        }

        $(impl From<$module::CoreParams> for TaskParams {
            fn from(params: $module::CoreParams) -> Self {
                Self::$task(Box::new(params))
            }
        })*

        impl TaskParams {
            /// Returns the task type for the MaaCore API.
            pub const fn kind(&self) -> maa_types::TaskType {
                match self {
                    $(Self::$task(_) => maa_types::TaskType::$task,)*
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
                    $(maa_types::TaskType::$task => serde_json::from_value(object).map(Self::$task),)*
                }
            }

            /// Returns the serializable parameter object expected by MaaCore, without its type tag.
            pub fn as_params(&self) -> impl serde::Serialize + '_ {
                struct Untagged<'a>(&'a TaskParams);

                impl serde::Serialize for Untagged<'_> {
                    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                        match self.0 {
                            $(TaskParams::$task(params) => params.serialize(serializer),)*
                        }
                    }
                }

                Untagged(self)
            }
        }
    };
}

/// Defines `TaskConfig<C>` for task files and dispatches input collection and resolution
/// to the concrete task type. `C` is the condition type supplied by the configuration crate.
#[cfg(feature = "template")]
macro_rules! define_task_config {
    ($($task:ident => $module:ident,)*) => {
        /// A task from a configuration file, with conditions of type `C`.
        #[derive(Clone, Debug, PartialEq, serde::Deserialize)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema), schemars(rename = "Task"))]
        #[serde(tag = "type", bound(deserialize = "C: serde::Deserialize<'de>"))]
        pub enum TaskConfig<C> {
            $($task(#[serde(deserialize_with = "crate::template::read_task_template")]
                Box<crate::TaskTemplate<C, $module::Params, $module::Inputs>>),)*
        }

        impl<C> TaskConfig<C> {
            /// Returns the type, display name and condition before evaluating the task.
            pub fn info(&self) -> (maa_types::TaskType, Option<&str>, Option<&C>) {
                match self {
                    $(Self::$task(task) => (maa_types::TaskType::$task, task.name.as_deref(), task.condition.as_ref()),)*
                }
            }

            /// Collects the IDs that can be answered by a preset.
            pub fn collect_input_ids<'a>(&'a self, ids: &mut std::collections::BTreeSet<&'a str>) {
                match self {
                    $(Self::$task(task) => ids.extend(task.inputs.ids()),)*
                }
            }

            /// Once the task condition is met, applies overrides and resolves the inputs.
            /// Returns the indices of matching overrides, or `None` if the task is disabled.
            ///
            /// # Errors
            ///
            /// Returns an error if a condition, answer, path or parameter is invalid.
            pub fn resolve(
                &self,
                context: &crate::TaskContext,
                resolver: &mut maa_question::Resolver<'_>,
                config_dir: &std::path::Path,
                is_met: impl FnMut(&C) -> Result<bool, crate::template::BoxError>,
                answered: impl FnMut(&str, Option<&str>),
            ) -> Result<Option<(crate::TaskParams, Vec<usize>)>, crate::ResolveError> {
                match self {
                    $(Self::$task(task) => task.resolve(context, resolver, config_dir, is_met, answered),)*
                }
            }
        }
    };
}

/// Uses the declared parameter name for prompts and errors, defaulting to the Rust field name.
#[cfg(feature = "template")]
macro_rules! param_name {
    ($field:ident => $name:literal) => {
        $name
    };
    ($field:ident) => {
        stringify!($field)
    };
}
