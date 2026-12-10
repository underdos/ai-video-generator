use leptos::html;
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::components::A;
use leptos_router::hooks::{use_navigate, use_params_map};

use crate::components::{
    Alert, AlertTone, AudioPlayer, Badge, BadgeTone, Button, ButtonKind, ButtonSize, Icon,
    IconName, PipelineStrip, StoryboardTile, Textarea, TopBar,
};
use crate::productions::{PRODUCTIONS_PATH, production_path};
use crate::storyboard::{
    ApproveStoryboard, BriefView, BudgetBreakdownView, BudgetPart, CharacterReferenceView,
    EditSceneBrief, GateAnswer, RegenerateReference, RegenerateStill, RewriteSceneBriefs,
    StoryboardView, SwitchVisualKind, load_storyboard,
};

/// While a still is being made again, the page checks back this often.
const POLL: std::time::Duration = std::time::Duration::from_secs(2);

/// `/produksi/:id/storyboard` · S1-13 Storyboard Gate · Review (`f2QOiI`)
/// with S3-03 Character References (`Tyvml`) and S4-01 Motion Clip & Budget
/// (`TxMyE`): the Character References the stills are drawn from (locked
/// for Recurring Characters, regenerable for new ones), every Scene's still next to
/// its voiced audio and visual kind, the Video Budget estimate and any
/// Downgrade, regenerating one still with feedback, switching a Scene
/// between Motion Clip and Animated Still, and approving the Storyboard
/// (US 58–66).
#[component]
pub fn StoryboardGate() -> impl IntoView {
    let params = use_params_map();
    let id = move || params.with(|p| p.get("id").and_then(|id| id.parse::<i64>().ok()));
    let storyboard = Resource::new(id, |id| async move {
        match id {
            Some(id) => load_storyboard(id).await,
            None => Ok(None),
        }
    });
    // The Gate is drawn again on every reload; what the Operator is doing
    // (an open popover, an answer on its way) lives here so it survives.
    let state = GateState {
        regenerate: ServerAction::<RegenerateStill>::new(),
        reference: ServerAction::<RegenerateReference>::new(),
        switch: ServerAction::<SwitchVisualKind>::new(),
        approve: ServerAction::<ApproveStoryboard>::new(),
        edit: ServerAction::<EditSceneBrief>::new(),
        rewrite: ServerAction::<RewriteSceneBriefs>::new(),
        open: RwSignal::new(None),
        feedback: RwSignal::new(String::new()),
        refusal: RwSignal::new(None),
    };
    // After an answer: show why it was refused, and show the new state.
    Effect::new(move |_| {
        if let Some(result) = state.regenerate.value().get() {
            state.refusal.set(match result {
                Ok(answer) => answer.message(),
                Err(_) => Some(SERVER_ERROR),
            });
            storyboard.refetch();
        }
    });
    Effect::new(move |_| {
        if let Some(result) = state.reference.value().get() {
            state.refusal.set(match result {
                Ok(answer) => answer.message(),
                Err(_) => Some(SERVER_ERROR),
            });
            storyboard.refetch();
        }
    });
    Effect::new(move |_| {
        if let Some(result) = state.switch.value().get() {
            state.refusal.set(match result {
                Ok(answer) => answer.message(),
                Err(_) => Some(SERVER_ERROR),
            });
            storyboard.refetch();
        }
    });
    Effect::new(move |_| {
        if let Some(result) = state.edit.value().get() {
            state.refusal.set(match result {
                Ok(answer) => answer.message(),
                Err(_) => Some(SERVER_ERROR),
            });
            storyboard.refetch();
        }
    });
    Effect::new(move |_| {
        if let Some(result) = state.rewrite.value().get() {
            state.refusal.set(match result {
                Ok(answer) => answer.message(),
                Err(_) => Some(SERVER_ERROR),
            });
            storyboard.refetch();
        }
    });
    let navigate = use_navigate();
    Effect::new(move |_| match state.approve.value().get() {
        Some(Ok(GateAnswer::Accepted)) => {
            if let Some(id) = id() {
                navigate(&production_path(id), Default::default());
            }
        }
        Some(Ok(answer)) => {
            state.refusal.set(answer.message());
            storyboard.refetch();
        }
        Some(Err(_)) => state.refusal.set(Some(SERVER_ERROR)),
        None => {}
    });
    // Check back while a still or a Character Reference is being made again.
    Effect::new(move |_| {
        let busy = storyboard.with(|loaded| matches!(loaded, Some(Ok(Some(view))) if view.busy()));
        if busy {
            set_timeout(move || storyboard.refetch(), POLL);
        }
    });
    view! {
        <Title text="Storyboard Gate · AI Video Studio" />
        <Transition fallback=|| {
            view! { <TopBar crumbs=vec!["Produksi", "Storyboard Gate"] title="Storyboard Gate" /> }
        }>
            {move || Suspend::new(async move {
                match storyboard.await {
                    Ok(Some(view)) => view! { <Gate view state /> }.into_any(),
                    Ok(None) => view! { <NotFound /> }.into_any(),
                    Err(_) => {
                        view! {
                            <TopBar crumbs=vec!["Produksi", "Storyboard Gate"] title="Storyboard Gate" />
                            <main class="flex-1 p-[var(--space-6)]">
                                <Alert
                                    tone=AlertTone::Danger
                                    title="Storyboard belum bisa dimuat"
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

impl StoryboardView {
    /// A still, a Character Reference or the Scene Briefs are being made
    /// again.
    fn busy(&self) -> bool {
        self.briefs_rewriting
            || self.tiles.iter().any(|tile| tile.regenerating)
            || self
                .characters
                .iter()
                .any(|character| character.regenerating)
    }
}

#[component]
fn NotFound() -> impl IntoView {
    view! {
        <TopBar crumbs=vec!["Produksi", "404"] title="Produksi tidak ditemukan" />
        <main class="flex flex-1 flex-col items-start gap-[var(--space-4)] p-[var(--space-6)] text-[color:var(--text-secondary)]">
            <p>"Produksi ini tidak ada."</p>
            <A
                href=PRODUCTIONS_PATH
                attr:class="text-[color:var(--accent-hover)] hover:text-[color:var(--text-primary)]"
            >
                "Kembali ke daftar Produksi"
            </A>
        </main>
    }
}

#[component]
fn Number(
    key: &'static str,
    value: String,
    /// Shown in the danger colour (an estimate over the Video Budget).
    #[prop(optional)]
    danger: bool,
) -> impl IntoView {
    let value_class = if danger {
        "font-[family-name:var(--font-mono)] text-[15px] text-[color:var(--danger)]"
    } else {
        "font-[family-name:var(--font-mono)] text-[15px] text-[color:var(--text-primary)]"
    };
    view! {
        <div class="flex flex-col gap-[2px]">
            <span class="text-[11px] text-[color:var(--text-muted)]">{key}</span>
            <span class=value_class>{value}</span>
        </div>
    }
}

/// S4-01 `hjpn4` · *Perkiraan biaya Produksi*: what was spent and what the
/// visuals will cost, as one bar against the Video Budget.
#[component]
fn BudgetBreakdown(breakdown: BudgetBreakdownView) -> impl IntoView {
    let colour = |part: BudgetPart| match part {
        BudgetPart::Story => "bg-[var(--text-muted)]",
        BudgetPart::Voices => "bg-[var(--warning)]",
        BudgetPart::MotionClips => "bg-[var(--accent)]",
        BudgetPart::StillsAndMusic => "bg-[var(--info)]",
    };
    let bar = breakdown
        .segments
        .iter()
        .filter(|segment| segment.percent > 0.0)
        .map(|segment| {
            view! {
                <span
                    class=format!("h-full shrink-0 {}", colour(segment.part))
                    style=format!("width: {:.2}%", segment.percent)
                ></span>
            }
        })
        .collect_view();
    let legend = breakdown
        .segments
        .iter()
        .map(|segment| {
            view! {
                <span class="flex items-center gap-[6px]">
                    <span class=format!(
                        "size-[8px] rounded-[var(--radius-pill)] {}",
                        colour(segment.part),
                    )></span>
                    <span class="text-[12px] text-[color:var(--text-secondary)]">
                        {segment.label.clone()}
                    </span>
                </span>
            }
        })
        .collect_view();
    view! {
        <section
            id="rincian-biaya"
            data-pencil-id="hjpn4"
            aria-label="Perkiraan biaya Produksi"
            class="flex w-full flex-col gap-[12px] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
        >
            <div class="flex w-full flex-wrap items-center justify-between gap-[var(--space-2)]">
                <h2 class="text-[15px] font-medium text-[color:var(--text-primary)]">
                    "Perkiraan biaya Produksi"
                </h2>
                <span class="font-[family-name:var(--font-mono)] text-[13px] text-[color:var(--text-secondary)]">
                    {breakdown.total.clone()}
                </span>
            </div>
            <div
                role="img"
                aria-label=breakdown.total.clone()
                class="flex h-[10px] w-full gap-[2px] overflow-hidden rounded-[var(--radius-pill)] bg-[var(--surface-3)]"
            >
                {bar}
            </div>
            <div class="flex w-full flex-wrap gap-x-[20px] gap-y-[var(--space-2)]">{legend}</div>
        </section>
    }
}

/// S3-03 `DI74m` · *Character References*: one card per Character, locked
/// for a Recurring Character, with *Ulangi referensi* for a new one.
#[component]
fn CharacterReferences(
    production: i64,
    characters: Vec<CharacterReferenceView>,
    reference: ServerAction<RegenerateReference>,
    /// Answers are taken (the Production waits at the gate, nothing else
    /// is on its way).
    can_regenerate: Signal<bool>,
) -> impl IntoView {
    let cards = characters
        .into_iter()
        .map(|character| {
            let locked = character.new_character.is_none();
            let image_class = if locked {
                "size-full object-cover rounded-[var(--radius-sm)] border border-[color:var(--accent-border)]"
            } else {
                "size-full object-cover rounded-[var(--radius-sm)] border border-[color:var(--border)]"
            };
            let image = match character.image_url.clone() {
                Some(url) => {
                    view! { <img src=url alt=format!("Character Reference {}", character.name) class=image_class /> }
                        .into_any()
                }
                None => {
                    view! {
                        <span
                            class=format!("block {image_class} bg-gradient-image-placeholder")
                            aria-label="Belum ada Character Reference"
                        ></span>
                    }
                        .into_any()
                }
            };
            let tag = if locked {
                view! { <Badge tone=BadgeTone::Accent label="Recurring · terkunci" /> }.into_any()
            } else {
                view! { <Badge tone=BadgeTone::Info label="Baru · bisa diulang" /> }.into_any()
            };
            let lock = locked.then(|| {
                view! {
                    <span
                        class="shrink-0 text-[color:var(--text-muted)]"
                        title="Referensi Recurring Character terkunci"
                    >
                        <Icon name=IconName::Lock size=14 />
                    </span>
                }
            });
            let regenerate = character.new_character.map(|id| {
                let regenerating = character.regenerating;
                view! {
                        <form on:submit=move |ev| {
                            ev.prevent_default();
                            reference.dispatch(RegenerateReference { production, character: id });
                        }>
                            <Button
                                kind=ButtonKind::Ghost
                                size=ButtonSize::Sm
                                button_type="submit"
                                icon=if regenerating { IconName::LoaderCircle } else { IconName::RefreshCw }
                                disabled=Signal::derive(move || regenerating || !can_regenerate.get())
                            >
                                {if regenerating { "Membuat ulang…" } else { "Ulangi referensi" }}
                            </Button>
                        </form>
                }
            });
            let error = character.error.clone().map(|error| {
                view! {
                    <span class="text-[12px] text-[color:var(--danger)]">
                        {format!("Gagal dibuat ulang: {error}")}
                    </span>
                }
            });
            view! {
                <li class="flex min-w-0 items-center gap-[12px] p-[12px] rounded-[var(--radius-md)] bg-[var(--bg-raised)] border border-[color:var(--border)]">
                    <span class="h-[80px] w-[64px] shrink-0">{image}</span>
                    <div class="flex min-w-0 flex-1 flex-col items-start gap-[6px]">
                        <span class="truncate text-[14px] font-medium text-[color:var(--text-primary)]">
                            {character.name.clone()}
                        </span>
                        {tag}
                        {error}
                        {regenerate}
                    </div>
                    {lock}
                </li>
            }
        })
        .collect_view();
    view! {
        <section
            data-pencil-id="DI74m"
            aria-labelledby="character-references-title"
            class="flex w-full flex-col gap-[14px] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
        >
            <div class="flex flex-col gap-[2px]">
                <h2
                    id="character-references-title"
                    class="text-[15px] font-medium text-[color:var(--text-primary)]"
                >
                    "Character References"
                </h2>
                <p class="text-[12px] text-[color:var(--text-muted)]">
                    "Dibuat sebelum still. Setiap Scene memakai referensi ini agar tokoh konsisten."
                </p>
            </div>
            <ul class="grid w-full grid-cols-[repeat(auto-fit,minmax(260px,1fr))] gap-[14px]">
                {cards}
            </ul>
        </section>
    }
}

/// What the Operator is doing at the gate, kept across reloads.
#[derive(Clone, Copy)]
struct GateState {
    regenerate: ServerAction<RegenerateStill>,
    reference: ServerAction<RegenerateReference>,
    switch: ServerAction<SwitchVisualKind>,
    approve: ServerAction<ApproveStoryboard>,
    edit: ServerAction<EditSceneBrief>,
    rewrite: ServerAction<RewriteSceneBriefs>,
    /// The Scene whose *Ulangi* popover is open.
    open: RwSignal<Option<i64>>,
    feedback: RwSignal<String>,
    /// Why the last answer was not taken.
    refusal: RwSignal<Option<&'static str>>,
}

const SERVER_ERROR: &str = "Terjadi kesalahan di server. Coba lagi sebentar lagi.";

#[component]
fn Gate(view: StoryboardView, state: GateState) -> impl IntoView {
    if view.coded {
        return view! { <CodedGate view state /> }.into_any();
    }
    let id = view.id;
    let GateState {
        regenerate,
        reference,
        switch,
        approve,
        open,
        feedback,
        refusal,
        ..
    } = state;

    let busy = view.busy();
    let at_gate = view.at_gate;
    let open_for = Callback::new(move |scene: i64| {
        feedback.set(String::new());
        open.set(Some(scene));
    });
    let switch_kind = Callback::new(move |(scene, motion): (i64, bool)| {
        switch.dispatch(SwitchVisualKind {
            production: id,
            scene,
            motion,
        });
    });
    let tiles = view
        .tiles
        .iter()
        .cloned()
        .map(|tile| {
            view! {
                <StoryboardTile
                    tile
                    aspect_ratio=view.aspect_ratio.clone()
                    on_regenerate=open_for
                    on_switch=switch_kind
                    can_regenerate=Signal::derive(move || {
                        at_gate && !regenerate.pending().get() && !switch.pending().get()
                            && open.get().is_none()
                    })
                />
            }
        })
        .collect_view();
    let references = (!view.characters.is_empty()).then(|| {
        view! {
            <CharacterReferences
                production=id
                characters=view.characters.clone()
                reference
                can_regenerate=Signal::derive(move || {
                    at_gate && !reference.pending().get() && !regenerate.pending().get()
                        && !approve.pending().get()
                })
            />
        }
    });
    let numbers_of = view.tiles.clone();
    let scene_number = move |scene: i64| {
        numbers_of
            .iter()
            .find(|tile| tile.scene_id == scene)
            .map_or(0, |tile| tile.number)
    };
    let still_price = view.still_price.clone();
    let popover = move || {
        open.get().map(|scene| {
            let number = scene_number(scene);
            let price = still_price.clone();
            view! {
                <div
                    class="fixed inset-0 z-40 flex items-center justify-center bg-[color-mix(in_srgb,black_40%,transparent)]"
                    on:click=move |_| open.set(None)
                >
                    <form
                        data-pencil-id="BuppE"
                        role="dialog"
                        aria-modal="true"
                        aria-labelledby="regenerate-title"
                        class="flex w-[360px] max-w-full flex-col gap-[12px] p-[16px] rounded-[var(--radius-md)] bg-[var(--surface-2)] border border-[color:var(--border-strong)] shadow-[0_16px_40px_color-mix(in_srgb,black_80%,transparent)]"
                        on:click=|ev| ev.stop_propagation()
                        on:submit=move |ev| {
                            ev.prevent_default();
                            regenerate
                                .dispatch(RegenerateStill {
                                    production: id,
                                    scene,
                                    feedback: feedback.get_untracked(),
                                });
                            open.set(None);
                        }
                    >
                        <h2
                            id="regenerate-title"
                            class="text-[14px] font-medium text-[color:var(--text-primary)]"
                        >
                            {format!("Ulangi still Scene {number}")}
                        </h2>
                        <Textarea
                            label="Arahan (opsional)"
                            name="feedback"
                            value=feedback
                            placeholder="Misalnya: spionnya lebih dekat, ada siluet samar."
                        />
                        <div class="flex w-full justify-end gap-[var(--space-2)]">
                            <button
                                type="button"
                                on:click=move |_| open.set(None)
                                class="cursor-pointer px-[14px] py-[6px] rounded-[var(--radius-pill)] text-[length:var(--text-sm)] font-medium text-[color:var(--text-secondary)]"
                            >
                                "Batal"
                            </button>
                            <Button
                                kind=ButtonKind::Primary
                                size=ButtonSize::Sm
                                button_type="submit"
                                icon=IconName::RefreshCw
                            >
                                {format!("Ulangi · ~{price}")}
                            </Button>
                        </div>
                    </form>
                </div>
            }
        })
    };

    let voice_track = NodeRef::<html::Audio>::new();
    let playing_all = RwSignal::new(false);
    let has_track = view.voice_track_url.is_some();
    let play_all = move |_| {
        if let Some(audio) = voice_track.get_untracked() {
            if audio.paused() {
                let _ = audio.play();
            } else {
                let _ = audio.pause();
            }
        }
    };

    let crumb: String = view.idea.chars().take(40).collect();
    let downgrade = view.downgrade.clone().map(|notice| {
        view! {
            <Alert
                tone=AlertTone::Accent
                icon=IconName::ArrowDownWideNarrow
                title=notice.title
                description=notice.description
            >
                <a
                    href="#rincian-biaya"
                    class="shrink-0 text-[length:var(--text-sm)] font-medium text-[color:var(--accent-hover)] hover:text-[color:var(--text-primary)]"
                >
                    "Lihat rincian"
                </a>
            </Alert>
        }
    });
    let over_budget = (at_gate && view.over_budget).then(|| {
        view! {
            <Alert
                tone=AlertTone::Warning
                title="Perkiraan biaya melebihi Video Budget"
                description="Saat Storyboard disetujui, Scene yang paling tidak penting di-Downgrade otomatis ke Animated Still sampai biaya muat. Scene yang Anda pilih sendiri diturunkan paling akhir."
            />
        }
    });
    let decision = if at_gate {
        view! {
            <section
                data-pencil-id="i0pue"
                aria-label="Keputusan Storyboard"
                class="flex w-full flex-wrap items-center gap-[24px] px-[20px] py-[16px] rounded-[var(--radius-lg)] bg-[var(--surface)] bg-gradient-decision-bar border border-[color:var(--warning)]"
            >
                <div class="flex min-w-[200px] flex-1 flex-col items-start gap-[4px]">
                    <Badge tone=BadgeTone::Warning label="Menunggu review Storyboard" />
                    <p class="text-[16px] leading-[1.35] text-[color:var(--text-primary)]">
                        "Periksa tampilan setiap Scene sebelum visual final dibuat"
                    </p>
                </div>
                <div data-pencil-id="o62D5m" class="flex items-center gap-[28px]">
                    <Number key="Durasi suara" value=view.voiced.clone() />
                    <Number key="Visual" value=view.visual_summary.clone() />
                    <Number key="Perkiraan biaya" value=view.estimated_cost.clone() />
                    <Number
                        key="Sisa budget"
                        value=view.budget_left.clone()
                        danger=view.over_budget
                    />
                </div>
                <audio
                    node_ref=voice_track
                    src=view.voice_track_url.clone()
                    preload="none"
                    on:play=move |_| playing_all.set(true)
                    on:pause=move |_| playing_all.set(false)
                    on:ended=move |_| playing_all.set(false)
                ></audio>
                <button
                    data-pencil-id="JmGBh"
                    type="button"
                    disabled=!has_track
                    aria-pressed=move || playing_all.get().to_string()
                    on:click=play_all
                    class="inline-flex cursor-pointer items-center justify-center gap-[var(--space-2)] px-[20px] py-[10px] rounded-[var(--radius-pill)] bg-[var(--surface-2)] border border-[color:var(--border-strong)] text-[length:var(--text-body)] font-medium text-[color:var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-50"
                >
                    {move || {
                        let name = if playing_all.get() { IconName::Pause } else { IconName::Play };
                        view! { <Icon name size=16 /> }
                    }}
                    {move || if playing_all.get() { "Jeda" } else { "Putar semua" }}
                </button>
                <form on:submit=move |ev| {
                    ev.prevent_default();
                    approve.dispatch(ApproveStoryboard { production: id });
                }>
                    <Button
                        kind=ButtonKind::Primary
                        button_type="submit"
                        icon=IconName::Check
                        disabled=Signal::derive(move || {
                            busy || approve.pending().get() || switch.pending().get()
                        })
                    >
                        "Setujui Storyboard"
                    </Button>
                </form>
            </section>
        }
        .into_any()
    } else {
        view! {
            <Alert
                tone=AlertTone::Info
                title="Storyboard tidak sedang menunggu review"
                description="Storyboard Gate hanya bisa dijawab saat Produksi berhenti di sini."
            />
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
        <div data-pencil-id="f2QOiI" class="flex min-h-0 flex-1 flex-col">
            <TopBar
                crumbs=vec!["Produksi".to_owned(), crumb, "Storyboard Gate".to_owned()]
                title="Storyboard Gate"
            />
            <main
                data-pencil-id="ZZ9VY"
                class="flex flex-1 flex-col gap-[24px] overflow-y-auto p-[32px]"
            >
                <PipelineStrip steps=view.pipeline.clone() />
                {decision}
                {move || {
                    refusal
                        .get()
                        .map(|message| {
                            view! {
                                <Alert
                                    tone=AlertTone::Warning
                                    title="Jawaban belum diterima"
                                    description=message
                                />
                            }
                        })
                }}
                {downgrade}
                {over_budget}
                {references}
                <div
                    data-pencil-id="A28HC"
                    class="grid w-full grid-cols-[repeat(auto-fill,minmax(180px,1fr))] gap-[20px]"
                >
                    {tiles}
                </div>
                <BudgetBreakdown breakdown=view.breakdown.clone() />
            </main>
            {popover}
        </div>
    }
    .into_any()
}

/// S9-02 `Ymg6C` · Storyboard Gate · Scene Brief: a coded Niche's gate. It
/// shows the pipeline strip (Coded Scenes, Render), the decision bar
/// (`jIXsW`) and one Scene Brief card per Scene (`mxUUX`), which the
/// Operator edits without a Claude call (US 14–17).
#[component]
fn CodedGate(view: StoryboardView, state: GateState) -> impl IntoView {
    let id = view.id;
    let GateState {
        approve,
        edit,
        rewrite,
        refusal,
        ..
    } = state;
    let at_gate = view.at_gate;
    let rewriting = view.briefs_rewriting;
    let crumb: String = view.idea.chars().take(40).collect();
    let cards = view
        .briefs
        .iter()
        .cloned()
        .map(
            |brief| view! { <BriefCard production=id brief edit can_edit=at_gate && !rewriting /> },
        )
        .collect_view();
    let rewriting_note = rewriting.then(|| {
        view! {
            <Alert
                tone=AlertTone::Info
                icon=IconName::LoaderCircle
                title="Claude menulis ulang semua Brief…"
                description="Brief yang Anda edit akan diganti. Halaman ini diperbarui sendiri."
            />
        }
    });
    let error = view.briefs_error.clone().map(|error| {
        view! {
            <Alert
                tone=AlertTone::Danger
                title="Brief belum bisa ditulis ulang"
                description=format!("{error} Brief yang lama tetap dipakai.")
            />
        }
    });
    let decision = if at_gate {
        view! {
            <section
                data-pencil-id="jIXsW"
                aria-label="Keputusan Storyboard"
                class="flex w-full flex-wrap items-center gap-[24px] px-[20px] py-[16px] rounded-[var(--radius-lg)] bg-[var(--surface)] bg-gradient-decision-bar border border-[color:var(--warning)]"
            >
                <div class="flex min-w-[200px] flex-1 flex-col items-start gap-[4px]">
                    <Badge tone=BadgeTone::Warning label="Menunggu review Scene Brief" />
                    <p class="text-[16px] leading-[1.35] text-[color:var(--text-primary)]">
                        "Periksa rencana tiap Scene sebelum kodenya ditulis. Edit Brief tidak memakai kuota Claude."
                    </p>
                </div>
                <div class="flex items-center gap-[28px]">
                    <Number key="Durasi suara" value=view.voiced.clone() />
                    <Number key="Scene" value=format!("{} · Coded", view.briefs.len()) />
                    <Number key="Perkiraan biaya" value=view.estimated_cost.clone() />
                    <Number key="Coded Look" value=view.look_name.clone() />
                </div>
                <form on:submit=move |ev| {
                    ev.prevent_default();
                    rewrite.dispatch(RewriteSceneBriefs { production: id });
                }>
                    <Button
                        kind=ButtonKind::Secondary
                        button_type="submit"
                        icon=IconName::RefreshCw
                        disabled=Signal::derive(move || {
                            rewriting || rewrite.pending().get() || approve.pending().get()
                        })
                    >
                        "Tulis ulang semua Brief"
                    </Button>
                </form>
                <form on:submit=move |ev| {
                    ev.prevent_default();
                    approve.dispatch(ApproveStoryboard { production: id });
                }>
                    <Button
                        kind=ButtonKind::Primary
                        button_type="submit"
                        icon=IconName::Check
                        disabled=Signal::derive(move || {
                            rewriting || approve.pending().get() || rewrite.pending().get()
                        })
                    >
                        "Setujui Storyboard"
                    </Button>
                </form>
            </section>
        }
        .into_any()
    } else {
        view! {
            <Alert
                tone=AlertTone::Info
                title="Storyboard tidak sedang menunggu review"
                description="Storyboard Gate hanya bisa dijawab saat Produksi berhenti di sini."
            />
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
        <div data-pencil-id="Ymg6C" class="flex min-h-0 flex-1 flex-col">
            <TopBar
                crumbs=vec!["Produksi".to_owned(), crumb, "Storyboard Gate · Scene Brief".to_owned()]
                title="Storyboard Gate · Scene Brief"
            />
            <main class="flex flex-1 flex-col gap-[24px] overflow-y-auto p-[32px]">
                <PipelineStrip steps=view.pipeline.clone() />
                {decision}
                {move || {
                    refusal
                        .get()
                        .map(|message| {
                            view! {
                                <Alert
                                    tone=AlertTone::Warning
                                    title="Jawaban belum diterima"
                                    description=message
                                />
                            }
                        })
                }}
                {rewriting_note}
                {error}
                <ul data-pencil-id="mxUUX" class="flex w-full flex-col gap-[12px]">{cards}</ul>
            </main>
        </div>
    }
}

/// S9-02 `Q300vc` · one Scene Brief card: the Scene (its number, title,
/// length, voice and Line) beside its Brief (visual idea, on-screen words,
/// camera and Scene Kit parts), and *Edit* (`SV1aZ`), which swaps the Brief
/// for the editor of `SzgZs` (*Ide visual*, *Teks di layar*, *Simpan Brief*).
#[component]
fn BriefCard(
    production: i64,
    brief: BriefView,
    edit: ServerAction<EditSceneBrief>,
    #[prop(into)] can_edit: Signal<bool>,
) -> impl IntoView {
    let editing = RwSignal::new(false);
    let idea = RwSignal::new(brief.idea.clone());
    let words = RwSignal::new(brief.blocks.join("\n"));
    let scene = brief.scene_id;
    let number = brief.number;
    let chips = |items: &[String], mono: bool| {
        items
            .iter()
            .map(|item| {
                let class = if mono {
                    "inline-flex items-center px-[10px] py-[4px] rounded-[var(--radius-pill)] bg-[var(--bg-raised)] border border-[color:var(--border)] font-[family-name:var(--font-mono)] text-[11px] text-[color:var(--text-secondary)]"
                } else {
                    "inline-flex items-center px-[10px] py-[4px] rounded-[var(--radius-pill)] bg-[var(--surface-3)] border border-[color:var(--border)] text-[12px] font-semibold text-[color:var(--text-primary)]"
                };
                view! { <li class=class>{item.clone()}</li> }
            })
            .collect_view()
    };
    let spec_key = |label: &'static str| {
        view! { <span class="text-[11px] text-[color:var(--text-muted)]">{label}</span> }
    };
    let blocks = chips(&brief.blocks, false);
    let parts = chips(&brief.parts, true);
    let camera = brief.camera.clone();
    let shown = {
        let idea_text = brief.idea.clone();
        let (original_idea, original_words) = (brief.idea.clone(), brief.blocks.join("\n"));
        move || {
            let (brief_idea, brief_words) = (original_idea.clone(), original_words.clone());
            view! {
                <div class="flex min-w-0 flex-1 flex-col gap-[12px]">
                    <p class="text-[14px] leading-[1.45] text-[color:var(--text-primary)]">
                        {idea_text.clone()}
                    </p>
                    <div class="flex w-full flex-wrap gap-[28px]">
                        <div class="flex flex-col gap-[6px]">
                            {spec_key("Teks di layar")} <ul class="flex flex-wrap gap-[6px]">{blocks.clone()}</ul>
                        </div>
                        <div class="flex flex-col gap-[6px]">
                            {spec_key("Kamera")}
                            <span class="text-[13px] text-[color:var(--text-secondary)]">
                                {camera.clone()}
                            </span>
                        </div>
                        <div class="flex flex-col gap-[6px]">
                            {spec_key("Scene Kit")} <ul class="flex flex-wrap gap-[6px]">{parts.clone()}</ul>
                        </div>
                    </div>
                </div>
                <Button
                    kind=ButtonKind::Ghost
                    size=ButtonSize::Sm
                    icon=IconName::Pencil
                    disabled=Signal::derive(move || !can_edit.get())
                    on:click=move |_| {
                        idea.set(brief_idea.clone());
                        words.set(brief_words.clone());
                        editing.set(true);
                    }
                >
                    "Edit"
                </Button>
            }
        }
    };
    let idea_id = format!("brief-{scene}-idea");
    let words_id = format!("brief-{scene}-words");
    let field = "h-[96px] w-full resize-y p-[var(--space-3)] rounded-[var(--radius-sm)] bg-[var(--surface)] border border-[color:var(--border)] outline-none focus:border-[color:var(--accent)] focus:shadow-focus-ring text-[length:var(--text-body)] leading-[1.5] text-[color:var(--text-primary)]";
    let label_class = "text-[length:var(--text-sm)] font-medium text-[color:var(--text-secondary)]";
    let editor = {
        let (idea_id, words_id) = (idea_id.clone(), words_id.clone());
        move || {
            view! {
                <form
                    data-pencil-id="Y0v5xK"
                    class="flex min-w-0 flex-1 flex-col gap-[12px]"
                    on:submit=move |ev| {
                        ev.prevent_default();
                        edit.dispatch(EditSceneBrief {
                            production,
                            scene,
                            idea: idea.get_untracked(),
                            blocks: words
                                .get_untracked()
                                .lines()
                                .map(str::to_owned)
                                .collect(),
                        });
                        editing.set(false);
                    }
                >
                    <div class="flex w-full flex-col gap-[6px]">
                        <label for=idea_id.clone() class=label_class>
                            "Ide visual"
                        </label>
                        <textarea id=idea_id.clone() class=field bind:value=idea></textarea>
                    </div>
                    <div class="flex w-full flex-col gap-[6px]">
                        <label for=words_id.clone() class=label_class>
                            "Teks di layar (maks. 6 kata per blok)"
                        </label>
                        <textarea
                            id=words_id.clone()
                            class=field
                            aria-describedby=format!("{words_id}-help")
                            bind:value=words
                        ></textarea>
                        <span id=format!("{words_id}-help") class="text-[11px] text-[color:var(--text-muted)]">
                            "Satu blok per baris."
                        </span>
                    </div>
                    <div class="flex w-full items-center justify-end gap-[8px]">
                        <span class="text-[11px] text-[color:var(--text-muted)]">
                            "Tanpa panggilan Claude"
                        </span>
                        <button
                            type="button"
                            on:click=move |_| editing.set(false)
                            class="cursor-pointer px-[14px] py-[6px] rounded-[var(--radius-pill)] text-[length:var(--text-sm)] font-medium text-[color:var(--text-secondary)]"
                        >
                            "Batal"
                        </button>
                        <Button
                            kind=ButtonKind::Primary
                            size=ButtonSize::Sm
                            button_type="submit"
                            icon=IconName::Check
                        >
                            "Simpan Brief"
                        </Button>
                    </div>
                </form>
            }
        }
    };
    let card = move || {
        if editing.get() {
            "flex w-full gap-[24px] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface-2)] border border-[color:var(--accent-border)]"
        } else {
            "flex w-full gap-[24px] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
        }
    };
    view! {
        <li class=card data-pencil-id="Q300vc">
            <div data-pencil-id="oFktp" class="flex w-[200px] shrink-0 flex-col gap-[10px]">
                <div class="flex items-center gap-[8px]">
                    <span class="inline-flex items-center px-[10px] py-[4px] rounded-[var(--radius-pill)] bg-[var(--bg-raised)] border border-[color:var(--border)] font-[family-name:var(--font-mono)] text-[11px] text-[color:var(--text-secondary)]">
                        {format!("S{number}")}
                    </span>
                    <span class="text-[14px] font-medium text-[color:var(--text-primary)]">
                        {brief.title.clone()}
                    </span>
                    <span class="font-[family-name:var(--font-mono)] text-[12px] text-[color:var(--text-muted)]">
                        {brief.duration.clone()}
                    </span>
                </div>
                <AudioPlayer
                    src=brief.audio_url.clone()
                    label=format!("Putar suara Scene {number}")
                    class="w-full"
                />
                <p class="text-[12px] italic leading-[1.4] text-[color:var(--text-muted)]">
                    {format!("\"{}\"", brief.line)}
                </p>
            </div>
            {move || {
                if editing.get() {
                    editor().into_any()
                } else {
                    shown().into_any()
                }
            }}
        </li>
    }
}
