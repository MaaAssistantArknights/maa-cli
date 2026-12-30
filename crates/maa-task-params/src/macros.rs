/// Generates the task modules and both task enums from the declarations in `tasks.rs`.
/// The executor can run `@private` tasks, but task files cannot declare them.
macro_rules! define_tasks {
    (
        $(@private $private:ident => $private_module:ident $private_params:tt)*
        $($task:ident => $module:ident $params:tt)*
    ) => {
        $(define_task_module!(@private $private $private_module $private_params);)*
        $(define_task_module!($task $module $params);)*

        define_task_params!($($private => $private_module,)* $($task => $module,)*);

        #[cfg(feature = "template")]
        define_task_config!($($task => $module,)*);
    };
}

/// Defines the parameters of one task and its optional task-file support.
macro_rules! define_task_module {
    ($(@$flag:ident)? $task:ident $module:ident {
        params { $($fields:tt)* }
        $(no_input { $($fixed:tt)* })?
        $(injected $context:tt)?
        $(validate $rule:ident)?
    }) => {
        #[doc = concat!("Parameters for a `", stringify!($task), "` task.")]
        pub mod $module {
            use super::*;

            define_params!(Params { $($fields)* $($($fixed)*)? });
            impl Task for Params {
                const KIND: maa_types::TaskType = maa_types::TaskType::$task;

                $(fn validate(&self) -> Result<(), &'static str> {
                    crate::constraints::$rule(self)
                })?

                fn into_task(self) -> Result<TaskParams, &'static str> {
                    self.validate()?;
                    Ok(TaskParams::$task(Box::new(self)))
                }
            }

            impl Params {
                define_build!($($context)?);
            }

            #[cfg(feature = "template")]
            define_template!($(@$flag)? { $($fields)* } { $($($fixed)*)? });
        }
    };
}

/// Task files can disable a task before resolving its other fields.
#[cfg(feature = "template")]
macro_rules! define_template {
    (@private $fields:tt $fixed:tt) => {};
    ({ $($fields:tt)* } { $($fixed:tt)* }) => {
        define_params!(TemplateParams {
            /// Whether to run this task. Defaults to true. Omit in overrides to keep the current setting.
            enable: bool,
            $($fields)*
            $($fixed)*
        });
        define_inputs! { enable: bool, $($fields)* }
        impl_resolve_params!({ $($fields)* } { $($fixed)* });
    };
}

/// Defines the fields shared by a plan and its template. Only the template includes `enable`.
macro_rules! define_params {
    ($name:ident { $($(#[$doc:meta])* $(@$marker:ident)? $field:ident: $ty:ty $(=> $wire:literal)?),* $(,)? }) => {
        #[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            $(
                $(#[$doc])*
                $(#[serde(rename = $wire)])?
                #[serde(skip_serializing_if = "Option::is_none")]
                pub $field: Option<$ty>,
            )*
        }
    };
}

/// Borrows the plan fields and adds only the settings used by this MaaCore task.
macro_rules! define_build {
    () => {
        pub(super) fn build(&self, _: crate::TaskContext<'_>) -> &Self {
            self
        }
    };
    ({ $($(#[$doc:meta])* $field:ident: $ty:ty,)* }) => {
        pub(super) fn build<'a>(&'a self, context: crate::TaskContext<'a>) -> impl serde::Serialize + 'a {
            #[derive(serde::Serialize)]
            struct CoreParams<'a> {
                #[serde(flatten)]
                params: &'a Params,
                $(
                    $(#[$doc])*
                    #[serde(skip_serializing_if = "Option::is_none")]
                    $field: Option<$ty>,
                )*
            }

            CoreParams { params: self, $($field: context.$field(),)* }
        }
    };
}

/// Defines `Inputs` with an optional, typed question for each interactive field.
#[cfg(feature = "template")]
macro_rules! define_inputs {
    ($($(#[$doc:meta])* $(@$marker:ident)? $field:ident: $ty:ty $(=> $name:literal)?,)*) => {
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
            fn prepare(&mut self, params: &TemplateParams) -> Result<(), String> {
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

/// Implements `ResolveParams` for task files. Overrides take precedence over questions.
/// Fields marked `@path` are resolved after both, including those in `no_input`.
#[cfg(feature = "template")]
macro_rules! impl_resolve_params {
    ({
        $($(#[$doc:meta])* $(@$marker:ident)? $field:ident: $ty:ty $(=> $name:literal)?,)*
    } {
        $($(#[$fixed_doc:meta])* $(@$fixed_marker:ident)? $fixed:ident: $fixed_ty:ty $(=> $fixed_name:literal)?,)*
    }) => {
        impl crate::ResolveParams for TemplateParams {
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
            ) -> Result<Option<TaskParams>, crate::ResolveError> {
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
                    config_dir.join(Params::KIND.to_str().to_lowercase())
                });
                $(impl_resolve_params!($(@$marker)? self.$field, base);)*
                $(impl_resolve_params!($(@$fixed_marker)? self.$fixed, base);)*
                let Self { enable: _, $($field,)* $($fixed,)* } = self;
                let params = Params { $($field,)* $($fixed,)* };
                params.into_task().map(Some).map_err(crate::ResolveError::Parameters)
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
        /// The task type and its resolved parameters before profile settings are added.
        #[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[serde(tag = "type", content = "params", deny_unknown_fields)]
        pub enum TaskParams {
            $($task(#[serde(deserialize_with = "read_params")] Box<$module::Params>),)*
        }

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
                    $(maa_types::TaskType::$task => read_params(object).map(Self::$task),)*
                }
            }

            /// Checks the combination of fields in a manually constructed plan.
            pub fn validate(&self) -> Result<(), &'static str> {
                match self {
                    $(Self::$task(params) => params.validate(),)*
                }
            }

            /// Returns the parameter object to serialize for MaaCore.
            pub fn build<'a>(&'a self, context: crate::TaskContext<'a>) -> impl serde::Serialize + 'a {
                struct CoreParams<'a>(&'a TaskParams, crate::TaskContext<'a>);

                impl serde::Serialize for CoreParams<'_> {
                    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                        match self.0 {
                            $(TaskParams::$task(params) => params.build(self.1).serialize(serializer),)*
                        }
                    }
                }

                CoreParams(self, context)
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
                Box<crate::TaskTemplate<C, $module::TemplateParams, $module::Inputs>>),)*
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
                resolver: &mut maa_question::Resolver<'_>,
                config_dir: &std::path::Path,
                is_met: impl FnMut(&C) -> Result<bool, crate::template::BoxError>,
                answered: impl FnMut(&str, Option<&str>),
            ) -> Result<Option<(crate::TaskParams, Vec<usize>)>, crate::ResolveError> {
                match self {
                    $(Self::$task(task) => task.resolve(resolver, config_dir, is_met, answered),)*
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
