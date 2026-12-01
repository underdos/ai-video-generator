use leptos::prelude::*;
use leptos_meta::Title;

use super::api_key_list::ApiKeyList;
use crate::components::{Icon, IconName, Tab, Tabs, TopBar};

/// `/pengaturan` · S1-04 Pengaturan · API Keys (`HqoXy`): every provider
/// key, masked, with replace. The Telegram and Password tabs arrive with
/// their own tickets.
#[component]
pub fn SettingsApiKeys() -> impl IntoView {
    let tabs = vec![
        Tab {
            label: "API Keys",
            href: Some("/pengaturan"),
        },
        Tab {
            label: "Telegram",
            href: None,
        },
        Tab {
            label: "Password",
            href: None,
        },
    ];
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
            data-pencil-id="HqoXy"
            class="flex flex-1 flex-col gap-[var(--space-5)] overflow-y-auto p-[var(--space-6)]"
        >
            <Tabs tabs active=0 label="Pengaturan" />
            <div data-pencil-id="N8Vgpe" class="flex w-[820px] max-w-full flex-col gap-[10px]">
                <ApiKeyList footer=|_| () />
            </div>
        </main>
    }
}
