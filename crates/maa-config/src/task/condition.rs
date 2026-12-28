use std::{fmt, num::NonZeroU32};

use jiff::{
    Timestamp,
    civil::{Date, DateTime, Time, Weekday, date},
    fmt::strtime::BrokenDownTime,
    tz,
};
use maa_types::ClientType;
use serde::Deserialize;
use serde_json::Value;

/// The condition of a task or an override.
///
/// It is displayed as in the YAML file. Ranges include their start and exclude their end.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
// Schemars describes these variants; serde still parses through `RawCondition`.
#[cfg_attr(
    any(test, feature = "schema"),
    derive(schemars::JsonSchema),
    schemars(untagged, deny_unknown_fields, !try_from)
)]
#[cfg_attr(
    any(test, feature = "schema"),
    schemars(description = "When to execute a task or apply an override.")
)]
#[serde(try_from = "RawCondition")]
pub enum Condition {
    Weekdays {
        /// Met on these weekdays.
        #[cfg_attr(
            any(test, feature = "schema"),
            schemars(schema_with = "crate::schema::weekdays")
        )]
        weekdays: Vec<Weekday>,
        #[cfg_attr(any(test, feature = "schema"), schemars(default))]
        timezone: TimeZone,
    },
    /// Met if the number of days since the Common Era (0001-01-01 is 1) has the given remainder.
    Cycle {
        /// Met on the days whose number, which is 1 for 0001-01-01, leaves `remainder` when
        /// divided by this.
        divisor: NonZeroU32,
        /// Less than `divisor`, 0 if omitted.
        #[cfg_attr(any(test, feature = "schema"), schemars(default))]
        remainder: u32,
        #[cfg_attr(any(test, feature = "schema"), schemars(default))]
        timezone: TimeZone,
    },
    /// Crosses midnight if `time_from` is later than `time_until`.
    #[cfg_attr(
        any(test, feature = "schema"),
        schemars(transform = crate::schema::time_range)
    )]
    Time {
        /// Met from this time on, such as `16:00`.
        #[cfg_attr(
            any(test, feature = "schema"),
            schemars(with = "Option<String>", regex(pattern = crate::schema::TIME))
        )]
        time_from: Option<Time>,
        /// Met before this time, which is on the next day if it is earlier than `time_from`.
        #[cfg_attr(
            any(test, feature = "schema"),
            schemars(with = "Option<String>", regex(pattern = crate::schema::TIME))
        )]
        time_until: Option<Time>,
        #[cfg_attr(any(test, feature = "schema"), schemars(default))]
        timezone: TimeZone,
    },
    #[cfg_attr(
        any(test, feature = "schema"),
        schemars(transform = crate::schema::date_range)
    )]
    Date {
        /// Met from this date and time on, such as `2026-12-24T16:00`.
        #[cfg_attr(
            any(test, feature = "schema"),
            schemars(with = "Option<String>", regex(pattern = crate::schema::DATE))
        )]
        date_from: Option<DateTime>,
        /// Met before this date and time, such as `2026-12-24T16:00`.
        #[cfg_attr(
            any(test, feature = "schema"),
            schemars(with = "Option<String>", regex(pattern = crate::schema::DATE))
        )]
        date_until: Option<DateTime>,
        #[cfg_attr(any(test, feature = "schema"), schemars(default))]
        timezone: TimeZone,
    },
    OnSideStory {
        /// Met while a side story is open, or while none is open if this is `false`.
        on_side_story: bool,
    },
    All {
        /// Met if all of these are met.
        #[cfg_attr(any(test, feature = "schema"), schemars(length(min = 1)))]
        all: Vec<Condition>,
    },
    Any {
        /// Met if at least one of these is met.
        #[cfg_attr(any(test, feature = "schema"), schemars(length(min = 1)))]
        any: Vec<Condition>,
    },
    Not {
        /// Met if this is not met.
        not: Box<Condition>,
    },
}

/// The time zone of a condition.
///
/// In a task file, it is `Local`, `Game` or a UTC offset in hours, and defaults to `Local`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TimeZone {
    /// The time zone of the system, where days change at midnight.
    #[default]
    Local,
    /// The time of the game server of the client, where days change at 04:00.
    Game,
    /// Hours ahead of UTC, where days change at midnight.
    Utc(i8),
}

