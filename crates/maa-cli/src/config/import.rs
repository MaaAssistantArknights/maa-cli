use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use maa_dirs::Ensure;

use super::{Filetype, SUPPORTED_EXTENSION, config_paths};
use crate::context::AppContext;

/// Represents the source of a configuration file to import
#[cfg_attr(test, derive(PartialEq))]
#[derive(Debug, Clone, Copy)]
enum ImportSource<'a> {
    /// A remote HTTP(S) URL
    Remote(&'a str),
    /// A local file path
    Local(&'a Path),
}

impl<'a> ImportSource<'a> {
    /// Parse a source string into an ImportSource
    fn from_str(src: &'a str) -> Result<Self> {
        let trimmed = src.trim();
        let parts = trimmed.split_once("://");

        match parts {
            Some((scheme, path)) => match scheme {
                "http" | "https" => Ok(ImportSource::Remote(trimmed)),
                "file" => {
                    // Handle file:// URLs properly on different platforms
                    // On Windows: file:///C:/path -> C:/path
                    // On Unix: file:///path -> /path
                    #[cfg(windows)]
                    let path = path.strip_prefix('/').unwrap_or(path);

                    Ok(ImportSource::Local(Path::new(path)))
                }
                s => bail!("unsupported URL scheme: `{s}`"),
            },
            None => Ok(ImportSource::Local(Path::new(trimmed))),
        }
    }

    fn filename(self) -> Result<&'a str> {
        match self {
            ImportSource::Remote(url) => {
                let url_path = url.split(['?', '#']).next().unwrap_or(url);
                url_path
                    .rsplit('/')
                    .next()
                    .filter(|s| !s.is_empty())
                    .context("Cannot extract filename from URL")
            }
            ImportSource::Local(path) => path
                .file_name()
                .and_then(|name| name.to_str())
                .context("Cannot extract filename from local path"),
        }
    }

    /// Copy the source to the target path
    async fn copy_to(self, target: &Path, cx: &AppContext) -> Result<()> {
        match self {
            ImportSource::Remote(url) => {
                let response = cx
                    .http()?
                    .get(url)
                    .send()
                    .await
                    .and_then(reqwest::Response::error_for_status)
                    .map_err(maa_installer::error::Error::from)?;
                let bytes = response
                    .bytes()
                    .await
                    .map_err(reqwest::Error::without_url)?;
                maa_atomic_fs::write(target, &bytes).with_context(|| {
                    format!("Failed to write imported file to {}", target.display())
                })
            }
            ImportSource::Local(path) => maa_atomic_fs::copy(path, target)
                .map(|_| ())
                .with_context(|| {
                    format!(
                        "Failed to copy file from {} to {}",
                        path.display(),
                        target.display()
                    )
                }),
        }
    }
}

/// Configuration type for import operations
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum ConfigType {
    /// CLI configuration file
    Cli,
    /// Assistant/Profile configuration
    Profile,
    /// Task configuration
    Task,
    /// Infrastructure configuration
    Infrast,
    /// Resource configuration
    Resource,
    /// Copilot configuration
    Copilot,
    /// SSSCopilot configuration
    SSSCopilot,
    /// ParadoxCopilot configuration
    ParadoxCopilot,
}

impl ConfigType {
    fn read_by_cli(self) -> bool {
        use ConfigType::*;
        matches!(self, Cli | Profile | Task)
    }

    fn config_dir(self, root: &Path) -> PathBuf {
        use ConfigType::*;
        match self {
            Cli => root.to_path_buf(),
            Profile => root.join("profiles"),
            Task => root.join("tasks"),
            Infrast => root.join("infrast"),
            Resource => root.join("resource"),
            Copilot => root.join("copilot"),
            SSSCopilot => root.join("ssscopilot"),
            ParadoxCopilot => root.join("paradoxcopilot"),
        }
    }

    fn validate_file(self, filename: &Path) -> Result<()> {
        if matches!(self, ConfigType::Cli)
            && filename
                .file_stem()
                .is_none_or(|s| s.to_str() != Some("cli"))
        {
            bail!("A CLI configuration file should be named as `cli`.")
        }

        if self.read_by_cli() && Filetype::parse_filetype(filename).is_none() {
            bail!(
                "File {} with unsupported extension: {}, supported extensions: {}",
                filename.display(),
                filename.extension().unwrap_or_default().to_string_lossy(),
                SUPPORTED_EXTENSION.join(", ")
            )
        }

        Ok(())
    }

