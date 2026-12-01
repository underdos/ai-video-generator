use leptos::prelude::*;

/// pen.dev `t3bJs` · Tab, states active/default. Put Tabs in a
/// [`Tabs`] row (pen.dev `CSf2S`).
///
/// An inactive Tab without `href` is shown but not usable yet
/// (`aria-disabled`), for editor tabs whose ticket has not landed.
#[component]
pub fn Tab(
    label: &'static str,
    #[prop(optional)] active: bool,
    /// Where an inactive Tab leads.
    #[prop(optional)]
    href: Option<String>,
) -> impl IntoView {
    const BASE: &str = "-mb-px px-[2px] py-[10px] border-b-2 text-[length:var(--text-body)]";
    if active {
        return view! {
            <span
                data-pencil-id="t3bJs"
                role="tab"
                aria-selected="true"
                class=format!(
                    "{BASE} border-[color:var(--accent)] font-medium text-[color:var(--text-primary)]",
                )
            >
                {label}
            </span>
        }
        .into_any();
    }
    match href {
        Some(href) => view! {
            <a
                data-pencil-id="t3bJs"
                role="tab"
                aria-selected="false"
                href=href
                class=format!(
                    "{BASE} border-transparent text-[color:var(--text-muted)] hover:text-[color:var(--text-secondary)]",
                )
            >
                {label}
            </a>
        }
        .into_any(),
        None => view! {
            <span
                data-pencil-id="t3bJs"
                role="tab"
                aria-selected="false"
                aria-disabled="true"
                title="Segera hadir"
                class=format!(
                    "{BASE} border-transparent text-[color:var(--text-muted)] cursor-not-allowed",
                )
            >
                {label}
            </span>
        }
        .into_any(),
    }
}

/// pen.dev `CSf2S` · Tabs: a row of [`Tab`]s over a bottom border.
#[component]
pub fn Tabs(
    /// Accessible name of the tab list.
    label: &'static str,
    children: Children,
) -> impl IntoView {
    view! {
        <div
            data-pencil-id="CSf2S"
            role="tablist"
            aria-label=label
            class="flex w-full gap-[var(--space-5)] border-b border-[color:var(--border)]"
        >
            {children()}
        </div>
    }
}
