use std::path::PathBuf;

use serde::Deserialize;

use super::secret::Secret;

/// Resource section of `cli.toml`.
#[cfg_attr(test, derive(Debug, PartialEq))]
#[cfg_attr(
    any(test, feature = "schema"),
    derive(schemars::JsonSchema),
    schemars(with = "RawResourceConfig")
)]
#[derive(Deserialize, Default, Clone)]
#[serde(try_from = "RawResourceConfig")]
pub struct Config {
    auto_update: bool,
    warn_on_update_failure: bool,
    source: ResourceSource,
}

#[derive(Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[cfg_attr(
    any(test, feature = "schema"),
    schemars(transform = crate::schema::single_resource_source)
)]
#[serde(deny_unknown_fields)]
struct RawResourceConfig {
    #[serde(default)]
    auto_update: bool,
    #[serde(default)]
    warn_on_update_failure: bool,
    backend: Option<GitBackend>,
    remote: Option<Remote>,
    source: Option<ResourceSource>,
}

impl TryFrom<RawResourceConfig> for Config {
    type Error = &'static str;

    fn try_from(raw: RawResourceConfig) -> Result<Self, Self::Error> {
        if raw.source.is_some() && (raw.backend.is_some() || raw.remote.is_some()) {
            return Err(
                "resource.source cannot be mixed with legacy resource.backend/resource.remote",
            );
        }
        let source = raw.source.unwrap_or_else(|| {
            ResourceSource::Git(GitConfig {
                backend: raw.backend.unwrap_or_default(),
                remote: raw.remote.unwrap_or_default(),
            })
        });
        Ok(Self {
            auto_update: raw.auto_update,
            warn_on_update_failure: raw.warn_on_update_failure,
            source,
        })
    }
}

impl Config {
    pub fn auto_update(&self) -> bool {
        self.auto_update
    }

    pub fn warn_on_update_failure(&self) -> bool {
        self.warn_on_update_failure
    }

    pub fn source(&self) -> &ResourceSource {
        &self.source
    }
}

/// Source of the game resources.
#[cfg_attr(test, derive(Debug, PartialEq))]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[derive(Deserialize, Clone)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ResourceSource {
    Git(GitConfig),
    MirrorChyan(MirrorChyanConfig),
}

impl Default for ResourceSource {
    fn default() -> Self {
        Self::Git(GitConfig::default())
    }
}

/// Git source of the resources.
#[cfg_attr(test, derive(Debug, PartialEq))]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[derive(Deserialize, Default, Clone)]
pub struct GitConfig {
    #[serde(default)]
    pub backend: GitBackend,
    #[serde(flatten)]
    pub remote: Remote,
}

/// Source of resources from `MirrorChyan`.
#[cfg_attr(test, derive(Debug, PartialEq))]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[derive(Deserialize, Clone)]
pub struct MirrorChyanConfig {
    pub cdk: Secret,
    #[serde(default = "default_mirror_check_interval")]
    pub check_interval: u64,
}

fn default_mirror_check_interval() -> u64 {
    600
}

/// Git implementation used to fetch resources.
#[cfg_attr(test, derive(Debug, PartialEq))]
#[cfg_attr(
    any(test, feature = "schema"),
    derive(schemars::JsonSchema),
    schemars(schema_with = "backend_schema")
)]
#[derive(Deserialize, Default, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
pub enum GitBackend {
    #[default]
    Git,
    #[serde(alias = "libgit2")]
    Gix,
}

#[cfg(any(test, feature = "schema"))]
fn backend_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "string",
        "enum": ["git", "gix", "libgit2"],
    })
}

/// Remote Git repository of the resources.
#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Deserialize, Clone)]
#[serde(from = "RawRemote")]
#[cfg_attr(
    any(test, feature = "schema"),
    derive(schemars::JsonSchema),
    schemars(with = "RawRemote")
)]
pub struct Remote {
    /// URL to resource repository
    url: String,
    /// Branch of resource repository
    branch: Option<String>,
    /// Certificate to access resource repository
    certificate: Option<Certificate>,
}

#[derive(Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
struct RawRemote {
    #[serde(default = "default_url")]
    url: String,
    #[serde(default)]
    branch: Option<String>,
    #[serde(default)]
    use_ssh_agent: bool,
    #[serde(default)]
    ssh_key: Option<PathBuf>,
    #[serde(default)]
    passphrase: Secret,
}

