use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// The states of a [`PipelineStep`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipelineStepState {
    Done,
    Active,
    /// Waiting at a Review Gate.
    Gate,
    Pending,
    Failed,
}

/// pen.dev `s9yvTh` · Pipeline Step, state done/active/gate/pending/failed:
/// a round marker and the step's title with a note under it.
#[component]
pub fn PipelineStep(
    state: PipelineStepState,
    #[prop(into)] title: String,
    #[prop(into)] meta: String,
) -> impl IntoView {
    let (marker, icon, icon_color, title_class, meta_class, label) = match state {
        PipelineStepState::Done => (
            "bg-[var(--success-soft)] border-[color:var(--success)]",
            IconName::Check,
            "text-[color:var(--success)]",
            "font-medium text-[color:var(--text-primary)]",
            "text-[color:var(--text-muted)]",
            "selesai",
        ),
        PipelineStepState::Active => (
            "bg-[var(--accent-soft)] border-[color:var(--accent-hover)] shadow-[0_0_14px_var(--accent-glow)]",
            IconName::Loader,
            "text-[color:var(--accent-hover)]",
            "font-medium text-[color:var(--text-primary)]",
            "text-[color:var(--text-muted)]",
            "berjalan",
        ),
        PipelineStepState::Gate => (
            "bg-[var(--warning-soft)] border-[color:var(--warning)]",
            IconName::Hand,
            "text-[color:var(--warning)]",
            "font-medium text-[color:var(--text-primary)]",
            "text-[color:var(--text-muted)]",
            "menunggu review",
        ),
        PipelineStepState::Pending => (
            "bg-[var(--surface-2)] border-[color:var(--text-muted)]",
            IconName::CircleDashed,
            "text-[color:var(--text-muted)]",
            "font-normal text-[color:var(--text-secondary)]",
            "text-[color:var(--text-muted)]",
            "belum dimulai",
        ),
        PipelineStepState::Failed => (
            "bg-[var(--danger-soft)] border-[color:var(--danger)]",
            IconName::X,
            "text-[color:var(--danger)]",
            "font-medium text-[color:var(--text-primary)]",
            "text-[color:var(--danger)]",
            "gagal",
        ),
    };
    view! {
        <li
            data-pencil-id="s9yvTh"
            data-state=label
            class="flex w-full items-center gap-[var(--space-3)] py-[10px]"
        >
            <span class=format!(
                "flex size-[28px] shrink-0 items-center justify-center rounded-full border {marker}",
            )>
                <Icon name=icon size=14 class=icon_color />
                <span class="sr-only">{label}</span>
            </span>
            <span class="flex min-w-0 flex-1 flex-col gap-[1px]">
                <span class=format!(
                    "text-[length:var(--text-body)] {title_class}",
                )>{title}</span>
                <span class=format!(
                    "truncate text-[length:var(--text-xs)] {meta_class}",
                )>{meta}</span>
            </span>
        </li>
    }
}
