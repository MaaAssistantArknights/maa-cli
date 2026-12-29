use std::{
    fs,
    path::{Path, PathBuf},
    sync::Once,
};

use anyhow::{Context, Result, bail};
use futures_util::{StreamExt, TryStreamExt, stream};
use log::{debug, trace, warn};
use maa_question::{Confirm, Resolver};
use maa_str_ext::ToUtf8String;
use maa_task_params::{
    Copilot, CopilotEntry, FormationIndex, ParadoxCopilot, ParadoxList, PositiveCount, SSSCopilot,
    SupportUnitUsage, copilot::Template as CopilotTemplate,
    paradox_copilot::Template as ParadoxCopilotTemplate,
};
use prettytable::{Table, format, row};
use reqwest::{Client, StatusCode};

use super::{Preset, PresetContext};
use crate::dirs::{self, Ensure};

#[cfg(not(test))]
const COPILOT_API: &str = "https://prts.maa.plus/copilot/get/";
#[cfg(not(test))]
const COPILOT_SET_API: &str = "https://prts.maa.plus/set/get?id=";

#[cfg(test)]
const COPILOT_API: &str = "http://127.0.0.1:18080/copilot/get/";
#[cfg(test)]
const COPILOT_SET_API: &str = "http://127.0.0.1:18080/set/get?id=";

static LEGACY_URI_WARNING: Once = Once::new();

#[derive(Debug, Default, Copy, Clone, serde::Deserialize)]
#[serde(transparent)]
struct Difficulty(u8);

impl Difficulty {
    fn normal(self) -> bool {
        self.0 == 0 || self.0 & 1 != 0
    }

    fn raid(self) -> bool {
        self.0 & 2 != 0
    }
}

/// Raid mode for copilot stages.
#[cfg_attr(test, derive(Debug, PartialEq, Eq))]
#[derive(Clone, Copy, Default, clap::ValueEnum)]
enum RaidMode {
    /// Run the stage in normal mode only.
    #[default]
    #[value(alias = "0")]
    Normal,
    /// Run the stage in raid mode only.
    #[value(alias = "1")]
    Raid,
    /// Run the stage twice, once in each mode.
    #[value(alias = "2")]
    Both,
    /// Use the difficulty declared by each copilot task.
    Auto,
}

impl RaidMode {
    fn extend_stage_list(
        self,
        stage_list: &mut Vec<CopilotEntry>,
        filename: &str,
        stage_name: &str,
        difficulty: Difficulty,
    ) {
        let mut push_stage = |is_raid| {
            stage_list.push(CopilotEntry {
                filename: filename.to_owned(),
                is_raid: Some(is_raid),
                ..Default::default()
            });
        };

        match self {
            Self::Normal => push_stage(false),
            Self::Raid => push_stage(true),
            Self::Both => {
                push_stage(false);
                push_stage(true);
            }
            Self::Auto => {
                let normal = difficulty.normal();
                let raid = difficulty.raid();
                if normal {
                    push_stage(false);
                }
                if raid {
                    push_stage(true);
                }
                if !normal && !raid {
                    warn!(
                        "Skipping {stage_name}: unsupported copilot difficulty {}",
                        difficulty.0
                    );
                }
            }
        }
    }
}

fn use_copilot_list(raid: RaidMode, contains_set: bool, stages: usize) -> bool {
    stages != 1 || (matches!(raid, RaidMode::Auto) && contains_set)
}

fn append_copilot_params(
    mut params: CopilotTemplate,
    stage_list: Vec<CopilotEntry>,
    list_mode: bool,
    loop_times: PositiveCount,
) -> CopilotTemplate {
    if !list_mode {
        let stage_opt = stage_list
            .into_iter()
            .next()
            .expect("single-file mode requires exactly one copilot stage");
        params.filename = Some(stage_opt.filename);
        params.loop_times = Some(loop_times);
    } else {
        if loop_times != PositiveCount::MIN {
            warn!("loop_times is ignored when using copilot_list mode");
        }
        params.copilot_list = Some(stage_list);
    }
    params
}

#[cfg_attr(test, derive(Default))]
#[derive(clap::Args)]
pub struct CopilotParams {
    /// URI of the copilot task file
    ///
    /// It can be a PRTS URI or a local file path. Multiple URIs can be provided to fight multiple
    /// stages. Use `prts://<code>` for a task, `prts://s<code>` for a set, or `file://<path>`
    /// for a local file. The `file://` prefix can be omitted.
    uri_list: Vec<String>,
    /// Whether to fight stage in raid mode
    ///
    /// `normal` for normal, `raid` for raid, `both` to run twice for both modes,
    /// or `auto` to use each task's declared difficulty.
    ///
    /// Also accepts legacy values `0`, `1`, and `2`.
    #[arg(long, default_value = "normal")]
    raid: RaidMode,
    /// Enable auto formation
    ///
    /// Forced on for multiple tasks. With `--raid auto`, also forced on for a task set or when
    /// a task expands into multiple stages. Otherwise, defaults to false.
    #[arg(long)]
    formation: bool,
    /// Select a formation (1-4), or keep the current one (0)
    ///
    /// If not provided, use the current formation
    #[arg(long)]
    formation_index: Option<FormationIndex>,
    /// Fill empty slots by ascending trust value during auto formation.
    #[arg(long)]
    add_trust: bool,
    // Ignore operator attribute requirements during auto formation.
    #[arg(long)]
    ignore_requirements: bool,

