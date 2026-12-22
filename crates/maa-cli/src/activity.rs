use std::{collections::BTreeMap, io::Write, path::Path, sync::LazyLock};

use anyhow::{Context, Result, anyhow, bail};
use jiff::{Timestamp, civil::DateTime, tz};
use log::warn;
use serde::Deserialize;
use serde_json::Value as JsonValue;

use crate::{
    App,
    config::{asst::ResourceConfig, task::ClientType},
};

static STAGE_ACTIVITY: LazyLock<Option<StageActivityJson>> =
    LazyLock::new(|| load_stage_activity(maa_dirs::activity()).warn_err());

pub fn has_side_story_open(client: ClientType) -> bool {
    STAGE_ACTIVITY
        .as_ref()
        .and_then(|stage_activity| stage_activity.get_stage_activity(client))
        .map(|c| c.has_side_story_open())
        .unwrap_or(false)
}

/// Whether a side story is open at the given time. Fails if the activities are not known.
pub fn is_side_story_open(client: ClientType, time: Timestamp) -> Result<bool> {
    let activities = STAGE_ACTIVITY
        .as_ref()
        .context("The activities of the game are unknown, please run `maa hot-update`")?;
    Ok(activities
        .get_stage_activity(client)
        .is_some_and(|content| {
            content
                .side_story_stage
                .values()
                .any(|story| story.activity.time_info.is_active_at(time))
        }))
}

/// Load a side-story stage schedule directly from disk (bypasses the process cache).
///
/// Reads local data only. WPF migration reports unavailable schedules in its summary.
pub fn load_side_story_stage_schedule(
    client: ClientType,
    stage: &str,
) -> Result<Option<SideStorySchedule>> {
    let path = maa_dirs::activity();
    let stage_activity = load_stage_activity(path)
        .with_context(|| format!("Failed to read activity resource {}", path.display()))?;
    Ok(stage_activity
        .get_stage_activity(client)
        .and_then(|content| content.side_story_schedule_for(stage)))
}

/// Schedule window copied from a side-story activity entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SideStorySchedule {
    pub start: DateTime,
    pub end: DateTime,
    /// Hours east of UTC (e.g. `8` for CN official).
    pub timezone: i8,
}

pub fn display_stage_activity(app: &App, client: ClientType) -> std::io::Result<()> {
    if let Some(stage_activity) = STAGE_ACTIVITY.as_ref() {
        stage_activity.display(std::io::stdout(), app, client)?;
        std::io::stdout().flush()?;
    }
    Ok(())
}

// TODO: use stage activity as alternative in fight task
// This feature require allow custom input in select

// TODO: use MinimumRequired to verify stage

#[derive(Deserialize)]
#[serde(transparent)]
pub struct StageActivityJson(BTreeMap<String, StageActivityContent>);

fn load_stage_activity(file_path: impl AsRef<Path>) -> Result<StageActivityJson> {
    let file_path = file_path.as_ref();
    let file = std::fs::File::open(file_path)
        .with_context(|| format!("Failed to open {}", file_path.display()))?;
    serde_json::from_reader(file)
        .map_err(|e| anyhow!("Failed to parse {}: {e}", file_path.display()))
}

impl StageActivityJson {
    pub fn get_stage_activity(&self, mut client: ClientType) -> Option<&StageActivityContent> {
        if client == ClientType::Bilibili {
            client = ClientType::Official;
        }
        self.0.get(client.to_str())
    }

