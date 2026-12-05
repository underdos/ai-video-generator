use leptos::ev::{DragEvent, KeyboardEvent, SubmitEvent};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::components::A;
use leptos_router::hooks::{use_navigate, use_params_map};

use crate::components::{
    Alert, AlertTone, Button, Chip, Icon, IconName, Input, Segment, SegmentedControl, Select, Tab,
    Tabs, Textarea, TopBar,
};
use crate::niche_music::music_settings_path;
use crate::niche_style::niche_style_path;
use crate::niches::{
    DURATION_STEP_SECONDS, ENGLISH, HORIZONTAL, INDONESIAN, MAX_DURATION_SECONDS,
    MIN_DURATION_SECONDS, NICHES_PATH, NicheEditorData, NicheFieldError, NicheForm, SaveNiche,
    SaveNicheOutcome, StoryBeatForm, VERTICAL, duration_label, language_name, load_niche,
    niche_path,
};
use crate::recurring_characters::characters_path;
use crate::review_gates::review_gates_path;
use crate::schedules::schedule_path;

/// `/niche/baru` · S1-07 Niche Editor · Umum (`i3anS`) for a new Niche.
#[component]
pub fn NewNiche() -> impl IntoView {
    view! { <NicheEditor id=None /> }
}

/// `/niche/:id` · S1-07 Niche Editor · Umum (`i3anS`).
#[component]
pub fn EditNiche() -> impl IntoView {
    let params = use_params_map();
    // A path segment that is not a number names no Niche.
    let id = move || params.with(|p| p.get("id").map(|id| id.parse::<i64>().unwrap_or(-1)));
    move || view! { <NicheEditor id=id() /> }
}

