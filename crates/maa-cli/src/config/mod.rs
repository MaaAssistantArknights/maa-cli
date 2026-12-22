use std::{
    fs::{self, File},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use maa_task_params_v1::{map::StringMap, primitive::MAAPrimitive};
use serde_json::Value;

// Raw v1 files contain literals only. Never interpret input-shaped data during conversion or
// overlay loading.
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(untagged)]
enum ConfigValue {
    Array(Vec<Self>),
    Object(StringMap<Self>),
    Primitive(MAAPrimitive),
}

impl From<ConfigValue> for Value {
    fn from(value: ConfigValue) -> Self {
        match value {
            ConfigValue::Primitive(value) => value.into(),
            ConfigValue::Array(items) => Self::Array(items.into_iter().map(Self::from).collect()),
            ConfigValue::Object(fields) => Self::Object(
                fields
                    .into_iter()
                    .map(|(key, item)| (key, Self::from(item)))
                    .collect(),
            ),
        }
    }
}

pub(crate) fn load_overlay(path: impl AsRef<Path>) -> Result<Value> {
    let fields = StringMap::<ConfigValue>::find_file_or_default(path)?;
    Ok(ConfigValue::Object(fields).into())
}

fn file_not_found(path: impl AsRef<Path>) -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::NotFound,
        path.as_ref()
            .to_str()
            .map_or("File not found".to_owned(), |s| {
                format!("File not found: {s}")
            }),
    )
}

const SUPPORTED_EXTENSION: [&str; 4] = ["json", "yaml", "yml", "toml"];

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Filetype {
    #[clap(alias = "j")]
    Json,
    #[clap(alias = "y")]
    Yaml,
    #[clap(alias = "t")]
    Toml,
}

impl Filetype {
    pub(crate) fn is_valid_file(path: impl AsRef<Path>) -> bool {
        Self::parse_filetype(path).is_some()
    }

    fn parse_filetype(path: impl AsRef<Path>) -> Option<Self> {
        path.as_ref()
            .extension()
            .and_then(|ext| ext.to_str())
            .and_then(Self::parse_extension)
    }

    fn parse_extension(ext: &str) -> Option<Self> {
        match ext.to_lowercase().as_ref() {
            "json" => Some(Filetype::Json),
            "yaml" | "yml" => Some(Filetype::Yaml),
            "toml" => Some(Filetype::Toml),
            _ => None,
        }
    }

    fn read<T>(&self, path: impl AsRef<Path>) -> Result<T>
    where
        T: serde::de::DeserializeOwned,
    {
        use Filetype::*;
        Ok(match self {
            Json => serde_json::from_reader(File::open(path)?)?,
            Yaml => yaml_serde::from_reader(File::open(path)?)?,
            Toml => toml::from_str(&fs::read_to_string(path)?)?,
        })
    }

    fn write<T>(&self, path: &Path, value: &T) -> Result<()>
    where
        T: serde::Serialize,
    {
        maa_atomic_fs::write_with(path, |file| self.write_to(file, value))
    }

    fn write_to<W, T>(&self, mut writer: W, value: &T) -> Result<()>
    where
        W: std::io::Write,
        T: serde::Serialize,
    {
        use Filetype::*;
        match self {
            Json => serde_json::to_writer_pretty(writer, value)?,
            Yaml => yaml_serde::to_writer(writer, value)?,
            Toml => writer.write_all(toml::to_string_pretty(value)?.as_bytes())?,
        }
        Ok(())
    }

    fn to_str(self) -> &'static str {
        use Filetype::*;
        match self {
            Json => "json",
            Yaml => "yaml",
            Toml => "toml",
        }
    }
}

pub trait FromFile: Sized + serde::de::DeserializeOwned {
    fn from_file(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if path.exists() {
            Filetype::parse_filetype(path)
                .with_context(|| format!("Unsupported or unknown filetype: {}", path.display()))?
                .read(path)
        } else {
            Err(file_not_found(path).into())
        }
    }
}

impl<T> FromFile for T where T: serde::de::DeserializeOwned {}

/// Find a file with a supported extension. The extension of the given path is ignored.
pub(crate) fn find_config_file(path: impl AsRef<Path>) -> Option<PathBuf> {
    SUPPORTED_EXTENSION
        .iter()
        .map(|extension| path.as_ref().with_extension(extension))
        .find(|path| path.exists())
}

