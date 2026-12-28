use std::{borrow::Cow, io};

use serde::Deserialize;

/// A secret value or the source from which to obtain it, used only when needed.
#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Clone, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(
    untagged,
    deny_unknown_fields,
    expecting = "expected a bool, a string, `{ env = \"NAME\" }` or `{ cmd = [\"program\", \"arg\"] }`"
)]
pub enum Secret {
    /// Ask the user for the secret (`true`), or leave it unset (`false`).
    Prompt(bool),
    /// The secret itself.
    Plain(String),
    /// Read the secret from an environment variable.
    Env { env: String },
    /// Run a command and read the secret from its standard output.
    Command { cmd: Vec<String> },
}

impl Default for Secret {
    fn default() -> Self {
        Self::Prompt(false)
    }
}

/// An error that prevents a secret from being obtained.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "Failed to get {description} from user input: No default value available in batch mode"
    )]
    PromptBatch { description: &'static str },
    #[error("Failed to get {description} from user input")]
    PromptIo {
        description: &'static str,
        #[source]
        source: io::Error,
    },
    #[error("Failed to get {description} from environment variable")]
    Env {
        description: &'static str,
        #[source]
        source: std::env::VarError,
    },
    #[error("Failed to get {description} from command: command is empty")]
    EmptyCommand { description: &'static str },
    #[error("Failed to get {description} from command")]
    CommandIo {
        description: &'static str,
        #[source]
        source: io::Error,
    },
    #[error("Failed to execute command {cmd:?}: {stderr}")]
    CommandFailed { cmd: Vec<String>, stderr: String },
}

fn prompt_secret(description: &'static str, batch: bool) -> Result<String, Error> {
    if batch {
        return Err(Error::PromptBatch { description });
    }
    let prompt = format!("Please input {description}: ");
    read_nonempty(|| rpassword::prompt_password(&prompt)).map_err(|source| Error::PromptIo {
        description,
        source,
    })
}

impl Secret {
    /// Returns the secret value, or `None` when it is not set.
    ///
    /// # Errors
    ///
    /// Fails if the value cannot be read from the user, the environment or a command.
    pub fn get_with_desc(
        &self,
        description: &'static str,
        batch: bool,
    ) -> Result<Option<Cow<'_, str>>, Error> {
        fn some_owned(value: String) -> Option<Cow<'static, str>> {
            Some(Cow::Owned(value))
        }

        match self {
            Secret::Prompt(false) => Ok(None),
            Secret::Prompt(true) => prompt_secret(description, batch).map(some_owned),
            Secret::Plain(value) => Ok(Some(Cow::Borrowed(value))),
            Secret::Env { env } => {
                std::env::var(env)
                    .map(some_owned)
                    .map_err(|source| Error::Env {
                        description,
                        source,
                    })
            }
            Secret::Command { cmd } => {
                let Some((program, args)) = cmd.split_first() else {
                    return Err(Error::EmptyCommand { description });
                };

                let output = std::process::Command::new(program)
                    .args(args)
                    .output()
                    .map_err(|source| Error::CommandIo {
                        description,
                        source,
                    })?;
                if output.status.success() {
                    let secret =
                        std::str::from_utf8(&output.stdout).map_err(|e| Error::CommandIo {
                            description,
                            source: io::Error::new(io::ErrorKind::InvalidData, e),
                        })?;
                    Ok(some_owned(secret.trim().to_owned()))
                } else {
                    let stderr = String::from_utf8(output.stderr).unwrap_or_default();
                    Err(Error::CommandFailed {
                        cmd: cmd.clone(),
                        stderr,
                    })
                }
            }
        }
    }
}

