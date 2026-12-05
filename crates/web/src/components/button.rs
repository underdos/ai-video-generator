use leptos::prelude::*;

use super::icon::{Icon, IconName};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonKind {
    #[default]
    Primary,
    Secondary,
    Ghost,
    Danger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonSize {
    #[default]
    Md,
    Sm,
}

/// pen.dev `JmGBh` · Button, kind primary/secondary/ghost/danger, size md/sm.
#[component]
pub fn Button(
    #[prop(optional)] kind: ButtonKind,
    #[prop(optional)] size: ButtonSize,
    /// The HTML `type`: `button` (default) or `submit`.
    #[prop(default = "button")]
    button_type: &'static str,
    /// Leading icon.
    #[prop(optional)]
    icon: Option<IconName>,
    #[prop(optional, into)] disabled: Signal<bool>,
    /// Extra layout classes, e.g. `w-full`.
    #[prop(optional)]
    class: &'static str,
    children: Children,
) -> impl IntoView {
    let kind_class = match kind {
        ButtonKind::Primary => {
            "bg-gradient-primary shadow-[0_6px_24px_var(--accent-glow)] text-[color:var(--on-accent)]"
        }
        ButtonKind::Secondary => {
            "bg-[var(--surface-2)] border border-[color:var(--border-strong)] text-[color:var(--text-primary)]"
        }
        ButtonKind::Ghost => "text-[color:var(--text-secondary)]",
        ButtonKind::Danger => {
            "bg-[var(--danger-soft)] border border-[color:color-mix(in_srgb,var(--danger)_33%,transparent)] text-[color:var(--danger)]"
        }
    };
    let (size_class, icon_size) = match size {
        ButtonSize::Md => ("px-[20px] py-[10px] text-[length:var(--text-body)]", 16),
        ButtonSize::Sm => ("px-[14px] py-[6px] text-[length:var(--text-sm)]", 14),
    };
    view! {
        <button
            data-pencil-id="JmGBh"
            type=button_type
            disabled=disabled
            class=format!(
                "inline-flex items-center justify-center gap-[var(--space-2)] rounded-[var(--radius-pill)] font-medium cursor-pointer disabled:cursor-not-allowed disabled:opacity-50 {kind_class} {size_class} {class}",
            )
        >
            {icon.map(|name| view! { <Icon name size=icon_size /> })}
            {children()}
        </button>
    }
}
