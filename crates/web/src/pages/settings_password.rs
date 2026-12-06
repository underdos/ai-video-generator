use leptos::prelude::*;
use leptos_meta::Title;

use super::settings_tabs::{SettingsTab, SettingsTabs};
use crate::components::{Alert, AlertTone, Button, Icon, IconName, Input, ToastHost, TopBar};
use crate::operator_access::{ChangePassword, ChangePasswordOutcome, MIN_PASSWORD_LENGTH};

/// `/pengaturan/password` · S6-01 Pengaturan · Password (`j2m749`): change
/// the Operator password. Every other browser is signed out; this one
/// stays signed in.
#[component]
pub fn SettingsPassword() -> impl IntoView {
    let change = ServerAction::<ChangePassword>::new();
    let current = RwSignal::new(String::new());
    let new = RwSignal::new(String::new());
    let confirmation = RwSignal::new(String::new());
    let toast = RwSignal::new(None::<String>);

    // The fields are cleared after a change, and an error clears once its
    // field is edited (the form is not resubmitted on its own).
    let outcome = RwSignal::new(None::<ChangePasswordOutcome>);
    Effect::new(move |_| {
        let Some(result) = change.value().get() else {
            return;
        };
        if let Ok(ChangePasswordOutcome::Changed {
            other_sessions_signed_out,
        }) = result
        {
            current.set(String::new());
            new.set(String::new());
            confirmation.set(String::new());
            toast.set(Some(changed_message(other_sessions_signed_out)));
        }
        outcome.set(result.ok());
    });
    Effect::new(move |_| {
        current.track();
        new.track();
        confirmation.track();
        outcome.set(None);
    });

    let current_error = Signal::derive(move || match outcome.get()? {
        ChangePasswordOutcome::WrongPassword {
            attempts_left,
            lockout_minutes,
        } => Some(format!(
            "Password lama salah. Sisa {attempts_left} percobaan sebelum dikunci {lockout_minutes} menit."
        )),
        ChangePasswordOutcome::LockedOut { retry_in_minutes } => Some(format!(
            "Terlalu banyak password salah. Coba lagi dalam {retry_in_minutes} menit."
        )),
        _ => None,
    });
    let new_error = Signal::derive(move || {
        (outcome.get() == Some(ChangePasswordOutcome::TooShort))
            .then(|| format!("Minimal {MIN_PASSWORD_LENGTH} karakter."))
    });
    // Shown live while typing; it also covers Studio's own mismatch check.
    let confirmation_error = Signal::derive(move || {
        let differs = confirmation.with(|c| !c.is_empty() && *c != new.get());
        (differs || outcome.get() == Some(ChangePasswordOutcome::Mismatch))
            .then(|| "Password tidak sama.".to_owned())
    });
    let server_error = move || {
        change.value().get().and_then(Result::err).map(|_| {
            view! {
                <Alert
                    tone=AlertTone::Danger
                    title="Password belum diganti"
                    description="Terjadi kesalahan di server. Coba lagi sebentar lagi."
                />
            }
        })
    };

    view! {
        <Title text="Password · Pengaturan · AI Video Studio" />
        <TopBar crumbs=vec!["Pengaturan", "Password"] title="Pengaturan">
            <button
                type="button"
                aria-label="Notifikasi"
                class="flex size-[36px] items-center justify-center rounded-[var(--radius-sm)] bg-[var(--surface-2)] border border-[color:var(--border)] text-[color:var(--text-secondary)]"
            >
                <Icon name=IconName::Bell />
            </button>
        </TopBar>
        <main
            data-pencil-id="j2m749"
            class="flex flex-1 flex-col gap-[var(--space-6)] overflow-y-auto p-[var(--space-6)]"
        >
            <SettingsTabs active=SettingsTab::Password />
            <section
                data-pencil-id="b3fyB"
                class="flex w-[520px] max-w-full flex-col gap-[18px] rounded-[var(--radius-md)] border border-[color:var(--border)] bg-[var(--surface)] p-[var(--space-6)]"
            >
                <div data-pencil-id="Z0lmlx" class="flex flex-col gap-[var(--space-1)]">
                    <h2 class="text-[16px] font-semibold text-[color:var(--text-primary)]">
                        "Ganti password"
                    </h2>
                    <p class="text-[13px] leading-[1.45] text-[color:var(--text-muted)]">
                        "Password dipakai untuk masuk ke AI Video Studio. Tidak ada reset lewat email — kalau lupa, jalankan reset-password di server."
                    </p>
                </div>
                <ActionForm action=change attr:class="flex flex-col gap-[18px]">
                    <Input
                        label="Password lama"
                        name="current"
                        input_type="password"
                        autocomplete="current-password"
                        help="Password yang dipakai sekarang."
                        value=current
                        error=current_error
                    />
                    <Input
                        label="Password baru"
                        name="new"
                        input_type="password"
                        autocomplete="new-password"
                        help="Minimal 12 karakter."
                        value=new
                        error=new_error
                    />
                    <Input
                        label="Konfirmasi password baru"
                        name="confirmation"
                        input_type="password"
                        autocomplete="new-password"
                        help="Ketik ulang password baru."
                        value=confirmation
                        error=confirmation_error
                    />
                    <Alert
                        tone=AlertTone::Info
                        title="Perangkat lain akan keluar"
                        description="Setelah password diganti, semua sesi di perangkat lain otomatis keluar. Sesi ini tetap masuk."
                    />
                    <div data-pencil-id="hx9VH" class="flex justify-end gap-[10px]">
                        <Button
                            button_type="submit"
                            icon=IconName::KeyRound
                            disabled=change.pending()
                        >
                            "Ganti password"
                        </Button>
                    </div>
                </ActionForm>
                {server_error}
            </section>
        </main>
        <ToastHost message=toast />
    }
}

fn changed_message(other_sessions_signed_out: u64) -> String {
    match other_sessions_signed_out {
        0 => "Password diganti.".to_owned(),
        n => format!("Password diganti. {n} sesi lain sudah dikeluarkan."),
    }
}
