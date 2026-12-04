use leptos::prelude::*;
use leptos_router::hooks::use_navigate;

use crate::components::{
    Alert, AlertTone, Badge, BadgeTone, Button, ButtonKind, ButtonSize, Icon, IconName, Select,
    ToastHost, TopBar,
};
use crate::idea_backlog::{
    BacklogOutcome, BacklogRowView, BacklogView, DiscardBacklogIdea, ProduceBacklogIdea,
    load_idea_backlog,
};
use crate::productions::{NEW_PRODUCTION_PATH, production_path};

/// `/cadangan-ide` · S2-03 Cadangan Ide (`wkXmQ`): the researched Ideas left
/// unchosen at an Idea Gate, per Niche or for all, with their score, source,
/// and expiry countdown; expired ones greyed out (US 29–31). *Produksi*
/// starts a Production of one, *Buang* discards it.
#[component]
pub fn IdeaBacklog() -> impl IntoView {
    // The Niche filter's `<select>` value: a Niche id, or empty for all.
    let niche = RwSignal::new(String::new());
    let produce = ServerAction::<ProduceBacklogIdea>::new();
    let discard = ServerAction::<DiscardBacklogIdea>::new();
    let backlog = Resource::new(
        move || {
            (
                niche.get().parse::<i64>().ok(),
                produce.version().get(),
                discard.version().get(),
            )
        },
        |(niche, _, _)| load_idea_backlog(niche),
    );
    let toast = RwSignal::new(None::<String>);
    let navigate = use_navigate();
    Effect::new(move |_| match produce.value().get() {
        Some(Ok(BacklogOutcome::Started { id })) => {
            navigate(&production_path(id), Default::default());
        }
        Some(Ok(BacklogOutcome::Expired)) => {
            toast.set(Some("Idea ini sudah kedaluwarsa.".to_owned()));
        }
        Some(Ok(_)) => toast.set(Some("Idea ini sudah tidak ada di cadangan.".to_owned())),
        Some(Err(_)) => toast.set(Some("Produksi belum bisa dimulai. Coba lagi.".to_owned())),
        None => {}
    });
    Effect::new(move |_| match discard.value().get() {
        Some(Ok(BacklogOutcome::Discarded)) => toast.set(Some("Idea dibuang.".to_owned())),
        Some(Ok(_)) => toast.set(Some("Idea ini sudah tidak ada di cadangan.".to_owned())),
        Some(Err(_)) => toast.set(Some("Idea belum bisa dibuang. Coba lagi.".to_owned())),
        None => {}
    });
    let research_href = move || match niche.get().parse::<i64>() {
        Ok(id) => format!("{NEW_PRODUCTION_PATH}?riset=1&niche={id}"),
        Err(_) => format!("{NEW_PRODUCTION_PATH}?riset=1"),
    };
    view! {
        <Transition fallback=|| ()>
            {move || Suspend::new(async move {
                match backlog.await {
                    Ok(backlog) => {
                        let crumb = niche
                            .get_untracked()
                            .parse::<i64>()
                            .ok()
                            .and_then(|id| {
                                backlog
                                    .niches
                                    .iter()
                                    .find(|(niche, _)| *niche == id)
                                    .map(|(_, name)| name.clone())
                            })
                            .unwrap_or_else(|| "Semua Niche".to_owned());
                        view! {
                            <TopBar crumbs=vec!["Cadangan Ide".to_owned(), crumb] title="Cadangan Ide">
                                <ResearchLink href=research_href />
                            </TopBar>
                            <main
                                data-pencil-id="wkXmQ"
                                class="flex flex-1 flex-col gap-[var(--space-5)] overflow-y-auto p-[var(--space-6)]"
                            >
                                <Backlog backlog niche produce discard />
                            </main>
                        }
                            .into_any()
                    }
                    Err(_) => {
                        view! {
                            <TopBar crumbs=vec!["Cadangan Ide", "Semua Niche"] title="Cadangan Ide" />
                            <main class="flex flex-1 flex-col p-[var(--space-6)]">
                                <Alert
                                    tone=AlertTone::Danger
                                    title="Cadangan Ide belum bisa dimuat"
                                    description="Terjadi kesalahan di server. Coba muat ulang halaman."
                                />
                            </main>
                        }
                            .into_any()
                    }
                }
            })}
        </Transition>
        <ToastHost message=toast />
    }
}

/// `qQhHd` · *Riset Sekarang*: *Produksi Baru* with trend research chosen.
#[component]
fn ResearchLink(href: impl Fn() -> String + Send + Sync + 'static) -> impl IntoView {
    view! {
        <a
            href=href
            class="flex items-center gap-[var(--space-2)] rounded-[var(--radius-pill)] px-[20px] py-[10px] bg-gradient-primary shadow-[0_6px_24px_var(--accent-glow)] text-[length:var(--text-body)] font-medium text-[color:var(--on-accent)]"
        >
            <Icon name=IconName::Radar />
            "Riset Sekarang"
        </a>
    }
}

