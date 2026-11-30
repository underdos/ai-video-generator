use leptos::prelude::*;
use leptos_meta::Title;

use crate::components::{Alert, AlertTone, Button, Icon, IconName, Input};
use crate::operator_access::{SignIn, SignInOutcome};

/// `/login` · S1-01 Login (`qupck`): states default, focus, and wrong
/// password; after too many wrong passwords sign-in is locked.
#[component]
pub fn Login() -> impl IntoView {
    let sign_in = ServerAction::<SignIn>::new();
    let password = RwSignal::new(String::new());
    let problem = move || match sign_in.value().get()? {
        Ok(SignInOutcome::WrongPassword {
            attempts_left,
            lockout_minutes,
        }) => Some((
            "Password salah".to_owned(),
            format!("Sisa {attempts_left} percobaan sebelum dikunci {lockout_minutes} menit."),
        )),
        Ok(SignInOutcome::LockedOut { retry_in_minutes }) => Some((
            "Login dikunci".to_owned(),
            format!("Terlalu banyak password salah. Coba lagi dalam {retry_in_minutes} menit."),
        )),
        Ok(SignInOutcome::SignedIn | SignInOutcome::NotSetUp) => None,
        Err(_) => Some((
            "Gagal masuk".to_owned(),
            "Terjadi kesalahan di server. Coba lagi sebentar lagi.".to_owned(),
        )),
    };

    view! {
        <Title text="Masuk · AI Video Studio" />
        <div data-pencil-id="qupck" class="flex min-h-screen bg-[var(--bg)]">
            <BrandPanel />
            <section
                data-pencil-id="hJn9j"
                class="flex w-full shrink-0 flex-col items-center justify-center p-[var(--space-8)] lg:w-[560px]"
            >
                <div data-pencil-id="o5BuYS" class="flex w-[400px] max-w-full flex-col gap-[var(--space-5)]">
                    <div data-pencil-id="iUokR" class="flex flex-col gap-[6px]">
                        <h1 class="text-[length:var(--text-h1)] font-light text-[color:var(--text-primary)]">
                            "Masuk"
                        </h1>
                        <p class="text-[length:var(--text-body)] text-[color:var(--text-secondary)]">
                            "Hanya Operator yang bisa mengakses studio ini."
                        </p>
                    </div>
                    <ActionForm action=sign_in attr:class="flex flex-col gap-[var(--space-5)]">
                        <Input
                            label="Password"
                            name="password"
                            input_type="password"
                            autocomplete="current-password"
                            autofocus=true
                            value=password
                        />
                        <Button
                            button_type="submit"
                            icon=IconName::ArrowRight
                            disabled=sign_in.pending()
                            class="w-full"
                        >
                            "Masuk"
                        </Button>
                    </ActionForm>
                    {move || {
                        problem()
                            .map(|(title, description)| {
                                view! { <Alert tone=AlertTone::Danger title description /> }
                            })
                    }}
                </div>
            </section>
        </div>
    }
}

/// The left half of S1-01 (`hH5cV`): brand, headline, and the pipeline strip.
#[component]
fn BrandPanel() -> impl IntoView {
    let steps = ["Idea", "Story", "Storyboard"]
        .into_iter()
        .map(|step| {
            view! {
                <span class="rounded-[var(--radius-pill)] border border-[color:var(--border-strong)] bg-[color:color-mix(in_srgb,var(--on-accent)_3%,transparent)] px-[var(--space-3)] py-[6px] text-[length:var(--text-xs)] font-medium text-[color:var(--text-secondary)]">
                    {step}
                </span>
                <span class="h-px w-[28px] bg-[var(--accent-border)]" aria-hidden="true"></span>
            }
        })
        .collect_view();
    view! {
        <section
            data-pencil-id="hH5cV"
            class="hidden flex-1 flex-col justify-between p-[72px] bg-gradient-login-brand border-r border-[color:var(--border)] lg:flex"
        >
            <div data-pencil-id="R7JUk" class="flex items-center gap-[10px]">
                <div class="flex size-[34px] items-center justify-center rounded-[10px] bg-gradient-brand-mark shadow-[0_4px_20px_var(--accent-glow)] text-[color:var(--on-accent)]">
                    <Icon name=IconName::Clapperboard size=18 />
                </div>
                <span class="text-[length:var(--text-h3)] font-semibold text-[color:var(--text-primary)]">
                    "AI Video Studio"
                </span>
            </div>
            <div data-pencil-id="thfTy" class="flex w-[560px] max-w-full flex-col gap-[20px]">
                <span class="flex w-fit items-center gap-[6px] rounded-[var(--radius-pill)] border border-[color:var(--accent-border)] bg-[var(--accent-soft)] px-[var(--space-3)] py-[5px] text-[length:var(--text-xs)] text-[color:var(--text-primary)]">
                    <Icon name=IconName::Sparkles size=12 class="text-[color:var(--accent-hover)]" />
                    "Niche → Final Video, end to end"
                </span>
                <p class="whitespace-pre-line text-[48px] font-light leading-[1.12] tracking-[-1.2px] text-[color:var(--text-primary)]">
                    "Arahkan Niche-nya.\nSisanya kami produksi."
                </p>
                <p class="w-[460px] max-w-full text-[16px] leading-[1.55] text-[color:var(--text-secondary)]">
                    "Riset tren, Story, suara, visual, musik, dan Captions — dengan Review Gate di tempat yang Anda pilih."
                </p>
            </div>
            <div data-pencil-id="H72vW" class="flex items-center gap-[10px]" aria-hidden="true">
                {steps}
                <span class="rounded-[var(--radius-pill)] border border-[color:var(--accent-hover)] bg-[var(--accent)] px-[var(--space-3)] py-[6px] shadow-[0_4px_18px_var(--accent-glow)] text-[length:var(--text-xs)] font-medium text-[color:var(--on-accent)]">
                    "Final Video"
                </span>
            </div>
        </section>
    }
}
