use leptos::ev::SubmitEvent;
use leptos::prelude::*;

use crate::components::{
    Alert, AlertTone, Button, ButtonKind, ButtonSize, IconName, Input, TopBar,
};
use crate::live::on_production_change;
use crate::productions::production_path;
use crate::spending::{
    MeterState, ProductionSpendingView, SaveLimitOutcome, SaveSpendingLimit, SpendingBarView,
    SpendingView, load_spending,
};

/// `/pengeluaran` · S4-04 Pengeluaran (`FFO24`): this month's spending
/// against the Monthly Spending Limit, the limit itself, and what each
/// Niche, provider, and Production spent (US 68, 69). It reloads whenever a
/// Production changes, and after the limit is saved.
#[component]
pub fn Spending() -> impl IntoView {
    let version = RwSignal::new(0_u32);
    on_production_change(move |_| version.update(|v| *v += 1));
    let save = ServerAction::<SaveSpendingLimit>::new();
    let report = Resource::new(
        move || (version.get(), save.version().get()),
        |_| load_spending(),
    );
    view! {
        <Transition fallback=|| ()>
            {move || Suspend::new(async move {
                match report.await {
                    Ok(report) => {
                        view! {
                            <TopBar
                                crumbs=vec!["Pengeluaran".to_owned(), report.month.clone()]
                                title="Pengeluaran"
                            />
                            <main
                                data-pencil-id="FFO24"
                                class="flex flex-1 flex-col gap-[var(--space-5)] overflow-y-auto p-[var(--space-6)]"
                            >
                                <SpendingPage report save />
                            </main>
                        }
                            .into_any()
                    }
                    Err(_) => {
                        view! {
                            <TopBar crumbs=vec!["Pengeluaran"] title="Pengeluaran" />
                            <main class="flex flex-1 flex-col p-[var(--space-6)]">
                                <Alert
                                    tone=AlertTone::Danger
                                    title="Pengeluaran belum bisa dimuat"
                                    description="Terjadi kesalahan di server. Coba muat ulang halaman."
                                />
                            </main>
                        }
                            .into_any()
                    }
                }
            })}
        </Transition>
    }
}

#[component]
fn SpendingPage(report: SpendingView, save: ServerAction<SaveSpendingLimit>) -> impl IntoView {
    let SpendingView {
        month,
        spent,
        limit,
        limit_amount,
        percent,
        warning_percent,
        state,
        note,
        per_niche,
        per_provider,
        productions,
    } = report;
    let (spent_class, fill_class) = if state == MeterState::Reached {
        (
            "font-[family-name:var(--font-mono)] text-[length:var(--text-display)] font-light leading-none text-[color:var(--danger)]",
            "absolute inset-y-0 left-0 rounded-[var(--radius-pill)] bg-[var(--danger)]",
        )
    } else {
        (
            "font-[family-name:var(--font-mono)] text-[length:var(--text-display)] font-light leading-none text-[color:var(--text-primary)]",
            "absolute inset-y-0 left-0 rounded-[var(--radius-pill)] bg-gradient-progress",
        )
    };
    view! {
        <div data-pencil-id="cUxmR" class="flex w-full items-start gap-[var(--space-5)]">
            <section
                data-pencil-id="JjbJg"
                aria-label="Pengeluaran bulan ini"
                class="flex min-w-0 flex-1 flex-col gap-[14px] p-[var(--space-5)] rounded-[var(--radius-lg)] bg-[var(--surface)] bg-gradient-spending-month border border-[color:var(--accent-border)]"
            >
                <p class="text-[length:var(--text-sm)] text-[color:var(--text-muted)]">
                    {format!("Bulan ini · {month}")}
                </p>
                <div data-pencil-id="Yr0XQ" class="flex items-end gap-[var(--space-2)]">
                    <span class=spent_class>{spent}</span>
                    <span class="text-[length:var(--text-body)] text-[color:var(--text-secondary)]">
                        {format!("dari Monthly Spending Limit {limit}")}
                    </span>
                </div>
                <div
                    data-pencil-id="MTN7a"
                    role="progressbar"
                    aria-label="Monthly Spending Limit terpakai"
                    aria-valuemin="0"
                    aria-valuemax="100"
                    aria-valuenow=percent
                    class="relative h-[10px] w-full rounded-[var(--radius-pill)] bg-[var(--surface-3)]"
                >
                    <div data-pencil-id="wxU1S" class=fill_class style=format!("width: {percent}%")></div>
                    <div
                        data-pencil-id="GOAAl"
                        title=format!("Peringatan di {warning_percent}%")
                        class="absolute top-[-3px] h-[16px] w-[2px] bg-[var(--warning)]"
                        style=format!("left: {warning_percent}%")
                    ></div>
                </div>
                <p class="text-[length:var(--text-xs)] text-[color:var(--text-muted)]">{note}</p>
            </section>
            <LimitForm limit_amount save />
        </div>
        <div data-pencil-id="mk2Iu" class="flex w-full items-start gap-[var(--space-5)]">
            <Breakdown pencil_id="f9rgQ6" title="Per Niche" bars=per_niche empty="Belum ada pengeluaran bulan ini." />
            <Breakdown pencil_id="S203OG" title="Per provider" bars=per_provider empty="" />
        </div>
        <ProductionTable rows=productions />
    }
}