#[cfg(any(test, feature = "schema"))]
impl schemars::JsonSchema for TimeZone {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> std::borrow::Cow<'static, str> {
        "TimeZone".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "anyOf": [
                { "enum": ["Local", "Game"] },
                { "type": "integer", "minimum": -12, "maximum": 14 },
            ],
            "description": "`Local`, `Game` or the hours ahead of UTC, `Local` if omitted. Only `Game` starts days at 04:00.",
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCondition {
    weekdays: Option<Vec<String>>,
    divisor: Option<u32>,
    remainder: Option<u32>,
    time_from: Option<String>,
    time_until: Option<String>,
    date_from: Option<String>,
    date_until: Option<String>,
    on_side_story: Option<bool>,
    all: Option<Vec<Condition>>,
    any: Option<Vec<Condition>>,
    not: Option<Box<Condition>>,
    timezone: Option<Value>,
}

impl TryFrom<RawCondition> for Condition {
    type Error = String;

    fn try_from(raw: RawCondition) -> Result<Self, String> {
        let has_timezone = raw.timezone.is_some();
        let timezone = match raw.timezone {
            Some(value) => parse_timezone(&value)?,
            None => TimeZone::default(),
        };

        let mut timed = Vec::new();
        if let Some(weekdays) = raw.weekdays {
            timed.push(Self::Weekdays {
                weekdays: non_empty("weekdays", weekdays)?
                    .iter()
                    .map(|name| parse_weekday(name))
                    .collect::<Result<_, _>>()?,
                timezone,
            });
        }
        if let Some(divisor) = raw.divisor {
            let divisor = NonZeroU32::new(divisor).ok_or("`divisor` cannot be 0")?;
            let remainder = raw.remainder.unwrap_or(0);
            if remainder >= divisor.get() {
                return Err("`remainder` must be less than `divisor`".to_owned());
            }
            timed.push(Self::Cycle {
                divisor,
                remainder,
                timezone,
            });
        } else if raw.remainder.is_some() {
            return Err("`remainder` requires `divisor`".to_owned());
        }
        if raw.time_from.is_some() || raw.time_until.is_some() {
            let from = raw.time_from.as_deref().map(parse_time).transpose()?;
            let until = raw.time_until.as_deref().map(parse_time).transpose()?;
            if from == until {
                return Err("`time_from` and `time_until` cannot be the same".to_owned());
            }
            timed.push(Self::Time {
                time_from: from,
                time_until: until,
                timezone,
            });
        }
        if raw.date_from.is_some() || raw.date_until.is_some() {
            let from = raw.date_from.as_deref().map(parse_date).transpose()?;
            let until = raw.date_until.as_deref().map(parse_date).transpose()?;
            if from.zip(until).is_some_and(|(from, until)| from >= until) {
                return Err("`date_from` must be before `date_until`".to_owned());
            }
            timed.push(Self::Date {
                date_from: from,
                date_until: until,
                timezone,
            });
        }
        if has_timezone && timed.is_empty() {
            return Err("`timezone` requires a condition on the date or time".to_owned());
        }

        let mut conditions = timed;
        conditions.extend(
            raw.on_side_story
                .map(|on_side_story| Self::OnSideStory { on_side_story }),
        );
        if let Some(all) = raw.all {
            conditions.push(Self::All {
                all: non_empty("all", all)?,
            });
        }
        if let Some(any) = raw.any {
            conditions.push(Self::Any {
                any: non_empty("any", any)?,
            });
        }
        conditions.extend(raw.not.map(|not| Self::Not { not }));

        match conditions.pop() {
            None => Err("a condition cannot be empty".to_owned()),
            Some(condition) if conditions.is_empty() => Ok(condition),
            Some(_) => Err(
                "only one condition is allowed here, combine several with `all` or `any`"
                    .to_owned(),
            ),
        }
    }
}

pub(super) fn non_empty<T>(name: &str, items: Vec<T>) -> Result<Vec<T>, String> {
    if items.is_empty() {
        Err(format!("`{name}` cannot be empty"))
    } else {
        Ok(items)
    }
}

fn parse_weekday(name: &str) -> Result<Weekday, String> {
    BrokenDownTime::parse("%a", name)
        .or_else(|_| BrokenDownTime::parse("%A", name))
        .ok()
        .and_then(|parsed| parsed.weekday())
        .ok_or_else(|| format!("invalid weekday `{name}`, expected a name such as `Mon`"))
}

fn parse_time(text: &str) -> Result<Time, String> {
    Time::strptime("%H:%M:%S", text)
        .or_else(|_| Time::strptime("%H:%M", text))
        .map_err(|_| format!("invalid time `{text}`, expected a time such as `16:00`"))
}

// The parser of jiff ignores a UTC offset, which would conflict with `timezone`.
fn parse_date(text: &str) -> Result<DateTime, String> {
    DateTime::strptime("%Y-%m-%dT%H:%M:%S", text)
        .or_else(|_| DateTime::strptime("%Y-%m-%dT%H:%M", text))
        .map_err(|_| {
            format!("invalid date `{text}`, expected a date and time such as `2026-12-24T16:00:00`")
        })
}

fn parse_timezone(value: &Value) -> Result<TimeZone, String> {
    match value.as_str() {
        Some("Local") => return Ok(TimeZone::Local),
        Some("Game") => return Ok(TimeZone::Game),
        _ => {}
    }
    value
        .as_i64()
        .and_then(TimeZone::from_hours)
        .ok_or_else(|| {
            "`timezone` must be `Local`, `Game` or a UTC offset from -12 to 14".to_owned()
        })
}

impl TimeZone {
    /// Returns the UTC time zone at an offset in hours, if it is from -12 to 14.
    pub fn from_hours(hours: i64) -> Option<Self> {
        i8::try_from(hours)
            .ok()
            .filter(|hours| (-12..=14).contains(hours))
            .map(Self::Utc)
    }