    fn check_duplication(self, filename: &Path) -> bool {
        filename.exists()
            || (self.read_by_cli()
                && config_paths(&filename.with_extension("")).any(|p| p.exists()))
    }

    fn clear_duplicate(self, filename: &Path) -> std::io::Result<()> {
        if self.read_by_cli() {
            let target = fs::canonicalize(filename)?;
            for path in config_paths(&filename.with_extension("")) {
                // `x.JSON` and `x.json` can be the same file
                if path.exists() && fs::canonicalize(&path)? != target {
                    fs::remove_file(path)?;
                }
            }
        }
        Ok(())
    }
}

#[derive(clap::Args, Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub struct ImportOptions {
    /// The source of the configuration file to be imported
    ///
    /// This can be a local file path or a remote HTTP(S) URL.
    ///
    /// When importing from a URL, be sure to only use trusted sources. The file will be
    /// downloaded and placed in your configuration directory.
    ///
    /// If you are importing from a URL that does not have a clear filename in the path
    /// (e.g., a URL with query parameters), you should use the `--name` option to specify a
    /// filename for the imported configuration.
    ///
    /// When importing a local file that is a symbolic link, the contents of the target file
    /// will be copied, not the link itself.
    pub src: String,
    /// The desired name for the imported configuration file.
    ///
    /// If not specified, the filename will be derived from the source path or URL.
    /// This is particularly useful when importing from a URL that doesn't have a clear filename.
    #[arg(short, long)]
    pub name: Option<String>,
    /// Force the import operation even if a file with the same name already exists.
    ///
    /// For CLI-read configurations, this also applies to files with the same stem but a
    /// different extension.
    #[arg(short, long)]
    pub force: bool,
    /// The category of the configuration file, which determines its storage location and
    /// validation rules.
    #[arg(short = 't', long, default_value = "task")]
    pub config_type: ConfigType,
}

fn validate_filename(filename: &str) -> Result<()> {
    if matches!(filename, "." | "..") {
        bail!("Invalid filename: '.' and '..' are not allowed.");
    }
    if filename.contains('/')
        || filename.contains('\\')
        || (cfg!(windows) && filename.contains(':'))
    {
        bail!(
            "Invalid filename: path components are not allowed in '{}'; use a plain filename.",
            filename
        );
    }
    Ok(())
}

