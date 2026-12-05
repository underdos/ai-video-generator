use leptos::prelude::*;
use leptos_router::components::A;

use super::badge::{Badge, BadgeTone};
use super::icon::{Icon, IconName};
use super::progress::{Progress, ProgressFill};

/// pen.dev `BWq1Y` · Production Row: one Production in the dashboard list,
/// linking to its detail page. A Dry Run is outlined in the info colour.
#[component]
pub fn ProductionRow(
    href: String,
    #[prop(into)] title: String,
    #[prop(into)] niche: String,
    /// `9:16 · 60 dtk`
    #[prop(into)]
    format: String,
    /// When it last changed, e.g. `4 mnt lalu`.
    #[prop(into)]
    updated: String,
    /// The first Scene's still, once made.
    thumbnail: Option<String>,
    /// A 9:16 Production has a tall thumbnail; 16:9 a wide one.
    portrait: bool,
    #[prop(into)] progress_label: String,
    #[prop(into)] progress_value: String,
    progress_percent: u32,
    progress_fill: ProgressFill,
    badge_tone: BadgeTone,
    #[prop(into)] badge_label: String,
    /// `$0.84`
    #[prop(into)]
    cost: String,
    dry_run: bool,
) -> impl IntoView {
    let row_class = if dry_run {
        "flex w-full items-center gap-[var(--space-4)] px-[var(--space-4)] py-[14px] rounded-[var(--radius-md)] bg-[var(--surface)] border border-[color:var(--info)] hover:bg-[var(--surface-2)]"
    } else {
        "flex w-full items-center gap-[var(--space-4)] px-[var(--space-4)] py-[14px] rounded-[var(--radius-md)] bg-[var(--surface)] border border-[color:var(--border)] hover:bg-[var(--surface-2)]"
    };
    let thumb_class = if portrait {
        "flex h-[64px] w-[40px] shrink-0 overflow-hidden rounded-[var(--radius-xs)] border border-[color:var(--border-strong)] bg-gradient-image-placeholder"
    } else {
        "flex h-[36px] w-[64px] shrink-0 overflow-hidden rounded-[var(--radius-xs)] border border-[color:var(--border-strong)] bg-gradient-image-placeholder"
    };
    let dot = view! { <span class="size-[3px] shrink-0 rounded-full bg-[var(--text-muted)]" aria-hidden="true"></span> };
    let dot2 = view! { <span class="size-[3px] shrink-0 rounded-full bg-[var(--text-muted)]" aria-hidden="true"></span> };
    view! {
        <A href=href attr:data-pencil-id="BWq1Y" attr:class=row_class>
            <span data-pencil-id="WSTWG" class=thumb_class>
                {thumbnail
                    .map(|src| {
                        view! { <img src=src alt="" loading="lazy" class="size-full object-cover" /> }
                    })}
            </span>
            <span class="flex min-w-0 flex-1 flex-col gap-[var(--space-1)]">
                <span class="truncate text-[15px] font-medium text-[color:var(--text-primary)]">
                    {title}
                </span>
                <span class="flex items-center gap-[var(--space-2)] text-[length:var(--text-xs)]">
                    <span class="text-[color:var(--text-secondary)]">{niche}</span>
                    {dot}
                    <span class="font-[family-name:var(--font-mono)] text-[color:var(--text-muted)]">
                        {format}
                    </span>
                    {dot2}
                    <span class="text-[color:var(--text-muted)]">{updated}</span>
                </span>
            </span>
            <span class="flex w-[220px] shrink-0">
                <Progress
                    label=progress_label
                    value=progress_value
                    percent=progress_percent
                    fill=progress_fill
                />
            </span>
            <Badge tone=badge_tone label=badge_label />
            <span class="w-[56px] shrink-0 text-right font-[family-name:var(--font-mono)] text-[length:var(--text-sm)] text-[color:var(--text-secondary)]">
                {cost}
            </span>
            <Icon name=IconName::ChevronRight size=16 class="shrink-0 text-[color:var(--text-muted)]" />
        </A>
    }
}
