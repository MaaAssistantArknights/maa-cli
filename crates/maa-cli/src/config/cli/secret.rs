use std::{borrow::Cow, io};

use anyhow::{Context, anyhow, ensure};
use serde::Deserialize;

#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Clone, Default)]
pub enum Secret {
    #[default]
    None,
    Prompt,
    Plain(String),
    Env(String),
    Command(Vec<String>),
}

impl<'de> Deserialize<'de> for Secret {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::de::Deserializer<'de>,
    {
        enum SecretField {
            Cmd,
            Env,
        }

        impl<'de> serde::Deserialize<'de> for SecretField {
            fn deserialize<D>(deserializer: D) -> Result<SecretField, D::Error>
            where
                D: serde::de::Deserializer<'de>,
            {
                struct SecretFieldVisitor;

                impl serde::de::Visitor<'_> for SecretFieldVisitor {
                    type Value = SecretField;

                    fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                        formatter.write_str("`cmd` or `env`")
                    }

                    fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
                    where
                        E: serde::de::Error,
                    {
                        match value {
                            "cmd" => Ok(SecretField::Cmd),
                            "env" => Ok(SecretField::Env),
                            _ => Err(serde::de::Error::unknown_field(value, &["cmd", "env"])),
                        }
                    }
                }

                deserializer.deserialize_identifier(SecretFieldVisitor)
            }
        }

        struct SecretVisitor;

        impl<'de> serde::de::Visitor<'de> for SecretVisitor {
            type Value = Secret;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a valid secret, which must be a bool, string, or map")
            }

            fn visit_bool<E>(self, value: bool) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                if value {
                    Ok(Secret::Prompt)
                } else {
                    Ok(Secret::None)
                }
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(Secret::Plain(value.to_owned()))
            }

            fn visit_string<E>(self, value: String) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(Secret::Plain(value))
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::MapAccess<'de>,
            {
                let secret = match map.next_key::<SecretField>()? {
                    Some(SecretField::Cmd) => Secret::Command(map.next_value()?),
                    Some(SecretField::Env) => Secret::Env(map.next_value()?),
                    None => return Err(serde::de::Error::custom("empty map")),
                };

                if map.next_key::<SecretField>()?.is_some() {
                    return Err(serde::de::Error::custom(
                        "expected a map with a single key-value pair",
                    ));
                }

                Ok(secret)
            }
        }

        deserializer.deserialize_any(SecretVisitor)
    }
}

fn prompt_secret(description: &str, batch: bool) -> anyhow::Result<String> {
    ensure!(!batch, "No default value available in batch mode");
    let prompt = format!("Please input {description}: ");
    Ok(read_nonempty(|| rpassword::prompt_password(&prompt))?)
}

fn read_nonempty(mut read: impl FnMut() -> io::Result<String>) -> io::Result<String> {
    loop {
        let secret = read()?;
        if !secret.is_empty() {
            return Ok(secret);
        }
    }
}

impl Secret {
    pub fn get_with_desc(
        &self,
        description: &'static str,
        batch: bool,
    ) -> anyhow::Result<Option<Cow<'_, str>>> {
        fn some_owned(value: String) -> Option<Cow<'static, str>> {
            Some(Cow::Owned(value))
        }

        match self {
            Secret::None => Ok(None),
            Secret::Prompt => prompt_secret(description, batch)
                .map(some_owned)
                .with_context(|| format!("Failed to get {description} from user input")),
            Secret::Plain(value) => Ok(Some(Cow::Borrowed(value))),
            Secret::Env(name) => std::env::var(name)
                .map(some_owned)
                .with_context(|| format!("Failed to get {description} from environment variable")),
            Secret::Command(cmd) => {
                let Some((program, args)) = cmd.split_first() else {
                    anyhow::bail!("Failed to get {description} from command: command is empty");
                };

                let output = std::process::Command::new(program).args(args).output()?;
                if output.status.success() {
                    let secret = std::str::from_utf8(&output.stdout)
                        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
                    Ok(some_owned(secret.trim().to_owned()))
                } else {
                    let stderr = String::from_utf8(output.stderr).unwrap_or_default();
                    Err(anyhow!("Failed to execute command {cmd:?}: {stderr}"))
                }
            }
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
            ("true", Some(Secret::Prompt)),
            ("false", Some(Secret::None)),
            (r#""secret""#, Some(Secret::Plain("secret".into()))),
            (r#"{"env":"TOKEN"}"#, Some(Secret::Env("TOKEN".into()))),
            (
                r#"{"cmd":["pass","show"]}"#,
                Some(Secret::Command(vec!["pass".into(), "show".into()])),
            ),
            ("{}", None),
            (r#"{"foo":"x"}"#, None),
            (r#"{"cmd":["get"],"env":"B"}"#, None),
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
        assert_eq!(Secret::None.get_with_desc("token", true).unwrap(), None);
        assert_eq!(
            Secret::Plain("secret".into())
                .get_with_desc("token", true)
                .unwrap(),
            Some(Cow::Borrowed("secret"))
        );
        let error = Secret::Prompt.get_with_desc("token", true).unwrap_err();
        assert_eq!(
            error.root_cause().to_string(),
            "No default value available in batch mode"
        );
    }

    #[test]
    fn environment_secret_requires_existing_variable() {
        const ENV_NAME: &str = "MAA_TEST_SECRET_UNIT";
        // SAFETY: single test owns this unique variable name.
        unsafe { std::env::remove_var(ENV_NAME) };
        let secret = Secret::Env(ENV_NAME.into());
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
            let secret = Secret::Command(cmd);
            let result = secret.get_with_desc("token", true);
            match expected {
                Expected::Output(value) => assert_eq!(result.unwrap().as_deref(), Some(value)),
                Expected::Message(part) => assert!(result.unwrap_err().to_string().contains(part)),
                Expected::IoKind(kind) => {
                    let error: io::Error = result.unwrap_err().downcast().unwrap();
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
            let secret = Secret::Command(cmd);
            let result = secret.get_with_desc("token", true);
            match expected {
                Expected::Message(part) => assert!(result.unwrap_err().to_string().contains(part)),
                Expected::IoKind(kind) => {
                    let error: io::Error = result.unwrap_err().downcast().unwrap();
                    assert_eq!(error.kind(), kind);
                }
                Expected::Output(_) => unreachable!(),
            }
        }
    }
}