    fn display(&self, mut f: impl Write, app: &App, client: ClientType) -> std::io::Result<()> {
        let item_index = load_item_index(app, client);
        let stage_activity = if let Some(activity) = self.get_stage_activity(client) {
            activity
        } else {
            return Ok(());
        };

        let mut sidestory_title = false;
        for activity in stage_activity.side_story_stage.values() {
            if activity.activity.is_active() {
                if !sidestory_title {
                    writeln!(f, "Opening side story stages:")?;
                    sidestory_title = true;
                }
                writeln!(f, "- {}", activity.activity.tip)?;
                for stage in &activity.stages {
                    let drop = item_index
                        .as_ref()
                        .warn_err()
                        .and_then(|item_index| item_index.get(&stage.drop))
                        .and_then(|item| item.get("name"))
                        .and_then(|name| name.as_str())
                        .unwrap_or(&stage.drop);
                    writeln!(f, "  - {}: {}", stage.display, drop)?;
                }
            }
        }

        if stage_activity.resource_collection.is_active() {
            writeln!(f, "{}", stage_activity.resource_collection.tip)?;
        }

        let mut minigame_title = false;
        for game in &stage_activity.mini_game {
            if game.is_active() {
                if !minigame_title {
                    writeln!(f, "Opening mini games:")?;
                    minigame_title = true;
                }
                writeln!(f, "- {}", game.display)?;
            }
        }

        Ok(())
    }
}

#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageActivityContent {
    side_story_stage: BTreeMap<String, SideStoryActivity>,
    resource_collection: ActivityInfo,
    #[serde(default)]
    mini_game: Vec<MiniGameInfo>,
}

impl StageActivityContent {
    pub fn has_side_story_open(&self) -> bool {
        self.side_story_stage
            .values()
            .any(|activity| activity.activity.is_active())
    }

    /// Look up the open window for a fight stage code.
    ///
    /// Prefers `Value` when present, otherwise falls back to `Display`.
    /// If the stage appears in multiple activities, keeps the latest expire time.
    fn side_story_schedule_for(&self, stage: &str) -> Option<SideStorySchedule> {
        let mut best: Option<SideStorySchedule> = None;
        for activity in self.side_story_stage.values() {
            let matched = activity.stages.iter().any(|s| {
                let code = if s.value.is_empty() {
                    s.display.as_str()
                } else {
                    s.value.as_str()
                };
                code == stage
            });
            if !matched {
                continue;
            }
            let schedule = activity.activity.time_info.to_schedule()?;
            best = Some(match best {
                Some(prev) if prev.end >= schedule.end => prev,
                _ => schedule,
            });
        }
        best
    }
}

#[cfg_attr(test, derive(Debug, PartialEq, Clone))]
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SideStoryActivity {
    activity: ActivityInfo,
    stages: Vec<StageInfo>,
}

#[cfg_attr(test, derive(Debug, PartialEq, Clone))]
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ActivityInfo {
    tip: String,

    #[serde(flatten)]
    time_info: TimeInfo,
}

impl ActivityInfo {
    pub fn is_active(&self) -> bool {
        self.time_info.is_active()
    }
}

#[cfg_attr(test, derive(Debug, PartialEq, Clone))]
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct StageInfo {
    display: String,
    #[serde(default)]
    value: String,
    drop: String,
}

#[cfg_attr(test, derive(Debug, PartialEq, Clone))]
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct MiniGameInfo {
    display: String,

    #[serde(flatten)]
    time_info: TimeInfo,
}

impl MiniGameInfo {
    pub fn is_active(&self) -> bool {
        self.time_info.is_active()
    }
}

#[derive(Debug, PartialEq, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
/// Time information for activities.
///
/// The utc_* prefix is quiet misleading, as it is not UTC time but local time at given time zone.
struct TimeInfo {
    #[serde(deserialize_with = "parse_date_time")]
    utc_start_time: DateTime,
    #[serde(deserialize_with = "parse_date_time")]
    utc_expire_time: DateTime,
    #[serde(deserialize_with = "parse_fixed_offset")]
    time_zone: tz::Offset,
}

fn parse_date_time<'de, D>(deserializer: D) -> Result<DateTime, D::Error>
where
    D: serde::de::Deserializer<'de>,
{
    let s = String::deserialize(deserializer)?;
    DateTime::strptime("%Y/%m/%d %H:%M:%S", &s).map_err(serde::de::Error::custom)
}

