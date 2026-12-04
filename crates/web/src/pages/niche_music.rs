use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;

use super::niche_editor::{NicheNotFound, NicheTab, NicheTabs};
use crate::components::{Alert, AlertTone, AudioPlayer, Button, Icon, IconName, TopBar};
use crate::niche_music::{
    MusicEditorData, MusicModeChoice, MusicSettingsForm, SaveMusicOutcome, SaveMusicSettings,
    ducking_label, load_music_settings,
};
use crate::niche_style::MusicFolderCheck;
use crate::niches::NicheFieldError;

/// `/niche/:id/musik` · S5-01 Niche Editor · Musik & SFX (`lab9Q`).
#[component]
pub fn EditNicheMusic() -> impl IntoView {
    let params = use_params_map();
    // A path segment that is not a number names no Niche.
    let id = move || {
        params.with(|p| {
            p.get("id")
                .and_then(|id| id.parse::<i64>().ok())
                .unwrap_or(-1)
        })
    };
    let data = Resource::new(id, load_music_settings);
    view! {
        <Title text="Musik & SFX · AI Video Studio" />
        <Suspense fallback=|| view! { <TopBar crumbs=vec!["Niche"] title="Niche" /> }>
            {move || Suspend::new(async move {
                match data.await {
                    Ok(Some(data)) => view! { <MusicEditor id=id() data /> }.into_any(),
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
fn MusicEditor(id: i64, data: MusicEditorData) -> impl IntoView {
    let MusicEditorData {
        niche_name,
        form,
        generated_estimate,
        library_folder,
        library,
        min_ducking_db,
        max_ducking_db,
        latest,
    } = data;
    let mode = RwSignal::new(form.mode);
    let ducking = RwSignal::new(form.ducking_db);

    let save = ServerAction::<SaveMusicSettings>::new();
    let outcome = move || save.value().get().and_then(Result::ok);
    let on_submit = move |ev: SubmitEvent| {
        ev.prevent_default();
        save.dispatch(SaveMusicSettings {
            id,
            form: MusicSettingsForm {
                mode: mode.get_untracked(),
                ducking_db: ducking.get_untracked(),
            },
        });
    };
    let status = move || {
        if save.value().with(|v| matches!(v, Some(Err(_)))) {
            return Some(view! {
                <Alert
                    tone=AlertTone::Danger
                    title="Pengaturan musik belum tersimpan"
                    description="Terjadi kesalahan di server. Coba lagi sebentar lagi."
                />
            });
        }
        match outcome()? {
            SaveMusicOutcome::Saved => Some(view! {
                <Alert
                    tone=AlertTone::Success
                    title="Pengaturan musik tersimpan"
                    description="Berlaku untuk langkah musik dan penggabungan berikutnya di Niche ini."
                />
            }),
            SaveMusicOutcome::Invalid(errors) => {
                let description = if errors.contains(&NicheFieldError::MusicLibrary) {
                    "Atur folder library musik di tab Gaya & Suara dulu."
                } else {
                    "Pilih volume musik saat Line diucapkan dalam rentang slider."
                };
                Some(view! {
                    <Alert
                        tone=AlertTone::Danger
                        title="Pengaturan musik belum tersimpan"
                        description=description
                    />
                })
            }
            SaveMusicOutcome::NotFound => Some(view! {
                <Alert
                    tone=AlertTone::Danger
                    title="Niche tidak ditemukan"
                    description="Niche ini sudah tidak ada."
                />
            }),
        }
    };

    let library_note = match (&library_folder, &library) {
        (Some(folder), Some(MusicFolderCheck::Usable { track_count, .. })) => {
            format!("{folder} · {track_count} track")
        }
        (Some(folder), Some(check)) => format!("{folder} · {}", check.summary()),
        (Some(folder), None) => folder.clone(),
        (None, _) => "Belum ada folder library · atur di tab Gaya & Suara".to_owned(),
    };
    let has_library = library_folder.is_some();
    let sources = view! {
        <div
            data-pencil-id="p9Wte"
            role="radiogroup"
            aria-label="Sumber Background Music"
            class="flex flex-col gap-[var(--space-2)]"
        >
            <SourceOption
                pencil_id="Iw2VR"
                choice=MusicModeChoice::GeneratedOrLibrary
                selected=mode
                icon=IconName::Sparkles
                title="Generate AI, library sebagai cadangan"
                description=format!(
                    "ElevenLabs Music · lisensi komersial aman · ≈ {generated_estimate}/video",
                )
                disabled=false
            />
            <SourceOption
                pencil_id="IXw5P"
                choice=MusicModeChoice::Generated
                selected=mode
                icon=IconName::WandSparkles
                title="Hanya generate AI"
                description="Produksi berhenti di langkah musik bila generate gagal".to_owned()
                disabled=false
            />
            <SourceOption
                pencil_id="u0fWWv"
                choice=MusicModeChoice::Library
                selected=mode
                icon=IconName::FolderOpen
                title="Hanya library lokal"
                description=library_note
                disabled=!has_library && form.mode != MusicModeChoice::Library
            />
        </div>
    }
    .into_any();
    let preview = match latest {
        Some(latest) => view! {
            <AudioPlayer src=Some(latest.src) label="Putar musik terakhir" class="w-full" />
            <p class="text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                {latest.meta}
            </p>
        }
        .into_any(),
        None => view! {
            <p class="text-[13px] text-[color:var(--text-muted)]">
                "Belum ada Produksi dengan Background Music di Niche ini."
            </p>
        }
        .into_any(),
    };
    let right = view! {
        <div data-pencil-id="nz2Yv" class="flex w-[380px] flex-col gap-[var(--space-5)]">
            <section
                data-pencil-id="EU8GE"
                class="flex w-full flex-col gap-[var(--space-4)] p-[var(--space-5)] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
            >
                <h2 class="text-[16px] font-medium text-[color:var(--text-primary)]">
                    "Pratinjau musik terakhir"
                </h2>
                {preview}
            </section>
        </div>
    }
        .into_any();
    let ducking_control =
        view! { <DuckingControl ducking min=min_ducking_db max=max_ducking_db /> }.into_any();

    view! {
        <form
            novalidate
            on:submit=on_submit
            data-pencil-id="lab9Q"
            class="flex min-h-0 flex-1 flex-col"
        >
            <TopBar crumbs=vec!["Niche".to_owned(), niche_name.clone()] title=niche_name>
                <Button button_type="submit" icon=IconName::Check disabled=save.pending()>
                    "Simpan"
                </Button>
            </TopBar>
            <main
                data-pencil-id="GOsfr"
                class="flex flex-1 flex-col gap-[var(--space-5)] overflow-y-auto p-[var(--space-6)]"
            >
                <NicheTabs id=Some(id) active=NicheTab::Music />
                {status}
                <div data-pencil-id="A3tPl" class="flex w-full flex-wrap items-start gap-[var(--space-5)]">
                    <div data-pencil-id="j1rAIy" class="flex min-w-[420px] flex-1 flex-col gap-[var(--space-5)]">
                        <section
                            data-pencil-id="M8NIT"
                            class="flex w-full flex-col gap-[var(--space-4)] p-[var(--space-5)] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
                        >
                            <div class="flex flex-col gap-[var(--space-1)]">
                                <h2 class="text-[16px] font-medium text-[color:var(--text-primary)]">
                                    "Background Music"
                                </h2>
                                <p class="text-[13px] text-[color:var(--text-muted)]">
                                    "Mood diambil dari Story. Musik selalu dikecilkan otomatis saat ada Line."
                                </p>
                            </div>
                            {sources}
                            {ducking_control}
                        </section>
                    </div>
                    {right}
                </div>
            </main>
        </form>
    }
}

/// S5-01 source option (`Iw2VR`, `IXw5P`, `u0fWWv`): a radio card. The
/// chosen one is tinted with the accent.
#[component]
fn SourceOption(
    pencil_id: &'static str,
    choice: MusicModeChoice,
    selected: RwSignal<MusicModeChoice>,
    icon: IconName,
    title: &'static str,
    description: String,
    disabled: bool,
) -> impl IntoView {
    let checked = move || selected.get() == choice;
    let card_class = move || match (checked(), disabled) {
        (true, _) => {
            "flex w-full cursor-pointer items-center gap-[var(--space-3)] p-[14px] rounded-[var(--radius-md)] bg-[var(--accent-soft)] border border-[color:var(--accent-border)]"
        }
        (false, false) => {
            "flex w-full cursor-pointer items-center gap-[var(--space-3)] p-[14px] rounded-[var(--radius-md)] bg-[var(--bg-raised)] border border-[color:var(--border)]"
        }
        (false, true) => {
            "flex w-full cursor-not-allowed items-center gap-[var(--space-3)] p-[14px] rounded-[var(--radius-md)] bg-[var(--bg-raised)] border border-[color:var(--border)] opacity-60"
        }
    };
    let radio_class = move || {
        if checked() {
            "size-[18px] shrink-0 rounded-[var(--radius-pill)] bg-[var(--text-primary)] border-[5px] border-[color:var(--accent)]"
        } else {
            "size-[18px] shrink-0 rounded-[var(--radius-pill)] bg-[var(--surface)] border border-[color:var(--border-strong)]"
        }
    };
    let icon_class = move || {
        if checked() {
            "text-[color:var(--accent-hover)]".to_owned()
        } else {
            "text-[color:var(--text-secondary)]".to_owned()
        }
    };
    view! {
        <label data-pencil-id=pencil_id class=card_class>
            <input
                type="radio"
                name="music_source"
                class="sr-only"
                prop:checked=checked
                disabled=disabled
                on:change=move |_| selected.set(choice)
            />
            <span aria-hidden="true" class=radio_class></span>
            {move || view! { <Icon name=icon size=16 class=icon_class() /> }}
            <span class="flex min-w-0 flex-1 flex-col gap-[2px]">
                <span class="text-[14px] font-medium text-[color:var(--text-primary)]">{title}</span>
                <span class="text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                    {description}
                </span>
            </span>
        </label>
    }
    .into_any()
}

/// Lines and the pauses between them in the timeline preview, as relative
/// widths, after the design (`X8nzzr`): `true` while a Line is spoken.
const PREVIEW: [(u32, bool); 9] = [
    (60, true),
    (10, false),
    (90, true),
    (20, false),
    (70, true),
    (10, false),
    (110, true),
    (20, false),
    (80, true),
];
/// Full height of a timeline preview bar, in px.
const BAR: f64 = 14.0;

/// S5-01 `TN2dx` · Ducking: the music volume while a Line is spoken, and a
/// timeline preview whose music bars sink under the Lines as it is turned
/// down.
#[component]
fn DuckingControl(ducking: RwSignal<u8>, min: u8, max: u8) -> impl IntoView {
    // Down 18 dB shows the design's 4 px; the bar never disappears.
    let ducked_height = move || (BAR - f64::from(ducking.get()) * 10.0 / 18.0).max(1.0);
    let track = |speaking_track: bool| {
        PREVIEW
            .iter()
            .map(|&(width, speaking)| {
                let height = move || match (speaking_track, speaking) {
                    (true, true) => BAR,
                    (true, false) => 0.0,
                    (false, true) => ducked_height(),
                    (false, false) => BAR,
                };
                let class = if speaking_track {
                    "rounded-[2px] bg-[var(--warning)]"
                } else {
                    "rounded-[2px] bg-[var(--accent)]"
                };
                view! {
                    <span
                        class=class
                        style:flex-grow=width.to_string()
                        style:flex-basis="0"
                        style:height=move || format!("{}px", height())
                    ></span>
                }
            })
            .collect_view()
    };
    view! {
        <div data-pencil-id="TN2dx" class="flex w-full flex-col gap-[10px]">
            <div data-pencil-id="W4aL3Y" class="flex w-full items-center justify-between">
                <label
                    for="music-ducking"
                    class="text-[13px] font-medium text-[color:var(--text-secondary)]"
                >
                    "Volume musik saat Line diucapkan"
                </label>
                <span class="font-mono text-[13px] text-[color:var(--text-primary)]">
                    {move || ducking_label(ducking.get())}
                </span>
            </div>
            <input
                id="music-ducking"
                data-pencil-id="EaF63"
                type="range"
                name="ducking_db"
                min=min
                max=max
                step="1"
                class="h-[20px] w-full cursor-pointer accent-[color:var(--accent)]"
                aria-valuetext=move || ducking_label(ducking.get())
                prop:value=move || ducking.get().to_string()
                on:input=move |ev| {
                    if let Ok(value) = event_target_value(&ev).parse::<u8>() {
                        ducking.set(value);
                    }
                }
            />
            <div
                data-pencil-id="btVkW"
                aria-label="Pratinjau timeline"
                class="flex w-full flex-col gap-[6px] p-[12px] rounded-[var(--radius-sm)] bg-[var(--bg-raised)] border border-[color:var(--border)]"
            >
                <div data-pencil-id="yKoNV" class="flex w-full items-center gap-[var(--space-2)]">
                    <span class="w-[60px] shrink-0 text-[11px] text-[color:var(--text-muted)]">
                        "Suara"
                    </span>
                    <div class="flex h-[14px] flex-1 items-end gap-[3px]">{track(true)}</div>
                </div>
                <div data-pencil-id="wJb3L" class="flex w-full items-center gap-[var(--space-2)]">
                    <span class="w-[60px] shrink-0 text-[11px] text-[color:var(--text-muted)]">
                        "Musik"
                    </span>
                    <div class="flex h-[14px] flex-1 items-end gap-[3px]">{track(false)}</div>
                </div>
            </div>
        </div>
    }
    .into_any()
}