impl From<RawRemote> for Remote {
    fn from(helper: RawRemote) -> Self {
        let certificate = match (helper.use_ssh_agent, helper.ssh_key, helper.passphrase) {
            (true, None, _) => Some(Certificate::SshAgent),
            (true, Some(_), _) => {
                log::warn!("Using ssh-agent to fetch certificate, no need to specify ssh_key");
                Some(Certificate::SshAgent)
            }
            (false, Some(path), passphrase) => Some(Certificate::SshKey { path, passphrase }),
            (false, None, _) => None,
        };

        Remote {
            url: helper.url,
            branch: helper.branch,
            certificate,
        }
    }
}

impl Default for Remote {
    fn default() -> Self {
        Self {
            url: default_url(),
            branch: None,
            certificate: None,
        }
    }
}

fn default_url() -> String {
    String::from("https://github.com/MaaAssistantArknights/MaaResource.git")
}

/// Certificate used to authenticate to the resource repository.
#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Clone)]
pub enum Certificate {
    /// Use certificate from ssh-agent
    SshAgent,
    /// Use given private key as certificate
    ///
    /// OpenSSH asks for the passphrase of an encrypted key, so it does not work without a terminal.
    /// Use ssh-agent in this case.
    SshKey { path: PathBuf, passphrase: Secret },
}

impl Remote {
    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn branch(&self) -> Option<&str> {
        self.branch.as_deref()
    }