fn parse_fixed_offset<'de, D>(deserializer: D) -> Result<tz::Offset, D::Error>
where
    D: serde::de::Deserializer<'de>,
{
    let hours = i8::deserialize(deserializer)?;
    if !(-23..=23).contains(&hours) {
        return Err(serde::de::Error::custom(format!(
            "Timezone offset {hours} out of range"
        )));
    }
    Ok(tz::offset(hours))
}

impl TimeInfo {
    pub fn is_active(&self) -> bool {
        self.is_active_at(Timestamp::now())
    }

    pub fn is_active_at(&self, time: Timestamp) -> bool {
        let time = self.time_zone.to_datetime(time);
        self.utc_start_time < time && time < self.utc_expire_time
    }

    fn to_schedule(&self) -> Option<SideStorySchedule> {
        let hours = self.time_zone.seconds() / 3600;
        let timezone = i8::try_from(hours).ok()?;
        Some(SideStorySchedule {
            start: self.utc_start_time,
            end: self.utc_expire_time,
            timezone,
        })
    }
}

fn load_item_index(app: &App, client: ClientType) -> Result<JsonValue> {
    let resources = ResourceConfig::default().resolve(app)?;
    let relative = match client.resource() {
        Some(global) => join!("global", global, "resource", "item_index.json"),
        None => "item_index.json".into(),
    };

    for dir in resources.base_dirs().iter().rev() {
        let path = dir.join(&relative);
        let file = match std::fs::File::open(&path) {
            Ok(file) => file,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => {
                return Err(err).with_context(|| format!("Failed to open {}", path.display()));
            }
        };
        return serde_json::from_reader(file)
            .with_context(|| format!("Failed to parse {}", path.display()));
    }
    bail!("Failed to find {}", relative.display())
}

pub trait WarnError<T> {
    /// If the result is Ok, return the Some value, otherwise log the error and return None.
    fn warn_err(self) -> Option<T>;
}

