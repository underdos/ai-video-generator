use std::time::Duration;

use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::components::A;
use leptos_router::hooks::use_params_map;

use crate::components::{
    Alert, AlertTone, Button, ButtonKind, ButtonSize, Icon, IconName, IdeaCard, Input,
    PipelineStrip, SkeletonBlock, Textarea, ToastHost, TopBar,
};
use crate::idea_gate::{
    AnswerIdeaGate, IdeaAnswer, IdeaAnswerOutcome, IdeaGateStateView, IdeaGateView, IdeaView,
    StageView, load_idea_gate,
};
use crate::productions::{PRODUCTIONS_PATH, production_path};

/// How often the page looks again while research runs.
const POLL_EVERY: Duration = Duration::from_secs(2);

/// `/produksi/:id/ide` · S2-01 Idea Gate · Riset Berjalan (`W9ARBI`) while
/// research runs, then S2-02 Idea Gate · Pilih Idea (`ghzDE`).
#[component]
pub fn IdeaGate() -> impl IntoView {
    let params = use_params_map();
    let id = move || params.with(|p| p.get("id").and_then(|id| id.parse::<i64>().ok()));
    // Bumped to load the gate again (after an answer, or while researching).
    let version = RwSignal::new(0u32);
    let gate = Resource::new(
        move || (id(), version.get()),
        |(id, _)| async move {
            match id {
                Some(id) => load_idea_gate(id).await,
                None => Ok(None),
            }
        },
    );
    view! {
        <Title text="Idea Gate · AI Video Studio" />
        <Transition fallback=|| view! { <TopBar crumbs=vec!["Produksi"] title="Idea Gate" /> }>
            {move || Suspend::new(async move {
                match gate.await {
                    Ok(Some(gate)) => view! { <Gate gate version /> }.into_any(),
                    Ok(None) => view! { <NoGate id=id() /> }.into_any(),
                    Err(_) => {
                        view! {
                            <TopBar crumbs=vec!["Produksi"] title="Idea Gate" />
                            <main class="flex-1 p-[var(--space-6)]">
                                <Alert
                                    tone=AlertTone::Danger
                                    title="Idea Gate belum bisa dimuat"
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

/// No such Production, or its Idea was the Operator's own.
#[component]
fn NoGate(id: Option<i64>) -> impl IntoView {
    let back = id.map_or_else(|| PRODUCTIONS_PATH.to_owned(), production_path);
    view! {
        <TopBar crumbs=vec!["Produksi", "Idea Gate"] title="Idea Gate" />
        <main class="flex flex-1 flex-col items-start gap-[var(--space-4)] p-[var(--space-6)] text-[color:var(--text-secondary)]">
            <p>"Produksi ini tidak memakai riset tren."</p>
            <A
                href=back
                attr:class="text-[color:var(--accent-hover)] hover:text-[color:var(--text-primary)]"
            >
                "Kembali ke Produksi"
            </A>
        </main>
    }
}

#[component]
fn Gate(gate: IdeaGateView, version: RwSignal<u32>) -> impl IntoView {
    let id = gate.id;
    let researching = gate.state == IdeaGateStateView::Researching;
    // Keep looking while research runs; each load renders a new Gate.
    if researching {
        Effect::new(move |_| {
            set_timeout(move || version.update(|v| *v += 1), POLL_EVERY);
        });
    }
    let crumb = format!("{} · Riset {}", gate.niche_name, gate.started_at);
    let body = match gate.state {
        IdeaGateStateView::Researching => view! { <Researching gate=gate.clone() /> }.into_any(),
        IdeaGateStateView::Waiting => view! { <Choose gate=gate.clone() version /> }.into_any(),
        IdeaGateStateView::Chosen => {
            let chosen = gate
                .ideas
                .iter()
                .find(|idea| idea.chosen)
                .map(|idea| idea.title.clone())
                .unwrap_or_default();
            view! {
                <Ended
                    id
                    tone=AlertTone::Success
                    title="Idea dipilih"
                    description=chosen
                />
            }
            .into_any()
        }
        IdeaGateStateView::Rejected => view! {
            <Ended
                id
                tone=AlertTone::Warning
                title="Semua Idea ditolak"
                description="Produksi dihentikan di Idea Gate.".to_owned()
            />
        }
        .into_any(),
        IdeaGateStateView::Failed => view! {
            <Ended
                id
                tone=AlertTone::Danger
                title="Riset tren gagal"
                description=gate.error.clone().unwrap_or_default()
            />
            <Stages stages=gate.stages.clone() />
        }
        .into_any(),
    };
    let dry_run = gate.dry_run.then(|| {
        view! {
            <span class="rounded-[var(--radius-pill)] px-[10px] py-[4px] bg-[var(--info-soft)] text-[length:var(--text-xs)] text-[color:var(--info)]">
                "Dry Run"
            </span>
        }
    });
    view! {
        <div
            data-pencil-id=if researching { "W9ARBI" } else { "ghzDE" }
            class="flex min-h-0 flex-1 flex-col"
        >
            <TopBar crumbs=vec!["Produksi".to_owned(), crumb] title="Idea Gate">
                {dry_run}
            </TopBar>
            <main class="flex flex-1 flex-col gap-[var(--space-5)] overflow-y-auto p-[var(--space-6)]">
                <PipelineStrip steps=gate.pipeline.clone() />
                {body}
            </main>
        </div>
    }
}

/// S2-01: the research run's stages, with skeleton Ideas below.
#[component]
fn Researching(gate: IdeaGateView) -> impl IntoView {
    let title = if gate.round > 1 {
        format!("Meriset ulang tren untuk {}…", gate.niche_name)
    } else {
        format!("Meriset tren untuk {}…", gate.niche_name)
    };
    let guidance = gate.guidance.clone().map(|guidance| {
        view! {
            <p class="text-[length:var(--text-sm)] text-[color:var(--text-secondary)]">
                {format!("Arahan: {guidance}")}
            </p>
        }
    });
    view! {
        <section
            data-pencil-id="jpMt1"
            aria-live="polite"
            class="flex w-full flex-col items-center gap-[20px] p-[28px] rounded-[var(--radius-lg)] bg-[var(--surface)] bg-gradient-research border border-[color:var(--accent-border)]"
        >
            <span
                data-pencil-id="HNAnh"
                class="flex size-[56px] items-center justify-center rounded-[var(--radius-pill)] bg-[var(--accent-soft)] border border-[color:var(--accent-border)] shadow-[0_0_30px_var(--accent-glow)] text-[color:var(--accent-hover)]"
            >
                <Icon name=IconName::Radar size=26 />
            </span>
            <h2 class="text-[length:var(--text-h2)] font-light text-[color:var(--text-primary)]">
                {title}
            </h2>
            <p class="w-[520px] max-w-full text-center text-[length:var(--text-sm)] leading-[1.5] text-[color:var(--text-secondary)]">
                "Claude membaca berita & diskusi terkini, lalu mencocokkan dengan YouTube Most Popular. Biasanya 1–2 menit."
            </p>
            {guidance}
            <Stages stages=gate.stages.clone() />
        </section>
        <div data-pencil-id="fj6pO" class="flex w-full gap-[var(--space-4)]">
            <SkeletonBlock />
            <SkeletonBlock />
            <SkeletonBlock />
        </div>
    }
}

/// The stages of a research run, one row each.
#[component]
fn Stages(stages: Vec<StageView>) -> impl IntoView {
    let rows = stages
        .into_iter()
        .map(|stage| view! { <StageRow stage /> })
        .collect_view();
    view! {
        <ol data-pencil-id="XIwPM" class="flex w-[560px] max-w-full flex-col gap-[var(--space-2)]">
            {rows}
        </ol>
    }
}

#[component]
fn StageRow(stage: StageView) -> impl IntoView {
    let (frame, state_icon, state_class, label_class) = match stage.state.as_str() {
        "done" => (
            "bg-[var(--bg-raised)] border-[color:var(--border)]",
            IconName::CircleCheck,
            "text-[color:var(--success)]",
            "text-[color:var(--text-primary)]",
        ),
        "running" => (
            "bg-[var(--accent-soft)] border-[color:var(--accent-border)]",
            IconName::LoaderCircle,
            "animate-spin text-[color:var(--accent-hover)]",
            "text-[color:var(--text-primary)]",
        ),
        "failed" => (
            "bg-[var(--bg-raised)] border-[color:var(--border)]",
            IconName::CircleAlert,
            "text-[color:var(--warning)]",
            "text-[color:var(--text-primary)]",
        ),
        _ => (
            "bg-[var(--bg-raised)] border-[color:var(--border)]",
            IconName::CircleDashed,
            "text-[color:var(--text-muted)]",
            "text-[color:var(--text-muted)]",
        ),
    };
    let icon = match stage.kind.as_str() {
        "web_search" => IconName::Globe,
        "youtube" => IconName::Youtube,
        "scoring" => IconName::Sparkles,
        _ => IconName::ListChecks,
    };
    let state_label = match stage.state.as_str() {
        "done" => "Selesai",
        "running" => "Berjalan",
        "failed" => "Dilewati",
        _ => "Menunggu",
    };
    view! {
        <li class=format!(
            "flex w-full items-center gap-[var(--space-3)] px-[14px] py-[10px] rounded-[var(--radius-sm)] border {frame}",
        )>
            <span class=format!("flex shrink-0 {state_class}") title=state_label>
                <Icon name=state_icon size=16 />
            </span>
            <span class="sr-only">{state_label}</span>
            <Icon name=icon size=14 class="shrink-0 text-[color:var(--text-muted)]" />
            <span class=format!("min-w-0 flex-1 text-[length:var(--text-sm)] {label_class}")>
                {stage.label}
            </span>
            <span class="text-right text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                {stage.meta}
            </span>
        </li>
    }
}

/// The gate after it was answered, or after research failed.
#[component]
fn Ended(id: i64, tone: AlertTone, title: &'static str, description: String) -> impl IntoView {
    view! {
        <Alert tone title description />
        <A
            href=production_path(id)
            attr:class="text-[length:var(--text-sm)] text-[color:var(--accent-hover)] hover:text-[color:var(--text-primary)]"
        >
            "Lihat Produksi"
        </A>
    }
}

/// S2-02: the proposed Ideas, highest score first, and the gate's answers.
#[component]
fn Choose(gate: IdeaGateView, version: RwSignal<u32>) -> impl IntoView {
    let id = gate.id;
    let answer = ServerAction::<AnswerIdeaGate>::new();
    let busy = answer.pending();
    let toast = RwSignal::new(None::<String>);
    // Which panel is open: guidance for another run, or the reject-all check.
    let guiding = RwSignal::new(false);
    let confirming_reject = RwSignal::new(false);
    let guidance = RwSignal::new(String::new());
    // The Idea being reworded, if any.
    let editing = RwSignal::new(None::<i64>);
    let title_error = RwSignal::new(None::<String>);
    let send = move |what: IdeaAnswer| {
        answer.dispatch(AnswerIdeaGate { id, answer: what });
    };
    Effect::new(move |_| {
        let Some(outcome) = answer.value().get() else {
            return;
        };
        match outcome {
            Ok(IdeaAnswerOutcome::Done) => {
                editing.set(None);
                version.update(|v| *v += 1);
            }
            Ok(IdeaAnswerOutcome::TitleMissing) => {
                title_error.set(Some("Tulis judul Idea.".into()));
            }
            Ok(IdeaAnswerOutcome::NotWaiting | IdeaAnswerOutcome::IdeaNotFound) => {
                toast.set(Some(
                    "Idea Gate sudah berubah. Halaman dimuat ulang.".into(),
                ));
                version.update(|v| *v += 1);
            }
            Ok(IdeaAnswerOutcome::NotFound) => {
                toast.set(Some("Produksi ini sudah tidak ada.".into()));
            }
            Err(_) => toast.set(Some("Terjadi kesalahan di server. Coba lagi.".into())),
        }
    });

    let count = gate.ideas.len();
    let title = format!(
        "{count} Idea dari riset {}",
        gate.researched_at.clone().unwrap_or_default()
    );
    let mut description = "Diurutkan dari skor tertinggi.".to_owned();
    if gate.discarded > 0 {
        description.push_str(&format!(
            " {} Idea dibuang karena Novelty di bawah {}.",
            gate.discarded, gate.novelty_threshold
        ));
    }
    if let Some(guidance) = &gate.guidance {
        description.push_str(&format!(" Arahan: {guidance}."));
    }
    let cards = gate
        .ideas
        .iter()
        .enumerate()
        .map(|(index, idea)| {
            view! { <Card idea=idea.clone() highlighted=index == 0 editing title_error busy send /> }
        })
        .collect::<Vec<_>>();
    let empty = (count == 0).then(|| {
        view! {
            <Alert
                tone=AlertTone::Warning
                title="Tidak ada Idea yang lolos"
                description="Semua Idea terlalu mirip video lama Niche ini. Riset ulang dengan arahan lain."
            />
        }
    });
    let niche_href = format!("/niche/{}", gate.niche_id);

    view! {
        <div data-pencil-id="hrNgF" class="flex w-full items-center gap-[var(--space-4)]">
            <div class="flex min-w-0 flex-1 flex-col gap-[4px]">
                <h2 class="text-[20px] font-light text-[color:var(--text-primary)]">{title}</h2>
                <p class="text-[length:var(--text-sm)] text-[color:var(--text-secondary)]">
                    {description}
                </p>
            </div>
            <Button
                kind=ButtonKind::Secondary
                icon=IconName::RefreshCw
                disabled=busy
                on:click=move |_| {
                    confirming_reject.set(false);
                    guiding.update(|open| *open = !*open);
                }
            >
                "Riset ulang dengan arahan"
            </Button>
            <Button
                kind=ButtonKind::Ghost
                disabled=busy
                on:click=move |_| {
                    guiding.set(false);
                    confirming_reject.update(|open| *open = !*open);
                }
            >
                "Tolak semua"
            </Button>
        </div>
        <Show when=move || guiding.get()>
            <form
                class="flex w-full flex-col gap-[var(--space-3)] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border-strong)]"
                on:submit=move |ev| {
                    ev.prevent_default();
                    send(IdeaAnswer::ResearchAgain {
                        guidance: guidance.get_untracked(),
                    });
                }
            >
                <Textarea
                    label="Arahan untuk riset berikutnya (opsional)"
                    name="guidance"
                    value=guidance
                    placeholder="Mis. lebih ke legenda kota Jakarta, hindari kisah rumah sakit."
                />
                <p class="text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                    "Kelima Idea ini ditolak dan tidak akan diusulkan lagi."
                </p>
                <div class="flex justify-end gap-[var(--space-2)]">
                    <Button kind=ButtonKind::Ghost on:click=move |_| guiding.set(false)>
                        "Batal"
                    </Button>
                    <Button button_type="submit" icon=IconName::RefreshCw disabled=busy>
                        "Riset ulang"
                    </Button>
                </div>
            </form>
        </Show>
        <Show when=move || confirming_reject.get()>
            <Alert
                tone=AlertTone::Danger
                title="Tolak semua Idea?"
                description="Produksi ini dihentikan di Idea Gate. Untuk Idea lain, pakai Riset ulang."
            >
                <Button
                    kind=ButtonKind::Danger
                    size=ButtonSize::Sm
                    disabled=busy
                    on:click=move |_| send(IdeaAnswer::RejectAll)
                >
                    "Tolak & hentikan"
                </Button>
            </Alert>
        </Show>
        {empty}
        <div data-pencil-id="mMJdF" class="grid w-full grid-cols-1 gap-[var(--space-4)] xl:grid-cols-2">
            {cards}
            <aside
                data-pencil-id="MV9PQ"
                class="flex flex-col items-start gap-[var(--space-3)] p-[20px] rounded-[var(--radius-lg)] border border-[color:var(--border-strong)]"
            >
                <span class="inline-flex items-center gap-[6px] px-[10px] py-[4px] rounded-[var(--radius-pill)] bg-[var(--accent-soft)] text-[length:var(--text-xs)] font-medium text-[color:var(--accent-hover)]">
                    <span class="size-[6px] rounded-[var(--radius-pill)] bg-[var(--accent-hover)]"></span>
                    "Autopilot"
                </span>
                <h3 class="text-[15px] font-medium text-[color:var(--text-primary)]">
                    "Biarkan Idea Gate berjalan sendiri"
                </h3>
                <p class="text-[length:var(--text-sm)] leading-[1.5] text-[color:var(--text-secondary)]">
                    "Saat Autopilot aktif, Idea dengan skor tertinggi dipilih otomatis dan Anda hanya menerima notifikasi."
                </p>
                <a
                    href=niche_href
                    class="px-[14px] py-[6px] rounded-[var(--radius-pill)] text-[length:var(--text-sm)] font-medium text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)]"
                >
                    "Atur Review Gate →"
                </a>
            </aside>
        </div>
        <ToastHost message=toast />
    }
}

/// One Idea with its actions, or the form that rewords it.
#[component]
fn Card<F>(
    idea: IdeaView,
    highlighted: bool,
    editing: RwSignal<Option<i64>>,
    title_error: RwSignal<Option<String>>,
    busy: Memo<bool>,
    send: F,
) -> impl IntoView
where
    F: Fn(IdeaAnswer) + Copy + Send + Sync + 'static,
{
    let idea_id = idea.id;
    let title = RwSignal::new(idea.title.clone());
    let angle = RwSignal::new(idea.angle.clone());
    let reset = (idea.title.clone(), idea.angle.clone());
    let reset = StoredValue::new(reset);
    let is_editing = move || editing.get() == Some(idea_id);
    view! {
        <IdeaCard idea highlighted>
            <Show
                when=is_editing
                fallback=move || {
                    view! {
                        <div class="flex w-full items-center justify-end gap-[var(--space-2)]">
                            <Button
                                kind=ButtonKind::Ghost
                                size=ButtonSize::Sm
                                disabled=busy
                                on:click=move |_| {
                                    title_error.set(None);
                                    editing.set(Some(idea_id));
                                }
                            >
                                "Edit"
                            </Button>
                            <Button
                                size=ButtonSize::Sm
                                disabled=busy
                                on:click=move |_| send(IdeaAnswer::Choose { idea: idea_id })
                            >
                                "Pilih Ide Ini"
                            </Button>
                        </div>
                    }
                }
            >
                <form
                    class="flex w-full flex-col gap-[var(--space-3)]"
                    on:submit=move |ev| {
                        ev.prevent_default();
                        title_error.set(None);
                        send(IdeaAnswer::Edit {
                            idea: idea_id,
                            title: title.get_untracked(),
                            angle: angle.get_untracked(),
                        });
                    }
                >
                    <Input label="Judul Idea" name="idea_title" value=title error=title_error />
                    <Textarea label="Sudut cerita" name="idea_angle" value=angle />
                    <div class="flex justify-end gap-[var(--space-2)]">
                        <Button
                            kind=ButtonKind::Ghost
                            size=ButtonSize::Sm
                            on:click=move |_| {
                                let (old_title, old_angle) = reset.get_value();
                                title.set(old_title);
                                angle.set(old_angle);
                                editing.set(None);
                            }
                        >
                            "Batal"
                        </Button>
                        <Button button_type="submit" size=ButtonSize::Sm disabled=busy>
                            "Simpan"
                        </Button>
                    </div>
                </form>
            </Show>
        </IdeaCard>
    }
}
