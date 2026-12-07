//! Spending from the browser: the server functions behind the spending page
//! (S4-04), the sidebar's Spending Meter, and the Monthly Spending Limit
//! form, and the plain data they exchange. Studio decides; this module only
//! translates.

#[cfg(feature = "ssr")]
use crate::server::{internal, studio};

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// The spending page.
pub const SPENDING_PATH: &str = "/pengeluaran";

/// How full a spending bar is, by the share of the limit spent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MeterState {
    /// Under the warning mark.
    Normal,
    /// At or past the warning mark (80%).
    Warning,
    /// The Monthly Spending Limit is reached; production is halted.
    Reached,
}

/// The sidebar's Spending Meter (`L0Y1dt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpendingMeterView {
    /// `$42 / $150`
    pub label: String,
    /// Share of the limit spent, 0–100.
    pub percent: u32,
    pub state: MeterState,
}

/// One bar of a breakdown card: a label, an amount, and a bar relative to
/// the card's largest amount.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpendingBarView {
    pub label: String,
    /// `$18.60 · 8 video`
    pub value: String,
    /// 0–100.
    pub percent: u32,
}

/// One row of the Productions table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductionSpendingView {
    pub id: i64,
    pub idea: String,
    pub niche_name: String,
    /// `$5.00`
    pub video_budget: String,
    /// `$4.31`
    pub spent: String,
    /// `2 Scene`, or `—` when nothing was Downgraded.
    pub downgraded: String,
}

/// The spending page (S4-04).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpendingView {
    /// `November 2026`
    pub month: String,
    /// `$42.10`
    pub spent: String,
    /// `$150`
    pub limit: String,
    /// `150.00`, as the limit field shows it.
    pub limit_amount: String,
    /// Share of the limit spent, 0–100.
    pub percent: u32,
    /// Where the warning mark sits, 0–100.
    pub warning_percent: u32,
    pub state: MeterState,
    /// `Proyeksi akhir bulan: $54 · Peringatan di 80% ($120)`
    pub note: String,
    pub per_niche: Vec<SpendingBarView>,
    pub per_provider: Vec<SpendingBarView>,
    pub productions: Vec<ProductionSpendingView>,
}

/// The dashboard's banner while the Monthly Spending Limit is reached
/// (S4-05 `M2ig8`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LimitReachedView {
    /// `2 Produksi berjalan dijeda di langkah terakhir yang selesai ...`
    pub description: String,
}

/// How saving the Monthly Spending Limit went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SaveLimitOutcome {
    Saved,
    /// Not a dollar amount more than zero.
    Invalid,
}

/// Indonesian month names, January first.
const MONTHS: [&str; 12] = [
    "Januari",
    "Februari",
    "Maret",
    "April",
    "Mei",
    "Juni",
    "Juli",
    "Agustus",
    "September",
    "Oktober",
    "November",
    "Desember",
];

/// `November` for month 11.
pub fn month_name(month: u8) -> &'static str {
    MONTHS
        .get(usize::from(month.saturating_sub(1)))
        .copied()
        .unwrap_or("")
}

/// Sidebar meter: `POST /api/spending/meter`.
#[server(endpoint = "spending/meter")]
pub async fn load_spending_meter() -> Result<SpendingMeterView, ServerFnError> {
    let month = studio()?.monthly_spending().await.map_err(internal)?;
    Ok(convert::meter(&month))
}

/// Spending page: `POST /api/spending/load`.
#[server(endpoint = "spending/load")]
pub async fn load_spending() -> Result<SpendingView, ServerFnError> {
    let report = studio()?.spending_report().await.map_err(internal)?;
    Ok(convert::page(&report))
}

/// *Simpan batas*: `POST /api/spending/limit`. `limit` is a dollar amount
/// such as `150` or `150.00`.
#[server(endpoint = "spending/limit")]
pub async fn save_spending_limit(limit: String) -> Result<SaveLimitOutcome, ServerFnError> {
    use studio::{SetSpendingLimitError, Usd};

    let Ok(limit) = limit.trim().trim_start_matches('$').parse::<Usd>() else {
        return Ok(SaveLimitOutcome::Invalid);
    };
    match studio()?.set_monthly_spending_limit(limit).await {
        Ok(()) => Ok(SaveLimitOutcome::Saved),
        Err(SetSpendingLimitError::NotPositive) => Ok(SaveLimitOutcome::Invalid),
        Err(SetSpendingLimitError::Studio(error)) => Err(internal(error)),
    }
}

/// Between Studio's spending types and the browser's.
#[cfg(feature = "ssr")]
pub(crate) mod convert {
    use studio::{Cost, MonthlySpending, Provider, SPENDING_WARNING_PERCENT, SpendingReport, Usd};

