use leptos::prelude::*;
use leptos_meta::Title;

use super::provider_accounts::ProviderAccountList;
use super::settings_tabs::{SettingsTab, SettingsTabs};
use crate::components::{Icon, IconName, TopBar};

/// `/pengaturan` · S7-01 Pengaturan · API Keys · Multi-akun (`cYlQv`,
/// before S1-04 `HqoXy`): every provider's Provider Accounts, keys masked.
/// Telegram is [`super::SettingsTelegram`], Password
/// [`super::SettingsPassword`].
#[component]
pub fn SettingsApiKeys() -> impl IntoView {
    view! {
        <Title text="Pengaturan · AI Video Studio" />
        <TopBar crumbs=vec!["Pengaturan", "API Keys"] title="Pengaturan">
            <button
                type="button"
                aria-label="Notifikasi"
                class="flex size-[36px] items-center justify-center rounded-[var(--radius-sm)] bg-[var(--surface-2)] border border-[color:var(--border)] text-[color:var(--text-secondary)]"
            >
                <Icon name=IconName::Bell />
            </button>
        </TopBar>
        <main
            data-pencil-id="cYlQv"
            class="flex flex-1 flex-col gap-[var(--space-5)] overflow-y-auto p-[var(--space-6)]"
        >
            <SettingsTabs active=SettingsTab::ApiKeys />
            <div data-pencil-id="XgXkO" class="flex w-[820px] max-w-full flex-col gap-[10px]">
                <ProviderAccountList />
            </div>
        </main>
    }
}