    /// Use sanity potion to restore sanity when it's not enough
    #[arg(long)]
    use_sanity_potion: bool,

    /// Support operator usage mode.
    ///
    /// Effective only when formation is true. Available modes:
    ///
    /// - `0`: Do not use support operators (default).
    /// - `1`: Use support operator only if exactly one operator is missing; otherwise, do not use
    ///   support.
    /// - `2`: Use support operator if one is missing; otherwise, use the specified one.
    /// - `3`: Use support operator if one is missing; otherwise, use a random one.
    #[arg(long)]
    support_unit_usage: Option<SupportUnitUsage>,

    /// Use given support unit name, don't use support unit if not provided
    #[arg(long)]
    support_unit_name: Option<String>,

    /// Loop times
    #[arg(long)]
    loop_times: Option<PositiveCount>,
}

#[derive(Debug, serde::Deserialize)]
struct CopilotOperator {
    name: String,
    #[serde(default)]
    skill: i32,
}

#[derive(Debug, serde::Deserialize)]
struct CopilotGroup {
    name: String,
    opers: Vec<CopilotOperator>,
}

#[derive(Debug, serde::Deserialize)]
struct CopilotDoc {
    details: String,
}

#[derive(Debug, serde::Deserialize)]
struct CopilotTask {
    stage_name: String,
    #[serde(default)]
    difficulty: Difficulty,
    #[serde(default)]
    opers: Vec<CopilotOperator>,
    #[serde(default)]
    groups: Vec<CopilotGroup>,
    #[serde(default)]
    doc: Option<CopilotDoc>,
    #[serde(rename = "type", default)]
    task_type: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
struct StageInfo {
    code: String,
}

fn wait_for_confirmation(resolver: &mut Resolver<'_>, action: &str) -> Result<()> {
    let question = Confirm::new()
        .with_description("continue")
        .with_default(true);
    while !question.resolve(resolver)? {
        println!("Please confirm you have {action}");
    }
    Ok(())
}

impl Preset for CopilotParams {
    type Resolved = Copilot;

    async fn into_resolved(self, cx: &PresetContext<'_>) -> Result<Self::Resolved> {
        let app = cx.app;
        self.into_params_with_paths(
            cx.resources,
            app.dirs().copilot(),
            app.http()?,
            &mut app.resolver(),
        )
        .await?
        .try_into()
        .map_err(anyhow::Error::msg)
    }
}

impl CopilotParams {
    async fn into_params_with_paths(
        self,
        base_dirs: &[PathBuf],
        copilot_dir: &Path,
        http: &Client,
        resolver: &mut Resolver<'_>,
    ) -> Result<CopilotTemplate> {
        let files = parse_copilot_uris(&self.uri_list)?;
        let contains_set = files
            .iter()
            .any(|file| matches!(file, CopilotFile::RemoteSet(_)));
        let copilot_files = resolve_copilot_files(files, copilot_dir, http).await?;

        let mut stage_list = Vec::new();
        for (file, copilot_task) in &copilot_files {
            let stage_id = &copilot_task.stage_name;

            let stage_info = get_stage_info(stage_id, base_dirs.iter().map(|dir| dir.as_path()))?;
            let stage_code = &stage_info.code;

            self.raid.extend_stage_list(
                &mut stage_list,
                file.to_str().context("Copilot filename is not UTF-8")?,
                stage_code,
                copilot_task.difficulty,
            );
        }

        if matches!(self.raid, RaidMode::Auto) {
            anyhow::ensure!(!stage_list.is_empty(), "Copilot task list is empty");
        }
        let list_mode = use_copilot_list(self.raid, contains_set, stage_list.len());
        let is_task_list =
            copilot_files.len() > 1 || (matches!(self.raid, RaidMode::Auto) && list_mode);
        let formation = self.formation || is_task_list;

        if !list_mode && matches!(self.raid, RaidMode::Auto) && stage_list[0].is_raid == Some(true)
        {
            warn!("Switch to raid mode in the game before starting this single copilot task");
        }
        if !formation {
            for (_, copilot_task) in &copilot_files {
                println!("Operators:\n{}", operator_table(copilot_task)?);
                println!("Please set up your formation manually");
                wait_for_confirmation(resolver, "set up your formation")?;
            }
        }

        let params = CopilotTemplate {
            formation: Some(formation),
            use_sanity_potion: Some(self.use_sanity_potion),
            add_trust: Some(self.add_trust),
            ignore_requirements: Some(self.ignore_requirements),
            formation_index: self.formation_index,
            support_unit_usage: self.support_unit_usage,
            support_unit_name: self.support_unit_name,
            ..Default::default()
        };

        Ok(append_copilot_params(
            params,
            stage_list,
            list_mode,
            self.loop_times.unwrap_or(PositiveCount::MIN),
        ))
    }
}

fn get_stage_info<P, D>(stage_id: &str, base_dirs: D) -> Result<StageInfo>
where
    P: AsRef<Path>,
    D: IntoIterator<Item = P>,
{
    let stage_files = dirs::global_find(base_dirs, |dir| {
        let dir = dir.join("Arknights-Tile-Pos");
        trace!("Searching stage file in {}", dir.display());
        fs::read_dir(dir).ok().and_then(|entries| {
            entries
                .filter_map(|entry| entry.map(|e| e.path()).ok())
                .find(|file_path| {
                    file_path
                        .file_name()
                        .and_then(|file_name| file_name.to_str())
                        .is_some_and(|file_name| {
                            file_name.starts_with(stage_id) && file_name.ends_with("json")
                        })
                })
        })
    });

    if let Some(stage_file) = stage_files.last() {
        json_from_file(stage_file)
    } else {
        bail!("Failed to find Tile-Pos file for {stage_id}, your resources may be outdated");
    }
}

#[derive(clap::Args)]
pub struct SSSCopilotParams {
    uri: String,
    /// Loop times
    #[arg(long, default_value = "1")]
    loop_times: PositiveCount,
}

impl Preset for SSSCopilotParams {
    type Resolved = SSSCopilot;

