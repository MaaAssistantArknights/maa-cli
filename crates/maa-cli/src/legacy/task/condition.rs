use jiff::{
    Timestamp,
    civil::{Date, DateTime, Time, Weekday, date},
    fmt::strtime::BrokenDownTime,
    tz::{self, TimeZone},
};
use maa_types::ClientType;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de, ser};

use crate::activity::has_side_story_open;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[cfg_attr(test, derive(PartialEq))]
#[serde(tag = "type")]
pub enum Condition {
    /// The task is always active
    #[default]
    Always,
    /// The task is active on the specified weekdays
    ///
    /// By default, use the weekday in user local time zone.
    /// If client is specified, use the weekday in the server time zone and start of the day will
    /// be 04:00:00 instead of 00:00:00 in server time zone, and the end of the day will be
    /// 03:59:59.
    Weekday {
        #[serde(
            deserialize_with = "deserialize_weekdays",
            serialize_with = "serialize_weekdays"
        )]
        weekdays: Vec<Weekday>,
        #[serde(
            default,
            alias = "client",
            skip_serializing_if = "TimeOffset::is_local"
        )]
        timezone: TimeOffset,
    },
    /// Day modula
    ///
    /// The task is active on `num_days % divisor == remainder`.
    /// The `num_days` is the number of days since the Common Era, (i.e. 0001-01-01 is 1).
    /// If `remainder` is not specified, it is 0.
    DayMod {
        divisor: u32,
        #[serde(default, skip_serializing_if = "is_zero_u32")]
        remainder: u32,
        #[serde(default, skip_serializing_if = "TimeOffset::is_local")]
        timezone: TimeOffset,
    },
    /// The task is active on the specified time range
    ///
    /// If `start` is `None`, the task is active before `end`.
    /// If `end` is `None`, the task is active after `start`.
    Time {
        #[serde(
            default,
            deserialize_with = "deserialize_time",
            skip_serializing_if = "Option::is_none"
        )]
        start: Option<Time>,
        #[serde(
            default,
            deserialize_with = "deserialize_time",
            skip_serializing_if = "Option::is_none"
        )]
        end: Option<Time>,
        #[serde(default, skip_serializing_if = "TimeOffset::is_local")]
        timezone: TimeOffset,
    },
    /// The task is active on the specified datetime range
    ///
    /// If `start` is `None`, the task is active before `end`.
    /// If `end` is `None`, the task is active after `start`.
    DateTime {
        #[serde(
            default,
            deserialize_with = "deserialize_datetime",
            skip_serializing_if = "Option::is_none"
        )]
        start: Option<DateTime>,
        #[serde(
            default,
            deserialize_with = "deserialize_datetime",
            skip_serializing_if = "Option::is_none"
        )]
        end: Option<DateTime>,
        #[serde(default, skip_serializing_if = "TimeOffset::is_local")]
        timezone: TimeOffset,
    },
    OnSideStory {
        #[serde(default, skip_serializing_if = "is_official")]
        client: ClientType,
    },
    /// The task is active if all the sub-conditions are met
    #[serde(alias = "Combined")]
    And { conditions: Vec<Condition> },
    /// The task is active if any of the sub-conditions is met
    Or { conditions: Vec<Condition> },
    /// The task is active if the inner condition is not met
    Not { condition: Box<Condition> },
}

fn is_zero_u32(value: &u32) -> bool {
    *value == 0
}

fn serialize_weekdays<S: Serializer>(
    weekdays: &[Weekday],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let mut time = BrokenDownTime::default();
    weekdays
        .iter()
        .map(|&weekday| {
            time.set_weekday(Some(weekday));
            time.to_string("%a").map_err(ser::Error::custom)
        })
        .collect::<Result<Vec<_>, S::Error>>()?
        .serialize(serializer)
}

fn deserialize_weekdays<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<Weekday>, D::Error> {
    Vec::<String>::deserialize(deserializer)?
        .iter()
        .map(|name| {
            BrokenDownTime::parse("%a", name)
                .or_else(|_| BrokenDownTime::parse("%A", name))
                .ok()
                .and_then(|parsed| parsed.weekday())
                .ok_or_else(|| de::Error::custom(format!("Invalid weekday {name:?}")))
        })
        .collect()
}

