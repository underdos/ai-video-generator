use std::time::Duration;

use leptos::html;
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::components::A;
use leptos_router::hooks::{use_params_map, use_query_map};

use super::niche_editor::{NicheNotFound, NicheTab, NicheTabs};
use crate::components::{
    Alert, AlertTone, AudioPlayer, Button, ButtonKind, ButtonSize, CharacterCard, Icon, IconName,
    Input, Select, Textarea, TopBar,
};
use crate::niche_style::{
    NarratorVoiceForm, NarratorVoicesOutcome, SETTINGS_PATH, VoiceOption, list_narrator_voices,
};
use crate::recurring_characters::{
    CharacterActionOutcome, CharacterFieldError, CharacterForm, CharacterView, CharactersData,
    DeleteCharacter, LoadCharacters, RegenerateReference, SaveCharacter, SaveCharacterOutcome,
    UPLOAD_FIELD, UploadOutcome, load_characters, reference_upload_path,
};

/// How often the tab checks back while a Character Reference is made.
const POLL: Duration = Duration::from_secs(2);

const SERVER_ERROR: &str = "Terjadi kesalahan di server. Coba lagi sebentar lagi.";

/// `/niche/:id/characters` · S3-01 Niche Editor · Characters (`dTwU8`).
#[component]
pub fn EditNicheCharacters() -> impl IntoView {
    let params = use_params_map();
    // A path segment that is not a number names no Niche.
    let id = move || {
        params.with(|p| {
            p.get("id")
                .and_then(|id| id.parse::<i64>().ok())
                .unwrap_or(-1)
        })
    };
    let data = Resource::new(id, load_characters);
    view! {
        <Title text="Characters · AI Video Studio" />
        <Suspense fallback=|| view! { <TopBar crumbs=vec!["Niche"] title="Niche" /> }>
            {move || Suspend::new(async move {
                match data.await {
                    Ok(Some(data)) => view! { <CharactersTab id=id() data /> }.into_any(),
                    Ok(None) => view! { <NicheNotFound /> }.into_any(),
                    Err(_) => {
                        view! {
                            <TopBar crumbs=vec!["Niche"] title="Niche" />
                            <main class="flex-1 p-[var(--space-6)]">
                                <Alert
                                    tone=AlertTone::Danger
                                    title="Characters tidak bisa dimuat"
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

/// The editor's fields, for the selected Recurring Character or a new one.
#[derive(Clone, Copy)]
struct Fields {
    name: RwSignal<String>,
    look: RwSignal<String>,
    role: RwSignal<String>,
    /// The chosen ElevenLabs voice id; empty for none.
    voice_id: RwSignal<String>,
    /// The voice the Character had when it was opened, kept visible even
    /// when ElevenLabs no longer lists it.
    saved_voice: RwSignal<Option<NarratorVoiceForm>>,
}

impl Fields {
    fn new(character: Option<&CharacterView>) -> Self {
        let fields = Self {
            name: RwSignal::new(String::new()),
            look: RwSignal::new(String::new()),
            role: RwSignal::new(String::new()),
            voice_id: RwSignal::new(String::new()),
            saved_voice: RwSignal::new(None),
        };
        fields.fill(character);
        fields
    }

    fn fill(self, character: Option<&CharacterView>) {
        let character = character.cloned();
        self.name.set(
            character
                .as_ref()
                .map(|c| c.name.clone())
                .unwrap_or_default(),
        );
        self.look.set(
            character
                .as_ref()
                .map(|c| c.look.clone())
                .unwrap_or_default(),
        );
        self.role.set(
            character
                .as_ref()
                .map(|c| c.role.clone())
                .unwrap_or_default(),
        );
        let voice = character.and_then(|c| c.voice);
        self.voice_id
            .set(voice.as_ref().map(|v| v.id.clone()).unwrap_or_default());
        self.saved_voice.set(voice);
    }

    fn form(self, voices: &[VoiceOption]) -> CharacterForm {
        let id = self.voice_id.get_untracked();
        let voice = (!id.is_empty()).then(|| {
            let name = voices
                .iter()
                .find(|voice| voice.id == id)
                .map(|voice| voice.name.clone())
                .or_else(|| {
                    self.saved_voice
                        .get_untracked()
                        .filter(|saved| saved.id == id)
                        .map(|saved| saved.name)
                })
                .unwrap_or_default();
            NarratorVoiceForm { id, name }
        });
        CharacterForm {
            name: self.name.get_untracked(),
            look: self.look.get_untracked(),
            role: self.role.get_untracked(),
            voice,
        }
    }
}

#[component]
fn CharactersTab(id: i64, data: CharactersData) -> impl IntoView {
    let CharactersData {
        niche_name,
        language,
        characters,
    } = data;
    let query = use_query_map();
    let asked = query.with_untracked(|q| q.get("character").and_then(|c| c.parse::<i64>().ok()));
    let upload =
        query.with_untracked(|q| q.get("upload").and_then(|u| UploadOutcome::from_code(&u)));

    let initial = asked
        .filter(|asked| characters.iter().any(|c| c.id == *asked))
        .or_else(|| characters.first().map(|c| c.id));
    let fields = Fields::new(initial.and_then(|sel| characters.iter().find(|c| c.id == sel)));
    let characters = RwSignal::new(characters);
    // `None`: a new Recurring Character.
    let selected = RwSignal::new(initial);
    let voices = RwSignal::new(Vec::<VoiceOption>::new());
    let notice = RwSignal::new(upload.map(upload_notice));
    let errors = RwSignal::new(Vec::<CharacterFieldError>::new());

    let select = move |choice: Option<i64>| {
        selected.set(choice);
        characters.with_untracked(|all| {
            fields.fill(choice.and_then(|id| all.iter().find(|c| c.id == id)));
        });
        errors.set(Vec::new());
    };

    // Refreshes the list; while a Character Reference is made, keeps
    // checking back.
    let refresh = ServerAction::<LoadCharacters>::new();
    Effect::new(move |_| {
        if let Some(Ok(Some(data))) = refresh.value().get() {
            characters.set(data.characters);
        }
    });
    Effect::new(move |_| {
        let busy = characters.with(|all| all.iter().any(|c| c.generating));
        if busy {
            set_timeout(
                move || {
                    refresh.dispatch(LoadCharacters { id });
                },
                POLL,
            );
        }
    });

    let save = ServerAction::<SaveCharacter>::new();
    Effect::new(move |_| match save.value().get() {
        Some(Ok(SaveCharacterOutcome::Saved(saved))) => {
            let created = selected.get_untracked().is_none();
            selected.set(Some(saved));
            errors.set(Vec::new());
            notice.set(Some(Notice::success(if created {
                "Character tersimpan · Character Reference sedang dibuat"
            } else {
                "Character tersimpan"
            })));
            refresh.dispatch(LoadCharacters { id });
        }
        Some(Ok(SaveCharacterOutcome::Invalid(found))) => {
            errors.set(found);
            notice.set(Some(Notice::danger(
                "Character belum tersimpan",
                "Periksa kolom yang ditandai merah.",
            )));
        }
        Some(Ok(SaveCharacterOutcome::NotFound)) => {
            notice.set(Some(Notice::danger(
                "Character tidak ditemukan",
                "Character atau Niche ini sudah tidak ada.",
            )));
            refresh.dispatch(LoadCharacters { id });
        }
        Some(Err(_)) => notice.set(Some(Notice::danger(
            "Character belum tersimpan",
            SERVER_ERROR,
        ))),
        None => {}
    });
    let on_save = move || {
        save.dispatch(SaveCharacter {
            niche: id,
            character: selected.get_untracked(),
            form: voices.with_untracked(|voices| fields.form(voices)),
        });
    };

    let delete = ServerAction::<DeleteCharacter>::new();
    Effect::new(move |_| match delete.value().get() {
        Some(Ok(CharacterActionOutcome::Done | CharacterActionOutcome::NotFound)) => {
            let gone = selected.get_untracked();
            let next = characters
                .with_untracked(|all| all.iter().find(|c| Some(c.id) != gone).map(|c| c.id));
            characters.update(|all| all.retain(|c| Some(c.id) != gone));
            select(next);
            notice.set(Some(Notice::success("Character dihapus")));
            refresh.dispatch(LoadCharacters { id });
        }
        Some(Ok(CharacterActionOutcome::Generating)) => {}
        Some(Err(_)) => notice.set(Some(Notice::danger(
            "Character belum dihapus",
            SERVER_ERROR,
        ))),
        None => {}
    });

    let regenerate = ServerAction::<RegenerateReference>::new();
    Effect::new(move |_| match regenerate.value().get() {
        Some(Ok(CharacterActionOutcome::Done)) => {
            refresh.dispatch(LoadCharacters { id });
        }
        Some(Ok(CharacterActionOutcome::Generating)) => notice.set(Some(Notice::danger(
            "Character Reference sedang dibuat",
            "Tunggu sampai selesai sebelum membuat ulang.",
        ))),
        Some(Ok(CharacterActionOutcome::NotFound)) => {
            refresh.dispatch(LoadCharacters { id });
        }
        Some(Err(_)) => notice.set(Some(Notice::danger(
            "Character Reference tidak bisa dibuat ulang",
            SERVER_ERROR,
        ))),
        None => {}
    });

    let current = Memo::new(move |_| {
        let sel = selected.get()?;
        characters.with(|all| all.iter().find(|c| c.id == sel).cloned())
    });
    let status = move || {
        notice.get().map(
            |Notice {
                 tone,
                 title,
                 description,
             }| {
                view! { <Alert tone title description /> }
            },
        )
    };

    let cards = move || {
        characters
            .get()
            .into_iter()
            .map(|character| {
                let this = character.id;
                let voice = character
                    .voice
                    .as_ref()
                    .map(|voice| format!("Suara: {}", voice.name))
                    .unwrap_or_else(|| "Belum ada suara".to_owned());
                let role = if character.role.is_empty() {
                    character.look.clone()
                } else {
                    character.role.clone()
                };
                view! {
                    <CharacterCard
                        name=character.name
                        role
                        voice
                        reference=character.reference
                        selected=Signal::derive(move || selected.get() == Some(this))
                        on:click=move |_| select(Some(this))
                    />
                }
            })
            .collect_view()
    };

    // Split into parts: one view this deep overflows the compiler's query depth.
    let list = view! {
        <section
            data-pencil-id="G9vJsF"
            class="flex w-full flex-col gap-[var(--space-3)] lg:w-[360px]"
        >
            <div data-pencil-id="c33Y6" class="flex flex-col gap-[var(--space-1)]">
                <h2 class="text-[16px] font-medium text-[color:var(--text-primary)]">
                    "Recurring Characters"
                </h2>
                <p class="text-[length:var(--text-sm)] leading-[1.5] text-[color:var(--text-muted)]">
                    "Tokoh tetap Niche ini — tampil & bersuara sama di setiap video. Character lain dibuat baru per Story."
                </p>
            </div>
            {cards}
            <button
                type="button"
                data-pencil-id="BaPod"
                aria-pressed=move || selected.get().is_none().to_string()
                on:click=move |_| select(None)
                class=move || {
                    if selected.get().is_none() {
                        "flex w-full cursor-pointer items-center justify-center gap-[var(--space-2)] p-[14px] rounded-[var(--radius-lg)] border border-dashed border-[color:var(--accent)] text-[length:var(--text-sm)] text-[color:var(--text-primary)]"
                    } else {
                        "flex w-full cursor-pointer items-center justify-center gap-[var(--space-2)] p-[14px] rounded-[var(--radius-lg)] border border-dashed border-[color:var(--border-strong)] text-[length:var(--text-sm)] text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)]"
                    }
                }
            >
                <Icon name=IconName::UserPlus />
                "Tambah Recurring Character"
            </button>
        </section>
    }
    .into_any();
    let editor = view! {
        <section
            data-pencil-id="nFmPY"
            aria-label="Character"
            class="flex min-w-[320px] flex-1 flex-col gap-[18px] p-[var(--space-5)] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
        >
            <div data-pencil-id="ZzOfO" class="flex w-full flex-wrap gap-[var(--space-5)]">
                <ReferencePanel current regenerate />
                <div data-pencil-id="F5yi9G" class="flex min-w-[260px] flex-1 flex-col gap-[14px]">
                    <Input
                        label="Nama"
                        name="character_name"
                        value=fields.name
                        placeholder="Mbah Sarmi"
                        error=field_error(errors, |e| matches!(e, CharacterFieldError::NameMissing | CharacterFieldError::NameTooLong(_) | CharacterFieldError::NameTaken))
                    />
                    <Textarea
                        label="Penampilan (untuk Character Reference)"
                        name="character_look"
                        value=fields.look
                        placeholder="Usia, wajah, rambut, pakaian, ciri khas."
                        error=field_error(errors, |e| matches!(e, CharacterFieldError::LookMissing))
                    />
                    <Textarea
                        label="Peran & sifat"
                        name="character_role"
                        value=fields.role
                        placeholder="Perannya di setiap cerita dan cara bicaranya."
                    />
                </div>
            </div>
            <VoicePicker language fields voices errors />
            <div
                data-pencil-id="CdFHh"
                class="flex w-full flex-wrap items-center justify-between gap-[var(--space-3)] pt-[14px] border-t border-[color:var(--border)]"
            >
                <span class="text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                    {move || match current.get() {
                        Some(character) => character.usage(),
                        None => "Character baru · belum muncul di video".to_owned(),
                    }}
                </span>
                <div data-pencil-id="G9jZIw" class="flex gap-[var(--space-2)]">
                    <DeleteButton selected delete />
                    <Button
                        size=ButtonSize::Sm
                        disabled=save.pending()
                        on:click=move |_| on_save()
                    >
                        "Simpan Character"
                    </Button>
                </div>
            </div>
        </section>
    }
    .into_any();
    let crumbs = vec!["Niche".to_owned(), niche_name.clone()];
    view! {
        <div data-pencil-id="dTwU8" class="flex min-h-0 flex-1 flex-col">
            <TopBar crumbs title=niche_name>
                <Button icon=IconName::Check disabled=save.pending() on:click=move |_| on_save()>
                    "Simpan"
                </Button>
            </TopBar>
            <main
                data-pencil-id="KyLiH"
                class="flex flex-1 flex-col gap-[var(--space-5)] overflow-y-auto p-[var(--space-6)]"
            >
                <NicheTabs id=Some(id) active=NicheTab::Characters />
                {status}
                <div data-pencil-id="lvHNH" class="flex w-full flex-wrap items-start gap-[var(--space-5)]">
                    {list}
                    {editor}
                </div>
            </main>
        </div>
    }
}

/// S3-01 `vJSd7` · Character Reference: the image, *Buat ulang*, upload.
#[component]
fn ReferencePanel(
    current: Memo<Option<CharacterView>>,
    regenerate: ServerAction<RegenerateReference>,
) -> impl IntoView {
    let image = move || {
        let Some(character) = current.get() else {
            return view! {
                <ReferencePlaceholder text="Character Reference dibuat setelah Character disimpan." />
            }
            .into_any();
        };
        match (character.generating, character.reference) {
            (true, _) => view! {
                <div
                    data-pencil-id="wJXLq"
                    class="flex h-[280px] w-[220px] flex-col items-center justify-center gap-[var(--space-2)] p-[var(--space-4)] rounded-[var(--radius-md)] bg-gradient-still-pending border border-[color:var(--accent-border)] text-center text-[length:var(--text-xs)] text-[color:var(--text-secondary)]"
                >
                    <Icon name=IconName::LoaderCircle class="animate-spin" />
                    "Membuat Character Reference…"
                </div>
            }
            .into_any(),
            (false, Some(src)) => view! {
                <img
                    data-pencil-id="wJXLq"
                    src=src
                    alt=format!("Character Reference {}", character.name)
                    class="h-[280px] w-[220px] object-cover rounded-[var(--radius-md)] border border-[color:var(--accent-border)]"
                />
            }
            .into_any(),
            (false, None) => view! {
                <ReferencePlaceholder text="Belum ada Character Reference. Buat ulang atau unggah gambar." />
            }
            .into_any(),
        }
    };
    let error = move || {
        current.get().and_then(|c| c.reference_error).map(|error| {
            view! {
                <p role="alert" class="text-[length:var(--text-xs)] leading-[1.5] text-[color:var(--danger)]">
                    {format!("Gagal dibuat: {error}")}
                </p>
            }
        })
    };
    let busy = Signal::derive(move || {
        regenerate.pending().get() || current.with(|c| c.as_ref().is_none_or(|c| c.generating))
    });
    let upload_form = NodeRef::<html::Form>::new();
    let upload_action = move || {
        current
            .get()
            .map(|c| reference_upload_path(c.id))
            .unwrap_or_default()
    };
    view! {
        <div data-pencil-id="vJSd7" class="flex w-[220px] flex-col gap-[10px]">
            {image}
            <div data-pencil-id="BvMn3" class="flex w-full gap-[6px]">
                <Button
                    kind=ButtonKind::Secondary
                    size=ButtonSize::Sm
                    icon=IconName::RefreshCw
                    class="flex-1"
                    disabled=busy
                    on:click=move |_| {
                        if let Some(character) = current.get_untracked() {
                            regenerate.dispatch(RegenerateReference { id: character.id });
                        }
                    }
                >
                    "Buat ulang"
                </Button>
                <form
                    node_ref=upload_form
                    method="post"
                    enctype="multipart/form-data"
                    action=upload_action
                    class="contents"
                >
                    <label
                        data-pencil-id="mZRrk"
                        title="Unggah gambar"
                        class=move || {
                            if busy.get() {
                                "pointer-events-none flex size-[30px] items-center justify-center rounded-[var(--radius-sm)] bg-[var(--surface-2)] border border-[color:var(--border)] text-[color:var(--text-muted)] opacity-50"
                            } else {
                                "flex size-[30px] cursor-pointer items-center justify-center rounded-[var(--radius-sm)] bg-[var(--surface-2)] border border-[color:var(--border)] text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)] focus-within:shadow-focus-ring"
                            }
                        }
                    >
                        <span class="sr-only">"Unggah Character Reference"</span>
                        <Icon name=IconName::Upload />
                        <input
                            type="file"
                            name=UPLOAD_FIELD
                            accept="image/png,image/jpeg,image/webp"
                            class="sr-only"
                            disabled=busy
                            on:change=move |_| {
                                if let Some(form) = upload_form.get_untracked() {
                                    let _ = form.submit();
                                }
                            }
                        />
                    </label>
                </form>
            </div>
            {error}
            <p data-pencil-id="DTrXv" class="text-[11px] leading-[1.5] text-[color:var(--text-muted)]">
                "Dipakai sebagai acuan di setiap Scene agar wajah & pakaian konsisten."
            </p>
        </div>
    }
}

#[component]
fn ReferencePlaceholder(text: &'static str) -> impl IntoView {
    view! {
        <div
            data-pencil-id="wJXLq"
            class="flex h-[280px] w-[220px] items-end p-[var(--space-3)] rounded-[var(--radius-md)] bg-gradient-image-placeholder border border-[color:var(--accent-border)] text-[length:var(--text-xs)] leading-[1.5] text-[color:var(--text-secondary)]"
        >
            {text}
        </div>
    }
}

/// S3-01 `emJ3k` · Suara (ElevenLabs): the Niche language's voices and a
/// preview of the chosen one.
#[component]
fn VoicePicker(
    language: String,
    fields: Fields,
    voices: RwSignal<Vec<VoiceOption>>,
    errors: RwSignal<Vec<CharacterFieldError>>,
) -> impl IntoView {
    let listed = Resource::new(move || language.clone(), list_narrator_voices);
    let error = field_error(errors, |e| {
        matches!(
            e,
            CharacterFieldError::VoiceMissing | CharacterFieldError::VoiceTaken(_)
        )
    });
    let picker = move |outcome: Result<NarratorVoicesOutcome, ServerFnError>| {
        match outcome {
        Ok(NarratorVoicesOutcome::Listed(options)) => {
            voices.set(options.clone());
            let options = Signal::derive(move || {
                let mut list = vec![(String::new(), "Pilih suara…".to_owned())];
                // A saved voice ElevenLabs no longer offers stays visible.
                if let Some(saved) = fields.saved_voice.get()
                    && !options.iter().any(|option| option.id == saved.id)
                {
                    list.push((saved.id, format!("{} — tidak ada lagi di ElevenLabs", saved.name)));
                }
                list.extend(options.iter().map(|option| {
                    let label = if option.description.is_empty() {
                        option.name.clone()
                    } else {
                        format!("{} — {}", option.name, option.description)
                    };
                    (option.id.clone(), label)
                }));
                list
            });
            let preview = move || {
                let id = fields.voice_id.get();
                let (src, name) = voices.with(|all| {
                    all.iter()
                        .find(|voice| voice.id == id)
                        .map(|voice| (voice.preview_url.clone(), voice.name.clone()))
                        .unwrap_or_default()
                });
                view! {
                    <AudioPlayer
                        src
                        label=format!("Putar contoh suara {name}")
                        class="w-full sm:w-[240px]"
                    />
                }
            };
            view! {
                <div data-pencil-id="POMMV" class="flex w-full flex-wrap items-end gap-[var(--space-3)]">
                    <div class="min-w-[240px] flex-1">
                        <Select label="Suara (ElevenLabs)" name="character_voice" value=fields.voice_id options />
                    </div>
                    {preview}
                </div>
                <p class="text-[length:var(--text-xs)] text-[color:var(--danger)] empty:hidden">
                    {move || error.get()}
                </p>
            }
            .into_any()
        }
        Ok(NarratorVoicesOutcome::NoApiKey) => view! {
            <div class="flex flex-col gap-[var(--space-2)]">
                <Alert
                    tone=AlertTone::Info
                    icon=IconName::KeyRound
                    title="Simpan API key ElevenLabs"
                    description="Suara Character dipilih dari akun ElevenLabs Anda."
                />
                <A
                    href=SETTINGS_PATH
                    attr:class="text-[length:var(--text-sm)] text-[color:var(--accent-hover)] hover:text-[color:var(--text-primary)]"
                >
                    "Buka Pengaturan · API Keys"
                </A>
            </div>
        }
        .into_any(),
        Ok(NarratorVoicesOutcome::Failed { retryable }) => {
            let description = if retryable {
                "ElevenLabs sedang tidak bisa dihubungi. Coba muat ulang sebentar lagi."
            } else {
                "ElevenLabs menolak permintaan. Periksa API key ElevenLabs di Pengaturan."
            };
            view! { <Alert tone=AlertTone::Danger title="Daftar suara tidak bisa dimuat" description /> }
                .into_any()
        }
        Err(_) => view! {
            <Alert
                tone=AlertTone::Danger
                title="Daftar suara tidak bisa dimuat"
                description="Terjadi kesalahan di server. Coba muat ulang halaman."
            />
        }
        .into_any(),
    }
    };
    view! {
        <div data-pencil-id="emJ3k" class="flex w-full flex-col gap-[10px]">
            <Suspense fallback=|| {
                view! {
                    <p class="text-[length:var(--text-sm)] text-[color:var(--text-muted)]">
                        "Memuat suara dari ElevenLabs…"
                    </p>
                }
            }>{move || Suspend::new(async move { picker(listed.await) })}</Suspense>
        </div>
    }
}

/// *Hapus*, asking once more before deleting.
#[component]
fn DeleteButton(
    selected: RwSignal<Option<i64>>,
    delete: ServerAction<DeleteCharacter>,
) -> impl IntoView {
    let confirming = RwSignal::new(false);
    Effect::new(move |_| {
        selected.track();
        confirming.set(false);
    });
    view! {
        <Show when=move || selected.get().is_some()>
            <Show
                when=move || confirming.get()
                fallback=move || {
                    view! {
                        <Button
                            kind=ButtonKind::Danger
                            size=ButtonSize::Sm
                            on:click=move |_| confirming.set(true)
                        >
                            "Hapus"
                        </Button>
                    }
                }
            >
                <Button kind=ButtonKind::Ghost size=ButtonSize::Sm on:click=move |_| confirming.set(false)>
                    "Batal"
                </Button>
                <Button
                    kind=ButtonKind::Danger
                    size=ButtonSize::Sm
                    disabled=delete.pending()
                    on:click=move |_| {
                        if let Some(id) = selected.get_untracked() {
                            delete.dispatch(DeleteCharacter { id });
                        }
                    }
                >
                    "Ya, hapus Character"
                </Button>
            </Show>
        </Show>
    }
}

/// The message of the first error `matches` picks, for one field.
fn field_error(
    errors: RwSignal<Vec<CharacterFieldError>>,
    matches: fn(&CharacterFieldError) -> bool,
) -> Signal<Option<String>> {
    Signal::derive(move || {
        errors.with(|errors| {
            errors
                .iter()
                .find(|e| matches(e))
                .map(CharacterFieldError::message)
        })
    })
}

#[derive(Debug, Clone)]
struct Notice {
    tone: AlertTone,
    title: String,
    description: String,
}

impl Notice {
    fn success(title: &str) -> Self {
        Self {
            tone: AlertTone::Success,
            title: title.to_owned(),
            description: "Berlaku untuk Produksi berikutnya.".to_owned(),
        }
    }

    fn danger(title: &str, description: &str) -> Self {
        Self {
            tone: AlertTone::Danger,
            title: title.to_owned(),
            description: description.to_owned(),
        }
    }
}

fn upload_notice(outcome: UploadOutcome) -> Notice {
    match outcome {
        UploadOutcome::Uploaded => Notice {
            tone: AlertTone::Success,
            title: "Character Reference diunggah".to_owned(),
            description: "Gambar ini dipakai sebagai acuan di video berikutnya.".to_owned(),
        },
        UploadOutcome::Unsupported => Notice::danger(
            "Gambar tidak diunggah",
            "Unggah gambar PNG, JPEG, atau WebP.",
        ),
        UploadOutcome::TooLarge => {
            Notice::danger("Gambar tidak diunggah", "Gambar paling besar 10 MB.")
        }
        UploadOutcome::Generating => Notice::danger(
            "Gambar tidak diunggah",
            "Character Reference sedang dibuat. Tunggu sampai selesai.",
        ),
        UploadOutcome::Failed => Notice::danger("Gambar tidak diunggah", SERVER_ERROR),
    }
}