#[component]
fn Backlog(
    backlog: BacklogView,
    niche: RwSignal<String>,
    produce: ServerAction<ProduceBacklogIdea>,
    discard: ServerAction<DiscardBacklogIdea>,
) -> impl IntoView {
    let BacklogView {
        niches,
        summary,
        rows,
    } = backlog;
    let mut options = vec![(String::new(), "Semua Niche".to_owned())];
    options.extend(niches.into_iter().map(|(id, name)| (id.to_string(), name)));
    let empty = rows.is_empty().then(|| {
        view! {
            <p class="px-[20px] py-[var(--space-6)] text-center text-[length:var(--text-sm)] text-[color:var(--text-muted)]">
                "Belum ada Idea di cadangan. Idea riset yang tidak dipilih di Idea Gate akan muncul di sini."
            </p>
        }
    });
    let rows = rows
        .into_iter()
        .map(|row| view! { <BacklogRow row produce discard /> })
        .collect_view();
    view! {
        <div data-pencil-id="Mw99i" class="flex w-full items-end justify-between gap-[var(--space-4)]">
            <p class="text-[length:var(--text-sm)] text-[color:var(--text-secondary)]">{summary}</p>
            <div class="w-[220px]">
                <Select
                    label="Niche"
                    name="niche-filter"
                    value=niche
                    options=Signal::stored(options)
                />
            </div>
        </div>
        <section
            data-pencil-id="P1BSf"
            aria-label="Cadangan Ide"
            class="flex w-full flex-col overflow-hidden rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
        >
            <div
                data-pencil-id="l8RaZ"
                class="flex w-full items-start gap-[var(--space-4)] px-[20px] py-[var(--space-3)] bg-[var(--bg-raised)] border-b border-[color:var(--border)] text-[length:var(--text-2xs)] font-medium tracking-[1px] text-[color:var(--text-muted)]"
            >
                <span class="min-w-0 flex-1">"IDEA"</span>
                <span class="w-[180px] shrink-0">"NICHE"</span>
                <span class="w-[70px] shrink-0">"SKOR"</span>
                <span class="w-[170px] shrink-0">"SUMBER"</span>
                <span class="w-[160px] shrink-0">"KEDALUWARSA"</span>
                <span class="w-[210px] shrink-0"></span>
            </div>
            {empty}
            {rows}
        </section>
    }
}

/// One Idea of the backlog table (`P0VVWi`; expired: `ESXuU`).
#[component]
fn BacklogRow(
    row: BacklogRowView,
    produce: ServerAction<ProduceBacklogIdea>,
    discard: ServerAction<DiscardBacklogIdea>,
) -> impl IntoView {
    let BacklogRowView {
        id,
        title,
        niche_name,
        score,
        source,
        expiry,
        percent,
        urgent,
        expired,
    } = row;
    let row_class = if expired {
        "flex w-full items-center gap-[var(--space-4)] px-[20px] py-[14px] border-b border-[color:var(--border)] last:border-b-0 opacity-45"
    } else {
        "flex w-full items-center gap-[var(--space-4)] px-[20px] py-[14px] border-b border-[color:var(--border)] last:border-b-0"
    };
    let (label_class, fill_class) = if urgent {
        (
            "text-[length:var(--text-xs)] text-[color:var(--warning)]",
            "absolute inset-y-0 left-0 rounded-[2px] bg-[var(--warning)]",
        )
    } else {
        (
            "text-[length:var(--text-xs)] text-[color:var(--text-secondary)]",
            "absolute inset-y-0 left-0 rounded-[2px] bg-[var(--accent)]",
        )
    };
    let busy = Signal::derive(move || produce.pending().get() || discard.pending().get());
    let actions = if expired {
        view! { <Badge tone=BadgeTone::Neutral label="Kedaluwarsa" /> }.into_any()
    } else {
        view! {
            <Button
                kind=ButtonKind::Ghost
                size=ButtonSize::Sm
                disabled=busy
                on:click=move |_| {
                    discard.dispatch(DiscardBacklogIdea { id });
                }
            >
                "Buang"
            </Button>
            <Button
                kind=ButtonKind::Secondary
                size=ButtonSize::Sm
                icon=IconName::Play
                disabled=busy
                on:click=move |_| {
                    produce.dispatch(ProduceBacklogIdea { id });
                }
            >
                "Produksi"
            </Button>
        }
        .into_any()
    };
    view! {
        <div data-pencil-id="P0VVWi" class=row_class>
            <span class="min-w-0 flex-1 text-[length:var(--text-body)] text-[color:var(--text-primary)]">
                {title}
            </span>
            <span class="w-[180px] shrink-0 truncate text-[length:var(--text-sm)] text-[color:var(--text-secondary)]">
                {niche_name}
            </span>
            <span class="w-[70px] shrink-0 font-[family-name:var(--font-mono)] text-[length:var(--text-body)] text-[color:var(--text-primary)]">
                {score}
            </span>
            <span class="w-[170px] shrink-0 truncate text-[length:var(--text-sm)] text-[color:var(--text-secondary)]">
                {source}
            </span>
            <div data-pencil-id="i4Gazt" class="flex w-[160px] shrink-0 flex-col gap-[6px]">
                <span class=label_class>{expiry}</span>
                <div
                    role="progressbar"
                    aria-label="Sisa waktu di cadangan"
                    aria-valuemin="0"
                    aria-valuemax="100"
                    aria-valuenow=percent
                    class="relative h-[3px] w-full rounded-[2px] bg-[var(--surface-3)]"
                >
                    <div class=fill_class style=format!("width: {percent}%")></div>
                </div>
            </div>
            <div data-pencil-id="PHaF4" class="flex w-[210px] shrink-0 items-center justify-end gap-[var(--space-2)]">
                {actions}
            </div>
        </div>
    }
}