    /// The last field of a displayed condition, omitted for local time.
    fn suffix(self) -> String {
        match self {
            Self::Local => String::new(),
            Self::Game => ", timezone: Game".to_owned(),
            Self::Utc(hours) => format!(", timezone: {hours}"),
        }
    }
}

/// The instant at which a run is evaluated.
pub(super) struct Clock {
    pub now: Timestamp,
    pub client_type: ClientType,
    pub local: tz::TimeZone,
}

/// The hour at which the day changes on every game server.
const DAY_START: i8 = 4;

impl Clock {
    fn time(&self, timezone: TimeZone) -> DateTime {
        match timezone {
            TimeZone::Game => {
                let offset = tz::offset(self.client_type.server_time_zone() + DAY_START);
                offset.to_datetime(self.now)
            }
            TimeZone::Local => self.local.to_datetime(self.now),
            TimeZone::Utc(hours) => tz::offset(hours).to_datetime(self.now),
        }
    }

    fn day(&self, timezone: TimeZone) -> Date {
        match timezone {
            // In the time zone returned by `server_time_zone`, the game day starts at midnight.
            TimeZone::Game => tz::offset(self.client_type.server_time_zone())
                .to_datetime(self.now)
                .date(),
            TimeZone::Local | TimeZone::Utc(_) => self.time(timezone).date(),
        }
    }

