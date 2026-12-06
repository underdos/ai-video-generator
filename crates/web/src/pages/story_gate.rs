use std::time::Duration;

use leptos::ev::DragEvent;
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::components::A;
use leptos_router::hooks::{use_navigate, use_params_map};

use crate::components::{
    Alert, AlertTone, Badge, BadgeTone, Button, ButtonKind, Chip, EyebrowTag, Icon, IconName,
    LineRow, SceneCard, SkeletonBlock, Textarea, ToastHost, TopBar,
};
use crate::productions::{PRODUCTIONS_PATH, production_path};
use crate::story_gate::{
    AnswerStoryGate, CastView, CharacterKind, CheckTone, CheckView, GateStateView, LineEditForm,
    SceneEditForm, StoryAnswer, StoryAnswerOutcome, StoryGateView, clock, load_story_gate, seconds,
    word_count,
};

/// How often the page looks again while the writer is busy.
const POLL_EVERY: Duration = Duration::from_secs(2);

/// `/produksi/:id/story` · S1-11 Story Gate · Review (`gycBB`) and, while a
/// revision runs, S1-12 Story Gate · Revisi Berjalan (`YdxI8`). A Story with
/// Characters adds the Cast panel (S3-02 · Dialog Multi-Character, `TrwIz`).
#[component]
pub fn StoryGate() -> impl IntoView {
    let params = use_params_map();
    let id = move || params.with(|p| p.get("id").and_then(|id| id.parse::<i64>().ok()));
    // Bumped to load the Story again (after an answer, or while revising).
    let version = RwSignal::new(0u32);
    let story = Resource::new(
        move || (id(), version.get()),
        |(id, _)| async move {
            match id {
                Some(id) => load_story_gate(id).await,
                None => Ok(None),
            }
        },
    );
    view! {
        <Title text="Story Gate · AI Video Studio" />
        <Transition fallback=|| view! { <TopBar crumbs=vec!["Produksi"] title="Story Gate" /> }>
            {move || Suspend::new(async move {
                match story.await {
                    Ok(Some(story)) => view! { <Gate story version /> }.into_any(),
                    Ok(None) => view! { <NoStory id=id() /> }.into_any(),
                    Err(_) => {
                        view! {
                            <TopBar crumbs=vec!["Produksi"] title="Story Gate" />
                            <main class="flex-1 p-[var(--space-6)]">
                                <Alert
                                    tone=AlertTone::Danger
                                    title="Story belum bisa dimuat"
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

/// No such Production, or the writer has not written its Story yet.
#[component]
fn NoStory(id: Option<i64>) -> impl IntoView {
    let back = id.map_or_else(|| PRODUCTIONS_PATH.to_owned(), production_path);
    view! {
        <TopBar crumbs=vec!["Produksi", "Story Gate"] title="Story Gate" />
        <main class="flex flex-1 flex-col items-start gap-[var(--space-4)] p-[var(--space-6)] text-[color:var(--text-secondary)]">
            <p>"Belum ada Story untuk Produksi ini."</p>
            <A
                href=back
                attr:class="text-[color:var(--accent-hover)] hover:text-[color:var(--text-primary)]"
            >
                "Kembali ke Produksi"
            </A>
        </main>
    }
}

/// One Scene as the Operator edits it.
#[derive(Clone)]
struct EditableScene {
    id: i64,
    heading: String,
    description: RwSignal<String>,
    lines: Vec<EditableLine>,
}

#[derive(Clone)]
struct EditableLine {
    id: i64,
    character: String,
    kind: CharacterKind,
    text: RwSignal<String>,
    delivery: RwSignal<String>,
}

#[component]
fn Gate(story: StoryGateView, version: RwSignal<u32>) -> impl IntoView {
    let id = story.id;
    let ms_per_word = story.ms_per_word;
    let state = story.state.clone();
    let waiting = state == GateStateView::Waiting;
    let busy = matches!(
        state,
        GateStateView::Revising { .. } | GateStateView::Writing
    );
    // Keep looking while the writer works; each load renders a new Gate.
    if busy {
        Effect::new(move |_| {
            set_timeout(move || version.update(|v| *v += 1), POLL_EVERY);
        });
    }

    let scenes = RwSignal::new(
        story
            .scenes
            .iter()
            .map(|scene| EditableScene {
                id: scene.id,
                heading: scene.heading.clone(),
                description: RwSignal::new(scene.visual_description.clone()),
                lines: scene
                    .lines
                    .iter()
                    .map(|line| EditableLine {
                        id: line.id,
                        character: line.character.clone(),
                        kind: line.kind,
                        text: RwSignal::new(line.text.clone()),
                        delivery: RwSignal::new(line.delivery.clone()),
                    })
                    .collect(),
            })
            .collect::<Vec<_>>(),
    );
    // Words, and each Scene's start and end, as the Operator edits.
    let words = Memo::new(move |_| {
        scenes.with(|scenes| {
            scenes
                .iter()
                .flat_map(|scene| &scene.lines)
                .map(|line| line.text.with(|text| word_count(text)))
                .sum::<u32>()
        })
    });
    let timings = Memo::new(move |_| {
        let mut at = 0u32;
        scenes.with(|scenes| {
            scenes
                .iter()
                .map(|scene| {
                    let start = at;
                    at += scene
                        .lines
                        .iter()
                        .map(|line| line.text.with(|text| word_count(text)) * ms_per_word)
                        .sum::<u32>();
                    (scene.id, start, at)
                })
                .collect::<Vec<_>>()
        })
    });

    let answer = ServerAction::<AnswerStoryGate>::new();
    let editable = Signal::derive(move || waiting && !answer.pending().get());
    let toast = RwSignal::new(None::<String>);
    let feedback = RwSignal::new(match &state {
        GateStateView::Revising { feedback, .. } => feedback.clone(),
        _ => String::new(),
    });
    let feedback_error = RwSignal::new(None::<String>);
    // What was asked last, to act on its outcome.
    let asked = RwSignal::new(None::<StoryAnswer>);
    let send = move |what: StoryAnswer| {
        asked.set(Some(what.clone()));
        answer.dispatch(AnswerStoryGate { id, answer: what });
    };
    let save_edits = move || {
        let edit = scenes.with_untracked(|scenes| {
            scenes
                .iter()
                .map(|scene| SceneEditForm {
                    id: scene.id,
                    visual_description: scene.description.get_untracked(),
                    lines: scene
                        .lines
                        .iter()
                        .map(|line| LineEditForm {
                            id: line.id,
                            text: line.text.get_untracked(),
                            delivery: line.delivery.get_untracked(),
                        })
                        .collect(),
                })
                .collect()
        });
        send(StoryAnswer::Edit { scenes: edit });
    };
    let navigate = use_navigate();
    Effect::new(move |_| {
        let Some(result) = answer.value().get() else {
            return;
        };
        let what = asked.get_untracked();
        match (result, what) {
            (Err(_), _) => toast.set(Some("Terjadi kesalahan di server. Coba lagi.".into())),
            (Ok(StoryAnswerOutcome::Done), Some(StoryAnswer::Edit { .. })) => {
                toast.set(Some("Perubahan Story disimpan".into()));
            }
            (Ok(StoryAnswerOutcome::Done), Some(StoryAnswer::Approve | StoryAnswer::Reject)) => {
                navigate(&production_path(id), Default::default());
            }
            (Ok(StoryAnswerOutcome::Done), _) => version.update(|v| *v += 1),
            (Ok(StoryAnswerOutcome::FeedbackMissing), _) => {
                feedback_error.set(Some("Tulis dulu apa yang perlu diubah.".into()));
            }
            (Ok(StoryAnswerOutcome::EmptyText), _) => {
                toast.set(Some("Line dan deskripsi Scene tidak boleh kosong.".into()));
            }
            (Ok(_), _) => {
                // The gate moved on meanwhile: show it as it is now.
                version.update(|v| *v += 1);
            }
        }
    });

    let dragging = RwSignal::new(None::<i64>);
    // A Scene becomes draggable only from its handle, so text stays selectable.
    let armed = RwSignal::new(None::<i64>);
    let position = move |scene: i64| scenes.with(|all| all.iter().position(|s| s.id == scene));
    let move_to = move |scene: i64, to: usize| {
        let moved = scenes.try_update(|all| {
            let Some(from) = all.iter().position(|s| s.id == scene) else {
                return false;
            };
            let to = to.min(all.len() - 1);
            if from == to {
                return false;
            }
            let row = all.remove(from);
            all.insert(to, row);
            true
        });
        if moved == Some(true) {
            save_edits();
        }
    };

    let scene_view = move |scene: EditableScene| {
        let scene_id = scene.id;
        let number = Signal::derive(move || position(scene_id).map_or(0, |index| index + 1));
        let timing = Signal::derive(move || {
            timings.with(|timings| {
                timings
                    .iter()
                    .find(|(id, _, _)| *id == scene_id)
                    .map(|(_, start, end)| format!("{} – {}", clock(*start), clock(*end)))
                    .unwrap_or_default()
            })
        });
        let on_change = Callback::new(move |()| save_edits());
        let on_move = Callback::new(move |step: i32| {
            if let Some(index) = position(scene_id) {
                let to = if step < 0 {
                    index.saturating_sub(1)
                } else {
                    index + 1
                };
                move_to(scene_id, to);
            }
        });
        let lines = scene
            .lines
            .iter()
            .enumerate()
            .map(|(index, line)| {
                let text = line.text;
                let duration = Signal::derive(move || {
                    seconds(text.with(|text| word_count(text)) * ms_per_word)
                });
                let label =
                    Signal::derive(move || format!("Line {} Scene {}", index + 1, number.get()));
                view! {
                    <LineRow
                        character=line.character.clone()
                        character_icon=character_icon(line.kind)
                        accent=line.kind == CharacterKind::Recurring
                        text
                        duration
                        label
                        editable
                        on_change
                        delivery=line.delivery
                    />
                }
            })
            .collect_view();
        view! {
            <li
                draggable=move || (armed.get() == Some(scene_id)).to_string()
                on:dragstart=move |ev: DragEvent| {
                    dragging.set(Some(scene_id));
                    // Firefox only starts a drag that carries data.
                    if let Some(transfer) = ev.data_transfer() {
                        let _ = transfer.set_data("text/plain", &scene_id.to_string());
                    }
                }
                on:dragend=move |_| {
                    dragging.set(None);
                    armed.set(None);
                }
                on:dragover=move |ev: DragEvent| ev.prevent_default()
                on:drop=move |ev: DragEvent| {
                    ev.prevent_default();
                    if let (Some(dragged), Some(to)) = (dragging.get(), position(scene_id)) {
                        move_to(dragged, to);
                    }
                    dragging.set(None);
                    armed.set(None);
                }
                // Pressing the drag handle arms the Scene for dragging.
                on:mousedown=move |ev| {
                    let on_handle = event_target_is_handle(&ev);
                    if on_handle && editable.get_untracked() {
                        armed.set(Some(scene_id));
                    }
                }
                class=move || if dragging.get() == Some(scene_id) { "opacity-60" } else { "" }
            >
                <SceneCard
                    number
                    title=scene.heading.clone()
                    timing
                    description=scene.description
                    editable
                    highlighted=Signal::derive(move || dragging.get() == Some(scene_id))
                    on_change
                    on_move
                >
                    {lines}
                </SceneCard>
            </li>
        }
    };

    let crumb: String = story.idea.chars().take(40).collect();
    let scene_count = story.scenes.len();
    let word_budget = story.word_budget;
    let target = clock(story.target_seconds * 1000);
    let ratio_icon = if story.aspect_ratio == "16:9" {
        IconName::Monitor
    } else {
        IconName::Smartphone
    };
    let has_characters = story
        .cast
        .iter()
        .any(|member| member.kind != CharacterKind::Narrator);
    // A Narrator-only Story names its voice; a dialogue counts its voices.
    let voices_label = if has_characters {
        format!("{} suara", story.voices)
    } else {
        story
            .narrator
            .clone()
            .map_or_else(|| "Narator".to_owned(), |name| format!("Narator: {name}"))
    };
    let meta = view! {
        <Chip label=story.aspect_ratio.clone() icon=ratio_icon />
        {move || {
            let duration = format!("≈ {} dari {target}", clock(words.get() * ms_per_word));
            view! {
                <Chip label=duration icon=IconName::Timer />
                <Chip label=format!("{} / {word_budget} kata", words.get()) icon=IconName::Text />
            }
        }}
        <Chip label=format!("{scene_count} Scene") icon=IconName::Film />
        <Chip label=voices_label icon=IconName::Mic />
    };
    let screen = match (busy, has_characters) {
        (true, _) => "YdxI8",
        (false, true) => "TrwIz",
        (false, false) => "gycBB",
    };
    let eyebrow = if story.dry_run {
        "Idea · ditulis manual · Dry Run"
    } else {
        "Idea · ditulis manual"
    };

    let story_column = match &state {
        GateStateView::Revising { feedback, .. } => {
            let cancel = move |_| send(StoryAnswer::CancelRevision);
            view! {
                <Alert
                    tone=AlertTone::Info
                    icon=IconName::WandSparkles
                    title="Feedback terkirim"
                    description=format!("“{feedback}”")
                >
                    <button
                        type="button"
                        class="cursor-pointer hover:underline"
                        on:click=cancel
                    >
                        "Batalkan"
                    </button>
                </Alert>
                <div role="status" aria-label="Story sedang direvisi" class="flex w-full flex-col gap-[var(--space-4)]">
                    <SkeletonBlock />
                    <SkeletonBlock />
                    <SkeletonBlock />
                </div>
            }
            .into_any()
        }
        _ => view! {
            <ol aria-label="Scene" class="flex w-full flex-col gap-[var(--space-4)]">
                <For each=move || scenes.get() key=|scene| scene.id children=scene_view />
            </ol>
        }
        .into_any(),
    };

    // Type-erased parts keep the view type shallow enough for the compiler.
    let head = view! {
        <header class="flex w-full flex-col gap-[10px] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] bg-gradient-story-head border border-[color:var(--border)]">
            <EyebrowTag icon=IconName::Lightbulb label=eyebrow />
            <h2 class="text-[26px] font-light text-[color:var(--text-primary)]">
                {story.title.clone()}
            </h2>
            <div class="flex flex-wrap gap-[var(--space-2)]">{meta}</div>
        </header>
    }
    .into_any();
    let decision = view! {
        <Decision
            state=state.clone()
            pending=answer.pending().into()
            feedback
            feedback_error=feedback_error.into()
            on_approve=Callback::new(move |()| send(StoryAnswer::Approve))
            on_reject=Callback::new(move |()| send(StoryAnswer::Reject))
            on_revise=Callback::new(move |()| {
                feedback_error.set(None);
                send(StoryAnswer::Revise {
                    feedback: feedback.get_untracked(),
                });
            })
            id
        />
    }
    .into_any();
    let cast = has_characters
        .then(|| view! { <Cast cast=story.cast.clone() voices=story.voices /> }.into_any());
    let checks = view! {
        <Checks
            words=words.into()
            word_budget
            story_template=story.story_template.clone()
            content_rules=story.content_rules.clone()
            factual_claims=story.factual_claims.clone()
        />
    }
    .into_any();
    let cost = format!("{} / {}", story.spent, story.video_budget);

    view! {
        <div data-pencil-id=screen class="flex min-h-0 flex-1 flex-col">
            <TopBar crumbs=vec!["Produksi".to_owned(), crumb] title="Story Gate" />
            <main class="flex flex-1 flex-col gap-[var(--space-5)] overflow-y-auto p-[var(--space-6)]">
                <PipelineStrip state=state.clone() />
                <div class="flex w-full items-start gap-[var(--space-5)]">
                    <section aria-label="Story" class="flex min-w-0 flex-1 flex-col gap-[var(--space-4)]">
                        {head}
                        {story_column}
                    </section>
                    <aside class="flex w-[360px] shrink-0 flex-col gap-[var(--space-4)]">
                        {decision}
                        {cast}
                        {checks}
                        <div class="flex w-full justify-between px-[var(--space-1)] text-[length:var(--text-xs)]">
                            <span class="text-[color:var(--text-muted)]">"Biaya sejauh ini"</span>
                            <span class="font-[family-name:var(--font-mono)] text-[color:var(--text-secondary)]">
                                {cost}
                            </span>
                        </div>
                    </aside>
                </div>
            </main>
            <ToastHost message=toast />
        </div>
    }
    .into_any()
}

/// Whether a pointer event started on a Scene's drag handle.
fn event_target_is_handle(ev: &leptos::ev::MouseEvent) -> bool {
    use leptos::wasm_bindgen::JsCast;

    ev.target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .and_then(|element| element.closest("[data-pencil-id=\"BPl4T\"]").ok().flatten())
        .is_some()
}

/// The gate panel's decision card.
#[component]
fn Decision(
    state: GateStateView,
    pending: Signal<bool>,
    feedback: RwSignal<String>,
    feedback_error: Signal<Option<String>>,
    on_approve: Callback<()>,
    on_reject: Callback<()>,
    on_revise: Callback<()>,
    id: i64,
) -> impl IntoView {
    let (border, tone, badge, title, description) = match &state {
        GateStateView::Waiting => (
            "border-[color:var(--warning)]",
            BadgeTone::Warning,
            "Menunggu review Anda".to_owned(),
            "Setujui Story ini?",
            "Setelah disetujui, semua Line langsung disuarakan. Edit teks langsung di Scene, atau minta revisi.",
        ),
        GateStateView::Revising { revision, .. } => (
            "border-[color:var(--info)]",
            BadgeTone::Info,
            format!("Revisi #{revision} berjalan"),
            "Merevisi Story…",
            "Claude menulis ulang berdasarkan feedback Anda. Biasanya < 30 detik. Halaman ini diperbarui otomatis saat siap.",
        ),
        GateStateView::Writing => (
            "border-[color:var(--info)]",
            BadgeTone::Info,
            "Menulis".to_owned(),
            "Menulis Story…",
            "Story sedang ditulis dan diperiksa. Halaman ini diperbarui otomatis saat siap.",
        ),
        GateStateView::Approved => (
            "border-[color:var(--success)]",
            BadgeTone::Success,
            "Disetujui".to_owned(),
            "Story disetujui",
            "Produksi sudah lanjut ke Suara.",
        ),
        GateStateView::Rejected => (
            "border-[color:var(--danger)]",
            BadgeTone::Danger,
            "Ditolak".to_owned(),
            "Story ditolak",
            "Produksi dihentikan tanpa biaya tambahan.",
        ),
        GateStateView::Failed => (
            "border-[color:var(--danger)]",
            BadgeTone::Danger,
            "Gagal".to_owned(),
            "Story gagal ditulis",
            "Lihat halaman Produksi untuk penyebabnya.",
        ),
    };
    let answerable = matches!(
        state,
        GateStateView::Waiting | GateStateView::Revising { .. }
    );
    let waiting = state == GateStateView::Waiting;
    let locked = Signal::derive(move || !waiting || pending.get());
    let actions = if answerable {
        view! {
            <Button
                class="w-full"
                icon=IconName::Check
                disabled=locked
                on:click=move |_| on_approve.run(())
            >
                "Setujui & lanjut ke Suara"
            </Button>
            <div class="h-px w-full bg-[var(--border)]"></div>
            <Textarea
                label="Minta revisi"
                name="revision-feedback"
                value=feedback
                placeholder="Contoh: Hook-nya kurang nendang, buka dengan suara notifikasi."
                error=feedback_error
            />
            <div class="flex w-full gap-[var(--space-2)]">
                <Button
                    kind=ButtonKind::Secondary
                    class="flex-1"
                    icon=IconName::WandSparkles
                    disabled=locked
                    on:click=move |_| on_revise.run(())
                >
                    "Minta Revisi"
                </Button>
                <Button
                    kind=ButtonKind::Danger
                    disabled=locked
                    on:click=move |_| on_reject.run(())
                >
                    "Tolak"
                </Button>
            </div>
        }
        .into_any()
    } else {
        view! {
            <A
                href=production_path(id)
                attr:class="text-[length:var(--text-sm)] text-[color:var(--accent-hover)] hover:text-[color:var(--text-primary)]"
            >
                "Lihat Produksi"
            </A>
        }
        .into_any()
    };
    view! {
        <section
            aria-label="Keputusan Story Gate"
            class=format!(
                "flex w-full flex-col items-start gap-[14px] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border {border}",
            )
        >
            <Badge tone label=badge />
            <h2 class="text-[18px] font-normal text-[color:var(--text-primary)]">{title}</h2>
            <p class="text-[length:var(--text-sm)] leading-[1.5] text-[color:var(--text-secondary)]">
                {description}
            </p>
            {actions}
        </section>
    }
}

/// The chip icon of a Line's Character (or the Narrator).
fn character_icon(kind: CharacterKind) -> IconName {
    match kind {
        CharacterKind::Narrator => IconName::Mic,
        CharacterKind::Recurring => IconName::Sparkles,
        CharacterKind::New => IconName::User,
    }
}

/// S3-02 `O3b0p` · the Cast panel: who speaks the Story and with which voice.
#[component]
fn Cast(cast: Vec<CastView>, voices: u32) -> impl IntoView {
    let rows = cast
        .into_iter()
        .map(|member| {
            let (role, avatar, icon_class) = match member.kind {
                CharacterKind::Recurring => (
                    "Recurring Character",
                    "flex size-[32px] shrink-0 items-center justify-center rounded-[var(--radius-sm)] bg-[var(--accent-soft)] border border-[color:var(--accent-border)]",
                    "text-[color:var(--accent-hover)]",
                ),
                CharacterKind::New => (
                    "Character baru · Story ini",
                    "flex size-[32px] shrink-0 items-center justify-center rounded-[var(--radius-sm)] bg-[var(--surface-3)] border border-[color:var(--border)]",
                    "text-[color:var(--text-secondary)]",
                ),
                CharacterKind::Narrator => (
                    "Voice-over",
                    "flex size-[32px] shrink-0 items-center justify-center rounded-[var(--radius-sm)] bg-[var(--surface-3)] border border-[color:var(--border)]",
                    "text-[color:var(--text-secondary)]",
                ),
            };
            let voice = member.voice.unwrap_or_else(|| "Bawaan".to_owned());
            view! {
                <li class="flex w-full items-center gap-[10px] py-[6px]">
                    <span class=avatar>
                        <Icon name=character_icon(member.kind) size=14 class=icon_class />
                    </span>
                    <span class="flex min-w-0 flex-1 flex-col gap-[1px]">
                        <span class="text-[length:var(--text-sm)] font-medium text-[color:var(--text-primary)]">
                            {member.name}
                        </span>
                        <span class="text-[length:var(--text-2xs)] text-[color:var(--text-muted)]">
                            {role}
                        </span>
                    </span>
                    <Chip label=voice icon=IconName::AudioLines />
                </li>
            }
        })
        .collect_view();
    view! {
        <section
            data-pencil-id="O3b0p"
            aria-labelledby="cast-title"
            class="flex w-full flex-col gap-[10px] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
        >
            <div class="flex w-full items-center justify-between">
                <h2
                    id="cast-title"
                    class="text-[length:var(--text-body)] font-medium text-[color:var(--text-primary)]"
                >
                    "Pemeran"
                </h2>
                <span class="text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                    {format!("{voices} suara")}
                </span>
            </div>
            <ul class="flex flex-col">{rows}</ul>
            <p class="text-[length:var(--text-2xs)] leading-[1.5] text-[color:var(--text-muted)]">
                "Character tanpa lip-sync. Character baru mendapat Character Reference sebelum Storyboard."
            </p>
        </section>
    }
}

/// The gate panel's automatic checks.
#[component]
fn Checks(
    words: Signal<u32>,
    word_budget: u32,
    story_template: CheckView,
    content_rules: CheckView,
    factual_claims: CheckView,
) -> impl IntoView {
    let word_check = Signal::derive(move || {
        let words = words.get();
        // Within ±10% of the budget.
        let passed = words.abs_diff(word_budget) * 10 <= word_budget;
        CheckView {
            tone: if passed {
                CheckTone::Passed
            } else {
                CheckTone::Warning
            },
            value: format!("{words} / {word_budget} kata"),
            details: Vec::new(),
        }
    });
    view! {
        <section
            aria-labelledby="checks-title"
            class="flex w-full flex-col gap-[var(--space-3)] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
        >
            <h2
                id="checks-title"
                class="text-[length:var(--text-body)] font-medium text-[color:var(--text-primary)]"
            >
                "Pemeriksaan otomatis"
            </h2>
            <ul class="flex flex-col gap-[var(--space-3)]">
                {move || view! { <CheckRow label="Word Budget" check=word_check.get() /> }}
                <CheckRow label="Story Template" check=story_template />
                <CheckRow label="Content Rules" check=content_rules />
                <CheckRow label="Klaim faktual" check=factual_claims />
            </ul>
        </section>
    }
}

#[component]
fn CheckRow(label: &'static str, check: CheckView) -> impl IntoView {
    let (icon, icon_class, state) = match check.tone {
        CheckTone::Passed => (
            IconName::CircleCheck,
            "text-[color:var(--success)]",
            "lolos",
        ),
        CheckTone::Warning => (
            IconName::CircleAlert,
            "text-[color:var(--warning)]",
            "perlu dicek",
        ),
        CheckTone::Neutral => (
            IconName::CircleMinus,
            "text-[color:var(--text-muted)]",
            "tidak ada",
        ),
        CheckTone::Pending => (
            IconName::CircleDashed,
            "text-[color:var(--text-muted)]",
            "belum",
        ),
    };
    let details = check
        .details
        .into_iter()
        .map(|detail| view! { <li>{detail}</li> })
        .collect_view();
    view! {
        <li class="flex w-full flex-col gap-[var(--space-1)]">
            <div class="flex w-full items-center gap-[10px]">
                <span class="flex" role="img" aria-label=state>
                    <Icon name=icon size=16 class=icon_class />
                </span>
                <span class="flex-1 text-[length:var(--text-sm)] text-[color:var(--text-primary)]">
                    {label}
                </span>
                <span class="text-right text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                    {check.value}
                </span>
            </div>
            <ul class="flex flex-col gap-[2px] pl-[26px] text-[length:var(--text-xs)] leading-[1.45] text-[color:var(--warning)] empty:hidden">
                {details}
            </ul>
        </li>
    }
}

/// The pipeline at a glance (`fwUtQ`): Idea done, the Story at its gate,
/// the rest still to come.
#[component]
fn PipelineStrip(state: GateStateView) -> impl IntoView {
    let story_done = state == GateStateView::Approved;
    let steps = [
        ("Idea", "done"),
        ("Story", if story_done { "done" } else { "gate" }),
        ("Suara", "pending"),
        ("Storyboard", "pending"),
        ("Visual", "pending"),
        ("Musik", "pending"),
        ("Final Video", "pending"),
    ];
    let last = steps.len() - 1;
    let items = steps
        .into_iter()
        .enumerate()
        .map(|(index, (label, step))| {
            let (marker, icon, icon_class, label_class) = match step {
                "done" => (
                    "bg-[var(--success-soft)] border-[color:var(--success)]",
                    IconName::Check,
                    "text-[color:var(--success)]",
                    "text-[color:var(--text-primary)]",
                ),
                "gate" => (
                    "bg-[var(--warning-soft)] border-[color:var(--warning)]",
                    IconName::Hand,
                    "text-[color:var(--warning)]",
                    "font-semibold text-[color:var(--text-primary)]",
                ),
                _ => (
                    "bg-[var(--surface-2)] border-[color:var(--border-strong)]",
                    IconName::CircleDashed,
                    "text-[color:var(--text-muted)]",
                    "text-[color:var(--text-muted)]",
                ),
            };
            let link = if step == "done" {
                "h-px min-w-[16px] flex-1 bg-[var(--accent-border)]"
            } else {
                "h-px min-w-[16px] flex-1 bg-[var(--border)]"
            };
            view! {
                <li class="flex items-center gap-[6px]">
                    <span class=format!(
                        "flex h-[22px] w-[22px] items-center justify-center rounded-[var(--radius-pill)] border {marker}",
                    )>
                        <Icon name=icon size=11 class=icon_class />
                    </span>
                    <span class=format!("text-[length:var(--text-xs)] {label_class}")>{label}</span>
                </li>
                {(index < last).then(|| view! { <li aria-hidden="true" class=link></li> })}
            }
        })
        .collect_view();
    view! {
        <ol
            aria-label="Pipeline"
            class="flex w-full items-center gap-[var(--space-2)] px-[var(--space-4)] py-[var(--space-3)] rounded-[var(--radius-md)] bg-[var(--surface)] border border-[color:var(--border)]"
        >
            {items}
        </ol>
    }
}
