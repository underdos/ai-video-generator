use leptos::prelude::*;
use leptos_meta::Title;

use crate::components::{Alert, AlertTone, Button, Icon, IconName, Input, WizardSteps};
use crate::operator_access::{CreatePassword, CreatePasswordOutcome, MIN_PASSWORD_LENGTH};
use crate::password_strength::{Strength, password_strength};

/// `/setup` · S1-02 Setup Wizard · Password (`ZgaEq`). Only reachable on
/// first run, before the Operator password exists.
#[component]
pub fn SetupPassword() -> impl IntoView {
    let create = ServerAction::<CreatePassword>::new();
    let password = RwSignal::new(String::new());
    let confirmation = RwSignal::new(String::new());

    let outcome = move || create.value().get().and_then(Result::ok);
    let password_error = Signal::derive(move || {
        let too_short = password.with(|p| p.chars().count() < MIN_PASSWORD_LENGTH);
        (too_short && outcome() == Some(CreatePasswordOutcome::TooShort))
            .then(|| format!("Minimal {MIN_PASSWORD_LENGTH} karakter."))
    });
    // Shown live while typing; it also covers Studio's own mismatch check.
    let confirmation_error = Signal::derive(move || {
        confirmation
            .with(|c| !c.is_empty() && *c != password.get())
            .then(|| "Password tidak sama.".to_owned())
    });
    let server_error = move || {
        create.value().get().and_then(Result::err).map(|_| {
            view! {
                <Alert
                    tone=AlertTone::Danger
                    title="Password belum tersimpan"
                    description="Terjadi kesalahan di server. Coba lagi sebentar lagi."
                />
            }
        })
    };

    view! {
        <Title text="Setup · AI Video Studio" />
        <div
            data-pencil-id="ZgaEq"
            class="flex min-h-screen flex-col items-center gap-[var(--space-6)] px-[var(--space-4)] py-[56px] bg-[var(--bg)] bg-gradient-setup"
        >
            <div data-pencil-id="c04yd" class="flex items-center gap-[10px]">
                <div class="flex size-[30px] items-center justify-center rounded-[9px] bg-gradient-brand-mark text-[color:var(--on-accent)]">
                    <Icon name=IconName::Clapperboard />
                </div>
                <span class="text-[15px] font-semibold text-[color:var(--text-primary)]">
                    "AI Video Studio · Setup"
                </span>
            </div>
            <WizardSteps current=1 />
            <div
                data-pencil-id="e9vKP8"
                class="flex w-[480px] max-w-full flex-col gap-[20px] rounded-[var(--radius-lg)] border border-[color:var(--border)] bg-[var(--surface)] p-[var(--space-6)]"
            >
                <div data-pencil-id="eCHny" class="flex flex-col gap-[6px]">
                    <h1 class="text-[24px] font-light text-[color:var(--text-primary)]">
                        "Buat password Operator"
                    </h1>
                    <p class="text-[length:var(--text-body)] leading-[1.5] text-[color:var(--text-secondary)]">
                        "Password ini melindungi studio dan kredit API Anda. Disimpan sebagai hash argon2."
                    </p>
                </div>
                <ActionForm action=create attr:class="flex flex-col gap-[20px]">
                    <Input
                        label="Password"
                        name="password"
                        input_type="password"
                        autocomplete="new-password"
                        autofocus=true
                        help="Minimal 12 karakter."
                        value=password
                        error=password_error
                    />
                    <Input
                        label="Ulangi password"
                        name="confirmation"
                        input_type="password"
                        autocomplete="new-password"
                        value=confirmation
                        error=confirmation_error
                    />
                    <StrengthMeter password />
                    <div data-pencil-id="ExUDC" class="flex justify-end">
                        <Button
                            button_type="submit"
                            icon=IconName::ArrowRight
                            disabled=create.pending()
                        >
                            "Lanjut ke API Keys"
                        </Button>
                    </div>
                </ActionForm>
                {server_error}
            </div>
        </div>
    }
}

/// S1-02 `XuK9j` · four bars and a label that follow the typed password.
#[component]
fn StrengthMeter(password: RwSignal<String>) -> impl IntoView {
    let strength = Memo::new(move |_| password.with(|p| password_strength(p)));
    let bar = move |index: usize| {
        move || match strength.get() {
            Some(s) if index < s.bars() => match s {
                Strength::Weak => "h-[3px] flex-1 rounded-[2px] bg-[var(--danger)]",
                Strength::Fair => "h-[3px] flex-1 rounded-[2px] bg-[var(--warning)]",
                Strength::Strong | Strength::VeryStrong => {
                    "h-[3px] flex-1 rounded-[2px] bg-[var(--success)]"
                }
            },
            _ => "h-[3px] flex-1 rounded-[2px] bg-[var(--surface-3)]",
        }
    };
    let label_class = move || match strength.get() {
        None => "text-[length:var(--text-xs)] text-[color:var(--text-muted)]",
        Some(Strength::Weak) => "text-[length:var(--text-xs)] text-[color:var(--danger)]",
        Some(Strength::Fair) => "text-[length:var(--text-xs)] text-[color:var(--warning)]",
        Some(Strength::Strong | Strength::VeryStrong) => {
            "text-[length:var(--text-xs)] text-[color:var(--success)]"
        }
    };
    let label = move || format!("Kekuatan: {}", strength.get().map_or("–", Strength::label));
    view! {
        <div data-pencil-id="XuK9j" class="flex flex-col gap-[6px]">
            <div data-pencil-id="HiM3n" class="flex gap-[var(--space-1)]" aria-hidden="true">
                <div class=bar(0)></div>
                <div class=bar(1)></div>
                <div class=bar(2)></div>
                <div class=bar(3)></div>
            </div>
            <p class=label_class aria-live="polite">
                {label}
            </p>
        </div>
    }
}
