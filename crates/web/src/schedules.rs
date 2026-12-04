//! A Niche's Schedule from the browser: the server functions behind the
//! Niche Editor's *Jadwal* tab (S2-05) and the plain data they exchange.
//! Studio decides; this module only translates for the browser.

use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use serde::{Deserialize, Serialize};

use crate::niches::NICHES_PATH;

/// The *Jadwal* tab of the Niche `id`.
pub fn schedule_path(id: i64) -> String {
    format!("{NICHES_PATH}/{id}/jadwal")
}

/// Short Indonesian day names, Monday first, as the day buttons show them.
pub const DAY_NAMES: [&str; 7] = ["Sen", "Sel", "Rab", "Kam", "Jum", "Sab", "Min"];

/// The most videos a Schedule starts per day (Studio's limit).
pub const MAX_VIDEOS_PER_DAY: u8 = 5;

/// The tab's settings, as the browser edits them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleForm {
    pub enabled: bool,
    /// Monday first.
    pub days: [bool; 7],
    /// `HH:MM` in WIB.
    pub start: String,
    /// `1`–`5`.
    pub videos_per_day: String,
}

/// One upcoming run in the *Berikutnya* card, in WIB.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpcomingRun {
    /// E.g. `Sen, 7 Des`.
    pub date: String,
    /// E.g. `06:00`.
    pub time: String,
}

/// How far a scheduled Production goes on its own, from the Niche's
/// Review Gate settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateReminder {
    pub title: String,
    pub description: String,
}

/// What the tab needs to open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleEditorData {
    pub niche_name: String,
    pub form: ScheduleForm,
    pub upcoming: Vec<UpcomingRun>,
    pub gates: GateReminder,
}

/// A form field Studio (or the server) refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScheduleFieldError {
    Days,
    Start,
    VideosPerDay,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SaveScheduleOutcome {
    /// Saved; the upcoming runs it gives.
    Saved(Vec<UpcomingRun>),
    Invalid(Vec<ScheduleFieldError>),
    NotFound,
}

#[server(endpoint = "niche/schedule/load")]
pub async fn load_schedule(id: i64) -> Result<Option<ScheduleEditorData>, ServerFnError> {
    let studio = studio()?;
    let Some(niche) = studio.niche(id.into()).await.map_err(internal)? else {
        return Ok(None);
    };
    let Some(schedule) = studio.schedule(id.into()).await.map_err(internal)? else {
        return Ok(None);
    };
    Ok(Some(ScheduleEditorData {
        niche_name: niche.settings.name,
        form: convert::to_form(&schedule.schedule),
        upcoming: convert::upcoming(&schedule.upcoming),
        gates: convert::gate_reminder(
            &niche.review_gates,
            studio.telegram_chat().await.map_err(internal)?.is_some(),
        ),
    }))
}

#[server(endpoint = "niche/schedule/save", input = Json)]
pub async fn save_schedule(
    id: i64,
    form: ScheduleForm,
) -> Result<SaveScheduleOutcome, ServerFnError> {
    use studio::{SaveScheduleError, ScheduleProblem};

    let schedule = match convert::from_form(&form) {
        Ok(schedule) => schedule,
        Err(errors) => return Ok(SaveScheduleOutcome::Invalid(errors)),
    };
    let studio = studio()?;
    match studio.edit_schedule(id.into(), schedule).await {
        Ok(()) => {}
        Err(SaveScheduleError::NotFound) => return Ok(SaveScheduleOutcome::NotFound),
        Err(SaveScheduleError::Invalid(problems)) => {
            return Ok(SaveScheduleOutcome::Invalid(
                problems
                    .iter()
                    .map(|problem| match problem {
                        ScheduleProblem::NoDays => ScheduleFieldError::Days,
                        ScheduleProblem::VideosPerDayOutOfRange { .. } => {
                            ScheduleFieldError::VideosPerDay
                        }
                    })
                    .collect(),
            ));
        }
        Err(SaveScheduleError::Studio(error)) => return Err(internal(error)),
    }
    let upcoming = studio
        .schedule(id.into())
        .await
        .map_err(internal)?
        .map(|schedule| convert::upcoming(&schedule.upcoming))
        .unwrap_or_default();
    Ok(SaveScheduleOutcome::Saved(upcoming))
}

#[cfg(feature = "ssr")]
fn studio() -> Result<studio::Studio, ServerFnError> {
    use_context::<studio::Studio>().ok_or_else(|| ServerFnError::new("Studio is not available"))
}