impl<T, E: std::fmt::Display> WarnError<T> for std::result::Result<T, E> {
    fn warn_err(self) -> Option<T> {
        match self {
            Ok(t) => Some(t),
            Err(err) => {
                warn!("{err}");
                None
            }
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::env::var_os;

    use jiff::civil::date;

    use super::*;

    fn naive_dt(year: i16, month: i8, day: i8, hour: i8, min: i8, sec: i8) -> DateTime {
        date(year, month, day).at(hour, min, sec, 0)
    }

    fn utc(year: i16, month: i8, day: i8, hour: i8, min: i8, sec: i8) -> Timestamp {
        // The fixture dates are within the supported timestamp range.
        tz::Offset::UTC
            .to_timestamp(naive_dt(year, month, day, hour, min, sec))
            .unwrap()
    }

    mod stage_activity_json {
        use super::*;

        #[test]
        fn item_index_uses_selected_source() -> Result<()> {
            let temp = tempfile::tempdir()?;
            let root = temp.path();
            std::fs::create_dir(root.join("config"))?;
            std::fs::write(
                root.join("config/cli.toml"),
                "[resource.source]\ntype = 'mirrorchyan'\ncdk = false\n",
            )?;
            for (dir, content) in [
                ("MaaResource/resource", r#"{"source":"old-git"}"#),
                ("MirrorChyan/MaaResource/resource", r#"{"source":"mirror"}"#),
                ("resource/global/YoStarEN/resource", r#"{"source":"base"}"#),
                ("resource/global/YoStarJP/resource", r#"{"source":"base"}"#),
                (
                    "MirrorChyan/MaaResource/resource/global/YoStarJP/resource",
                    "{",
                ),
            ] {
                let dir = root.join("data").join(dir);
                std::fs::create_dir_all(&dir)?;
                std::fs::write(dir.join("item_index.json"), content)?;
            }
            let app = App::for_test_at(root);
            assert_eq!(
                load_item_index(&app, ClientType::Official)?["source"],
                "mirror"
            );
            assert_eq!(
                load_item_index(&app, ClientType::YoStarEN)?["source"],
                "base"
            );
            assert!(load_item_index(&app, ClientType::YoStarJP).is_err());
            Ok(())
        }

        #[test]
        fn test_parse_activity_fixture() {
            let json_str = include_str!("../fixtures/activity.json");
            let stage_activity: StageActivityJson = serde_json::from_str(json_str).unwrap();

            // Test Official server
            let official = stage_activity
                .get_stage_activity(ClientType::Official)
                .unwrap();
            assert_eq!(official.side_story_stage.len(), 2);
            assert!(official.side_story_stage.contains_key("SSReopen"));
            assert!(official.side_story_stage.contains_key("UR"));
            assert_eq!(official.mini_game.len(), 1);

            // Test SSReopen activity
            let ssreopen = &official.side_story_stage["SSReopen"];
            assert_eq!(ssreopen.activity.tip, "SideStory「出苍白海」复刻");
            assert_eq!(ssreopen.stages.len(), 5);
            assert_eq!(ssreopen.stages[0].display, "SSReopen-EP");
            assert_eq!(ssreopen.stages[0].drop, "代理1~8");

            // Test txwy server
            let txwy = stage_activity.get_stage_activity(ClientType::Txwy).unwrap();
            assert_eq!(txwy.side_story_stage.len(), 2);
            assert!(txwy.side_story_stage.contains_key("巴别塔 復刻"));
            assert!(txwy.side_story_stage.contains_key("眾生行記"));
            assert_eq!(txwy.mini_game.len(), 1);
        }

        #[test]
        #[ignore = "need installed resource"]
        fn test_load_stage_activity() {
            if var_os("SKIP_CORE_TEST").is_some() {
                return;
            }
            let _ = STAGE_ACTIVITY.as_ref();
        }

        #[test]
        #[ignore = "need installed resource"]
        fn test_item_index() {
            if var_os("SKIP_CORE_TEST").is_some() {
                return;
            }

            let app = App::new(true);
            load_item_index(&app, ClientType::Official).unwrap();
            load_item_index(&app, ClientType::Bilibili).unwrap();
            load_item_index(&app, ClientType::YoStarEN).unwrap();
            load_item_index(&app, ClientType::YoStarJP).unwrap();
            load_item_index(&app, ClientType::YoStarKR).unwrap();
            load_item_index(&app, ClientType::Txwy).unwrap();
        }
    }

    mod time_info {
        use super::*;

        #[test]
        fn test_is_active_at_active_range() {
            // Use a broad time range from 2024 to 2050 for active period
            let time_info = TimeInfo {
                utc_start_time: naive_dt(2024, 1, 1, 0, 0, 0),
                utc_expire_time: naive_dt(2050, 12, 31, 23, 59, 59),
                time_zone: tz::offset(8), // UTC+8
            };

            // Test time within active range
            let test_time = utc(2025, 6, 15, 12, 0, 0);
            assert!(time_info.is_active_at(test_time));
        }

        #[test]
        fn test_is_active_at_expired() {
            // Use early time range (before 2023) for expired period
            let time_info = TimeInfo {
                utc_start_time: naive_dt(2020, 1, 1, 0, 0, 0),
                utc_expire_time: naive_dt(2022, 12, 31, 23, 59, 59),
                time_zone: tz::offset(8),
            };

            // Test time after expiration
            let test_time = utc(2025, 1, 15, 12, 0, 0);
            assert!(!time_info.is_active_at(test_time));
        }

        #[test]
        fn test_is_active_at_future() {
            let time_info = TimeInfo {
                utc_start_time: naive_dt(2051, 1, 1, 0, 0, 0),
                utc_expire_time: naive_dt(2060, 12, 31, 23, 59, 59),
                time_zone: tz::offset(8),
            };

            // Test time before start
            let test_time = utc(2025, 6, 15, 12, 0, 0);
            assert!(!time_info.is_active_at(test_time));
        }

        #[test]
        fn test_timezone_makes_difference() {
            // Same UTC times, but activity defined in different timezones
            // Activity from 10:00 to 18:00 in local time
            let start = naive_dt(2025, 6, 15, 10, 0, 0);
            let expire = naive_dt(2025, 6, 15, 18, 0, 0);

            let time_info_utc8 = TimeInfo {
                utc_start_time: start,   // UTC: 02:00
                utc_expire_time: expire, // UTC: 10:00
                time_zone: tz::offset(8),
            };

            let time_info_utc_m5 = TimeInfo {
                utc_start_time: start,   // UTC: 15:00
                utc_expire_time: expire, // UTC: 23:00
                time_zone: tz::offset(-5),
            };

            // UTC 4:00
            let time1 = utc(2025, 6, 15, 4, 0, 0);

            assert!(time_info_utc8.is_active_at(time1));
            assert!(!time_info_utc_m5.is_active_at(time1));

            // UTC 16:00
            let time2 = utc(2025, 6, 15, 16, 0, 0);
            assert!(!time_info_utc8.is_active_at(time2));
            assert!(time_info_utc_m5.is_active_at(time2));
        }

        #[test]
        fn test_timezone_boundary() {
            // Activity from 2025-06-15 20:00 to 2025-06-16 10:00 (UTC+8)
            // It's 2025-06-15 12:00 to 2025-06-16 2:00 in UTC
            let time_info = TimeInfo {
                utc_start_time: naive_dt(2025, 6, 15, 20, 0, 0),
                utc_expire_time: naive_dt(2025, 6, 16, 10, 0, 0),
                time_zone: tz::offset(8),
            };

            // Test at 13:00 - should be active
            let time1 = utc(2025, 6, 15, 13, 0, 0);
            assert!(time_info.is_active_at(time1));

            // Test at 0:00 next day - should be active
            let time2 = utc(2025, 6, 16, 0, 0, 0);
            assert!(time_info.is_active_at(time2));

            // Test at 3:00 next day - should be inactive
            let time3 = utc(2025, 6, 16, 3, 0, 0);
            assert!(!time_info.is_active_at(time3));
        }
    }

    mod activity_info {
        use super::*;

        #[test]
        fn test_is_active() {
            let active_activity = ActivityInfo {
                tip: "Test Active Activity".to_string(),
                time_info: TimeInfo {
                    utc_start_time: naive_dt(2024, 1, 1, 0, 0, 0),
                    utc_expire_time: naive_dt(2050, 12, 31, 23, 59, 59),
                    time_zone: tz::offset(8),
                },
            };

            let expired_activity = ActivityInfo {
                tip: "Test Expired Activity".to_string(),
                time_info: TimeInfo {
                    utc_start_time: naive_dt(2020, 1, 1, 0, 0, 0),
                    utc_expire_time: naive_dt(2022, 12, 31, 23, 59, 59),
                    time_zone: tz::offset(8),
                },
            };

            assert!(active_activity.is_active());
            assert!(!expired_activity.is_active());
        }
    }

    mod mini_game_info {
        use super::*;

        #[test]
        fn test_is_active() {
            let active_game = MiniGameInfo {
                display: "Active Mini Game".to_string(),
                time_info: TimeInfo {
                    utc_start_time: naive_dt(2024, 1, 1, 0, 0, 0),
                    utc_expire_time: naive_dt(2050, 12, 31, 23, 59, 59),
                    time_zone: tz::offset(8),
                },
            };

            let future_game = MiniGameInfo {
                display: "Future Mini Game".to_string(),
                time_info: TimeInfo {
                    utc_start_time: naive_dt(2051, 1, 1, 0, 0, 0),
                    utc_expire_time: naive_dt(2060, 12, 31, 23, 59, 59),
                    time_zone: tz::offset(8),
                },
            };

            assert!(active_game.is_active());
            assert!(!future_game.is_active());
        }
    }

    mod stage_activity_content {
        use super::*;

        #[test]
        fn test_has_side_story_open_with_active() {
            let content = StageActivityContent {
                side_story_stage: {
                    let mut map = BTreeMap::new();
                    map.insert("ActiveStory".to_string(), SideStoryActivity {
                        activity: ActivityInfo {
                            tip: "Active Side Story".to_string(),
                            time_info: TimeInfo {
                                utc_start_time: naive_dt(2024, 1, 1, 0, 0, 0),
                                utc_expire_time: naive_dt(2050, 12, 31, 23, 59, 59),
                                time_zone: tz::offset(8),
                            },
                        },
                        stages: vec![],
                    });
                    map
                },
                resource_collection: ActivityInfo {
                    tip: "Resource Collection".to_string(),
                    time_info: TimeInfo {
                        utc_start_time: naive_dt(2024, 1, 1, 0, 0, 0),
                        utc_expire_time: naive_dt(2050, 12, 31, 23, 59, 59),
                        time_zone: tz::offset(8),
                    },
                },
                mini_game: vec![],
            };

            // Should have active side story (using current time which is within 2024-2050)
            assert!(content.has_side_story_open());
        }

        #[test]
        fn test_has_side_story_open_with_expired() {
            let content = StageActivityContent {
                side_story_stage: {
                    let mut map = BTreeMap::new();
                    map.insert("ExpiredStory".to_string(), SideStoryActivity {
                        activity: ActivityInfo {
                            tip: "Expired Side Story".to_string(),
                            time_info: TimeInfo {
                                utc_start_time: naive_dt(2020, 1, 1, 0, 0, 0),
                                utc_expire_time: naive_dt(2022, 12, 31, 23, 59, 59),
                                time_zone: tz::offset(8),
                            },
                        },
                        stages: vec![],
                    });
                    map
                },
                resource_collection: ActivityInfo {
                    tip: "Resource Collection".to_string(),
                    time_info: TimeInfo {
                        utc_start_time: naive_dt(2020, 1, 1, 0, 0, 0),
                        utc_expire_time: naive_dt(2022, 12, 31, 23, 59, 59),
                        time_zone: tz::offset(8),
                    },
                },
                mini_game: vec![],
            };

            // Should not have active side story (expired)
            assert!(!content.has_side_story_open());
        }

        #[test]
        fn test_has_side_story_open_empty() {
            let content = StageActivityContent {
                side_story_stage: BTreeMap::new(),
                resource_collection: ActivityInfo {
                    tip: "Resource Collection".to_string(),
                    time_info: TimeInfo {
                        utc_start_time: naive_dt(2024, 1, 1, 0, 0, 0),
                        utc_expire_time: naive_dt(2050, 12, 31, 23, 59, 59),
                        time_zone: tz::offset(8),
                    },
                },
                mini_game: vec![],
            };

            assert!(!content.has_side_story_open());
        }

        #[test]
        fn test_side_story_schedule_for_from_fixture() {
            let json_str = include_str!("../fixtures/activity.json");
            let stage_activity: StageActivityJson = serde_json::from_str(json_str).unwrap();
            let official = stage_activity
                .get_stage_activity(ClientType::Official)
                .unwrap();

            let ep8 = official.side_story_schedule_for("EP-8").unwrap();
            assert_eq!(ep8.start, naive_dt(2025, 12, 19, 16, 0, 0));
            assert_eq!(ep8.end, naive_dt(2026, 1, 2, 3, 59, 59));
            assert_eq!(ep8.timezone, 8);

            let ur8 = official.side_story_schedule_for("UR-8").unwrap();
            assert_eq!(ur8.end, naive_dt(2025, 12, 19, 3, 59, 59));

            assert!(official.side_story_schedule_for("CE-6").is_none());
        }
    }

    mod utils {
        use super::*;

        #[test]
        fn warn_err() {
            let ok: Result<isize, &str> = Ok(1);
            let err: Result<isize, &str> = Err("test");

            assert_eq!(ok.warn_err(), Some(1));
            assert_eq!(err.warn_err(), None);
        }
    }
}