pub trait FindFile: FromFile {
    /// Find file with supported extension and deserialize it.
    ///
    /// The file should not have extension. If it has extension, it will be ignored.
    /// If file not found, return Ok(None).
    fn find_file_or_none(path: impl AsRef<Path>) -> Result<Option<Self>> {
        find_config_file(path).map(Self::from_file).transpose()
    }
    /// Find file with supported extension and deserialize it.
    ///
    /// The file should not have extension. If it has extension, it will be ignored.
    /// Return error if file not found.
    fn find_file(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        Self::find_file_or_none(path)?.ok_or_else(|| file_not_found(path).into())
    }
}

pub trait FindFileOrDefault: FromFile + Default {
    fn find_file_or_default(path: impl AsRef<Path>) -> Result<Self> {
        Self::find_file_or_none(path).map(|opt| opt.unwrap_or_default())
    }
}

impl<T> FindFile for T where T: FromFile {}

impl<T> FindFileOrDefault for T where T: FromFile + Default {}

pub fn convert(file: &Path, out: Option<&Path>, ft: Option<Filetype>) -> Result<()> {
    use maa_dirs::Ensure;

    let ft = ft.or_else(|| {
        out.and_then(|path| path.extension())
            .and_then(|ext| ext.to_str())
            .and_then(Filetype::parse_extension)
    });

    let value = ConfigValue::from_file(file)?;

    let Some(format) = ft else {
        bail!("Format not given")
    };

    if let Some(file) = out {
        let file = file.with_extension(format.to_str());
        if let Some(dir) = file.parent() {
            dir.ensure()?;
        }
        format
            .write(&file, &value)
            .with_context(|| format!("Failed to write converted file {}", file.display()))
    } else {
        format.write_to(std::io::stdout().lock(), &value)
    }
}

pub mod import;

pub mod migrate;

pub mod asst;

pub mod cli;

pub mod task;

