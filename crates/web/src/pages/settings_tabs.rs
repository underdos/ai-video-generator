use leptos::prelude::*;

use crate::claude_settings::CLAUDE_SETTINGS_PATH;
use crate::components::{Tab, Tabs};
use crate::operator_access::PASSWORD_SETTINGS_PATH;
use crate::telegram::TELEGRAM_SETTINGS_PATH;

/// The tabs of the Pengaturan pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingsTab {
    ApiKeys,
    Telegram,
    Password,
    Claude,
}

/// The Pengaturan Tabs row (pen.dev `CSf2S`; S8-02 `pdsOM` names the last
/// tab "Claude & LLM"), with `active` selected.
#[component]
pub(crate) fn SettingsTabs(active: SettingsTab) -> impl IntoView {
    let tab = move |tab: SettingsTab, label: &'static str, path: &'static str| {
        if tab == active {
            view! { <Tab label active=true /> }.into_any()
        } else {
            view! { <Tab label href=path.to_owned() /> }.into_any()
        }
    };
    view! {
        <Tabs label="Pengaturan">
            {tab(SettingsTab::ApiKeys, "API Keys", "/pengaturan")}
            {tab(SettingsTab::Telegram, "Telegram", TELEGRAM_SETTINGS_PATH)}
            {tab(SettingsTab::Password, "Password", PASSWORD_SETTINGS_PATH)}
            {tab(SettingsTab::Claude, "Claude & LLM", CLAUDE_SETTINGS_PATH)}
        </Tabs>
    }
}