fn deserialize_time<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Time>, D::Error> {
    Option::<String>::deserialize(deserializer)?
        .map(|s| {
            let s = s.trim();
            Time::strptime("%H : %M : %S%.f", s)
                .or_else(|_| Time::strptime("%H : %M", s))
                .map_err(de::Error::custom)
        })
        .transpose()
}

fn deserialize_datetime<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<DateTime>, D::Error> {
    Option::<String>::deserialize(deserializer)?
        .map(|s| DateTime::strptime("%Y - %m - %d T %H : %M : %S%.f", s.trim()))
        .transpose()
        .map_err(de::Error::custom)
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[cfg_attr(test, derive(PartialEq))]
#[serde(untagged)]
pub enum TimeOffset {
    Client(ClientType),
    TimeZone(i8),
    #[default]
    Local,
}

fn is_official(client: &ClientType) -> bool {
    *client == ClientType::Official
}

impl TimeOffset {
    const fn is_local(&self) -> bool {
        matches!(self, Self::Local)
    }

    /// Get the current date time in given time zone
    fn naive_now(self) -> DateTime {
        self.date_time(Timestamp::now())
    }

    /// Get the naive date time of the given date time in the given time zone
    fn date_time(self, timestamp: Timestamp) -> DateTime {
        match self {
            Self::TimeZone(hours) => tz::offset(hours).to_datetime(timestamp),
            Self::Client(client) => tz::offset(client.server_time_zone()).to_datetime(timestamp),
            Self::Local => TimeZone::system().to_datetime(timestamp),
        }
    }
}

impl Condition {
    pub fn is_active(&self) -> bool {
        use Condition::*;
        match *self {
            Always => true,
            Weekday {
                ref weekdays,
                timezone,
            } => weekdays.contains(&timezone.naive_now().weekday()),
            DayMod {
                divisor,
                remainder,
                timezone,
            } => remainder_of_day_mod(timezone, divisor) == remainder,
            Time {
                start,
                end,
                timezone,
            } => {
                let now_time = timezone.naive_now().time();

                match (start, end) {
                    (Some(s), Some(e)) => time_in_range(now_time, s, e),
                    (Some(s), None) => now_time >= s,
                    (None, Some(e)) => now_time < e,
                    (None, None) => true,
                }
            }
            DateTime {
                start,
                end,
                timezone,
            } => {
                let now = timezone.naive_now();
                match (start, end) {
                    (Some(s), Some(e)) => now >= s && now < e,
                    (Some(s), None) => now >= s,
                    (None, Some(e)) => now < e,
                    (None, None) => true,
                }
            }
            OnSideStory { client } => has_side_story_open(client),
            And { ref conditions } => {
                for condition in conditions {
                    if !condition.is_active() {
                        return false;
                    }
                }
                true
            }
            Or { ref conditions } => {
                for condition in conditions {
                    if condition.is_active() {
                        return true;
                    }
                }
                false
            }
            Not { ref condition } => !condition.is_active(),
        }
    }
}

fn time_in_range(time: Time, start: Time, end: Time) -> bool {
    if start <= end {
        start <= time && time < end
    } else {
        start <= time || time < end
    }
}

pub fn remainder_of_day_mod(tz: TimeOffset, divisor: u32) -> u32 {
    days_from_ce(tz.naive_now().date()) % divisor
}

fn days_from_ce(day: Date) -> u32 {
    (day - date(0, 12, 31)).get_days() as u32
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn civil_datetime(y: i16, m: i8, d: i8, h: i8, mi: i8, s: i8) -> DateTime {
        date(y, m, d).at(h, mi, s, 0)
    }

    mod active {
        use jiff::{SignedDuration, ZonedDateTime, civil::time as civil_time};

        use super::*;

        #[test]
        fn always() {
            assert!(Condition::Always.is_active());
        }

        #[test]
        fn weekday() {
            let now = ZonedDateTime::now();
            let weekday = now.weekday();
            let now_in_cn = tz::offset(8).to_datetime(now.timestamp());
            let weekday_in_cn = now_in_cn.weekday();
            let server_start_of_day = civil_time(4, 0, 0, 0);
            let should_be_prev_day = now_in_cn.time() < server_start_of_day;

            use TimeOffset::*;
            assert!(
                Condition::Weekday {
                    weekdays: vec![weekday],
                    timezone: Local
                }
                .is_active()
            );
            assert!(
                !Condition::Weekday {
                    weekdays: vec![weekday.previous(), weekday.next()],
                    timezone: Local,
                }
                .is_active()
            );

            assert_eq!(
                Condition::Weekday {
                    weekdays: vec![weekday_in_cn],
                    timezone: Client(ClientType::Official),
                }
                .is_active(),
                !should_be_prev_day
            );

            assert_eq!(
                Condition::Weekday {
                    weekdays: vec![weekday_in_cn.previous(), weekday_in_cn.next()],
                    timezone: Client(ClientType::Official),
                }
                .is_active(),
                should_be_prev_day
            );
        }

        #[test]
        fn time_offset() {
            fn datetime(hours: i8, y: i16, m: i8, d: i8, h: i8, mi: i8) -> Timestamp {
                // The fixture dates are within the supported timestamp range.
                tz::offset(hours)
                    .to_timestamp(date(y, m, d).at(h, mi, 0, 0))
                    .unwrap()
            }

            assert_eq!(
                TimeOffset::Client(ClientType::Official).date_time(datetime(8, 2024, 2, 14, 4, 0)),
                civil_datetime(2024, 2, 14, 0, 0, 0),
            );

            assert_eq!(
                TimeOffset::Client(ClientType::YoStarJP).date_time(datetime(8, 2024, 2, 14, 4, 0)),
                civil_datetime(2024, 2, 14, 1, 0, 0),
            );

            assert_eq!(
                TimeOffset::TimeZone(8).date_time(datetime(8, 2024, 2, 14, 4, 0)),
                civil_datetime(2024, 2, 14, 4, 0, 0),
            );

            assert_eq!(
                TimeOffset::TimeZone(0).date_time(datetime(8, 2024, 2, 14, 4, 0)),
                civil_datetime(2024, 2, 13, 20, 0, 0),
            );

            assert_eq!(
                TimeOffset::TimeZone(-7).date_time(datetime(8, 2024, 2, 14, 4, 0)),
                civil_datetime(2024, 2, 13, 13, 0, 0),
            );

            // Campat test for old implementation of Weekday
            fn game_date(datetime: Timestamp, client: ClientType) -> Date {
                TimeOffset::Client(client).date_time(datetime).date()
            }

            // local and server in the same time zone
            assert_eq!(
                game_date(datetime(8, 2024, 2, 14, 0, 0), ClientType::Official),
                date(2024, 2, 13),
            );
            assert_eq!(
                game_date(datetime(8, 2024, 2, 14, 4, 1), ClientType::Official),
                date(2024, 2, 14),
            );

            // local is late than server
            assert_eq!(
                game_date(datetime(-7, 2024, 2, 13, 10, 0), ClientType::YoStarJP),
                date(2024, 2, 13),
            );
            assert_eq!(
                game_date(datetime(-7, 2024, 2, 13, 19, 0), ClientType::YoStarJP),
                date(2024, 2, 14),
            );

            // local is early than server
            assert_eq!(
                game_date(datetime(8, 2024, 2, 14, 4, 0), ClientType::YoStarEN),
                date(2024, 2, 13),
            );
            assert_eq!(
                game_date(datetime(8, 2024, 2, 14, 20, 0), ClientType::YoStarEN),
                date(2024, 2, 14),
            );

            // This is a very unusual case that the local time zone is UTC+14 and server time zone
            // is UTC-7 For local time 2024-02-15 00:00:00, the server time is
            // 2024-02-14 03:00:00 Thus the game date is 2024-02-13 even though the
            // local date is 2024-02-15
            assert_eq!(
                game_date(datetime(14, 2024, 2, 15, 0, 0), ClientType::YoStarEN),
                date(2024, 2, 13),
            );
        }

        #[test]
        fn day_mod() {
            assert_eq!(days_from_ce(date(1, 1, 1)), 1);
            assert_eq!(days_from_ce(date(1, 1, 2)), 2);
            assert_eq!(days_from_ce(date(2024, 1, 27)), 738912);
            assert_eq!(days_from_ce(date(2024, 2, 27)), 738943);
            assert_eq!(days_from_ce(date(2025, 1, 27)), 739278);

            let num_days = days_from_ce(ZonedDateTime::now().date());

            assert!(
                Condition::DayMod {
                    divisor: 1,
                    remainder: 0,
                    timezone: TimeOffset::Local,
                }
                .is_active()
            );

            assert_eq!(
                Condition::DayMod {
                    divisor: 2,
                    remainder: 0,
                    timezone: TimeOffset::Local
                }
                .is_active(),
                num_days.is_multiple_of(2)
            );

            assert_eq!(
                Condition::DayMod {
                    divisor: 2,
                    remainder: 1,
                    timezone: TimeOffset::Local
                }
                .is_active(),
                num_days % 2 == 1
            );
        }

        #[test]
        fn time() {
            let now = ZonedDateTime::now();
            let now_time = now.time();

            assert!(
                Condition::Time {
                    start: Some(now_time.wrapping_add(SignedDuration::from_secs(-10))),
                    end: Some(now_time.wrapping_add(SignedDuration::from_secs(10))),
                    timezone: TimeOffset::Local,
                }
                .is_active()
            );
            assert!(
                Condition::Time {
                    start: Some(now_time.wrapping_add(SignedDuration::from_secs(-10))),
                    end: None,
                    timezone: TimeOffset::Local
                }
                .is_active()
            );
            assert!(
                Condition::Time {
                    start: None,
                    end: Some(now_time.wrapping_add(SignedDuration::from_secs(10))),
                    timezone: TimeOffset::Local
                }
                .is_active()
            );
            assert!(
                Condition::Time {
                    start: None,
                    end: None,
                    timezone: TimeOffset::Local
                }
                .is_active()
            );
            assert!(
                !Condition::Time {
                    start: Some(now_time.wrapping_add(SignedDuration::from_secs(10))),
                    end: Some(now_time.wrapping_add(SignedDuration::from_secs(20))),
                    timezone: TimeOffset::Local
                }
                .is_active()
            );
            assert!(
                !Condition::Time {
                    start: Some(now_time.wrapping_add(SignedDuration::from_secs(10))),
                    end: None,
                    timezone: TimeOffset::Local
                }
                .is_active()
            );
            assert!(
                !Condition::Time {
                    start: None,
                    end: Some(now_time.wrapping_add(SignedDuration::from_secs(-10))),
                    timezone: TimeOffset::Local
                }
                .is_active()
            );
        }

        #[test]
        fn test_time_in_range() {
            fn time_from_hms(h: i8, m: i8, s: i8) -> Time {
                civil_time(h, m, s, 0)
            }

            let start = time_from_hms(1, 0, 0);
            let end = time_from_hms(2, 59, 59);

            assert!(time_in_range(time_from_hms(1, 0, 0), start, end));
            assert!(time_in_range(time_from_hms(1, 0, 1), start, end));
            assert!(time_in_range(time_from_hms(2, 59, 58), start, end));
            assert!(!time_in_range(time_from_hms(0, 59, 59), start, end));
            assert!(!time_in_range(time_from_hms(2, 59, 59), start, end));

            let start = time_from_hms(23, 0, 0);
            let end = time_from_hms(1, 59, 59);

            assert!(time_in_range(time_from_hms(23, 0, 0), start, end));
            assert!(time_in_range(time_from_hms(23, 0, 1), start, end));
            assert!(time_in_range(time_from_hms(1, 59, 58), start, end));
            assert!(!time_in_range(time_from_hms(22, 59, 59), start, end));
            assert!(!time_in_range(time_from_hms(1, 59, 59), start, end));
        }

        #[test]
        fn datetime() {
            let now = ZonedDateTime::now();
            let now_datetime = now.datetime();

            assert!(
                Condition::DateTime {
                    start: Some(now_datetime + SignedDuration::from_secs(-10)),
                    end: Some(now_datetime + SignedDuration::from_secs(10)),
                    timezone: TimeOffset::Local,
                }
                .is_active()
            );
            assert!(
                Condition::DateTime {
                    start: Some(now_datetime + SignedDuration::from_secs(-10)),
                    end: None,
                    timezone: TimeOffset::Local
                }
                .is_active()
            );
            assert!(
                Condition::DateTime {
                    start: None,
                    end: Some(now_datetime + SignedDuration::from_secs(10)),
                    timezone: TimeOffset::Local
                }
                .is_active()
            );
            assert!(
                Condition::DateTime {
                    start: None,
                    end: None,
                    timezone: TimeOffset::Local
                }
                .is_active()
            );
            assert!(
                !Condition::DateTime {
                    start: Some(now_datetime + SignedDuration::from_secs(10)),
                    end: Some(now_datetime + SignedDuration::from_secs(20)),
                    timezone: TimeOffset::Local
                }
                .is_active()
            );
            assert!(
                !Condition::DateTime {
                    start: Some(now_datetime + SignedDuration::from_secs(10)),
                    end: None,
                    timezone: TimeOffset::Local
                }
                .is_active()
            );
            assert!(
                !Condition::DateTime {
                    start: None,
                    end: Some(now_datetime + SignedDuration::from_secs(-10)),
                    timezone: TimeOffset::Local
                }
                .is_active()
            );
        }

        // It's hart to test OnSideStory, because it depends on real world data
        // #[test]
        // fn on_side_story() {}

        #[test]
        fn boolean() {
            assert!(
                Condition::And {
                    conditions: vec![Condition::Always, Condition::Always]
                }
                .is_active()
            );
            assert!(
                !Condition::And {
                    conditions: vec![Condition::Always, Condition::Not {
                        condition: Box::new(Condition::Always)
                    },]
                }
                .is_active()
            );

            assert!(
                Condition::Or {
                    conditions: vec![Condition::Always, Condition::Not {
                        condition: Box::new(Condition::Always)
                    }]
                }
                .is_active()
            );

            assert!(
                !Condition::Or {
                    conditions: vec![
                        Condition::Not {
                            condition: Box::new(Condition::Always)
                        },
                        Condition::Not {
                            condition: Box::new(Condition::Always)
                        }
                    ]
                }
                .is_active()
            );

            assert!(
                !Condition::Not {
                    condition: Box::new(Condition::Always)
                }
                .is_active()
            );
        }
    }

    mod serde {
        use serde_test::{Token, assert_de_tokens};

        use super::*;

        #[test]
        fn weekday() {
            assert_de_tokens(
                &Condition::Weekday {
                    weekdays: vec![Weekday::Monday, Weekday::Wednesday, Weekday::Friday],
                    timezone: TimeOffset::Client(ClientType::Official),
                },
                &[
                    Token::Map { len: Some(2) },
                    Token::Str("type"),
                    Token::Str("Weekday"),
                    Token::Str("weekdays"),
                    Token::Seq { len: Some(3) },
                    Token::Str("Mon"),
                    Token::Str("Wed"),
                    Token::Str("Fri"),
                    Token::SeqEnd,
                    Token::Str("client"),
                    Token::Str("Official"),
                    Token::MapEnd,
                ],
            );

            assert_de_tokens(
                &Condition::Weekday {
                    weekdays: vec![Weekday::Monday, Weekday::Wednesday, Weekday::Friday],
                    timezone: TimeOffset::Client(ClientType::Official),
                },
                &[
                    Token::Map { len: Some(2) },
                    Token::Str("type"),
                    Token::Str("Weekday"),
                    Token::Str("weekdays"),
                    Token::Seq { len: Some(3) },
                    Token::Str("Mon"),
                    Token::Str("Wed"),
                    Token::Str("Fri"),
                    Token::SeqEnd,
                    Token::Str("timezone"),
                    Token::Str("Official"),
                    Token::MapEnd,
                ],
            );

            assert_de_tokens(
                &Condition::Weekday {
                    weekdays: vec![Weekday::Monday, Weekday::Wednesday, Weekday::Friday],
                    timezone: TimeOffset::Local,
                },
                &[
                    Token::Map { len: Some(2) },
                    Token::Str("type"),
                    Token::Str("Weekday"),
                    Token::Str("weekdays"),
                    Token::Seq { len: Some(3) },
                    Token::Str("mOnDaY"),
                    Token::Str("Wednesday"),
                    Token::Str("Friday"),
                    Token::SeqEnd,
                    Token::MapEnd,
                ],
            );
        }

        #[test]
        fn day_mod() {
            let cond = Condition::DayMod {
                divisor: 7,
                remainder: 0,
                timezone: TimeOffset::Local,
            };

            assert_de_tokens(&cond, &[
                Token::Map { len: Some(3) },
                Token::Str("type"),
                Token::Str("DayMod"),
                Token::Str("divisor"),
                Token::U32(7),
                Token::Str("remainder"),
                Token::U32(0),
                Token::MapEnd,
            ]);

            assert_de_tokens(&cond, &[
                Token::Map { len: Some(2) },
                Token::Str("type"),
                Token::Str("DayMod"),
                Token::Str("divisor"),
                Token::U32(7),
                Token::MapEnd,
            ]);
        }

        #[test]
        fn time() {
            assert_de_tokens(
                &Condition::Time {
                    start: Some(jiff::civil::time(1, 0, 0, 0)),
                    end: Some(jiff::civil::time(2, 59, 59, 0)),
                    timezone: TimeOffset::Local,
                },
                &[
                    Token::Map { len: Some(3) },
                    Token::Str("type"),
                    Token::Str("Time"),
                    Token::Str("start"),
                    Token::Str("01:00:00"),
                    Token::Str("end"),
                    Token::Str("02:59:59"),
                    Token::MapEnd,
                ],
            );

            assert_de_tokens(
                &Condition::Time {
                    start: Some(jiff::civil::time(1, 0, 0, 0)),
                    end: None,
                    timezone: TimeOffset::Client(ClientType::Official),
                },
                &[
                    Token::Map { len: Some(3) },
                    Token::Str("type"),
                    Token::Str("Time"),
                    Token::Str("start"),
                    Token::Str("01:00:00"),
                    Token::Str("timezone"),
                    Token::Str("Official"),
                    Token::MapEnd,
                ],
            );
        }

        #[test]
        fn datetime() {
            assert_de_tokens(
                &Condition::DateTime {
                    start: Some(civil_datetime(2021, 8, 1, 16, 0, 0)),
                    end: Some(civil_datetime(2021, 8, 21, 4, 0, 0)),
                    timezone: TimeOffset::Local,
                },
                &[
                    Token::Map { len: Some(3) },
                    Token::Str("type"),
                    Token::Str("DateTime"),
                    Token::Str("start"),
                    Token::Str("2021-08-01T16:00:00"),
                    Token::Str("end"),
                    Token::Str("2021-08-21T04:00:00"),
                    Token::MapEnd,
                ],
            );

            assert_de_tokens(
                &Condition::DateTime {
                    start: None,
                    end: Some(civil_datetime(2021, 8, 21, 4, 0, 0)),
                    timezone: TimeOffset::TimeZone(8),
                },
                &[
                    Token::Map { len: Some(3) },
                    Token::Str("type"),
                    Token::Str("DateTime"),
                    Token::Str("end"),
                    Token::Str("2021-08-21T04:00:00"),
                    Token::Str("timezone"),
                    Token::I8(8),
                    Token::MapEnd,
                ],
            );
        }

        #[test]
        fn civil_time_config() -> serde_json::Result<()> {
            assert_eq!(
                serde_json::from_str::<Condition>(
                    r#"{"type":"Time","start":"1:02","end":"03:04:05.25"}"#,
                )?,
                Condition::Time {
                    start: Some(jiff::civil::time(1, 2, 0, 0)),
                    end: Some(jiff::civil::time(3, 4, 5, 250_000_000)),
                    timezone: TimeOffset::Local,
                },
            );
            assert_eq!(
                serde_json::from_str::<Condition>(
                    r#"{"type":"DateTime","start":"2024-2-3T4:05:06.25","end":null}"#,
                )?,
                Condition::DateTime {
                    start: Some(date(2024, 2, 3).at(4, 5, 6, 250_000_000)),
                    end: None,
                    timezone: TimeOffset::Local,
                },
            );
            assert!(
                serde_json::from_str::<Condition>(
                    r#"{"type":"DateTime","start":"2024-02-03T04:05:06+08:00"}"#,
                )
                .is_err(),
            );
            Ok(())
        }

        #[test]
        fn on_side_story() {
            assert_de_tokens(
                &Condition::OnSideStory {
                    client: ClientType::Official,
                },
                &[
                    Token::Map { len: Some(1) },
                    Token::Str("type"),
                    Token::Str("OnSideStory"),
                    Token::MapEnd,
                ],
            );

            assert_de_tokens(
                &Condition::OnSideStory {
                    client: ClientType::Txwy,
                },
                &[
                    Token::Map { len: Some(2) },
                    Token::Str("type"),
                    Token::Str("OnSideStory"),
                    Token::Str("client"),
                    Token::Str("txwy"),
                    Token::MapEnd,
                ],
            );
        }

        #[test]
        fn boolean() {
            assert_de_tokens(
                &Condition::And {
                    conditions: vec![Condition::Always, Condition::Always],
                },
                &[
                    Token::Map { len: Some(2) },
                    Token::Str("type"),
                    Token::Str("Combined"),
                    Token::Str("conditions"),
                    Token::Seq { len: Some(2) },
                    Token::Map { len: Some(1) },
                    Token::Str("type"),
                    Token::Str("Always"),
                    Token::MapEnd,
                    Token::Map { len: Some(1) },
                    Token::Str("type"),
                    Token::Str("Always"),
                    Token::MapEnd,
                    Token::SeqEnd,
                    Token::MapEnd,
                ],
            );

            assert_de_tokens(
                &Condition::And {
                    conditions: vec![Condition::Always, Condition::Always],
                },
                &[
                    Token::Map { len: Some(2) },
                    Token::Str("type"),
                    Token::Str("And"),
                    Token::Str("conditions"),
                    Token::Seq { len: Some(2) },
                    Token::Map { len: Some(1) },
                    Token::Str("type"),
                    Token::Str("Always"),
                    Token::MapEnd,
                    Token::Map { len: Some(1) },
                    Token::Str("type"),
                    Token::Str("Always"),
                    Token::MapEnd,
                    Token::SeqEnd,
                    Token::MapEnd,
                ],
            );

            assert_de_tokens(
                &Condition::Or {
                    conditions: vec![Condition::Always, Condition::Always],
                },
                &[
                    Token::Map { len: Some(2) },
                    Token::Str("type"),
                    Token::Str("Or"),
                    Token::Str("conditions"),
                    Token::Seq { len: Some(2) },
                    Token::Map { len: Some(1) },
                    Token::Str("type"),
                    Token::Str("Always"),
                    Token::MapEnd,
                    Token::Map { len: Some(1) },
                    Token::Str("type"),
                    Token::Str("Always"),
                    Token::MapEnd,
                    Token::SeqEnd,
                    Token::MapEnd,
                ],
            );

            assert_de_tokens(
                &Condition::Not {
                    condition: Box::new(Condition::Always),
                },
                &[
                    Token::Map { len: Some(2) },
                    Token::Str("type"),
                    Token::Str("Not"),
                    Token::Str("condition"),
                    Token::Map { len: Some(1) },
                    Token::Str("type"),
                    Token::Str("Always"),
                    Token::MapEnd,
                    Token::MapEnd,
                ],
            );
        }
    }
}