pub mod init;

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    #[test]
    fn overlay_preserves_literals_and_rejects_invalid_values() -> anyhow::Result<()> {
        use serde_json::json;

        use super::{Filetype, load_overlay};

        let dir = tempfile::tempdir()?;
        let path = dir.path().join("fight");
        assert_eq!(load_overlay(&path)?, json!({}));

        let file = path.with_extension("json");
        let data = json!({"stage": {"default": "1-7"}, "nested": [false, 0.1, 3]});
        Filetype::Json.write(&file, &data)?;
        assert_eq!(load_overlay(&path)?, data);

        for invalid in [json!({"stage": null}), json!([])] {
            Filetype::Json.write(&file, &invalid)?;
            assert!(load_overlay(&path).is_err());
        }
        Ok(())
    }

    mod filetype {
        use maa_json_ext::object;

        use super::super::*;
        use crate::assert_matches;

        #[test]
        fn parse() {
            use Filetype::*;
            assert_matches!(Filetype::parse_filetype("test.toml"), Some(Toml));
            assert!(Filetype::parse_filetype("test").is_none());

            assert_matches!(Filetype::parse_extension("toml"), Some(Toml));
            assert_matches!(Filetype::parse_extension("yml"), Some(Yaml));
            assert_matches!(Filetype::parse_extension("yaml"), Some(Yaml));
            assert_matches!(Filetype::parse_extension("json"), Some(Json));
            assert!(Filetype::parse_extension("txt").is_none());

            assert_eq!(Toml.to_str(), "toml");
            assert_eq!(Yaml.to_str(), "yaml");
            assert_eq!(Json.to_str(), "json");
        }

        #[test]
        fn write() {
            use Filetype::*;

            let dir = tempfile::tempdir().unwrap();
            let test_file = dir.path().join("test");

            let value = object!("z" => 1, "a" => "test", "m" => false);

            let test_json = test_file.with_extension("json");
            Json.write(&test_json, &value).unwrap();
            assert_eq!(Value::from_file(&test_json).unwrap(), value);

            let test_yaml = test_file.with_extension("yaml");
            Yaml.write(&test_yaml, &value).unwrap();
            assert_eq!(Value::from_file(&test_yaml).unwrap(), value);

            let test_toml = test_file.with_extension("toml");
            Toml.write(&test_toml, &value).unwrap();
            assert_eq!(Value::from_file(&test_toml).unwrap(), value);
        }

        #[test]
        fn yaml_errors() {
            struct FailingWriter;

            impl std::io::Write for FailingWriter {
                fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                    Err(std::io::Error::other("write failed"))
                }

                fn flush(&mut self) -> std::io::Result<()> {
                    Ok(())
                }
            }

            let dir = tempfile::tempdir().unwrap();
            let missing = dir.path().join("missing.yaml");
            assert!(Filetype::Yaml.read::<Value>(&missing).is_err());

            let invalid = dir.path().join("invalid.yaml");
            fs::write(&invalid, "a: [unclosed").unwrap();
            assert!(Filetype::Yaml.read::<Value>(&invalid).is_err());

            let value = object!("a" => 1);
            assert!(Filetype::Yaml.write_to(FailingWriter, &value).is_err());
        }
    }

    mod find_file {
        use serde::Deserialize;

        use super::super::*;

        #[derive(Deserialize, PartialEq, Debug, Default)]
        struct TestConfig {
            a: i32,
            b: String,
        }

        #[test]
        fn not_found() {
            let dir = tempfile::tempdir().unwrap();
            let non_exist = dir.path().join("not_exist");
            assert!(TestConfig::find_file_or_none(&non_exist).unwrap().is_none());
            let err = TestConfig::find_file(&non_exist).unwrap_err();
            let io_err = err.downcast_ref::<std::io::Error>().unwrap();
            assert_eq!(io_err.kind(), std::io::ErrorKind::NotFound);
        }

        #[test]
        fn found() {
            let dir = tempfile::tempdir().unwrap();
            let test_file = dir.path().join("test");
            std::fs::write(test_file.with_extension("json"), r#"{"a": 1, "b": "test"}"#).unwrap();

            assert_eq!(TestConfig::find_file(&test_file).unwrap(), TestConfig {
                a: 1,
                b: "test".into()
            });
        }

        #[test]
        fn or_default() {
            let dir = tempfile::tempdir().unwrap();
            let test_file = dir.path().join("test");
            let non_exist = dir.path().join("not_exist");

            std::fs::write(test_file.with_extension("json"), r#"{"a": 1, "b": "test"}"#).unwrap();

            assert_eq!(
                TestConfig::find_file_or_default(&test_file).unwrap(),
                TestConfig {
                    a: 1,
                    b: "test".into()
                }
            );
            assert_eq!(
                TestConfig::find_file_or_default(&non_exist).unwrap(),
                TestConfig::default()
            );
        }
    }

    mod convert {
        use maa_json_ext::{MapOps, object};

        use super::super::*;

        #[test]
        fn basic() {
            use Filetype::*;

            let dir = tempfile::tempdir().unwrap();
            let input = dir.path().join("test.json");
            let toml = dir.path().join("test.toml");
            let yaml = dir.path().join("test.yaml");

            let value = object!("z" => 1, "a" => "test", "m" => false);
            Json.write(&input, &value).unwrap();

            super::super::convert(&input, None, Some(Json)).unwrap();
            super::super::convert(&input, Some(&toml), None).unwrap();
            super::super::convert(&input, Some(&toml), Some(Yaml)).unwrap();

            assert_eq!(Value::from_file(&toml).unwrap(), value);
            assert_eq!(Value::from_file(&yaml).unwrap(), value);
        }

        #[test]
        fn no_format_is_error() {
            let dir = tempfile::tempdir().unwrap();
            let input = dir.path().join("test.json");

            let value = object!("z" => 1);
            Filetype::Json.write(&input, &value).unwrap();

            assert!(super::super::convert(&input, None, None).is_err());
        }

        #[test]
        fn preserves_key_order() {
            let dir = tempfile::tempdir().unwrap();
            let input = dir.path().join("ordered.json");
            let yaml = dir.path().join("ordered.yaml");

            let value = object!(
                "z" => 1,
                "a" => object!("k2" => 2, "k1" => 1),
                "m" => 3,
            );
            Filetype::Json.write(&input, &value).unwrap();

            let input_value = Value::from_file(&input).unwrap();
            let keys: Vec<_> = input_value
                .as_map()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect();
            assert_eq!(keys, ["z", "a", "m"]);
            let inner_keys: Vec<_> = input_value
                .get("a")
                .unwrap()
                .as_map()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect();
            assert_eq!(inner_keys, ["k2", "k1"]);

            super::super::convert(&input, Some(&yaml), None).unwrap();

            assert_eq!(
                std::fs::read_to_string(&yaml).unwrap(),
                "z: 1\na:\n  k2: 2\n  k1: 1\nm: 3\n"
            );
        }
    }
}
