use leptos::prelude::*;

use super::badge::{Badge, BadgeTone};
use super::button::{Button, ButtonKind, ButtonSize};
use super::icon::Icon;
use super::input::Input;
use crate::api_keys::{KeyProvider, SaveApiKey, SaveApiKeyOutcome, SavedKey, mask};

/// pen.dev `FDcvJ` · API Key Row: one provider's key with its status.
///
/// States (S1-03/S1-04): valid, quota warning, testing, rejected, empty.
/// A saved key shows only its mask and can be replaced ("Ganti"), never
/// revealed. Entering a key opens the entry form ("Tes & Simpan"), which
/// tests the key with the provider before it is saved. A provider whose key
/// works only in one region (Azure Speech, `G9P7V`) also asks for the
/// region and shows it in the title ("Azure Speech · southeastasia").
/// On Pengaturan (S7-01) the row stands for a provider with one Provider
/// Account and offers "Kelola akun" (`manage`).
#[component]
pub fn ApiKeyRow(
    provider: KeyProvider,
    /// The saved key's status; updated when a new key is saved.
    saved: RwSignal<Option<SavedKey>>,
    /// Receives the success toast message.
    toast: RwSignal<Option<String>>,
    /// Show the entry form right away while no key is saved (setup wizard).
    #[prop(optional)]
    open_when_empty: bool,
    /// Replaces the provider's row title, e.g. with the bot's `@username`.
    #[prop(optional, into)]
    title: Option<Signal<String>>,
    /// Replaces the usage line while a key is saved, e.g. "1 akun · Utama
    /// · sinyal tren" (S7-01 `n2HTS`).
    #[prop(optional, into)]
    summary: Option<Signal<String>>,
    /// With a saved key, the row's button reads "Kelola akun" and calls
    /// this (the provider's account list, S7-01) instead of "Ganti".
    #[prop(optional, into)]
    manage: Option<Callback<()>>,
) -> impl IntoView {
    let save = ServerAction::<SaveApiKey>::new();
    let key = RwSignal::new(String::new());
    let region = RwSignal::new(
        saved
            .with_untracked(|saved| saved.as_ref().and_then(|saved| saved.region.clone()))
            .unwrap_or_default(),
    );
    let editing = RwSignal::new(open_when_empty && saved.with_untracked(Option::is_none));
    let testing = save.pending();

    Effect::new(move |_| {
        if let Some(Ok(SaveApiKeyOutcome::Saved(view))) = save.value().get() {
            saved.set(view.saved);
            key.set(String::new());
            editing.set(false);
            toast.set(Some(format!(
                "Key {} valid dan tersimpan (terenkripsi).",
                provider.name()
            )));
        }
    });

    let outcome = move || save.value().get();
    let failure = Signal::derive(move || match outcome() {
        Some(Ok(SaveApiKeyOutcome::Rejected { reason })) => Some(format!(
            "{} menolak key ini ({reason}). Periksa lagi lalu simpan.",
            provider.name()
        )),
        Some(Ok(SaveApiKeyOutcome::Unavailable { reason })) => Some(format!(
            "{} tidak bisa dihubungi ({reason}). Key belum disimpan, coba lagi.",
            provider.name()
        )),
        Some(Ok(SaveApiKeyOutcome::Empty)) => Some("Tempel API key terlebih dahulu.".to_owned()),
        Some(Ok(SaveApiKeyOutcome::Region)) => Some(
            "Isi region resource Speech Anda, mis. southeastasia (huruf kecil, tanpa spasi)."
                .to_owned(),
        ),
        Some(Err(_)) => Some("Terjadi kesalahan di server. Coba lagi.".to_owned()),
        Some(Ok(SaveApiKeyOutcome::Saved(_))) | None => None,
    });
    let rejected = move || matches!(outcome(), Some(Ok(SaveApiKeyOutcome::Rejected { .. })));
    let expanded = move || !testing.get() && (editing.get() || failure.with(Option::is_some));

    let status = move || {
        if testing.get() {
            return view! { <Badge tone=BadgeTone::Info label="Mengetes…" /> };
        }
        match outcome() {
            Some(Ok(SaveApiKeyOutcome::Rejected { .. })) => {
                return view! { <Badge tone=BadgeTone::Danger label="Ditolak" /> };
            }
            Some(Ok(SaveApiKeyOutcome::Unavailable { .. })) => {
                return view! { <Badge tone=BadgeTone::Warning label="Belum dites" /> };
            }
            _ => {}
        }
        match saved.get() {
            Some(SavedKey {
                quota_warning: true,
                quota_used_percent,
                ..
            }) => {
                let label = format!("Kuota {}%", quota_used_percent.unwrap_or(100));
                view! { <Badge tone=BadgeTone::Warning label /> }
            }
            Some(_) => view! { <Badge tone=BadgeTone::Success label="Valid" /> },
            None => view! { <Badge tone=BadgeTone::Neutral label="Belum diisi" /> },
        }
    };
    let masked = move || {
        if testing.get() {
            key.with(|k| mask(k))
        } else {
            saved.with(|s| {
                s.as_ref()
                    .map_or_else(|| "—".to_owned(), |s| s.masked.clone())
            })
        }
    };
    let open = move |_| {
        save.value().set(None);
        editing.set(true);
    };
    let cancel = move |_| {
        save.value().set(None);
        key.set(String::new());
        editing.set(false);
    };

    let logo = move || {
        view! {
            <div class="flex size-[36px] shrink-0 items-center justify-center rounded-[var(--radius-sm)] bg-[var(--surface-3)] text-[color:var(--text-secondary)]">
                <Icon name=provider.icon() size=18 />
            </div>
        }
    };
    let text = move || {
        view! {
            <div class="flex min-w-0 flex-1 flex-col gap-[2px]">
                <p class="text-[length:var(--text-body)] font-medium text-[color:var(--text-primary)]">
                    {move || {
                        let base = title
                            .map_or_else(|| provider.title().to_owned(), |title| title.get());
                        match saved.with(|saved| saved.as_ref().and_then(|s| s.region.clone())) {
                            Some(region) => format!("{base} · {region}"),
                            None => base,
                        }
                    }}
                </p>
                <p class="text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                    {move || match summary {
                        Some(summary) if saved.with(Option::is_some) => summary.get(),
                        _ => provider.usage().to_owned(),
                    }}
                </p>
            </div>
        }
    };

    let compact = move || {
        view! {
            <div
                data-pencil-id="FDcvJ"
                class="flex w-full items-center gap-[var(--space-4)] rounded-[var(--radius-md)] border border-[color:var(--border)] bg-[var(--surface)] px-[var(--space-4)] py-[14px]"
            >
                {logo()}
                {text()}
                <span class="font-mono text-[length:var(--text-sm)] text-[color:var(--text-secondary)]">
                    {masked}
                </span>
                {status}
                {move || {
                    (!testing.get())
                        .then(|| {
                            let has_key = saved.with(Option::is_some);
                            match manage {
                                Some(manage) if has_key => {
                                    view! {
                                        <Button
                                            kind=ButtonKind::Secondary
                                            size=ButtonSize::Sm
                                            on:click=move |_| manage.run(())
                                        >
                                            "Kelola akun"
                                        </Button>
                                    }
                                        .into_any()
                                }
                                _ => {
                                    let label = if has_key { "Ganti" } else { "Isi" };
                                    view! {
                                        <Button
                                            kind=ButtonKind::Secondary
                                            size=ButtonSize::Sm
                                            on:click=open
                                        >
                                            {label}
                                        </Button>
                                    }
                                        .into_any()
                                }
                            }
                        })
                }}
            </div>
        }
    };

    let entry = move || {
        let border = if rejected() {
            "border-[color:color-mix(in_srgb,var(--danger)_33%,transparent)]"
        } else {
            "border-[color:var(--border)]"
        };
        view! {
            <div
                data-pencil-id="FDcvJ"
                class=format!(
                    "flex w-full flex-col gap-[var(--space-3)] rounded-[var(--radius-md)] border bg-[var(--surface)] p-[var(--space-4)] {border}",
                )
            >
                <div class="flex w-full items-center gap-[var(--space-3)]">
                    {logo()} {text()} {status}
                </div>
                <ActionForm action=save attr:class="flex w-full items-start gap-[10px]">
                    <input type="hidden" name="provider" value=provider.slug() />
                    {provider
                        .needs_region()
                        .then(|| {
                            view! {
                                <div class="w-[160px] shrink-0">
                                    <Input
                                        label="Region"
                                        hide_label=true
                                        name="region"
                                        id="api-key-region"
                                        autocomplete="off"
                                        placeholder="Region, mis. southeastasia"
                                        value=region
                                    />
                                </div>
                            }
                        })}
                    <div class="min-w-0 flex-1">
                        <Input
                            label=provider.field_label()
                            hide_label=true
                            name="key"
                            id=provider.field_id()
                            input_type="password"
                            autocomplete="off"
                            placeholder="Tempel API key…"
                            value=key
                            error=failure
                        />
                    </div>
                    {move || {
                        saved
                            .with(Option::is_some)
                            .then(|| {
                                view! {
                                    <Button kind=ButtonKind::Ghost on:click=cancel>
                                        "Batal"
                                    </Button>
                                }
                            })
                    }}
                    <Button kind=ButtonKind::Secondary button_type="submit" disabled=testing>
                        "Tes & Simpan"
                    </Button>
                </ActionForm>
            </div>
        }
    };

    move || {
        if expanded() {
            entry().into_any()
        } else {
            compact().into_any()
        }
    }
}
