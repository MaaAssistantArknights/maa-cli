use std::{
    fs,
    path::{Path, PathBuf},
    sync::Once,
};

use anyhow::{Context, Result, bail};
use log::{debug, trace, warn};
use maa_types::TaskType;
use maa_value::prelude::*;
use prettytable::{Table, format, row};
use rayon::iter::{IndexedParallelIterator, IntoParallelIterator, ParallelIterator};
use ureq::http::StatusCode;

use super::{IntoParameters, TaskContext, ToTaskType};
use crate::dirs::{self, Ensure};
#[cfg(not(test))]
use crate::state::AGENT;

#[cfg(not(test))]
const COPILOT_API: &str = "https://prts.maa.plus/copilot/get/";
#[cfg(not(test))]
const COPILOT_SET_API: &str = "https://prts.maa.plus/set/get?id=";

#[cfg(test)]
const COPILOT_API: &str = "http://127.0.0.1:18080/copilot/get/";
#[cfg(test)]
const COPILOT_SET_API: &str = "http://127.0.0.1:18080/set/get?id=";

#[cfg(test)]
static AGENT: std::sync::LazyLock<ureq::Agent> =
    std::sync::LazyLock::new(ureq::Agent::new_with_defaults);

static LEGACY_URI_WARNING: Once = Once::new();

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
    #[value(alias = "3")]
    Auto,
}

impl RaidMode {
    fn extend_stage_list(
        self,
        stage_list: &mut Vec<StageOpts>,
        filename: &Path,
        stage_name: &str,
        difficulty: Option<&serde_json::Value>,
    ) -> Result<()> {
        let mut push_stage = |is_raid| {
            stage_list.push(StageOpts {
                filename: filename.to_path_buf(),
                stage_name: stage_name.to_owned(),
                is_raid,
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
                let flags = match difficulty {
                    None | Some(serde_json::Value::Null) => 0,
                    Some(value) => value
                        .as_u64()
                        .context("Copilot difficulty must be a non-negative integer")?,
                };
                if flags == 0 || flags & 1 != 0 {
                    push_stage(false);
                }
                if flags & 2 != 0 {
                    push_stage(true);
                }
                if flags != 0 && flags & 3 == 0 {
                    warn!("Skipping {stage_name}: unsupported copilot difficulty {flags}");
                }
            }
        }
        Ok(())
    }
}

fn use_copilot_list(raid: RaidMode, contains_set: bool, stages: usize) -> bool {
    stages != 1 || (matches!(raid, RaidMode::Auto) && contains_set)
}

fn append_copilot_params(
    mut params: MAAValue,
    stage_list: Vec<StageOpts>,
    list_mode: bool,
    loop_times: i32,
) -> Result<MAAValue> {
    if !list_mode {
        let stage_opt = stage_list
            .into_iter()
            .next()
            .expect("single-file mode requires exactly one copilot stage");
        insert!(params, "filename" => stage_opt.filename?, "loop_times" => loop_times);
    } else {
        if let Some(map) = params.as_mut_map() {
            if loop_times != 1 {
                warn!("loop_times is ignored when using copilot_list mode");
            }
            map.swap_remove("loop_times");
        }
        insert!(params, "copilot_list" => stage_list?);
    }
    Ok(params)
}

fn validate_loop_times(loop_times: i32) -> Result<i32> {
    anyhow::ensure!(loop_times > 0, "loop_times must be greater than 0");
    Ok(loop_times)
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
    /// Also accepts numeric values `0`, `1`, `2`, and `3`.
    #[arg(long, default_value = "normal")]
    raid: RaidMode,
    /// Enable auto formation
    ///
    /// Forced on for multiple tasks. With `--raid auto`, also forced on for a task set or when
    /// a task expands into multiple stages. Otherwise, defaults to false.
    #[arg(long)]
    formation: bool,
    /// Select which formation to use (1-4)
    ///
    /// If not provided, use the current formation
    #[arg(long)]
    formation_index: Option<i32>,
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
    support_unit_usage: Option<i32>,

    /// Use given support unit name, don't use support unit if not provided
    #[arg(long)]
    support_unit_name: Option<String>,

    /// Loop times
    #[arg(long)]
    loop_times: Option<i32>,
}

#[derive(Debug)]
struct StageOpts {
    filename: PathBuf,
    stage_name: String,
    is_raid: bool,
}

impl TryFrom<StageOpts> for MAAValue {
    type Error = maa_value::error::Error;

    fn try_from(opts: StageOpts) -> Result<Self, Self::Error> {
        Ok(object!(
            "filename" => opts.filename?,
            "stage_name" => opts.stage_name,
            "is_raid" => opts.is_raid,
        ))
    }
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
    difficulty: Option<serde_json::Value>,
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

impl ToTaskType for CopilotParams {
    fn to_task_type(&self) -> TaskType {
        TaskType::Copilot
    }
}

impl IntoParameters for CopilotParams {
    fn into_parameters_no_context(self) -> Result<MAAValue> {
        unreachable!("This method should not be called");
    }