    fn remainder(&self, divisor: NonZeroU32, timezone: TimeZone) -> u32 {
        days_from_ce(self.day(timezone)) % divisor
    }
}

/// Returns the `remainder` that a condition with this `divisor` needs to be met now.
///
/// `client_type` is only used when `timezone` is [`TimeZone::Game`].
pub fn current_remainder(divisor: NonZeroU32, timezone: TimeZone, client_type: ClientType) -> u32 {
    let clock = Clock {
        now: Timestamp::now(),
        client_type,
        local: tz::TimeZone::system(),
    };
    clock.remainder(divisor, timezone)
}

impl Condition {
    /// Calls `on_side_story` only if the result depends on it.
    pub(super) fn is_met<E>(
        &self,
        clock: &Clock,
        on_side_story: &mut impl FnMut() -> Result<bool, E>,
    ) -> Result<bool, E> {
        Ok(match self {
            Self::Weekdays { weekdays, timezone } => {
                weekdays.contains(&clock.day(*timezone).weekday())
            }
            Self::Cycle {
                divisor,
                remainder,
                timezone,
            } => clock.remainder(*divisor, *timezone) == *remainder,
            Self::Time {
                time_from: from,
                time_until: until,
                timezone,
            } => {
                let now = clock.time(*timezone).time();
                match (from, until) {
                    (Some(from), Some(until)) if from > until => *from <= now || now < *until,
                    _ => in_range(now, *from, *until),
                }
            }
            Self::Date {
                date_from: from,
                date_until: until,
                timezone,
            } => in_range(clock.time(*timezone), *from, *until),
            Self::OnSideStory {
                on_side_story: expected,
            } => on_side_story()? == *expected,
            Self::All { all } => {
                for condition in all {
                    if !condition.is_met(clock, on_side_story)? {
                        return Ok(false);
                    }
                }
                true
            }
            Self::Any { any } => {
                for condition in any {
                    if condition.is_met(clock, on_side_story)? {
                        return Ok(true);
                    }
                }
                false
            }
            Self::Not { not } => !not.is_met(clock, on_side_story)?,
        })
    }
}

fn in_range<T: PartialOrd>(value: T, from: Option<T>, until: Option<T>) -> bool {
    from.is_none_or(|from| from <= value) && until.is_none_or(|until| value < until)
}

fn days_from_ce(day: Date) -> u32 {
    // Dates before the Common Era are not reachable with the current time.
    (day - date(0, 12, 31)).get_days().unsigned_abs()
}

impl fmt::Display for Condition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Weekdays { weekdays, timezone } => {
                f.write_str("weekdays: [")?;
                for (i, weekday) in weekdays.iter().enumerate() {
                    let separator = if i == 0 { "" } else { ", " };
                    write!(f, "{separator}{}", weekday_name(*weekday))?;
                }
                write!(f, "]{}", timezone.suffix())
            }
            Self::Cycle {
                divisor,
                remainder,
                timezone,
            } => {
                let suffix = timezone.suffix();
                write!(f, "divisor: {divisor}, remainder: {remainder}{suffix}")
            }
            Self::Time {
                time_from,
                time_until,
                timezone,
            } => fmt_range(
                f,
                "time",
                time_from.as_ref(),
                time_until.as_ref(),
                *timezone,
            ),
            Self::Date {
                date_from,
                date_until,
                timezone,
            } => fmt_range(
                f,
                "date",
                date_from.as_ref(),
                date_until.as_ref(),
                *timezone,
            ),
            Self::OnSideStory { on_side_story } => write!(f, "on_side_story: {on_side_story}"),
            Self::All { all } => fmt_list(f, "all", all),
            Self::Any { any } => fmt_list(f, "any", any),
            Self::Not { not } => write!(f, "not: {{ {not} }}"),
        }
    }
}

fn fmt_range(
    f: &mut fmt::Formatter<'_>,
    name: &str,
    from: Option<&impl fmt::Display>,
    until: Option<&impl fmt::Display>,
    timezone: TimeZone,
) -> fmt::Result {
    if let Some(from) = from {
        write!(f, "{name}_from: \"{from}\"")?;
    }
    if from.is_some() && until.is_some() {
        f.write_str(", ")?;
    }
    if let Some(until) = until {
        write!(f, "{name}_until: \"{until}\"")?;
    }
    f.write_str(&timezone.suffix())
}

fn fmt_list(f: &mut fmt::Formatter<'_>, name: &str, conditions: &[Condition]) -> fmt::Result {
    write!(f, "{name}: [")?;
    for (i, condition) in conditions.iter().enumerate() {
        let separator = if i == 0 { "" } else { ", " };
        write!(f, "{separator}{{ {condition} }}")?;
    }
    f.write_str("]")
}

