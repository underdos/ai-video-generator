use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// pen.dev `ySovT` · Top Bar: breadcrumb, page title, and an actions slot.
#[component]
pub fn TopBar<C>(
    /// Breadcrumb trail; the last crumb is the current location.
    crumbs: Vec<C>,
    #[prop(into)] title: String,
    /// Actions on the right (pen.dev slot `TkzHx`).
    #[prop(optional)]
    children: Option<Children>,
) -> impl IntoView
where
    C: Into<String> + 'static,
{
    let last = crumbs.len().saturating_sub(1);
    let trail = crumbs
        .into_iter()
        .enumerate()
        .map(|(i, crumb)| {
            let color = if i == last {
                "text-[color:var(--text-secondary)]"
            } else {
                "text-[color:var(--text-muted)]"
            };
            view! {
                {(i > 0)
                    .then(|| {
                        view! {
                            <Icon
                                name=IconName::ChevronRight
                                size=12
                                class="text-[color:var(--text-muted)]"
                            />
                        }
                    })}
                <span class=color>{Into::<String>::into(crumb)}</span>
            }
        })
        .collect_view();
    view! {
        <header
            data-pencil-id="ySovT"
            class="flex h-[72px] shrink-0 items-center justify-between px-[var(--space-6)] bg-[var(--bg)] border-b border-[color:var(--border)]"
        >
            <div class="flex flex-col gap-[2px]">
                <nav
                    aria-label="Breadcrumb"
                    class="flex items-center gap-[6px] text-[length:var(--text-xs)]"
                >
                    {trail}
                </nav>
                <h1 class="text-[length:var(--text-h2)] font-normal text-[color:var(--text-primary)]">
                    {title}
                </h1>
            </div>
            <div data-pencil-id="TkzHx" class="flex items-center gap-[var(--space-3)]">
                {children.map(|children| children())}
            </div>
        </header>
    }
}