    pub fn certificate(&self) -> Option<&Certificate> {
        self.certificate.as_ref()
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
pub mod tests {
    use super::*;

    pub fn example_config() -> Config {
        Config {
            auto_update: true,
            warn_on_update_failure: true,
            source: ResourceSource::Git(GitConfig {
                backend: GitBackend::Git,
                remote: Remote {
                    url: String::from("https://github.com/MaaAssistantArknights/MaaResource.git"),
                    branch: Some(String::from("main")),
                    certificate: None,
                },
            }),
        }
    }

    fn git(config: &Config) -> &GitConfig {
        match config.source() {
            ResourceSource::Git(git) => git,
            ResourceSource::MirrorChyan(_) => panic!("expected Git backend"),
        }
    }

    fn git_config(remote: Remote) -> Config {
        Config {
            auto_update: false,
            warn_on_update_failure: false,
            source: ResourceSource::Git(GitConfig {
                backend: GitBackend::Git,
                remote,
            }),
        }
    }

    #[test]
    fn source_spellings_and_defaults() {
        let default_remote = Remote::default();
        for (toml, expected) in [
            ("", git_config(default_remote.clone())),
            ("[source]\ntype = 'git'", git_config(default_remote.clone())),
            (
                "auto_update = true\nwarn_on_update_failure = true",
                Config {
                    auto_update: true,
                    warn_on_update_failure: true,
                    ..git_config(default_remote.clone())
                },
            ),
            (
                "auto_update = true\nwarn_on_update_failure = true\n[source]\ntype = 'git'",
                Config {
                    auto_update: true,
                    warn_on_update_failure: true,
                    ..git_config(default_remote.clone())
                },
            ),
        ] {
            assert_eq!(
                toml::from_str::<Config>(toml).unwrap(),
                expected,
                "toml: {toml}"
            );
        }

        for (toml, cdk, check_interval) in [
            (
                "[source]\ntype = 'mirrorchyan'\ncdk = false",
                Secret::Prompt(false),
                600,
            ),
            (
                "[source]\ntype = 'mirrorchyan'\ncdk = 'my-token'",
                Secret::Plain("my-token".into()),
                600,
            ),
            (
                "[source]\ntype = 'mirrorchyan'\ncdk = false\ncheck_interval = 0",
                Secret::Prompt(false),
                0,
            ),
        ] {
            let config: Config = toml::from_str(toml).unwrap();
            let ResourceSource::MirrorChyan(mirror) = config.source() else {
                panic!("expected MirrorChyan source, toml: {toml}");
            };
            assert_eq!(mirror.cdk, cdk, "toml: {toml}");
            assert_eq!(mirror.check_interval, check_interval, "toml: {toml}");
        }
        assert!(!toml::from_str::<Config>("").unwrap().auto_update());
    }

    #[test]
    fn legacy_and_new_git_formats_are_equivalent() {
        let remote = r#"
            url = "git@example.org:custom/resources.git"
            branch = "custom"
            ssh_key = "~/.ssh/test-key"
            passphrase = "secret"
        "#;
        let expected = git_config(Remote {
            url: "git@example.org:custom/resources.git".into(),
            branch: Some("custom".into()),
            certificate: Some(Certificate::SshKey {
                path: "~/.ssh/test-key".into(),
                passphrase: Secret::Plain("secret".into()),
            }),
        });
        for (legacy, new) in [
            (
                format!("backend = 'git'\n[remote]\n{remote}"),
                format!("[source]\ntype = 'git'\nbackend = 'git'\n{remote}"),
            ),
            (
                format!("backend = 'git'\n[remote]\n{remote}"),
                format!("[source]\ntype = 'git'\n{remote}"),
            ),
        ] {
            let legacy: Config = toml::from_str(&legacy).unwrap();
            let new: Config = toml::from_str(&new).unwrap();
            assert_eq!(legacy, expected);
            assert_eq!(new, expected);
        }

        for (legacy, new) in [
            (
                "backend = 'libgit2'\n[remote]\nbranch = 'main'",
                "[source]\ntype = 'git'\nbackend = 'libgit2'\nbranch = 'main'",
            ),
            (
                "backend = 'libgit2'\n[remote]\nbranch = 'main'",
                "[source]\ntype = 'git'\nbackend = 'gix'\nbranch = 'main'",
            ),
        ] {
            let legacy: Config = toml::from_str(legacy).unwrap();
            let new: Config = toml::from_str(new).unwrap();
            assert_eq!(legacy, new);
            assert_eq!(git(&new).backend, GitBackend::Gix);
            assert_eq!(git(&new).remote.branch(), Some("main"));
        }
    }

    #[test]
    fn remote_certificate_selection_rules() {
        for (toml, remote) in [
            ("", Remote::default()),
            (
                "url = 'http://git.com/MaaMirror/Resource.git'\nbranch = 'main'",
                Remote {
                    url: "http://git.com/MaaMirror/Resource.git".into(),
                    branch: Some("main".into()),
                    certificate: None,
                },
            ),
            ("use_ssh_agent = true", Remote {
                certificate: Some(Certificate::SshAgent),
                ..Remote::default()
            }),
            (
                "use_ssh_agent = true\nssh_key = '~/.ssh/id_ed25519'",
                Remote {
                    certificate: Some(Certificate::SshAgent),
                    ..Remote::default()
                },
            ),
            ("use_ssh_agent = false", Remote::default()),
            ("ssh_key = '~/.ssh/id_ed25519'", Remote {
                certificate: Some(Certificate::SshKey {
                    path: PathBuf::from("~/.ssh/id_ed25519"),
                    passphrase: Secret::Prompt(false),
                }),
                ..Remote::default()
            }),
            (
                "ssh_key = '~/.ssh/id_ed25519'\npassphrase = 'password'",
                Remote {
                    certificate: Some(Certificate::SshKey {
                        path: PathBuf::from("~/.ssh/id_ed25519"),
                        passphrase: Secret::Plain("password".into()),
                    }),
                    ..Remote::default()
                },
            ),
        ] {
            assert_eq!(
                toml::from_str::<Remote>(toml).unwrap(),
                remote,
                "toml: {toml}"
            );
        }
    }

    #[test]
    fn conflicting_or_invalid_config_is_rejected() {
        for source in ["type = 'git'", "type = 'mirrorchyan'\ncdk = false"] {
            for legacy in ["backend = 'git'\n", "[remote]\n"] {
                let toml = format!("{legacy}[source]\n{source}");
                let error = toml::from_str::<Config>(&toml).unwrap_err();
                assert!(
                    error.to_string().contains("cannot be mixed"),
                    "toml: {toml}, error: {error}"
                );
            }
        }
        for toml in [
            "[source]\n",
            "[source]\ntype = 'unknown'",
            "[source]\ntype = 'mirrorchyan'",
            "unknown_option = true",
        ] {
            assert!(toml::from_str::<Config>(toml).is_err(), "toml: {toml}");
        }
    }
}