#[component]
fn NicheEditor(id: Option<i64>) -> impl IntoView {
    let data = Resource::new(move || id, load_niche);
    view! {
        <Title text="Niche · AI Video Studio" />
        <Suspense fallback=|| view! { <TopBar crumbs=vec!["Niche"] title="Niche" /> }>
            {move || Suspend::new(async move {
                match data.await {
                    Ok(Some(data)) => view! { <EditorForm id data /> }.into_any(),
                    Ok(None) => view! { <NicheNotFound /> }.into_any(),
                    Err(_) => {
                        view! {
                            <TopBar crumbs=vec!["Niche"] title="Niche" />
                            <main class="flex-1 p-[var(--space-6)]">
                                <Alert
                                    tone=AlertTone::Danger
                                    title="Niche belum bisa dimuat"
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
pub(crate) fn NicheNotFound() -> impl IntoView {
    view! {
        <TopBar crumbs=vec!["Niche", "404"] title="Niche tidak ditemukan" />
        <main class="flex flex-1 flex-col items-start gap-[var(--space-4)] p-[var(--space-6)] text-[color:var(--text-secondary)]">
            <p>"Niche ini tidak ada atau sudah dihapus."</p>
            <A
                href=NICHES_PATH
                attr:class="text-[color:var(--accent-hover)] hover:text-[color:var(--text-primary)]"
            >
                "Kembali ke daftar Niche"
            </A>
        </main>
    }
}

/// One editable Story Template beat. `key` identifies the row while beats
/// move around.
#[derive(Clone, Copy)]
struct BeatRow {
    key: u64,
    name: RwSignal<String>,
    description: RwSignal<String>,
    optional: RwSignal<bool>,
}

#[component]
fn EditorForm(id: Option<i64>, data: NicheEditorData) -> impl IntoView {
    let niche = data.niche.clone();
    let title = if id.is_some() {
        niche.name.clone()
    } else {
        "Niche Baru".to_owned()
    };
    let data = StoredValue::new(data);

    let name = RwSignal::new(niche.name);
    let direction = RwSignal::new(niche.content_direction);
    let language = RwSignal::new(niche.language);
    let aspect_ratio = RwSignal::new(niche.aspect_ratio);
    let duration = RwSignal::new(niche.duration_seconds);
    let next_key = StoredValue::new(0_u64);
    let new_row = move |beat: StoryBeatForm| {
        let key = next_key.get_value();
        next_key.set_value(key + 1);
        BeatRow {
            key,
            name: RwSignal::new(beat.name),
            description: RwSignal::new(beat.description),
            optional: RwSignal::new(beat.optional),
        }
    };
    let beats = RwSignal::new(
        niche
            .story_template
            .into_iter()
            .map(new_row)
            .collect::<Vec<_>>(),
    );
    let avoid_list = RwSignal::new(niche.avoid_list);
    let avoid_draft = RwSignal::new(String::new());
    let budget = RwSignal::new(niche.video_budget);

    let form = move || NicheForm {
        name: name.get(),
        content_direction: direction.get(),
        language: language.get(),
        aspect_ratio: aspect_ratio.get(),
        duration_seconds: duration.get(),
        story_template: beats.with(|rows| {
            rows.iter()
                .map(|row| StoryBeatForm {
                    name: row.name.get(),
                    description: row.description.get(),
                    optional: row.optional.get(),
                })
                .collect()
        }),
        // A topic typed but not yet confirmed with Enter is kept too.
        avoid_list: avoid_list
            .get()
            .into_iter()
            .chain(Some(avoid_draft.get()))
            .collect(),
        video_budget: budget.get(),
    };

    let save = ServerAction::<SaveNiche>::new();
    let outcome = move || save.value().get().and_then(Result::ok);
    let errors = Memo::new(move |_| match outcome() {
        Some(SaveNicheOutcome::Invalid(errors)) => errors,
        _ => Vec::new(),
    });
    let error = move |field: NicheFieldError, message: &'static str| {
        Signal::derive(move || {
            errors
                .with(|errors| errors.contains(&field))
                .then(|| message.to_owned())
        })
    };
    // The first save of a new Niche opens the editor of the created Niche.
    let navigate = use_navigate();
    Effect::new(move |_| {
        if let (None, Some(SaveNicheOutcome::Saved { id })) = (id, outcome()) {
            navigate(&niche_path(id), Default::default());
        }
    });
    let on_submit = move |ev: SubmitEvent| {
        ev.prevent_default();
        save.dispatch(SaveNiche { id, niche: form() });
    };
    let status = move || {
        if save.value().with(|v| matches!(v, Some(Err(_)))) {
            return Some(view! {
                <Alert
                    tone=AlertTone::Danger
                    title="Niche belum tersimpan"
                    description="Terjadi kesalahan di server. Coba lagi sebentar lagi."
                />
            });
        }
        match outcome()? {
            SaveNicheOutcome::Saved { .. } => Some(view! {
                <Alert
                    tone=AlertTone::Success
                    title="Niche tersimpan"
                    description="Perubahan berlaku untuk Produksi berikutnya."
                />
            }),
            SaveNicheOutcome::Invalid(_) => Some(view! {
                <Alert
                    tone=AlertTone::Danger
                    title="Niche belum tersimpan"
                    description="Periksa kolom yang ditandai merah."
                />
            }),
            SaveNicheOutcome::NotFound => Some(view! {
                <Alert
                    tone=AlertTone::Danger
                    title="Niche tidak ditemukan"
                    description="Niche ini sudah tidak ada."
                />
            }),
        }
    };

    view! {
        <form
            novalidate
            on:submit=on_submit
            data-pencil-id="i3anS"
            class="flex min-h-0 flex-1 flex-col"
        >
            <TopBar crumbs=vec!["Niche".to_owned(), title.clone()] title=title>
                <Button button_type="submit" icon=IconName::Check disabled=save.pending()>
                    "Simpan"
                </Button>
            </TopBar>
            <main
                data-pencil-id="FMJ8Z"
                class="flex flex-1 flex-col gap-[var(--space-5)] overflow-y-auto p-[var(--space-6)]"
            >
                <NicheTabs id active=NicheTab::General />
                {status}
                <div data-pencil-id="KSabL" class="flex w-full items-start gap-[var(--space-6)]">
                    <div data-pencil-id="U1v7P" class="flex min-w-0 flex-1 flex-col gap-[28px]">
                        <Card
                            pencil_id="o3dFUM"
                            title="Identitas & Arah Konten"
                            description="Arah konten dipakai di setiap riset Idea dan penulisan Story."
                        >
                            <Input
                                label="Nama Niche"
                                name="name"
                                value=name
                                error=error(NicheFieldError::Name, "Nama Niche wajib diisi.")
                            />
                            <Textarea
                                label="Arah konten"
                                name="content_direction"
                                value=direction
                                placeholder="Contoh: kisah horor urban legend Indonesia"
                                error=error(
                                    NicheFieldError::ContentDirection,
                                    "Arah konten wajib diisi.",
                                )
                            />
                            <div data-pencil-id="t2D9ne" class="flex w-full gap-[var(--space-4)]">
                                <Select
                                    label="Bahasa"
                                    name="language"
                                    value=language
                                    options=vec![
                                        (INDONESIAN.to_owned(), language_name(INDONESIAN).to_owned()),
                                        (ENGLISH.to_owned(), language_name(ENGLISH).to_owned()),
                                    ]
                                />
                                <TemplatePicker beats data new_row />
                            </div>
                        </Card>
                        <FormatCard language aspect_ratio duration data error=error(
                            NicheFieldError::Duration,
                            "Durasi harus antara 15 dtk dan 3 mnt.",
                        ) />
                        <StoryTemplateCard
                            beats
                            new_row
                            errors
                            empty_error=error(
                                NicheFieldError::StoryTemplateEmpty,
                                "Tambahkan minimal satu beat.",
                            )
                        />
                        <ContentRulesCard avoid_list avoid_draft />
                    </div>
                    <Summary
                        language
                        aspect_ratio
                        duration
                        budget
                        budget_error=error(
                            NicheFieldError::VideoBudget,
                            "Isi jumlah dolar lebih dari 0, mis. 3.00.",
                        )
                    />
                </div>
            </main>
        </form>
    }
}

/// The Niche Editor's tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NicheTab {
    /// *Umum* (S1-07).
    General,
    /// *Gaya & Suara* (S1-08).
    Style,
    /// *Review Gate* (S2-04).
    ReviewGate,
    /// *Characters* (S3-01).
    Characters,
    /// *Jadwal* (S2-05).
    Schedule,
    /// *Musik & SFX* (S5-01).
    Music,
}

/// The Niche Editor's tab row. A new Niche has only *Umum* until it is
/// saved; tabs whose ticket has not landed are shown disabled.
#[component]
pub(crate) fn NicheTabs(id: Option<i64>, active: NicheTab) -> impl IntoView {
    let tab = move |tab: NicheTab, label: &'static str, path: fn(i64) -> String| match (
        active == tab,
        id,
    ) {
        (true, _) => view! { <Tab label active=true /> }.into_any(),
        (false, Some(id)) => view! { <Tab label href=path(id) /> }.into_any(),
        (false, None) => view! { <Tab label /> }.into_any(),
    };
    view! {
        <Tabs label="Pengaturan Niche">
            {tab(NicheTab::General, "Umum", niche_path)}
            {tab(NicheTab::Style, "Gaya & Suara", niche_style_path)}
            {tab(NicheTab::ReviewGate, "Review Gate", review_gates_path)}
            {tab(NicheTab::Characters, "Characters", characters_path)}
            {tab(NicheTab::Schedule, "Jadwal", schedule_path)}
            {tab(NicheTab::Music, "Musik & SFX", music_settings_path)}
        </Tabs>
    }
}

/// A form section: a titled surface card (e.g. S1-07 `o3dFUM`).
#[component]
pub(crate) fn Card(
    pencil_id: &'static str,
    title: &'static str,
    description: &'static str,
    children: Children,
) -> impl IntoView {
    view! {
        <section
            data-pencil-id=pencil_id
            class="flex w-full flex-col gap-[var(--space-4)] p-[var(--space-5)] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
        >
            <div class="flex flex-col gap-[var(--space-1)]">
                <h2 class="text-[16px] font-medium text-[color:var(--text-primary)]">{title}</h2>
                <p class="text-[length:var(--text-sm)] text-[color:var(--text-muted)]">
                    {description}
                </p>
            </div>
            {children()}
        </section>
    }
}

/// S1-07 `XP5J9`: names the current Story Template and can reset it to
/// Studio's default.
#[component]
fn TemplatePicker(
    beats: RwSignal<Vec<BeatRow>>,
    data: StoredValue<NicheEditorData>,
    new_row: impl Fn(StoryBeatForm) -> BeatRow + Copy + Send + Sync + 'static,
) -> impl IntoView {
    const CURRENT: &str = "current";
    const DEFAULT: &str = "default";
    let chain = |names: Vec<String>| names.join(" → ");
    let default_chain = move || {
        data.with_value(|d| {
            chain(
                d.default_story_template
                    .iter()
                    .map(|b| b.name.clone())
                    .collect(),
            )
        })
    };
    let current_chain =
        move || beats.with(|rows| chain(rows.iter().map(|row| row.name.get()).collect()));
    let choice = RwSignal::new(CURRENT.to_owned());
    let options = Signal::derive(move || {
        let current = current_chain();
        let default = default_chain();
        if current == default {
            vec![(CURRENT.to_owned(), current)]
        } else {
            vec![
                (CURRENT.to_owned(), format!("Kustom: {current}")),
                (
                    DEFAULT.to_owned(),
                    format!("Kembalikan ke default: {default}"),
                ),
            ]
        }
    });
    Effect::new(move |_| {
        if choice.get() == DEFAULT {
            let rows = data.with_value(|d| d.default_story_template.clone());
            beats.set(rows.into_iter().map(new_row).collect());
            choice.set(CURRENT.to_owned());
        }
    });
    view! { <Select label="Story Template" name="story_template" value=choice options /> }
}

#[component]
fn FormatCard(
    language: RwSignal<String>,
    aspect_ratio: RwSignal<String>,
    duration: RwSignal<u32>,
    data: StoredValue<NicheEditorData>,
    error: Signal<Option<String>>,
) -> impl IntoView {
    let word_budget = move || {
        let language = language.get();
        let (budget, words_per_minute) = data.with_value(|d| {
            (
                d.word_budget(duration.get(), &language),
                d.words_per_minute(&language),
            )
        });
        let per_second = format!("{:.1}", f64::from(words_per_minute) / 60.0).replace('.', ",");
        format!(
            "Word Budget ≈ {budget} kata ({per_second} kata/detik untuk {})",
            language_name(&language)
        )
    };
    let tick = |seconds: u32| {
        let left = f64::from(seconds - MIN_DURATION_SECONDS) * 100.0
            / f64::from(MAX_DURATION_SECONDS - MIN_DURATION_SECONDS);
        let shift = match seconds {
            MIN_DURATION_SECONDS => "0%",
            MAX_DURATION_SECONDS => "-100%",
            _ => "-50%",
        };
        view! {
            <span
                class="absolute whitespace-nowrap"
                style=format!("left: {left}%; transform: translateX({shift})")
            >
                {duration_label(seconds)}
            </span>
        }
    };
    view! {
        <Card
            pencil_id="ZUy8a"
            title="Format default"
            description="Bisa di-override per Produksi."
        >
            <div data-pencil-id="VoEAO" class="flex w-full flex-wrap gap-[var(--space-5)]">
                <div data-pencil-id="Lyegw" class="flex flex-col gap-[var(--space-2)]">
                    <span class="text-[length:var(--text-sm)] font-medium text-[color:var(--text-secondary)]">
                        "Rasio"
                    </span>
                    <SegmentedControl label="Rasio">
                        <Segment
                            label="9:16 Vertikal"
                            icon=IconName::Smartphone
                            active=Signal::derive(move || aspect_ratio.get() == VERTICAL)
                            on_select=Callback::new(move |()| aspect_ratio.set(VERTICAL.to_owned()))
                        />
                        <Segment
                            label="16:9 Horizontal"
                            icon=IconName::Monitor
                            active=Signal::derive(move || aspect_ratio.get() == HORIZONTAL)
                            on_select=Callback::new(move |()| {
                                aspect_ratio.set(HORIZONTAL.to_owned())
                            })
                        />
                    </SegmentedControl>
                </div>
                <div data-pencil-id="Leff1" class="flex min-w-[280px] flex-1 flex-col gap-[10px]">
                    <div class="flex w-full justify-between">
                        <label
                            for="duration_seconds"
                            class="text-[length:var(--text-sm)] font-medium text-[color:var(--text-secondary)]"
                        >
                            "Durasi target"
                        </label>
                        <span class="font-[family-name:var(--font-mono)] text-[length:var(--text-sm)] text-[color:var(--text-primary)]">
                            {move || format!("{} · ±10%", duration_label(duration.get()))}
                        </span>
                    </div>
                    <input
                        id="duration_seconds"
                        name="duration_seconds"
                        type="range"
                        min=MIN_DURATION_SECONDS
                        max=MAX_DURATION_SECONDS
                        step=DURATION_STEP_SECONDS
                        value=duration.get_untracked()
                        prop:value=move || duration.get().to_string()
                        on:input=move |ev| {
                            if let Ok(seconds) = event_target_value(&ev).parse() {
                                duration.set(seconds);
                            }
                        }
                        aria-valuetext=move || duration_label(duration.get())
                        class="h-[20px] w-full cursor-pointer accent-[var(--accent)]"
                    />
                    <div
                        data-pencil-id="DOZ3b"
                        aria-hidden="true"
                        class="relative h-[14px] w-full font-[family-name:var(--font-mono)] text-[length:var(--text-2xs)] text-[color:var(--text-muted)]"
                    >
                        {tick(15)}
                        {tick(60)}
                        {tick(90)}
                        {tick(120)}
                        {tick(180)}
                    </div>
                    <p class="text-[length:var(--text-xs)] text-[color:var(--danger)] empty:hidden">
                        {move || error.get()}
                    </p>
                </div>
            </div>
            <p
                data-pencil-id="U6b1n"
                class="text-[length:var(--text-xs)] text-[color:var(--text-muted)]"
            >
                {word_budget}
            </p>
        </Card>
    }
}

/// The icon the design gives a beat (S1-07 `rtOUv`…`DpNzZ`).
fn beat_icon(name: &str) -> IconName {
    match name.trim().to_lowercase().as_str() {
        "hook" => IconName::Zap,
        "build" => IconName::TrendingUp,
        "payoff" => IconName::Sparkles,
        "cta" => IconName::Megaphone,
        _ => IconName::CircleDot,
    }
}

#[component]
fn StoryTemplateCard(
    beats: RwSignal<Vec<BeatRow>>,
    new_row: impl Fn(StoryBeatForm) -> BeatRow + Copy + Send + Sync + 'static,
    errors: Memo<Vec<NicheFieldError>>,
    empty_error: Signal<Option<String>>,
) -> impl IntoView {
    let dragging = RwSignal::new(None::<u64>);
    let position = move |key: u64| beats.with(|rows| rows.iter().position(|row| row.key == key));
    let move_to = move |key: u64, to: usize| {
        beats.update(|rows| {
            if let Some(from) = rows.iter().position(|row| row.key == key) {
                let row = rows.remove(from);
                rows.insert(to.min(rows.len()), row);
            }
        });
    };
    let add = move |_| {
        beats.update(|rows| {
            rows.push(new_row(StoryBeatForm {
                name: String::new(),
                description: String::new(),
                optional: false,
            }));
        });
    };
    let row_view = move |row: BeatRow| {
        let key = row.key;
        let name_missing = move || {
            position(key).is_some_and(|index| {
                errors.with(|errors| errors.contains(&NicheFieldError::StoryBeatName(index)))
            })
        };
        let row_class = move || {
            if name_missing() {
                "flex w-full items-center gap-[var(--space-3)] px-[var(--space-3)] py-[10px] rounded-[var(--radius-sm)] bg-[var(--bg-raised)] border border-[color:var(--danger)]"
            } else if dragging.get() == Some(key) {
                "flex w-full items-center gap-[var(--space-3)] px-[var(--space-3)] py-[10px] rounded-[var(--radius-sm)] bg-[var(--bg-raised)] border border-[color:var(--accent-border)] opacity-60"
            } else {
                "flex w-full items-center gap-[var(--space-3)] px-[var(--space-3)] py-[10px] rounded-[var(--radius-sm)] bg-[var(--bg-raised)] border border-[color:var(--border)]"
            }
        };
        let optional_class = move || {
            if row.optional.get() {
                "shrink-0 cursor-pointer rounded-[var(--radius-pill)] px-[var(--space-2)] py-[2px] text-[length:var(--text-2xs)] bg-[var(--accent-soft)] text-[color:var(--accent-hover)]"
            } else {
                "shrink-0 cursor-pointer rounded-[var(--radius-pill)] px-[var(--space-2)] py-[2px] text-[length:var(--text-2xs)] text-[color:var(--text-muted)] hover:text-[color:var(--text-secondary)]"
            }
        };
        let label = move || {
            let name = row.name.get();
            if name.trim().is_empty() {
                "beat tanpa nama".to_owned()
            } else {
                name
            }
        };
        view! {
            <li
                draggable="true"
                class=row_class
                on:dragstart=move |ev: DragEvent| {
                    dragging.set(Some(key));
                    // Firefox only starts a drag that carries data.
                    if let Some(transfer) = ev.data_transfer() {
                        let _ = transfer.set_data("text/plain", &row.name.get_untracked());
                    }
                }
                on:dragend=move |_| dragging.set(None)
                on:dragover=move |ev: DragEvent| ev.prevent_default()
                on:drop=move |ev: DragEvent| {
                    ev.prevent_default();
                    if let (Some(dragged), Some(to)) = (dragging.get(), position(key)) {
                        move_to(dragged, to);
                    }
                    dragging.set(None);
                }
            >
                <button
                    type="button"
                    aria-label=move || format!("Pindahkan {}", label())
                    title="Seret, atau pakai panah atas/bawah"
                    class="flex cursor-grab text-[color:var(--text-muted)] hover:text-[color:var(--text-secondary)]"
                    on:keydown=move |ev: KeyboardEvent| {
                        let Some(index) = position(key) else { return };
                        match ev.key().as_str() {
                            "ArrowUp" if index > 0 => {
                                ev.prevent_default();
                                move_to(key, index - 1);
                            }
                            "ArrowDown" => {
                                ev.prevent_default();
                                move_to(key, index + 1);
                            }
                            _ => {}
                        }
                    }
                >
                    <Icon name=IconName::GripVertical size=14 />
                </button>
                <span class="flex text-[color:var(--accent-hover)]">
                    {move || view! { <Icon name=beat_icon(&row.name.get()) /> }}
                </span>
                <input
                    aria-label="Nama beat"
                    placeholder="Nama beat"
                    aria-invalid=move || name_missing().to_string()
                    bind:value=row.name
                    class="w-[160px] shrink-0 bg-transparent outline-none text-[length:var(--text-body)] font-medium text-[color:var(--text-primary)] placeholder:text-[color:var(--text-muted)]"
                />
                <input
                    aria-label=move || format!("Keterangan {}", label())
                    placeholder="Keterangan untuk penulis"
                    bind:value=row.description
                    class="min-w-0 flex-1 bg-transparent outline-none text-[length:var(--text-sm)] text-[color:var(--text-secondary)] placeholder:text-[color:var(--text-muted)]"
                />
                <button
                    type="button"
                    aria-pressed=move || row.optional.get().to_string()
                    title="Beat opsional boleh dilewati penulis"
                    class=optional_class
                    on:click=move |_| row.optional.update(|optional| *optional = !*optional)
                >
                    "opsional"
                </button>
                <button
                    type="button"
                    aria-label=move || format!("Hapus {}", label())
                    class="flex cursor-pointer text-[color:var(--text-muted)] hover:text-[color:var(--text-primary)]"
                    on:click=move |_| beats.update(|rows| rows.retain(|r| r.key != key))
                >
                    <Icon name=IconName::X size=14 />
                </button>
            </li>
        }
    };
    view! {
        <Card
            pencil_id="CYCd7"
            title="Story Template"
            description="Urutan beat yang wajib diikuti setiap Story di Niche ini."
        >
            <ol class="flex w-full flex-col gap-[var(--space-4)]">
                <For each=move || beats.get() key=|row| row.key children=row_view />
            </ol>
            <p class="text-[length:var(--text-xs)] text-[color:var(--danger)] empty:hidden">
                {move || empty_error.get()}
            </p>
            <div>
                <button
                    data-pencil-id="Ktt9o"
                    type="button"
                    on:click=add
                    class="inline-flex cursor-pointer items-center gap-[var(--space-2)] px-[14px] py-[6px] rounded-[var(--radius-pill)] text-[length:var(--text-sm)] font-medium text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)]"
                >
                    <Icon name=IconName::Plus size=14 />
                    "Tambah beat"
                </button>
            </div>
        </Card>
    }
}

/// The Content Rules that bind every Story of every Niche.
const FIXED_CONTENT_RULES: [&str; 3] = [
    "Tidak menggambarkan orang nyata yang bisa dikenali",
    "Tidak memakai karakter atau merek berhak cipta",
    "Klaim faktual wajib bersumber di Trend Evidence",
];

#[component]
fn ContentRulesCard(
    avoid_list: RwSignal<Vec<String>>,
    avoid_draft: RwSignal<String>,
) -> impl IntoView {
    let add_draft = move || {
        let topic = avoid_draft.get().trim().to_owned();
        if !topic.is_empty() {
            avoid_list.update(|list| {
                if !list
                    .iter()
                    .any(|t| t.to_lowercase() == topic.to_lowercase())
                {
                    list.push(topic);
                }
            });
        }
        avoid_draft.set(String::new());
    };
    let on_keydown = move |ev: KeyboardEvent| match ev.key().as_str() {
        "Enter" | "," => {
            ev.prevent_default();
            add_draft();
        }
        "Backspace" if avoid_draft.with(String::is_empty) => {
            avoid_list.update(|list| {
                list.pop();
            });
        }
        _ => {}
    };
    view! {
        <Card
            pencil_id="c9BzD"
            title="Content Rules"
            description="Aturan tetap berlaku untuk semua Niche. Tambahkan daftar hindari khusus Niche ini."
        >
            <ul data-pencil-id="Ft5iJ" class="flex flex-col gap-[var(--space-2)]">
                {FIXED_CONTENT_RULES
                    .into_iter()
                    .map(|rule| {
                        view! {
                            <li class="flex items-center gap-[var(--space-2)] text-[length:var(--text-sm)] text-[color:var(--text-secondary)]">
                                <Icon
                                    name=IconName::ShieldCheck
                                    size=14
                                    class="text-[color:var(--success)]"
                                />
                                {rule}
                            </li>
                        }
                    })
                    .collect_view()}
            </ul>
            <label
                for="avoid_topic"
                class="text-[length:var(--text-sm)] font-medium text-[color:var(--text-secondary)]"
            >
                "Daftar hindari"
            </label>
            <div
                data-pencil-id="w54Yiz"
                class="flex w-full flex-wrap items-center gap-[var(--space-2)] p-[10px] rounded-[var(--radius-sm)] bg-[var(--surface)] border border-[color:var(--border)] focus-within:border-[color:var(--accent)]"
            >
                <For
                    each=move || avoid_list.get()
                    key=|topic| topic.clone()
                    children=move |topic| {
                        let remove = topic.clone();
                        view! {
                            <Chip
                                label=topic.clone()
                                icon=IconName::X
                                icon_label=format!("Hapus {topic}")
                                on_icon_click=Callback::new(move |()| {
                                    avoid_list.update(|list| list.retain(|t| *t != remove))
                                })
                            />
                        }
                    }
                />
                <input
                    id="avoid_topic"
                    placeholder="Tambah topik…"
                    bind:value=avoid_draft
                    on:keydown=on_keydown
                    on:blur=move |_| add_draft()
                    class="min-w-[120px] flex-1 bg-transparent outline-none text-[length:var(--text-sm)] text-[color:var(--text-primary)] placeholder:text-[color:var(--text-muted)]"
                />
            </div>
        </Card>
    }
}

/// S1-07 `X6eR5i` · Ringkasan, with the Video Budget field.
#[component]
fn Summary(
    language: RwSignal<String>,
    aspect_ratio: RwSignal<String>,
    duration: RwSignal<u32>,
    budget: RwSignal<String>,
    budget_error: Signal<Option<String>>,
) -> impl IntoView {
    let row = |key: &'static str, value: Signal<String>| {
        view! {
            <div class="flex w-full justify-between text-[length:var(--text-sm)]">
                <dt class="text-[color:var(--text-muted)]">{key}</dt>
                <dd class="font-[family-name:var(--font-mono)] text-[color:var(--text-secondary)]">
                    {value}
                </dd>
            </div>
        }
    };
    view! {
        <aside
            data-pencil-id="X6eR5i"
            class="flex w-[340px] shrink-0 flex-col gap-[var(--space-4)] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] bg-gradient-card-glow border border-[color:var(--accent-border)]"
        >
            <h2 class="text-[15px] font-medium text-[color:var(--text-primary)]">"Ringkasan"</h2>
            <dl class="flex flex-col gap-[var(--space-4)]">
                {row("Rasio", Signal::derive(move || aspect_ratio.get()))}
                {row("Durasi", Signal::derive(move || duration_label(duration.get())))}
                {row(
                    "Bahasa",
                    Signal::derive(move || {
                        if language.get() == ENGLISH { "Inggris" } else { "Indonesia" }.to_owned()
                    }),
                )}
                {row("Video Budget", Signal::derive(move || format!("${}", budget.get().trim())))}
            </dl>
            <hr class="border-[color:var(--border)]" />
            <Input
                label="Video Budget (USD)"
                name="video_budget"
                value=budget
                help="Batas biaya satu Produksi."
                error=budget_error
            />
        </aside>
    }
}
