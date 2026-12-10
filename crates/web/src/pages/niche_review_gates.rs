use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;

use super::niche_editor::{NicheNotFound, NicheTab, NicheTabs};
use crate::components::{
    Alert, AlertTone, Button, Icon, IconName, Input, Segment, SegmentedControl, TopBar,
};
use crate::niches::NicheFieldError;
use crate::review_gates::{
    ReviewGatesEditorData, ReviewGatesForm, SaveReviewGates, SaveReviewGatesOutcome,
    load_review_gates,
};

/// `/niche/:id/review-gate` · S2-04 Niche Editor · Review Gate (`dRqvB`).
#[component]
pub fn EditNicheReviewGates() -> impl IntoView {
    let params = use_params_map();
    // A path segment that is not a number names no Niche.
    let id = move || {
        params.with(|p| {
            p.get("id")
                .and_then(|id| id.parse::<i64>().ok())
                .unwrap_or(-1)
        })
    };
    let data = Resource::new(id, load_review_gates);
    view! {
        <Title text="Review Gate · AI Video Studio" />
        <Suspense fallback=|| view! { <TopBar crumbs=vec!["Niche"] title="Niche" /> }>
            {move || Suspend::new(async move {
                match data.await {
                    Ok(Some(data)) => view! { <ReviewGatesEditor id=id() data /> }.into_any(),
                    Ok(None) => view! { <NicheNotFound /> }.into_any(),
                    Err(_) => {
                        view! {
                            <TopBar crumbs=vec!["Niche"] title="Niche" />
                            <main class="flex-1 p-[var(--space-6)]">
                                <Alert
                                    tone=AlertTone::Danger
                                    title="Niche tidak bisa dimuat"
                                    description="Terjadi kesalahan di server. Coba muat ulang halaman."
                                />
                            </main>
                        }
                            .into_any()
                    }
                }
            })}
        </Suspense>
    }
}

#[component]
fn ReviewGatesEditor(id: i64, data: ReviewGatesEditorData) -> impl IntoView {
    let ReviewGatesEditorData { niche_name, form } = data;
    let idea = RwSignal::new(form.idea_autopilot);
    let story = RwSignal::new(form.story_autopilot);
    let storyboard = RwSignal::new(form.storyboard_autopilot);
    let coded_scenes = RwSignal::new(form.coded_scenes_autopilot);
    let backlog_days = RwSignal::new(form.idea_backlog_days);
    let novelty = RwSignal::new(form.novelty_threshold);
    let form = move || ReviewGatesForm {
        idea_autopilot: idea.get(),
        story_autopilot: story.get(),
        storyboard_autopilot: storyboard.get(),
        coded_scenes_autopilot: coded_scenes.get(),
        idea_backlog_days: backlog_days.get(),
        novelty_threshold: novelty.get(),
    };

    let save = ServerAction::<SaveReviewGates>::new();
    let outcome = move || save.value().get().and_then(Result::ok);
    let errors = Memo::new(move |_| match outcome() {
        Some(SaveReviewGatesOutcome::Invalid(errors)) => errors,
        _ => Vec::new(),
    });
    let on_submit = move |ev: SubmitEvent| {
        ev.prevent_default();
        save.dispatch(SaveReviewGates { id, form: form() });
    };
    let status = move || {
        if save.value().with(|v| matches!(v, Some(Err(_)))) {
            return Some(view! {
                <Alert
                    tone=AlertTone::Danger
                    title="Review Gate belum tersimpan"
                    description="Terjadi kesalahan di server. Coba lagi sebentar lagi."
                />
            });
        }
        match outcome()? {
            SaveReviewGatesOutcome::Saved => Some(view! {
                <Alert
                    tone=AlertTone::Success
                    title="Review Gate tersimpan"
                    description="Berlaku untuk gate berikutnya yang dicapai Produksi Niche ini."
                />
            }),
            SaveReviewGatesOutcome::Invalid(_) => Some(view! {
                <Alert
                    tone=AlertTone::Danger
                    title="Review Gate belum tersimpan"
                    description="Periksa kolom yang ditandai merah."
                />
            }),
            SaveReviewGatesOutcome::NotFound => Some(view! {
                <Alert
                    tone=AlertTone::Danger
                    title="Niche tidak ditemukan"
                    description="Niche ini sudah tidak ada."
                />
            }),
        }
    };
    let error = move |field: NicheFieldError, message: &'static str| {
        Signal::derive(move || {
            errors
                .with(|e| e.contains(&field))
                .then(|| message.to_owned())
        })
    };

    view! {
        <form
            novalidate
            on:submit=on_submit
            data-pencil-id="dRqvB"
            class="flex min-h-0 flex-1 flex-col"
        >
            <TopBar crumbs=vec!["Niche".to_owned(), niche_name.clone()] title=niche_name>
                <Button button_type="submit" icon=IconName::Check disabled=save.pending()>
                    "Simpan"
                </Button>
            </TopBar>
            <main
                data-pencil-id="X0Hlj"
                class="flex flex-1 flex-col gap-[var(--space-5)] overflow-y-auto p-[var(--space-6)]"
            >
                <NicheTabs id=Some(id) active=NicheTab::ReviewGate />
                {status}
                <div data-pencil-id="psZ6r" class="flex w-full flex-wrap items-start gap-[var(--space-5)]">
                    <div
                        data-pencil-id="wdNv1"
                        class="flex min-w-[420px] flex-1 flex-col gap-[var(--space-3)]"
                    >
                        <GateCard
                            pencil_id="c79v7O"
                            icon=IconName::Lightbulb
                            title="Idea Gate"
                            description="Pilih Idea dari hasil riset."
                            note="Autopilot: Idea skor tertinggi dipilih otomatis."
                            autopilot=idea
                        />
                        <GateCard
                            pencil_id="G7YwPG"
                            icon=IconName::ScrollText
                            title="Story Gate"
                            description="Review, edit, atau minta revisi Story."
                            note="Autopilot: Story disetujui bila lolos Content Rules."
                            autopilot=story
                        />
                        <GateCard
                            pencil_id="KMHqw"
                            icon=IconName::LayoutGrid
                            title="Storyboard Gate"
                            description="Review still per Scene sebelum visual mahal dibuat."
                            note="Disarankan tetap manual untuk Niche dengan Motion Clip."
                            autopilot=storyboard
                        />
                        <GateCard
                            pencil_id="cmLO1"
                            icon=IconName::Clapperboard
                            title="Coded Scenes Gate"
                            description="Putar dan revisi tiap Coded Scene sebelum MP4 final dirender."
                            note="Hanya Niche Coded. Autopilot menyetujui Scene yang lolos Quality Check."
                            autopilot=coded_scenes
                        />
                        <Alert
                            tone=AlertTone::Warning
                            icon=IconName::ShieldAlert
                            title="Autopilot tetap berhenti untuk keputusan biaya"
                            description="Jika perkiraan biaya melebihi Video Budget meski semua Scene sudah di-Downgrade, Produksi dijeda untuk Anda."
                        />
                    </div>
                    <section
                        data-pencil-id="CV1Kd"
                        class="flex w-[340px] flex-col gap-[14px] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
                    >
                        <h2 class="text-[15px] font-medium text-[color:var(--text-primary)]">
                            "Riset & Cadangan Ide"
                        </h2>
                        <Input
                            label="Idea per riset"
                            name="ideas_per_research"
                            value=RwSignal::new("5".to_owned())
                            help="Tetap 5 di versi ini."
                            disabled=true
                        />
                        <Input
                            label="Kedaluwarsa Cadangan Ide (hari)"
                            name="idea_backlog_days"
                            value=backlog_days
                            input_type="number"
                            help="Niche cepat basi? Turunkan ke 2–3 hari."
                            error=error(
                                NicheFieldError::IdeaBacklogDays,
                                "Isi jumlah hari dari 1 sampai 30.",
                            )
                        />
                        <Input
                            label="Ambang Novelty minimum"
                            name="novelty_threshold"
                            value=novelty
                            input_type="number"
                            help="Idea di bawah ini dibuang karena terlalu mirip video lama."
                            error=error(
                                NicheFieldError::NoveltyThreshold,
                                "Isi angka dari 0 sampai 100.",
                            )
                        />
                    </section>
                </div>
            </main>
        </form>
    }
}

