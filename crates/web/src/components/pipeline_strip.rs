use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// `k3tSzb` · Pipeline Strip: the steps up to the Final Video in one row,
/// each a label and its step state (`done`, `waiting`, `running`, `failed`,
/// or pending).
#[component]
pub fn PipelineStrip(steps: Vec<(String, String)>) -> impl IntoView {
    let last = steps.len().saturating_sub(1);
    let items = steps
        .into_iter()
        .enumerate()
        .map(|(index, (label, state))| {
            let (marker, icon, text) = match state.as_str() {
                "done" => (
                    "bg-[var(--success-soft)] border-[color:var(--success)] text-[color:var(--success)]",
                    IconName::Check,
                    "text-[color:var(--text-primary)]",
                ),
                "waiting" => (
                    "bg-[var(--warning-soft)] border-[color:var(--warning)] text-[color:var(--warning)]",
                    IconName::Hand,
                    "font-semibold text-[color:var(--text-primary)]",
                ),
                "running" => (
                    "bg-[var(--accent-soft)] border-[color:var(--accent)] text-[color:var(--accent-hover)]",
                    IconName::Loader,
                    "font-semibold text-[color:var(--text-primary)]",
                ),
                "failed" => (
                    "bg-[var(--danger-soft)] border-[color:var(--danger)] text-[color:var(--danger)]",
                    IconName::X,
                    "text-[color:var(--text-primary)]",
                ),
                _ => (
                    "bg-[var(--surface-2)] border-[color:var(--border-strong)] text-[color:var(--text-muted)]",
                    IconName::CircleDashed,
                    "text-[color:var(--text-muted)]",
                ),
            };
            let link = if state == "done" {
                "h-px min-w-[12px] flex-1 bg-[var(--accent-border)]"
            } else {
                "h-px min-w-[12px] flex-1 bg-[var(--border)]"
            };
            view! {
                <li class="flex shrink-0 items-center gap-[6px]">
                    <span class=format!(
                        "flex size-[22px] items-center justify-center rounded-[var(--radius-pill)] border {marker}",
                    )>
                        <Icon name=icon size=11 />
                    </span>
                    <span class=format!("text-[length:var(--text-xs)] {text}")>{label}</span>
                </li>
                {(index < last).then(|| view! { <li aria-hidden="true" class=link></li> })}
            }
        })
        .collect_view();
    view! {
        <ol
            data-pencil-id="k3tSzb"
            aria-label="Pipeline"
            class="flex w-full items-center gap-[var(--space-2)] px-[16px] py-[12px] rounded-[var(--radius-md)] bg-[var(--surface)] border border-[color:var(--border)]"
        >
            {items}
        </ol>
    }
}
