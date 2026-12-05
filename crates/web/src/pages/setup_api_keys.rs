use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_navigate;

use super::api_key_list::ApiKeyList;
use crate::api_keys::{KeyProvider, SavedKey};
use crate::components::{Alert, AlertTone, Button, Icon, IconName, WizardSteps};
use crate::operator_access::HOME_PATH;

/// `/setup/api-keys` · S1-03 Setup Wizard · API Keys (`zHCAh`). The second
/// wizard step, right after the password: every provider key can be
/// entered and tested here; the Operator finishes once the required ones
/// (all but YouTube) are valid.
#[component]
pub fn SetupApiKeys() -> impl IntoView {
    view! {
        <Title text="Setup · API Keys · AI Video Studio" />
        <div
            data-pencil-id="zHCAh"
            class="flex min-h-screen flex-col items-center gap-[var(--space-6)] px-[var(--space-4)] py-[56px] bg-[var(--bg)] bg-gradient-setup"
        >
            <div data-pencil-id="ig1DZ" class="flex items-center gap-[10px]">
                <div class="flex size-[30px] items-center justify-center rounded-[9px] bg-gradient-brand-mark text-[color:var(--on-accent)]">
                    <Icon name=IconName::Clapperboard />
                </div>
                <span class="text-[15px] font-semibold text-[color:var(--text-primary)]">
                    "AI Video Studio · Setup"
                </span>
            </div>
            <WizardSteps current=2 />
            <div
                data-pencil-id="gPeIZ"
                class="flex w-[720px] max-w-full flex-col gap-[20px] rounded-[var(--radius-lg)] border border-[color:var(--border)] bg-[var(--surface)] p-[var(--space-6)]"
            >
                <div data-pencil-id="WpL93" class="flex flex-col gap-[6px]">
                    <h1 class="text-[24px] font-light text-[color:var(--text-primary)]">
                        "Hubungkan provider AI"
                    </h1>
                    <p class="text-[length:var(--text-body)] leading-[1.5] text-[color:var(--text-secondary)]">
                        "Setiap key dites langsung ke provider saat disimpan, lalu dienkripsi dengan master key server. Setelah tersimpan, key hanya tampil tersamar."
                    </p>
                </div>
                <ApiKeyList open_when_empty=true footer=|rows| view! { <WizardFooter rows /> } />
            </div>
        </div>
    }
}

/// The master key note (`ypnW2`) and the footer (`qbM7l`) whose Finish
/// button waits for every required key.
#[component]
fn WizardFooter(rows: Vec<(KeyProvider, RwSignal<Option<SavedKey>>)>) -> impl IntoView {
    let missing = Signal::derive(move || {
        rows.iter()
            .filter(|(provider, saved)| provider.required() && saved.with(Option::is_none))
            .count()
    });
    let label = move || match missing.get() {
        0 => "Selesai".to_owned(),
        n => format!("Selesai — {n} key wajib belum valid"),
    };
    let navigate = use_navigate();
    let finish = move |_| navigate(HOME_PATH, Default::default());
    view! {
        <div data-pencil-id="ypnW2">
            <Alert
                tone=AlertTone::Info
                icon=IconName::KeyRound
                title="Backup master key Anda secara terpisah"
                description="Tanpa master key, database tetap bisa dipulihkan tetapi semua API key harus diisi ulang."
            />
        </div>
        <div data-pencil-id="qbM7l" class="flex items-center justify-end">
            <div data-pencil-id="B9PCd4">
                <Button
                    icon=IconName::ArrowRight
                    disabled=Signal::derive(move || missing.get() > 0)
                    on:click=finish
                >
                    {label}
                </Button>
            </div>
        </div>
    }
}