#[cfg(feature = "ssr")]
fn internal(error: studio::Error) -> ServerFnError {
    tracing::error!(%error, "Schedule request failed");
    ServerFnError::new("Terjadi kesalahan di server.")
}

/// Between Studio's Schedule and the browser's form.
#[cfg(feature = "ssr")]
mod convert {
    use studio::{Days, GateMode, ReviewGateSettings, SCHEDULE_OFFSET, Schedule, WEEK};
    use time::{OffsetDateTime, Time};

    use super::{DAY_NAMES, GateReminder, ScheduleFieldError, ScheduleForm, UpcomingRun};

    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
    ];

    fn hh_mm(time: Time) -> String {
        format!("{:02}:{:02}", time.hour(), time.minute())
    }

    pub fn to_form(schedule: &Schedule) -> ScheduleForm {
        ScheduleForm {
            enabled: schedule.enabled,
            days: WEEK.map(|day| schedule.days.contains(day)),
            start: hh_mm(schedule.start),
            videos_per_day: schedule.videos_per_day.to_string(),
        }
    }

    /// The Schedule, or the fields that cannot be read. Rules are Studio's
    /// to check.
    pub fn from_form(form: &ScheduleForm) -> Result<Schedule, Vec<ScheduleFieldError>> {
        let start = parse_time(&form.start);
        let videos = form.videos_per_day.trim().parse::<u8>();
        let mut errors = Vec::new();
        if start.is_none() {
            errors.push(ScheduleFieldError::Start);
        }
        if videos.is_err() {
            errors.push(ScheduleFieldError::VideosPerDay);
        }
        let (Some(start), Ok(videos_per_day)) = (start, videos) else {
            return Err(errors);
        };
        Ok(Schedule {
            enabled: form.enabled,
            days: Days::of(
                WEEK.into_iter()
                    .zip(form.days)
                    .filter(|(_, on)| *on)
                    .map(|(day, _)| day),
            ),
            start,
            videos_per_day,
        })
    }

    /// `HH:MM` (a time input may add `:SS`).
    fn parse_time(text: &str) -> Option<Time> {
        let mut parts = text.trim().split(':');
        let hour = parts.next()?.parse::<u8>().ok()?;
        let minute = parts.next()?.parse::<u8>().ok()?;
        Time::from_hms(hour, minute, 0).ok()
    }

    pub fn upcoming(runs: &[OffsetDateTime]) -> Vec<UpcomingRun> {
        runs.iter()
            .map(|run| {
                let run = run.to_offset(SCHEDULE_OFFSET);
                let day = DAY_NAMES[usize::from(run.weekday().number_days_from_monday())];
                let month = MONTHS[usize::from(u8::from(run.month()) - 1)];
                UpcomingRun {
                    date: format!("{day}, {} {month}", run.day()),
                    time: hh_mm(run.time()),
                }
            })
            .collect()
    }

    /// How far a scheduled Production gets before it waits for the
    /// Operator: up to the first Manual gate (and the Operator hears of it
    /// on Telegram when a chat is linked).
    pub fn gate_reminder(gates: &ReviewGateSettings, telegram: bool) -> GateReminder {
        let auto = |mode: GateMode| mode == GateMode::Autopilot;
        let (title, description) =
            match (auto(gates.idea), auto(gates.story), auto(gates.storyboard)) {
                (true, true, true) => (
                    "Semua Review Gate di Autopilot",
                    "Produksi terjadwal berjalan sendiri dari riset sampai Final Video.",
                ),
                (true, true, false) => (
                    "Idea & Story Gate di Autopilot",
                    "Produksi terjadwal akan berjalan sampai Storyboard Gate, lalu menunggu Anda.",
                ),
                (true, false, _) => (
                    "Idea Gate di Autopilot",
                    "Produksi terjadwal akan berjalan sampai Story Gate, lalu menunggu Anda.",
                ),
                (false, _, _) => (
                    "Idea Gate masih manual",
                    "Produksi terjadwal akan riset tren, lalu menunggu Anda memilih Idea.",
                ),
            };
        let description = match description.strip_suffix(", lalu menunggu Anda.") {
            Some(start) if telegram => {
                format!("{start}, lalu menunggu Anda (notifikasi Telegram).")
            }
            _ => description.to_owned(),
        };
        GateReminder {
            title: title.to_owned(),
            description,
        }
    }
}
