use leptos::prelude::*;

use super::icon::{Icon, IconName};

const STEPS: [&str; 3] = ["Password", "API Keys", "Selesai"];

/// pen.dev `VOsf5` · Wizard Steps of the first-run setup wizard.
///
/// Steps before `current` are done (check), `current` is active, the rest
/// are pending. The active Password step shows a lock, as in S1-02.
#[component]
pub fn WizardSteps(
    /// The active step, 1-based.
    current: usize,
) -> impl IntoView {
    let steps = STEPS
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let number = i + 1;
            let marker = if number < current {
                view! {
                    <span class="flex size-[24px] items-center justify-center rounded-[var(--radius-pill)] bg-[var(--success-soft)] border border-[color:var(--success)] text-[color:var(--success)]">
                        <Icon name=IconName::Check size=12 />
                    </span>
                }
                .into_any()
            } else if number == current {
                let content = if number == 1 {
                    view! { <Icon name=IconName::Lock size=12 /> }.into_any()
                } else {
                    view! { <span>{number}</span> }.into_any()
                };
                view! {
                    <span class="flex size-[24px] items-center justify-center rounded-[var(--radius-pill)] bg-[var(--accent)] border border-[color:var(--accent-hover)] text-[length:var(--text-2xs)] font-semibold text-[color:var(--on-accent)]">
                        {content}
                    </span>
                }
                .into_any()
            } else {
                view! {
                    <span class="flex size-[24px] items-center justify-center rounded-[var(--radius-pill)] bg-[var(--surface-2)] border border-[color:var(--border-strong)] text-[length:var(--text-2xs)] font-semibold text-[color:var(--text-muted)]">
                        {number}
                    </span>
                }
                .into_any()
            };
            let label_class = if number <= current {
                "text-[length:var(--text-sm)] text-[color:var(--text-primary)]"
            } else {
                "text-[length:var(--text-sm)] text-[color:var(--text-muted)]"
            };
            let step = if number == current { Some("step") } else { None };
            view! {
                {(i > 0)
                    .then(|| {
                        view! {
                            <li
                                class="h-px w-[40px] bg-[var(--border-strong)]"
                                aria-hidden="true"
                            ></li>
                        }
                    })}
                <li class="flex items-center gap-[var(--space-2)]" aria-current=step>
                    {marker}
                    <span class=label_class>{*label}</span>
                </li>
            }
        })
        .collect_view();
    view! {
        <ol data-pencil-id="VOsf5" aria-label="Langkah setup" class="flex items-center gap-[var(--space-3)]">
            {steps}
        </ol>
    }
}
