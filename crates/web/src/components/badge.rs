use leptos::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BadgeTone {
    #[default]
    Neutral,
    Accent,
    Success,
    Warning,
    Danger,
    Info,
}

/// pen.dev `dNAFQ` · Badge, tone neutral/accent/success/warning/danger/info:
/// a pill with a dot and a label.
#[component]
pub fn Badge(#[prop(optional)] tone: BadgeTone, #[prop(into)] label: String) -> impl IntoView {
    let (pill, dot, text) = match tone {
        BadgeTone::Neutral => (
            "bg-[var(--surface-3)]",
            "bg-[var(--text-secondary)]",
            "text-[color:var(--text-secondary)]",
        ),
        BadgeTone::Accent => (
            "bg-[var(--accent-soft)]",
            "bg-[var(--accent-hover)]",
            "text-[color:var(--accent-hover)]",
        ),
        BadgeTone::Success => (
            "bg-[var(--success-soft)]",
            "bg-[var(--success)]",
            "text-[color:var(--success)]",
        ),
        BadgeTone::Warning => (
            "bg-[var(--warning-soft)]",
            "bg-[var(--warning)]",
            "text-[color:var(--warning)]",
        ),
        BadgeTone::Danger => (
            "bg-[var(--danger-soft)]",
            "bg-[var(--danger)]",
            "text-[color:var(--danger)]",
        ),
        BadgeTone::Info => (
            "bg-[var(--info-soft)]",
            "bg-[var(--info)]",
            "text-[color:var(--info)]",
        ),
    };
    view! {
        <span
            data-pencil-id="dNAFQ"
            class=format!(
                "inline-flex shrink-0 items-center gap-[6px] rounded-[var(--radius-pill)] px-[10px] py-[4px] {pill}",
            )
        >
            <span class=format!("size-[6px] rounded-full {dot}") aria-hidden="true"></span>
            <span class=format!(
                "whitespace-nowrap text-[length:var(--text-xs)] font-medium {text}",
            )>{label}</span>
        </span>
    }
}
