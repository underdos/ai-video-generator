//! Scheduler: per-Niche Schedules evaluated against an injectable clock.
//!
//! A [`Schedule`] is a weekly rule: on which days ([`Days`]), at what time of
//! day in WIB ([`SCHEDULE_OFFSET`]), and how many videos to start. This crate
//! only does the calendar: when a Schedule runs ([`Schedule::runs_after`]) and
//! which run is due between two moments ([`Schedule::due`]). "Now" is always
//! passed in, so callers decide where time comes from. Studio stores
//! Schedules and starts the Productions; the `serve` role ticks it.

use time::{Duration, OffsetDateTime, Time, UtcOffset, Weekday};

/// Western Indonesian Time (UTC+7, no daylight saving): the zone a
/// Schedule's start time is in.
pub const SCHEDULE_OFFSET: UtcOffset = match UtcOffset::from_hms(7, 0, 0) {
    Ok(offset) => offset,
    Err(_) => panic!("UTC+7 is a valid offset"),
};

/// The days of the week, Monday first.
pub const WEEK: [Weekday; 7] = [
    Weekday::Monday,
    Weekday::Tuesday,
    Weekday::Wednesday,
    Weekday::Thursday,
    Weekday::Friday,
    Weekday::Saturday,
    Weekday::Sunday,
];

/// A set of days of the week.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Days(u8);

impl Days {
    /// No day at all.
    pub const NONE: Days = Days(0);
    /// Monday to Sunday.
    pub const EVERY_DAY: Days = Days(0b111_1111);

    /// The set holding exactly `days`.
    pub fn of(days: impl IntoIterator<Item = Weekday>) -> Self {
        days.into_iter().fold(Days::NONE, Days::with)
    }

    /// This set plus `day`.
    pub fn with(self, day: Weekday) -> Self {
        Days(self.0 | bit(day))
    }

    pub fn contains(self, day: Weekday) -> bool {
        self.0 & bit(day) != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The days in the set, Monday first.
    pub fn iter(self) -> impl Iterator<Item = Weekday> {
        WEEK.into_iter().filter(move |day| self.contains(*day))
    }

    /// One bit per day, Monday = bit 0, for storage.
    pub fn bits(self) -> u8 {
        self.0
    }

    /// The set stored as [`Days::bits`]; bits beyond Sunday are ignored.
    pub fn from_bits(bits: u8) -> Self {
        Days(bits & Days::EVERY_DAY.0)
    }
}

fn bit(day: Weekday) -> u8 {
    1 << day.number_days_from_monday()
}

/// A Niche's Schedule: on each of `days`, at `start` WIB, start
/// `videos_per_day` Productions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Schedule {
    /// Switched off, it never runs, but keeps its settings.
    pub enabled: bool,
    pub days: Days,
    /// Time of day in WIB, whole minutes.
    pub start: Time,
    pub videos_per_day: u8,
}

impl Default for Schedule {
    /// Off; every day at 06:00, one video.
    fn default() -> Self {
        Self {
            enabled: false,
            days: Days::EVERY_DAY,
            start: Time::from_hms(6, 0, 0).expect("06:00 is a time"),
            videos_per_day: 1,
        }
    }
}

impl Schedule {
    /// Every run strictly after `after`, earliest first. Empty when the
    /// Schedule is off or has no days.
    pub fn runs_after(&self, after: OffsetDateTime) -> impl Iterator<Item = OffsetDateTime> {
        let schedule = *self;
        let first_day = after.to_offset(SCHEDULE_OFFSET).date();
        let active = schedule.enabled && !schedule.days.is_empty();
        (0..)
            .map_while(move |offset| first_day.checked_add(Duration::days(offset)))
            .take_while(move |_| active)
            .filter(move |day| schedule.days.contains(day.weekday()))
            .map(move |day| day.with_time(schedule.start).assume_offset(SCHEDULE_OFFSET))
            .filter(move |run| *run > after)
    }

    /// The first `count` runs after `now`.
    pub fn upcoming(&self, now: OffsetDateTime, count: usize) -> Vec<OffsetDateTime> {
        self.runs_after(now).take(count).collect()
    }

    /// The latest run in `(since, now]`, if any: the one to start now.
    /// Earlier runs in that window were missed and are not caught up.
    pub fn due(&self, since: OffsetDateTime, now: OffsetDateTime) -> Option<OffsetDateTime> {
        // Runs are at most a week apart, so the latest one up to `now` is
        // within the week before it.
        let window_start = since.max(now - Duration::weeks(1));
        self.runs_after(window_start)
            .take_while(|run| *run <= now)
            .last()
    }
}
