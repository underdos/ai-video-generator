//! Leptos web UI, rendered on the server (`ssr`) and hydrated in the browser
//! (`hydrate`). It reaches the rest of the system through Studio only
//! (server functions, added by later tickets). UI copy is Bahasa Indonesia.

pub mod components;
pub mod pages;

use leptos::prelude::*;
use leptos_meta::{MetaTags, Stylesheet, Title, provide_meta_context};
use leptos_router::components::{Route, Router, Routes};
use leptos_router::path;

use components::Sidebar;
use pages::{NotFound, Productions};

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

/// The app shell: Sidebar on the left, the routed page on the right. Each
/// page renders its own Top Bar.
#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();
    view! {
        <Stylesheet id="leptos" href="/pkg/ai-video-generator.css" />
        <Title text="AI Video Studio" />
        <Router>
            <div class="flex h-screen overflow-hidden bg-[var(--bg)]">
                <Sidebar />
                <div class="flex min-w-0 flex-1 flex-col">
                    <Routes fallback=NotFound>
                        <Route path=path!("") view=Productions />
                    </Routes>
                </div>
            </div>
        </Router>
    }
}

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    console_error_panic_hook::set_once();
    leptos::mount::hydrate_body(App);
}