    fn into_parameters(self, context: TaskContext<'_>) -> Result<MAAValue> {
        self.into_parameters_with_paths(
            context.default,
            context.config.resource.base_dirs(),
            dirs::copilot(),
        )
    }
}

impl CopilotParams {
    fn into_parameters_with_paths(
        self,
        default: MAAValue,
        base_dirs: &[PathBuf],
        copilot_dir: &Path,
    ) -> Result<MAAValue> {
        let loop_times = self
            .loop_times
            .unwrap_or_else(|| default.get_or("loop_times", 1));
        let loop_times = validate_loop_times(loop_times)?;

        let contains_set = if matches!(self.raid, RaidMode::Auto) {
            self.uri_list
                .iter()
                .map(|uri| CopilotFile::from_uri(uri))
                .collect::<Result<Vec<_>>>()?
                .iter()
                .any(|file| matches!(file, CopilotFile::RemoteSet(_)))
        } else {
            false
        };
        let copilot_files = resolve_copilot_uris(self.uri_list, copilot_dir)?;

        let use_sanity_potion =
            self.use_sanity_potion || default.get_or("use_sanity_potion", false);
        let add_trust = self.add_trust || default.get_or("add_trust", false);
        let ignore_requirements =
            self.ignore_requirements || default.get_or("ignore_requirements", false);

        let mut stage_list = Vec::new();
        for (_, file, copilot_task) in &copilot_files {
            let stage_id = &copilot_task.stage_name;

            let stage_info = get_stage_info(stage_id, base_dirs.iter().map(|dir| dir.as_path()))?;
            let stage_code = &stage_info.code;

            self.raid.extend_stage_list(
                &mut stage_list,
                file.as_path(),
                stage_code,
                copilot_task.difficulty.as_ref(),
            )?;
        }

        if matches!(self.raid, RaidMode::Auto) {
            anyhow::ensure!(!stage_list.is_empty(), "Copilot task list is empty");
        }
        let list_mode = use_copilot_list(self.raid, contains_set, stage_list.len());
        let is_task_list =
            copilot_files.len() > 1 || (matches!(self.raid, RaidMode::Auto) && list_mode);
        let formation = self.formation || is_task_list || default.get_or("formation", false);

        if !list_mode && matches!(self.raid, RaidMode::Auto) && stage_list[0].is_raid {
            warn!("Switch to raid mode in the game before starting this single copilot task");
        }
        if !formation {
            for (_, _, copilot_task) in &copilot_files {
                println!("Operators:\n{}", operator_table(copilot_task)?);
                println!("Please set up your formation manually");
                while !BoolInput::new(Some(true))
                    .with_description("continue")
                    .value()?
                {
                    println!("Please confirm you have set up your formation");
                }
            }
        }

        // We also want all other parameters from overlay
        let mut params = default;
        insert!(params,
            "formation" => formation,
            "use_sanity_potion" => use_sanity_potion,
            "add_trust" => add_trust,
            "ignore_requirements" => ignore_requirements,
            "formation_index" =>? self.formation_index,
            "support_unit_usage" =>? self.support_unit_usage,
            "support_unit_name" =>? self.support_unit_name
        );

        append_copilot_params(params, stage_list, list_mode, loop_times)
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
    loop_times: i32,
}

impl ToTaskType for SSSCopilotParams {
    fn to_task_type(&self) -> TaskType {
        TaskType::SSSCopilot
    }
}

impl IntoParameters for SSSCopilotParams {
    fn into_parameters_no_context(self) -> Result<MAAValue> {
        self.into_parameters_with_cache(dirs::copilot())
    }
}

impl SSSCopilotParams {
    fn into_parameters_with_cache(self, copilot_dir: &Path) -> Result<MAAValue> {
        let copilot_dir = copilot_dir.ensure()?;
        let loop_times = validate_loop_times(self.loop_times)?;

        let copilot_file = CopilotFile::from_uri(&self.uri)?;
        let mut files = Vec::new();
        copilot_file.push_path_into::<CopilotTask>(0, copilot_dir, &mut files)?;

        if files.len() != 1 {
            bail!("SSS Copilot don't support task set");
        }

        let (_, file, task) = files.pop().expect("files have length 1");

        if task.task_type.as_deref() != Some("SSS") {
            bail!("The given copilot file is not a SSS copilot file");
        }

        let stage_name = &task.stage_name;

        println!("Fight Stage: {stage_name}, please navigate to the stage manually");
        while !BoolInput::new(Some(true))
            .with_description("continue")
            .value()?
        {
            println!("Please confirm you have navigated to the stage");
        }
        println!("Core Operators:\n{}", operator_table(&task)?);
        // TODO: equipment, support unit, toolmans
        if let Some(doc) = &task.doc
            && BoolInput::new(Some(false))
                .with_description("show doc")
                .value()?
        {
            println!("{}", doc.details);
        }

        while !BoolInput::new(Some(true))
            .with_description("continue")
            .value()?
        {
            println!("Please confirm you have set up your formation");
        }

        let value = object!(
            "filename" => file?,
            "loop_times" => loop_times,
        );

        Ok(value)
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

    pub fn push_path_into<T>(
        self,
        index: usize,
        base_dir: impl AsRef<Path>,
        files: &mut Vec<(usize, PathBuf, T)>,
    ) -> Result<()>
    where
        T: serde::de::DeserializeOwned + Send,
    {
        let base_dir = base_dir.as_ref();

        #[derive(serde::Deserialize)]
        struct CopilotResponse<D> {
            status_code: u16,
            data: D,
        }

        #[derive(serde::Deserialize)]
        struct SingleData {
            content: String,
        }

        #[derive(serde::Deserialize)]
        struct SetData {
            copilot_ids: Vec<u64>,
        }

        match self {
            CopilotFile::Remote(code) => {
                let code = code.to_string();
                let json_file = base_dir.join(&code).with_extension("json");

                if json_file.is_file() {
                    debug!("Cache hit, using cached json file {}", json_file.display());
                    match json_from_file(&json_file) {
                        Ok(task) => {
                            files.push((index, json_file, task));
                            return Ok(());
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

                let url = format!("{COPILOT_API}{code}");
                debug!("Cache miss, downloading copilot from {url}");
                let mut response = AGENT
                    .get(&url)
                    .call()
                    .with_context(|| format!("Failed to send request to {url}"))?;

                let resp: CopilotResponse<SingleData> = response
                    .body_mut()
                    .read_json()
                    .with_context(|| {
                        format!("Failed to parse JSON response from {url}. The server may have disconnected or returned invalid data")
                    })?;

                if resp.status_code == StatusCode::OK {
                    let content = resp.data.content;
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

                    files.push((index, json_file, task));

                    Ok(())
                } else {
                    bail!("Request Error, code: {code}");
                }
            }
            CopilotFile::RemoteSet(code) => {
                let url = format!("{COPILOT_SET_API}{code}");
                debug!("Get copilot set from {url}");
                let mut response = AGENT
                    .get(&url)
                    .call()
                    .with_context(|| format!("Failed to send request to {url}"))?;

                let resp: CopilotResponse<SetData>= response
                    .body_mut()
                    .read_json()
                    .with_context(|| {
                        format!("Failed to parse JSON response from {url}. The server may have disconnected or returned invalid data")
                    })?;

                if resp.status_code == StatusCode::OK {
                    let ids = resp.data.copilot_ids;

                    // Download all copilot files in parallel
                    let sub_files = ids
                        .into_par_iter()
                        .try_fold(Vec::new, |mut files, id| {
                            CopilotFile::Remote(id)
                                .push_path_into::<T>(index, base_dir, &mut files)?;
                            Ok::<_, anyhow::Error>(files)
                        })
                        .try_reduce(Vec::new, |mut a, b| {
                            a.extend(b);
                            Ok(a)
                        })?;

                    files.extend(sub_files);

                    Ok(())
                } else {
                    bail!("Request Error, code: {}", code);
                }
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
                files.push((index, file, task));

                Ok(())
            }
        }
    }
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

/// Resolve a list of URIs into local copilot file paths.
///
/// This function handles downloading remote files, expanding task sets,
/// and resolving local file paths. The returned list is sorted by the
/// original URI index to preserve order.
fn resolve_copilot_uris(
    uri_list: Vec<String>,
    copilot_dir: &Path,
) -> Result<Vec<(usize, PathBuf, CopilotTask)>> {
    let copilot_dir = copilot_dir.ensure()?;

    let mut copilot_files = uri_list
        .into_par_iter()
        .enumerate()
        .try_fold(Vec::new, |mut files, (index, uri)| {
            CopilotFile::from_uri(&uri)?.push_path_into::<CopilotTask>(
                index,
                copilot_dir,
                &mut files,
            )?;
            Ok::<_, anyhow::Error>(files)
        })
        .try_reduce(Vec::new, |mut a, b| {
            a.extend(b);
            Ok(a)
        })?;
    copilot_files.sort_by_key(|(index, ..)| *index);

    Ok(copilot_files)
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

impl ToTaskType for ParadoxCopilotParams {
    fn to_task_type(&self) -> TaskType {
        TaskType::ParadoxCopilot
    }
}

impl IntoParameters for ParadoxCopilotParams {
    fn into_parameters_no_context(self) -> Result<MAAValue> {
        self.into_parameters_with_cache(dirs::copilot())
    }
}

impl ParadoxCopilotParams {
    fn into_parameters_with_cache(self, copilot_dir: &Path) -> Result<MAAValue> {
        let copilot_files = resolve_copilot_uris(self.uri_list, copilot_dir)?;

        let file_paths: Vec<PathBuf> = copilot_files.into_iter().map(|(_, file, _)| file).collect();

        Ok(object!("list" => file_paths?))
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::{env::temp_dir, fs, path::PathBuf, sync::Once, thread};

    use super::*;
    use crate::config::asst::AsstConfig;

    const TEST_SERVER_PORT: u16 = 18080;

    static INIT_SERVER: Once = Once::new();

    /// Ensures the test HTTP server is started.
    /// The server is started once and runs for the lifetime of the test process.
    fn ensure_test_server() {
        INIT_SERVER.call_once(|| {
            const MANIFEST_DIR: &str = env!("CARGO_MANIFEST_DIR");
            let fixtures_dir = PathBuf::from(MANIFEST_DIR).join("fixtures").join("copilot");

            // Start HTTP server in a background thread
            thread::spawn(move || {
                let server = tiny_http::Server::http(("127.0.0.1", TEST_SERVER_PORT))
                    .expect("Failed to bind test server");

                for request in server.incoming_requests() {
                    let url = request.url();

                    // Handle /copilot/get/{task_id}
                    if let Some(task_id) = url.strip_prefix("/copilot/get/") {
                        let file_path = fixtures_dir.join("tasks").join(format!("{task_id}.json"));

                        if let Ok(content) = fs::read_to_string(&file_path) {
                            let response = tiny_http::Response::from_string(content).with_header(
                                tiny_http::Header::from_bytes(
                                    &b"Content-Type"[..],
                                    &b"application/json"[..],
                                )
                                .unwrap(),
                            );

                            let _ = request.respond(response);
                        } else {
                            let response = tiny_http::Response::from_string(
                                r#"{"status_code": 404, "message": "Task not found"}"#,
                            )
                            .with_status_code(404);
                            let _ = request.respond(response);
                        }
                        continue;
                    }

                    // Handle /set/get?id={set_id}
                    if url.starts_with("/set/get") {
                        if let Some(query) = url.split('?').nth(1) {
                            for param in query.split('&') {
                                if let Some((key, value)) = param.split_once('=')
                                    && key == "id"
                                {
                                    let file_path =
                                        fixtures_dir.join("sets").join(format!("{value}.json"));

                                    if let Ok(content) = fs::read_to_string(&file_path) {
                                        let response = tiny_http::Response::from_string(content)
                                            .with_header(
                                                tiny_http::Header::from_bytes(
                                                    &b"Content-Type"[..],
                                                    &b"application/json"[..],
                                                )
                                                .unwrap(),
                                            );
                                        let _ = request.respond(response);
                                    } else {
                                        let response = tiny_http::Response::from_string(
                                            r#"{"status_code": 404, "message": "Set not
found"}"#,
                                        )
                                        .with_status_code(404);
                                        let _ = request.respond(response);
                                    }
                                    break;
                                }
                            }
                        }
                        continue;
                    }

                    // 404 for other paths
                    let response = tiny_http::Response::from_string(
                        r#"{"status_code": 404, "message": "Not found"}"#,
                    )
                    .with_status_code(404);
                    let _ = request.respond(response);
                }
            });

            // Wait a bit for server to start
            thread::sleep(std::time::Duration::from_millis(100));
        });
    }

    fn path_from_cache_dir(path: &str) -> String {
        use maa_str_ext::ToUtf8String;
        join!(maa_dirs::cache(), "copilot", path)
            .to_utf8_string()
            .expect("Cache directory path contains invalid UTF-8")
    }

    mod copilot_params {
        use super::*;

        #[test]
        fn auto_expands_declared_difficulty_in_gui_order() -> Result<()> {
            for (difficulty, expected) in [
                (None, vec![false]),
                (Some(serde_json::json!(null)), vec![false]),
                (Some(serde_json::json!(0)), vec![false]),
                (Some(serde_json::json!(1)), vec![false]),
                (Some(serde_json::json!(2)), vec![true]),
                (Some(serde_json::json!(3)), vec![false, true]),
                (Some(serde_json::json!(4)), vec![]),
                (Some(serde_json::json!(5)), vec![false]),
                (Some(serde_json::json!(6)), vec![true]),
                (Some(serde_json::json!(7)), vec![false, true]),
                (Some(serde_json::json!(8)), vec![]),
            ] {
                let mut stages = Vec::new();
                RaidMode::Auto.extend_stage_list(
                    &mut stages,
                    Path::new("task.json"),
                    "EX-1",
                    difficulty.as_ref(),
                )?;

                assert_eq!(
                    stages.iter().map(|stage| stage.is_raid).collect::<Vec<_>>(),
                    expected,
                    "difficulty: {difficulty:?}"
                );
                assert!(stages.iter().all(|stage| {
                    stage.filename == Path::new("task.json") && stage.stage_name == "EX-1"
                }));
            }
            Ok(())
        }

        #[test]
        fn auto_preserves_order_of_mixed_difficulties() -> Result<()> {
            let mut stages = Vec::new();
            for (name, difficulty) in [("EX-1", 1), ("EX-4", 4), ("EX-2", 3), ("EX-3", 2)] {
                RaidMode::Auto.extend_stage_list(
                    &mut stages,
                    Path::new("task.json"),
                    name,
                    Some(&serde_json::json!(difficulty)),
                )?;
            }

            assert_eq!(
                stages
                    .iter()
                    .map(|stage| (stage.stage_name.as_str(), stage.is_raid))
                    .collect::<Vec<_>>(),
                [
                    ("EX-1", false),
                    ("EX-2", false),
                    ("EX-2", true),
                    ("EX-3", true)
                ]
            );
            Ok(())
        }

        #[test]
        fn explicit_raid_modes_ignore_declared_difficulty() -> Result<()> {
            for (mode, expected) in [
                (RaidMode::Normal, vec![false]),
                (RaidMode::Raid, vec![true]),
                (RaidMode::Both, vec![false, true]),
            ] {
                let mut stages = Vec::new();
                mode.extend_stage_list(
                    &mut stages,
                    Path::new("task.json"),
                    "EX-1",
                    Some(&serde_json::json!("legacy value")),
                )?;
                assert_eq!(
                    stages.iter().map(|stage| stage.is_raid).collect::<Vec<_>>(),
                    expected
                );
            }
            Ok(())
        }

        #[test]
        fn auto_rejects_unusable_difficulty() {
            for difficulty in [serde_json::json!("invalid"), serde_json::json!(-1)] {
                let mut stages = Vec::new();
                let result = RaidMode::Auto.extend_stage_list(
                    &mut stages,
                    Path::new("task.json"),
                    "EX-1",
                    Some(&difficulty),
                );
                assert!(result.is_err(), "difficulty: {difficulty}");
                assert!(stages.is_empty());
            }
        }

        #[test]
        fn auto_preserves_single_stage_task_set_as_a_list() {
            assert!(use_copilot_list(RaidMode::Auto, true, 1));
            assert!(!use_copilot_list(RaidMode::Auto, false, 1));
            assert!(use_copilot_list(RaidMode::Auto, false, 2));
            assert!(!use_copilot_list(RaidMode::Normal, true, 1));
        }

        #[test]
        fn auto_single_raid_set_passes_raid_flag_to_core() -> Result<()> {
            let mut stages = Vec::new();
            let task: CopilotTask =
                serde_json::from_str(r#"{"stage_name":"act01_ex01","difficulty":2}"#)?;
            RaidMode::Auto.extend_stage_list(
                &mut stages,
                Path::new("task.json"),
                "EX-1",
                task.difficulty.as_ref(),
            )?;
            let list_mode = use_copilot_list(RaidMode::Auto, true, stages.len());
            let params = append_copilot_params(object!("formation" => true), stages, list_mode, 1)?;

            assert_eq!(
                params,
                object!(
                    "formation" => true,
                    "copilot_list" => [object!(
                        "filename" => PathBuf::from("task.json")?,
                        "stage_name" => "EX-1",
                        "is_raid" => true,
                    )],
                )
            );
            Ok(())
        }

        #[test]
        fn auto_missing_difficulty_deserializes_as_normal() -> Result<()> {
            let task: CopilotTask = serde_json::from_str(r#"{"stage_name":"act01_ex01"}"#)?;
            let mut stages = Vec::new();
            RaidMode::Auto.extend_stage_list(
                &mut stages,
                Path::new("task.json"),
                "EX-1",
                task.difficulty.as_ref(),
            )?;
            assert_eq!(stages.len(), 1);
            assert!(!stages[0].is_raid);
            Ok(())
        }

        mod to_task_type {
            use super::*;

            #[test]
            fn to_task_type() {
                let params = CopilotParams::default();
                assert_eq!(params.to_task_type(), TaskType::Copilot);
            }
        }

        mod into_parameters {
            use super::*;

            fn parse<I, T>(args: I) -> Result<MAAValue>
            where
                I: IntoIterator<Item = T>,
                T: Into<std::ffi::OsString> + Clone,
            {
                parse_with_default(args, MAAValue::default())
            }

            fn parse_with_default<I, T>(args: I, default: MAAValue) -> Result<MAAValue>
            where
                I: IntoIterator<Item = T>,
                T: Into<std::ffi::OsString> + Clone,
            {
                let config = AsstConfig::default();
                let command = crate::command::parse_from(args).command;
                match command {
                    crate::Command::Copilot { params, .. } => params.into_parameters(TaskContext {
                        default,
                        config: &config,
                    }),
                    _ => panic!("Not a Copilot command"),
                }
            }

            #[test]
            fn auto_task_sets_construct_core_parameters() -> Result<()> {
                ensure_test_server();
                let temp = tempfile::tempdir()?;
                let resources = temp.path().join("resource");
                let tiles = resources.join("Arknights-Tile-Pos");
                let cache = temp.path().join("copilot");
                fs::create_dir_all(&tiles)?;
                fs::write(tiles.join("act35side_ex02.json"), r#"{"code":"AS-EX-2"}"#)?;
                fs::write(tiles.join("act35side_ex01.json"), r#"{"code":"AS-EX-1"}"#)?;

                // Reuse the full fixture, changing only the cached copy to cover a raid-only task.
                fs::create_dir_all(&cache)?;
                let mut tasks = Vec::new();
                CopilotFile::Remote(40052)
                    .push_path_into::<serde_json::Value>(0, &cache, &mut tasks)?;
                let (_, path, mut task) = tasks.pop().context("Missing copilot fixture")?;
                task["difficulty"] = serde_json::json!(2);
                maa_atomic_fs::write(&path, serde_json::to_vec(&task)?)?;

                let parse_set = |uri| -> Result<MAAValue> {
                    let command =
                        crate::command::parse_from(["maa", "copilot", uri, "--raid", "auto"])
                            .command;
                    match command {
                        crate::Command::Copilot { params, .. } => params
                            .into_parameters_with_paths(
                                MAAValue::default(),
                                std::slice::from_ref(&resources),
                                &cache,
                            ),
                        _ => panic!("Not a Copilot command"),
                    }
                };

                let one_stage = parse_set("prts://s90001")?;
                assert_eq!(
                    one_stage,
                    object!(
                        "copilot_list" => [object!(
                            "filename" => cache.join("40052.json")?,
                            "stage_name" => "AS-EX-2",
                            "is_raid" => true,
                        )],
                        "formation" => true,
                        "use_sanity_potion" => false,
                        "add_trust" => false,
                        "ignore_requirements" => false,
                    )
                );

                let mixed = parse_set("prts://s90002")?;
                assert_eq!(
                    mixed,
                    object!(
                        "copilot_list" => [
                            object!(
                                "filename" => cache.join("40052.json")?,
                                "stage_name" => "AS-EX-2",
                                "is_raid" => true,
                            ),
                            object!(
                                "filename" => cache.join("40051.json")?,
                                "stage_name" => "AS-EX-1",
                                "is_raid" => false,
                            ),
                            object!(
                                "filename" => cache.join("40051.json")?,
                                "stage_name" => "AS-EX-1",
                                "is_raid" => true,
                            ),
                        ],
                        "formation" => true,
                        "use_sanity_potion" => false,
                        "add_trust" => false,
                        "ignore_requirements" => false,
                    )
                );
                Ok(())
            }

            fn parse_auto_single_task(
                difficulty: u8,
                formation: bool,
            ) -> Result<(tempfile::TempDir, MAAValue)> {
                let temp = tempfile::tempdir()?;
                let resources = temp.path().join("resource");
                let tiles = resources.join("Arknights-Tile-Pos");
                let task = temp.path().join("task.json");
                let cache = temp.path().join("copilot");
                fs::create_dir_all(&tiles)?;
                fs::write(tiles.join("act_test_ex01.json"), r#"{"code":"TEST-EX-1"}"#)?;
                fs::write(
                    &task,
                    serde_json::to_vec(&serde_json::json!({
                        "stage_name": "act_test_ex01",
                        "difficulty": difficulty,
                    }))?,
                )?;

                let task_path = task.to_str().context("test task path is not UTF-8")?;
                let mut args = vec!["maa", "copilot", task_path, "--raid", "auto"];
                if formation {
                    args.push("--formation");
                }
                let command = crate::command::parse_from(args).command;
                let params = match command {
                    crate::Command::Copilot { params, .. } => params.into_parameters_with_paths(
                        MAAValue::default(),
                        std::slice::from_ref(&resources),
                        &cache,
                    )?,
                    _ => panic!("Not a Copilot command"),
                };
                Ok((temp, params))
            }

            #[test]
            fn auto_single_task_with_both_difficulties_enables_formation() -> Result<()> {
                let (temp, params) = parse_auto_single_task(3, false)?;
                let task = temp.path().join("task.json");
                assert_eq!(
                    params,
                    object!(
                        "copilot_list" => [
                            object!(
                                "filename" => task.clone()?,
                                "stage_name" => "TEST-EX-1",
                                "is_raid" => false,
                            ),
                            object!(
                                "filename" => task?,
                                "stage_name" => "TEST-EX-1",
                                "is_raid" => true,
                            ),
                        ],
                        "formation" => true,
                        "use_sanity_potion" => false,
                        "add_trust" => false,
                        "ignore_requirements" => false,
                    )
                );
                Ok(())
            }

            #[test]
            fn auto_single_raid_task_keeps_filename_mode() -> Result<()> {
                let (temp, params) = parse_auto_single_task(2, true)?;
                assert_eq!(
                    params,
                    object!(
                        "filename" => temp.path().join("task.json")?,
                        "loop_times" => 1,
                        "formation" => true,
                        "use_sanity_potion" => false,
                        "add_trust" => false,
                        "ignore_requirements" => false,
                    )
                );
                Ok(())
            }

            #[test]
            #[ignore = "requires installed resources"]
            fn single_task() {
                ensure_test_server();

                if std::env::var_os("SKIP_CORE_TEST").is_some() {
                    return;
                }

                let params = parse(["maa", "copilot", "maa://40051"]).unwrap();

                assert_eq!(
                    params,
                    object!(
                        "filename" => path_from_cache_dir("40051.json"),
                        "loop_times" => 1,
                        "formation" => false,
                        "use_sanity_potion" => false,
                        "add_trust" => false,
                        "ignore_requirements" => false,
                    ),
                );
            }

            #[test]
            #[ignore = "requires installed resources"]
            fn with_all_options() {
                ensure_test_server();

                if std::env::var_os("SKIP_CORE_TEST").is_some() {
                    return;
                }

                let params = parse([
                    "maa",
                    "copilot",
                    "maa://40051",
                    "--raid=raid",
                    "--formation",
                    "--use-sanity-potion",
                    "--add-trust",
                    "--loop-times",
                    "3",
                    "--formation-index",
                    "4",
                    "--support-unit-name",
                    "维什戴尔",
                ])
                .unwrap();

                assert_eq!(
                    params,
                    object!(
                        "filename" => path_from_cache_dir("40051.json"),
                        "loop_times" => 3,
                        "formation" => true,
                        "use_sanity_potion" => true,
                        "add_trust" => true,
                        "ignore_requirements" => false,
                        "formation_index" => 4,
                        "support_unit_name" => "维什戴尔",
                    ),
                );
            }

            #[test]
            #[ignore = "requires installed resources"]
            fn with_formation_index() {
                ensure_test_server();

                if std::env::var_os("SKIP_CORE_TEST").is_some() {
                    return;
                }

                let params =
                    parse(["maa", "copilot", "maa://40051", "--formation-index", "4"]).unwrap();

                assert_eq!(
                    params,
                    object!(
                        "filename" => path_from_cache_dir("40051.json"),
                        "loop_times" => 1,
                        "formation" => false,
                        "use_sanity_potion" => false,
                        "add_trust" => false,
                        "ignore_requirements" => false,
                        "formation_index" => 4,
                    ),
                );
            }

            #[test]
            #[ignore = "requires installed resources"]
            fn raid_mode_both() {
                ensure_test_server();

                if std::env::var_os("SKIP_CORE_TEST").is_some() {
                    return;
                }

                let params = parse([
                    "maa",
                    "copilot",
                    "maa://40051",
                    "--raid",
                    "both",
                    "--formation",
                ])
                .unwrap();

                assert_eq!(
                    params,
                    object!(
                        "copilot_list" => [object!(
                            "filename" => path_from_cache_dir("40051.json"),
                            "stage_name" => "AS-EX-1",
                            "is_raid" => false,
                        ),
                        object!(
                            "filename" => path_from_cache_dir("40051.json"),
                            "stage_name" => "AS-EX-1",
                            "is_raid" => true,
                        )],
                        "formation" => true,
                        "use_sanity_potion" => false,
                        "add_trust" => false,
                        "ignore_requirements" => false,
                    ),
                );
            }

            fn parse_raid_mode<I, T>(args: I) -> std::result::Result<RaidMode, clap::Error>
            where
                I: IntoIterator<Item = T>,
                T: Into<std::ffi::OsString> + Clone,
            {
                use clap::Parser;

                let command = crate::command::Cli::try_parse_from(args)?.command;
                match command {
                    crate::Command::Copilot { params, .. } => Ok(params.raid),
                    _ => panic!("Not a Copilot command"),
                }
            }

            #[test]
            fn parse_raid_mode_accepts_named_and_numeric_values() {
                for (mode, name, num) in [
                    (RaidMode::Normal, "normal", "0"),
                    (RaidMode::Raid, "raid", "1"),
                    (RaidMode::Both, "both", "2"),
                    (RaidMode::Auto, "auto", "3"),
                ] {
                    let raid_mode =
                        parse_raid_mode(["maa", "copilot", "maa://40051", "--raid", name]).unwrap();

                    assert_eq!(raid_mode, mode);

                    let num_mode =
                        parse_raid_mode(["maa", "copilot", "maa://40051", "--raid", num]).unwrap();

                    assert_eq!(num_mode, mode);
                }
            }

            #[test]
            fn parse_raid_mode_accepts_auto() {
                let mode = parse_raid_mode(["maa", "copilot", "prts://s123", "--raid", "auto"])
                    .expect("auto should be a supported raid mode");
                assert_eq!(mode, RaidMode::Auto);
            }

            #[test]
            #[ignore = "requires installed resources"]
            fn multiple_tasks() {
                ensure_test_server();

                if std::env::var_os("SKIP_CORE_TEST").is_some() {
                    return;
                }

                let params = parse(["maa", "copilot", "maa://40051", "maa://40052"]).unwrap();

                assert_eq!(
                    params,
                    object!(
                        "copilot_list" => [object!(
                            "filename" => path_from_cache_dir("40051.json"),
                            "stage_name" => "AS-EX-1",
                            "is_raid" => false,
                        ),
                        object!(
                            "filename" => path_from_cache_dir("40052.json"),
                            "stage_name" => "AS-EX-2",
                            "is_raid" => false,
                        )],
                        "formation" => true,
                        "use_sanity_potion" => false,
                        "add_trust" => false,
                        "ignore_requirements" => false,
                    ),
                );
            }

            #[test]
            fn parse_raid_mode_rejects_invalid_value() {
                let result = parse_raid_mode(["maa", "copilot", "maa://40051", "--raid", "4"]);

                assert!(result.is_err());
                assert!(
                    result
                        .expect_err("invalid raid mode should fail in clap")
                        .to_string()
                        .contains("invalid value '4'")
                );
            }

            #[test]
            fn invalid_loop_times() {
                let result = parse(["maa", "copilot", "maa://40051", "--loop-times", "0"]);

                assert!(result.is_err());
                assert!(
                    result
                        .unwrap_err()
                        .to_string()
                        .contains("loop_times must be greater than 0")
                );
            }

            #[test]
            fn invalid_default_loop_times() {
                let result = parse_with_default(
                    ["maa", "copilot", "maa://40051"],
                    object!("loop_times" => 0),
                );

                assert!(result.is_err());
                assert!(
                    result
                        .unwrap_err()
                        .to_string()
                        .contains("loop_times must be greater than 0")
                );
            }

            #[test]
            fn non_existent_local_file() {
                let result = parse(["maa", "copilot", "non_existent_file.json"]);
                assert!(result.is_err());
            }

            #[test]
            #[ignore = "requires installed resources"]
            fn with_default_formation() {
                ensure_test_server();

                if std::env::var_os("SKIP_CORE_TEST").is_some() {
                    return;
                }

                let default = object!("formation" => true);
                let params =
                    parse_with_default(["maa", "copilot", "maa://40051"], default).unwrap();

                assert_eq!(
                    params,
                    object!(
                        "filename" => path_from_cache_dir("40051.json"),
                        "loop_times" => 1,
                        "formation" => true,
                        "use_sanity_potion" => false,
                        "add_trust" => false,
                        "ignore_requirements" => false,
                    ),
                );
            }

            #[test]
            #[ignore = "requires installed resources"]
            fn with_default_use_sanity_potion() {
                ensure_test_server();

                if std::env::var_os("SKIP_CORE_TEST").is_some() {
                    return;
                }

                let default = object!("use_sanity_potion" => true);
                let params =
                    parse_with_default(["maa", "copilot", "maa://40051"], default).unwrap();

                assert_eq!(
                    params,
                    object!(
                        "filename" => path_from_cache_dir("40051.json"),
                        "loop_times" => 1,
                        "formation" => false,
                        "use_sanity_potion" => true,
                        "add_trust" => false,
                        "ignore_requirements" => false,
                    ),
                );
            }

            #[test]
            #[ignore = "requires installed resources"]
            fn with_default_add_trust() {
                ensure_test_server();

                if std::env::var_os("SKIP_CORE_TEST").is_some() {
                    return;
                }

                let default = object!("add_trust" => true);
                let params =
                    parse_with_default(["maa", "copilot", "maa://40051"], default).unwrap();

                assert_eq!(
                    params,
                    object!(
                        "filename" => path_from_cache_dir("40051.json"),
                        "loop_times" => 1,
                        "formation" => false,
                        "use_sanity_potion" => false,
                        "add_trust" => true,
                        "ignore_requirements" => false,
                    ),
                );
            }

            #[test]
            #[ignore = "requires installed resources"]
            fn with_extra_default() {
                ensure_test_server();

                if std::env::var_os("SKIP_CORE_TEST").is_some() {
                    return;
                }

                let default = object!("__extra_param___" => true);
                let params =
                    parse_with_default(["maa", "copilot", "maa://40051"], default).unwrap();

                assert_eq!(
                    params,
                    object!(
                        "filename" => path_from_cache_dir("40051.json"),
                        "loop_times" => 1,
                        "formation" => false,
                        "use_sanity_potion" => false,
                        "add_trust" => false,
                        "ignore_requirements" => false,
                        "__extra_param___" => true,
                    ),
                );
            }

            #[test]
            #[ignore = "requires installed resources"]
            fn cli_overrides_default() {
                ensure_test_server();

                if std::env::var_os("SKIP_CORE_TEST").is_some() {
                    return;
                }

                // Default says formation is true, but CLI explicitly sets it to false
                // CLI should win
                let default = object!(
                    "formation" => true,
                    "use_sanity_potion" => true,
                );
                let params =
                    parse_with_default(["maa", "copilot", "maa://40051", "--formation"], default)
                        .unwrap();

                assert_eq!(
                    params,
                    object!(
                        "filename" => path_from_cache_dir("40051.json"),
                        "loop_times" => 1,
                        "formation" => true,
                        "use_sanity_potion" => true,
                        "add_trust" => false,
                        "ignore_requirements" => false,
                    ),
                );
            }

            #[test]
            #[ignore = "requires installed resources"]
            fn with_default_loop_times() {
                ensure_test_server();

                if std::env::var_os("SKIP_CORE_TEST").is_some() {
                    return;
                }

                let default = object!("loop_times" => 3);
                let params =
                    parse_with_default(["maa", "copilot", "maa://40051"], default).unwrap();

                assert_eq!(
                    params,
                    object!(
                        "filename" => path_from_cache_dir("40051.json"),
                        "loop_times" => 3,
                        "formation" => false,
                        "use_sanity_potion" => false,
                        "add_trust" => false,
                        "ignore_requirements" => false,
                    ),
                );
            }

            #[test]
            #[ignore = "requires installed resources"]
            fn cli_loop_times_overrides_default() {
                ensure_test_server();

                if std::env::var_os("SKIP_CORE_TEST").is_some() {
                    return;
                }

                let default = object!("loop_times" => 3);
                let params = parse_with_default(
                    ["maa", "copilot", "maa://40051", "--loop-times", "2"],
                    default,
                )
                .unwrap();

                assert_eq!(
                    params,
                    object!(
                        "filename" => path_from_cache_dir("40051.json"),
                        "loop_times" => 2,
                        "formation" => false,
                        "use_sanity_potion" => false,
                        "add_trust" => false,
                        "ignore_requirements" => false,
                    ),
                );
            }

            #[test]
            #[ignore = "requires installed resources"]
            fn multiple_tasks_overrides_default_formation() {
                ensure_test_server();

                if std::env::var_os("SKIP_CORE_TEST").is_some() {
                    return;
                }

                // Default says formation is false, but multiple tasks force it to true
                let default = object!("formation" => false);
                let params =
                    parse_with_default(["maa", "copilot", "maa://40051", "maa://40052"], default)
                        .unwrap();

                assert_eq!(
                    params,
                    object!(
                        "copilot_list" => [object!(
                            "filename" => path_from_cache_dir("40051.json"),
                            "stage_name" => "AS-EX-1",
                            "is_raid" => false,
                        ),
                        object!(
                            "filename" => path_from_cache_dir("40052.json"),
                            "stage_name" => "AS-EX-2",
                            "is_raid" => false,
                        )],
                        "formation" => true,
                        "use_sanity_potion" => false,
                        "add_trust" => false,
                        "ignore_requirements" => false,
                    ),
                );
            }

            #[test]
            #[ignore = "requires installed resources"]
            fn multiple_tasks_ignore_default_loop_times() {
                ensure_test_server();

                if std::env::var_os("SKIP_CORE_TEST").is_some() {
                    return;
                }

                let default = object!("loop_times" => 3);
                let params =
                    parse_with_default(["maa", "copilot", "maa://40051", "maa://40052"], default)
                        .unwrap();

                assert_eq!(
                    params,
                    object!(
                        "copilot_list" => [object!(
                            "filename" => path_from_cache_dir("40051.json"),
                            "stage_name" => "AS-EX-1",
                            "is_raid" => false,
                        ),
                        object!(
                            "filename" => path_from_cache_dir("40052.json"),
                            "stage_name" => "AS-EX-2",
                            "is_raid" => false,
                        )],
                        "formation" => true,
                        "use_sanity_potion" => false,
                        "add_trust" => false,
                        "ignore_requirements" => false,
                    ),
                );
            }

            #[test]
            #[ignore = "requires installed resources"]
            fn multiple_tasks_ignore_cli_loop_times() {
                ensure_test_server();

                if std::env::var_os("SKIP_CORE_TEST").is_some() {
                    return;
                }

                let params = parse([
                    "maa",
                    "copilot",
                    "maa://40051",
                    "maa://40052",
                    "--loop-times",
                    "2",
                ])
                .unwrap();

                assert_eq!(
                    params,
                    object!(
                        "copilot_list" => [object!(
                            "filename" => path_from_cache_dir("40051.json"),
                            "stage_name" => "AS-EX-1",
                            "is_raid" => false,
                        ),
                        object!(
                            "filename" => path_from_cache_dir("40052.json"),
                            "stage_name" => "AS-EX-2",
                            "is_raid" => false,
                        )],
                        "formation" => true,
                        "use_sanity_potion" => false,
                        "add_trust" => false,
                        "ignore_requirements" => false,
                    ),
                );
            }

            #[test]
            #[should_panic]
            fn into_parameters_no_context_should_panic() {
                let cmd = crate::command::parse_from(["maa", "copilot", "maa://40051"]).command;
                let _ = match cmd {
                    crate::Command::Copilot { params, .. } => params.into_parameters_no_context(),
                    _ => panic!("Unexpected command"),
                };
            }
        }

        mod get_stage_info {
            use super::*;

            #[test]
            fn from_id() {
                // We don't use dirs::find_resource() here, because it is unreliable in tests
                // due to some tests may change return value of it.
                let resource_dir = if let Some(resource) = std::env::var_os("MAA_RESOURCE") {
                    PathBuf::from(resource)
                } else {
                    return; // Skip test if resource is not provided
                };

                let arknights_tile_pos = resource_dir.join("Arknights-Tile-Pos");
                arknights_tile_pos.ensure().unwrap();

                let stage_id = "act35side_ex01";

                let stage_info =
                    super::get_stage_info(stage_id, std::slice::from_ref(&resource_dir)).unwrap();

                assert_eq!(stage_info.code, "AS-EX-1");
            }
        }
    }

    mod sss_copilot_params {
        use super::*;

        mod to_task_type {
            use super::*;

            #[test]
            fn returns_sss_copilot() {
                let params = SSSCopilotParams {
                    uri: "maa://40051".to_string(),
                    loop_times: 2,
                };

                assert_eq!(params.to_task_type(), TaskType::SSSCopilot);
            }
        }

        mod into_parameters {
            use super::*;

            fn parse<I, T>(args: I, copilot_dir: &Path) -> Result<MAAValue>
            where
                I: IntoIterator<Item = T>,
                T: Into<std::ffi::OsString> + Clone,
            {
                let command = crate::command::parse_from(args).command;
                match command {
                    crate::Command::SSSCopilot { params, .. } => {
                        params.into_parameters_with_cache(copilot_dir)
                    }
                    _ => panic!("Not a SSSCopilot command"),
                }
            }

            #[test]
            fn rejects_non_sss_copilot() -> Result<()> {
                ensure_test_server();
                let cache = tempfile::tempdir()?;

                let error = parse(["maa", "ssscopilot", "maa://40051"], cache.path())
                    .expect_err("non-SSS copilot should be rejected");

                assert_eq!(
                    error.to_string(),
                    "The given copilot file is not a SSS copilot file"
                );
                Ok(())
            }

            #[test]
            fn default_loop_times() -> Result<()> {
                ensure_test_server();
                let cache = tempfile::tempdir()?;
                let copilot_dir = cache.path().join("copilot");

                let params = parse(["maa", "ssscopilot", "maa://40451"], &copilot_dir)?;

                assert_eq!(
                    params,
                    object!("filename" => copilot_dir.join("40451.json")?, "loop_times" => 1)
                );
                assert!(copilot_dir.join("40451.json").is_file());
                Ok(())
            }

            #[test]
            fn custom_loop_times() -> Result<()> {
                ensure_test_server();
                let cache = tempfile::tempdir()?;

                let params = parse(
                    ["maa", "ssscopilot", "maa://40451", "--loop-times", "2"],
                    cache.path(),
                )?;

                assert_eq!(
                    params,
                    object!("filename" => cache.path().join("40451.json")?, "loop_times" => 2)
                );
                Ok(())
            }

            #[test]
            fn rejects_task_set() -> Result<()> {
                ensure_test_server();
                let cache = tempfile::tempdir()?;

                let error = parse(["maa", "ssscopilot", "maa://23125s"], cache.path())
                    .expect_err("SSS copilot task sets should be rejected");

                assert_eq!(error.to_string(), "SSS Copilot don't support task set");
                Ok(())
            }

            #[test]
            fn rejects_invalid_loop_times() -> Result<()> {
                ensure_test_server();
                let cache = tempfile::tempdir()?;

                let error = parse(
                    ["maa", "ssscopilot", "maa://40451", "--loop-times", "0"],
                    cache.path(),
                )
                .expect_err("invalid loop_times should be rejected");

                assert_eq!(error.to_string(), "loop_times must be greater than 0");
                Ok(())
            }
        }
    }

    mod copilot_file {
        use super::*;

        mod from_uri {
            use super::*;

            #[test]
            fn invalid_code() {
                assert!(CopilotFile::from_uri("prts://xyz").is_err());
                assert!(CopilotFile::from_uri("prts://s").is_err());
                assert!(CopilotFile::from_uri("maa://xyz").is_err());
            }

            #[test]
            fn remote_set() {
                assert_eq!(
                    CopilotFile::from_uri("prts://s20001").unwrap(),
                    CopilotFile::RemoteSet(20001)
                );
            }

            #[test]
            fn remote() {
                assert_eq!(
                    CopilotFile::from_uri("prts://30001").unwrap(),
                    CopilotFile::Remote(30001)
                );
            }

            #[test]
            fn legacy_remote_remains_supported() {
                assert_eq!(
                    CopilotFile::from_uri("maa://30001").unwrap(),
                    CopilotFile::Remote(30001)
                );
                assert_eq!(
                    CopilotFile::from_uri("maa://20001s").unwrap(),
                    CopilotFile::RemoteSet(20001)
                );
            }

            #[test]
            fn local_with_file_scheme() {
                assert_eq!(
                    CopilotFile::from_uri("file://file.json").unwrap(),
                    CopilotFile::Local(PathBuf::from("file.json"))
                );
            }

            #[test]
            fn local_without_scheme() {
                assert_eq!(
                    CopilotFile::from_uri("file.json").unwrap(),
                    CopilotFile::Local(PathBuf::from("file.json"))
                );
            }

            #[test]
            fn with_whitespace() {
                assert_eq!(
                    CopilotFile::from_uri("  prts://30001  ").unwrap(),
                    CopilotFile::Remote(30001)
                );

                assert_eq!(
                    CopilotFile::from_uri("  file.json  ").unwrap(),
                    CopilotFile::Local(PathBuf::from("file.json"))
                );
            }
        }

        mod push_path_into {
            use super::*;

            // Helper function to test push_path_into
            fn assert_push_path_into(
                uri: &str,
                index: usize,
                base_dir: &Path,
                expected_paths: &[PathBuf],
            ) {
                let mut files = Vec::new();
                CopilotFile::from_uri(uri)
                    .unwrap()
                    .push_path_into::<CopilotTask>(index, base_dir, &mut files)
                    .unwrap();

                assert_eq!(files.len(), expected_paths.len());
                for (i, expected_path) in expected_paths.iter().enumerate() {
                    assert_eq!(files[i].0, index);
                    assert_eq!(&files[i].1, expected_path);
                }
            }

            #[test]
            fn remote() {
                ensure_test_server();

                let test_root = temp_dir().join("maa-test-push-path-into-remote");
                fs::create_dir_all(&test_root).unwrap();

                let _ = fs::remove_file(test_root.join("40051.json"));

                assert_push_path_into(
                    "maa://40051",
                    0,
                    &test_root,
                    &[test_root.join("40051.json")],
                );

                fs::remove_dir_all(&test_root).unwrap();
            }

            #[test]
            fn remote_uses_cache() {
                ensure_test_server();

                let test_root = temp_dir().join("maa-test-push-path-into-cache");
                fs::create_dir_all(&test_root).unwrap();

                // First call downloads the file
                assert_push_path_into(
                    "maa://40051",
                    0,
                    &test_root,
                    &[test_root.join("40051.json")],
                );

                // Second call should use cache
                assert_push_path_into(
                    "maa://40051",
                    0,
                    &test_root,
                    &[test_root.join("40051.json")],
                );

                fs::remove_dir_all(&test_root).unwrap();
            }

            #[test]
            fn remote_recovers_from_corrupted_cache() {
                ensure_test_server();

                let test_root = temp_dir().join("maa-test-push-path-into-invalid-cache");
                fs::create_dir_all(&test_root).unwrap();

                let cached_file = test_root.join("40051.json");
                fs::write(&cached_file, "{\"stage_name\":\"unterminated").unwrap();

                // Should transparently re-download and succeed despite the corrupt cache
                assert_push_path_into(
                    "maa://40051",
                    0,
                    &test_root,
                    &[test_root.join("40051.json")],
                );

                // The re-downloaded cache must be valid JSON now
                let task: CopilotTask = json_from_file(&cached_file).unwrap();
                assert!(!task.stage_name.is_empty());

                fs::remove_dir_all(&test_root).unwrap();
            }

            #[test]
            fn remote_set() {
                ensure_test_server();

                let test_root = temp_dir().join("maa-test-push-path-into-set");
                fs::create_dir_all(&test_root).unwrap();

                // Clean up any cached files from previous runs
                for id in [40051, 40052, 40053, 40055, 40056, 40057, 40058, 40059] {
                    let _ = fs::remove_file(test_root.join(format!("{id}.json")));
                }

                let expected_paths: Vec<PathBuf> =
                    [40051, 40052, 40053, 40055, 40056, 40057, 40058, 40059]
                        .iter()
                        .map(|id| test_root.join(format!("{id}.json")))
                        .collect();

                assert_push_path_into("maa://23125s", 0, &test_root, &expected_paths);

                fs::remove_dir_all(&test_root).unwrap();
            }

            #[test]
            fn local_absolute() {
                ensure_test_server();

                let test_root = temp_dir().join("maa-test-push-path-into-local-abs");
                fs::create_dir_all(&test_root).unwrap();

                let test_file = test_root.join("123234.json");
                let test_content = serde_json::json!({
                  "minimum_required": "v4.0.0",
                  "stage_name": "act25side_01",
                  "actions": [{ "type": "SpeedUp" }],
                  "groups": [],
                  "opers": [],
                });

                serde_json::to_writer(fs::File::create(&test_file).unwrap(), &test_content)
                    .unwrap();

                assert_push_path_into(
                    test_file.to_str().unwrap(),
                    0,
                    &test_root,
                    std::slice::from_ref(&test_file),
                );

                fs::remove_dir_all(&test_root).unwrap();
            }

            #[test]
            fn local_relative() {
                let test_root = temp_dir().join("maa-test-push-path-into-local-rel");
                fs::create_dir_all(&test_root).unwrap();

                let test_file = test_root.join("file.json");
                let test_content = serde_json::json!({
                    "minimum_required": "v4.0.0",
                    "stage_name": "act25side_01",
                    "actions": [{ "type": "SpeedUp" }],
                    "groups": [],
                    "opers": [],
                });
                serde_json::to_writer(fs::File::create(&test_file).unwrap(), &test_content)
                    .unwrap();

                assert_push_path_into("file.json", 0, &test_root, &[test_file]);

                fs::remove_dir_all(&test_root).unwrap();
            }

            #[test]
            fn local_nonexistent_file_returns_error() {
                let test_root = temp_dir().join("maa-test-push-path-into-local-nonexistent");
                fs::create_dir_all(&test_root).unwrap();

                let mut files = Vec::new();
                let result =
                    CopilotFile::from_uri(test_root.join("nonexistent.json").to_str().unwrap())
                        .unwrap()
                        .push_path_into::<CopilotTask>(0, &test_root, &mut files);

                assert!(result.is_err());
                assert!(files.is_empty());

                fs::remove_dir_all(&test_root).unwrap();
            }

            #[test]
            fn local_invalid_json_returns_error() {
                let test_root = temp_dir().join("maa-test-push-path-into-local-invalid");
                fs::create_dir_all(&test_root).unwrap();

                let bad_file = test_root.join("bad.json");
                fs::write(&bad_file, "{\"stage_name\":\"unterminated").unwrap();

                let mut files = Vec::new();
                let result = CopilotFile::from_uri(bad_file.to_str().unwrap())
                    .unwrap()
                    .push_path_into::<CopilotTask>(0, &test_root, &mut files);

                assert!(result.is_err());
                assert!(files.is_empty());

                fs::remove_dir_all(&test_root).unwrap();
            }

            #[test]
            fn preserves_index() {
                ensure_test_server();

                let test_root = temp_dir().join("maa-test-push-path-into-index");
                fs::create_dir_all(&test_root).unwrap();

                let _ = fs::remove_file(test_root.join("40051.json"));

                // Test with different indices
                for index in [0, 1, 5, 100] {
                    let mut files = Vec::new();
                    CopilotFile::from_uri("maa://40051")
                        .unwrap()
                        .push_path_into::<CopilotTask>(index, &test_root, &mut files)
                        .unwrap();

                    assert_eq!(files[0].0, index);
                }

                fs::remove_dir_all(&test_root).unwrap();
            }

            #[test]
            fn non_existent_remote_task() {
                ensure_test_server();

                let test_root = temp_dir().join("maa-test-push-path-into-non-existent-remote");
                fs::create_dir_all(&test_root).unwrap();

                let mut files = Vec::new();
                let result = CopilotFile::from_uri("maa://999999")
                    .unwrap()
                    .push_path_into::<CopilotTask>(0, &test_root, &mut files);

                assert!(result.is_err());
                assert!(files.is_empty());

                fs::remove_dir_all(&test_root).unwrap();
            }

            #[test]
            fn non_existent_remote_set() {
                ensure_test_server();

                let test_root = temp_dir().join("maa-test-push-path-into-non-existent-set");
                fs::create_dir_all(&test_root).unwrap();

                let mut files = Vec::new();
                let result = CopilotFile::from_uri("maa://999999s")
                    .unwrap()
                    .push_path_into::<CopilotTask>(0, &test_root, &mut files);

                assert!(result.is_err());
                assert!(files.is_empty());

                fs::remove_dir_all(&test_root).unwrap();
            }
        }
    }

    #[test]
    fn gen_operator_table() {
        let json = serde_json::json!({
            "stage_name": "test_stage",
            "groups": [
              {
                "name": "行医",
                "opers": [
                  {
                    "name": "纯烬艾雅法拉",
                    "skill": 1,
                    "skill_usage": 0
                  },
                  {
                    "name": "蜜莓",
                    "skill": 1,
                    "skill_usage": 0
                  }
                ]
              }
            ],
            "opers": [
              {
                "name": "桃金娘",
                "skill": 1,
                "skill_usage": 1
              },
              {
                "name": "夜莺",
                "skill": 3,
                "skill_usage": 0
              }
            ]
        });

        let mut expected_table = Table::new();
        expected_table.set_format(*format::consts::FORMAT_NO_LINESEP_WITH_TITLE);
        expected_table.set_titles(row!["NAME", "SKILL"]);
        expected_table.add_row(row!["桃金娘", 1]);
        expected_table.add_row(row!["夜莺", 3]);

        let mut sub_table = Table::new();
        sub_table.set_format(*format::consts::FORMAT_NO_LINESEP);
        sub_table.add_row(row!["纯烬艾雅法拉", 1]);
        sub_table.add_row(row!["蜜莓", 1]);
        expected_table.add_row(row!["\n[行医]", sub_table]);

        let task: CopilotTask = serde_json::from_value(json).unwrap();
        assert_eq!(operator_table(&task).unwrap(), expected_table);
    }

    #[test]
    fn gen_operator_table_defaults_missing_skill() {
        let json = serde_json::json!({
                "stage_name": "test_stage",
                "groups": [],
                "opers": [
                    {
                        "name": "U-Official"
                    }
                ]
        });

        let mut expected_table = Table::new();
        expected_table.set_format(*format::consts::FORMAT_NO_LINESEP_WITH_TITLE);
        expected_table.set_titles(row!["NAME", "SKILL"]);
        expected_table.add_row(row!["U-Official", 0]);

        let task: CopilotTask = serde_json::from_value(json).unwrap();
        assert_eq!(operator_table(&task).unwrap(), expected_table);
    }

    mod paradox_copilot_params {
        use super::*;

        mod to_task_type {
            use super::*;

            #[test]
            fn returns_paradox_copilot() {
                let params = ParadoxCopilotParams::default();
                assert_eq!(params.to_task_type(), TaskType::ParadoxCopilot);
            }
        }

        mod into_parameters {
            use super::*;

            fn parse<I, T>(args: I, copilot_dir: &Path) -> Result<MAAValue>
            where
                I: IntoIterator<Item = T>,
                T: Into<std::ffi::OsString> + Clone,
            {
                let command = crate::command::parse_from(args).command;
                match command {
                    crate::Command::ParadoxCopilot { params, .. } => {
                        params.into_parameters_with_cache(copilot_dir)
                    }
                    _ => panic!("Not a ParadoxCopilot command"),
                }
            }

            #[test]
            fn single_file() -> Result<()> {
                ensure_test_server();
                let cache = tempfile::tempdir()?;
                let copilot_dir = cache.path().join("copilot");

                let params = parse(["maa", "paradoxcopilot", "maa://63896"], &copilot_dir)?;

                assert_eq!(
                    params,
                    object!("list" => vec![copilot_dir.join("63896.json")]?)
                );
                assert!(copilot_dir.join("63896.json").is_file());
                Ok(())
            }
        }
    }
}
