use leptos::prelude::*;

/// How a [`Progress`] bar is filled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProgressFill {
    /// Work under way: the glowing red gradient, as far as `percent`.
    #[default]
    Live,
    /// Waiting for the Operator: full, in the warning tint.
    Warning,
    /// Finished: full, in the success colour.
    Success,
    /// Failed: full, in the danger tint.
    Danger,
    /// Not started yet: an empty track.
    Empty,
}

/// pen.dev `E3wqS9` · Progress: a label and a value over a thin track.
#[component]
pub fn Progress(
    #[prop(into)] label: String,
    /// Shown on the right, e.g. `48%` or `—`.
    #[prop(into)]
    value: String,
    /// 0–100; only a [`ProgressFill::Live`] bar uses it.
    percent: u32,
    #[prop(optional)] fill: ProgressFill,
    /// Accessible name of the bar.
    #[prop(default = "Kemajuan Produksi")]
    name: &'static str,
) -> impl IntoView {
    let percent = percent.min(100);
    let (fill_class, width) = match fill {
        ProgressFill::Live => (
            "h-full rounded-[var(--radius-pill)] bg-gradient-progress shadow-[0_0_8px_var(--accent-glow)]",
            percent,
        ),
        ProgressFill::Warning => (
            "h-full rounded-[var(--radius-pill)] bg-[var(--warning-soft)]",
            100,
        ),
        ProgressFill::Success => (
            "h-full rounded-[var(--radius-pill)] bg-[var(--success)]",
            100,
        ),
        ProgressFill::Danger => (
            "h-full rounded-[var(--radius-pill)] bg-[var(--danger-soft)]",
            100,
        ),
        ProgressFill::Empty => ("h-full rounded-[var(--radius-pill)]", 0),
    };
    view! {
        <div data-pencil-id="E3wqS9" class="flex w-full flex-col gap-[6px]">
            <div class="flex w-full justify-between gap-[var(--space-2)] text-[length:var(--text-xs)] text-[color:var(--text-secondary)]">
                <span class="min-w-0 truncate">{label}</span>
                <span class="font-[family-name:var(--font-mono)]">{value}</span>
            </div>
            <div
                role="progressbar"
                aria-label=name
                aria-valuemin="0"
                aria-valuemax="100"
                aria-valuenow=percent
                class="h-[4px] w-full rounded-[var(--radius-pill)] bg-[var(--surface-3)]"
            >
                <div class=fill_class style=format!("width: {width}%")></div>
            </div>
        </div>
    }
}
