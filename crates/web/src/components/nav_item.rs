use leptos::prelude::*;
use leptos_router::components::A;

use super::icon::{Icon, IconName};

/// pen.dev `JRJl9` · Nav Item, states active/default.
///
/// The router marks the link for the current page with
/// `aria-current="page"`, which selects the active styles.
#[component]
pub fn NavItem(
    href: &'static str,
    label: &'static str,
    icon: IconName,
    /// Optional count badge.
    #[prop(optional, into)]
    count: Option<Signal<u32>>,
) -> impl IntoView {
    view! {
        <A href=href exact=true attr:data-pencil-id="JRJl9" attr:class=CLASS>
            <Icon
                name=icon
                class="text-[color:var(--text-muted)] group-aria-[current=page]:text-[color:var(--accent-hover)]"
            />
            <span class="flex-1">{label}</span>
            {count
                .map(|count| {
                    view! {
                        <span class="rounded-[var(--radius-pill)] px-[7px] py-px text-[length:var(--text-2xs)] font-semibold bg-[var(--surface-3)] text-[color:var(--text-secondary)] group-aria-[current=page]:bg-[var(--accent)] group-aria-[current=page]:text-[color:var(--on-accent)]">
                            {count}
                        </span>
                    }
                })}
        </A>
    }
}

const CLASS: &str = "group flex w-full items-center gap-[10px] px-[11px] py-[8px] \
    rounded-[var(--radius-sm)] border border-transparent \
    text-[length:var(--text-body)] text-[color:var(--text-secondary)] \
    hover:text-[color:var(--text-primary)] \
    aria-[current=page]:bg-gradient-nav-active \
    aria-[current=page]:border-[color:var(--accent-border)] \
    aria-[current=page]:text-[color:var(--text-primary)] \
    aria-[current=page]:font-medium";