fn weekday_name(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Monday => "Mon",
        Weekday::Tuesday => "Tue",
        Weekday::Wednesday => "Wed",
        Weekday::Thursday => "Thu",
        Weekday::Friday => "Fri",
        Weekday::Saturday => "Sat",
        Weekday::Sunday => "Sun",
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::convert::Infallible;

    use super::*;

    fn parse(yaml: &str) -> Condition {
        yaml_serde::from_str(yaml).unwrap()
    }

    /// A clock at the given time in a time zone. The local time zone has daylight saving time.
    fn clock(client_type: ClientType, offset: i8, datetime: &str) -> Clock {
        let datetime: DateTime = datetime.parse().unwrap();
        Clock {
            now: tz::offset(offset).to_timestamp(datetime).unwrap(),
            client_type,
            local: tz::TimeZone::posix("EST5EDT,M3.2.0,M11.1.0").unwrap(),
        }
    }

    /// Whether a condition is met at the given UTC+8 time, with local time at UTC+8.
    fn is_met(yaml: &str, datetime: &str) -> bool {
        let mut clock = clock(ClientType::Official, 8, datetime);
        clock.local = tz::TimeZone::posix("UTC-8").unwrap();
        is_met_at(yaml, &clock)
    }

    fn is_met_at(yaml: &str, clock: &Clock) -> bool {
        parse(yaml)
            .is_met(clock, &mut || -> Result<bool, Infallible> {
                panic!("side story data is not needed")
            })
            .unwrap()
    }

    #[test]
    fn displayed_conditions_can_be_parsed_again() {
        for text in [
            "weekdays: [Mon, Tue, Wed, Thu, Fri, Sat, Sun]",
            "weekdays: [Mon], timezone: Game",
            "divisor: 2, remainder: 1, timezone: -7",
            "time_from: \"16:00:00\", time_until: \"04:00:00\"",
            "time_from: \"16:00:00\"",
            "date_until: \"2027-01-07T04:00:00\", timezone: 8",
            "date_from: \"2026-12-24T16:00:00\", date_until: \"2027-01-07T04:00:00\"",
            "on_side_story: true",
            "all: [{ weekdays: [Mon] }, { not: { on_side_story: true } }]",
            "any: [{ time_until: \"04:00:00\" }]",
        ] {
            assert_eq!(parse(&format!("{{ {text} }}")).to_string(), text);
        }
    }

    #[test]
    fn invalid_conditions() {
        for (yaml, expected) in [
            ("{}", "a condition cannot be empty"),
            ("{ weekday: [Mon] }", "unknown field `weekday`"),
            ("{ weekdays: [] }", "`weekdays` cannot be empty"),
            ("{ weekdays: [Mo] }", "invalid weekday `Mo`"),
            ("{ divisor: 0 }", "`divisor` cannot be 0"),
            (
                "{ divisor: 2, remainder: 2 }",
                "`remainder` must be less than `divisor`",
            ),
            ("{ remainder: 1 }", "`remainder` requires `divisor`"),
            ("{ time_from: \"25:00\" }", "invalid time `25:00`"),
            ("{ date_from: \"2026-12-24\" }", "invalid date `2026-12-24`"),
            (
                "{ date_from: \"2026-12-24T16:00:00+08:00\" }",
                "invalid date `2026-12-24T16:00:00+08:00`",
            ),
            (
                "{ time_from: \"16:00\", time_until: \"16:00:00\" }",
                "`time_from` and `time_until` cannot be the same",
            ),
            (
                "{ date_from: \"2026-12-24T16:00\", date_until: \"2026-12-24T16:00\" }",
                "`date_from` must be before `date_until`",
            ),
            ("{ all: [] }", "`all` cannot be empty"),
            ("{ any: [] }", "`any` cannot be empty"),
            ("{ any: [{}] }", "a condition cannot be empty"),
            (
                "{ weekdays: [Mon], time_from: \"16:00\" }",
                "combine several with `all` or `any`",
            ),
            (
                "{ time_from: \"16:00\", on_side_story: true }",
                "combine several with `all` or `any`",
            ),
            (
                "{ on_side_story: true, timezone: 8 }",
                "`timezone` requires a condition on the date or time",
            ),
            (
                "{ weekdays: [Mon], timezone: Official }",
                "`timezone` must be `Local`, `Game` or a UTC offset from -12 to 14",
            ),
            (
                "{ weekdays: [Mon], timezone: 15 }",
                "`timezone` must be `Local`, `Game` or a UTC offset from -12 to 14",
            ),
        ] {
            let error = yaml_serde::from_str::<Condition>(yaml)
                .unwrap_err()
                .to_string();
            assert!(error.contains(expected), "{yaml}: {error}");
        }
    }

    #[test]
    fn omitted_timezone_is_local_and_game_time_changes_at_four() {
        assert_eq!(TimeZone::default(), TimeZone::Local);
        assert_eq!(
            parse("{ weekdays: [Tue] }"),
            parse("{ weekdays: [Tue], timezone: Local }")
        );

        // 2026-12-22 is a Tuesday, and local time is UTC+8 like the official server.
        for (datetime, game_day, day) in [
            ("2026-12-22T00:00:00", "Mon", "Tue"),
            ("2026-12-22T03:59:59", "Mon", "Tue"),
            ("2026-12-22T04:00:00", "Tue", "Tue"),
            ("2026-12-22T23:59:59", "Tue", "Tue"),
            ("2026-12-23T00:00:00", "Tue", "Wed"),
        ] {
            for weekday in ["Mon", "Tue", "Wed"] {
                let game = format!("{{ weekdays: [{weekday}], timezone: Game }}");
                assert_eq!(is_met(&game, datetime), weekday == game_day, "{datetime}");
                let omitted = format!("{{ weekdays: [{weekday}] }}");
                assert_eq!(is_met(&omitted, datetime), weekday == day, "{datetime}");
            }
        }
    }

    #[test]
    fn game_time_follows_the_server_without_daylight_saving_time() {
        use ClientType::*;
        for (client_type, offset) in [
            (Official, 8),
            (Bilibili, 8),
            (Txwy, 8),
            (YoStarEN, -7),
            (YoStarJP, 9),
            (YoStarKR, 9),
        ] {
            // 2026-01-06 and 2026-07-07 are Tuesdays.
            for date in ["2026-01-06", "2026-07-07"] {
                let before = clock(client_type, offset, &format!("{date}T03:59:59"));
                let after = clock(client_type, offset, &format!("{date}T04:00:00"));
                assert!(
                    is_met_at("{ weekdays: [Mon], timezone: Game }", &before),
                    "{client_type}"
                );
                assert!(
                    is_met_at("{ weekdays: [Tue], timezone: Game }", &after),
                    "{client_type}"
                );
                let time = "{ time_from: \"04:00\", time_until: \"04:01\", timezone: Game }";
                assert!(!is_met_at(time, &before), "{client_type}");
                assert!(is_met_at(time, &after), "{client_type}");
            }
        }
    }

    #[test]
    fn printed_remainder_fits_the_condition() {
        let divisor = NonZeroU32::new(7).unwrap();
        // The server, UTC and the local time zone are on different days.
        let clock = clock(ClientType::Official, 8, "2026-12-22T09:00:00");
        for (timezone, name) in [
            (TimeZone::Local, "Local"),
            (TimeZone::Utc(0), "0"),
            (TimeZone::Utc(14), "14"),
            (TimeZone::Game, "Game"),
        ] {
            let remainder = clock.remainder(divisor, timezone);
            let condition = format!("{{ divisor: 7, remainder: {remainder}, timezone: {name} }}");
            assert!(is_met_at(&condition, &clock), "{condition}");
        }
    }

    #[test]
    fn local_time_includes_daylight_saving_time() {
        let condition = "{ time_from: \"12:00\", time_until: \"12:01\", timezone: Local }";
        for (utc, expected) in [
            ("2026-01-06T17:00:00", true),
            ("2026-01-06T16:00:00", false),
            ("2026-07-07T17:00:00", false),
            ("2026-07-07T16:00:00", true),
        ] {
            let clock = clock(ClientType::Official, 0, utc);
            assert_eq!(is_met_at(condition, &clock), expected, "{utc}");
        }

        // The ordinary day changes at midnight, which is 05:00 UTC in winter.
        let monday = "{ weekdays: [Mon], timezone: Local }";
        let before = clock(ClientType::Official, 0, "2026-01-06T04:59:59");
        let after = clock(ClientType::Official, 0, "2026-01-06T05:00:00");
        assert!(is_met_at(monday, &before));
        assert!(!is_met_at(monday, &after));
    }

    #[test]
    fn cycles_count_days_since_the_common_era() {
        assert_eq!(days_from_ce(date(1, 1, 1)), 1);
        assert_eq!(days_from_ce(date(2024, 1, 27)), 738_912);

        // The number of days is even on 2024-01-27.
        for (datetime, game, ordinary) in [
            ("2024-01-27T03:59:59", 1, 0),
            ("2024-01-27T04:00:00", 0, 0),
            ("2024-01-28T00:00:00", 0, 1),
            ("2024-01-28T04:00:00", 1, 1),
        ] {
            for remainder in [0, 1] {
                let condition = format!("divisor: 2, remainder: {remainder}");
                assert_eq!(
                    is_met(&format!("{{ {condition}, timezone: Game }}"), datetime),
                    remainder == game,
                    "{datetime}"
                );
                assert_eq!(
                    is_met(&format!("{{ {condition}, timezone: 8 }}"), datetime),
                    remainder == ordinary,
                    "{datetime}"
                );
            }
        }
        assert!(is_met(
            "{ divisor: 2, timezone: Game }",
            "2024-01-27T04:00:00"
        ));
    }

    #[test]
    fn time_ranges_include_the_start_and_exclude_the_end() {
        for (condition, time, expected) in [
            ("{ time_from: \"16:00\" }", "15:59:59", false),
            ("{ time_from: \"16:00\" }", "16:00:00", true),
            ("{ time_from: \"16:00\" }", "23:59:59", true),
            // The game day changes at 04:00, but the clock does not.
            ("{ time_from: \"16:00\" }", "03:00:00", false),
            ("{ time_until: \"04:00\" }", "03:59:59", true),
            ("{ time_until: \"04:00\" }", "04:00:00", false),
            (
                "{ time_from: \"08:00\", time_until: \"09:00\" }",
                "08:00:00",
                true,
            ),
            (
                "{ time_from: \"08:00\", time_until: \"09:00\" }",
                "09:00:00",
                false,
            ),
            (
                "{ time_from: \"23:00\", time_until: \"02:00\" }",
                "22:59:59",
                false,
            ),
            (
                "{ time_from: \"23:00\", time_until: \"02:00\" }",
                "23:00:00",
                true,
            ),
            (
                "{ time_from: \"23:00\", time_until: \"02:00\" }",
                "01:59:59",
                true,
            ),
            (
                "{ time_from: \"23:00\", time_until: \"02:00\" }",
                "02:00:00",
                false,
            ),
            ("{ time_from: \"16:00\", timezone: 9 }", "15:00:00", true),
            ("{ time_from: \"16:00\", timezone: 9 }", "14:59:59", false),
        ] {
            assert_eq!(
                is_met(condition, &format!("2026-12-22T{time}")),
                expected,
                "{condition} at {time}"
            );
        }
    }

    #[test]
    fn date_ranges_include_the_start_and_exclude_the_end() {
        let from = "date_from: \"2026-12-24T16:00:00\"";
        let until = "date_until: \"2027-01-07T04:00\"";
        for (datetime, after_start, before_end) in [
            ("2026-12-24T15:59:59", false, true),
            ("2026-12-24T16:00:00", true, true),
            ("2027-01-07T03:59:59", true, true),
            ("2027-01-07T04:00:00", true, false),
        ] {
            assert_eq!(is_met(&format!("{{ {from} }}"), datetime), after_start);
            assert_eq!(is_met(&format!("{{ {until} }}"), datetime), before_end);
            assert_eq!(
                is_met(&format!("{{ {from}, {until} }}"), datetime),
                after_start && before_end
            );
        }
        let in_tokyo = format!("{{ {from}, timezone: 9 }}");
        assert!(is_met(&in_tokyo, "2026-12-24T15:00:00"));
        assert!(!is_met(&in_tokyo, "2026-12-24T14:59:59"));
    }

    #[test]
    fn conditions_are_combined() {
        // 2026-12-22 is a Tuesday.
        let datetime = "2026-12-22T12:00:00";
        for (condition, expected) in [
            (
                "{ all: [{ weekdays: [Tue] }, { time_from: \"12:00\" }] }",
                true,
            ),
            (
                "{ all: [{ weekdays: [Tue] }, { time_from: \"13:00\" }] }",
                false,
            ),
            (
                "{ any: [{ weekdays: [Mon] }, { time_from: \"12:00\" }] }",
                true,
            ),
            (
                "{ any: [{ weekdays: [Mon] }, { time_from: \"13:00\" }] }",
                false,
            ),
            ("{ not: { weekdays: [Mon] } }", true),
            ("{ not: { weekdays: [Tuesday] } }", false),
        ] {
            assert_eq!(is_met(condition, datetime), expected, "{condition}");
        }
    }

    #[test]
    fn side_story_data_is_only_loaded_if_needed() {
        let clock = clock(ClientType::Official, 8, "2026-12-22T12:00:00");
        for (condition, open, expected, loads) in [
            ("{ on_side_story: true }", true, true, 1),
            ("{ on_side_story: true }", false, false, 1),
            ("{ on_side_story: false }", false, true, 1),
            ("{ not: { on_side_story: true } }", true, false, 1),
            (
                "{ all: [{ weekdays: [Mon], timezone: Game }, { on_side_story: true }] }",
                true,
                false,
                0,
            ),
            (
                "{ any: [{ weekdays: [Tue], timezone: Game }, { on_side_story: true }] }",
                false,
                true,
                0,
            ),
        ] {
            let mut count = 0;
            let is_met = parse(condition).is_met(&clock, &mut || -> Result<_, Infallible> {
                count += 1;
                Ok(open)
            });
            assert_eq!((is_met, count), (Ok(expected), loads), "{condition}");
        }
    }
}
