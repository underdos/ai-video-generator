//! The Niche Editor's *Review Gate* tab (US 16, 20, 41): per Niche, each
//! Review Gate is Manual or Autopilot, plus how long unchosen Ideas stay in
//! the Idea Backlog and the Novelty threshold research applies.

use sqlx::Row;
use sqlx::postgres::PgRow;

use crate::niches::{DEFAULT_NOVELTY_THRESHOLD, MAX_NOVELTY};
use crate::pipeline::Gate;
use crate::{Error, NicheId, NicheProblem, SaveNicheError, Studio};

/// Whether a Review Gate waits for the Operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GateMode {
    /// The gate waits for the Operator.
    #[default]
    Manual,
    /// The gate approves itself: the top-scored Idea, a Story that passes
    /// the Content Rules, the Storyboard as made.
    Autopilot,
}

/// How long unchosen Ideas of a new Niche stay in its Idea Backlog.
pub const DEFAULT_IDEA_BACKLOG_DAYS: u16 = 7;
/// The shortest Idea Backlog expiry.
pub const MIN_IDEA_BACKLOG_DAYS: u16 = 1;
/// The longest Idea Backlog expiry.
pub const MAX_IDEA_BACKLOG_DAYS: u16 = 30;

/// Everything the Operator sets on a Niche in the editor's *Review Gate*
/// tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewGateSettings {
    pub idea: GateMode,
    pub story: GateMode,
    pub storyboard: GateMode,
    /// The gate after Visuals of a coded Niche's Productions; a generated
    /// Niche never reaches it.
    pub coded_scenes: GateMode,
    /// Days an unchosen researched Idea stays in the Idea Backlog.
    pub idea_backlog_days: u16,
    /// Researched Ideas with a lower Novelty score (0–100) are discarded.
    pub novelty_threshold: u8,
}

impl Default for ReviewGateSettings {
    /// Every gate Manual, a 7-day Idea Backlog, Novelty threshold 40.
    fn default() -> Self {
        Self {
            idea: GateMode::Manual,
            story: GateMode::Manual,
            storyboard: GateMode::Manual,
            coded_scenes: GateMode::Manual,
            idea_backlog_days: DEFAULT_IDEA_BACKLOG_DAYS,
            novelty_threshold: DEFAULT_NOVELTY_THRESHOLD,
        }
    }
}

impl ReviewGateSettings {
    /// The mode of `gate`.
    pub fn mode(&self, gate: Gate) -> GateMode {
        match gate {
            Gate::Idea => self.idea,
            Gate::Story => self.story,
            // Autopilot cannot record the Operator's voice.
            Gate::Recording => GateMode::Manual,
            Gate::Storyboard => self.storyboard,
            Gate::CodedScenes => self.coded_scenes,
        }
    }

    fn problems(&self) -> Vec<NicheProblem> {
        let mut problems = Vec::new();
        if !(MIN_IDEA_BACKLOG_DAYS..=MAX_IDEA_BACKLOG_DAYS).contains(&self.idea_backlog_days) {
            problems.push(NicheProblem::IdeaBacklogDaysOutOfRange {
                min_days: MIN_IDEA_BACKLOG_DAYS,
                max_days: MAX_IDEA_BACKLOG_DAYS,
            });
        }
        if self.novelty_threshold > MAX_NOVELTY {
            problems.push(NicheProblem::NoveltyThresholdOutOfRange);
        }
        problems
    }
}

/// The `niches` columns [`review_gates_from_row`] reads.
pub(crate) const REVIEW_GATE_COLUMNS: &str = "idea_gate_autopilot, story_gate_autopilot, \
     storyboard_gate_autopilot, coded_scenes_gate_autopilot, idea_backlog_days, \
     novelty_threshold";

impl Studio {
    /// Replaces the *Review Gate* settings of the Niche `id`. Productions
    /// follow them from their next step on.
    pub async fn edit_review_gates(
        &self,
        id: NicheId,
        settings: ReviewGateSettings,
    ) -> Result<(), SaveNicheError> {
        let problems = settings.problems();
        if !problems.is_empty() {
            return Err(SaveNicheError::Invalid(problems));
        }
        let autopilot = |mode: GateMode| mode == GateMode::Autopilot;
        let updated = sqlx::query(
            "UPDATE niches SET idea_gate_autopilot = $2, story_gate_autopilot = $3, \
             storyboard_gate_autopilot = $4, coded_scenes_gate_autopilot = $5, \
             idea_backlog_days = $6, novelty_threshold = $7, updated_at = $8 WHERE id = $1",
        )
        .bind(id.get())
        .bind(autopilot(settings.idea))
        .bind(autopilot(settings.story))
        .bind(autopilot(settings.storyboard))
        .bind(autopilot(settings.coded_scenes))
        .bind(i16::try_from(settings.idea_backlog_days).unwrap_or(i16::MAX))
        .bind(i16::from(settings.novelty_threshold))
        .bind(self.clock.now())
        .execute(&self.pool)
        .await?
        .rows_affected();
        if updated == 0 {
            return Err(SaveNicheError::NotFound);
        }
        Ok(())
    }
}

pub(crate) fn review_gates_from_row(row: &PgRow) -> Result<ReviewGateSettings, Error> {
    let mode = |column: &str| -> Result<GateMode, sqlx::Error> {
        Ok(if row.try_get::<bool, _>(column)? {
            GateMode::Autopilot
        } else {
            GateMode::Manual
        })
    };
    Ok(ReviewGateSettings {
        idea: mode("idea_gate_autopilot")?,
        story: mode("story_gate_autopilot")?,
        storyboard: mode("storyboard_gate_autopilot")?,
        coded_scenes: mode("coded_scenes_gate_autopilot")?,
        idea_backlog_days: u16::try_from(row.try_get::<i16, _>("idea_backlog_days")?)
            .unwrap_or(DEFAULT_IDEA_BACKLOG_DAYS),
        novelty_threshold: u8::try_from(row.try_get::<i16, _>("novelty_threshold")?)
            .unwrap_or(DEFAULT_NOVELTY_THRESHOLD),
    })
}
