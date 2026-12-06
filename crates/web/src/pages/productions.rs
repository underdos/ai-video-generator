use leptos::prelude::*;

use crate::components::{
    Alert, AlertTone, BadgeTone, EmptyState, Icon, IconName, ProductionRow, ProgressFill, Segment,
    SegmentedControl, Select, StatTile, StatTone, TopBar,
};
use crate::live::on_production_change;
use crate::productions::{
    DashboardView, NEW_PRODUCTION_PATH, ProductionRowView, StatusFilter, claude_pause_label,
    gate_name, load_dashboard, production_path, status_label,
};
use crate::spending::SPENDING_PATH;

/// `/` · S1-09 Produksi · Dashboard (`IJKVE`): the stat tiles, the status and
/// Niche filters, and every Production with its status, step, progress, and
/// cost. It reloads whenever a Production changes (US 91).
#[component]
pub fn Productions() -> impl IntoView {
    let status = RwSignal::new(StatusFilter::All);
    // The Niche filter's `<select>` value: a Niche id, or empty for all.
    let niche = RwSignal::new(String::new());
    let version = RwSignal::new(0_u32);
    on_production_change(move |_| version.update(|v| *v += 1));
    let dashboard = Resource::new(
        move || (niche.get().parse::<i64>().ok(), version.get()),
        |(niche, _)| load_dashboard(niche),
    );
    view! {
        <TopBar crumbs=vec!["Produksi", "Semua"] title="Produksi">
            <button
                type="button"
                aria-label="Notifikasi"
                class="flex size-[36px] items-center justify-center rounded-[var(--radius-sm)] bg-[var(--surface-2)] border border-[color:var(--border)] text-[color:var(--text-secondary)]"
            >
                <Icon name=IconName::Bell />
            </button>
            <a
                href=NEW_PRODUCTION_PATH
                class="flex items-center gap-[var(--space-2)] rounded-[var(--radius-pill)] px-[20px] py-[10px] bg-gradient-primary shadow-[0_6px_24px_var(--accent-glow)] text-[length:var(--text-body)] font-medium text-[color:var(--on-accent)]"
            >
                <Icon name=IconName::Plus />
                "Produksi Baru"
            </a>
        </TopBar>
        <main
            data-pencil-id="IJKVE"
            class="flex flex-1 flex-col gap-[var(--space-6)] overflow-y-auto p-[var(--space-8)]"
        >
            <Transition fallback=|| ()>
                {move || Suspend::new(async move {
                    match dashboard.await {
                        Ok(dashboard) => view! { <Dashboard dashboard status niche /> }.into_any(),
                        Err(_) => {
                            view! {
                                <Alert
                                    tone=AlertTone::Danger
                                    title="Produksi belum bisa dimuat"
                                    description="Terjadi kesalahan di server. Coba muat ulang halaman."
                                />
                            }
                                .into_any()
                        }
                    }
                })}
            </Transition>
        </main>
    }
}