/// `Y2IxuH` · the Monthly Spending Limit form.
#[component]
fn LimitForm(limit_amount: String, save: ServerAction<SaveSpendingLimit>) -> impl IntoView {
    let amount = RwSignal::new(limit_amount);
    let outcome = move || save.value().get();
    let error = Signal::derive(move || match outcome() {
        Some(Ok(SaveLimitOutcome::Invalid)) => {
            Some("Isi jumlah dolar lebih dari 0, misalnya 150.00.".to_owned())
        }
        Some(Err(_)) => Some("Batas belum tersimpan. Coba lagi sebentar lagi.".to_owned()),
        _ => None,
    });
    let saved = move || matches!(outcome(), Some(Ok(SaveLimitOutcome::Saved)));
    let on_submit = move |ev: SubmitEvent| {
        ev.prevent_default();
        save.dispatch(SaveSpendingLimit {
            limit: amount.get(),
        });
    };
    view! {
        <form
            novalidate
            on:submit=on_submit
            data-pencil-id="Y2IxuH"
            class="flex w-[340px] shrink-0 flex-col items-start gap-[14px] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
        >
            <h2 class="text-[15px] font-medium text-[color:var(--text-primary)]">
                "Monthly Spending Limit"
            </h2>
            <div data-pencil-id="E6gmC3" class="w-full">
                <Input
                    label="Batas per bulan (USD)"
                    name="limit"
                    value=amount
                    help="Saat tercapai, semua produksi berhenti sampai bulan berikutnya."
                    error
                />
            </div>
            <div data-pencil-id="dlUJt" class="flex items-center gap-[var(--space-3)]">
                <Button
                    kind=ButtonKind::Secondary
                    size=ButtonSize::Sm
                    button_type="submit"
                    icon=IconName::Check
                    disabled=save.pending()
                >
                    "Simpan batas"
                </Button>
                {move || {
                    saved()
                        .then(|| {
                            view! {
                                <span
                                    role="status"
                                    class="text-[length:var(--text-xs)] text-[color:var(--success)]"
                                >
                                    "Tersimpan"
                                </span>
                            }
                        })
                }}
            </div>
        </form>
    }
}

