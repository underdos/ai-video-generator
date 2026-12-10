//! Leptos web UI, rendered on the server (`ssr`) and hydrated in the browser
//! (`hydrate`). It reaches the rest of the system through Studio only
//! (server functions, added by later tickets). UI copy is Bahasa Indonesia.

pub mod api_keys;
pub mod claude_settings;
pub mod coded_scenes;
pub mod components;
pub mod final_video;
pub mod idea_backlog;
pub mod idea_gate;
pub mod live;
pub mod niche_assets;
pub mod niche_music;
pub mod niche_style;
pub mod niches;
pub mod operator_access;
pub mod pages;
pub mod password_strength;
pub mod productions;
pub mod quality_check;
pub mod recorder;
pub mod recording_gate;
pub mod recurring_characters;
pub mod reopen;
pub mod review_gates;
pub mod schedules;
#[cfg(feature = "ssr")]
mod server;
pub mod spending;
pub mod story_gate;
pub mod storyboard;
pub mod telegram;

use leptos::prelude::*;
use leptos_meta::{MetaTags, Stylesheet, Title, provide_meta_context};
use leptos_router::components::{Outlet, ParentRoute, Route, Router, Routes};
use leptos_router::path;

use components::{Sidebar, SpendingMeter};
use live::on_production_change;
use pages::{
    CodedScenesGate, EditNiche, EditNicheCharacters, EditNicheMusic, EditNicheReviewGates,
    EditNicheSchedule, EditNicheStyle, FinalVideo, IdeaBacklog, IdeaGate, Login, NewNiche,
    NewProduction, NicheList, NotFound, ProductionDetail, Productions, RecordingGate, Reopen,
    SettingsApiKeys, SettingsClaude, SettingsPassword, SettingsTelegram, SetupApiKeys,
    SetupPassword, Spending, StoryGate, StoryboardGate, Teleprompter,
};
use spending::load_spending_meter;

/// The HTML document the server renders around [`App`].
pub fn shell(options: LeptosOptions) -> impl IntoView {
    view! {
        <!DOCTYPE html>
        <html lang="id">
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <link rel="icon" type="image/svg+xml" href="/favicon.svg" />
                <link rel="preconnect" href="https://fonts.googleapis.com" />
                <link rel="preconnect" href="https://fonts.gstatic.com" crossorigin="" />
                <link
                    rel="stylesheet"
                    href="https://fonts.googleapis.com/css2?family=Geist:wght@100..900&family=Geist+Mono:wght@100..900&display=swap"
                />
                <AutoReload options=options.clone() />
                <HydrationScripts options />
                <MetaTags />
            </head>
            <body>
                <App />
            </body>
        </html>
    }
}

/// The app: Login and the setup wizard stand alone; every studio page sits
/// in [`StudioShell`]. The server only serves studio pages to a signed-in
/// Operator (see `app`'s access guard).
#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();
    view! {
        <Stylesheet id="leptos" href="/pkg/ai-video-generator.css" />
        <Title text="AI Video Studio" />
        <Router>
            <Routes fallback=|| view! { <StudioShell><NotFound /></StudioShell> }>
                <Route path=path!("login") view=Login />
                <Route path=path!("setup") view=SetupPassword />
                <Route path=path!("setup/api-keys") view=SetupApiKeys />
                <ParentRoute path=path!("") view=|| view! { <StudioShell><Outlet /></StudioShell> }>
                    <Route path=path!("") view=Productions />
                    <Route path=path!("produksi/baru") view=NewProduction />
                    <Route path=path!("produksi/:id") view=ProductionDetail />
                    <Route path=path!("produksi/:id/final") view=FinalVideo />
                    <Route path=path!("produksi/:id/buka-ulang") view=Reopen />
                    <Route path=path!("produksi/:id/ide") view=IdeaGate />
                    <Route path=path!("produksi/:id/story") view=StoryGate />
                    <Route path=path!("produksi/:id/storyboard") view=StoryboardGate />
                    <Route path=path!("produksi/:id/coded") view=CodedScenesGate />
                    <Route path=path!("produksi/:id/rekaman") view=RecordingGate />
                    <Route path=path!("produksi/:id/rekaman/:line") view=Teleprompter />
                    <Route path=path!("niche") view=NicheList />
                    <Route path=path!("niche/baru") view=NewNiche />
                    <Route path=path!("niche/:id") view=EditNiche />
                    <Route path=path!("niche/:id/gaya-suara") view=EditNicheStyle />
                    <Route path=path!("niche/:id/review-gate") view=EditNicheReviewGates />
                    <Route path=path!("niche/:id/characters") view=EditNicheCharacters />
                    <Route path=path!("niche/:id/jadwal") view=EditNicheSchedule />
                    <Route path=path!("niche/:id/musik") view=EditNicheMusic />
                    <Route path=path!("pengaturan") view=SettingsApiKeys />
                    <Route path=path!("pengaturan/telegram") view=SettingsTelegram />
                    <Route path=path!("pengaturan/claude") view=SettingsClaude />
                    <Route path=path!("pengaturan/password") view=SettingsPassword />
                    <Route path=path!("pengeluaran") view=Spending />
                    <Route path=path!("cadangan-ide") view=IdeaBacklog />
                </ParentRoute>
            </Routes>
        </Router>
    }
}

/// Sidebar on the left, the page on the right. Each page renders its own
/// Top Bar.
#[component]
fn StudioShell(children: Children) -> impl IntoView {
    view! {
        <div class="flex h-screen overflow-hidden bg-[var(--bg)]">
            <Sidebar>
                <SidebarSpendingMeter />
            </Sidebar>
            <div class="flex min-w-0 flex-1 flex-col">{children()}</div>
        </div>
    }
}

/// The Sidebar's Spending Meter, refreshed whenever a Production changes
/// (every charge is one). Nothing shows while it loads or if it fails.
#[component]
fn SidebarSpendingMeter() -> impl IntoView {
    let version = RwSignal::new(0_u32);
    on_production_change(move |_| version.update(|v| *v += 1));
    let meter = Resource::new(move || version.get(), |_| load_spending_meter());
    view! {
        <Transition fallback=|| ()>
            {move || Suspend::new(async move {
                meter
                    .await
                    .ok()
                    .map(|meter| {
                        view! {
                            <SpendingMeter
                                label=meter.label
                                percent=meter.percent
                                state=meter.state
                            />
                        }
                    })
            })}
        </Transition>
    }
}

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    console_error_panic_hook::set_once();
    leptos::mount::hydrate_body(App);
}
