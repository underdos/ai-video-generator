use leptos::prelude::*;

/// pen.dev `NkwNL` · Skeleton Block: a card of placeholder bars shown while
/// its content is being made.
#[component]
pub fn SkeletonBlock() -> impl IntoView {
    view! {
        <div
            data-pencil-id="NkwNL"
            aria-hidden="true"
            class="flex w-full animate-pulse flex-col gap-[10px] p-[var(--space-4)] rounded-[var(--radius-md)] bg-[var(--surface)] border border-[color:var(--border)]"
        >
            <div class="h-[14px] w-[120px] rounded-[var(--radius-pill)] bg-gradient-skeleton"></div>
            <div class="h-[10px] w-[300px] max-w-full rounded-[var(--radius-pill)] bg-gradient-skeleton"></div>
            <div class="h-[10px] w-[260px] max-w-full rounded-[var(--radius-pill)] bg-gradient-skeleton"></div>
            <div class="h-[10px] w-[200px] max-w-full rounded-[var(--radius-pill)] bg-gradient-skeleton"></div>
        </div>
    }
}