    async fn into_resolved(self, cx: &PresetContext<'_>) -> Result<Self::Resolved> {
        let app = cx.app;
        self.into_params_with_cache(app.dirs().copilot(), app.http()?, &mut app.resolver())
            .await
    }
}

impl SSSCopilotParams {
    async fn into_params_with_cache(
        self,
        copilot_dir: &Path,
        http: &Client,
        resolver: &mut Resolver<'_>,
    ) -> Result<SSSCopilot> {
        let copilot_dir = copilot_dir.ensure()?;

        let files = CopilotFile::from_uri(&self.uri)?
            .resolve(copilot_dir, http)
            .await?;
        let [(file, task)] = files.as_slice() else {
            bail!("SSS Copilot don't support task set");
        };

        if task.task_type.as_deref() != Some("SSS") {
            bail!("The given copilot file is not a SSS copilot file");
        }

        let stage_name = &task.stage_name;

        println!("Fight Stage: {stage_name}, please navigate to the stage manually");
        wait_for_confirmation(resolver, "navigated to the stage")?;
        println!("Core Operators:\n{}", operator_table(task)?);
        // TODO: equipment, support unit, toolmans
        if let Some(doc) = &task.doc
            && Confirm::new()
                .with_description("show doc")
                .with_default(false)
                .resolve(resolver)?
        {
            println!("{}", doc.details);
        }

        wait_for_confirmation(resolver, "set up your formation")?;

        Ok(SSSCopilot {
            filename: Some(file.as_path().to_utf8_string()?),
            loop_times: Some(self.loop_times),
            ..Default::default()
        })
    }
}

#[cfg_attr(test, derive(Debug, PartialEq))]
enum CopilotFile {
    Remote(u64),
    RemoteSet(u64),
    Local(PathBuf),
}

impl CopilotFile {
    fn from_uri(uri: &str) -> Result<Self> {
        fn parse_code(code: &str) -> Result<u64> {
            code.parse::<u64>().context("Invalid code")
        }

        let trimmed = uri.trim();

        if let Some(code) = trimmed.strip_prefix("prts://") {
            if let Some(code) = code.strip_prefix('s') {
                Ok(Self::RemoteSet(parse_code(code)?))
            } else {
                Ok(Self::Remote(parse_code(code)?))
            }
        } else if let Some(code) = trimmed.strip_prefix("maa://") {
            LEGACY_URI_WARNING.call_once(|| {
                warn!(
                    "The maa:// URI format is deprecated; use prts://<id> or prts://s<id> instead"
                );
            });

            if let Some(code) = code.strip_suffix('s') {
                Ok(Self::RemoteSet(parse_code(code)?))
            } else {
                Ok(Self::Remote(parse_code(code)?))
            }
        } else if let Some(path) = trimmed.strip_prefix("file://") {
            Ok(Self::Local(PathBuf::from(path)))
        } else {
            Ok(Self::Local(PathBuf::from(trimmed)))
        }
    }

