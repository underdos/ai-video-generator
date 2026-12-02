use leptos::prelude::*;

use super::icon::{Icon, IconName};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertTone {
    Info,
    Warning,
    Danger,
    Success,
    Accent,
}

/// pen.dev `aYmgU` · Alert, tone info/warning/danger/success/accent.
#[component]
pub fn Alert(
    tone: AlertTone,
    #[prop(into)] title: String,
    #[prop(into)] description: String,
    /// Replaces the tone's default icon (e.g. a key on the master key note).
    #[prop(optional)]
    icon: Option<IconName>,
    /// An action on the right (pen.dev `Action`), e.g. a *Batalkan* button.
    /// It takes the tone's colour.
    #[prop(optional)]
    children: Option<Children>,
) -> impl IntoView {
    let custom_icon = icon;
    let (tone_class, icon, icon_class) = match tone {
        AlertTone::Info => (
            "bg-[var(--info-soft)] border-[color:var(--info)]",
            IconName::Info,
            "text-[color:var(--info)]",
        ),
        AlertTone::Warning => (
            "bg-[var(--warning-soft)] border-[color:var(--warning)]",
            IconName::Pause,
            "text-[color:var(--warning)]",
        ),
        AlertTone::Danger => (
            "bg-[var(--danger-soft)] border-[color:var(--danger)]",
            IconName::OctagonAlert,
            "text-[color:var(--danger)]",
        ),
        AlertTone::Success => (
            "bg-[var(--success-soft)] border-[color:var(--success)]",
            IconName::CircleCheck,
            "text-[color:var(--success)]",
        ),
        AlertTone::Accent => (
            "bg-[var(--accent-soft)] border-[color:var(--accent-hover)]",
            IconName::Sparkles,
            "text-[color:var(--accent-hover)]",
        ),
    };
    view! {
        <div
            data-pencil-id="aYmgU"
            role="alert"
            class=format!(
                "flex w-full gap-[var(--space-3)] px-[var(--space-4)] py-[var(--space-3)] rounded-[var(--radius-sm)] border-l-2 {tone_class}",
            )
        >
            <Icon name=custom_icon.unwrap_or(icon) size=18 class=icon_class />
            <div class="flex min-w-0 flex-1 flex-col gap-[2px]">
                <p class="text-[length:var(--text-body)] font-medium text-[color:var(--text-primary)]">
                    {title}
                </p>
                <p class="text-[length:var(--text-sm)] leading-[1.45] text-[color:var(--text-secondary)]">
                    {description}
                </p>
            </div>
            {children
                .map(|action| {
                    view! {
                        <div class=format!(
                            "flex items-center gap-[var(--space-2)] text-[length:var(--text-sm)] font-medium {icon_class}",
                        )>{action()}</div>
                    }
                })}
        </div>
    }
}