    use super::{
        LimitReachedView, MeterState, ProductionSpendingView, SpendingBarView, SpendingMeterView,
        SpendingView, month_name,
    };

    /// `$150`, or `$150.50` when there are cents.
    fn whole_dollars(usd: Usd) -> String {
        if usd.cents() % 100 == 0 {
            format!("${}", usd.cents() / 100)
        } else {
            usd.to_string()
        }
    }

    /// `$42`, rounded down to whole dollars.
    fn short(cost: Cost) -> String {
        format!("${}", cost.cents_rounded() / 100)
    }

    fn state(month: &MonthlySpending) -> MeterState {
        if month.reached {
            MeterState::Reached
        } else if month.percent() >= SPENDING_WARNING_PERCENT {
            MeterState::Warning
        } else {
            MeterState::Normal
        }
    }

    pub fn meter(month: &MonthlySpending) -> SpendingMeterView {
        SpendingMeterView {
            label: format!("{} / {}", short(month.spent), whole_dollars(month.limit)),
            percent: month.percent().min(100),
            state: state(month),
        }
    }

    fn share(part: Cost, whole: Cost) -> u32 {
        if whole.micros() <= 0 {
            return 0;
        }
        u32::try_from(part.micros().saturating_mul(100) / whole.micros())
            .unwrap_or(0)
            .min(100)
    }

    fn provider_label(provider: Provider) -> String {
        let what = match provider {
            Provider::Anthropic => "riset, Story, QC",
            Provider::Fal => "gambar & video",
            Provider::Google => "gambar & Motion Clip",
            Provider::Runware => "gambar & Motion Clip",
            Provider::ElevenLabs => "suara & musik",
            Provider::AzureSpeech => "suara (gratis F0)",
            Provider::YouTube => return "YouTube Data API".into(),
            Provider::Telegram => return provider.name().into(),
            Provider::ClaudeSubscription => {
                return "Claude langganan · $0, estimasi di Pengaturan".into();
            }
            Provider::CustomLlm => return "LLM Custom · $0, server Anda".into(),
        };
        format!("{} · {what}", provider.name())
    }

    pub fn page(report: &SpendingReport) -> SpendingView {
        let month = &report.month;
        let top_niche = report
            .per_niche
            .first()
            .map_or(Cost::ZERO, |niche| niche.spent);
        let top_provider = report
            .per_provider
            .iter()
            .map(|(_, cost)| *cost)
            .max()
            .unwrap_or(Cost::ZERO);
        SpendingView {
            month: format!(
                "{} {}",
                month_name(u8::from(month.month.month())),
                month.month.year()
            ),
            spent: month.spent.to_string(),
            limit: whole_dollars(month.limit),
            limit_amount: month.limit.amount(),
            percent: month.percent().min(100),
            warning_percent: SPENDING_WARNING_PERCENT,
            state: state(month),
            note: format!(
                "Proyeksi akhir bulan: {} · Peringatan di {SPENDING_WARNING_PERCENT}% ({})",
                short(month.projected),
                whole_dollars(month.warning_at())
            ),
            per_niche: report
                .per_niche
                .iter()
                .map(|niche| SpendingBarView {
                    label: niche.name.clone(),
                    value: format!("{} · {} video", niche.spent, niche.productions),
                    percent: share(niche.spent, top_niche),
                })
                .collect(),
            per_provider: report
                .per_provider
                .iter()
                .map(|(provider, cost)| SpendingBarView {
                    label: provider_label(*provider),
                    value: cost.to_string(),
                    percent: share(*cost, top_provider),
                })
                .collect(),
            productions: report
                .top_productions
                .iter()
                .map(|production| ProductionSpendingView {
                    id: production.id.get(),
                    idea: if production.idea.is_empty() {
                        "Idea dari riset tren".to_owned()
                    } else {
                        production.idea.clone()
                    },
                    niche_name: production.niche_name.clone(),
                    video_budget: production.video_budget.to_string(),
                    spent: production.spent.to_string(),
                    downgraded: match production.downgraded {
                        0 => "—".to_owned(),
                        scenes => format!("{scenes} Scene"),
                    },
                })
                .collect(),
        }
    }

    /// The dashboard banner, while the limit is reached; `paused` is how
    /// many Productions it holds.
    pub fn limit_reached(month: &MonthlySpending, paused: usize) -> Option<LimitReachedView> {
        month.reached.then(|| {
            let next = month.next_month;
            LimitReachedView {
                description: format!(
                    "{paused} Produksi berjalan dijeda di langkah terakhir yang selesai (tidak ada \
                     pekerjaan hilang). Jadwal dilewati sampai {} {} atau batas dinaikkan.",
                    next.day(),
                    month_name(u8::from(next.month()))
                ),
            }
        })
    }
}