#[component]
fn Dashboard(
    dashboard: DashboardView,
    status: RwSignal<StatusFilter>,
    niche: RwSignal<String>,
) -> impl IntoView {
    let DashboardView {
        stats,
        niches,
        rows,
        limit_reached,
    } = dashboard;
    let rows = StoredValue::new(rows);
    let count = move |filter: StatusFilter| {
        rows.with_value(|rows| rows.iter().filter(|row| filter.shows(&row.status)).count())
    };
    let segments = StatusFilter::ALL
        .into_iter()
        .map(|filter| {
            let label = format!("{} · {}", filter.label(), count(filter));
            view! {
                <Segment
                    label
                    active=Signal::derive(move || status.get() == filter)
                    on_select=Callback::new(move |()| status.set(filter))
                />
            }
        })
        .collect_view();
    let mut niche_options = vec![(String::new(), "Semua Niche".to_owned())];
    niche_options.extend(niches.into_iter().map(|(id, name)| (id.to_string(), name)));
    let waiting_tone = if stats.waiting > 0 {
        StatTone::Warning
    } else {
        StatTone::Muted
    };
    let done_tone = if stats.done_up {
        StatTone::Success
    } else {
        StatTone::Muted
    };
    let waiting_meta = if stats.waiting_meta.is_empty() {
        "Tidak ada".to_owned()
    } else {
        stats.waiting_meta.clone()
    };
    let empty = rows.with_value(Vec::is_empty) && niche.with_untracked(String::is_empty);
    let list = move || {
        let filter = status.get();
        let shown: Vec<ProductionRowView> = rows.with_value(|rows| {
            rows.iter()
                .filter(|row| filter.shows(&row.status))
                .cloned()
                .collect()
        });
        if shown.is_empty() {
            return view! {
                <p class="py-[var(--space-6)] text-center text-[length:var(--text-sm)] text-[color:var(--text-muted)]">
                    "Tidak ada Produksi untuk filter ini."
                </p>
            }
                .into_any();
        }
        shown.into_iter().map(row).collect_view().into_any()
    };
    let (spent_meta, spent_tone) = if stats.limit_reached {
        ("Batas tercapai", StatTone::Danger)
    } else {
        ("semua Niche", StatTone::Muted)
    };
    let banner = limit_reached.map(|limit| {
        view! {
            <div data-pencil-id="M2ig8" class="contents">
                <Alert
                    tone=AlertTone::Danger
                    title="Monthly Spending Limit tercapai — semua produksi dihentikan"
                    description=limit.description
                >
                    <a href=SPENDING_PATH class="whitespace-nowrap">
                        "Naikkan batas"
                    </a>
                </Alert>
            </div>
        }
    });
    view! {
        {banner}
        <div data-pencil-id="A0o36" class="flex w-full gap-[var(--space-4)]">
            <StatTile
                label="Berjalan"
                value=stats.running.to_string()
                meta=stats.running_meta.clone()
            />
            <StatTile
                label="Menunggu review"
                value=stats.waiting.to_string()
                meta=waiting_meta
                tone=waiting_tone
            />
            <StatTile
                label="Selesai bulan ini"
                value=stats.done_this_month.to_string()
                meta=stats.done_meta.clone()
                tone=done_tone
            />
            <StatTile
                label="Pengeluaran bulan ini"
                value=stats.spent_this_month.clone()
                meta=spent_meta
                tone=spent_tone
            />
        </div>
        {if empty {
            view! {
                <div class="flex w-full justify-center py-[var(--space-8)]">
                    <EmptyState
                        icon=IconName::Clapperboard
                        title="Belum ada Produksi"
                        description="Mulai Produksi pertama dari Idea Anda sendiri, atau biarkan riset tren mencarikan Idea."
                    >
                        <a
                            href=NEW_PRODUCTION_PATH
                            class="flex items-center gap-[var(--space-2)] rounded-[var(--radius-pill)] px-[20px] py-[10px] bg-gradient-primary shadow-[0_6px_24px_var(--accent-glow)] text-[length:var(--text-body)] font-medium text-[color:var(--on-accent)]"
                        >
                            <Icon name=IconName::Plus />
                            "Produksi Baru"
                        </a>
                    </EmptyState>
                </div>
            }
                .into_any()
        } else {
            view! {
                <div
                    data-pencil-id="V01sQ"
                    class="flex w-full items-end justify-between gap-[var(--space-4)]"
                >
                    <SegmentedControl label="Filter status">{segments}</SegmentedControl>
                    <div class="w-[220px]">
                        <Select
                            label="Niche"
                            name="niche-filter"
                            value=niche
                            options=Signal::stored(niche_options)
                        />
                    </div>
                </div>
                <section
                    data-pencil-id="WTzBP"
                    aria-label="Daftar Produksi"
                    class="flex w-full flex-col gap-[10px]"
                >
                    {list}
                </section>
            }
                .into_any()
        }}
    }
}

/// One row of the list, styled by where the Production stands.
fn row(row: ProductionRowView) -> impl IntoView {
    let (fill, value, badge_tone, badge_label) = match row.status.as_str() {
        _ if row.paused => (
            ProgressFill::Live,
            format!("{}%", row.percent),
            BadgeTone::Danger,
            "Dijeda · batas".to_owned(),
        ),
        _ if row.claude_paused_until.is_some() => (
            ProgressFill::Live,
            format!("{}%", row.percent),
            BadgeTone::Warning,
            claude_pause_label(row.claude_paused_until.as_deref().unwrap_or_default()),
        ),
        "running" => (
            ProgressFill::Live,
            format!("{}%", row.percent),
            BadgeTone::Info,
            status_label("running", row.dry_run),
        ),
        "queued" => (
            ProgressFill::Empty,
            "—".to_owned(),
            BadgeTone::Neutral,
            status_label("queued", row.dry_run),
        ),
        "waiting" => {
            let gate = gate_name(&row.step)
                .map_or_else(|| "Menunggu".to_owned(), |gate| format!("{gate} Gate"));
            let label = if row.dry_run {
                format!("{gate} · Dry Run")
            } else {
                gate
            };
            (
                ProgressFill::Warning,
                "—".to_owned(),
                BadgeTone::Warning,
                label,
            )
        }
        "done" => (
            ProgressFill::Success,
            "100%".to_owned(),
            BadgeTone::Success,
            status_label("done", row.dry_run),
        ),
        other => (
            ProgressFill::Danger,
            "—".to_owned(),
            BadgeTone::Danger,
            status_label(other, row.dry_run),
        ),
    };
    view! {
        <ProductionRow
            href=production_path(row.id)
            title=row.idea
            niche=row.niche_name
            format=row.format_label
            updated=row.updated
            thumbnail=row.thumbnail
            portrait=row.portrait
            progress_label=row.progress_label
            progress_value=value
            progress_percent=row.percent
            progress_fill=fill
            badge_tone
            badge_label
            cost=row.spent
            dry_run=row.dry_run
        />
    }
}