/// A breakdown card (`f9rgQ6` Per Niche, `S203OG` Per provider): one bar
/// per entry, relative to the largest.
#[component]
fn Breakdown(
    pencil_id: &'static str,
    title: &'static str,
    bars: Vec<SpendingBarView>,
    /// Shown when there are no bars.
    empty: &'static str,
) -> impl IntoView {
    let empty = bars.is_empty().then(|| {
        view! { <p class="text-[length:var(--text-sm)] text-[color:var(--text-muted)]">{empty}</p> }
    });
    let bars = bars
        .into_iter()
        .map(|bar| {
            view! {
                <div class="flex w-full flex-col gap-[6px]">
                    <div class="flex w-full items-start justify-between gap-[var(--space-3)]">
                        <span class="min-w-0 truncate text-[length:var(--text-sm)] text-[color:var(--text-secondary)]">
                            {bar.label}
                        </span>
                        <span class="whitespace-nowrap font-[family-name:var(--font-mono)] text-[length:var(--text-xs)] text-[color:var(--text-secondary)]">
                            {bar.value}
                        </span>
                    </div>
                    <div class="relative h-[6px] w-full rounded-[3px] bg-[var(--surface-3)]">
                        <div
                            class="absolute inset-y-0 left-0 rounded-[3px] bg-[var(--accent)]"
                            style=format!("width: {}%", bar.percent)
                        ></div>
                    </div>
                </div>
            }
        })
        .collect_view();
    view! {
        <section
            data-pencil-id=pencil_id
            aria-label=title
            class="flex min-w-0 flex-1 flex-col gap-[14px] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
        >
            <h2 class="text-[15px] font-medium text-[color:var(--text-primary)]">{title}</h2>
            {empty}
            {bars}
        </section>
    }
}

/// `EPF4A` · the Productions that spent the most this month.
#[component]
fn ProductionTable(rows: Vec<ProductionSpendingView>) -> impl IntoView {
    let empty = rows.is_empty().then(|| {
        view! {
            <p class="px-[20px] py-[var(--space-4)] text-[length:var(--text-sm)] text-[color:var(--text-muted)]">
                "Belum ada Produksi yang mengeluarkan biaya bulan ini."
            </p>
        }
    });
    let rows = rows
        .into_iter()
        .map(|row| {
            view! {
                <a
                    href=production_path(row.id)
                    class="flex w-full items-start gap-[var(--space-4)] px-[20px] py-[var(--space-3)] border-b border-[color:var(--border)] last:border-b-0 hover:bg-[var(--surface-2)]"
                >
                    <span class="min-w-0 flex-1 truncate text-[length:var(--text-sm)] text-[color:var(--text-primary)]">
                        {row.idea}
                    </span>
                    <span class="w-[200px] shrink-0 truncate text-[length:var(--text-sm)] text-[color:var(--text-secondary)]">
                        {row.niche_name}
                    </span>
                    <span class="w-[120px] shrink-0 font-[family-name:var(--font-mono)] text-[length:var(--text-sm)] text-[color:var(--text-secondary)]">
                        {row.video_budget}
                    </span>
                    <span class="w-[120px] shrink-0 font-[family-name:var(--font-mono)] text-[length:var(--text-sm)] text-[color:var(--text-primary)]">
                        {row.spent}
                    </span>
                    // Downgrades arrive with the Video Budget (Slice 4).
                    <span class="w-[120px] shrink-0 text-[length:var(--text-sm)] text-[color:var(--text-muted)]">
                        "—"
                    </span>
                </a>
            }
        })
        .collect_view();
    view! {
        <section
            data-pencil-id="EPF4A"
            aria-label="Produksi bulan ini"
            class="flex w-full flex-col overflow-hidden rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
        >
            <div
                data-pencil-id="pX0D3"
                class="flex w-full items-start gap-[var(--space-4)] px-[20px] py-[var(--space-3)] bg-[var(--bg-raised)] border-b border-[color:var(--border)] text-[length:var(--text-2xs)] font-medium tracking-[1px] text-[color:var(--text-muted)]"
            >
                <span class="min-w-0 flex-1">"PRODUKSI"</span>
                <span class="w-[200px] shrink-0">"NICHE"</span>
                <span class="w-[120px] shrink-0">"BUDGET"</span>
                <span class="w-[120px] shrink-0">"TERPAKAI"</span>
                <span class="w-[120px] shrink-0">"DOWNGRADE"</span>
            </div>
            {empty}
            {rows}
        </section>
    }
}