    async fn resolve(self, base_dir: &Path, http: &Client) -> Result<Vec<(PathBuf, CopilotTask)>> {
        match self {
            CopilotFile::Remote(code) => Ok(vec![remote_file(code, base_dir, http).await?]),
            CopilotFile::RemoteSet(code) => {
                #[derive(serde::Deserialize)]
                struct SetData {
                    copilot_ids: Vec<u64>,
                }

                let set: SetData = fetch(http, COPILOT_SET_API, code).await?;
                stream::iter(set.copilot_ids)
                    .map(|id| remote_file(id, base_dir, http))
                    .buffered(CONCURRENCY)
                    .try_collect()
                    .await
            }
            CopilotFile::Local(file) => {
                let file = if file.is_absolute() {
                    file
                } else {
                    base_dir.join(file)
                };

                let task = json_from_file(&file).with_context(|| {
                    format!("Failed to parse local copilot file {}", file.display())
                })?;
                Ok(vec![(file, task)])
            }
        }
    }
}

// At most four arguments at once and four downloads per set, regardless of set size.
const CONCURRENCY: usize = 4;

async fn fetch<T: serde::de::DeserializeOwned>(http: &Client, api: &str, code: u64) -> Result<T> {
    #[derive(serde::Deserialize)]
    struct CopilotResponse<D> {
        status_code: u16,
        data: D,
    }

    let url = format!("{api}{code}");
    debug!("Downloading copilot data from {url}");
    let response = http
        .get(&url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(reqwest::Error::without_url)
        .with_context(|| format!("Failed to send request to {url}"))?;
    let resp: CopilotResponse<T> = response.json().await
        .with_context(|| {
            format!("Failed to parse JSON response from {url}. The server may have disconnected or returned invalid data")
        })?;
    anyhow::ensure!(
        resp.status_code == StatusCode::OK,
        "Request Error, code: {code}"
    );
    Ok(resp.data)
}

async fn remote_file<T: serde::de::DeserializeOwned>(
    code: u64,
    base_dir: &Path,
    http: &Client,
) -> Result<(PathBuf, T)> {
    #[derive(serde::Deserialize)]
    struct SingleData {
        content: String,
    }

    let json_file = base_dir.join(format!("{code}.json"));

    if json_file.is_file() {
        debug!("Cache hit, using cached json file {}", json_file.display());
        match json_from_file(&json_file) {
            Ok(task) => {
                return Ok((json_file, task));
            }
            Err(e) => {
                warn!(
                    "Cached copilot file {} is corrupted ({e}), re-downloading",
                    json_file.display()
                );
                fs::remove_file(&json_file).with_context(|| {
                    format!(
                        "Failed to remove corrupted cache file {}",
                        json_file.display()
                    )
                })?;
            }
        }
    }

    let SingleData { content } = fetch(http, COPILOT_API, code).await?;
    let task = serde_json::from_str(&content)?;

    // On Windows, concurrent rename to the same target fails with PermissionDenied
    // (os error 5) when the file is locked by another process.  If another
    // thread/process already wrote the cache file we can safely move on.
    #[cfg(windows)]
    if let Err(e) = maa_atomic_fs::write(&json_file, &content) {
        if e.kind() == std::io::ErrorKind::PermissionDenied
            && let Ok(m) = fs::metadata(&json_file)
            && m.is_file()
        {
            debug!(
                "Cache file {} already written by another process: {e}",
                json_file.display()
            );
        } else {
            return Err(e).context(format!(
                "Failed to write downloaded copilot cache file to {}",
                json_file.display()
            ));
        }
    }

    #[cfg(not(windows))]
    maa_atomic_fs::write(&json_file, &content).with_context(|| {
        format!(
            "Failed to write downloaded copilot cache file to {}",
            json_file.display()
        )
    })?;

    Ok((json_file, task))
}

fn json_from_file<V: serde::de::DeserializeOwned>(path: impl AsRef<Path>) -> Result<V> {
    Ok(serde_json::from_reader(fs::File::open(path)?)?)
}

fn operator_table(task: &CopilotTask) -> Result<Table> {
    let mut table = Table::new();
    table.set_format(*format::consts::FORMAT_NO_LINESEP_WITH_TITLE);
    table.set_titles(row!["NAME", "SKILL"]);

    for operator in &task.opers {
        table.add_row(row![&operator.name, operator.skill]);
    }

    for group in &task.groups {
        let mut sub_table = Table::new();
        sub_table.set_format(*format::consts::FORMAT_NO_LINESEP);
        for operator in &group.opers {
            sub_table.add_row(row![&operator.name, operator.skill]);
        }

        let vertical_offset = (sub_table.len() + 2) >> 1;

        table.add_row(row![
            format!("{}[{}]", "\n".repeat(vertical_offset - 1), &group.name),
            sub_table
        ]);
    }

    Ok(table)
}

fn parse_copilot_uris(uris: &[String]) -> Result<Vec<CopilotFile>> {
    uris.iter().map(|uri| CopilotFile::from_uri(uri)).collect()
}

/// Resolve parsed copilot files into local paths.
///
/// This function handles downloading remote files, expanding task sets,
/// and resolving local file paths. Both buffered streams yield results in input order.
async fn resolve_copilot_files(
    files: Vec<CopilotFile>,
    copilot_dir: &Path,
    http: &Client,
) -> Result<Vec<(PathBuf, CopilotTask)>> {
    let copilot_dir = copilot_dir.ensure()?;

    stream::iter(files)
        .map(|file| file.resolve(copilot_dir, http))
        .buffered(CONCURRENCY)
        .try_concat()
        .await
}

#[cfg_attr(test, derive(Default))]
#[derive(clap::Args)]
pub struct ParadoxCopilotParams {
    /// URI of the paradox copilot task file
    ///
    /// It can be a maa URI or a local file path. Multiple URIs can be provided.
    /// For URI, it can be in the format of `maa://<code>`, `maa://<code>s`, `file://<path>`,
    /// which represents a single copilot task, a copilot task set, and a local file respectively,
    /// where `file://` prefix can be omitted.
    uri_list: Vec<String>,
}

impl Preset for ParadoxCopilotParams {
    type Resolved = ParadoxCopilot;

    async fn into_resolved(self, cx: &PresetContext<'_>) -> Result<Self::Resolved> {
        self.into_params_with_cache(cx.app.dirs().copilot(), cx.app.http()?)
            .await?
            .try_into()
            .map_err(anyhow::Error::msg)
    }
}

impl ParadoxCopilotParams {
    async fn into_params_with_cache(
        self,
        copilot_dir: &Path,
        http: &Client,
    ) -> Result<ParadoxCopilotTemplate> {
        let files = parse_copilot_uris(&self.uri_list)?;
        let copilot_files = resolve_copilot_files(files, copilot_dir, http).await?;

        let files = copilot_files
            .into_iter()
            .map(|(file, _)| file.to_utf8_string());
        Ok(ParadoxCopilotTemplate {
            list: Some(ParadoxList::Paths(files.collect::<Result<_, _>>()?)),
            ..Default::default()
        })
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::thread;

    use clap::Parser;
    use serde_json::{Value, json};

    use super::*;
    use crate::{state::http_client, worker::block_on};

    fn http() -> Client {
        http_client(false).unwrap()
    }

    fn ensure_test_server() {
        static INIT: Once = Once::new();
        INIT.call_once(|| {
            let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/copilot");
            let server = tiny_http::Server::http(("127.0.0.1", 18080)).expect("bind test server");
            thread::spawn(move || {
                for request in server.incoming_requests() {
                    let file = if let Some(id) = request.url().strip_prefix("/copilot/get/") {
                        fixtures.join("tasks").join(format!("{id}.json"))
                    } else if let Some(id) = request.url().strip_prefix("/set/get?id=") {
                        fixtures.join("sets").join(format!("{id}.json"))
                    } else {
                        PathBuf::new()
                    };
                    let body = fs::read_to_string(file);
                    let status = if body.is_ok() { 200 } else { 404 };
                    let response = tiny_http::Response::from_string(
                        body.unwrap_or_else(|_| r#"{"status_code":404}"#.to_owned()),
                    )
                    .with_status_code(status)
                    .with_header(
                        tiny_http::Header::from_bytes(
                            &b"Content-Type"[..],
                            &b"application/json"[..],
                        )
                        .unwrap(),
                    );
                    let _ = request.respond(response);
                }
            });
        });
    }

    fn write_json(path: PathBuf, value: &Value) -> PathBuf {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, serde_json::to_vec(value).unwrap()).unwrap();
        path
    }

    fn tile(resources: &Path, id: &str, code: &str) {
        let path = resources.join(format!("Arknights-Tile-Pos/{id}.json"));
        write_json(path, &json!({"code": code}));
    }

    fn uri(path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    fn env() -> (tempfile::TempDir, Vec<PathBuf>, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let resources = dir.path().join("resource");
        let cache = dir.path().join("copilot");
        (dir, vec![resources], cache)
    }

    fn run_copilot(
        params: CopilotParams,
        base_dirs: &[PathBuf],
        cache: &Path,
    ) -> Result<CopilotTemplate> {
        block_on(params.into_params_with_paths(base_dirs, cache, &http(), &mut Resolver::batch()))?
    }

    fn run_sss(params: SSSCopilotParams, cache: &Path) -> Result<SSSCopilot> {
        block_on(params.into_params_with_cache(cache, &http(), &mut Resolver::batch()))?
    }

    fn run_paradox(params: ParadoxCopilotParams, cache: &Path) -> Result<ParadoxCopilotTemplate> {
        block_on(params.into_params_with_cache(cache, &http()))?
    }

    fn resolve(file: CopilotFile, dir: &Path) -> Result<Vec<(PathBuf, CopilotTask)>> {
        block_on(file.resolve(dir, &http()))?
    }

    fn stages(params: &CopilotTemplate) -> Vec<(&str, bool)> {
        params
            .copilot_list
            .as_ref()
            .unwrap()
            .iter()
            .map(|stage| {
                assert!(stage.nav_name_override.is_none());
                (
                    Path::new(&stage.filename)
                        .file_name()
                        .unwrap()
                        .to_str()
                        .unwrap(),
                    stage.is_raid.unwrap(),
                )
            })
            .collect()
    }

    #[test]
    fn uri_parsing_rules() {
        for (text, expected) in [
            ("prts://30001", CopilotFile::Remote(30001)),
            ("prts://s20001", CopilotFile::RemoteSet(20001)),
            ("maa://30001", CopilotFile::Remote(30001)),
            ("maa://20001s", CopilotFile::RemoteSet(20001)),
            (
                "file://file.json",
                CopilotFile::Local(PathBuf::from("file.json")),
            ),
            ("file.json", CopilotFile::Local(PathBuf::from("file.json"))),
            ("  prts://30001  ", CopilotFile::Remote(30001)),
            (
                "  file.json  ",
                CopilotFile::Local(PathBuf::from("file.json")),
            ),
        ] {
            assert_eq!(CopilotFile::from_uri(text).unwrap(), expected, "{text}");
        }
        for text in ["prts://xyz", "prts://s", "maa://xyz", "prts://"] {
            assert!(CopilotFile::from_uri(text).is_err(), "{text}");
        }
    }

    #[test]
    fn raid_modes_expand_difficulty_and_order() {
        let expand = |mode: RaidMode, difficulty| {
            let mut stages = Vec::new();
            mode.extend_stage_list(&mut stages, "t.json", "EX-1", Difficulty(difficulty));
            stages
                .iter()
                .map(|s| s.is_raid.unwrap())
                .collect::<Vec<_>>()
        };
        for (mode, difficulty, expected) in [
            (RaidMode::Normal, 3, vec![false]),
            (RaidMode::Raid, 0, vec![true]),
            (RaidMode::Both, 2, vec![false, true]),
            (RaidMode::Auto, 0, vec![false]),
            (RaidMode::Auto, 1, vec![false]),
            (RaidMode::Auto, 2, vec![true]),
            (RaidMode::Auto, 3, vec![false, true]),
            (RaidMode::Auto, 4, vec![]),
            (RaidMode::Auto, 5, vec![false]),
            (RaidMode::Auto, 6, vec![true]),
            (RaidMode::Auto, 7, vec![false, true]),
            (RaidMode::Auto, 8, vec![]),
        ] {
            assert_eq!(
                expand(mode, difficulty),
                expected,
                "difficulty {difficulty}"
            );
        }

        let mut stages = Vec::new();
        for (name, difficulty) in [("EX-1", 1), ("EX-4", 4), ("EX-2", 3), ("EX-3", 2)] {
            RaidMode::Auto.extend_stage_list(&mut stages, name, name, Difficulty(difficulty));
        }
        assert_eq!(
            stages
                .iter()
                .map(|s| (s.filename.as_str(), s.is_raid.unwrap()))
                .collect::<Vec<_>>(),
            [
                ("EX-1", false),
                ("EX-2", false),
                ("EX-2", true),
                ("EX-3", true)
            ]
        );
    }

    #[test]
    fn list_mode_loop_times_and_param_assembly() {
        for (raid, contains_set, count, expected) in [
            (RaidMode::Normal, false, 1, false),
            (RaidMode::Normal, true, 1, false),
            (RaidMode::Normal, true, 2, true),
            (RaidMode::Auto, true, 1, true),
            (RaidMode::Auto, false, 1, false),
            (RaidMode::Auto, false, 2, true),
        ] {
            assert_eq!(use_copilot_list(raid, contains_set, count), expected);
        }

        let stage = |is_raid| CopilotEntry {
            filename: "a.json".into(),
            is_raid: Some(is_raid),
            ..Default::default()
        };
        let loops = PositiveCount::try_from(3).unwrap();
        let single =
            append_copilot_params(CopilotTemplate::default(), vec![stage(false)], false, loops);
        assert_eq!(single.filename.as_deref(), Some("a.json"));
        assert_eq!(single.loop_times, Some(loops));
        assert!(single.copilot_list.is_none());

        let list = append_copilot_params(
            CopilotTemplate::default(),
            vec![stage(false), stage(true)],
            true,
            loops,
        );
        assert!(list.filename.is_none() && list.loop_times.is_none());
        assert_eq!(
            json!(list.copilot_list),
            json!([
                {"filename": "a.json", "is_raid": false},
                {"filename": "a.json", "is_raid": true}
            ])
        );
    }

    #[test]
    fn rejects_invalid_copilot_arguments_before_loading_files() {
        for (command, option) in [
            ("copilot", "--loop-times=0"),
            ("ssscopilot", "--loop-times=-2"),
            ("copilot", "--formation-index=5"),
            ("copilot", "--support-unit-usage=4"),
        ] {
            assert!(
                matches!(
                    crate::command::Cli::try_parse_from(["maa", command, "a.json", option]),
                    Err(err) if err.kind() == clap::error::ErrorKind::ValueValidation
                ),
                "{command} {option}"
            );
        }
    }

    #[test]
    fn stage_lookup_uses_code_and_last_dir() {
        let (dir, base_dirs, _) = env();
        let second = dir.path().join("resource2");
        tile(&base_dirs[0], "act_x1", "C-1");
        tile(&second, "act_x1", "C-1B");
        let dirs = vec![base_dirs[0].clone(), second];
        assert_eq!(get_stage_info("act_x1", &dirs).unwrap().code, "C-1B");
        let err = get_stage_info("missing_stage", &dirs).unwrap_err();
        assert!(err.to_string().contains("Failed to find Tile-Pos file"));
    }

    #[test]
    fn copilot_formation_list_and_raid_rules() {
        let (dir, base_dirs, cache) = env();
        for (id, code) in [("s1", "SA-1"), ("s2", "SB-1")] {
            tile(&base_dirs[0], id, code);
        }
        let task = |name: &str, difficulty: u8| {
            write_json(
                dir.path().join(name),
                &json!({"stage_name": "s1", "difficulty": difficulty}),
            )
        };
        let t1 = write_json(dir.path().join("t1.json"), &json!({"stage_name": "s1"}));
        let t2 = write_json(dir.path().join("t2.json"), &json!({"stage_name": "s2"}));
        let raid_only = task("raid.json", 2);
        let both = task("both.json", 3);

        let cases = [
            (vec![&t1], RaidMode::Normal, false, false, None),
            (vec![&t1], RaidMode::Normal, true, true, None),
            (
                vec![&t1, &t2],
                RaidMode::Normal,
                false,
                true,
                Some(vec![("t1.json", false), ("t2.json", false)]),
            ),
            (
                vec![&both],
                RaidMode::Auto,
                false,
                true,
                Some(vec![("both.json", false), ("both.json", true)]),
            ),
            (vec![&raid_only], RaidMode::Auto, false, false, None),
            (
                vec![&both],
                RaidMode::Both,
                false,
                false,
                Some(vec![("both.json", false), ("both.json", true)]),
            ),
        ];
        for (files, raid, formation, expected_formation, expected_list) in cases {
            let uris = files.iter().map(|p| uri(p)).collect::<Vec<_>>();
            let params = CopilotParams {
                uri_list: uris.clone(),
                raid,
                formation,
                ..Default::default()
            };
            let params = run_copilot(params, &base_dirs, &cache).unwrap();
            assert_eq!(params.formation, Some(expected_formation));
            match expected_list {
                None => {
                    assert_eq!(params.filename.as_deref(), Some(uris[0].as_str()));
                    assert_eq!(params.loop_times, Some(PositiveCount::MIN));
                    assert!(params.copilot_list.is_none());
                }
                Some(expected) => {
                    assert_eq!(stages(&params), expected);
                    assert!(params.filename.is_none() && params.loop_times.is_none());
                }
            }
        }
    }

    #[test]
    fn copilot_passes_options() {
        let (dir, base_dirs, cache) = env();
        tile(&base_dirs[0], "s1", "SA-1");
        let task = uri(&write_json(
            dir.path().join("t.json"),
            &json!({"stage_name": "s1"}),
        ));
        let params = CopilotParams {
            uri_list: vec![task],
            formation_index: Some(FormationIndex::Fourth),
            support_unit_usage: Some(SupportUnitUsage::Specific),
            support_unit_name: Some("维什戴尔".to_owned()),
            use_sanity_potion: true,
            add_trust: true,
            ignore_requirements: true,
            loop_times: Some(PositiveCount::try_from(5).unwrap()),
            ..Default::default()
        };
        let params = run_copilot(params, &base_dirs, &cache).unwrap();
        assert_eq!(params.loop_times.unwrap().get(), 5);
        assert_eq!(params.formation_index, Some(FormationIndex::Fourth));
        assert_eq!(params.support_unit_usage, Some(SupportUnitUsage::Specific));
        assert_eq!(params.support_unit_name.as_deref(), Some("维什戴尔"));
        assert_eq!(params.use_sanity_potion, Some(true));
        assert_eq!(params.add_trust, Some(true));
        assert_eq!(params.ignore_requirements, Some(true));
    }

    #[test]
    fn copilot_rejects_invalid_inputs() {
        let (dir, base_dirs, cache) = env();
        tile(&base_dirs[0], "s1", "SA-1");
        let unsupported = uri(&write_json(
            dir.path().join("u.json"),
            &json!({"stage_name": "s1", "difficulty": 4}),
        ));
        let unknown_stage = uri(&write_json(
            dir.path().join("u_stage.json"),
            &json!({"stage_name": "nope"}),
        ));
        let missing = uri(&cache.join("missing.json"));
        let cases = [
            (
                CopilotParams {
                    uri_list: vec![unsupported],
                    raid: RaidMode::Auto,
                    ..Default::default()
                },
                "Copilot task list is empty",
            ),
            (
                CopilotParams {
                    uri_list: vec![missing],
                    ..Default::default()
                },
                "Failed to parse local copilot file",
            ),
            (
                CopilotParams {
                    uri_list: vec![unknown_stage],
                    ..Default::default()
                },
                "Failed to find Tile-Pos file",
            ),
        ];
        for (params, message) in cases {
            let err = run_copilot(params, &base_dirs, &cache).unwrap_err();
            assert!(err.to_string().contains(message), "{err}");
        }
    }

    #[test]
    fn remote_file_downloads_and_uses_cache() {
        ensure_test_server();
        let dir = tempfile::tempdir().unwrap();
        let cached = dir.path().join("40051.json");

        let resolved = resolve(CopilotFile::Remote(40051), dir.path()).unwrap();
        assert_eq!(resolved[0].0, cached);
        assert_eq!(resolved[0].1.stage_name, "act35side_ex01");

        write_json(cached.clone(), &json!({"stage_name": "from_cache"}));
        let cached_task = resolve(CopilotFile::Remote(40051), dir.path()).unwrap();
        assert_eq!(cached_task[0].1.stage_name, "from_cache");

        assert!(resolve(CopilotFile::Remote(999_999), dir.path()).is_err());
    }

    #[test]
    fn remote_set_expands_in_input_order() {
        ensure_test_server();
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache");
        let a = write_json(dir.path().join("a.json"), &json!({"stage_name": "a"}));
        let b = write_json(dir.path().join("b.json"), &json!({"stage_name": "b"}));

        let files = vec![
            CopilotFile::Local(a.clone()),
            CopilotFile::RemoteSet(90002),
            CopilotFile::Local(b.clone()),
        ];
        let resolved = block_on(resolve_copilot_files(files, &cache, &http()))
            .unwrap()
            .unwrap();
        let paths = resolved
            .into_iter()
            .map(|(path, _)| path)
            .collect::<Vec<_>>();
        assert_eq!(paths, [
            a,
            cache.join("40052.json"),
            cache.join("40051.json"),
            b
        ]);

        let err = run_sss(
            SSSCopilotParams {
                uri: "prts://s90002".into(),
                loop_times: PositiveCount::MIN,
            },
            &cache,
        )
        .unwrap_err();
        assert!(err.to_string().contains("don't support task set"));

        let base_dirs = vec![dir.path().join("resource")];
        tile(&base_dirs[0], "act35side_ex02", "AS-EX-2");
        write_json(
            cache.join("40052.json"),
            &json!({"stage_name": "act35side_ex02", "difficulty": 1}),
        );
        let single_set = run_copilot(
            CopilotParams {
                uri_list: vec!["prts://s90001".into()],
                raid: RaidMode::Auto,
                ..Default::default()
            },
            &base_dirs,
            &cache,
        )
        .unwrap();
        assert_eq!(stages(&single_set), [("40052.json", false)]);
        assert_eq!(single_set.formation, Some(true));
    }

    #[test]
    fn remote_recovers_from_corrupted_cache() {
        ensure_test_server();
        let dir = tempfile::tempdir().unwrap();
        let cached = dir.path().join("40051.json");
        fs::write(&cached, "{\"stage_name\":\"unterminated").unwrap();

        let resolved = resolve(CopilotFile::Remote(40051), dir.path()).unwrap();
        assert_eq!(resolved[0].1.stage_name, "act35side_ex01");
        let on_disk: CopilotTask = json_from_file(&cached).unwrap();
        assert_eq!(on_disk.stage_name, "act35side_ex01");
    }

    #[test]
    fn sss_requires_sss_type_and_valid_loop_times() {
        let dir = tempfile::tempdir().unwrap();
        let sss = uri(&write_json(
            dir.path().join("sss.json"),
            &json!({"type": "SSS", "stage_name": "s"}),
        ));
        let params = run_sss(
            SSSCopilotParams {
                uri: sss.clone(),
                loop_times: PositiveCount::try_from(3).unwrap(),
            },
            dir.path(),
        )
        .unwrap();
        assert_eq!(params.filename.as_deref(), Some(sss.as_str()));
        assert_eq!(params.loop_times.unwrap().get(), 3);

        for value in [
            json!({"stage_name": "s"}),
            json!({"type": "Normal", "stage_name": "s"}),
        ] {
            let file = uri(&write_json(dir.path().join("other.json"), &value));
            let err = run_sss(
                SSSCopilotParams {
                    uri: file,
                    loop_times: PositiveCount::MIN,
                },
                dir.path(),
            )
            .unwrap_err();
            assert!(err.to_string().contains("not a SSS copilot file"), "{err}");
        }
    }

    #[test]
    fn sss_confirms_stage_doc_and_formation() {
        let cache = tempfile::tempdir().unwrap();
        let file = uri(&write_json(
            cache.path().join("sss.json"),
            &json!({"type": "SSS", "stage_name": "test", "doc": {"details": "read me"}}),
        ));
        let ask = |mut input: &[u8], output: &mut Vec<u8>| {
            let params = SSSCopilotParams {
                uri: file.clone(),
                loop_times: PositiveCount::MIN,
            };
            block_on(params.into_params_with_cache(
                cache.path(),
                &http(),
                &mut Resolver::io(&mut input, output),
            ))?
        };
        let mut output = Vec::new();
        assert_eq!(
            ask(b"n\ny\n\n\n", &mut output).unwrap().loop_times,
            Some(PositiveCount::MIN)
        );
        let prompts = String::from_utf8(output).unwrap();
        assert_eq!(prompts.matches("continue").count(), 3);
        assert_eq!(prompts.matches("show doc").count(), 1);
        let error = ask(b"y\nn\n", &mut Vec::new()).unwrap_err();
        assert!(matches!(
            error.downcast_ref::<maa_question::Error>(),
            Some(maa_question::Error::Io(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof
        ));
    }

    #[test]
    fn paradox_resolves_relative_and_absolute_paths() {
        let (dir, _, cache) = env();
        let rel = write_json(cache.join("rel.json"), &json!({"stage_name": "a"}));
        let abs = uri(&write_json(
            dir.path().join("abs.json"),
            &json!({"stage_name": "b"}),
        ));
        let params = ParadoxCopilotParams {
            uri_list: vec!["rel.json".to_owned(), abs.clone()],
        };
        let list = run_paradox(params, &cache).unwrap().list.unwrap();
        assert_eq!(list, ParadoxList::Paths(vec![uri(&rel), abs]));
    }

    #[test]
    fn copilot_cli_builds_params() {
        let (dir, base_dirs, cache) = env();
        tile(&base_dirs[0], "s1", "SA-1");
        let t1 = uri(&write_json(
            dir.path().join("t1.json"),
            &json!({"stage_name": "s1"}),
        ));
        let t2 = uri(&write_json(
            dir.path().join("t2.json"),
            &json!({"stage_name": "s1"}),
        ));
        let args = [
            "maa",
            "copilot",
            &t1,
            &t2,
            "--raid",
            "both",
            "--loop-times",
            "4",
            "--formation-index",
            "3",
        ];
        let crate::Command::Copilot { params, .. } = crate::command::parse_from(args).command
        else {
            panic!("Not a Copilot command")
        };
        let params = run_copilot(params, &base_dirs, &cache).unwrap();
        assert_eq!(stages(&params), [
            ("t1.json", false),
            ("t1.json", true),
            ("t2.json", false),
            ("t2.json", true)
        ]);
        assert_eq!(params.formation, Some(true));
        assert!(params.loop_times.is_none());
        assert_eq!(params.formation_index, Some(FormationIndex::Third));
    }

    #[test]
    fn ssscopilot_cli_builds_params() {
        let dir = tempfile::tempdir().unwrap();
        let path = uri(&write_json(
            dir.path().join("sss.json"),
            &json!({"type": "SSS", "stage_name": "s"}),
        ));
        let args = ["maa", "ssscopilot", &path, "--loop-times", "3"];
        let crate::Command::SSSCopilot { params, .. } = crate::command::parse_from(args).command
        else {
            panic!("Not a SSSCopilot command")
        };
        let params = run_sss(params, dir.path()).unwrap();
        assert_eq!(params.filename.as_deref(), Some(path.as_str()));
        assert_eq!(params.loop_times.unwrap().get(), 3);
    }

    #[test]
    fn paradoxcopilot_cli_builds_params() {
        let (dir, _, cache) = env();
        let p1 = uri(&write_json(
            dir.path().join("p1.json"),
            &json!({"stage_name": "a"}),
        ));
        let p2 = uri(&write_json(
            dir.path().join("p2.json"),
            &json!({"stage_name": "b"}),
        ));
        let args = ["maa", "paradoxcopilot", &p1, &p2];
        let crate::Command::ParadoxCopilot { params, .. } =
            crate::command::parse_from(args).command
        else {
            panic!("Not a ParadoxCopilot command")
        };
        let params = run_paradox(params, &cache).unwrap();
        assert_eq!(params.list.unwrap(), ParadoxList::Paths(vec![p1, p2]));
    }
}
