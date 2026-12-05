use leptos::prelude::*;

use super::eyebrow_tag::EyebrowTag;
use super::icon::{Icon, IconName};
use crate::idea_gate::{EvidenceView, IdeaView};

/// pen.dev `nXCJM` · Idea Card: a researched Idea with its source tag, total
/// score, the three scores (trend, Niche fit, Novelty), and its Trend
/// Evidence. `highlighted` marks the top-scored Idea; `children` is the
/// actions row (or the rewording form).
#[component]
pub fn IdeaCard(
    idea: IdeaView,
    #[prop(optional)] highlighted: bool,
    children: Children,
) -> impl IntoView {
    let frame = if highlighted {
        "bg-[var(--surface)] bg-gradient-card-glow border-[color:var(--accent)] shadow-[0_0_24px_var(--accent-glow)]"
    } else {
        "bg-[var(--surface)] border-[color:var(--border)]"
    };
    let evidence_count = idea.evidence.len();
    let evidence = idea
        .evidence
        .into_iter()
        .map(|item| view! { <EvidenceRow item /> })
        .collect_view();
    let edited = idea.edited.then(|| {
        view! {
            <span class="text-[length:var(--text-2xs)] text-[color:var(--text-muted)]">
                "Diedit"
            </span>
        }
    });
    view! {
        <article
            data-pencil-id="nXCJM"
            class=format!(
                "flex min-w-0 flex-1 flex-col gap-[14px] p-[20px] rounded-[var(--radius-lg)] border {frame}",
            )
        >
            <div data-pencil-id="N5RHPa" class="flex w-full items-center justify-between gap-[var(--space-3)]">
                <EyebrowTag icon=IconName::TrendingUp label=idea.source_label />
                <div data-pencil-id="T3ix7" class="flex items-end gap-[4px]" aria-label="Skor total">
                    <span class="font-[family-name:var(--font-mono)] text-[24px] font-light leading-none text-[color:var(--text-primary)]">
                        {idea.score}
                    </span>
                    <span class="font-[family-name:var(--font-mono)] text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                        "/100"
                    </span>
                </div>
            </div>
            <div class="flex flex-col gap-[6px]">
                <h3
                    data-pencil-id="REARb"
                    class="text-[length:var(--text-h3)] font-medium leading-[1.35] text-[color:var(--text-primary)]"
                >
                    {idea.title}
                </h3>
                <p
                    data-pencil-id="ByuhQ"
                    class="text-[length:var(--text-sm)] leading-[1.5] text-[color:var(--text-secondary)] empty:hidden"
                >
                    {idea.angle}
                </p>
                {edited}
            </div>
            <div data-pencil-id="nqJ5b" class="flex w-full gap-[var(--space-3)]">
                <ScoreBar label="Tren" value=idea.trend />
                <ScoreBar label="Cocok Niche" value=idea.niche_fit />
                <ScoreBar label="Novelty" value=idea.novelty />
            </div>
            <section
                data-pencil-id="mBFBs"
                class="flex w-full flex-col gap-[var(--space-2)] p-[var(--space-3)] rounded-[var(--radius-sm)] bg-[var(--bg-raised)] border border-[color:var(--border)]"
            >
                <h4 class="text-[length:var(--text-2xs)] font-medium uppercase text-[color:var(--text-muted)]">
                    {format!("Trend Evidence · {evidence_count} sumber")}
                </h4>
                <ul class="flex flex-col gap-[var(--space-2)]">{evidence}</ul>
                <p class="text-[length:var(--text-xs)] leading-[1.5] text-[color:var(--text-muted)] empty:hidden">
                    {idea.reasoning}
                </p>
            </section>
            <div data-pencil-id="G0TbA" class="flex w-full flex-col gap-[var(--space-2)]">
                {children()}
            </div>
        </article>
    }
}

#[component]
fn ScoreBar(label: &'static str, value: u8) -> impl IntoView {
    let width = format!("width: {}%", value.min(100));
    view! {
        <div class="flex min-w-0 flex-1 flex-col gap-[6px]">
            <div class="flex w-full justify-between text-[length:var(--text-2xs)]">
                <span class="text-[color:var(--text-muted)]">{label}</span>
                <span class="font-[family-name:var(--font-mono)] text-[color:var(--text-secondary)]">
                    {value}
                </span>
            </div>
            <div
                role="meter"
                aria-label=label
                aria-valuemin="0"
                aria-valuemax="100"
                aria-valuenow=value
                class="h-[3px] w-full rounded-[var(--radius-pill)] bg-[var(--surface-3)]"
            >
                <div class="h-full rounded-[2px] bg-[var(--accent)]" style=width></div>
            </div>
        </div>
    }
}

#[component]
fn EvidenceRow(item: EvidenceView) -> impl IntoView {
    let icon = match item.kind.as_str() {
        "video" => IconName::Youtube,
        "discussion" => IconName::MessageCircle,
        _ => IconName::Globe,
    };
    let text = match item.url {
        Some(url) => view! {
            <a
                href=url
                target="_blank"
                rel="noopener noreferrer"
                class="min-w-0 flex-1 truncate text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)] hover:underline"
            >
                {item.text}
            </a>
        }
        .into_any(),
        None => view! {
            <span class="min-w-0 flex-1 truncate text-[color:var(--text-secondary)]">
                {item.text}
            </span>
        }
        .into_any(),
    };
    view! {
        <li class="flex w-full items-center gap-[var(--space-2)] text-[length:var(--text-xs)]">
            <Icon name=icon size=13 class="shrink-0 text-[color:var(--text-muted)]" />
            {text}
        </li>
    }
}