/// S2-04 gate row (`c79v7O`, `G7YwPG`, `KMHqw`): one Review Gate with its
/// Manual / Autopilot choice. On Autopilot the card glows and its note
/// takes the accent colour.
#[component]
fn GateCard(
    pencil_id: &'static str,
    icon: IconName,
    title: &'static str,
    description: &'static str,
    note: &'static str,
    autopilot: RwSignal<bool>,
) -> impl IntoView {
    let card_class = move || {
        if autopilot.get() {
            "flex w-full items-center gap-[var(--space-4)] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] bg-gradient-gate-autopilot border border-[color:var(--accent-border)]"
        } else {
            "flex w-full items-center gap-[var(--space-4)] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
        }
    };
    let icon_class = move || {
        if autopilot.get() {
            "text-[color:var(--accent-hover)]".to_owned()
        } else {
            "text-[color:var(--text-secondary)]".to_owned()
        }
    };
    let note_class = move || {
        if autopilot.get() {
            "text-[length:var(--text-xs)] text-[color:var(--accent-hover)]"
        } else {
            "text-[length:var(--text-xs)] text-[color:var(--text-muted)]"
        }
    };
    let manual = Signal::derive(move || !autopilot.get());
    view! {
        <section data-pencil-id=pencil_id class=card_class>
            <span class="flex size-[40px] shrink-0 items-center justify-center rounded-[var(--radius-md)] bg-[var(--surface-3)]">
                {move || view! { <Icon name=icon size=18 class=icon_class() /> }}
            </span>
            <div class="flex min-w-0 flex-1 flex-col gap-[var(--space-1)]">
                <h2 class="text-[15px] font-medium text-[color:var(--text-primary)]">{title}</h2>
                <p class="text-[length:var(--text-sm)] text-[color:var(--text-secondary)]">
                    {description}
                </p>
                <p class=note_class>{note}</p>
            </div>
            <SegmentedControl label=title>
                <Segment
                    label="Manual"
                    active=manual
                    on_select=Callback::new(move |()| autopilot.set(false))
                />
                <Segment
                    label="Autopilot"
                    icon=IconName::Sparkles
                    active=autopilot
                    on_select=Callback::new(move |()| autopilot.set(true))
                />
            </SegmentedControl>
        </section>
    }
}
