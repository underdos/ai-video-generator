# Conventions for spec #1 (set up by ticket #2, project skeleton)

Append your own findings at the end under a heading with your ticket number.

## Workspace layout

Cargo workspace, `members = ["crates/*"]`, edition 2024, shared deps in root `[workspace.dependencies]`
(add a dep there first, then `foo.workspace = true` in the crate). Every crate has `[lints] workspace = true`.

| Crate | Home of (spec #1 module) | Status after #2 |
|---|---|---|
| `crates/app` | The single binary `ai-video-generator`: CLI roles (`serve`, `work`, none = both), `Config`, startup (connect + migrate), Axum router (`src/http.rs`), worker loop hook (`src/worker.rs`) | real |
| `crates/web` | Leptos UI (lib, features `ssr` / `hydrate`). `src/components/` = pen.dev Component Library, one file per component; `src/pages/` = screens, one file per screen; `style/` = Tailwind entry + tokens; `public/` = static assets | real |
| `crates/db` | Postgres pool, embedded migrations (`crates/db/migrations/NNNN_name.sql`), `db::status`, `db::testing::TestDb` | real |
| `crates/studio` | Studio application core (commands/queries); Production pipeline as module `studio::pipeline` | placeholder |
| `crates/queue` | Postgres job queue + worker loop (`FOR UPDATE SKIP LOCKED`, retry/backoff, concurrency caps) | placeholder |
| `crates/ledger` | Spending ledger, Video Budget estimate, Downgrade decision, Monthly Spending Limit | placeholder |
| `crates/providers` | Provider traits + real HTTP adapters + scriptable stand-ins (module per capability) | placeholder |
| `crates/compositor` | ffmpeg invocation builder/runner | placeholder |
| `crates/scheduler` | Schedules (injectable clock), Idea Backlog expiry, Working Files cleanup | placeholder |
| `crates/telegram` | Telegram bot (calls Studio only) | placeholder |

Placeholder crates contain only a doc comment. When you first use one, add it to root
`[workspace.dependencies]` (`studio = { path = "crates/studio" }`) — it was removed from there
only because cargo warns about unused workspace deps.

Dependency direction: `app` → `web`, `studio`, `telegram`, `scheduler`, `queue`, `db`; `web` (ssr only) → `studio`;
`studio` → `queue`, `ledger`, `providers`, `compositor`, `db`. UI and Telegram call Studio only.
`web` must stay compilable to wasm32 with `--no-default-features --features hydrate`: put server-only deps behind
the `ssr` feature (`dep:foo` in the `ssr` feature list), never as plain deps.

## Running things

PATH: `export PATH=$HOME/.cargo/bin:$PATH` (the worktree guard rejects `. ~/.cargo/env`). Use `CARGO_BUILD_JOBS=4`.

- Format: `cargo fmt --all --check`
- Lint: `cargo clippy --workspace --all-targets -- -D warnings`
  and the browser bundle: `cargo clippy -p web --lib --target wasm32-unknown-unknown --no-default-features --features hydrate -- -D warnings`
- Tests: `cargo test --workspace` (needs local Postgres; see below). Slow-ish: each DB test creates a database (1–15 s on this
  shared machine).
- UI build (Leptos + Tailwind v4): `cargo leptos build --release` → `target/release/ai-video-generator` + `target/site/`
  (`pkg/ai-video-generator.{css,js,wasm}`). cargo-leptos 0.3.12 is installed locally (CI/Docker use 0.3.11 prebuilt;
  0.3.12 has no GitHub release binary). It downloads the Tailwind v4 standalone CLI, wasm-bindgen and wasm-opt itself.
- Run locally: `DATABASE_URL=postgres://postgres:postgres@127.0.0.1:5432/<your_db> LEPTOS_SITE_ADDR=127.0.0.1:<port> target/release/ai-video-generator`
  (`serve` / `work` subcommands for one role). Or `cargo leptos watch`. Health: `GET /health` →
  `{"status":"ok","version":..,"database":{"status":"ok","pending_migrations":0}}`, 503 + `"degraded"` when the DB is down.
- Config: only `DATABASE_URL` is required (MASTER_KEY arrives with the keys ticket). Leptos site settings come from
  `LEPTOS_*` env vars (cargo-leptos and the Docker image set them); `Config::from_env` defaults the output name.

## Tests and the throwaway Postgres DB

- Add `db = { workspace = true, features = ["testing"] }` under `[dev-dependencies]`.
- `let test_db = db::testing::TestDb::create().await;` → empty DB with a unique name (`test_<uuid>`) on the server at
  `TEST_DATABASE_URL` (default `postgres://postgres:postgres@127.0.0.1:5432`, no DB name). `test_db.url` is its URL.
  `TestDb::migrated().await` returns `(TestDb, PgPool)` with all migrations applied. Dropping `TestDb` drops the
  database `WITH (FORCE)` — keep the value alive for the whole test.
- App-level tests: `crates/app/tests/common/mod.rs` has `start(url, Role)` (real app on an ephemeral port via
  `app::start(Config::for_tests(url), role)`) and `get(&running, path)` → `(status, body)`. Call `app.shutdown().await`.
- Tests go through public seams only (spec "Testing Decisions"): Studio, provider adapters at HTTP, and smoke tests for
  UI/HTTP. Name tests in GLOSSARY vocabulary.
- Local Postgres occasionally drops a connection under memory pressure ("server closed the connection unexpectedly");
  re-run before debugging.

## Migrations

`crates/db/migrations/NNNN_description.sql` (4-digit sequence; `0001_baseline.sql` is a no-op). Embedded at compile time
by `sqlx::migrate!` and applied by `app::start` for every role. Never edit a merged migration. If two tickets pick the
same number, the later merge renumbers. Queries use runtime `sqlx::query`/`query_as` (no compile-time `query!` macros,
so no DATABASE_URL at build time and no `.sqlx` offline data).

## UI conventions (ADR-0006)

- Tokens: `crates/web/style/tokens.css` defines one CSS var per pen.dev variable (same name, same value; numbers in px).
  `design/tokens.json` is the verbatim `GetVariables()` snapshot; `crates/web/tests/tokens.rs` fails if they drift.
  If the design's variables change: refresh tokens.json via the pen.dev MCP, then tokens.css.
- Use tokens via Tailwind arbitrary values with **type hints where ambiguous**: `bg-[var(--surface)]`,
  `text-[color:var(--text-muted)]`, `text-[length:var(--text-sm)]`, `border-[color:var(--border)]`,
  `rounded-[var(--radius-sm)]`, `gap-[var(--space-3)]`, `shadow-[0_6px_24px_var(--accent-glow)]`. Never hex.
- Note: our `--font-sans`, `--text-xs/sm`, `--radius-xs/sm/md/lg` override Tailwind's own theme vars of the same
  name, so built-in utilities like `rounded-sm`/`text-sm` also follow the design. Prefer explicit `var()` anyway.
- Gradients that one token can't express are `@utility` classes in `crates/web/style/main.css`
  (`bg-gradient-brand-mark`, `bg-gradient-primary`, `bg-gradient-nav-active`), built from tokens with `color-mix()`.
- Tailwind scans `crates/web/src` (`@source "../src"`), so class names must appear literally in Rust source (no
  `format!`-built class fragments).
- Each component's root element carries `data-pencil-id="<node id>"`. Icons: `components::Icon` with `IconName`
  (lucide, stroke `currentColor`); add variants as needed.
- App shell: `web::App` = `<Router>` + `Sidebar` + routed page; each page renders its own `TopBar` (crumbs, title,
  actions as children). Add routes in `web::App` (`<Route path=path!("niche") view=... />`). Unknown paths render
  `pages::NotFound` with HTTP 404. Sidebar nav hrefs already point at `/niche`, `/cadangan-ide`, `/pengeluaran`,
  `/pengaturan` (404 until their tickets add the routes). Nav Item active state = `aria-current="page"` (set by
  leptos_router `<A exact=true>`). Sidebar's Spending Meter (`L0Y1dt`) and nav counts are not rendered yet.
- Fonts: Geist / Geist Mono from Google Fonts in `web::shell`.

## Docker / CI

- `Dockerfile` (multi-stage, cargo-leptos build → debian slim + ffmpeg + curl, non-root, `ENTRYPOINT ai-video-generator`,
  HEALTHCHECK on /health) and `docker-compose.yml` (app + postgres:16). Docker daemon can't run here: validated only with
  `docker compose config`.
- `.github/workflows/ci.yml`: jobs fmt, clippy (server + wasm), test (postgres:16 service, ffmpeg via apt,
  `TEST_DATABASE_URL`), ui (`cargo leptos build --release`). `permissions: contents: read`; every action pinned to a
  commit SHA with the tag in a comment; `persist-credentials: false`. Toolchain comes from `rust-toolchain.toml`
  (stable + rustfmt, clippy, wasm32) via `rustup toolchain install`.

## Gotchas (from #2)

- git has no user identity on this machine. Commit with
  `GIT_AUTHOR_NAME=Claude GIT_AUTHOR_EMAIL=noreply@anthropic.com GIT_COMMITTER_NAME=Claude GIT_COMMITTER_EMAIL=noreply@anthropic.com git commit ...`
  (don't change global git config).
- The worktree guard rejects compound shell commands that run `git` together with other things, and `. ~/.cargo/env`.
  Run git commands on their own; write helper scripts to the scratchpad and pass paths as args.
- Waiting on a process with `pgrep -f "<cmd>"` inside a bash loop matches the loop itself — it never ends.
- Root `Cargo.toml` sets `[profile.dev] debug = "line-tables-only"` and no debug info for deps, to keep link memory low
  (the full debug link used ~3 GB per test binary).

## Security checks (from #3)

- `.github/workflows/security.yml`: cargo-deny, gitleaks (full history), Trivy fs, Trivy image (`--ignore-unfixed`).
  Local binaries: cargo-deny/trivy via `taiki-e/install-action` in CI; locally download release tarballs (checksum-verify).
- New third-party crate with a new license → add it to `deny.toml` `[licenses] allow` (permissive only). Our crates
  are skipped (`[licenses.private] ignore`). `openssl`/`openssl-sys` are banned: use rustls features.
- New git dependency or registry → `deny.toml` `[sources]`. New RUSTSEC ignore → only with reason + issue.
- New workflow / action: pin `owner/repo@<40-hex sha> # vX.Y.Z` and declare top-level `permissions:`;
  `crates/app/tests/workflows.rs` fails otherwise.
- Dockerfile/compose images are pinned `tag@sha256:...` with literal `FROM` lines (no ARG-built image names, or
  Dependabot can't update them). Get a digest: Docker Hub registry API `HEAD /v2/library/<repo>/manifests/<tag>`.
- gitleaks flags pen.dev `fileToken` UUIDs in `.pen` files as generic-api-key; `.gitleaks.toml` allowlists exactly that.
- The worktree guard refuses shell commands containing the substring `git` in odd places (e.g. `gitleaks`,
  `isdigit`): put those in a scratchpad script.

## Studio, access guard, routes (from #4)

- `studio::Studio` is real: `Studio::new(pool)` (+ `.with_clock(clock)`), `#[derive(Clone)]`, fields `pool` + `clock`.
  Add commands/queries as `impl Studio` blocks in their own module (`crates/studio/src/<topic>.rs`). Fatal errors:
  `studio::Error`; per-command refusal enums wrap it (`#[error(transparent)] Studio(#[from] Error)`).
- Time: `studio::{Clock, SystemClock, ManualClock}`. Tests use `ManualClock::starting_now()` (whole seconds, so
  values round-trip through Postgres' microseconds) and `.advance(time::Duration)`. Use the `time` crate
  (`OffsetDateTime`; sqlx `time` feature), NOT chrono: cargo-deny fails on chrono (RUSTSEC-2026-0543, unmaintained).
- `crates/db/build.rs` reruns on `migrations/` changes (before, a new migration file wasn't embedded until db rebuilt).
- Every request goes through `app/src/access.rs::require_operator`: no session → 303 `/login` (`/setup` on first
  run). Public = `/health`, `/favicon.svg`, `/pkg/*`, `/api/login`, `/api/setup`. Add to `is_public` only if truly public.
- Server functions get Studio with `use_context::<studio::Studio>()` (provided by `leptos_routes_with_context` in
  `app/src/http.rs`); pattern in `web/src/operator_access.rs` (return an outcome enum, `leptos_axum::redirect`).
- Studio pages are children of `<ParentRoute path=path!("") view=StudioShell..>` in `web::App` (Sidebar layout);
  `/login` and `/setup` stand alone.
- App tests: `common::request(&app, method, path, cookie, form) -> Reply {status, location, cookies, body}` (redirects
  not followed). For pages behind login: `let cookie = common::signed_in_cookie(&url).await;` AFTER `start_serve`.
- New components: `Button` (`ButtonKind`/`ButtonSize`, `button_type="submit"`), `Input` (label/name/`RwSignal`
  value/help/error signal), `Alert` (`AlertTone`), `WizardSteps current=N`. Icons added: ArrowRight, Check,
  CircleAlert, CircleCheck, Info, Lock, OctagonAlert, Pause, Sparkles.
- #5 (API Keys wizard step): `create_password` redirects to `web::operator_access::HOME_PATH` ("/"); point it at the
  API Keys step and render `<WizardSteps current=2 />` there.
- argon2/blake2 build with opt-level 3 in dev (`[profile.dev.package.argon2]`), else each hash takes seconds in tests.

## Provider keys, Seam 2, master key (from #5)

- `MASTER_KEY` (64 hex chars, `openssl rand -hex 32`) is now required by `Config::from_env`; `Config::for_tests` generates
  one. `Config.provider_endpoints` (`providers::keys::ProviderEndpoints`) holds provider base URLs: production by default,
  `http://127.0.0.1:9` (nothing listens) in `for_tests`. Point it at a mock with `ProviderEndpoints::all_at(&mock.uri())`
  and start via `common::start_serve_with(config)`. Add a field per new provider base URL there.
- `providers::keys::Provider` (Anthropic, Fal, ElevenLabs, YouTube; re-exported as `studio::Provider`) with `slug()`.
  #21 adds Telegram: new variant + `HttpKeyValidator` arm + `web::api_keys::KeyProvider` mirror (exhaustive `From` impls
  in web fail to compile until mirrored).
- Adapters get the decrypted key with `studio.api_key(Provider::X).await? -> Option<ApiKey>` (`.expose()`; Debug is
  redacted). Never log it; reqwest errors carry the URL, so use `error.without_url()` or classify (YouTube puts the key
  in the query string).
- Studio builder: `Studio::new(pool).with_master_key(key).with_key_validator(v)`; without a master key, key commands
  return `Error::Internal`. Studio tests: `providers::keys::StandInKeyValidator` (scriptable `answer`, `checks()`).
- Seam 2 tests use `wiremock` (dev-dep) with recorded bodies in `crates/providers/tests/recorded/<provider>/*.json`
  (`include_str!`). Async traits that must be `dyn`: return `providers::keys::BoxFuture<'a, T>` (no async-trait crate).
- Testing logs: capture with a global `tracing_subscriber` in a test binary of its own (a thread-local `set_default`
  misses events when other tests run in parallel, due to tracing's callsite cache). See `studio/tests/api_key_logs.rs`.
- UI: new components `Badge`/`BadgeTone`, `Toast`/`ToastHost` (pass an `RwSignal<Option<String>>`), `Tabs`/`Tab`
  (`href: None` = shown but disabled), `ApiKeyRow`. `Input` gained `id`, `placeholder`, `hide_label`; `Alert` gained
  `icon`. Icons added: AudioLines, Brain, Image, KeyRound, X, Youtube. Routes: `/setup/api-keys` (wizard step 2,
  standalone) and `/pengaturan` (API Keys tab; Telegram/Password tabs disabled until their tickets).

## Niches (from #6)

- Studio: `studio::{NicheSettings, Niche, NicheId, Format, AspectRatio, Language, StoryBeat, Usd}`;
  `create_niche`/`edit_niche` → `SaveNicheError::{NotFound, Invalid(Vec<NicheProblem>), Studio}`, `niche(id)`, `niches()`.
  `NicheSettings::default()` = Indonesian, 9:16, 60 s, default Story Template, $3.00. `Format::word_budget(language)`.
  Money: `Usd` (whole cents; `"3.50".parse()`, `amount()` → `3.50`, Display `$3.50`). Reuse it for ledger amounts if cents suffice.
- DB: migration `0004_niches.sql`: `niches` (BIGINT identity id) + `niche_story_beats(niche_id, position, ...)`.
- Web: `web::niches` holds browser DTOs + server fns (`list_niches`, `load_niche`, `save_niche` with `input = Json`);
  routes `/niche`, `/niche/baru`, `/niche/:id`. Editor tabs other than *Umum* are `<Tab label=.. />` without `href`
  (aria-disabled); give them an `href` when their ticket lands. Editor = `pages/niche_editor.rs` (one `<form>` around TopBar+main).
- New components: `Chip`, `EmptyState`, `Segment`/`SegmentedControl`, `Select` (native select, `(value,label)` options),
  `Tab`/`Tabs`, `Textarea`. `TopBar` crumbs are now generic (`Vec<impl Into<String>>`), so dynamic crumbs work.
- App tests: `common::request_json(&app, path, cookie, &json)` for JSON server fns.
- `web-sys` (feature `DataTransfer`) is a plain dep of `web` for drag-and-drop.

## Production pipeline, queue, ledger, providers, compositor (from #8)

Migrations 0006 `jobs`, 0007 productions (`ideas`, `productions`, `production_steps`, `production_events`, `stories`,
`scenes`, `lines`, `production_assets`, `publish_kits`), 0008 `spending`. Next free number: 0009.

- **Studio API**: `start_production(StartProduction{niche, idea, format: Option<Format>, video_budget: Option<Usd>,
  dry_run})` → `ProductionId` | `StartProductionError::{NicheNotFound, Invalid(Vec<ProductionProblem>), Studio}`;
  `production(id)` → `Production{status, step, steps: Vec<StepProgress>, spent: Cost, final_video, error, ..}`;
  `production_activity(id)` (newest first), `production_spending(id)` (`SpendingEntry` = `ledger::Entry`).
  Builder: `.with_providers(Providers)` (real set; default `Providers::unavailable()` = fatal "use a Dry Run"),
  `.with_assets(AssetStore::new(dir))` (default `data/`), `.with_compositor(..)`. Dry Runs always use
  `Providers::stand_ins()`. `AspectRatio::frame_size()` → (1080,1920)/(1920,1080).
- **Pipeline** (`studio/src/pipeline/`): `Step::{Idea, Story, Voices, Storyboard, Visuals, Music, Assembly, PublishKit}`
  (= the 8 rows of the S1-14 Pipeline card; slugs in DB). One file per step, each `run(&StepContext) -> StepOutcome`.
  Extend a step by editing ONLY its file. Each step runs as one `production.advance` job {production, step}; on
  `StepOutcome::Advance{detail}` the runner marks it done, moves `productions.step`, enqueues the next job in one tx;
  `StepOutcome::Wait{gate, detail}` → status `waiting`, step state `waiting`. Gates: `pipeline/gates.rs::review(ctx,
  Gate, detail)` auto-passes now — gate tickets (#10, #12) make it return `Wait` and add answer commands (approve = mark
  step done + enqueue `advance_job(next)`); steps must stay idempotent so re-running after approval skips work.
- **Idempotency rule**: check before paying (Story row exists, `lines.voice_asset`, `scenes.still_asset`,
  `stories.music_asset`, asset key), and record result + charge in ONE tx: `let mut tx = ctx.begin().await?;
  ctx.store_asset(&mut tx, key, AssetKind::Working|Final, bytes)`; `ctx.charge(&mut tx, Capability::X, &billed, note)`;
  commit. `ctx.providers()` picks stand-ins for Dry Runs. `ctx.log(msg)` → activity log. Asset files live at
  `<data>/productions/<id>/<key>` (`ctx.asset_path(key)`); keys like `line-<id>/voice.wav`, `scene-<id>/still.png`,
  `music.wav`, `final.mp4` (Final), `thumbnail.png` (Final).
- **Failures/retry** (#15 builds on it): `StepError` → retryable (provider `retryable`, DB errors) and `job.can_retry()`
  ⇒ `Queue::retry` after `queue::backoff(attempt)` (10 s doubling, max 10 min, `DEFAULT_MAX_ATTEMPTS`=5); else step
  `failed` (detail = error), production `failed` + `error`. No retry-from-step command yet.
- **Queue** (`crates/queue`): generic `jobs` rows; `Queue::enqueue(&mut tx, &NewJob)` (also `pg_notify('jobs')`),
  `claim(now, lease)` (`FOR UPDATE SKIP LOCKED`; reclaims running jobs whose `locked_until` passed), `complete/fail`
  (in caller's tx, fenced by attempt number), `retry`, `extend`. Times come from Studio's clock, so `ManualClock.advance`
  drives backoff/lease expiry in tests. Concurrency caps (#9: 2 Productions; per-provider) go in `Queue::claim` /
  `Studio::advance` (productions start as `queued`; `advance` flips them to `running`). Monthly-limit check (#25) belongs
  in the claim transaction (ADR-0003).
- **Worker**: `studio.work_once()` claims+runs one job (heartbeat extends the 10 min lease); tests call
  `studio.work_until_idle()` (deterministic, no background tasks). `app/src/worker.rs` runs 4 loops woken by
  `LISTEN jobs` + 2 s poll. Config `DATA_DIR` (default `data`; Docker `/app/data` volume `appdata`);
  `Config::for_tests` uses a fresh temp dir.
- **Ledger** (`crates/ledger`): `ledger::record(&mut tx, &Charge{production_id, niche_id, provider, capability, step,
  cost, note}, at)`; `Ledger::new(pool).production_entries/production_total/total_between(from, until)`. Money is
  `providers::Cost` (micro-USD i64, Display `$0.84`; `studio::Cost`). Video Budget estimate / Downgrade / monthly limit
  go here as functions.
- **Providers** (`crates/providers`): one module per capability — `writer::Writer` (write_story/write_publish_kit),
  `speech::Speech` (speak → `Voiced{audio, duration_ms, words: Vec<WordTiming>}`), `image::ImageGenerator`,
  `music::MusicSource`; add `video`, `research`, `sfx`, `quality` the same way + a `Providers` field + a stand-in +
  `Capability` variant. Calls return `Result<Billed<T>{value, provider, cost}, ProviderError{retryable, message}>`.
  Real adapters get keys via `providers::KeyStore` = `studio.key_store()`; plug them into the real set in
  `app/src/lib.rs` (`let real_providers = Providers { writer: Arc::new(ClaudeWriter::new(endpoints, keys)), ..
  Providers::unavailable() }`). Stand-ins (`providers::stand_in::{StandInWriter, StandInSpeech, StandInImages,
  StandInMusic}`) share a `Script`: `.script().fail_next(n, ProviderError::retryable(..))`, `.charge(Cost)`, `.calls()`;
  clones share state (keep one, pass `Arc::new(clone)` in `Providers{..}`). Stand-in speech = 400 ms/word WAV with timings;
  writer fills the Word Budget (2–12 Scenes).
- **Compositor** (`crates/compositor`): `Compositor::render(&Timeline{width, height, fps, scenes: Vec<SceneVisual{visual:
  Visual::AnimatedStill{image}, duration}>, voices: Vec<PlacedAudio{path, start}>, music}, out)` — one ffmpeg call,
  libx264/aac, music at 0.2 under voices over a silent base track, output written atomically. `probe(path)` →
  `Probe{width, height, fps, duration, has_audio}` (use it in tests). #13: add motion to `Visual`, captions/ducking as
  new `Timeline` fields in `filter_graph`. A 15 s 1080p render takes ~10 s here: keep Seam 1 Niches at 15 s.
- **Seam 1 harness**: `crates/studio/tests/common/mod.rs` — `studio()` / `studio_with(providers)` → `Harness{studio,
  clock, assets}`, `short_niche(&studio)` (15 s Format).
- **Web**: `web::productions` (DTOs + server fns `new_production_choices`, `start_production` (Json, `{form:{..}}`),
  `load_production`; `step_title(slug, state)`, `status_label`). Routes `/produksi/baru` (modal over `Productions`),
  `/produksi/:id` (S1-14, static SSR; live updates are #9). Dashboard "Produksi Baru" is a link to `/produksi/baru`.
  New components: `Modal`/`ModalBody`/`ModalFooter` (close is a link), `ToggleRow` (role=switch), `PipelineStep` +
  `PipelineStepState`. `Segment` gained `disabled`. Icons added: CircleDashed, Hand, Loader, Pencil, Play, Timer.
  Utilities: `bg-gradient-modal-header`, `bg-gradient-live-card`, `bg-gradient-progress`. Times shown are UTC.

## Niche style & voice (from #7)

- Studio: `Niche` now has `style: NicheStyle` (`visual_style: VisualStyle`, `image_model` = fal.ai endpoint id from
  `studio::IMAGE_MODELS`, `narrator_voice: Option<NarratorVoice{id,name}>`, `captions`, `caption_style: CaptionStyle`,
  `music_folder: Option<PathBuf>`). `create_niche` uses the DB defaults (= `NicheStyle::default()`); `edit_niche` leaves
  style alone; `edit_niche_style(id, style)` → `SaveNicheStyleError::{NotFound, Invalid(Vec<NicheStyleProblem>), Studio}`.
  `VisualStyle::prompt()` is the style text for image prompts.
- DB: migration `0005_niche_style.sql` adds the style columns to `niches`.
- Music library: `studio.music_library(path) -> Result<MusicLibrary{track_count, moods}, MusicLibraryProblem>`.
  Layout: each sub-folder of the library folder is a mood tag (tracks at any depth below it); files in the root have no
  mood; dot-files ignored; tracks = `studio::TRACK_EXTENSIONS`. Reuse it to pick music by mood.
- Voices: `providers::voices::{VoiceCatalog, HttpVoiceCatalog, StandInVoiceCatalog, Voice, VoiceListError}` (ElevenLabs
  `GET /v2/voices`, paged, filtered by `verified_languages`/`labels.language`; language preview preferred).
  `Studio::with_voice_catalog(..)`; `studio.narrator_voices(Language) -> Result<Vec<Voice>, NarratorVoicesError::{NoApiKey,
  Provider, Studio}>`. `VoiceListError::is_retryable()` is the retryable/fatal split; `keys::{reason, redact}` are
  `pub(crate)` for reuse by other ElevenLabs/HTTP adapters.
- Web: `web::niche_style` (server fns `load_niche_style`, `list_narrator_voices`, `check_music_folder`,
  `save_niche_style` with `input = Json`), route `/niche/:id/gaya-suara`. Editor tabs are rendered by
  `pages::niche_editor::NicheTabs { id, active: NicheTab }` — add a `NicheTab` variant + path when your tab lands.
  `Card` and `NicheNotFound` in `niche_editor.rs` are `pub(crate)` for other editor tabs.
- New components: `AudioPlayer` (hE9BM; `src: Option<String>`, `label`, real `<audio>` with play/pause + progress
  waveform), `Toggle` (hgMKi, `role="switch"`) and `ToggleRow` (wq3uo; `id`, `title`, `description`, `checked`).
  `Select` gained `disabled`. Icons added: Play, FolderOpen. `web-sys` features `HtmlMediaElement`/`HtmlAudioElement`.
  CSS utility `bg-gradient-image-placeholder` for image slots without content.
- Gotcha: sccache served a stale `db` crate after a new migration (sqlx's `migrate!` reads files sccache can't see).
  `crates/db/build.rs` now writes a fingerprint of `migrations/` into an included file, so this is fixed.

## Storyboard Gate, fal.ai images, gate answers, media route (from #12)

- Migration `0011_storyboard_gate.sql`: `scenes.audio_asset`, `still_regenerating`, `still_feedback`, `still_error`,
  `still_version`.
- **Gates**: `pipeline/gates.rs::review` returns `Wait` for gates where `Gate::waits()` is true (Storyboard now; #10 adds
  Story; Autopilot #19 hooks in there). Answer a waiting gate with `pipeline::pass_gate(&mut tx, production, gate, message,
  now)` (step done, Production → next step as `queued`, advance job enqueued, activity logged) after locking the
  production row (`lock_at_gate` pattern in `studio/src/storyboard_gate.rs`).
- Studio: `storyboard(id) -> Option<Storyboard>`, `regenerate_still(id, SceneId, Option<feedback>)`,
  `approve_storyboard(id)` → `StoryboardGateError::{ProductionNotFound, NotAtGate, SceneNotFound, Regenerating,
  Studio}`; `VisualKind`, `SceneId`. Regeneration is job kind `storyboard.regenerate_still` (dispatched in
  `studio/src/worker.rs`); a fatal failure sets `still_error`, never fails the Production.
- Seam 1 harness: `common::work_through_gates(studio, id)` runs a Production to its end approving every waiting gate;
  `common::work_to_storyboard_gate`. Extend both when your gate waits (e.g. approve the Story Gate there).
- Storyboard step also mixes each Scene's voiced Lines into `scene-<id>/voices.m4a` and all of them into
  `storyboard/voices.m4a` (`Compositor::mix_audio`); `Compositor::duration(path)` probes audio-only files.
- `providers::image::FalImages` (fal.ai queue: submit → poll `status_url` → `response_url` → download); prices are a
  per-model table in `image/fal.rs`. `ImageGenerator::quote(&request) -> Cost` gives the price before generating.
  `ProviderEndpoints.fal_queue` (`https://queue.fal.run`). `StandInImages::requests()` records requests.
  Use `FalImages` as the model for the fal.ai video adapter (same queue protocol).
- **Production files over HTTP**: `GET /media/produksi/{id}/{*key}` (app `http.rs`, `tower-http` `fs` ServeFile, range
  requests) serves any asset key the Production recorded (`studio.production_asset(id, key)`), behind login.
  Build URLs with `web::productions::media_url(id, key)`. Final Video download (#17) can reuse it.
- Web: `web::storyboard` (server fns `load_storyboard`, `regenerate_still`, `approve_storyboard` → `GateAnswer`), route
  `/produksi/:id/storyboard` (`web::productions::storyboard_path`), component `StoryboardTile`. Detail page shows
  "Buka Storyboard Gate" while waiting there. Icons added: Ellipsis, LoaderCircle, RefreshCw. Utilities:
  `bg-gradient-decision-bar`, `bg-gradient-still-pending`. Page polls (2 s) while a still regenerates.

## Voicing and duration fit (from #11)

- Migration `0010_story_duration_fit.sql`: `stories.fits` (how many times the Story was fitted to its duration).
- Real speech adapter: `providers::speech::ElevenLabsSpeech::new(base_url, keys)` (`POST /v1/text-to-speech/{voice}/with-timestamps`,
  `eleven_multilingual_v2`, mp3; words built from the character alignment; cost = `character-cost` header (else text chars) ×
  `PRICE_PER_1000_CHARACTERS` ($0.30, `.with_price_per_1000_characters`)). Empty voice → `DEFAULT_VOICE`. Plugged into the
  real set in `app/src/lib.rs`. Seam 2 test `providers/tests/speech.rs`.
- `Writer::fit_story(&FitBrief{story, language, duration_seconds, voiced_ms, word_target}) -> StoryDraft` trims/extends a voiced
  Story; unchanged Lines must come back verbatim (only changed Lines are re-voiced). Required trait method; `ClaudeWriter`
  implements it (story model, `fit_prompt`, story schema with the Story's beats; Seam 2 `recorded/anthropic/fit_ok.json`).
- Voices step (`pipeline/voices.rs`): voices unvoiced Lines with `niche.style.narrator_voice` (empty = provider default),
  sets running-step detail `Line k dari n`, places Lines (150 ms gap), and loops: outside ±10% and `fits < 2` → fit_story,
  diff by Scene/Line position (changed Lines lose voice/words/duration), charge Writing + `fits+1` in one tx.
- Studio query `production_voicing(id) -> Option<Voicing{target_ms, duration_ms, lines, voiced_lines, fits, scenes:
  Vec<VoicedScene{duration_ms, lines: Vec<VoicedLine{character, text, start_ms, duration_ms, words: Vec<WordTiming>, audio}>}>}>`.
  Storyboard/Captions can reuse it (word timings relative to the Line; Line start relative to its Scene).
- Stand-ins: `StandInSpeech::set_ms_per_word(ms)` (miss the target on purpose), `.spoken()` (requests in order);
  `Script::pass_next(n)` + `fail_next` makes a LATER call fail (e.g. the 2nd Line).
- Web: `ProductionView.voicing: Option<VoicingView{voiced_lines, lines}>`; the Now card bar follows Lines while voicing.

## Story Gate, Claude writer (from #10)

- Migration `0009_story_gate.sql`: `scenes.beat/title`, `stories.rule_violations/factual_claims/checked_at/
  edited_after_check`, `story_revisions`, productions status `rejected` (`ProductionStatus::Rejected`, "Ditolak").
- Gates: `pipeline/gates.rs::waits(gate)` lists the gates that pause (Story now; #12 adds Storyboard there, #19 adds
  Autopilot). Answer commands live in their own module (`studio/src/story_gate.rs`: `approve_story`, `reject_story`,
  `request_story_revision`, `cancel_story_revision`, `edit_story` → `StoryGateError`; query `story_review`). Pattern:
  conditional `UPDATE productions … WHERE status='waiting' AND step='x'` → `pipeline::set_step_state` (now
  `pub(crate)`) → `log_event` → `Queue::enqueue(advance_job(id, next))`, one tx.
- A revision re-queues the Story step; the step revises every pending revision, then re-checks.
- Writer trait: `check_story(StoryCheckBrief) -> StoryCheck{rule_violations, factual_claims}`; `StoryBrief.revision:
  Option<StoryRevision{previous, feedback}>` (reuse it for the duration-fit trim/extend); `SceneDraft` gained `beat`,
  `title`. Each Production now charges 3 Writing entries (Story, check, Publish Kit). `StandInWriter` gives ≥ 1 Scene per
  template beat (15 s Niche → 4 Scenes), `.claim(vec![FactualClaim])` scripts claims, its check flags avoid-list topics.
- Real writer `providers::claude::ClaudeWriter` (plugged into app's real `Providers`): Messages API, `anthropic-version:
  2026-10-21`, structured outputs (`output_config.format` json_schema; forced tool_choice is rejected on current
  models), `fallbacks: "default"` + beta header, Opus 5.5 for Stories, Sonnet 5.5 for check/Publish Kit; cost from
  `usage` × `ModelPrice` (priced as the answering model). Seam 2 recordings in `tests/recorded/anthropic/`.
- Seam 1: `common::work_through_gates(studio, id)` runs the worker and approves gates until idle — extend it when
  your gate waits.
- Web: `web::story_gate` (`load_story_gate`, `answer_story_gate` Json with `StoryAnswer` enum), route
  `/produksi/:id/story`; production detail shows a "Review Story" link while the Story waits. New components
  `SceneCard` (VCyoo), `LineRow` (CCkM8), `SkeletonBlock` (NkwNL), `EyebrowTag` (imTes); `Alert` takes an action as
  children. Icons: CircleMinus, Film, Mic, Text, WandSparkles. Utilities `bg-gradient-story-head`, `bg-gradient-skeleton`.
- Gotcha: a big page view made `app` fail with "queries overflow the depth limit"; split it into `.into_any()` parts.
- Gotcha: under load an `app` build takes 20–30 min here; run long cargo commands with `run_in_background`.

## Real assembly: motion, Captions, ducking, library music (from #13)

- Compositor: `Visual::AnimatedStill { image, motion: Motion }` (`ZoomIn/ZoomOut/PanLeft/PanRight/Parallax`,
  `Motion::for_scene(i)` cycles so neighbours differ); each still is ONE input frame expanded by `zoompan` to
  `round(duration*fps)` frames (module `compositor/src/motion.rs`). Motion Clips (#14) = new `Visual` variant there.
- `Timeline.captions: Option<Captions{style: compositor::CaptionStyle, lines: Vec<CaptionLine{words: Vec<CaptionWord
  {text, start, end}>}>}>` (times on the video timeline) → ASS script written next to the output and burned in with
  the `ass` filter (libass; font "DejaVu Sans", `fonts-dejavu-core` installed in Docker/CI). Styling in
  `compositor/src/captions.rs`. Studio maps `studio::CaptionStyle` → `compositor::CaptionStyle` in `assembly.rs`.
- Music is ducked with `sidechaincompress` keyed on the mixed voices; Sound Effects (#Slice 5) should join the
  voices mix (or the key) in `filter_graph`.
- Compositor tests: `crates/compositor/tests/final_video.rs` renders tiny frames (fast) and inspects frames/audio
  bands with ffmpeg (`frame()`, `band_level()`, `white_pixels()` helpers).
- Music step: generation first; on a FATAL provider error it copies a track from `niche.style.music_folder`
  (`music_library::pick_track(folder, mood, seed=production id)`: exact mood-tag match > shared words > any track)
  into `music.<ext>`; no charge. Step detail `Mood: x · library · <tag> · <file>`. Retryable errors still retry.
  Real `Providers.music` is still `Unavailable`, so real Productions need a Niche music library until Slice 5.

## Trend research and Idea Gate (from #17)

- Migration `0012_idea_research.sql`: `niches.novelty_threshold` (default 40), `productions.idea_id` now NULLable (research
  Productions have no Idea until chosen), `idea_research` (one row per research run/round: guidance, stage, past_videos,
  discarded), `research_sources` (signals per source per round), `ideas` gained research columns (`production_id`,
  `research_round`, `angle`, `source_label`, 3 scores, `evidence` JSONB, `reasoning`, `edited`, `state` proposed/chosen/rejected).
  #18 Idea Backlog: unchosen researched Ideas are `state='proposed'` rows of a Production whose gate passed; add expiry there.
- Studio: `start_research(StartResearch{niche, format, video_budget, dry_run})` → Production that researches in the Idea step
  and waits at `Gate::Idea`; `idea_gate(id) -> Option<IdeaGate{state, round, guidance, stages, ideas (score desc), discarded,
  novelty_threshold, ..}>`; `choose_idea`, `edit_idea(IdeaEdit)`, `research_again(id, guidance)`, `reject_ideas` →
  `IdeaGateError`. `set_novelty_threshold(niche, u8)`; `Niche.novelty_threshold`. Score = rounded mean of trend/fit/novelty
  (`pipeline::total_score`). Autopilot (#19): hook in `pipeline/idea.rs` before `gates::review(ctx, Gate::Idea, ..)` and choose
  the top Idea; schedules (#20) call `start_research`.
- Providers: `providers::research` (`TrendSource` trait with `kind() -> TrendSourceKind::{WebSearch, YouTube}`, `TrendBrief`,
  `Trends{signals, sources_read}`, `TrendSignal`, `IdeaBrief`/`IdeaDraft`/`Evidence`); `Providers.trends: Vec<Arc<dyn TrendSource>>`
  (empty in `unavailable()`, test literals need `trends: Vec::new()`); `Writer::propose_ideas` (required method);
  `Capability::Research`. Real: `claude::ClaudeWebSearch` (Sonnet 5.5 + `web_search_20260209`, NO structured outputs because
  web search citations are always on; signals = cited pages; $0.01/search from `usage.server_tool_use`; handles `pause_turn`),
  `research::youtube::YouTubeTrends` (mostPopular + search + statistics, cost 0, quota → fatal). A fatal source error skips that
  source (stage `Failed`); retryable retries the step; recorded sources are never asked again.
  `claude.rs` now has `post_messages`/`token_cost`/`check_stop_reason` helpers for new Claude adapters.
- Stand-ins: `StandInTrends::{web_search(), youtube()}` (`set_signals`, `briefs()`, `script()`); stand-in writer's Novelty =
  100 − word overlap with past videos.
- Web: `web::idea_gate` (server fns `load_idea_gate`, `answer_idea_gate` Json `IdeaAnswer`), route `/produksi/:id/ide`
  (`idea_gate_path`), page polls while researching. Components `IdeaCard` (nXCJM), shared `PipelineStrip` (k3tSzb, moved from
  the Storyboard page; `productions::pipeline_strip(&Production)`). Icons: Globe, ListChecks, MessageCircle, Radar. Utility
  `bg-gradient-research`. *Produksi Baru* has `research: bool` in its form.
- Seam 1 harness `work_through_gates` chooses the top Idea at the Idea Gate.

## Final Video & Publish Kit (from #14)

- Migration `0013_publish_kit_thumbnail.sql`: `publish_kits.thumbnail` (chosen asset key; NULL = first option).
- Publish Kit step stores Final assets `thumbnail-1..3.<ext>` (stills of Scenes spread first→last) and `publish-kit.txt`
  (title, description, hashtags, AI-label reminder). `studio::AI_LABEL_REMINDER` is the reminder text.
- Studio: `final_video(id) -> Option<FinalVideo{video: DeliveredFile{key, bytes}, width, height, fps, duration, captions,
  publish_kit: PublishKit{title, description, hashtags, thumbnails: Vec<ThumbnailOption{file, chosen}>, file}, cost:
  CostBreakdown{per_step: Vec<StepCost{step, cost}>, total}, made_at, working_files_retention, working_files_until}>`
  (None until status Done; probes the MP4 with ffprobe). `choose_thumbnail(id, key)` → `ThumbnailError`.
  Retention: `DEFAULT_WORKING_FILES_RETENTION` (14 days), `Studio::with_working_files_retention(..)`; until = Final Video
  asset `created_at` + retention. #31: make it configurable (Config/settings) and delete Working Files after it.
- Ledger: `Ledger::production_totals_by_step(id) -> Vec<(step slug, Cost)>`.
- `StandInWriter::publish_kit_briefs()` records Publish Kit briefs.
- Web: `web::final_video` (`load_final_video`, `choose_thumbnail`, `final_video_path` → `/produksi/:id/final`), page
  `pages::FinalVideo` (S1-17), detail page links to it when done. Component `VideoPlayer` (eCuax; `poster: Option<String>`,
  `aspect` class). `Chip` icon is now optional. Icons: BadgeAlert, Copy, Download, FileText. web-sys features `Clipboard`,
  `Navigator` (copy buttons use `window().navigator().clipboard().write_text`). Downloads are `<a download=..>` on media URLs.

## Concurrency cap, dashboard, live updates (from #9)

- **Places** (`studio/src/pipeline/places.rs`): at most `MAX_RUNNING_PRODUCTIONS` (2) Productions have status `running`;
  `queued` now means "in line, no job yet". Only `pipeline::admit(tx, now)` flips queued → running (oldest id first,
  advisory lock) AND enqueues its `advance_job`. Never `Queue::enqueue(advance_job(..))` for a Production that isn't
  running: put it in line with `pipeline::queue_production(tx, id, step, now)` (sets queued + step, then admits).
  Whatever moves a Production out of `running` (gate wait, done, failed, cancel revision) must call `admit` in the same
  tx. `Studio::advance` only runs jobs of `running` Productions. Start → running at once if a place is free.
- Migration `0014_production_updates.sql`: triggers on productions, production_steps, production_events,
  production_assets, scenes, spending → `pg_notify('production_updates', production_id)`. New per-Production tables
  that pages show live should get the same trigger (`notify_production_update('<id column>')`).
- Studio: `productions(Option<NicheId>) -> Vec<ProductionSummary>` (newest first, one query), `production_stats() ->
  ProductionStats` (month = UTC calendar month of the clock), `production_updates() -> ProductionUpdates` (`next()` →
  `ProductionId`; one PgListener connection each).
- App: `app/src/live.rs` = ONE relay listener → broadcast → SSE `GET /api/produksi/live` (`web::live::LIVE_PATH`, event
  `production`, data = comma-separated ids, coalesced 300 ms; stream ends on shutdown).
- Web: `web::live::on_production_change(|change: Change| ..)` (browser-only EventSource; `change.touches(id)`); pages
  bump a `version` signal in the Resource key and render with `<Transition>`. Used by dashboard + detail page; gate pages
  still poll. `load_dashboard(niche)` server fn; status filter is client-side (`StatusFilter`).
- Components: `StatTile`/`StatTone` (lS8P0), `ProductionRow` (BWq1Y), `Progress`/`ProgressFill` (E3wqS9, detail page uses
  it too). `Segment` label is now `String`. Icons: FlaskConical, Hourglass. Deps: `futures-util` (app), `send_wrapper`
  (web hydrate), web-sys `EventSource`, `MessageEvent`.

## Retries, failure, resume (from #15)

- Migration `0015_retries.sql`: drops `jobs.max_attempts`; adds `production_steps.retries` (automatic retries since the
  step last started afresh). Next free number: 0016.
- Retry decisions: `queue::RetryPolicy{max_attempts, first_backoff, max_backoff}` (`studio::RetryPolicy`, default 5 /
  10 s / 10 min; `retry_at(&job, now) -> Option<time>`), held by Studio (`.with_retry_policy(..)`), from Config
  `RETRY_MAX_ATTEMPTS` / `RETRY_BACKOFF_SECONDS`. `Job` no longer has `max_attempts`/`can_retry`; `queue::backoff` is
  gone. New job kinds that retry: use `Studio::retry_at(job, &StepError, now)` (pipeline/mod.rs). `Queue::retry` now
  runs in the caller's connection/tx like `complete`/`fail` (false = job reclaimed by another worker: roll back).
- `studio.retry_production(id)` → `RetryProductionError::{ProductionNotFound, NotFailed, Studio}`: resets the failed
  step (pending, detail NULL, retries 0), clears `error`, logs, `queue_production` at that step.
  `StepProgress.retries`; `Step::label()` = Indonesian step name ("Suara", "Penggabungan", ...).
- `studio::JOB_LEASE` is exported. Crash test pattern (`studio/tests/resume.rs`): a test-local provider wrapper that
  returns `std::future::pending()` on its Nth call and notifies; spawn `work_through_gates`, `abort()` the task, restart
  with `studio.clone().with_providers(..)`, advance the clock past `JOB_LEASE`.
- Web: `ProductionView.failure: Option<FailureView{step, step_label, error, at, retries}>` (replaces `error`);
  `StepView.retries`; server fn `retry_production` (`/api/production/retry`, form `id`, → bool). Detail page renders
  `FailureCard` (qDEr3) and hides the Now card when failed; activity section has `id="aktivitas"`. Icon `RotateCcw`,
  utility `bg-gradient-failure-card`.

## Spending page and Monthly Spending Limit (from #25)

- Migration `0016_monthly_spending_limit.sql`: `spending_limit` singleton (`monthly_limit_micros`, default $150), `jobs.spends`,
  trigger notifying `production_updates` for every queued/running Production when the limit changes.
- **Halting** (ADR-0003): `NewJob::spending(bool)` marks jobs that spend money; `Queue::claim(conn, now, lease, may_spend)`
  now runs in the caller's tx and passes over spending jobs unless `may_spend`. `Studio::work_once` checks
  `ledger::limit_reached(tx, now)` in the claim tx. `advance_job(id, step, dry_run, now)` / `regenerate_still_job(.., dry_run, ..)`
  spend unless Dry Run, so Dry Runs keep running at the limit. New job kinds that call paid providers must set `.spending(true)`.
  Nothing else changes state: held jobs wait and run once the month rolls over (UTC) or the limit is raised.
- Ledger: `ledger::{month_of, monthly_limit, set_monthly_limit, limit_reached}`, `Ledger::{totals_by_niche, totals_by_provider,
  totals_by_production}` (moved `month_of` from studio's dashboard).
- Studio (`studio/src/spending.rs`): `set_monthly_spending_limit(Usd)` → `SetSpendingLimitError::{NotPositive, Studio}`,
  `monthly_spending() -> MonthlySpending{month, next_month, spent, limit, reached, projected}` (+ `percent()`, `warning_at()`),
  `spending_report() -> SpendingReport{month, per_niche, per_provider, top_productions}`. `Production.paused` /
  `ProductionSummary.paused` = held by the limit (real, queued/running, current step not running).
  **#20 Schedules: skip a tick while `studio.monthly_spending().await?.reached`. #21 Telegram: notify when it becomes reached.**
- Web: `web::spending` (`load_spending_meter`, `load_spending`, `save_spending_limit` form `limit`), route `/pengeluaran`
  (`SPENDING_PATH`), page `pages::Spending`. `Sidebar` takes children (rendered at the bottom); `StudioShell` passes the
  live-refreshing `SpendingMeter` (L0Y1dt). Dashboard: `DashboardView.limit_reached` banner (M2ig8), `StatsView.limit_reached`
  (`StatTone::Danger`), rows/detail badge "Dijeda · batas" from `paused`. Utility `bg-gradient-spending-month`.
  The DOWNGRADE column shows "—" until the Video Budget tickets.

## Autopilot per Review Gate (from #19)

- Migration `0017_review_gate_autopilot.sql`: `niches.idea_gate_autopilot/story_gate_autopilot/storyboard_gate_autopilot`,
  `idea_backlog_days` (1–30, default 7). Next free: 0018. #18 Idea Backlog expiry reads `Niche.review_gates.idea_backlog_days`.
- Studio: `Niche.review_gates: ReviewGateSettings{idea, story, storyboard: GateMode::{Manual, Autopilot},
  idea_backlog_days, novelty_threshold}` (the Novelty threshold moved here from `Niche.novelty_threshold`);
  `edit_review_gates(id, settings)` → `SaveNicheError` (`NicheProblem::IdeaBacklogDaysOutOfRange`). `.mode(Gate)`.
- `pipeline/gates.rs::review` decides: Manual → `Wait`; Autopilot → Idea picks the top-scored proposed Idea of the
  latest run (`idea::choose_top_idea`, others stay `proposed` for the Backlog), Story passes only with no rule
  violation and every factual claim `supported` (`story::passes_content_rules`), Storyboard passes (also after a Downgrade). Every
  auto-approval / hold is logged (`"<Gate> lolos otomatis (Autopilot) · …"`, `"Autopilot menahan <Gate>: …"`); a held
  gate waits like a Manual one. Budget pauses (#Slice 4) must return `Wait` regardless of Autopilot.
- Web: `web::review_gates` (`load_review_gates`, `save_review_gates` Json `{id, form}`), route `/niche/:id/review-gate`
  (`NicheTab::ReviewGate`). `Input` gained `disabled`. Icons: LayoutGrid, ScrollText, ShieldAlert. Utility
  `bg-gradient-gate-autopilot`. SSR doesn't render `bind:value`, so smoke tests check the serialized resource.

## Motion Clips, Video Budget estimate, Downgrade (from #26)

- Migration `0018_motion_clips.sql`: `niches.video_model` (NULL = Animated Stills only; default Kling 2.1 Standard),
  `scenes.downgraded`, `scenes.visual_kind_chosen` (Operator switched it), `scenes.clip_assets TEXT[]` (clip keys in
  playing order), `productions.first_estimate_micros` (estimate before Downgrade; NULL = visuals not planned). Next free: 0020 (0019 is #18).
- Providers: `providers::video` (`VideoGenerator::{generate, quote(model, duration), longest_clip(model)}`, `VideoRequest`
  with the first frame as `Media`), `Providers.video`, `Capability::Video`. Real `video::FalVideo` (per-model clip lengths
  and per-second list prices in `video/fal.rs`; still sent as a data URI). The fal.ai queue protocol is shared in
  `providers/src/fal.rs` (`FalQueue::run/download`); `FalImages` uses it too. `StandInVideo` (needs ffmpeg) makes a real
  MP4 from the first frame with a 1 kHz tone track, whole seconds up to `set_longest_clip` (default 5 s); quote = script cost
  per clip. Test `Providers { .. }` literals need `video:`.
- Studio: `NicheStyle.video_model`, `VIDEO_MODELS`, `NicheStyleProblem::UnknownVideoModel`. `Storyboard` gained
  `motion_clips_available`, `downgrade: Option<DowngradeNotice{first_estimate, scenes}>`, `spent_by: Vec<(Capability, Cost)>`;
  `StoryboardScene.{downgraded, motion_clip_cost}`; `estimated_cost` = planned Motion Clips + `music_cost` (Background Music still to generate, `MusicSource::quote`; 0 for library-only; committed in the Downgrade estimate too, final review S6). `switch_visual_kind(id, scene,
  VisualKind)` → `StoryboardGateError::NoVideoModel` too.
- Pipeline (`pipeline/visuals.rs`): `plan` runs once at the end of the Storyboard step (before the gate): all Scenes Motion
  Clips, then `ledger::downgrade(budget, committed, planned_least_important_first)`. Importance: Hook > payoff (first Scene
  of the last required beat) > first Scene of other required beats > repeat Scenes of a beat > optional beats; Operator
  choices last. The Visuals step runs the estimate again (Scenes with clips are committed), then makes clips: Scene split
  into `longest_clip` pieces, piece k>0 starts from `Compositor::last_frame` of piece k-1; each piece stored + charged in
  one tx (`clip_assets` append guarded by cardinality). Storyboard Gate on Autopilot passes after a Downgrade and logs it
  (`"Storyboard Gate lolos otomatis (Autopilot) · N Scene di-Downgrade …"`, `visuals::downgraded` in `gates::review`; final review S1). Over budget even fully Downgraded → budget decision pause (see #27). #28 Quality Check: Downgrade = set `visual_kind =
  'animated_still', downgraded = true`.
- Compositor: `Visual::MotionClip { clips }` (scaled+cropped to the frame at the Timeline fps, concatenated, last frame held
  if short, trimmed to the Scene; clip audio never mapped). `Compositor::last_frame(video, png)`.
- Web: `web::storyboard` `switch_visual_kind` (`/api/storyboard/visual-kind`, form `production, scene, motion`),
  `TileView.{visual: TileVisual, cost, motion_cost}`, `StoryboardView.{visual_summary, over_budget, downgrade, breakdown}`.
  Tile action = switch button (`uefQ1`), the ellipsis button opens *Ulangi*. Budget card `hjpn4` (`#rincian-biaya`).
  Icons: ArrowDown, ArrowDownWideNarrow. Spending page DOWNGRADE column = `ProductionSpending.downgraded`.

## Idea Backlog (from #18)

- Migration `0019_idea_backlog.sql`: `ideas.backlog_from/backlog_until`, idea states `started` (produced from the backlog)
  and `discarded`. A backlog entry = `state='proposed' AND backlog_until IS NOT NULL`. (0018 left for #26.)
- Passing the Idea Gate (Operator `choose_idea` or Autopilot `choose_top_idea`) calls
  `idea_backlog::shelve_unchosen(tx, production, now)`: the latest run's proposed Ideas get `backlog_until = now +
  niche.idea_backlog_days`. Expiry is that stored time vs. Studio's clock; no job runs. Expired entries stay listed
  (greyed) for `EXPIRED_BACKLOG_SHOWN_FOR` (7 days).
- Studio: `idea_backlog(Option<NicheId>) -> Vec<BacklogIdea{id, niche, niche_name, title, angle, source_label, score,
  shelved_at, expires_at, lifetime, remaining, expired}>` (most time left first), `start_from_backlog(IdeaId, dry_run)`
  (Niche's Format/budget; Production's `idea_id` = the backlog Idea, so it skips research and the Idea Gate; idea step
  detail "Cadangan Ide"), `discard_backlog_idea(IdeaId)` → `BacklogError::{NotInBacklog, Expired, Studio}`.
  #21 Telegram can reuse these. Productions are inserted via `productions::insert_production(tx, NewProduction, msg, now)`.
- Web: `web::idea_backlog` (`load_idea_backlog(niche)`, `produce_backlog_idea(id)`, `discard_backlog_idea(id)` →
  `BacklogOutcome`), route `/cadangan-ide` (`IDEA_BACKLOG_PATH`), page `pages::IdeaBacklog`. *Produksi Baru* reads
  `?riset=1&niche=<id>` (used by *Riset Sekarang*).

## Recurring Characters (from #22)

- Migration `0020_recurring_characters.sql`: `recurring_characters` (niche_id CASCADE, name unique per Niche
  case-insensitively, look, role, `voice_id/voice_name`, `reference_asset/source/version/generating/error`).
- Studio (`studio/src/recurring_characters.rs`): `recurring_characters(niche)`, `recurring_character(id)`,
  `create_recurring_character(niche, CharacterSettings{name, look, role, voice: Option<CharacterVoice>})`,
  `edit_recurring_character`, `delete_recurring_character`, `regenerate_character_reference`,
  `upload_character_reference(id, bytes)` (PNG/JPEG/WebP by magic bytes, ≤ `MAX_REFERENCE_UPLOAD_BYTES`),
  `character_reference_file(id) -> Option<PathBuf>` → `CharacterError::{NicheNotFound, NotFound, Invalid(Vec<CharacterProblem>),
  Generating, UnsupportedImage, TooLarge, Studio}`. Name, look, and a voice are required; voices are distinct among a
  Niche's Recurring Characters (`VoiceTaken{by}`). Create enqueues job `character.reference` (spending; dispatched in
  `worker.rs`) with `providers.images` (real set, no Dry Run): portrait 768×1024 from the look in the Niche's style/model,
  charged to the ledger with `production_id NULL`, step `characters`. Fatal failure → `reference.error`.
- Niche files: `AssetStore::niche_path(niche, key)` / `write_niche` → `<data>/niches/<id>/characters/<cid>/reference-<v>.<ext>`
  (kept forever, not Working Files). **#24**: use `character_reference_file(id)` as the locked reference image input.
- Usage (`RecurringCharacter.usage{videos, of_videos}`) = Productions of the Niche with a Line whose `character` equals the
  name (case-insensitive) / all its Productions. **#23**: if Lines get linked to Recurring Characters by id, switch the
  `COLUMNS` subquery to that.
- Web: `web::recurring_characters` (`load_characters`, `save_character` Json `{niche, character: Option, form}`,
  `delete_character`, `regenerate_reference`), route `/niche/:id/characters` (`NicheTab::Characters`), page
  `pages::EditNicheCharacters` (no wrapping `<form>`; the upload is a native multipart form). App route
  `CHARACTER_REFERENCE_ROUTE` = `/media/characters/{id}/reference`: GET serves, POST (field `file`) uploads and 303s back
  with `?character=<id>&upload=<UploadOutcome code>`. axum `multipart` feature enabled in `app`. Component
  `CharacterCard` (g4HP7C). Icons `Upload`, `UserPlus`.

## Schedules per Niche (from #20)

- Migration `0021_schedules.sql`: `niche_schedules` (one row per Niche with a Schedule; no row = off). 0020 was left for #22.
- `crates/scheduler` is the pure calendar (deps: `time` only): `Schedule{enabled, days: Days, start: Time, videos_per_day}`,
  `Days` (weekday bitset, Monday = bit 0), `WEEK`, `SCHEDULE_OFFSET` (WIB, UTC+7; start times are WIB),
  `runs_after(t)`, `upcoming(now, n)`, `due(since, now)` (latest run in `(since, now]`; older missed runs are not caught up).
  Dependency direction is `studio → scheduler` (Studio re-exports `Days, Schedule, WEEK, SCHEDULE_OFFSET, Weekday`).
  Idea Backlog expiry / Working Files cleanup (#31) can add their calendar bits here; their DB work stays in Studio.
- Studio (`studio/src/schedules.rs`): `edit_schedule(niche, Schedule)` → `SaveScheduleError::{NotFound, Invalid(Vec<ScheduleProblem
  ::{NoDays, VideosPerDayOutOfRange}>), Studio}` (1–`MAX_VIDEOS_PER_DAY`=5); `schedule(niche) -> Option<NicheSchedule{schedule,
  upcoming}>` (`UPCOMING_RUNS`=4); `run_schedules() -> Vec<ScheduledRun::{Started{niche, at, productions}, Skipped{niche, at,
  reason: SkipReason::MonthlySpendingLimit}}>` = the ticker. One tx: `FOR UPDATE SKIP LOCKED` on enabled schedules, due
  since `GREATEST(updated_at, last_run_at)`, `ledger::limit_reached` → skip, else `insert_production` × videos per day (real,
  research, Niche Format/budget; activity "Produksi dimulai · Jadwal HH:MM · riset tren"), `last_run_at = run`. Saving a
  Schedule never fires a run whose time already passed. **Release row locks explicitly (`tx.rollback()`) on early return**: a
  dropped tx rolls back later, and the next tick would SKIP the still-locked rows.
- App: `app/src/ticker.rs` ticks `run_schedules` (and `delete_expired_working_files`) every 30 s in the `serve` role. #21 Telegram can notify from `ScheduledRun`.
- Web: `web::schedules` (`load_schedule`, `save_schedule` Json `{id, form}` → `SaveScheduleOutcome::Saved(upcoming)`), route
  `/niche/:id/jadwal` (`NicheTab::Schedule`), page `pages::EditNicheSchedule` (EEg8M). The gate reminder (Alert Accent) says how
  far a scheduled Production gets from the Niche's Review Gate modes. Icon added: CalendarClock.

## Multi-voice dialogue (from #23)

- Lines still name their speaker by text (`lines.character`, `None` = Narrator); NOT linked by id, so #22's usage count
  stays name-based. A name matching a Niche Recurring Character (trimmed, case-insensitive) IS that Character.
- Migration `0022_production_characters.sql`: new Characters of a Production (`name` unique per Production
  case-insensitively, `voice_id/voice_name`). Recurring Characters are not stored there: their Niche voice is read live.
- `studio/src/cast.rs`: `cast(conn, production, niche) -> Vec<CastMember{role: CastRole::{Narrator, Recurring(id), New},
  name, voice: Option<CharacterVoice>}>` (Recurring, New, then Narrator; only speakers with Lines); `voice_for(cast,
  speaker)`; `cast_new_characters(studio, production, niche, dry_run)` gives unvoiced new Characters distinct voices
  (Operator's ElevenLabs voices for the language via `narrator_voices`, else `studio::CHARACTER_VOICES`; Dry Runs always
  the built-in list), skipping the Narrator's (or `ElevenLabsSpeech::DEFAULT_VOICE`), the Niche's Recurring and other
  new Characters' voices. Called after the Story step writes/revises and before each voicing pass.
  **#24**: Character References per Cast member start from `cast()`.
- `StoryBrief.characters: Vec<CharacterBrief{name, look, role}>` (Niche's Recurring Characters; test literals need it).
  Claude story schema: each Line has required `speaker` (`""` = Narrator; "Narrator"/"Narator" also parse as Narrator);
  `story_json` sends speakers in revisions/fits/checks. `StandInWriter::set_speakers(vec![None, Some(..)])` attributes
  Lines round-robin (default Narrator only), `.story_briefs()`.
- Studio: `StoryReview.cast`. Web: `StoryGateView.{cast: Vec<CastView>, voices}`, `LineView.{character, kind: CharacterKind}`; Cast
  panel `O3b0p` only when a Character speaks (screen id `TrwIz`). `Chip` gained `accent`; `LineRow` gained
  `character`/`character_icon`/`accent`. Icon `User`.

## Telegram notifications and gate actions (from #21)

- Migration `0023_telegram.sql` (0022 is #23): `telegram_settings` singleton (bot id/username, linked `chat_id`, per-event
  toggles, `web_url`, pending feedback, last Autopilot summary) and `telegram_notifications` (outbox: kind, production, detail,
  `dedupe_key`, `due_at`, state pending/sent/skipped/failed).
- `providers::keys::Provider::Telegram` is NOT in `Provider::ALL` (= the API Keys tab; ledger totals use it too); `from_slug`
  still knows it. Key check = `GET {telegram}/bot<token>/getMe`; `ProviderEndpoints.telegram`. Exhaustive `match provider` in
  web needed a Telegram arm. `web::api_keys::KeyProvider::Telegram` mirrors it; `ApiKeyRow` gained `title` (override).
- `providers::telegram`: `TelegramApi` (`bot_info`, `updates` long poll, `send(chat, &Message{title, lines, buttons})`,
  `answer_button`, `remove_buttons`), real `HttpTelegram` (token from the KeyStore, plain text + bold title entity), `StandInTelegram`
  (`push(UpdateEvent)`, `sent()`, `answers()`, `removed_buttons()`, `fail_next_sends`), `UnavailableTelegram` (Studio's default).
- Studio (`studio/src/telegram.rs`): `with_telegram(Arc<dyn TelegramApi>)`, bot I/O `telegram_updates`/`send_telegram_reply`/`answer_telegram_button`/`remove_telegram_buttons` (the bot crate depends on Studio only; types re-exported as `studio::Telegram{Chat,Message,Update,Event}`), `telegram_settings()`,
  `set_telegram_notifications(NotificationToggles)`, `set_telegram_web_url`, `telegram_link_code() -> TelegramLinkCode{code, expires_at}` (one-time, `LINK_CODE_LIFETIME` 15 min; migration 0030), `link_telegram_chat(&Chat, code) -> ChatLink` (`/start <code>`; final review S7),
  `unlink_telegram_chat`, `telegram_chat()`, `send_telegram_test`, `ask/take_telegram_feedback`, `deliver_notifications()`.
  Saving the Telegram key (`save_api_key`) asks `getMe` and unlinks the chat if the bot changed.
  **Events**: call `telegram::notify(&mut tx, production, NotificationEvent::X, now)` in the transaction that makes the event
  (pipeline runner: gate wait, done, failed; `gates::review`: Autopilot pass). It writes a row only while a chat is linked and the
  toggle is on. Messages are built at delivery time (stale gate messages are skipped). A new pause kind (#27 budget pause)
  goes through `StepOutcome::Wait` and is notified as a gate wait; give it its own message in `notification_message` if needed.
  Spending 80%/100% is noticed by the deliverer (dedupe per month + limit). Autopilot passes go out as one summary after 20:00 WIB.
  Button data = `TelegramAction::{data, parse}`. Message links use `web_url` (recorded from the browser's Host/X-Forwarded-*
  headers whenever the Telegram tab loads) and mirror the web routes in `telegram.rs::paths`.
- `crates/telegram`: `Bot::new(studio)`, `bot.poll(&mut offset, wait)`, `bot.handle(&update)`; `telegram::run(studio, shutdown)`
  (serve role) = long poll while a token is saved + `deliver_notifications` every 3 s. Tests: `crates/telegram/tests/bot.rs`.
- Web: `web::telegram` (`load_telegram` (also records `web_url`), `save_telegram_notifications` Json `{form}`, `send_telegram_test`,
  `unlink_telegram_chat`), route `/pengaturan/telegram` (`TELEGRAM_SETTINGS_PATH`), page `pages::SettingsTelegram` (toggles save
  on change; polls every 3 s while waiting for `/start`). Icon `Send`. The Jadwal gate reminder says "(notifikasi Telegram)" when
  a chat is linked.

## Character References in the Storyboard (from #24)

- Migration `0024_character_references.sql` (0023 left for #21): `production_characters.reference_asset/version/
  regenerating/error` + a `production_updates` notify trigger on `production_characters`.
- `ImageRequest.references: Vec<Media>` (test literals need it): reference images, in the order the prompt names them.
  `FalImages` sends any request with references to `fal-ai/flux-pro/kontext/max/multi` (`image_urls` as data URIs,
  aspect ratio, $0.08/image; `quote` follows). `Media::data_uri()` (providers-internal, spec #64 review) builds them.
- Pipeline (`pipeline/references.rs`): the Storyboard step first makes a reference for every new Cast Character without one
  (asset `character-<id>/reference-<v>.<ext>`, Working; prompt from the Scenes that show it, via
  `recurring_characters::reference_request`; charged Image "Character Reference · <name>"), then each still gets the
  references of the Characters who speak in its Scene or whose name its visual description contains (whole word).
  Recurring Characters reuse the Niche file (missing → logged, still made without it). `still_request(.., &[Reference])`.
- Studio: `Storyboard.characters: Vec<StoryboardCharacter{name, kind: ReferenceKind::{Recurring(CharacterId),
  New(NewCharacterId)}, reference, regenerating, error}>`; `regenerate_new_character_reference(production,
  NewCharacterId)` → `StoryboardGateError` (new `CharacterNotFound`); job `storyboard.regenerate_reference` stores the new
  reference and, in the same tx, flags + enqueues `regenerate_still` for every Scene showing the Character. Approve
  refuses (`Regenerating`) while a reference is being made. `Studio::lock_at_gate` is `pub(crate)`.
- Web: `StoryboardView.characters: Vec<CharacterReferenceView>`, server fn `regenerate_reference`
  (`/api/storyboard/reference`, form `production, character`), strip `DI74m` on the Storyboard Gate (only when a
  Character speaks); page polls while a reference regenerates.

## Generated Background Music, music source, ducking (from #29)

- Migration `0025_niche_music.sql` (0024 is #24): `niches.music_source` (`generated_or_library`/`generated`/`library`),
  `niches.music_ducking_db` (6–30, default 18), `stories.music_source` (`generated`/`library`, where the music came from).
- Real music: `providers::music::ElevenLabsMusic::new(base_url, keys)` (`POST /v1/music`, `music_v1`, `force_instrumental`,
  prompt from the Story's mood, `music_length_ms` clamped to 3 s–10 min; answer = raw MP3; cost = length × `PRICE_PER_MINUTE`
  ($0.15, `.with_price_per_minute`); `ElevenLabsMusic::price(per_minute, ms)`). Plugged into app's real set. Seam 2:
  `providers/tests/music.rs` (`recorded/elevenlabs/music.mp3`, `music_*.json`). `StandInMusic::requests()`.
- Studio (`studio/src/niche_music.rs`): `Niche.music: MusicSettings{source: MusicMode::{GeneratedOrLibrary, Generated, Library},
  ducking: Ducking}`; `edit_music_settings(id, settings)` → `SaveNicheError` (`NicheProblem::{DuckingOutOfRange, MusicLibraryMissing}`);
  `latest_music(niche) -> Option<LatestMusic{production, key, mood, origin}>`; `generated_music_cost(Format)`.
  Music step: Library → library only (never calls the provider); Generated → a fatal error fails the Production at Music;
  GeneratedOrLibrary → a fatal error, or a retryable one on the job's last attempt (`StepContext.last_attempt`), falls back to the library (final review S2).
- Compositor: `Timeline.ducking: compositor::Ducking` (= `studio::Ducking`, `decibels_down(n)`): the sidechain compressor keys on
  the voices boosted 36 dB and its `mix` keeps `10^(-n/20)` of the music, so the music sits ~n dB lower under speech.
  **#30 Sound Effects**: SFX should not join the ducking key (only voices duck the music).
- Web: `web::niche_music` (`load_music_settings`, `save_music_settings` Json `{id, form}`), route `/niche/:id/musik`
  (`NicheTab::Music`), page `pages::EditNicheMusic` (S5-01 `lab9Q`): left = Background Music card (`M8NIT`, source radios +
  ducking slider + timeline preview), right column `nz2Yv` = *Pratinjau musik terakhir* (`EU8GE`). **#30**: add the Sound
  Effect card (`x2Nmx`) at the top of `nz2Yv` and the SFX row to the timeline preview. `niche_style::convert` is `pub(crate)`.

## Budget decision pause (from #27)

- Migration `0026_budget_pause.sql`: `productions.budget_pause_estimate_micros` (NULL = not paused for a budget decision),
  productions status `cancelled` (`ProductionStatus::Cancelled`, "Dibatalkan"), Telegram notification kind `budget`.
- Pipeline: `StepOutcome::BudgetPause{estimate}` (no Gate; ignores Autopilot). `visuals::plan` returns `Some(estimate)` when
  even every Scene Downgraded is over budget (plan NOT recorded, so the Storyboard step re-plans from scratch when it runs
  again); `visuals::run` returns the pause itself. `finish_step` → `budget_pause::pause` (step `waiting` "Keputusan biaya",
  status `waiting`, log, `NotificationEvent::BudgetPause` under the gate toggle, `admit`).
- A budget pause at the Storyboard step is NOT the Storyboard Gate: `lock_at_gate` refuses (`NotAtGate`) and
  `Storyboard.at_gate` is false. Code that treats "waiting at step X" as a gate should check `Production.budget_pause`.
- Studio: `Production.budget_pause: Option<BudgetPause{step, estimate, video_budget, niche_budget, spent, motion_clips, scenes,
  raise_to}>` (`raise_to` = estimate rounded up to the next $0.50), `ProductionSummary.budget_paused`;
  `decide_budget(id, BudgetDecision::{RaiseBudget(Usd), BackToStoryGate, Cancel})` → `BudgetDecisionError::{ProductionNotFound,
  NotPaused, BudgetTooLow{estimate}, Studio}`. Raise = this Production's `video_budget_cents` only, step re-queued. Back =
  Story step `waiting` at the Story Gate, Voices..Visuals reset to pending, `first_estimate_micros` cleared. Cancel = status
  `cancelled`, paused step `failed` "Produksi dibatalkan".
- Web: `ProductionView.budget_pause: Option<BudgetPauseView>`, server fn `decide_budget` (`/api/production/budget`, Json
  `{id, choice: BudgetChoice}`) → `BudgetAnswer`. Detail page shows `BudgetDecisionCard` (jZt6w) instead of the Now card,
  badge "Dijeda · biaya", step "Keputusan biaya", and the Info column cancel button (bsuOw). Icons: Scale, Scissors, CircleStop.
  Utility `bg-gradient-budget-decision`.

## Sound Effects per Scene (from #30)

- Migration `0027_sound_effects.sql` (0026 left for #27): `niches.sound_effects` (default on) and `sound_effects` (per Scene:
  `position`, `description`, `line_position`, `word` (NULL = Line start), `duration_ms`, `asset`, `error`), CASCADE with scenes.
- Writer: `StoryBrief.sound_effects: bool` and `SceneDraft.sound_effects: Vec<SoundEffectDraft{description, line, word,
  duration_ms}>` (test literals need both). Claude's story schema requires `sound_effects` per Scene (`word` "" = Line start,
  `seconds` clamped 0.5–10); `story_json` sends them in revisions/fits. Stand-in writer marks one in every other Scene
  (`STAND_IN_SOUND_EFFECTS`; the first lands on word `itu`).
- Providers: `providers::sound_effects` (`SoundEffects` trait, `ElevenLabsSoundEffects` = `POST /v1/sound-generation`,
  `eleven_text_to_sound_v2`, cost = `character-cost` credits × $0.30/1000, else 40 credits/s), `Providers.sound_effects`
  (**test `Providers { .. }` literals need it**), `Capability::SoundEffects`, `StandInSoundEffects` (2.5 kHz tone, `requests()`).
  `music::{refusal, request_failed}` are `pub(crate)` for other ElevenLabs adapters.
- Studio: stored by `story_gate::replace_scenes` / read by `load_draft`; a duration fit keeps saved Sound Effects of kept
  Scenes. Music step generates pending ones (store + charge in one tx; fatal → `error`, logged, left out; retryable → retry).
  `sound_effects::placed(conn, id)` resolves each to the video timeline (word match, else Line start); assembly puts them in
  `Timeline.sound_effects` (compositor mixes them over voices + ducked music, never into the ducking key).
  Queries: `production_sound_effects(id)`, `latest_sound_effects(niche) -> Vec<SoundEffect{scene, description, at, duration,
  audio}>`; `set_sound_effects(niche, bool)`, `Niche.sound_effects`, `sound_effect_cost()`.
- Web: `MusicSettingsForm.sound_effects`, `MusicEditorData.{sound_effect_estimate, sound_effect_examples}`; Sound Effect card
  `x2Nmx` + SFX timeline row `pW2a0` on `/niche/:id/musik`. `ToggleRow.description` is now `impl Into<String>`. Icon
  `AudioWaveform`.

## Quality Check with retry and Downgrade (from #28)

- Migration `0028_quality_check.sql` (0027 left for #30): `niches.quality_check` (default on), `niches.quality_check_attempts`
  (1–5, default 3), `scenes.quality_status` (NULL / `passed` / `downgraded` / `failed` / `accepted`), `scenes.quality_attempts`,
  `scenes.quality_reasons TEXT[]`, `scenes.quality_note`; Telegram notification kind `quality` (gate toggle).
- Providers: `providers::quality` (`QualityChecker::check(QualityRequest{subject: Still|MotionClip, visual_description, style,
  frames}) -> Billed<Verdict{passed, summary, defects}>`), `Providers.quality`, `Capability::Quality` ("Quality Check").
  Real `claude::ClaudeQualityCheck` (Sonnet 5.5, images as base64 blocks, structured output); Seam 2 `providers/tests/quality_check.rs`.
  `stand_in::StandInQuality` passes by default; `.find_defects_next(n, &[..])` / `.pass_next(n)`, `.requests()`. Test
  `Providers { .. }` literals need `quality:`. `Compositor::inspection_frame(input, at, jpg)` = one frame ≤1024 px.
- Studio: `NicheStyle.quality_check: QualityCheckSettings{enabled, max_attempts}` (`NicheStyleProblem::QualityCheckAttemptsOutOfRange`).
  `quality_check(id) -> Option<QualityCheckReport{max_attempts, scenes: Vec<SceneQuality{status: QualityStatus, reasons, note, ..}>,
  pause}>` (None before Visuals, or check off and nothing checked); `decide_quality_check(id, QualityDecision::{Accept,
  RegenerateStill, Cancel})` → `QualityDecisionError::{ProductionNotFound, NotPaused, Studio}`.
- Pipeline (`pipeline/quality.rs`, called from `visuals::run` per Scene when on): Motion Clip made → middle frame of each clip
  judged → fail = reason appended, `clip_assets` cleared, attempt+1, in one tx with the charge; after `max_attempts` or when the
  Video Budget can't pay another attempt → Downgrade (`visual_kind='animated_still', downgraded=true`). Animated Still judged by
  its still (never regenerated automatically); fail → `StepOutcome::QualityPause{scene}` (step `waiting` "Quality Check gagal",
  status `waiting`; not a gate, ignores Autopilot). RegenerateStill reuses `storyboard::regenerate` via `still_regenerating`.
- Web: `web::quality_check` (`QualityCheckView`, server fn `decide_quality_check` `/api/production/quality`, Json `{id, choice}`),
  `ProductionView.quality_check`. Detail page renders `QualityCheckCard` (`yghNi` + pause rule alert) from Visuals on; on a pause,
  a decision block (`vWDP5`), badge "Dijeda · QC", Now card hidden. Gaya & Suara tab: Quality Check card (`Vbjaz`).

## Reopen and Working Files retention (from #31)

- Migration `0029_reopen_retention.sql` (0028 left for #28): `productions.caption_style` (reopen override; NULL = Niche's),
  `productions.reopens`, `productions.working_files_deleted_at`.
- Studio (`studio/src/reopen.rs`): `reopen_options(id) -> Option<ReopenOptions{expired, working_files_until, working_files,
  music: ReopenMusic, scenes: Vec<ReopenScene{cost, clips, ..}>, lines: Vec<ReopenLine>, captions, ..}>` (None unless Done),
  `estimate_reopen(id, &ReopenChanges)` / `reopen_production(id, ReopenChanges{music, scenes: Vec<SceneChange>, lines:
  Vec<LineChange>, caption_style})` → `ReopenEstimate{cost, reused, working_files}` | `ReopenError`. A reopen clears what
  changes (music asset, a Scene's clips + `still_regenerating`/`still_feedback`, a Line's voice + its Scene mix + voice
  track, `final.mp4`, thumbnails when a Scene changes), resets steps from the earliest touched one and `queue_production`s it.
- **Reopened Productions** (`ProductionRecord.reopens > 0`): `gates::review` passes every gate (logged), the Voices step never
  fits the Story again, Visuals never adds clips to a Scene that has some, the Storyboard step remakes `still_regenerating`
  Scenes via `storyboard::regenerate`. New steps must stay idempotent so a reopen reuses everything not cleared.
- With the Quality Check on, a reopened Scene is checked again: the reopen also resets its `quality_status`/`_attempts`/
  `_reasons`/`_note`, so `quality::check_scene` remakes and judges it (retry, Downgrade, pause as usual). Scenes with a verdict
  keep it and their clips. The "keep clips" skip in `visuals::run` only applies with the check off.
- Retention: `delete_expired_working_files()` (ticked by `app/src/ticker.rs`) deletes `kind='working'` rows and every
  file of the Production but the Final ones once `final.mp4` is older than the retention (Config
  `WORKING_FILES_RETENTION_DAYS`, 1–365, default 14). `FinalVideo.{reopenable, working_files_deleted_at}`.
- Web: `web::reopen` (`load_reopen`, `estimate_reopen` / `reopen_production` Json `{id, form: ReopenForm}`), route
  `/produksi/:id/buka-ulang` (`reopen_path`), page `pages::Reopen` (u9D2y); Final Video page shows *Buka ulang* or the expired
  state (LQ34C). *Produksi Baru* reads `?ide=` (`reopen::new_production_from_idea`). Component `Checkbox` (c16YJO). Icons:
  ArchiveX, Captions, Music, Recycle, TextCursorInput.

## Release and CD (from #16)

- `.github/workflows/release.yml`: release-please (push to `main`) → image job (Trivy gate, CycloneDX SBOMs on the
  Release, push `X.Y.Z` + `latest` to GHCR with BuildKit provenance, signed attestations only on public repos or with
  repo var `SIGNED_ATTESTATIONS=true`) → deploy job (`environment: production`, SSH, `deploy/deploy.sh`). Chained with
  `needs`, not `release: published` (GITHUB_TOKEN releases don't trigger workflows). `workflow_dispatch` re-deploys a tag.
- release-please uses `release-type: simple` + toml `extra-files` (`$.workspace.package.version` in `Cargo.toml`,
  `$.package[?(!@.source)].version` in `Cargo.lock`): the `rust` type can't handle our workspace (no root `[package]`,
  glob members). Every crate must keep `version.workspace = true`; `workflows.rs` checks it and the manifest version.
- `deploy/deploy.sh` (runs on the VPS) is tested in `crates/app/tests/deploy.rs` with a fake `docker` on `PATH`.
  Production stack: `deploy/docker-compose.yml` + `deploy/Caddyfile`; secrets stay in `app.env`/`db.env` on the VPS.
  No workflow line may mention `MASTER_KEY` (`workflows.rs`). Operator setup: `docs/deploy.md`.
- Validate workflows locally with actionlint (release binary; it runs shellcheck on `run:` blocks if on PATH).


## Final review fixes

- **Paid calls go through `ctx.paid(Provider::X).await?`** (returns `Paid`, derefs to `Providers`; keep it for the length
  of the call). For a real Production it takes the provider's concurrency slot, then checks `ledger::limit_reached`:
  reached → `StepError::SpendingLimit`, and the runner `hold_step`s (step `pending`, logged, `Queue::release` hands the
  job back without using an attempt; the claim-time check then holds it). So the Monthly Spending Limit is exact between
  the calls of one step too. `ctx.providers()` is only for quotes and other free questions. Regeneration jobs release
  the same way.
- **Per-provider concurrency**: `studio::ProviderConcurrency{anthropic, fal, elevenlabs, youtube}` (defaults 4/4/2/2),
  `Studio::with_provider_concurrency`, Config `PROVIDER_CONCURRENCY_<NAME>` (1–32). Slots are per process (shared by
  all Studio clones). Non-pipeline paid calls take a slot with `studio.provider_slots.take(provider)`.
- `StepContext.last_attempt`: true on the job's last attempt (a retryable failure now is final).
- Storyboard Gate regeneration jobs share `Studio::regenerate_now(job, Regeneration::{Still, Reference})`.
- `StartProduction`/`StartResearch` gained `narrator_voice: Option<NarratorVoice>` (test literals need it), stored in
  `productions.narrator_voice_id/_name` (migration 0031); `production_record` puts it in `niche.style.narrator_voice`,
  so every step (and `story_review`'s cast) uses it. `Production.narrator_voice`. *Produksi Baru* lists voices with
  `niche_style::list_narrator_voices` inside the Format override.
- Web server functions get Studio and log errors with `crate::server::{studio, internal}` (ssr only); don't copy them.
- Never create a `Resource` in a view that the page's `<Suspense>` re-renders and read it under that Suspense: on the
  server every resolve re-renders the view and makes a new Resource, without end. Give such a view its own
  `<Transition>` (see `pages/reopen.rs` `Changes`), or create the Resource above the Suspense.
- Providers: `providers::transient(status)` (429, 408, any 5xx) and `ProviderError::from_status(status, message)` decide
  retryable vs fatal for every HTTP adapter; ElevenLabs refusals use `music::refusal(what, ..)`.
- `Cost::from(usd)`; `Step::label()` is the step's one name (web `step_title` falls back to it, a web test checks);
  `Gate::{ALL, slug, from_slug}`; app `ticker.rs` (Schedules + Working Files cleanup); the Quality Check card's choices
  come from `NicheStyleEditorData.quality_check_attempt_choices` (`studio::QUALITY_CHECK_ATTEMPTS`).
- GLOSSARY terms in code: `CharacterKind`, `LineView.character`, `LineRow character`/`character_icon`,
  `ReopenLine.character`; Sound Effect assets are `scene-N/sound-effect-ID.ext`.

## Change password, Keluar, Settings tabs (from #45)

- Pengaturan pages render `pages::settings_tabs::SettingsTabs active=SettingsTab::X`. A new tab (e.g. Claude, S6-01 `h059B`)
  is one enum variant and one `tab(..)` line there, not a per-page `<Tabs>` row.
- A server function that needs the caller's session token uses `operator_access::session_cookie::current()`.
- `studio.change_password(session, current, new, confirmation)` shares the sign-in lockout counter (`check_password` in
  `studio::operator_access`); `/api/sign_out` (Sidebar `sObkj`) clears the cookie and redirects to `/login`.

## One-off CLI commands (from spec #41 ticket #42)

- `app::Cli::action()` → `Action::Run(Role)` or a one-off command (`Action::ResetPassword { yes }`); `Cli::role()` is
  gone. A new one-off command = `Command` variant + `Action` variant + a `pub mod` in `crates/app/src/` with
  `run(.., input: impl BufRead, output: impl Write)`; `main.rs` sends its logs to stderr and reads only the env it needs
  (`reset-password` needs only `DATABASE_URL`, not `MASTER_KEY`). Test it through the binary
  (`env!("CARGO_BIN_EXE_ai-video-generator")`, see `app/tests/reset_password.rs`).
- `Studio::reset_password()` → `PasswordReset { password_cleared, sessions_ended }`.

## Claude backends and the subscription CLI (from spec #41 ticket #46, ADR-0007)

- Every Claude capability is wired as `providers::claude::ClaudeBackends` (writer, quality, and the web-search trend
  source). Each call asks `KeyStore::claude_backend()` (default `ApiKey` in the trait; Studio's `StoredKeys` reads the
  `claude_settings` row) and goes to the HTTP adapters or to `ClaudeCli`. A new Claude job = a method on both adapters
  plus one `switch!` arm in `claude/backends.rs`. Never fall back from one backend to the other.
- `ClaudeCli` reuses the HTTP adapter's prompts, schemas and parsers (`claude::story_prompt`, `quality::{prompt, schema,
  parse}`, ...); keep them shared, so the two backends answer the same way. CLI flags, the child env and the result
  parsing live in `claude/cli.rs`; Seam 2 tests use the `FakeClaude` script in `providers/tests/claude_cli.rs` and
  recorded results in `tests/recorded/claude_cli/` (only `not_logged_in.json` and `auth_failed.json` are real captures).
- The subscription token is a key under `Provider::ClaudeSubscription` (slug `claude_subscription`), not in
  `Provider::ALL` (so not in the API Keys list). Saved only through `Studio::save_claude_token` (checked by the
  `TokenChecker` from `Studio::with_claude_token_checker`; tests use `stand_in::StandInTokenChecker`).
- `ProviderError::usage_limit(message, resets_at)` sets `usage_limit_until`; the pipeline pauses for it instead of
  retrying (`pipeline::pause_for_claude_limit`: step Pending with its detail, `productions.claude_limit_until`,
  `Queue::defer(job, until)`, one `NotificationEvent::ClaudeLimit`). Any provider can return it.
- `Billed::new(value, provider, cost)` and `Billed.estimate` (`Charge.estimate` → `spending.estimate_micros`): an
  estimate is information only; it never counts toward the Video Budget or Monthly Spending Limit.
  `Ledger::estimates_between` sums it.
- `Queue::defer(conn, job, run_at, now)` releases a claimed job without counting the attempt, claimable from `run_at`.
- WIB clock times for the Operator: `studio::wib_clock(at)` → `15:01`. Web `claude_pause_label(at)` builds the
  "Dijeda · kuota Claude, lanjut pukul HH:MM" badge (list row and detail).
- App config `CLAUDE_BIN` (`Config.claude_bin`, image `/usr/local/bin/claude`); `Config::for_tests` points it at a path
  that doesn't exist, so app tests never reach a real CLI. The CLI version and SHA-256 are ARGs in the `Dockerfile`.

## Delivery notes on Lines (from spec #41 ticket #48)

- Migration `0033_line_delivery.sql`: `lines.delivery` (nullable). `LineDraft.delivery: Option<String>` (test literals need
  it); always store it through `providers::writer::delivery_note` (whitespace collapsed, empty → `None`, cut at a word
  with `…` past `DELIVERY_NOTE_MAX_CHARS` = 120).
- Claude story schema: each Line has required `delivery`; `story_json` sends notes in revisions, fits and checks. Both
  backends share it. A fit keeps the note of an unchanged Line; a changed Line takes the writer's new note, else its old one.
- `LineReview.delivery`, `LineEdit.delivery: String` (empty removes it). Editing a note never touches the Line's voice.
  Speech never sees the note (`SpeechRequest` has no field for it).
- Stand-ins: `STAND_IN_DELIVERY` on every written Line, `STAND_IN_FITTED_DELIVERY` on Lines a fit changes.
- Web: `LineView.delivery`, `LineEditForm{id, text, delivery}` (was a tuple); `LineRow delivery=RwSignal` renders slot
  `X5mQGO` (hidden when empty and read-only). Icon `MessageSquareQuote`. Studio tests: `Harness.pool` for setup only.

## Voice providers, Azure Speech (from spec #41 ticket #47)

- Stored voice ids carry their provider: `providers::voices::VoiceId` (`elevenlabs:<id>`, `azure:<voice name>`,
  `operator`); `VoiceId::parse` reads a bare id as ElevenLabs. Every save path stores `VoiceId::to_string()` (studio
  `narrator_voices::qualified`, `niche_style::qualified_narrator`); migration 0034 qualified the old rows. A
  `SpeechRequest.voice` carries the raw provider id (`VoiceId::name()`), never the qualified one.
- `Providers.azure_speech` (`AzureSpeech`, stand-in `StandInSpeech::azure()`, billed to `Provider::AzureSpeech` at $0);
  pick a voice's adapter with `providers.speech_for(VoiceProvider)` and its key with `VoiceProvider::key_provider()`.
  New `Providers { .. }` literals in tests need `azure_speech`.
- Keys with a region: `Provider::needs_region()`, `keys::Credentials { key, region }`, `KeyValidator::check_credentials`,
  `KeyStore::region`; `provider_keys.region` holds it in clear (only the key is encrypted). Studio saves with
  `save_api_key_in_region` and reads `credentials(provider)`; web `ApiKeyRow` shows the region input when
  `KeyProvider::needs_region()`.
- `VoiceCatalog::voices(&Credentials, language)`. Pickers use `studio.voice_choices(language)` →
  `Vec<VoiceGroup { provider, state: Listed | NoApiKey | Failed }>` (web `niche_style::list_voice_choices` →
  `VoiceGroupView`, `voice_option_groups` for a `<Select groups=..>` with `OptionGroup`s). Azure has no samples:
  `studio.voice_preview(id)` makes one with the real adapter, caches it at `<data>/voice-previews/azure/<name>.mp3`,
  served at `VOICE_PREVIEW_ROUTE`; play such URLs with `AudioPlayer on_demand=true` (preload none).
- Azure refusals: 429 retryable, 403 fatal, both name the free quota (`speech::azure` `FREE_QUOTA`); the adapter also
  keeps F0's 20 requests per 60 s window, on top of `ProviderConcurrency.azure` (`PROVIDER_CONCURRENCY_AZURE`, default 1).
- Migration tests: `TestDb::migrated_before("<migration description>")` gives a database just before that migration;
  run the rest with `db::migrate`. The WebSocket mock for Azure is in `providers/tests/azure_speech.rs`.

## Recording Gate, "Suara saya" (from spec #41 ticket #49)

- `Step::Recording` (slug `recording`, label "Rekaman") sits between Story and Voices; `Gate::Recording` is its gate,
  always `GateMode::Manual`, never shown in Review Gate settings (`review` false). Migration 0035 added the
  `production_steps` row to every Production (done when its Story step was) and `lines.takes`. `Step::ALL` has 9 entries
  now: test arrays of step states need one more.
- A Line is Recorded when its resolved voice (`cast::voice_for`) is `VoiceId::operator()`:
  `recording_gate::recorded_line_ids(conn, production, niche)`. The step advances without asking when there are none.
  `operator` is never auto-assigned to a new Character; two Recurring Characters still can't both use it.
- Studio API: `recording_gate(id) -> Option<RecordingGate>`, `record_take(id, line, &bytes) -> Take` (≤
  `MAX_TAKE_BYTES`, audio sniffed by magic bytes, stored as `line-{id}/voice.{ext}`, Working File; #50 cleans and aligns it, see below), `finish_recording(id)` (refuses with `TakesMissing{missing}`).
  After the gate, Voices voices only the TTS Lines and skips the fit loop when any Line is Recorded.
- `ReopenLine.recorded`: a changed Recorded Line reopens at `Step::Recording` at no cost; Budget Pause "back to Story
  Gate" resets from Recording.
- `compositor.duration()` decodes the file when ffprobe has no duration (browser WebM from `MediaRecorder`).
- Studio tests: `common::take(ms)` is a WAV tone; `Harness::work_through_gates` records every missing take with it and
  passes the Recording Gate.
- Web: `recording_gate` module (paths, `TAKE_ROUTE` `/media/rekaman/{production}/{line}` multipart field `file`,
  answer JSON `TakeOutcome`), pages `RecordingGate` (`/produksi/:id/rekaman`) and `Teleprompter`
  (`/produksi/:id/rekaman/:line`, Line = its global number). `recorder` module: `MicError` (any target) and, under
  `hydrate`, `Recording::start/stop/cancel` and `upload`. `VoiceProviderKind::Operator` / `operator_voice_group()` adds
  "Suara saya" to every picker. New web-sys features (MediaRecorder, FormData, fetch, ...) and `js-sys`,
  `wasm-bindgen-futures` deps are hydrate-only.

## Take cleanup and word alignment (from spec #41 ticket #50)

- `record_take` checks the gate, cleans the take with `Compositor::clean_take(input, output) -> Duration` (mono,
  `silenceremove` both ends keeping 0.1 s, two-pass linear `loudnorm` to `compositor::TAKE_LOUDNESS_LUFS` = -16, MP3
  44.1 kHz = `TAKE_EXTENSION`), aligns it, then re-locks the gate and stores it. Takes are now always
  `line-{id}/voice.mp3`. A silent take is `RecordingGateError::NoSound` (web `TakeOutcome::NoSound`).
- Gotcha: `silenceremove` and `loudnorm` in ONE filter graph hang ffmpeg 6.1 on takes of 3 s and more; `clean_take`
  trims into a temporary WAV first, and has a 120 s timeout (`CompositorError::TimedOut`).
- `providers::alignment::Aligner::align(&AlignmentRequest{audio, text, language, duration_ms}) -> Billed<Aligned{words,
  confident}>`; `Providers.aligner` (new `Providers { .. }` test literals need it). Real: `ElevenLabsAligner`
  (`POST /v1/forced-alignment`, multipart; $0.20 per audio hour per started second; unsure when the word count differs
  or `loss` > `MAX_LOSS` = 1.0; keeps the script's own words). Stand-in `StandInAligner` (proportional, confident;
  `.answer_with(fn)`, `.requests()`). reqwest's `multipart` feature is on.
- Fallback: alignment error, unsure answer, or Monthly Spending Limit reached → `alignment::proportional` and
  `lines.timing_estimated` (migration 0036) → `Take.timing_estimated` / web `TakeView.timing_estimated`, a
  "Timing perkiraan" warning Badge on S6-05 (`Dq7iZ`, in the take column `cTeio`) and S6-06 (`w3tn2`, in `BkyxI`).
  Dry Runs use the stand-in.
- Charges: `Capability::Alignment` (slug `alignment`, web label "Penyelarasan take", counted under "Suara" in the
  Storyboard budget bar), step `recording`, note `Line N · penyelarasan take`; paid even when the take is then refused.

## Spec #41 review fixes

- Paid calls outside a step use `Studio::paid(provider, dry_run)` (what `ctx.paid` calls). YouTube, and Claude
  (`Provider::Anthropic`) on the subscription backend, are never held by the Monthly Spending Limit (US 10). At claim
  time `Studio::unheld_jobs` lets advance jobs of steps with `Step::free_on_claude_subscription()` (Idea, Story,
  Publish Kit) through the held queue (`Queue::claim(.., may_spend, Some(&Unheld { kind, payloads }))`, payload `@>`
  match). A step that adds another paid call must drop out of that list, or a held job is reclaimed in a loop.
- Voice prices: `VoiceProvider::price_per_1000_characters()` (ElevenLabs' price; Azure and Operator $0). Reopen
  prices each Line by its own voice: `ReopenLine.voice_price_per_1000_characters` / `ReopenLine::cost(text)`, web
  `LineOptionView.voice_price_per_1000_micros`. `recording_gate::line_voice_providers` and `cast::line_voice` resolve
  who speaks a Line.
- Shared helpers: `voicing::{word_timings, words_json}` (stored word timings), `pipeline::record_asset(tx,
  production, key, kind, bytes, at)`, `recording_gate::recording_progress` (Recorded Lines and how many lack a take),
  web `recorder::take_file_name(mime)` (one table with the recorder's MIME types).
- Claude prompts both backends share live once in `claude.rs` (`CHECK_SYSTEM`, `PUBLISH_KIT_SYSTEM`, `IDEAS_SYSTEM`,
  `publish_kit_prompt`, `fit_beats`) and `claude/web_search.rs` (`research_system(how)`, `research_prompt(brief,
  report)`, `NOTE_CHARS`); each backend adds only what depends on how it reads the answer.
- Build a `Billed` with `Billed::new(value, provider, cost)` (or `billed.map`); only the subscription sets `estimate`.

## Provider Accounts (from spec #54 ticket #55)

- Migration `0037_provider_accounts.sql` replaced `provider_keys` with `provider_accounts` (several named accounts per
  provider, one `active`; labels unique per provider ignoring case). Key AAD = `<slug>:<id>`; rows migrated from
  `provider_keys` have `legacy_seal = true` (AAD = slug) until Studio reads them once and reseals.
- `check_result` is `'valid'` only; ticket #59 widens `provider_accounts_check_result_check` (e.g. out of credit).
- Studio (`api_keys.rs`): `provider_accounts(provider)`, `all_provider_accounts()`, `add_provider_account(provider, label,
  key, region)`, `activate_provider_account(id)`, `replace_provider_account_key(id, key, region)`,
  `rename_provider_account(id, label)`, `delete_provider_account(id)` → `ProviderAccountError`; `active_account(provider)`
  → `ActiveAccount{id, label}` (also `KeyStore::active_account`, for error messages). `save_api_key`/`store_key` write the
  active account's key, or create the active account `MAIN_ACCOUNT_LABEL` ("Utama") when there is none (setup wizard,
  Telegram, Claude token until #56). Everything that reads a key reads the active account's.
- Web: `web::api_keys::{list_provider_accounts, provider_accounts, add_/activate_/edit_/delete_provider_account}` →
  `AccountOutcome`; Settings renders `pages::provider_accounts::ProviderAccountList` (S7-01 `cYlQv`): `ApiKeyRow` with
  `summary` + `manage` ("Kelola akun") for ≤1 account, the group `Hae3K` otherwise. #56 can reuse `AccountGroup` for Claude.
- `StandInVoiceCatalog::keys_used()` records the key of each listing (a recording stand-in for "which account was used").

## Provider-qualified media models (from spec #54 ticket #57)

- Niche image/video models are stored as `fal:<endpoint>` (`providers::media_model::{ModelId, MediaProvider}`,
  re-exported by studio); a bare id parses as fal.ai. Migration 0038 qualified old rows and moved the defaults to
  FLUX.2 Dev / Seedance 1.0 Pro Fast. `edit_niche_style` qualifies a bare id before validating.
- The real set wraps adapters in `image::ImageRouter` / `video::VideoRouter` (`.with(MediaProvider::X, adapter)`);
  the adapter gets the provider's own id (`ModelId::name()`). Stand-ins used directly (Dry Runs) see the qualified id.
  #58 adds `MediaProvider::Google` + one `.with(..)` per router in `app/src/lib.rs` + a `list_price` arm.
- `IMAGE_MODELS`/`VIDEO_MODELS` carry `provider` and `note`; estimates come from the adapters' tables via
  `providers::{image,video}::list_price` (`ImageModel::estimate_per_video`: 7 plain + 3 Character stills at 1080×1920;
  `VideoModel::estimate_per_clip`: 5 s). `Studio::media_model_choices()` groups them by provider with the active
  account's label (`account: None` = no account, group disabled).
- fal bills megapixels of 1024×1024 px, rounded up (1080×1920 = 2 MP). Character stills on any fal model go to
  Seedream 4.5 Edit (first 10 references, `image_size` ≥ 2560×1440 px).
- Web: `niche_style::model_option_groups(groups, unit)` builds the grouped `<Select>` ("fal.ai · akun aktif: Kantor").

## Claude tokens as accounts (from spec #54 ticket #56)

- Claude subscription tokens are Provider Accounts of `Provider::ClaudeSubscription`; `save_claude_token` and
  `/api/claude/token` are gone. Add/activate/replace/rename/delete with the #55 account commands (web: the
  `api_keys` account server fns with `KeyProvider::ClaudeSubscription`). `check_key` routes that provider to
  `Studio::with_claude_token_checker`, so a token at its limit is saved with `usage_limit_until`.
- Migration `0039_claude_accounts.sql`: `provider_accounts.usage_limit_until` (per Claude account; `ProviderAccount`
  field), dropped `claude_settings.token_checked_at/limit_until`. `pause_for_claude_limit` records the limit on the
  account the call used (`ProviderError::account`; the active one when the adapter doesn't say), and runs the step
  again at once when another, usable account is active by then.
- `ClaudeSettings` gained `account` (active label) and `accounts: Vec<ClaudeAccount{.., status}>`; `status` is the
  active account's.
- Activating a Claude account, or replacing the active one's token, whose own limit isn't in the future resumes every
  running Production with `claude_limit_until` (`pipeline::resume_claude_waits`: `resume_after_claude_limit` +
  activity note + `Queue::run_now(kind, payload @>, now)`, which pulls deferred jobs forward and notifies workers).
- Web: `pages::provider_accounts::{AccountFields, DeleteConfirm, Open, form_errors}` are `pub(crate)` and reused by
  the Claude tab (`TokenAccounts` `buW4q`, alert `EifVc`); `KeyProvider::secret_noun()` / `account_secret_label()`
  word the forms ("token" vs "API key").

## Out of credit, "Kredit habis" (from spec #54 ticket #59)

- `ProviderError::out_of_credit(provider, message)` sets `out_of_credit: Some(provider)` (always fatal). Mapped in one
  place per provider: fal `fal.rs::classify` (403 "Exhausted balance"/"User is locked"), Anthropic `claude.rs::post_messages`
  (400 "credit balance is too low"), ElevenLabs `music::refusal` (`detail.status == "quota_exceeded"`). A new adapter
  (Google) returns it from its own error mapping.
- The pipeline's `step_failed` records it: `productions.out_of_credit_{provider,account,message,scene}` (migration 0040),
  reason `Kredit habis · fal.ai, akun “Pribadi”: <message>` in `error`, the step detail and the activity log; Telegram's
  `failed` message is titled "⛔ Kredit habis". `retry_production` clears the columns. `Production.out_of_credit`
  (`studio::OutOfCredit`, only while failed); `Provider::name()` is the provider's name in messages.
- A step that makes Scenes calls `ctx.at_scene(number)` before each Scene's paid call, so the stop says where it goes on
  from (storyboard stills and visuals clips do).
- Web: `FailureView.out_of_credit: Option<OutOfCreditView>`; `FailureCard` renders S7-04 `w5YWW` for it (title,
  `detail()`, `resume_note()`, "Buka API Keys" → `/pengaturan`) and the status Badge reads "Kredit habis" (warning).

## Google Gemini (from spec #54, #58)

- `Provider::Google` (slug `google`, in `Provider::ALL`), `MediaProvider::Google`, `ProviderEndpoints.google`, `ProviderConcurrency.google` (`PROVIDER_CONCURRENCY_GOOGLE`, default 2).
- `providers::google::Interactions` is the shared client of `POST /v1beta/interactions` (key header, `Api-Revision`, error mapping). `Interaction::output("image" | "video")` decodes the first inline block of the `model_output` steps. #60's video adapter reuses it and adds `uri` delivery.
- Every Google refusal is mapped in `providers::google::refusal`. Out of credit (402 `payment_required`, a 429 whose message says spend cap, billing, prepay or credit) is made only by `providers::google::out_of_credit`; any other 429, `RESOURCE_EXHAUSTED` included, is retryable (`ProviderError::out_of_credit(Provider::Google, ..)`).
- Google model ids are `google:<model>@<variant>`, e.g. `google:gemini-3.1-flash-image@0.5K`. The adapter refuses unknown models or variants before calling.
- Paid image and video calls take the concurrency slot of the Niche's model provider: `NicheStyle::image_provider()` / `video_provider()`. Don't hard-code `Provider::Fal`.
- `Studio::media_model_choices` drops a provider's group from a picker when it has no models of that kind.

## Omni Flash Motion Clips (from spec #54, #60)

- `providers::video::GoogleVideo` (`google:gemini-omni-1.2-flash@360p` / `@720p`): asks for the requested length rounded up and clamped to 3–15 s, prices $0.023 / $0.07 per second asked for, and `longest_clip` is 15 s. `GoogleVideo::with_polling(interval, deadline)` speeds up tests.
- `providers::google`: `Interactions::with_timeout`, `Interaction::delivered(kind)` (→ `Delivered::Inline | Uri`), and `Interactions::download_file(uri, ..)` (files.get until ACTIVE, then `:download?alt=media`). These always go to the configured base, never to the uri's host.
- Studio tests that need Google prices in the Video Budget estimate wrap `StandInVideo` (see `studio/tests/google_video.rs` `OmniStandIn`). `StandInVideo` always bills fal.ai and quotes its script cost per clip.

## Spec #54 review fixes

- Adapters that can hit a usage limit or run out of credit read the key with `KeyStore::account_key` (key + account
  id, read together) and tag their errors with `AccountKey::tag` → `ProviderError::account`. Studio records the
  limit / "Kredit habis" on that account (`studio::out_of_credit::CreditStop`, `claude_settings::record_limit`).
  A Google generation reads its key once (`Interactions::key`) for every request it makes.
- `studio::out_of_credit` alone touches `productions.out_of_credit_*` (`record`, `COLUMNS`, `read`). A regeneration at
  the Storyboard Gate that runs out of credit stores the reason as the Scene's/Character's error and sends one
  `out_of_credit` Telegram notification (migration 0041).
- `ProviderAccountId` lives in `providers::keys` (re-exported by studio). Image/video routers share
  `media_model::Routes`; `aspect_ratio` is in `providers::media`.
- Web: provider names come from `studio::Provider::name()` server-side (`KeyProvider::name` is the browser's copy, kept
  equal by a test); dates use `server::{short_month, day_month, wib_date}`; values from Studio constants reach the
  browser as data (`EstimateBasis`, `AccountOutcome::LabelTooLong { max }`). Claude token rows are
  `provider_accounts::AccountRow` with a `RowStatus` and detail line.

## Runware (from spec #64, #65)

- `Provider::Runware` (slug `runware`, after Google in `Provider::ALL`), `MediaProvider::Runware`, `ProviderEndpoints.runware` (`https://api.runware.ai/v1`; `all_at` points it at the mock server's root, so mocks match `POST /`), `ProviderConcurrency.runware` (`PROVIDER_CONCURRENCY_RUNWARE`, default 2).
- `providers::runware::Runware` is the shared client: `key()` reads the active account once per generation, `run(&key, task)` posts the task alone in a JSON array with a bearer key, adds a fresh `taskUUID` (unless the task names one, e.g. `getResponse`) and `includeCost: true`, and returns `TaskResult { data (= data[0]), task_uuid, cost }`. Image (#68) and video (#69) adapters build only the task object.
- Every Runware refusal is mapped in `providers::runware::refusal`: 402 → out of credit (by status; the raw code is undocumented), 429/5xx and the codes `timeoutProvider`, `providerRateLimitExceeded`, `serviceOverloaded`, `inferenceRateLimitExceeded` → retryable, `inferenceRateLimitRequestTooLarge` and other 4xx → fatal.
- `ProviderError::retry_after` carries a wait the provider named (`retryAfter` or `Retry-After`). `Studio::retry_at` waits the longer of it and the backoff.
- Model ids are `runware:<AIR>` with the AIR's own `:`/`@` kept (`runware:bytedance:seedream@5.5`). `image::list_price` / `video::list_price` return `None` for Runware until the adapters add price tables.
- Web: `KeyProvider::note()` adds a note under a provider's account group (`z6mJKQ`); a provider with a note always shows its group. Runware's group is `s4Na2J`, its active row `F8qRZk` (`provider_accounts::group_pencil_id`, `row_look`).

## LLM Custom accounts (from spec #64, #66)

- `Provider::CustomLlm` (slug `custom_llm`, name "LLM Custom") is **not** in `Provider::ALL` (no setup-wizard row, no concurrency slot); `from_slug` knows it and `Studio::all_provider_accounts` lists it before ElevenLabs.
- Migration 0043: `provider_accounts.base_url`/`model`, set only for `custom_llm` (CHECK constraints). A keyless account seals an empty key: `ProviderAccount.keyless`, `masked: None`; `KeyStore::api_key(CustomLlm)` returns `Some("")`, which `openai_compat::Endpoint::new` treats as no key.
- Studio: `add_custom_llm_account(CustomLlmFields)` / `edit_custom_llm_account(id, CustomLlmFields)` (in `studio::custom_llm`; `api_key: None`/empty keeps the key on edit; only a new base URL, model or key is re-tested). Activate/rename/delete use the common account commands; `add_provider_account(CustomLlm, ..)` is refused with `BaseUrl`.
- `providers::openai_compat`: `Endpoint` (normalised base URL ending `/v1`, model, optional key → Bearer), `Client::new(timeout)` with `models`, `chat(&Endpoint, &ChatRequest)` (`JsonSchema` → `response_format` json_schema, strict) → `ChatReply { content, usage, finish_reason }` + `ChatReply::json::<T>()`, and `check` → `EndpointCheck`. `CallError` → `ProviderError` (401/403 fatal, transport/5xx/429/bad body retryable). Message content is text only; #71 adds image parts.
- Key check: `KeyValidator::check_endpoint(&Endpoint)`; `StandInKeyValidator::answer_endpoint` / `endpoints_checked`. Indonesian messages live in `web::pages::provider_accounts::llm_errors`.
- Web: `KeyProvider::CustomLlm`, server fns `provider-accounts/custom-llm/{add,edit}`; the group (`ezo3B`) always shows, rows `t7sCLq` ("tanpa API key"), forms `IkyA0`.

## Runware stills (from spec #64, #68)

- `providers::image::RunwareImages` serves `runware:bytedance:seedream@5.5` and `runware:bytedance:seedream@5.0-flash`. Each still is one `imageInference` at the frame size, sent with `outputType: base64Data`. A Character still goes to the same model with `inputs.referenceImages` (first 10, data URIs). The ledger gets Runware's `cost`, or `image::list_price` when the answer has none.
- `Runware::poll(&key, task_uuid)` polls `getResponse`. It sends only `taskType` and `taskUUID`, without `includeCost`. `Runware::download(url, what)` fetches a result file without the key.
- `media::image_extension(mime, bytes)` is shared by the Google and Runware adapters.
- New Niches default to Seedream 5.5 (`IMAGE_MODELS[0]`, migration `0042`). Each picker lists its providers in the order their models first appear in `IMAGE_MODELS` / `VIDEO_MODELS`. To put Runware first in the video picker, put its models first in `VIDEO_MODELS`.
- The image estimate per video counts `REFERENCES_PER_CHARACTER_STILL` (2) references for each of the 3 Character stills. fal and Google price a still the same whatever its references.
- Web: `OptionGroup` gained `pencil_id` and `option_pencil_ids`. `Select` gained `pencil_id` (instead of `VAUvW`) and `menu_pencil_id`. `niche_style::image_option_groups` tags the image picker with the S8-03 nodes (`cw3zX`, `SJXr1`, groups `iXQmQ`/`fTezY`/`FOfgW`, options).

## Runware Motion Clips (from spec #64, #69)

- `providers::video::RunwareVideo` serves `runware:bytedance:2@2` (Seedance 1.0 Pro Fast, 704×1248, `duration` the Scene rounded up to whole seconds, 1.2–12 s) and `runware:klingai:6@0` (Kling 2.5 Turbo Standard, 5 or 10 s). One async `videoInference` per clip, polled with `getResponse` every 5 s for up to 10 min, then `videoURL` downloaded. `with_timeout` / `with_polling` speed up tests.
- The shared client tells failures apart: `Runware::run` / `poll` return `runware::Failure::{NoAnswer, Refused{code, status}, Failed{code}}`. `TaskResult::is_processing()` is shared by the image and video adapters.
- No double billing: a submit with no answer, or refused with `conflictTaskUUID`, is polled; a poll answering `taskNotFound` sends the same task with the same `taskUUID` once. The adapter remembers each clip's task in memory (by a fingerprint of the request) until it is downloaded or has failed, so a retry after the 10-minute deadline or a dropped poll polls the same task. A worker restart forgets it.
- New Niches default to Seedance on Runware (`VIDEO_MODELS[0]`, migration `0044`). Runware's video models come first in `VIDEO_MODELS`, so the video picker lists Runware first. The video select carries S8-03 `a14Ig` (`web::niche_style::VIDEO_SELECT_PENCIL_ID`); the design draws no open video menu.
- Manual: `docs/user-manual.md` §15 Runware, linked from §2.2 and `docs/setup.md`.

## Language model per task (from spec #64, #70, ADR-0008)

- `providers::language_models`: `LanguageModel` (`claude` / `custom_llm`), `LanguageTask` (`Writing`, `Quality`), and the router `LanguageModels::new(keys).writing(Routes { claude, custom_llm })`; the real set is `LanguageModels::on_claude(keys, claude_backends)` (in `app/src/lib.rs` as `Providers.writer`). Each call asks `KeyStore::language_model(task)`; `propose_ideas` and the trend sources always go to Claude. Quality Check is routed the same way since #71 (below).
- Writer prompts, schemas and parsers live once in `providers::writer::prompts` (`story`/`check`/`fit`/`publish_kit` → `Ask { name, system, prompt, schema }`; parsers return `Malformed`, which Claude maps with its own wording). Don't add prompt text to an adapter.
- `KeyStore::custom_llm()` → `openai_compat::CustomLlmAccount { id, label, endpoint }` (Studio: `active_custom_llm`). `OpenAiCompatModel` (Writer and Quality Check) bills `Billed::new(.., Provider::CustomLlm, Cost::ZERO).with_tokens(Tokens)`; errors carry the account and the label.
- `Billed.tokens` / `Charge.tokens: Option<Tokens>` → `spending.prompt_tokens/completion_tokens` (migration 0045, with `claude_settings.writer_model/quality_model`). Stand-ins: `Script::report_tokens`, `StandInWriter::tasks()`.
- Studio: `set_language_model(task, model)` → `LanguageModelError::NoCustomLlmAccount`; `ClaudeSettings::language_model(task)`, `ClaudeSettings.custom_llm`; deleting the last LLM Custom account while either task uses it → `ProviderAccountError::LanguageModelInUse` (both serialise on `lock_provider(CustomLlm)`). `paid(Provider::CustomLlm)` is free and never held; `Step::only_writes` steps are unheld while Penulisan is on LLM Custom.
- Web: `claude_settings::{ModelChoice, TaskChoice, CustomLlmView, set_language_model}` (`/api/claude/language-model`, Json); `ModelPerTaskCard` (`F7jAi`, rows `H3R0m`, `uM4yo`) above the Claude card; the tab reads "Claude & LLM". Studio tests build the router with stand-ins: see `studio/tests/language_models.rs`.

## Quality Check on LLM Custom (from spec #64, #71)

- `LanguageModels` routes `QualityChecker` too (`.quality(Routes { .. })`); `app` builds one `LanguageModels` and uses it as both `Providers.writer` and `Providers.quality`. Studio tests: see the `setup()` in `studio/tests/language_models.rs`. The pipeline asks `StepContext::paid_quality()`.
- The Quality Check prompt, verdict schema and parser live once in `providers::quality::prompts` (`SYSTEM`, `prompt(request, Images::{Above, Listed})`, `schema`, `NAME`, `parse` → `Malformed`); Claude API, Claude CLI and LLM Custom all use them.
- `openai_compat`: message content is `Content::{Text, Parts}`; `ChatMessage::user_parts(vec![Part::image(&media), Part::text(..)])` sends `image_url` data URLs. Both LLM Custom adapters call the shared `openai_compat::ask` (account lookup, $0 billing with tokens, error wording).
- `OpenAiCompatModel` (timeout `openai_compat::TIMEOUT`, 10 min). `Client::check_vision(&Endpoint) -> VisionCheck::{Valid, Failed{reason}}` judges the built-in `openai_compat/vision_test.jpg`; any verdict passes. Studio reaches it through `KeyValidator::check_vision` (`StandInKeyValidator::answer_vision` / `visions_checked`).
- `Studio::set_language_model(Quality, CustomLlm)` runs the image test first, outside the transaction → `LanguageModelError::CannotReadImages { label, model, reason }`; web turns it into `LanguageModelOutcome::CannotReadImages { message }` (`claude_settings::cannot_read_images`). UI: row `z9vwKu`, alert `nFE3W`, both rows through `TaskModelChoice`.

## Spec #64 review fixes

- Runware tasks run through `runware::Tasks` (`run(task)` → `Finished { key, result }`, `download(&finished, field)`, `done(&finished)`): one remembered-task flow for stills and clips, keyed by a fingerprint of the task JSON. A submit with no answer or `conflictTaskUUID` is polled; a 5xx on submit keeps the task for the retry, a 4xx forgets it; `taskNotFound` resends once under the same `taskUUID`; past the polling deadline the attempt is retryable and the task kept. `runware::model(&MODELS, air)` finds an adapter's model.
- `Media::image_mime_type()` / `Media::data_uri()` / `media::image_extension()` are the one image MIME mapping.
- The step resolves the language model once per call: `StepContext::paid_writer`/`paid_quality` read the choice, take the slot and hold of `LanguageModel::provider()`, and send the call to `Writer::on_model` / `QualityChecker::on_model` (the router's adapter for that model). A router call without it still reads the `KeyStore`.
- `QualityRequest::with_frames()` is the one "no image" refusal. `writer::prompts::WritingPrompt` (was `Ask`).
- Studio Provider Accounts: `add_account(provider, label, check)` / `replace_account(id, provider, label, check)` take a provider-specific check returning `CheckedKey` (with `base_url`/`model` for LLM Custom). New account kinds plug in there instead of reaching into `api_keys` internals.
- Image picker design nodes: `studio::ImageModel::design_node` → `ModelOptionView::pencil_id`; groups by `KeyProvider` (`web::niche_style::IMAGE_MENU_GROUPS`). Account forms share `provider_accounts::when_saved`.

## Renderer (from spec #75, #76, ADR-0009)

- `crates/renderer` (no dependency on other app crates). `Renderer::from_env()` reads `CHROME_BIN` (`new(path)` for tests/app config; `with_ffmpeg`). Operations take a `RenderRequest::new(scene_html, width, height)` (`fps` 30, `allowed: Vec<AllowedDir{url_prefix, dir}>` for the Scene Kit folder, `timeout` override):
  `render(&req, out.mp4)` and `preview(&req, out)` (480 px short side, even sizes) → `VideoRender{duration, frames, render_ratio, waited, elapsed, report}`; `samples(&req)` → `Samples{frames: [SampleFrame{at, jpeg}] at 25/50/75 %, ..}`. Width and height must be even (yuv420p). `RenderError::{TimedOut, SceneNotReady, NoChrome, Launch, Browser, Ffmpeg, BadSize, Io}`.
- `PageReport{page_errors, blocked_requests}` comes with every result: uncaught exceptions and `console.error` (each message once, at most 20), plus requests that were aborted or 404. A throwing `seek` does not fail the render: the frames are still made, the error is in the report. The Quality Check gets `page_errors`.
- Offline: the page lives at `http://scene.local/<file>` and every request is answered by CDP `Fetch` from memory/disk or aborted: the Scene's folder, `/vendor/*` (embedded in the binary by `renderer::vendor::get(path)`, `paths()`, `BUNDLE_VERSION`), and the `allowed` mounts. The app's vendor routes should serve `vendor::get` too. Scenes use `<script type="importmap">{"imports":{"three":"./vendor/three.module.min.js"}}</script>`, `<script src="./vendor/gsap.min.js">` and `<link rel="stylesheet" href="./vendor/fonts.css">` (Inter, Poppins, Montserrat, Playfair Display, JetBrains Mono; first frame waits for `document.fonts.ready`).
- CDP client: own minimal one (`cdp.rs`, over `tokio-tungstenite`) instead of `chromiumoxide`: the renderer needs ~8 commands and must answer `Fetch.requestPaused` while awaiting other commands. Chromium runs with `--no-sandbox` (containers lack user namespaces) and `--host-resolver-rules=MAP * ~NOTFOUND`, and is killed (and its profile deleted) when the render ends or on timeout. `renderer::timeout_for(duration)` = 20 x duration + 30 s. One render at a time in the process (static semaphore); `waited` is the time spent queueing.
- `renderer::lint::lint(html) -> Vec<LintFinding{rule, line, message}>` (`LintRule::{ExternalUrl, AnimationFrame, Clock, Randomness, MissingDuration, MissingSeek}`); comments are ignored. Feed `message`s to the Quality Check.
- Tests: `crates/renderer/tests/{lint,render,vendor}.rs`, fixture Scenes in `tests/fixtures/` (1-2 s, 160-320 px); `tests/common` has `renderer()`, `dimensions()`, `middle_pixel()`. Measured on the 4-core server: the prototype's Claude-written Scene (10 s, 1080x1920, WebGL) renders at ratio 6.1 and passes the lint.


## Scene Kit, Coded Look, templates (from spec #75, #77)

All in `crates/renderer` (still no dependency on other app crates); the app serves them in `crates/app/src/scene_assets.rs`.

- **Kit**: `crates/renderer/kit/kit.js` (ES module, imports only `three`; GSAP is the global from `vendor/`), embedded by `renderer::kit` (`SOURCE`, `get("kit.js")`, `API_REFERENCE`). The renderer serves it at `/kit/kit.js` like `/vendor/*`. Scenes use this import map: `{"imports": {"three": "./vendor/three.module.min.js", "kit": "./kit/kit.js", "style": "./style.js"}}` and `import * as kit from 'kit'; import { look } from 'style';`. A Scene must still write `window.DURATION = n;` and `window.seek = (t) => s.seek(t);` itself (the lint looks for them). `vendor::BUNDLE_VERSION` also covers the kit: bump it when `kit.js` or the vendor files change.
- **Kit API**: `kit.stage(look, {duration})` -> `Stage` (`move`, `add`, `text`, `particles`, `shapes`, `rings`, `character`, `seek`); `kit.titleCard(look, {duration, words, camera})`; helpers `rng`, `materials`, `lights`, `background`, `cameraRig`, `character`, `ease`, `clamp`, `entrance`/`exit`/`envelope`, `SAFE_BOTTOM` (0.72), `CAMERA_MOVES`. `Stage.text` clamps the block above 72% of the frame and caps a block at 6 words; the Stage logs `console.error` past 60k triangles (it reaches the Quality Check as a page error). `kit/kit-api.md` is the reference for Claude's system prompt (2k-8k characters); `renderer/tests/kit_api.rs` fails when an export or a public `Stage` member is missing from it or described there but absent from the kit. Add a kit function => add it to `kit-api.md` as `kit.name` (module level) or `s.name` (Stage member); Stage-internal members start with `_`.
- **Coded Look**: `renderer::look::CodedLook{palette{background,primary,accent,text as #rrggbb}, font, background, energy}` (serde, kebab-case names: `font` inter|poppins|montserrat|playfair-display|jetbrains-mono, `background` gradient|grid|particles|fog|solid, `energy` tenang|sedang|dinamis). `validate()` refuses a bad colour (the style module embeds colours as text, so always validate first). `look::presets()` (first = default):
  Malam Tosca (#0a1020 / #2dd4bf / #fb923c / #ffffff, Inter, gradient, sedang) | Neon Kota (#0b0614 / #22d3ee / #f472b6 / #f5f3ff, Montserrat, grid, dinamis) | Fajar Hangat (#1c1210 / #fb923c / #fde68a / #fff7ed, Poppins, particles, sedang) | Kabut Hutan (#0c1a14 / #4ade80 / #a3e635 / #f0fdf4, Playfair Display, fog, tenang) | Kertas Tinta (#f5f1e8 / #1e3a8a / #dc2626 / #111827, Playfair Display, solid, tenang) | Terminal (#06130c / #34d399 / #fbbf24 / #d1fae5, JetBrains Mono, grid, sedang).
- **Style module**: `look::style_module(&look)` -> JS text exporting `look` (plus `fontFamily`); same Look, same bytes. The Visuals step writes it next to each Production's Scenes as `style.js`.
- **Templates**: `templates::{Template::{TitleCard, Keywords, Figure}, SceneFill{blocks, camera, parts, duration, character}, scene_html(template, &fill, &look)}`; `Template::pick(&fill)` chooses by the Brief's fields. `CameraMove`, `KitPart`, `FigureKind` are the Brief vocabulary (kebab-case). `scene_html_with_style(.., style_url)` points the `style` import elsewhere. A Title Card is `scene_html(Template::TitleCard, ..)` with the Scene's key words as `blocks`. Dry Run uses `Template::pick`. The words are embedded as JSON with `<`, `>`, `&` escaped.
- **Public routes** (no session, `access::is_public`): `GET /vendor/{*path}` (`renderer::vendor::get`, fonts included at `/vendor/fonts/*.woff2`), `GET /kit/kit.js`, `GET /look-sample?background=%23rrggbb&primary=..&accent=..&text=..&font=..&style=..&energy=..` (all optional, default = first preset; 400 for a bad value) with its module at `/look-sample/style.js?<same query>`. All send `Access-Control-Allow-Origin: *` (the sandboxed frame has an opaque origin, so module scripts and fonts are cross-origin). `?v=<BUNDLE_VERSION>` => `Cache-Control: public, max-age=31536000, immutable`; otherwise `public, no-cache` + `ETag` (304 on `If-None-Match`). The sample (and later the signed Scene routes) carries `scene_assets::SCENE_CSP`. Verified once in the real `chrome-headless-shell` that the sample renders under that CSP (`--screenshot --virtual-time-budget`).
- Tests: `renderer/tests/{look,kit,kit_api}.rs`, `app/tests/scene_assets.rs`. `kit.rs` renders every template in every preset (15 renders, about 15 s); the Caption-area check samples a frame and takes the brightest luma of the bottom 28% (`common::max_luma`).

## Coded Dry Run: visual source, Scene Briefs, Render step (from spec #75, #78)

- **Visual source**: `NicheStyle.visual_source` (`VisualSource::{Generated, Coded}`, default generated) and `NicheStyle.coded_look` (`renderer::look::CodedLook`, default = first preset), saved with `edit_niche_style` (columns `niches.visual_source`, `niches.coded_look` JSONB, NULL = first preset). A coded Niche is validated by its Look only (`NicheStyleProblem::CodedLook`): the image model may be empty or unknown and the video model is ignored. `studio::coded_look` re-exports `renderer::look`. The web's `save_niche_style` saves both from the Niche editor's form (#79).
- **Snapshot**: `insert_production` copies the Niche's source and Look to `productions.visual_source` / `coded_look`; `production_record` puts them back on `niche.style`, so a step always reads `ctx.production.niche.style.visual_source` / `.coded_look` and a switch of the Niche never changes a running Production. Branch on `visual_source.is_coded()`.
- **Steps**: `Step::Render` sits after `Visuals` (10 steps; migration 0046 backfills it: done when Visuals is done). `storyboard::run`, `visuals::run` and `render::run` hand a coded Production to `pipeline/coded.rs` (`storyboard`, `visuals`, `render`), each future `Box::pin`ed (an unboxed Chromium-render future overflowed the 2 MB test stack in `app/tests/reopen.rs`). A generated Production passes Render at once. The Render job is never a "spending" job.
- **Scene Brief**: `studio::SceneBrief{idea, blocks, camera, parts, character}` (`CameraMove`/`KitPart` from the renderer), JSON in `scenes.brief`; `brief.fill(seconds)` gives the template's `SceneFill`; `normalized()` holds words to 6 per block, 6 blocks. `scene_brief::dry_run_briefs` is the stand-in built from the Story (the Dry Run path since #80, which writes a real Production's Briefs with Claude). A stored Brief is never overwritten (`WHERE brief IS NULL`). `Storyboard.scenes[].brief` carries it to the gate; for a coded Niche `motion_clips_available` is false and a Scene has no still.
- **Files** (Working Files under the Production's folder, all recorded in `production_assets`): `coded/style.js`, `coded/scene-<scene id>.html`, `coded/scene-<id>.preview.mp4` (480 px short side), `coded/scene-<id>.mp4` (the Format's `frame_size`, 30 fps); the keys are on the Scene row (`coded_asset`, `coded_preview_asset`, `coded_clip_asset`). Each is made once, so a step run again skips what is recorded; the Scene's folder is `coded/`, so a Scene imports `./style.js`. The Working Files cleanup deletes them like any other (it keeps only `final` assets).
- **Renderer in Studio**: `Studio::with_renderer(Renderer)`; without it `Renderer::from_env()` (`CHROME_BIN`) is read when a coded step runs, and a missing one fails the step (`StepError::Render`, not retryable; #82 adds retry and the Title Card downgrade).
- **Assembly**: a Scene with `coded_clip_asset` is a `Visual::MotionClip` of that one file (no still needed); the compositor test `coded_scene_clips_play_under_captions_and_join_with_hard_cuts` covers a video-only 30 fps clip under Captions and a hard cut.
- **Tests**: `studio/tests/coded_scenes.rs` (two full coded runs, about 2 min each: a Dry Run and a real Production with image and video providers that always fail; plus the switch, validation and migration tests). Migration tests that need a Production on an older schema must not call `start_production` (it writes newer columns): use `common::insert_old_production` / `start_old_production` (plain SQL). Captions sit about 63-73% down a portrait frame; the Scene Kit keeps its words above 72% and mostly in the top half.
- **Not done yet (later tickets)**: no resolution fallback or render retry (#82), no reopen of a coded Production.

## Coded Scenes gate and signed Scene routes (from spec #75, #81)

- **Gate**: `Gate::CodedScenes` (label "Coded Scenes Gate", slug/step `visuals`, route `/produksi/:id/coded`). `pipeline::coded::visuals` ends with `gates::review(ctx, Gate::CodedScenes, ..)`; a generated Production never calls it. Autopilot logs "Coded Scenes Gate lolos otomatis (Autopilot)" and passes (the Quality Check condition arrives with #84). `niches.coded_scenes_gate_autopilot` / `ReviewGateSettings.coded_scenes` (the web form has `coded_scenes_autopilot`). A reopened Production skips it like the other gates.
- **Studio API** (`coded_gate.rs`): `coded_scenes_gate(id) -> Option<CodedScenesGate{at_gate, aspect_ratio, voiced, scenes: [CodedGateScene{id, number, duration, title, ready, title_card, words, audio}]}>` (`None` for generated Productions), `approve_coded_scenes(id)` (`CodedScenesGateError::{ProductionNotFound, NotAtGate}`; passes the gate to Render). `scenes.title_card` (migration 0048, default false) is the flag the Title Card tickets (#82, #84, #87) set.
- **Signed Scene paths**: `/coded/<production>/<scene>/<token>/<file>`, token `<expiry unix>.<hex HMAC-SHA256>` over `scene-preview/<production>/<scene>/<expiry>`, keyed by `MasterKey::derive("coded-scene-preview")` (random until `with_master_key`), valid 1 hour (`SCENE_PREVIEW_LIFETIME`). `Studio::scene_preview_path(production, scene)` makes the page URL (`.../scene.html`); `scene_preview_token(.., expires)` is public for tests; `scene_preview_file(.., token, file)` answers a file or `ScenePreviewRefusal::{Forbidden (bad/expired token -> 403), NotFound}`. Files today: `scene.html`, `style.js`. **Niche assets (#83) go under the same base as `assets/<name>`**: add them to `scene_preview_file` (only the assets the Scene names) so the Scene's `./assets/<name>` resolves.
- **Serving** (`app/src/scene_assets.rs`, public via `is_public("/coded/..")`): `scene.html` gets its `./vendor/..` and `./kit/..` URLs rewritten to the versioned public files (`versioned_public_urls`, shared with the Look sample) and a bridge script appended (`PREVIEW_BRIDGE`: on `message {type:'seek', t}` it calls the Scene's `seek(t)`; it shows t=0 after `load`). Every response carries `SCENE_CSP`, `Cache-Control: private, no-store`, `Referrer-Policy: no-referrer`; `style.js` adds `Access-Control-Allow-Origin: *` (the frame's origin is opaque).
- **Gate page** (`web/src/coded_scenes.rs`, `pages/coded_scenes_gate.rs`): the Scene runs in `<iframe sandbox="allow-scripts">` (no `allow-same-origin`); the parent drives play/pause/scrub by `postMessage({type:'seek', t})` (an animation-frame loop, the Scene's voices in a parent `<audio>` keep the time while they play), *Putar semua* chains the Scenes, one button approves the set. The Revision Panel (`nvr1N`) and the per-Scene Claude call counts/Quality Check verdicts of S9-03 come with #84/#87.
- **Tests**: `studio/tests/coded_gate.rs` (gate, approve, Autopilot, generated Niche, Telegram; two coded Dry Runs to the gate/through, ~1 min each), `app/tests/coded_scene_preview.rs` (HTTP checks on a real coded Dry Run, then a `chrome-headless-shell --screenshot` of a parent page hosting the signed Scene in a sandboxed iframe and posting `seek`; the screenshot call must not block the test runtime, the app serves on it: `spawn_blocking`). `studio/tests/common`: `work_through_gates_until(studio, id, Some(Step::Visuals))` stops at a gate; `work_through_gates` approves this one.
- **Disk**: each `app` test binary is about 1.5 GB (plus the 1.3 GB lib and 1.5 GB bin): run `app` tests one `--test` at a time and delete `target/debug/build/app/*/out/<name>-*` after each.

## Scene Briefs by Claude, Storyboard gate of a coded Niche (from spec #75, #80)

- **Writer call**: `Writer::write_scene_briefs(&SceneBriefsBrief) -> Billed<Vec<SceneBriefDraft>>` on every writer (`ClaudeWriter`, `ClaudeCli`, `ClaudeBackends`, `OpenAiCompatModel`, the `LanguageModels` router (Penulisan, ADR-0008), `StandInWriter`, `Unavailable`). One call per Production, all Scenes at once. Prompt, schema (`scene_briefs`) and parser are shared in `providers/src/writer/prompts.rs`; Sonnet at effort medium (`ClaudeModels.scene_briefs`), CLI with `--tools ""`. The request lists the kit's `cameras` and `parts` (names) and `max_blocks`/`max_words`, so the schema enums them. `parse_scene_briefs` rejects (retryable `Malformed`) a wrong number of Briefs, an empty idea or block list, a block over `max_words`, more than `max_blocks` blocks, or a camera/part the request did not list. `studio::scene_brief::{briefs_request, from_drafts, checked_words}` build the request from the Story, Look and kit (`CameraMove::ALL`, `KitPart::ALL`) and map the answer back; the niche asset list is `Vec::new()` until #83.
- **Stand-in**: `StandInWriter::write_scene_briefs` is deterministic (idea = the visual description, `" · versi N"` appended from the second request on, so a test can tell a rewrite apart); `scene_briefs_briefs()` returns the requests. A Dry Run does not call the writer: `scene_brief::dry_run_briefs` (no ledger entry).
- **Storyboard step** (coded): `coded::storyboard` writes the Briefs once (`WHERE brief IS NULL`, charged as `Capability::Writing`, note `Scene Brief`) via `ctx.paid_writer()`.
- **Gate actions** (`storyboard_gate.rs`, coded Productions waiting at the gate only; `StoryboardGateError::{NotCoded, BriefInvalid(BriefProblem), Regenerating}`): `edit_scene_brief(production, scene, idea, blocks)` keeps camera, parts and Character, tidies and validates the words, needs no Claude call; `rewrite_scene_briefs(production)` sets `productions.briefs_rewriting` and queues job `storyboard.rewrite_briefs` (`Regeneration::Briefs`, retried like a still), which replaces every Brief (edits included) and charges note `Scene Brief · tulis ulang`; a failure keeps the old Briefs and sets `productions.briefs_error` (cleared by the next rewrite). While rewriting, edit, rewrite and `approve_storyboard` answer `Regenerating`. Migration 0047 adds both columns.
- **Storyboard view**: `Storyboard.{coded, look_name (preset name or "Kustom"), camera_energy, briefs_rewriting, briefs_error}`, `StoryboardScene.{title, lines}`; `Production.visual_source`. Web: `StoryboardView.{coded, look_name, briefs, briefs_rewriting, briefs_error}`, server fns `storyboard/brief` (Json) and `storyboard/rewrite-briefs`, `GateAnswer::{NotCoded, BriefInvalid}`; the page renders `CodedGate` (S9-02 `Ymg6C`) when `coded`. `pipeline_strip` labels a coded Production's steps "Coded Scenes" (Visuals) and "Render".
- **Tests**: `providers/tests/scene_briefs.rs` (API + LLM Custom), `claude_cli.rs` (fake `claude`), `studio/tests/scene_briefs.rs` (two full coded runs, about 2 min each, behind the usual Chromium semaphore), `studio/tests/language_models.rs` (LLM Custom), `app/tests/storyboard_gate.rs` (page and server functions).

## Render step: resolution, retry, one at a time (from spec #75, #82)

- **Renderer events**: `RenderRequest::with_progress(|event| ..)` reports `RenderEvent::{Waiting, Started{frames}, Frame{done, frames}}` for video renders (`render`, `preview`). `Waiting` is sent once, before `Started`, when another render holds the slot (`try_acquire` failed). The listener runs on the render task: keep it cheap.
- **Resolution** (`pipeline/render.rs`): `short_side_for(previous_ratio)` = 720 when the ratio is above `SLOW_RENDER_RATIO` (10), else 1080. The previous ratio is the latest `productions.render_ratio` of another coded Production (a Dry Run counts). The choice is stored once (`render_short_side`, and the ratio it came from in `render_basis_ratio`), so a step run again keeps the clips' size. `AspectRatio::frame_size_at(short_side)` gives the frame size (even long side); the Final Video stays at the Format's `frame_size` and the compositor scales the clips. `productions.render_ratio` = sum(scene ratio x duration) / sum(duration) over the rendered Scenes (`scenes.render_ratio` per Scene; the ratio is render time over duration, queueing excluded). Migration 0050.
- **Failure**: a render that fails or times out is logged ("render gagal (..), dicoba lagi") and tried once more; the second failure logs "di-Downgrade ke Title Card", replaces the Scene's HTML under the same key by `Template::TitleCard` of its Brief's words (parts and Character dropped), sets `scenes.title_card` and renders that. A missing `CHROME_BIN` is not the Scene's fault and fails the step. `render::downgrade` is the one place the Render step makes a Title Card; #84's Visuals downgrade may reuse it.
- **Status for the page**: `Studio::render_status(id) -> Option<RenderStatus{short_side, size, ratio, previous_ratio, waiting, estimate, scenes: [{number, state: Queued | Rendering{frame, frames} | Done{ratio} | TitleCard}]}>` (`None` for generated Productions). The frame count and `waiting` are in memory (`render_live`, `Studio.render_live`), lost on restart; the rest is stored. The web's `ProductionView.render: Option<RenderView>` (set once the resolution is chosen) draws S9-04 `KuEzO`: in the live card (`tJd5f`) the progress line, per-Scene tiles (`XXDm6`) and, while rendering, a 2 s refresh (a frame is not a Production change event); the stats (`jGafs`) and the queue note (`R4J07k`) stay after the render is done. The pipeline row of a running Render step reads `Scene 3 dari 5 · 1080p`.
- **Tests**: `studio/tests/render_step.rs` (two full coded runs, about 3 min each; the first spoils a Scene's HTML to fail its render and watches `render_status` while it runs), `renderer/tests/render.rs::progress_..`, `app/tests/productions.rs::the_detail_page_of_a_coded_production_shows_its_render_ratio_and_resolution`.

## Claude writes Coded Scenes, Quality Check, Title Card (from spec #75, #84)

- **Writer calls**: `Writer::write_scene_code(&SceneCodeBrief) -> Billed<SceneCode{html, notes}>` and `fix_scene_code(&SceneCodeFix{brief, html, feedback: SceneFeedback::{Defects(Vec<String>), Instruction(String)}})` (the Operator's revision, for #87). One stateless call each: Sonnet (`ClaudeModels.scene_code`), effort medium, `--tools ""`, schema `{html, notes}`, no `--resume`. Prompts and parser are in `providers/src/writer/prompts.rs` (`scene_code`, `scene_fix`, `parse_scene_code`): the system prompt carries the ADR-0009 contract and the kit's `API_REFERENCE`; the request carries the Brief, length, frame size, Look, style module and assets. Claude only: `LanguageModels` always routes them to Claude (`writer.claude`), `OpenAiCompatModel` refuses (fatal); a missing `structured_output` or an answer without HTML is retryable. Studio builds the request with `scene_brief::code_request`.
- **Stand-in**: `StandInWriter::write_scene_code_next([html])` / `fix_scene_code_next([html])` script the next answers (default write = `stand_in::placeholder_scene_html`, a WebGL-free Scene that follows the contract; default fix returns the HTML it was given); `scene_code_briefs()`, `scene_code_fixes()` keep the requests.
- **Quality Check**: `QualitySubject` is no longer `Copy`; `QualitySubject::CodedScene{page_errors, lint}` carries the page errors and lint findings. `quality::prompts::system(&subject)` picks the system prompt (`CODED_SYSTEM`: empty frame, cut-off or overlapping text, words in the bottom 28%, render errors, mismatch with the Brief); the request's `visual_description` is the Brief (`scene_brief::quality_description`).
- **Loop** (`pipeline/coded_scene.rs`, called per Scene, in order, by `coded::visuals`): write (Dry Run: the kit template, no Claude call) -> `check` -> pass: `ready`; fail: reason saved, and after `MAX_FIXES` (2) fixes `downgrade` to a Title Card (`Template::TitleCard` of the Brief's words, flagged in `coded_note` and by `scenes.title_card`, the flag the Coded Scenes gate lists), else fix and check again. `check`: lint findings, then 3 samples at preview size (`RenderRequest::preview_size`, now `pub`); a Scene that does not render (`SceneNotReady`/`TimedOut`/`Browser`) fails with the error and the vision model is not asked; the page errors and blocked requests fail the check too; the Quality Check is asked only when the Niche's Quality Check is on. A lint finding fails the check even when the frames pass. A Dry Run runs the same loop with the stand-ins.
- **State**: migration 0049 adds `scenes.coded_state` (`writing|checking|fixing|ready|title_card`), `coded_fixes`, `coded_calls` (writing + each Quality Check + each fix), `coded_reasons[]` (one entry per failed check), `coded_note` (the Title Card's reason). The HTML asset on disk is always the latest code, so a step run again resumes (a `ready` or `title_card` Scene is skipped). `Studio::coded_scenes(id) -> Vec<CodedSceneReport{scene, number, title, state, fixes, calls, reasons, note}>` (`CodedSceneState::{Waiting, Writing, Checking, Fixing, Ready, TitleCard}`; empty for a generated Production or before Visuals starts). `quality_check(id)` is `None` for a coded Production.
- **Spending**: the write and fix calls are charged as `Capability::Writing` (notes `Coded Scene · tulis` / `· perbaiki`), the checks as `Capability::Quality` (`Coded Scene · Quality Check`), through `ctx.paid(Provider::Anthropic)` / `ctx.paid_quality()`. The new Capability, the Scenes x 6 limit and the unheld-on-subscription rule are #86's.
- **Web**: `ProductionView.coded_scenes: Vec<CodedSceneView>`; the detail page renders `CodedScenesCard` (rows `data-coded-scene=N`, badge `Menulis`/`Memeriksa`/`Memperbaiki 1/2`/`Siap`/`Title Card`, the reasons, `N panggilan Claude`) in place of the Quality Check card. There is no pen node for the Visuals step of a coded Production: it reuses the row style of S4-03 and the labels of S9-04's Scene Thumbs (`XXDm6`).
- **Tests**: `providers/tests/{scene_code,claude_cli,quality_check}.rs` (Seam 2), `studio/tests/coded_claude.rs` (Seam 1, 8 tests, about 5 min with Chromium; `work_through_visuals` stops when the Production waits at the Coded Scenes gate, where Visuals now ends), `app/tests/coded_scene_states.rs` (the page).

## Claude call limit, usage-limit pause, spending, one at a time (from spec #75, #86)

- **Limit**: a Production makes at most `coded_scene::CALLS_PER_SCENE` (6) x its Scenes automatic Claude calls for its Coded Scenes (`pipeline/coded_scene.rs`, `CallBudget`; a Dry Run has none). The call is counted in `scenes.coded_calls` *before* it is made (`count_call`), so a call that failed counts; one the usage limit turned away is taken off again (`settle_call`). Before the first write, each Quality Check and each fix, a reached limit turns the Scene (and every Scene after it, with no call) into a Title Card whose `coded_note` starts "batas panggilan Claude: N dari M panggilan terpakai" (a fix refused after a failed check adds ". Pemeriksaan terakhir: <reason>"). The Production's count is the sum over its Scenes. The Operator's revisions (#87) must not call `count_call`.
- **Usage-limit pause**: nothing new, the Visuals step is paused by the existing `pause_for_claude_limit` (ADR-0007); the Scene resumes where it was.
- **Capability**: `Capability::CodedScene` (slug `coded_scene`, label "Coded Scene") is charged for a Scene's write, fix and Quality Check (`Capability::ALL` has 10). Scene Briefs (Storyboard) stay `Writing`. On the subscription a charge is `Provider::ClaudeSubscription` at $0 with the CLI's estimate; on the API key it is `Provider::Anthropic` at cost and the Monthly Spending Limit holds the step through `Studio::paid`.
- **Unheld**: `Step::free_on_claude_subscription(coded)`: Visuals and Render are free only for coded Productions, so `Studio::unheld_jobs` names a coded Production's Visuals job by `{"production", "step"}` (the others stay held by the limit). The Video Budget never applies to a coded Production (its Visuals step never estimates or Downgrades).
- **One at a time**: `pipeline/coded_slot.rs`. `advance` takes an advisory lock and refuses a coded Production's Visuals/Render step while another coded Production's Visuals/Render step is `running`: the job is deferred 15 s (`Queue::defer`, no attempt used), the step shows "Menunggu Production Coded Scenes lain selesai (satu per satu)" (logged once). A Production waiting at a gate, paused for the Claude limit or held by the Monthly Spending Limit is not "in" the stage.
- **Tests**: `studio/tests/coded_limits.rs` (5 tests, about 6 min with Chromium); `work_through_visuals` there stops on a Claude pause or a spending hold, and advances the clock an hour when nothing is due (retry backoff).

## Gate revisions, regenerate, Title Card, reopen of a coded Production (from spec #75, #87)

- **Studio API** (`coded_revision.rs`): `revise_coded_scene(production, scene, instruction)`, `regenerate_coded_scene`, `make_coded_title_card` (all `Result<(), CodedSceneChangeError::{ProductionNotFound, NotAtGate, SceneNotFound, Revising, EmptyInstruction, Studio}>`; the Production must wait at the Coded Scenes gate, and one change at a time per Production). Each inserts a row in `coded_scene_revisions` (migration 0052; no `outcome` = pending, the rest is the Scene's history: `kind`, `instruction`, `outcome ready|title_card|failed`, `verdict`, `calls`) and queues job `visuals.revise_scene` (`pipeline::REVISE_SCENE`, payload `{production, scene, step: "visuals"}` so a coded Production's job is unheld on the subscription like its Visuals step; `queue::Unheld` now takes `kinds`). `approve_coded_scenes` answers `CodedScenesGateError::Revising` while one is pending.
- **One code path**: `pipeline::coded_scene::apply_revision` (revise: Claude's `fix_scene_code` with `SceneFeedback::Instruction`; regenerate: `write_scene_code` from the Brief; Title Card: `downgrade`) then the usual loop (lint, 3 samples, Quality Check, at most 2 fixes, Title Card) with `Calls::Operator`: the calls go to `scenes.coded_manual_calls`, never `coded_calls`, and `CallBudget` has no limit. The caller then renders the 480p preview (`coded::render_preview`) and calls `coded_scene::finish` (history outcome and verdict, "Lolos QC [setelah N perbaikan]"). Ledger notes: `Coded Scene · revisi`, `· tulis ulang`, `· perbaiki`, `· Quality Check` (all `Capability::CodedScene`). A failure worth retrying retries the job; a final one runs `give_up`: the Scene's HTML and Title Card flag from before (saved on the row as `before_html`) come back and the history says `failed`. A Claude usage limit defers the job to the reset. `CodedSceneReport.calls` and `CodedGateScene.calls` are automatic + the Operator's; `revision_calls` is the Operator's part; `CodedScenesGate.{automatic_calls, call_limit (None in a Dry Run), revising}`.
- **Reopen**: for a coded Production `SceneChange.feedback` is the instruction (empty = regenerate). `reopen_production` inserts the pending row, clears the Scene's preview and clip, and restarts at `Step::Visuals`; `coded::visuals` applies a pending revision (before `make`), renders the preview, the reopened Production skips the gate, `render` renders only Scenes with no clip, and Assembly makes a new Final Video. `ReopenError::CodedLines`: a coded Production's Lines cannot be edited (Scenes are written for their length).
- **Title Card**: `coded_scene::title_card_html(look, brief, number, seconds)` is the one Title Card builder (Visuals downgrade, Render downgrade, Operator).
- **Web**: `CodedScenesView.{calls_summary, call_limit, revising}`, `CodedSceneView.{calls, note, revising, revised, history: [RevisionView]}`; server fns `coded-scenes/{revise,regenerate,title-card}` (`CodedAnswer::{Revising, SceneNotFound, EmptyInstruction}`). The page draws the Revision Panel (`nvr1N`) under the Scenes list and polls every 2 s while `revising`; the selected Scene survives the refresh. Leptos type depth: the `app` crate overflowed on the gate page, so the panel and its action row are `.into_any()`.
- **Tests**: `studio/tests/coded_revision.rs` (4 tests, about 6 min: revise, fix loop and Title Card, regenerate and make a Title Card, reopen), `app/tests/coded_scene_revision.rs`. Manual: `docs/user-manual.md` section 17.

## Niche editor: Sumber visual and Coded Look (from spec #75, #79)

- `NicheStyleForm` carries `visual_source` (`generated`/`coded`) and `coded_look: CodedLookForm` (`#rrggbb` colours, font/background/energy as slugs); `convert::from_form` turns them into a `CodedLook`, Studio validates the colours. Switching the source keeps the Look, and everything else, as saved.
- `Studio::coded_estimate(niche) -> CodedEstimate{voices, music}` is what one coded video costs (`$0` for Azure F0 or the Operator's voice plus library music). The editor re-derives the estimate in the browser from `CodedEditorData` (`paid_voice_micros`, `music_micros`) as the Narrator voice changes.
- The Coded Look card's sample is an `<iframe sandbox="allow-scripts">` on `/look-sample?background=%23..&primary=..&accent=..&text=..&font=..&style=..&energy=..` (`CodedLookForm::sample_url`); it keeps the last valid Look while a hex is half typed. The model pickers (`HDEvw`) are hidden when the source is coded; the video model is ignored by Studio.
- Tests: `studio/tests/niche_coded_editor.rs` (switch, new Productions only, `$0` estimate) and the coded cases of `app/tests/niche_style.rs` (SSR smoke: pickers hidden, Coded Note, sandboxed sample, save without an image model).

## Telegram Coded Scene previews (spec #75, #85)

- `TelegramApi::send_video(chat, &Video{path, caption, width, height, duration_secs})` (multipart upload from disk, `HttpTelegram`; `StandInTelegram::sent_videos()` records it, message and video ids share one counter so ordering can be compared) and `video_limit()` (default `providers::telegram::MAX_VIDEO_BYTES` = 50 MB, `StandInTelegram::set_video_limit` in tests). Limits are in `docs/research/telegram-bot-limits.md`.
- The Coded Scenes gate notification (`telegram.rs::send_coded_previews`, called by `deliver_notifications` for a `gate` row of the Coded Scenes Gate, first attempt only) sends one 480p video per Scene (caption `S1 · 0:09 · 480p` or `· Title Card`), then the message "🎬 Coded Scenes menunggu" with `TelegramAction::ApproveCodedScenes` ("ca:<id>", "✓ Setujui semua" → `approve_coded_scenes`) and the link "Revisi di web ↗". A preview over the limit, missing or failing to upload goes as a message with a "Putar S{n} di web ↗" link instead. Previews are silent (the renderer makes video only).
- Autopilot passing that gate with a Title Card writes a `coded_autopilot` notification (migration 0051, `gate` toggle): "⚡ Autopilot menyetujui Coded Scenes" with "Lihat S… di web ↗"; without a Title Card it stays in the daily summary only.
- Tests: `studio/tests/coded_gate.rs` (`with_telegram()`; two real coded Dry Runs, one Chromium render each), `telegram/tests/bot.rs` (press "Setujui semua" on a gate set up in the database, no Chromium), `providers/tests/telegram.rs` (wiremock multipart).

## Niche asset library (spec #75, #83)

- **Studio** (`niche_assets.rs`): `upload_niche_asset(niche, NicheAssetUpload{file_name, description, bytes}) -> NicheAsset{id, niche, name, kind, description, size_bytes, format, in_use}`, `niche_assets(niche)`, `delete_niche_asset(id, confirmed) -> AssetDeletion::{Deleted, InUse{productions}}` (unconfirmed and in use: nothing is deleted), `niche_asset_file(id)`. `NicheAssetError::{NicheNotFound, NotFound, Unsupported, TooLarge, DescriptionMissing, DescriptionTooLong}` has `message()` in Bahasa Indonesia. The type is found from the bytes (PNG, JPEG, `glTF` GLB, SVG), not the file name; at most `MAX_NICHE_ASSET_BYTES` (20 MB); the description is required (at most 200 characters). The name is the sanitised stem with the real extension (`Logo Kanal (1).PNG` is `Logo-Kanal-1.png`), made unique per Niche with `-2`; kind is `model` for GLB, `logo` when the stem contains "logo", else `image`. Files are `niches/<niche>/niche-asset-<id>.<ext>` under `DATA_DIR`. Tables: `niche_assets`, `scene_niche_assets(scene_id, asset_id)` (migration 0053).
- **Scenes name assets as `./assets/<name>`.** `pipeline::coded_scene::store_html` (the one place a Scene's code is stored, also by a Title Card downgrade) calls `Studio::record_scene_assets`, which records the Niche assets whose `assets/<name>` the code contains (`niche_assets::names_in`, exact file name). Claude gets the whole list (`brief_assets`: name, kind, description) in the Scene Brief and Scene code requests. Any new place that stores Scene code (revisions, #87) must go through `store_html` so the record stays right.
- **Renderer**: `RenderRequest::with_assets(Vec<SceneAsset{name, path}>)` serves `/assets/<name>` for those only; any other `/assets/..` request is aborted and listed in `PageReport.blocked_requests`, which fails the Quality Check (so a Scene that names an asset not in the library is fixed). All three renderings of a Scene (check samples, preview, full render) pass `scene_render_assets(scene)`.
- **Signed route**: `/coded/<production>/<scene>/<token>/assets/<name>` (`scene_preview_file(.., "assets/<name>")`) serves only the assets the Scene records; the file gets the CORS and CSP headers of `style.js`.
- **Delete warning**: "unfinished" is a Production that is `queued`, `running` or `waiting` (a failed one does not hold an asset). The editor's list shows "Dipakai Produksi berjalan" on such an asset.
- **Web**: `web::niche_assets` (`AssetView`, `load_niche_assets`, `delete_niche_asset` server functions, `format_size`, `AssetUploadReply`, `upload` for the browser); the upload is `POST /media/niches/{id}/assets` (multipart `file` + `description`, JSON `AssetUploadReply{ok, message}`, body limit 20 MB + 64 KB). The card (`pages/niche_assets_card.rs`, S9-01 `WYQWo`) sits in the *Gaya & Suara* form, shown for a coded Niche, so it never submits the form: the file is picked or dropped, described, and sent by script (the unsaved form stays). A delete that needs confirmation shows an inline warning with *Tetap hapus*.
- **Not done yet**: no GLTFLoader is bundled in `vendor/` and the Scene CSP has `connect-src 'none'`, so a Scene cannot load a `.glb` yet (images and SVG work). Both are decisions for the Operator.
- Tests: `renderer/tests/render.rs::a_scene_gets_the_niche_assets..`, `studio/tests/niche_assets.rs` (no Chromium), `studio/tests/coded_assets.rs` (one coded run, ~30 s), `app/tests/niche_assets.rs`.
