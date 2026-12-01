use leptos::prelude::*;
use leptos_router::components::A;

/// One tab of [`Tabs`]: its label and where it leads. A tab without a page
/// yet (`href: None`) is shown but cannot be chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tab {
    pub label: &'static str,
    pub href: Option<&'static str>,
}

/// pen.dev `CSf2S` · Tabs, built from `t3bJs` · Tab (state active/default).
#[component]
pub fn Tabs(
    tabs: Vec<Tab>,
    /// Index of the active tab.
    active: usize,
    #[prop(into)] label: String,
) -> impl IntoView {
    let items = tabs
        .into_iter()
        .enumerate()
        .map(|(i, tab)| {
            if i == active {
                view! {
                    <span
                        data-pencil-id="t3bJs"
                        aria-current="page"
                        class="px-[2px] py-[10px] -mb-px border-b-2 border-[color:var(--accent)] text-[length:var(--text-body)] font-medium text-[color:var(--text-primary)]"
                    >
                        {tab.label}
                    </span>
                }
                .into_any()
            } else if let Some(href) = tab.href {
                view! {
                    <A href=href attr:data-pencil-id="t3bJs" attr:class="px-[2px] py-[10px] -mb-px border-b-2 border-transparent text-[length:var(--text-body)] text-[color:var(--text-muted)] hover:text-[color:var(--text-secondary)]">
                        {tab.label}
                    </A>
                }
                .into_any()
            } else {
                view! {
                    <span
                        data-pencil-id="t3bJs"
                        aria-disabled="true"
                        class="px-[2px] py-[10px] -mb-px border-b-2 border-transparent text-[length:var(--text-body)] text-[color:var(--text-muted)] cursor-not-allowed"
                    >
                        {tab.label}
                    </span>
                }
                .into_any()
            }
        })
        .collect_view();
    view! {
        <nav
            data-pencil-id="CSf2S"
            aria-label=label
            class="flex w-[520px] max-w-full gap-[var(--space-5)] border-b border-[color:var(--border)]"
        >
            {items}
        </nav>
    }
}