fn read_nonempty(mut read: impl FnMut() -> io::Result<String>) -> io::Result<String> {
    loop {
        let secret = read()?;
        if !secret.is_empty() {
            return Ok(secret);
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn deserialize_accepts_bool_string_and_single_key_map() {
        for (json, expected) in [
            ("true", Some(Secret::Prompt(true))),
            ("false", Some(Secret::Prompt(false))),
            (r#""secret""#, Some(Secret::Plain("secret".into()))),
            (
                r#"{"env":"TOKEN"}"#,
                Some(Secret::Env {
                    env: "TOKEN".into(),
                }),
            ),
            (
                r#"{"cmd":["pass","show"]}"#,
                Some(Secret::Command {
                    cmd: vec!["pass".into(), "show".into()],
                }),
            ),
            ("{}", None),
            (r#"{"foo":"x"}"#, None),
            (r#"{"cmd":["get"],"env":"B"}"#, None),
            (r#"{"env":"B","extra":1}"#, None),
            ("0", None),
            (r#"{"env":123}"#, None),
        ] {
            let parsed: Result<Secret, _> = serde_json::from_str(json);
            if let Some(expected) = expected {
                assert_eq!(parsed.unwrap(), expected, "json: {json}");
            } else {
                assert!(parsed.is_err(), "json: {json}");
            }
        }
    }

    #[test]
    fn non_command_secret_resolution() {
        assert_eq!(
            Secret::Prompt(false).get_with_desc("token", true).unwrap(),
            None
        );
        assert_eq!(
            Secret::Plain("secret".into())
                .get_with_desc("token", true)
                .unwrap(),
            Some(Cow::Borrowed("secret"))
        );
        let error = Secret::Prompt(true)
            .get_with_desc("token", true)
            .unwrap_err();
        assert!(matches!(error, Error::PromptBatch { .. }));
        assert_eq!(
            error.to_string(),
            "Failed to get token from user input: No default value available in batch mode"
        );
    }

    #[test]
    fn environment_secret_requires_existing_variable() {
        const ENV_NAME: &str = "MAA_TEST_SECRET_UNIT";
        // SAFETY: single test owns this unique variable name.
        unsafe { std::env::remove_var(ENV_NAME) };
        let secret = Secret::Env {
            env: ENV_NAME.into(),
        };
        assert!(secret.get_with_desc("token", true).is_err());

        // SAFETY: single test owns this unique variable name.
        unsafe { std::env::set_var(ENV_NAME, "secret") };
        let resolved = secret.get_with_desc("token", true).unwrap();
        // SAFETY: single test owns this unique variable name.
        unsafe { std::env::remove_var(ENV_NAME) };
        assert_eq!(resolved.as_deref(), Some("secret"));
    }

    #[test]
    fn prompt_input_skips_empty_lines_and_stops_on_error() {
        let mut inputs = ["", " secret "].into_iter();
        let secret = read_nonempty(|| {
            Ok(inputs
                .next()
                .ok_or(io::ErrorKind::UnexpectedEof)?
                .to_owned())
        })
        .unwrap();
        assert_eq!(secret, " secret ");

        for kind in [io::ErrorKind::Interrupted, io::ErrorKind::UnexpectedEof] {
            let mut calls = 0;
            let result = read_nonempty(|| {
                calls += 1;
                Err(kind.into())
            });
            assert!(matches!(result, Err(e) if e.kind() == kind));
            assert_eq!(calls, 1);
        }
    }

    enum Expected {
        Output(&'static str),
        Message(&'static str),
        IoKind(io::ErrorKind),
    }

    #[test]
    fn command_resolution_success_empty_and_missing_program() {
        #[cfg(windows)]
        let echo = vec![
            "cmd".to_string(),
            "/c".to_string(),
            "echo secret".to_string(),
        ];
        #[cfg(not(windows))]
        let echo = vec!["echo".to_string(), "secret".to_string()];

        for (cmd, expected) in [
            (echo, Expected::Output("secret")),
            (Vec::new(), Expected::Message("command is empty")),
            (
                vec!["missing-program".into()],
                Expected::IoKind(io::ErrorKind::NotFound),
            ),
        ] {
            let secret = Secret::Command { cmd };
            let result = secret.get_with_desc("token", true);
            match expected {
                Expected::Output(value) => assert_eq!(result.unwrap().as_deref(), Some(value)),
                Expected::Message(part) => assert!(result.unwrap_err().to_string().contains(part)),
                Expected::IoKind(kind) => {
                    let error = match result.unwrap_err() {
                        Error::CommandIo { source, .. } => source,
                        error => panic!("expected command I/O error, got {error}"),
                    };
                    assert_eq!(error.kind(), kind);
                }
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn command_resolution_reports_stderr_and_invalid_utf8() {
        for (script, expected) in [
            ("echo boom >&2; exit 1", Expected::Message("boom")),
            (
                "printf '\\377'",
                Expected::IoKind(io::ErrorKind::InvalidData),
            ),
        ] {
            let cmd = vec!["sh".to_string(), "-c".to_string(), script.to_string()];
            let secret = Secret::Command { cmd };
            let result = secret.get_with_desc("token", true);
            match expected {
                Expected::Message(part) => assert!(result.unwrap_err().to_string().contains(part)),
                Expected::IoKind(kind) => {
                    let error = match result.unwrap_err() {
                        Error::CommandIo { source, .. } => source,
                        error => panic!("expected command I/O error, got {error}"),
                    };
                    assert_eq!(error.kind(), kind);
                }
                Expected::Output(_) => unreachable!(),
            }
        }
    }
}
