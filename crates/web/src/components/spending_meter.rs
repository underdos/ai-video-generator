use leptos::prelude::*;

use crate::spending::{MeterState, SPENDING_PATH};

/// pen.dev `L0Y1dt` · Spending Meter (in the Sidebar): this month's spending
/// against the Monthly Spending Limit. Red once the limit is reached
/// (S4-05), amber past the warning mark.
#[component]
pub fn SpendingMeter(
    /// `$42 / $150`
    #[prop(into)]
    label: String,
    /// 0–100.
    percent: u32,
    state: MeterState,
) -> impl IntoView {
    let (value_class, fill_class) = match state {
        MeterState::Normal => (
            "font-[family-name:var(--font-mono)] text-[length:var(--text-xs)] text-[color:var(--text-secondary)]",
            "h-full rounded-[var(--radius-pill)] bg-[var(--accent)] shadow-[0_0_8px_var(--accent-glow)]",
        ),
        MeterState::Warning => (
            "font-[family-name:var(--font-mono)] text-[length:var(--text-xs)] text-[color:var(--warning)]",
            "h-full rounded-[var(--radius-pill)] bg-[var(--warning)]",
        ),
        MeterState::Reached => (
            "font-[family-name:var(--font-mono)] text-[length:var(--text-xs)] text-[color:var(--danger)]",
            "h-full rounded-[var(--radius-pill)] bg-[var(--danger)]",
        ),
    };
    let percent = percent.min(100);
    view! {
        <a
            href=SPENDING_PATH
            data-pencil-id="L0Y1dt"
            aria-label="Pengeluaran bulan ini"
            class="flex w-full flex-col gap-[10px] p-[14px] rounded-[var(--radius-md)] bg-[var(--surface)] border border-[color:var(--border)]"
        >
            <div data-pencil-id="KEzhb" class="flex w-full items-center justify-between">
                <span class="text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                    "Bulan ini"
                </span>
                <span class=value_class>{label}</span>
            </div>
            <div
                data-pencil-id="H4zYa"
                role="progressbar"
                aria-label="Monthly Spending Limit terpakai"
                aria-valuemin="0"
                aria-valuemax="100"
                aria-valuenow=percent
                class="h-[6px] w-full rounded-[var(--radius-pill)] bg-[var(--surface-3)]"
            >
                <div class=fill_class style=format!("width: {percent}%")></div>
            </div>
        </a>
    }
}
