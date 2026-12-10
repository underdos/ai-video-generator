use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::components::A;
use leptos_router::hooks::use_params_map;

use crate::components::{
    Alert, AlertTone, Badge, BadgeTone, Button, ButtonKind, Icon, IconName, PipelineStep,
    PipelineStepState, Progress, TopBar,
};
use crate::final_video::final_video_path;
use crate::idea_gate::idea_gate_path;
use crate::live::on_production_change;
use crate::niche_style::SETTINGS_PATH;
use crate::productions::{
    BudgetAnswer, BudgetChoice, BudgetPauseView, CodedSceneView, DecideBudget, FailureView,
    PRODUCTIONS_PATH, ProductionView, RenderSceneView, RenderView, RetryProduction, SceneThumbView,
    StepView, claude_pause_label, coded_scenes_path, load_production, status_label, step_title,
    storyboard_path,
};
use crate::quality_check::{
    DecideQualityCheck, QualityAnswer, QualityCheckView, QualityChoice, QualityTone,
    SceneQualityView,
};
use crate::recording_gate::recording_gate_path;
use crate::story_gate::story_gate_path;

/// `/produksi/:id` · S1-14 Produksi · Detail Berjalan (`O1sOtF`): the
/// pipeline steps and their status (with voicing progress, `Line 3 dari
/// 14`, and the voiced duration), the Scene thumbnails, the activity log,
/// and spending. A Dry Run shows the S1-15 banner (`OgKVQ`); a failed
/// Production shows S1-16 (`LUMK3`): the failing step, the error, and
/// *Coba lagi dari langkah ini*. A Production paused for a budget decision
/// shows S4-02 (`d8OqL`): the numbers and the three options. From the
/// Visuals step on, the Quality Check per Scene shows S4-03 (`X0x1s`), with
/// the Operator's options when an Animated Still failed it. The page
/// reloads whenever this Production changes (US 91).
#[component]
pub fn ProductionDetail() -> impl IntoView {
    let params = use_params_map();
    // A path segment that is not a number names no Production.
    let id = move || params.with(|p| p.get("id").and_then(|id| id.parse::<i64>().ok()));
    let version = RwSignal::new(0_u32);
    on_production_change(move |change| {
        if id().is_some_and(|id| change.touches(id)) {
            version.update(|v| *v += 1);
        }
    });
    let production = Resource::new(
        move || (id(), version.get()),
        |(id, _)| async move {
            match id {
                Some(id) => load_production(id).await,
                None => Ok(None),
            }
        },
    );
    view! {
        <Title text="Produksi · AI Video Studio" />
        <Transition fallback=|| view! { <TopBar crumbs=vec!["Produksi"] title="Produksi" /> }>
            {move || Suspend::new(async move {
                match production.await {
                    Ok(Some(production)) => view! { <Detail production version /> }.into_any(),
                    Ok(None) => view! { <NotFound /> }.into_any(),
                    Err(_) => {
                        view! {
                            <TopBar crumbs=vec!["Produksi"] title="Produksi" />
                            <main class="flex-1 p-[var(--space-6)]">
                                <Alert
                                    tone=AlertTone::Danger
                                    title="Produksi belum bisa dimuat"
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

fn step_state(state: &str) -> PipelineStepState {
    match state {
        "done" => PipelineStepState::Done,
        "running" => PipelineStepState::Active,
        "waiting" => PipelineStepState::Gate,
        "failed" => PipelineStepState::Failed,
        _ => PipelineStepState::Pending,
    }
}

fn step_meta(step: &StepView) -> String {
    match step.state.as_str() {
        "done" => match (&step.detail, &step.finished_at) {
            (Some(detail), Some(at)) => format!("{detail} · {at}"),
            (Some(detail), None) => detail.clone(),
            (None, Some(at)) => format!("Selesai · {at}"),
            (None, None) => "Selesai".into(),
        },
        "running" => step.detail.clone().unwrap_or_else(|| "Berjalan".into()),
        "waiting" => "Menunggu review Anda".into(),
        "failed" => {
            let detail = step.detail.clone().unwrap_or_else(|| "Gagal".into());
            match step.retries {
                0 => detail,
                n => format!("{detail} · {n}× retry"),
            }
        }
        _ => "Belum dimulai".into(),
    }
}

/// One Scene's thumbnail on the live card: its still (or a placeholder)
/// with `S<n>` and whether it is done, being made, or still to come.
fn scene_thumb(scene: &SceneThumbView) -> impl IntoView + use<> {
    let (frame, icon, icon_class) = match scene.state.as_str() {
        "done" => (
            "relative flex h-[170px] min-w-0 flex-1 flex-col justify-end overflow-hidden p-[var(--space-2)] rounded-[var(--radius-sm)] bg-gradient-image-placeholder border border-[color:var(--border)]",
            IconName::Check,
            "text-[color:var(--success)]",
        ),
        "active" => (
            "relative flex h-[170px] min-w-0 flex-1 flex-col justify-end overflow-hidden p-[var(--space-2)] rounded-[var(--radius-sm)] bg-gradient-image-placeholder border-2 border-[color:var(--accent)]",
            IconName::LoaderCircle,
            "text-[color:var(--accent-hover)]",
        ),
        _ => (
            "relative flex h-[170px] min-w-0 flex-1 flex-col justify-end overflow-hidden p-[var(--space-2)] rounded-[var(--radius-sm)] bg-[var(--surface-2)] border border-[color:var(--border)]",
            IconName::Hourglass,
            "text-[color:var(--text-muted)]",
        ),
    };
    let label = format!("S{}", scene.number);
    let still = scene.still.clone().map(|src| {
        view! { <img src=src alt="" loading="lazy" class="absolute inset-0 size-full object-cover" /> }
    });
    view! {
        <li class=frame aria-label=format!("Scene {}", scene.number)>
            {still}
            <span class="relative flex w-fit items-center gap-[var(--space-1)] px-[6px] py-[2px] rounded-[var(--radius-xs)] bg-[color-mix(in_srgb,var(--bg)_67%,transparent)]">
                <Icon name=icon size=10 class=icon_class />
                <span class="font-[family-name:var(--font-mono)] text-[10px] text-[color:var(--text-primary)]">
                    {label}
                </span>
            </span>
        </li>
    }
}

/// One Scene's tile of the Render card (S9-04 `XXDm6`): its render ratio
/// when done, its percentage while rendering, `antre` or `Title Card`.
fn render_thumb(scene: &RenderSceneView) -> impl IntoView + use<> {
    let (frame, icon, icon_class) = match scene.state.as_str() {
        "done" => (
            "relative flex h-[170px] min-w-0 flex-1 flex-col justify-end overflow-hidden p-[var(--space-2)] rounded-[var(--radius-sm)] bg-gradient-image-placeholder border border-[color:var(--border)]",
            IconName::Check,
            "text-[color:var(--success)]",
        ),
        "active" => (
            "relative flex h-[170px] min-w-0 flex-1 flex-col justify-end overflow-hidden p-[var(--space-2)] rounded-[var(--radius-sm)] bg-gradient-image-placeholder border-2 border-[color:var(--accent)]",
            IconName::LoaderCircle,
            "text-[color:var(--accent-hover)]",
        ),
        "title-card" => (
            "relative flex h-[170px] min-w-0 flex-1 flex-col justify-end overflow-hidden p-[var(--space-2)] rounded-[var(--radius-sm)] bg-gradient-image-placeholder border border-[color:var(--border)]",
            IconName::Type,
            "text-[color:var(--warning)]",
        ),
        _ => (
            "relative flex h-[170px] min-w-0 flex-1 flex-col justify-end overflow-hidden p-[var(--space-2)] rounded-[var(--radius-sm)] bg-gradient-image-placeholder border border-[color:var(--border)]",
            IconName::Hourglass,
            "text-[color:var(--text-muted)]",
        ),
    };
    view! {
        <li class=frame aria-label=format!("Scene {}", scene.number)>
            <span class="relative flex w-fit items-center gap-[var(--space-1)] px-[6px] py-[2px] rounded-[var(--radius-xs)] bg-[color-mix(in_srgb,var(--bg)_67%,transparent)]">
                <Icon name=icon size=10 class=icon_class />
                <span class="font-[family-name:var(--font-mono)] text-[10px] text-[color:var(--text-primary)]">
                    {format!("S{} · {}", scene.number, scene.label)}
                </span>
            </span>
        </li>
    }
}

/// S9-04 `jGafs` and `R4J07k`: the render ratio, the resolution and what
/// is left, and the note that renders go one at a time.
#[component]
fn RenderStats(render: RenderView) -> impl IntoView {
    let stat = |label: &'static str, value: String| {
        view! {
            <div class="flex flex-col gap-[2px]">
                <span class="text-[length:var(--text-2xs)] text-[color:var(--text-muted)]">{label}</span>
                <span class="font-[family-name:var(--font-mono)] text-[length:var(--text-body)] text-[color:var(--text-primary)]">
                    {value}
                </span>
            </div>
        }
    };
    let waiting = render.waiting.then(|| {
        view! {
            <p role="status" class="text-[length:var(--text-xs)] text-[color:var(--warning)]">
                "Render ini menunggu: Produksi Coded lain sedang dirender."
            </p>
        }
    });
    view! {
        <div
            data-pencil-id="jGafs"
            class="flex w-full gap-[var(--space-5)] pt-[12px] border-t border-[color:var(--border)]"
        >
            {stat("Kecepatan render", render.ratio.clone().unwrap_or_else(|| "–".to_owned()))}
            {stat("Resolusi", render.resolution.clone())}
            {render.estimate.clone().map(|estimate| stat("Perkiraan selesai", estimate))}
        </div>
        {waiting}
        <p data-pencil-id="R4J07k" class="text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
            "Satu render berjalan sekaligus. Produksi Coded lain menunggu di antrean."
        </p>
    }
}

fn status_tone(status: &str) -> BadgeTone {
    match status {
        "running" => BadgeTone::Info,
        "waiting" => BadgeTone::Warning,
        "done" => BadgeTone::Success,
        "failed" | "rejected" | "cancelled" => BadgeTone::Danger,
        _ => BadgeTone::Neutral,
    }
}

/// S1-16 `qDEr3`: what failed, the error, and the retry from that step.
/// A stop for lack of credit is S7-04 `w5YWW`: the provider and account in
/// the title, where it goes on from, and a link to the API Keys instead of
/// the log. Retrying reloads the page.
#[component]
fn FailureCard(id: i64, failure: FailureView, version: RwSignal<u32>) -> impl IntoView {
    let retry = ServerAction::<RetryProduction>::new();
    let refused = RwSignal::new(false);
    Effect::new(move |_| match retry.value().get() {
        Some(Ok(true)) => version.update(|v| *v += 1),
        Some(_) => refused.set(true),
        None => {}
    });
    let out_of_credit = failure.out_of_credit.is_some();
    // The card's pen.dev nodes: S7-04 `w5YWW` for "Kredit habis", S1-16
    // `qDEr3` for any other failure.
    let [card_id, head_id, detail_id, note_id, actions_id] = if out_of_credit {
        ["w5YWW", "yoOiG", "HRe7R", "R4YEE", "hY6c6"]
    } else {
        ["qDEr3", "kkEUq", "h3N113", "jHDng", "rnM5R"]
    };
    // The action next to Coba lagi.
    let other_action = if out_of_credit {
        view! {
            <a
                href=SETTINGS_PATH
                data-pencil-id="m4eZa"
                class="inline-flex items-center justify-center gap-[var(--space-2)] px-[20px] py-[10px] rounded-[var(--radius-pill)] bg-[var(--surface-2)] border border-[color:var(--border-strong)] text-[length:var(--text-body)] font-medium text-[color:var(--text-primary)]"
            >
                <Icon name=IconName::KeyRound size=16 />
                "Buka API Keys"
            </a>
        }
        .into_any()
    } else {
        view! {
            <a
                href="#aktivitas"
                data-pencil-id="JmGBh"
                class="inline-flex items-center justify-center gap-[var(--space-2)] px-[20px] py-[10px] rounded-[var(--radius-pill)] bg-[var(--surface-2)] border border-[color:var(--border-strong)] text-[length:var(--text-body)] font-medium text-[color:var(--text-primary)]"
            >
                "Lihat log lengkap"
            </a>
        }
        .into_any()
    };
    view! {
        <section
            data-pencil-id=card_id
            aria-labelledby="failure-title"
            class="flex w-full flex-col gap-[14px] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] bg-gradient-failure-card border border-[color:color-mix(in_srgb,var(--danger)_40%,transparent)]"
        >
            <div data-pencil-id=head_id class="flex w-full items-center gap-[10px]">
                <Icon name=IconName::OctagonAlert size=20 class="text-[color:var(--danger)]" />
                <h2
                    id="failure-title"
                    class="flex-1 text-[length:var(--text-h3)] font-normal text-[color:var(--text-primary)]"
                >
                    {failure.title()}
                </h2>
            </div>
            <pre
                data-pencil-id=detail_id
                class="w-full whitespace-pre-wrap break-words p-[12px] rounded-[var(--radius-sm)] bg-[var(--bg)] border border-[color:var(--border)] font-[family-name:var(--font-mono)] text-[length:var(--text-xs)] leading-[1.6] text-[color:var(--text-secondary)]"
            >
                {failure.detail()}
            </pre>
            <p
                data-pencil-id=note_id
                class="text-[length:var(--text-sm)] leading-[1.5] text-[color:var(--text-secondary)]"
            >
                {failure.resume_note()}
            </p>
            <div data-pencil-id=actions_id class="flex flex-wrap gap-[var(--space-2)]">
                <Button
                    icon=IconName::RotateCcw
                    disabled=retry.pending()
                    on:click=move |_| {
                        refused.set(false);
                        retry.dispatch(RetryProduction { id });
                    }
                >
                    {format!("Coba lagi dari {}", failure.step_label)}
                </Button>
                {other_action}
            </div>
            <Show when=move || refused.get()>
                <p role="alert" class="text-[length:var(--text-sm)] text-[color:var(--danger)]">
                    "Produksi ini tidak bisa dicoba lagi. Muat ulang halaman untuk melihat statusnya."
                </p>
            </Show>
        </section>
    }
}

/// One option of the budget decision card (`Y5eB7g` chosen, `AJqCh` not).
fn budget_option(
    choice: RwSignal<u8>,
    value: u8,
    pencil_id: &'static str,
    icon: IconName,
    title: &'static str,
    description: String,
) -> impl IntoView + use<> {
    let selected = move || choice.get() == value;
    let row_class = move || {
        if selected() {
            "flex w-full cursor-pointer items-center gap-[var(--space-3)] p-[14px] rounded-[var(--radius-md)] bg-[var(--accent-soft)] border border-[color:var(--accent-border)]"
        } else {
            "flex w-full cursor-pointer items-center gap-[var(--space-3)] p-[14px] rounded-[var(--radius-md)] bg-[var(--bg-raised)] border border-[color:var(--border)] hover:border-[color:var(--border-strong)]"
        }
    };
    let radio_class = move || {
        if selected() {
            "size-[18px] shrink-0 rounded-[var(--radius-pill)] bg-[var(--on-accent)] border-[5px] border-[color:var(--accent)]"
        } else {
            "size-[18px] shrink-0 rounded-[var(--radius-pill)] bg-[var(--surface)] border border-[color:var(--border-strong)]"
        }
    };
    let icon_class = move || {
        if selected() {
            "flex shrink-0 text-[color:var(--accent-hover)]"
        } else {
            "flex shrink-0 text-[color:var(--text-secondary)]"
        }
    };
    view! {
        <label data-pencil-id=pencil_id class=row_class>
            <input
                type="radio"
                name="budget_decision"
                value=value.to_string()
                class="sr-only"
                prop:checked=selected
                on:change=move |_| choice.set(value)
            />
            <span aria-hidden="true" class=radio_class></span>
            <span class=icon_class>
                <Icon name=icon size=16 />
            </span>
            <span class="flex min-w-0 flex-1 flex-col gap-[2px]">
                <span class="text-[14px] font-medium text-[color:var(--text-primary)]">{title}</span>
                <span class="text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                    {description}
                </span>
            </span>
        </label>
    }
}

/// One number of the budget decision card (`UrCm8`, ...).
fn budget_number(
    pencil_id: &'static str,
    key: &'static str,
    value: String,
    value_class: &'static str,
) -> impl IntoView + use<> {
    view! {
        <div
            data-pencil-id=pencil_id
            class="flex min-w-[110px] flex-1 flex-col gap-[2px] p-[12px] rounded-[var(--radius-sm)] bg-[var(--bg-raised)] border border-[color:var(--border)]"
        >
            <span class="text-[length:var(--text-2xs)] text-[color:var(--text-muted)]">{key}</span>
            <span class=value_class>{value}</span>
        </div>
    }
}

/// S4-02 `jZt6w`: even with every Scene an Animated Still the estimate is
/// over the Video Budget. The Operator raises the budget for this
/// Production only, goes back to the Story Gate, or cancels (US 67).
#[component]
fn BudgetDecisionCard(id: i64, pause: BudgetPauseView, version: RwSignal<u32>) -> impl IntoView {
    let decide = ServerAction::<DecideBudget>::new();
    let refused = RwSignal::new(None::<&'static str>);
    Effect::new(move |_| match decide.value().get() {
        Some(Ok(BudgetAnswer::Decided)) => version.update(|v| *v += 1),
        Some(Ok(BudgetAnswer::BudgetTooLow)) => {
            refused.set(Some("Budget baru belum menutup perkiraan biaya."));
        }
        Some(Ok(BudgetAnswer::NotPaused)) => refused.set(Some(
            "Produksi ini tidak lagi menunggu keputusan biaya. Muat ulang halaman.",
        )),
        Some(Err(_)) => refused.set(Some("Terjadi kesalahan di server. Coba lagi.")),
        None => {}
    });
    let choice = RwSignal::new(0_u8);
    let raise_cents = pause.raise_to_cents;
    let raise_label = format!("Lanjutkan dengan {}", pause.raise_to);
    let confirm_label = move || match choice.get() {
        0 => raise_label.clone(),
        1 => "Kembali ke Story Gate".to_owned(),
        _ => "Batalkan Produksi".to_owned(),
    };
    let confirm = move |_| {
        refused.set(None);
        let choice = match choice.get_untracked() {
            0 => BudgetChoice::Raise { cents: raise_cents },
            1 => BudgetChoice::BackToStoryGate,
            _ => BudgetChoice::Cancel,
        };
        decide.dispatch(DecideBudget { id, choice });
    };
    let why = if pause.autopilot {
        "Semua Scene sudah Animated Still, jadi Downgrade tidak bisa menurunkan biaya lagi. Keputusan biaya selalu ditanyakan ke Anda, meski Autopilot aktif."
    } else {
        "Semua Scene sudah Animated Still, jadi Downgrade tidak bisa menurunkan biaya lagi. Keputusan biaya selalu ditanyakan ke Anda."
    };
    view! {
        <section
            data-pencil-id="jZt6w"
            aria-labelledby="budget-decision-title"
            class="flex w-full flex-col gap-[var(--space-4)] p-[var(--space-5)] rounded-[var(--radius-lg)] bg-[var(--surface)] bg-gradient-budget-decision border border-[color:color-mix(in_srgb,var(--warning)_40%,transparent)]"
        >
            <div data-pencil-id="spu13" class="flex w-full items-center gap-[10px]">
                <Icon name=IconName::Scale size=20 class="shrink-0 text-[color:var(--warning)]" />
                <h2
                    id="budget-decision-title"
                    class="flex-1 text-[18px] font-normal text-[color:var(--text-primary)]"
                >
                    "Video Budget tidak cukup, bahkan setelah Downgrade"
                </h2>
            </div>
            <div data-pencil-id="erMK0" class="flex w-full flex-wrap gap-[var(--space-3)]">
                {budget_number(
                    "UrCm8",
                    "Perkiraan total",
                    pause.estimate.clone(),
                    "font-[family-name:var(--font-mono)] text-[18px] text-[color:var(--warning)]",
                )}
                {budget_number(
                    "sqLmu",
                    "Video Budget",
                    pause.video_budget.clone(),
                    "font-[family-name:var(--font-mono)] text-[18px] text-[color:var(--text-primary)]",
                )}
                {budget_number(
                    "K05i7y",
                    "Sudah terpakai",
                    pause.spent.clone(),
                    "font-[family-name:var(--font-mono)] text-[18px] text-[color:var(--text-secondary)]",
                )}
                {budget_number(
                    "C2kYTh",
                    "Motion Clip tersisa",
                    pause.motion_clips.clone(),
                    "font-[family-name:var(--font-mono)] text-[18px] text-[color:var(--text-secondary)]",
                )}
            </div>
            <p
                data-pencil-id="D9GsjD"
                class="text-[length:var(--text-sm)] leading-[1.55] text-[color:var(--text-secondary)]"
            >
                {why}
            </p>
            <div
                data-pencil-id="Yhkkh"
                role="radiogroup"
                aria-label="Keputusan biaya"
                class="flex w-full flex-col gap-[var(--space-2)]"
            >
                {budget_option(
                    choice,
                    0,
                    "Y5eB7g",
                    IconName::TrendingUp,
                    "Naikkan budget untuk Produksi ini saja",
                    format!("Jadi {}. Default Niche tetap {}.", pause.raise_to, pause.niche_budget),
                )}
                {budget_option(
                    choice,
                    1,
                    "AJqCh",
                    IconName::Scissors,
                    "Kembali ke Story Gate dan persingkat",
                    "Persingkat Story di Story Gate; suara dan Storyboard dibuat ulang setelahnya."
                        .to_owned(),
                )}
                {budget_option(
                    choice,
                    2,
                    "QyQ7U",
                    IconName::CircleStop,
                    "Batalkan Produksi",
                    format!("Biaya terpakai {} tidak kembali.", pause.spent),
                )}
            </div>
            <div data-pencil-id="doXkr" class="flex w-full justify-end">
                <Button icon=IconName::Check disabled=decide.pending() on:click=confirm>
                    {confirm_label}
                </Button>
            </div>
            {move || {
                refused
                    .get()
                    .map(|message| {
                        view! {
                            <p role="alert" class="text-[length:var(--text-sm)] text-[color:var(--danger)]">
                                {message}
                            </p>
                        }
                    })
            }}
        </section>
    }
}

fn quality_tone(tone: QualityTone) -> BadgeTone {
    match tone {
        QualityTone::Success => BadgeTone::Success,
        QualityTone::Info => BadgeTone::Info,
        QualityTone::Warning => BadgeTone::Warning,
        QualityTone::Danger => BadgeTone::Danger,
        QualityTone::Neutral => BadgeTone::Neutral,
    }
}

/// One Scene's row of the Quality Check card (S4-03 `iLOXg`, ...).
fn quality_row(scene: &SceneQualityView) -> impl IntoView + use<> {
    let thumb_class = if scene.tone == QualityTone::Info {
        "relative h-[64px] w-[40px] shrink-0 overflow-hidden rounded-[var(--radius-xs)] bg-gradient-image-placeholder border border-[color:var(--accent)]"
    } else {
        "relative h-[64px] w-[40px] shrink-0 overflow-hidden rounded-[var(--radius-xs)] bg-gradient-image-placeholder border border-[color:var(--border)]"
    };
    let still = scene.still.clone().map(|src| {
        view! { <img src=src alt="" loading="lazy" class="absolute inset-0 size-full object-cover" /> }
    });
    let why_class = if scene.downgraded {
        "text-[length:var(--text-xs)] text-[color:var(--warning)]"
    } else {
        "text-[length:var(--text-xs)] text-[color:var(--text-muted)]"
    };
    let why = scene
        .why
        .clone()
        .map(|why| view! { <span class=why_class>{why}</span> });
    view! {
        <li class="flex w-full items-center gap-[14px] py-[12px] border-t border-[color:var(--border)]">
            <span class=thumb_class aria-hidden="true">
                {still}
            </span>
            <span class="flex min-w-0 flex-1 flex-col gap-[3px]">
                <span class="text-[14px] font-medium text-[color:var(--text-primary)]">
                    {scene.title.clone()}
                </span>
                {why}
            </span>
            <Badge tone=quality_tone(scene.tone) label=scene.badge.clone() />
        </li>
    }
}

/// One Coded Scene's row: its number, its state, the reason it was fixed or
/// became a Title Card, and the Claude calls it took (S9-04 `XXDm6` labels).
fn coded_scene_row(scene: &CodedSceneView) -> impl IntoView + use<> {
    let why_class = if scene.title_card {
        "text-[length:var(--text-xs)] text-[color:var(--warning)]"
    } else {
        "text-[length:var(--text-xs)] text-[color:var(--text-muted)]"
    };
    let why = scene
        .why
        .clone()
        .map(|why| view! { <span class=why_class>{why}</span> });
    view! {
        <li
            data-coded-scene=scene.number
            class="flex w-full items-center gap-[14px] py-[12px] border-t border-[color:var(--border)]"
        >
            <span class="flex min-w-0 flex-1 flex-col gap-[3px]">
                <span class="text-[14px] font-medium text-[color:var(--text-primary)]">
                    {scene.title.clone()}
                </span>
                {why}
            </span>
            <span class="text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                {scene.calls.clone()}
            </span>
            <Badge tone=quality_tone(scene.tone) label=scene.badge.clone() />
        </li>
    }
}

/// The state of each Coded Scene while Claude writes, checks and fixes it
/// (US 26). A Scene that failed its checks twice after a fix is a Title
/// Card, flagged with the reason.
#[component]
fn CodedScenesCard(scenes: Vec<CodedSceneView>) -> impl IntoView {
    let rows = scenes.iter().map(coded_scene_row).collect_view();
    view! {
        <section
            aria-labelledby="coded-scenes-title"
            class="flex w-full flex-col p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--accent-border)]"
        >
            <div class="flex w-full items-center justify-between gap-[var(--space-3)] pb-[12px]">
                <h2 id="coded-scenes-title" class="text-[15px] font-medium text-[color:var(--text-primary)]">
                    "Coded Scene"
                </h2>
                <span class="text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                    "Claude menulis · diperiksa 3 frame · maks 2 perbaikan"
                </span>
            </div>
            <ul class="flex w-full flex-col">{rows}</ul>
        </section>
    }
}

/// S4-03 `yghNi`: the Quality Check of each Scene, then the pause rule
/// (`S35XT3`). When an Animated Still failed too, the decision block
/// (`vWDP5`) lets the Operator have the still made again, use it anyway, or
/// cancel (US 75).
#[component]
fn QualityCheckCard(id: i64, quality: QualityCheckView, version: RwSignal<u32>) -> impl IntoView {
    let decide = ServerAction::<DecideQualityCheck>::new();
    let refused = RwSignal::new(None::<&'static str>);
    Effect::new(move |_| match decide.value().get() {
        Some(Ok(QualityAnswer::Decided)) => version.update(|v| *v += 1),
        Some(Ok(QualityAnswer::NotPaused)) => refused.set(Some(
            "Produksi ini tidak lagi menunggu Quality Check. Muat ulang halaman.",
        )),
        Some(Err(_)) => refused.set(Some("Terjadi kesalahan di server. Coba lagi.")),
        None => {}
    });
    let answer = move |choice: QualityChoice| {
        refused.set(None);
        decide.dispatch(DecideQualityCheck { id, choice });
    };
    let rows = quality.scenes.iter().map(quality_row).collect_view();
    let decision = quality.pause.clone().map(|pause| {
        view! {
            <section
                data-pencil-id="vWDP5"
                aria-labelledby="quality-pause-title"
                class="flex w-full flex-col gap-[var(--space-3)] p-[var(--space-5)] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:color-mix(in_srgb,var(--danger)_40%,transparent)]"
            >
                <div class="flex w-full items-center gap-[10px]">
                    <Icon name=IconName::ShieldAlert size=20 class="shrink-0 text-[color:var(--danger)]" />
                    <h2
                        id="quality-pause-title"
                        class="flex-1 text-[18px] font-normal text-[color:var(--text-primary)]"
                    >
                        {format!("Scene {} gagal Quality Check, juga sebagai Animated Still", pause.scene)}
                    </h2>
                </div>
                <p class="text-[length:var(--text-sm)] leading-[1.55] text-[color:var(--text-secondary)]">
                    {format!(
                        "Temuan terakhir: {}. Produksi dijeda sampai Anda memutuskan, meski Autopilot aktif.",
                        pause.reason,
                    )}
                </p>
                <div class="flex flex-wrap gap-[var(--space-2)]">
                    <Button
                        icon=IconName::RefreshCw
                        disabled=decide.pending()
                        on:click=move |_| answer(QualityChoice::RegenerateStill)
                    >
                        "Buat ulang still"
                    </Button>
                    <Button
                        kind=ButtonKind::Secondary
                        icon=IconName::Check
                        disabled=decide.pending()
                        on:click=move |_| answer(QualityChoice::Accept)
                    >
                        "Pakai apa adanya"
                    </Button>
                    <Button
                        kind=ButtonKind::Danger
                        icon=IconName::CircleStop
                        disabled=decide.pending()
                        on:click=move |_| answer(QualityChoice::Cancel)
                    >
                        "Batalkan Produksi"
                    </Button>
                </div>
                {move || {
                    refused
                        .get()
                        .map(|message| {
                            view! {
                                <p role="alert" class="text-[length:var(--text-sm)] text-[color:var(--danger)]">
                                    {message}
                                </p>
                            }
                        })
                }}
            </section>
        }
    });
    let rule = quality.pause.is_none().then(|| {
        view! {
            <Alert
                tone=AlertTone::Info
                title="Jika Animated Still juga gagal QC, Produksi dijeda untuk Anda"
                description="Quality Check bisa dimatikan per Niche untuk menghemat biaya."
            />
        }
    });
    view! {
        {decision}
        <section
            data-pencil-id="yghNi"
            aria-labelledby="quality-title"
            class="flex w-full flex-col p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--accent-border)]"
        >
            <div class="flex w-full items-center justify-between gap-[var(--space-3)] pb-[12px]">
                <h2 id="quality-title" class="text-[15px] font-medium text-[color:var(--text-primary)]">
                    "Quality Check per Scene"
                </h2>
                <span class="text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                    {quality.meta.clone()}
                </span>
            </div>
            <ul class="flex w-full flex-col">{rows}</ul>
        </section>
        {rule}
    }
    .into_any()
}

/// S4-02 `bsuOw`: cancels the Production paused for a budget decision.
#[component]
fn CancelProductionButton(id: i64, version: RwSignal<u32>) -> impl IntoView {
    let decide = ServerAction::<DecideBudget>::new();
    Effect::new(move |_| {
        if decide.value().get().is_some() {
            version.update(|v| *v += 1);
        }
    });
    view! {
        <Button
            kind=ButtonKind::Danger
            icon=IconName::CircleStop
            class="w-full"
            disabled=decide.pending()
            on:click=move |_| {
                decide
                    .dispatch(DecideBudget {
                        id,
                        choice: BudgetChoice::Cancel,
                    });
            }
        >
            "Batalkan Produksi"
        </Button>
    }
}

#[component]
fn Detail(production: ProductionView, version: RwSignal<u32>) -> impl IntoView {
    let crumb: String = production.idea.chars().take(40).collect();
    let done = production
        .steps
        .iter()
        .filter(|step| step.state == "done")
        .count();
    let current = production
        .steps
        .iter()
        .find(|step| step.slug == production.current_step)
        .cloned();
    // While Lines are being voiced, the bar follows the Lines; otherwise
    // it follows the pipeline steps.
    let voicing_now = current
        .as_ref()
        .is_some_and(|step| step.slug == "voices" && step.state == "running");
    // While Scenes render, it follows the Scenes (S9-04).
    let rendering = production.render.as_ref().filter(|render| render.active);
    let percent = match (&production.voicing, rendering) {
        (Some(voicing), _) if voicing_now => voicing.percent() as usize,
        (_, Some(render)) => render.percent as usize,
        _ => done * 100 / production.steps.len().max(1),
    };
    // The frame count is not an event: look again while a render runs.
    if rendering.is_some() {
        Effect::new(move |_| {
            set_timeout(
                move || version.update(|v| *v += 1),
                std::time::Duration::from_secs(2),
            );
        });
    }
    // The Story Gate is open while the Story waits there or is being revised.
    let story_gate = (production.current_step == "story")
        .then_some(current.as_ref())
        .flatten()
        .and_then(|step| {
            let revising = step.detail.as_deref().is_some_and(|d| d.starts_with("Revisi"));
            match step.state.as_str() {
                "waiting" => Some("Buka Story Gate"),
                "running" if revising => Some("Lihat revisi Story"),
                _ => None,
            }
        })
        .map(|label| {
            view! {
                <A
                    href=story_gate_path(production.id)
                    attr:class="inline-flex w-fit items-center gap-[var(--space-2)] px-[14px] py-[6px] rounded-[var(--radius-pill)] bg-gradient-primary shadow-[0_6px_24px_var(--accent-glow)] text-[length:var(--text-sm)] font-medium text-[color:var(--on-accent)]"
                >
                    {label}
                </A>
            }
        });
    // The Idea Gate is open while research runs or its Ideas wait.
    let idea_gate = (production.current_step == "idea")
        .then_some(current.as_ref())
        .flatten()
        .and_then(|step| {
            let researching = step.detail.as_deref().is_some_and(|d| d.starts_with("Riset"));
            match step.state.as_str() {
                "waiting" => Some("Buka Idea Gate"),
                "running" | "pending" if researching => Some("Lihat riset tren"),
                _ => None,
            }
        })
        .map(|label| {
            view! {
                <A
                    href=idea_gate_path(production.id)
                    attr:class="inline-flex w-fit items-center gap-[var(--space-2)] px-[14px] py-[6px] rounded-[var(--radius-pill)] bg-gradient-primary shadow-[0_6px_24px_var(--accent-glow)] text-[length:var(--text-sm)] font-medium text-[color:var(--on-accent)]"
                >
                    {label}
                </A>
            }
        });
    let now_title = match production.status.as_str() {
        "done" => "Final Video siap".to_owned(),
        "rejected" if production.current_step == "idea" => {
            "Semua Idea ditolak · Produksi dihentikan".to_owned()
        }
        "rejected" => "Story ditolak · Produksi dihentikan".to_owned(),
        "cancelled" => "Produksi dibatalkan".to_owned(),
        _ if production.coded_gate => "Coded Scenes Gate".to_owned(),
        _ if rendering.is_some() => "Render · Coded Scene".to_owned(),
        _ => current.as_ref().map_or_else(
            || "Menunggu".to_owned(),
            |step| step_title(&step.slug, &step.state).to_owned(),
        ),
    };
    let now_label = match rendering {
        Some(render) => render.now.clone(),
        None => current.as_ref().map(step_meta).unwrap_or_default(),
    };
    // The Storyboard Gate is answered on its own screen (US 64).
    let storyboard_link = (production.status == "waiting"
        && production.current_step == "storyboard"
        && production.budget_pause.is_none())
        .then(|| {
            view! {
                <A
                    href=storyboard_path(production.id)
                    attr:class="inline-flex w-fit items-center gap-[var(--space-2)] px-[14px] py-[6px] rounded-[var(--radius-pill)] bg-gradient-primary shadow-[0_6px_24px_var(--accent-glow)] text-[length:var(--text-sm)] font-medium text-[color:var(--on-accent)]"
                >
                    "Buka Storyboard Gate"
                </A>
            }
        });
    // The Coded Scenes gate too (S9-03).
    let coded_link = production.coded_gate.then(|| {
        view! {
            <A
                href=coded_scenes_path(production.id)
                attr:class="inline-flex w-fit items-center gap-[var(--space-2)] px-[14px] py-[6px] rounded-[var(--radius-pill)] bg-gradient-primary shadow-[0_6px_24px_var(--accent-glow)] text-[length:var(--text-sm)] font-medium text-[color:var(--on-accent)]"
            >
                "Buka Coded Scenes Gate"
            </A>
        }
    });
    // The Recording Gate is answered on its own screens (S6-05, S6-06).
    let recording_link = (production.status == "waiting" && production.current_step == "recording")
        .then(|| {
            view! {
                <A
                    href=recording_gate_path(production.id)
                    attr:class="inline-flex w-fit items-center gap-[var(--space-2)] px-[14px] py-[6px] rounded-[var(--radius-pill)] bg-gradient-primary shadow-[0_6px_24px_var(--accent-glow)] text-[length:var(--text-sm)] font-medium text-[color:var(--on-accent)]"
                >
                    "Buka Recording Gate"
                </A>
            }
        });
    // A finished Production is delivered on its own screen (S1-17).
    let final_video_link = (production.status == "done").then(|| {
        view! {
            <A
                href=final_video_path(production.id)
                attr:class="inline-flex w-fit items-center gap-[var(--space-2)] px-[14px] py-[6px] rounded-[var(--radius-pill)] bg-gradient-primary shadow-[0_6px_24px_var(--accent-glow)] text-[length:var(--text-sm)] font-medium text-[color:var(--on-accent)]"
            >
                "Buka Final Video & Publish Kit"
            </A>
        }
    });
    let quality_paused = production
        .quality_check
        .as_ref()
        .is_some_and(|quality| quality.pause.is_some());
    let steps = production
        .steps
        .iter()
        .map(|step| {
            // The step that paused for a budget decision (S4-02 `UyAgF`).
            let budget = production
                .budget_pause
                .as_ref()
                .filter(|_| step.slug == production.current_step && step.state == "waiting");
            let (title, meta) = match budget {
                Some(pause) if pause.autopilot => (
                    "Keputusan biaya",
                    "Menunggu Anda · Autopilot dijeda".to_owned(),
                ),
                Some(_) => ("Keputusan biaya", "Menunggu Anda".to_owned()),
                None if quality_paused
                    && step.slug == production.current_step
                    && step.state == "waiting" =>
                {
                    ("Quality Check gagal", "Menunggu keputusan Anda".to_owned())
                }
                None if step.slug == "render" && step.state == "running" => (
                    step_title(&step.slug, &step.state),
                    production
                        .render
                        .as_ref()
                        .map_or_else(|| step_meta(step), |render| render.meta.clone()),
                ),
                None => (step_title(&step.slug, &step.state), step_meta(step)),
            };
            view! { <PipelineStep state=step_state(&step.state) title=title meta=meta /> }
        })
        .collect_view();
    let activity = production
        .activity
        .iter()
        .map(|entry| {
            view! {
                <li class="flex w-full items-center gap-[var(--space-3)] py-[10px] border-t border-[color:var(--border)]">
                    <span class="font-[family-name:var(--font-mono)] text-[length:var(--text-2xs)] text-[color:var(--text-muted)]">
                        {entry.time.clone()}
                    </span>
                    <span class="flex-1 text-[length:var(--text-sm)] text-[color:var(--text-secondary)]">
                        {entry.message.clone()}
                    </span>
                </li>
            }
        })
        .collect_view();
    let spending = production
        .spending
        .iter()
        .map(|(label, amount)| {
            view! {
                <div class="flex w-full justify-between text-[length:var(--text-xs)]">
                    <span class="text-[color:var(--text-muted)]">{label.clone()}</span>
                    <span class="font-[family-name:var(--font-mono)] text-[color:var(--text-secondary)]">
                        {amount.clone()}
                    </span>
                </div>
            }
        })
        .collect_view();
    let scenes = match &production.render {
        Some(render) if render.active => {
            let thumbs = render.scenes.iter().map(render_thumb).collect_view();
            Some(
                view! {
                    <ul data-pencil-id="XXDm6" aria-label="Scene" class="flex w-full gap-[10px]">
                        {thumbs}
                    </ul>
                }
                .into_any(),
            )
        }
        _ if production.scenes.is_empty() => None,
        _ => {
            let thumbs = production.scenes.iter().map(scene_thumb).collect_view();
            Some(
                view! {
                    <ul data-pencil-id="zxzFz" aria-label="Scene" class="flex w-full gap-[10px]">
                        {thumbs}
                    </ul>
                }
                .into_any(),
            )
        }
    };
    let render_stats = production
        .render
        .clone()
        .map(|render| view! { <RenderStats render /> });
    let live = (production.status == "running").then(|| {
        view! {
            <span data-pencil-id="Q0ze3V" class="flex shrink-0 items-center gap-[6px]">
                <span
                    class="size-[8px] rounded-full bg-[var(--accent)] shadow-[0_0_8px_var(--accent-glow)]"
                    aria-hidden="true"
                ></span>
                <span class="text-[length:var(--text-2xs)] font-semibold tracking-[1px] text-[color:var(--accent-hover)]">
                    "LIVE"
                </span>
            </span>
        }
    });
    let dry_run_banner = production.dry_run.then(|| {
        view! {
            <Alert
                tone=AlertTone::Info
                icon=IconName::FlaskConical
                title="Dry Run — semua provider memakai stand-in"
                description="Visual placeholder, suara sintetis lokal, video warna polos. Seluruh langkah dan Review Gate berjalan seperti produksi asli, tanpa biaya."
            />
        }
    });
    let row = |key: &'static str, value: String| {
        view! {
            <div class="flex w-full justify-between gap-[var(--space-3)] text-[length:var(--text-xs)]">
                <span class="text-[color:var(--text-muted)]">{key}</span>
                <span class="text-right text-[color:var(--text-secondary)]">{value}</span>
            </div>
        }
    };

    // A failed Production shows the failure card instead (S1-16), one
    // paused for a budget decision the decision card (S4-02).
    let budget_card = production
        .budget_pause
        .clone()
        .map(|pause| view! { <BudgetDecisionCard id=production.id pause version /> }.into_any());
    let cancel_button = production
        .budget_pause
        .is_some()
        .then(|| view! { <CancelProductionButton id=production.id version /> }.into_any());
    let quality_card = production
        .quality_check
        .clone()
        .map(|quality| view! { <QualityCheckCard id=production.id quality version /> }.into_any());
    let coded_card = (!production.coded_scenes.is_empty())
        .then(|| view! { <CodedScenesCard scenes=production.coded_scenes.clone() /> }.into_any());
    let now_card = (production.status != "failed"
        && production.budget_pause.is_none()
        && !quality_paused)
        .then(move || {
        view! {
            <section
                data-pencil-id="YQfxQ"
                class="flex flex-col gap-[14px] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] bg-gradient-live-card border border-[color:var(--accent-border)]"
            >
                <div class="flex w-full items-center justify-between gap-[var(--space-3)]">
                    <h2 class="text-[length:var(--text-h3)] font-normal text-[color:var(--text-primary)]">
                        {now_title}
                    </h2>
                    {live}
                </div>
                <Progress
                    label=now_label
                    value=format!("{percent}%")
                    percent=percent as u32
                />
                {scenes}
                {render_stats}
                {idea_gate}
                {story_gate}
                {storyboard_link}
                {coded_link}
                {recording_link}
                {final_video_link}
            </section>
        }
        .into_any()
    });

    view! {
        <div data-pencil-id="O1sOtF" class="flex min-h-0 flex-1 flex-col">
            <TopBar crumbs=vec!["Produksi".to_owned(), crumb] title=production.idea.clone() />
            <main
                data-pencil-id="A5Tih1"
                class="flex flex-1 flex-col gap-[var(--space-5)] overflow-y-auto p-[var(--space-6)]"
            >
                {dry_run_banner}
                {production
                    .failure
                    .clone()
                    .map(|failure| {
                        view! { <FailureCard id=production.id failure version /> }.into_any()
                    })}
                <div data-pencil-id="L8UHHW" class="flex w-full items-start gap-[var(--space-5)]">
                    <section
                        data-pencil-id="cztle"
                        aria-labelledby="pipeline-title"
                        class="flex w-[300px] shrink-0 flex-col p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
                    >
                        <h2
                            id="pipeline-title"
                            class="text-[length:var(--text-body)] font-medium text-[color:var(--text-primary)]"
                        >
                            "Pipeline"
                        </h2>
                        <ol class="flex flex-col">{steps}</ol>
                    </section>
                    <div data-pencil-id="jwsBA" class="flex min-w-0 flex-1 flex-col gap-[var(--space-4)]">
                        {budget_card}
                        {quality_card}
                        {coded_card}
                        {now_card}
                        <section
                            id="aktivitas"
                            data-pencil-id="R1ThGC"
                            aria-labelledby="activity-title"
                            class="flex flex-col p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
                        >
                            <h2
                                id="activity-title"
                                class="pb-[var(--space-2)] text-[length:var(--text-body)] font-medium text-[color:var(--text-primary)]"
                            >
                                "Aktivitas"
                            </h2>
                            <ul class="flex flex-col">{activity}</ul>
                        </section>
                    </div>
                    <div data-pencil-id="fWKTE" class="flex w-[280px] shrink-0 flex-col gap-[var(--space-4)]">
                        <section
                            data-pencil-id="MNX6O"
                            aria-label="Produksi"
                            class="flex flex-col items-start gap-[var(--space-3)] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
                        >
                            {if production.paused {
                                view! { <Badge tone=BadgeTone::Danger label="Dijeda · batas" /> }
                                    .into_any()
                            } else if let Some(at) = production.claude_paused_until.clone() {
                                view! {
                                    <Badge tone=BadgeTone::Warning label=claude_pause_label(&at) />
                                }
                                    .into_any()
                            } else if production.budget_pause.is_some() {
                                view! { <Badge tone=BadgeTone::Warning label="Dijeda · biaya" /> }
                                    .into_any()
                            } else if quality_paused {
                                view! { <Badge tone=BadgeTone::Warning label="Dijeda · QC" /> }
                                    .into_any()
                            } else if production
                                .failure
                                .as_ref()
                                .is_some_and(|failure| failure.out_of_credit.is_some())
                            {
                                view! { <Badge tone=BadgeTone::Warning label="Kredit habis" /> }
                                    .into_any()
                            } else {
                                view! {
                                    <Badge
                                        tone=status_tone(&production.status)
                                        label=status_label(&production.status, production.dry_run)
                                    />
                                }
                                    .into_any()
                            }}
                            {row("Niche", production.niche_name.clone())}
                            {row("Format", production.format_label.clone())}
                            {row("Dimulai", format!("{} · manual", production.started_at))}
                            {row("Review Gate", "Ide · Story · Storyboard".to_owned())}
                        </section>
                        <section
                            data-pencil-id="ODv0C"
                            aria-labelledby="budget-title"
                            class="flex flex-col gap-[10px] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
                        >
                            <div class="flex w-full items-end justify-between">
                                <h2
                                    id="budget-title"
                                    class="text-[length:var(--text-xs)] font-normal text-[color:var(--text-muted)]"
                                >
                                    "Video Budget"
                                </h2>
                                <span class="font-[family-name:var(--font-mono)] text-[length:var(--text-body)] text-[color:var(--text-primary)]">
                                    {format!("{} / {}", production.spent, production.video_budget)}
                                </span>
                            </div>
                            <div class="h-[6px] w-full rounded-[var(--radius-pill)] bg-[var(--surface-3)]">
                                <div
                                    class="h-full rounded-[var(--radius-pill)] bg-[var(--accent)]"
                                    style=format!("width: {}%", production.budget_percent)
                                ></div>
                            </div>
                            {spending}
                        </section>
                        {cancel_button}
                    </div>
                </div>
            </main>
        </div>
    }
}