pub async fn import(cx: &AppContext, opts: ImportOptions) -> Result<()> {
    let ImportOptions {
        src,
        name,
        force,
        config_type,
    } = opts;

    // Parse the source
    let source = ImportSource::from_str(&src)?;

    // Determine the filename
    let filename = match name {
        Some(ref n) => n.as_str(),
        None => source.filename()?,
    };

    // Validate the filename
    validate_filename(filename)?;

    let file = Path::new(filename);

    // Validate the file for this config type
    config_type.validate_file(file)?;

    // Determine the target directory
    let target_dir = config_type.config_dir(cx.dirs().config());

    // Ensure directory exists
    target_dir.ensure()?;

    let dest = target_dir.join(file);

    // Check for duplicates
    if !force && config_type.check_duplication(&dest) {
        bail!(
            "Configuration file {} already exists, use --force to overwrite",
            dest.display()
        );
    }

    // Copy the file
    source.copy_to(&dest, cx).await?;

    // Clear duplicates if force is enabled
    if force {
        config_type.clear_duplicate(&dest)?;
    }

    Ok(())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::{ffi::OsStr, sync::OnceLock, thread};

    use super::*;

    async fn run(
        cx: &AppContext,
        src: impl AsRef<OsStr>,
        name: Option<&str>,
        force: bool,
        config_type: ConfigType,
    ) -> Result<()> {
        let opts = ImportOptions {
            src: src.as_ref().to_str().unwrap().to_owned(),
            name: name.map(str::to_owned),
            force,
            config_type,
        };
        import(cx, opts).await
    }

    #[test]
    fn parses_import_sources() {
        let cases = [
            (
                "  https://example.com/file.json  ",
                ImportSource::Remote("https://example.com/file.json"),
            ),
            (
                "http://example.com/file.json",
                ImportSource::Remote("http://example.com/file.json"),
            ),
            (
                "/path/to/file.json",
                ImportSource::Local(Path::new("/path/to/file.json")),
            ),
            ("./file.json", ImportSource::Local(Path::new("./file.json"))),
        ];
        for (input, expected) in cases {
            assert_eq!(ImportSource::from_str(input).unwrap(), expected, "{input}");
        }

        #[cfg(unix)]
        assert_eq!(
            ImportSource::from_str("file:///path/to/file.json").unwrap(),
            ImportSource::Local(Path::new("/path/to/file.json"))
        );
        #[cfg(windows)]
        {
            assert_eq!(
                ImportSource::from_str("file:///C:/path/to/file.json").unwrap(),
                ImportSource::Local(Path::new("C:/path/to/file.json"))
            );
            assert_eq!(
                ImportSource::from_str("file:///C:\\path\\to\\file.json").unwrap(),
                ImportSource::Local(Path::new("C:\\path\\to\\file.json"))
            );
        }

        let err = ImportSource::from_str("ftp://example.com/file.json").unwrap_err();
        assert!(err.to_string().contains("unsupported URL scheme"), "{err}");
    }

    #[test]
    fn extracts_filename_from_source() {
        for url in [
            "https://example.com/path/to/file.json",
            "https://example.com/file.json?version=1.0",
            "https://example.com/file.json#frag",
            "https://example.com/file.json?query=1#frag",
        ] {
            assert_eq!(
                ImportSource::Remote(url).filename().unwrap(),
                "file.json",
                "{url}"
            );
        }
        assert_eq!(
            ImportSource::Local(Path::new("/path/to/file.json"))
                .filename()
                .unwrap(),
            "file.json"
        );

        for source in [
            ImportSource::Remote("https://example.com/"),
            ImportSource::Local(Path::new("/")),
        ] {
            let err = source.filename().unwrap_err();
            assert!(err.to_string().contains("Cannot extract filename"), "{err}");
        }
    }

    #[tokio::test]
    async fn places_each_config_type_in_its_directory() {
        let cases = [
            (ConfigType::Cli, "cli.json", ""),
            (ConfigType::Profile, "sample.json", "profiles"),
            (ConfigType::Task, "sample.json", "tasks"),
            (ConfigType::Infrast, "sample.json", "infrast"),
            (ConfigType::Resource, "sample.json", "resource"),
            (ConfigType::Copilot, "sample.json", "copilot"),
            (ConfigType::SSSCopilot, "sample.json", "ssscopilot"),
            (ConfigType::ParadoxCopilot, "sample.json", "paradoxcopilot"),
        ];
        for (config_type, filename, subdir) in cases {
            let tmp = tempfile::tempdir().unwrap();
            let src = tmp.path().join(filename);
            fs::write(&src, "content").unwrap();
            let cx = AppContext::for_test_at(tmp.path());

            run(&cx, &src, None, false, config_type).await.unwrap();

            let dest = cx.dirs().config().join(subdir).join(filename);
            assert_eq!(
                fs::read_to_string(dest).unwrap(),
                "content",
                "{config_type:?}"
            );
        }
    }

    #[tokio::test]
    async fn validates_cli_stem_and_supported_extensions() {
        let cases = [
            (ConfigType::Cli, "cli.json", None),
            (ConfigType::Cli, "cli.toml", None),
            (
                ConfigType::Cli,
                "other.json",
                Some("should be named as `cli`"),
            ),
            (ConfigType::Task, "task.json", None),
            (ConfigType::Profile, "profile.yaml", None),
            (ConfigType::Task, "task.ini", Some("unsupported extension")),
            (ConfigType::Infrast, "plan.ini", None),
            (ConfigType::Copilot, "script.txt", None),
        ];
        for (config_type, filename, expected_err) in cases {
            let tmp = tempfile::tempdir().unwrap();
            let src = tmp.path().join(filename);
            fs::write(&src, "content").unwrap();
            let cx = AppContext::for_test_at(tmp.path());

            let result = run(&cx, &src, None, false, config_type).await;
            let dest = config_type.config_dir(cx.dirs().config()).join(filename);
            if let Some(phrase) = expected_err {
                let err = result.unwrap_err();
                assert!(err.to_string().contains(phrase), "{filename}: {err}");
                assert!(!dest.exists());
            } else {
                result.unwrap();
                assert!(dest.exists(), "{config_type:?} {filename}");
            }
        }
    }

    #[test]
    fn rejects_invalid_filenames() {
        for valid in ["task.json", "my-profile.toml", "a"] {
            assert!(validate_filename(valid).is_ok(), "{valid}");
        }

        let cases = vec![
            (".", "not allowed"),
            ("..", "not allowed"),
            ("../evil.json", "path components"),
            ("path/to/file.json", "path components"),
            ("path\\to\\file.json", "path components"),
            ("/abs.json", "path components"),
        ];
        #[cfg(windows)]
        let cases = {
            let mut cases = cases;
            cases.extend([
                ("C:evil.json", "path components"),
                ("a:b.json", "path components"),
            ]);
            cases
        };

        for (name, phrase) in cases {
            let err = validate_filename(name).unwrap_err();
            assert!(err.to_string().contains(phrase), "{name}: {err}");
        }
    }

    #[tokio::test]
    async fn rejects_existing_files_without_force() {
        let tmp = tempfile::tempdir().unwrap();
        let json_src = tmp.path().join("test.json");
        let yml_src = tmp.path().join("test.yml");
        fs::write(&json_src, "{}").unwrap();
        fs::write(&yml_src, "").unwrap();
        let cx = AppContext::for_test_at(tmp.path());

        run(&cx, &json_src, None, false, ConfigType::Task)
            .await
            .unwrap();
        for src in [&json_src, &yml_src] {
            let err = run(&cx, &src, None, false, ConfigType::Task)
                .await
                .unwrap_err();
            assert!(err.to_string().contains("already exists"), "{err}");
        }

        run(
            &cx,
            &json_src,
            Some("plan.json"),
            false,
            ConfigType::Infrast,
        )
        .await
        .unwrap();
        let err = run(
            &cx,
            &json_src,
            Some("plan.json"),
            false,
            ConfigType::Infrast,
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("already exists"), "{err}");

        let plan_toml = tmp.path().join("plan.toml");
        fs::write(&plan_toml, "x = 1").unwrap();
        run(&cx, &plan_toml, None, false, ConfigType::Infrast)
            .await
            .unwrap();
        assert!(cx.dirs().config().join("infrast/plan.json").exists());
        assert!(cx.dirs().config().join("infrast/plan.toml").exists());
    }

    #[tokio::test]
    async fn force_replaces_file_and_removes_other_extensions() {
        let tmp = tempfile::tempdir().unwrap();
        let json_src = tmp.path().join("test.json.json");
        let yml_src = tmp.path().join("other.yml");
        fs::write(&json_src, r#"{"old": true}"#).unwrap();
        fs::write(&yml_src, "key: new").unwrap();
        let cx = AppContext::for_test_at(tmp.path());

        run(&cx, &json_src, None, false, ConfigType::Task)
            .await
            .unwrap();
        let tasks_dir = cx.dirs().config().join("tasks");
        fs::write(tasks_dir.join("test.json"), "unrelated").unwrap();
        fs::write(tasks_dir.join("test.json.toml"), "old = true").unwrap();

        run(&cx, &yml_src, Some("test.json.yml"), true, ConfigType::Task)
            .await
            .unwrap();

        assert_eq!(
            fs::read_to_string(tasks_dir.join("test.json.yml")).unwrap(),
            "key: new"
        );
        assert_eq!(
            fs::read_to_string(tasks_dir.join("test.json")).unwrap(),
            "unrelated"
        );
        assert!(!tasks_dir.join("test.json.json").exists());
        assert!(!tasks_dir.join("test.json.toml").exists());
    }

    #[tokio::test]
    async fn force_onto_itself_and_other_case_keeps_content() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("test.json");
        let content = r#"{"key": "value"}"#;
        fs::write(&src, content).unwrap();
        let cx = AppContext::for_test_at(tmp.path());

        run(&cx, &src, None, false, ConfigType::Task).await.unwrap();
        let dest = cx.dirs().config().join("tasks/test.json");

        // Windows may refuse to replace the file while it is open as the source
        let self_import = run(&cx, &dest, None, true, ConfigType::Task).await;
        if cfg!(unix) {
            self_import.unwrap();
        }
        assert_eq!(fs::read_to_string(&dest).unwrap(), content);

        run(&cx, &src, Some("test.JSON"), true, ConfigType::Task)
            .await
            .unwrap();

        let err = run(&cx, &src, Some("test.JSON"), false, ConfigType::Task)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("already exists"), "{err}");
        let tasks_dir = cx.dirs().config().join("tasks");
        assert_eq!(fs::read_dir(&tasks_dir).unwrap().count(), 1);
        assert_eq!(
            fs::read_to_string(tasks_dir.join("test.JSON")).unwrap(),
            content
        );
    }

    #[tokio::test]
    async fn failed_force_keeps_existing_files() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("test.json");
        fs::write(&src, r#"{"keep": true}"#).unwrap();
        let cx = AppContext::for_test_at(tmp.path());

        run(&cx, &src, None, false, ConfigType::Task).await.unwrap();
        let tasks_dir = cx.dirs().config().join("tasks");
        fs::write(tasks_dir.join("test.toml"), "keep = true").unwrap();

        let missing = tmp.path().join("missing.json");
        let err = run(&cx, &missing, Some("test.json"), true, ConfigType::Task)
            .await
            .unwrap_err();
        assert!(format!("{err:#}").contains("missing.json"), "{err:#}");

        assert_eq!(
            fs::read_to_string(tasks_dir.join("test.json")).unwrap(),
            r#"{"keep": true}"#
        );
        assert!(tasks_dir.join("test.toml").exists());
    }

    fn test_server_base_url() -> &'static str {
        static URL: OnceLock<String> = OnceLock::new();
        URL.get_or_init(|| {
            let server = tiny_http::Server::http(("127.0.0.1", 0)).unwrap();
            let url = format!("http://{}", server.server_addr());
            thread::spawn(move || {
                for request in server.incoming_requests() {
                    let path = request.url().split('?').next().unwrap_or("");
                    let body = match path {
                        "/config/task.json" => Some(r#"{"tasks": ["task1"]}"#),
                        "/config/cli.toml" => Some("[maa]\nuser_resource = true\n"),
                        _ => None,
                    };
                    let response = match body {
                        Some(text) => tiny_http::Response::from_string(text),
                        None => tiny_http::Response::from_string("Not found").with_status_code(404),
                    };
                    let _ = request.respond(response);
                }
            });
            url
        })
    }

    #[tokio::test]
    async fn remote_import_downloads_file_and_404_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        let cx = AppContext::for_test_at(tmp.path());
        let base = test_server_base_url();

        run(
            &cx,
            format!("{base}/config/task.json?download=1#frag"),
            None,
            false,
            ConfigType::Task,
        )
        .await
        .unwrap();
        assert_eq!(
            fs::read_to_string(cx.dirs().config().join("tasks/task.json")).unwrap(),
            r#"{"tasks": ["task1"]}"#
        );

        let err = run(
            &cx,
            format!("{base}/missing.json"),
            None,
            false,
            ConfigType::Task,
        )
        .await
        .unwrap_err();
        assert!(format!("{err:#}").contains("404"), "{err:#}");
        assert!(!cx.dirs().config().join("tasks/missing.json").exists());
    }

    #[tokio::test]
    async fn remote_import_can_replace_a_broken_config() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let cx = AppContext::for_test_at(tmp.path());
        fs::create_dir_all(cx.dirs().config())?;
        let config = cx.dirs().config().join("cli.toml");
        fs::write(&config, "[")?;

        run(
            &cx,
            format!("{}/config/cli.toml", test_server_base_url()),
            None,
            true,
            ConfigType::Cli,
        )
        .await?;

        assert!(fs::read_to_string(config)?.contains("user_resource"));
        cx.config()?;
        Ok(())
    }
}
