# Claude through the Operator's subscription CLI

Every Claude job (trend research and Idea scoring, Story writing, Story check and fit, Publish Kit, the vision Quality Check) can run through the **Operator**'s own Claude Pro/Max subscription. The app spawns the unmodified Claude Code CLI (`claude -p`) once per call, authenticated with a `claude setup-token` token that the Operator pastes into Settings → Claude. The HTTP adapter with an Anthropic API key stays as the alternative. One global setting picks the backend; the default is the subscription. The Operator already pays for the subscription and did not want to pay per token on top of it.

This partly supersedes [ADR-0001](0001-rust-orchestrator-external-ai-apis.md): Claude no longer has to be called over a hosted API with an API key. Every other model (images, video, voice, music) still is.

## The policy it relies on, and the risk accepted

From Anthropic's [Legal and compliance](https://code.claude.com/docs/en/legal-and-compliance) page (read 2026-12-06):

> OAuth authentication is intended exclusively for purchasers of Claude Free, Pro, Max, Ultra, Team, and Enterprise subscription plans and is designed to support ordinary use of Claude Code and other native Anthropic applications.

> Nor does it prevent an end user from signing in to the unmodified Claude Code binary with their own Claude subscription, including where a platform hosts Claude Code as described under Can customers offer Claude Code in their products? above.

> Anthropic does not permit third-party developers to offer Claude.ai login into their own applications, or to route requests through Free, Pro, Max, or Ultra plan credentials on behalf of their users. Moreover, developers may not collect, store, or intermediate Claude.ai credentials or session tokens — sign-in to a Claude account must complete through Anthropic's own flow.

> Advertised usage limits for Pro, Max, and Ultra plans assume ordinary, individual usage of Claude Code and the Agent SDK.

From [Authentication](https://code.claude.com/docs/en/authentication):

> For CI pipelines, scripts, or other environments where interactive browser login isn't available, generate a one-year OAuth token with `claude setup-token`

What fits: there is one Operator (ADR-0002), who runs the unmodified binary with their own subscription for their own work, and signs in through Anthropic's own flow (`claude setup-token` on a laptop). Nobody else's requests go through the token, and nobody resells usage.

What doesn't clearly fit: an unattended pipeline is not obviously "ordinary, individual usage", and the app does store the token (encrypted, ADR-0005) in order to pass it to the CLI. The **Operator accepted this risk knowingly** (spec #41). Anthropic "may take measures to enforce these restrictions … without prior notice": the token can be revoked, or the account limited. If that happens, the Operator switches Settings → Claude to **API key**.

## How it runs

- Each call runs `claude -p --output-format json --json-schema <schema> --model <Opus for Story writing and Idea scoring, Sonnet for the rest> --no-session-persistence`. The prompt is sent on stdin, and the answer is read from `structured_output`. A result without it is a (retryable) failure.
- **No server-side config is picked up:**
  - `--setting-sources ""`, `--strict-mcp-config`, `--disable-slash-commands`;
  - a fresh, throw-away `HOME` and `CLAUDE_CONFIG_DIR` for each call, deleted afterwards;
  - a cleared environment.
- **Tools are limited per call with `--tools`:**
  - `WebSearch` for trend research;
  - `Read` for the Quality Check, allowed only for `./**` inside the call's own temp directory, where the frames are written;
  - nothing otherwise.
- **The child environment** gets `CLAUDE_CODE_OAUTH_TOKEN` and never `ANTHROPIC_API_KEY`. In `-p` mode, a present API key would win over the token and be billed. `--bare` is not used, because bare mode ignores `CLAUDE_CODE_OAUTH_TOKEN`.
- **The binary** is installed in the Docker image at a pinned version (2.1.336), checked against the SHA-256 in that release's manifest. The image never holds a login.
- **The usage limit pauses; it never fails.** The reset time in the CLI's message ("You've hit your … · resets 3pm (UTC)"; `TZ=UTC` is forced on the child) is parsed. The job is deferred until one minute after it. The Production shows "Dijeda · kuota Claude, lanjut pukul HH:MM" (WIB), and Telegram notifies once. An unreadable reset time waits an hour. **There is no automatic fallback to the API key.**
- **Billing:** subscription calls are charged $0 against the Video Budget and the Monthly Spending Limit. The CLI's `total_cost_usd` is kept as an estimate and shown for information only.
- **Token check:** a token is tested on save with a minimal `claude -p` call. A rejected token is not saved. A rejection mid-Production fails the step with a message that says to paste a new token.

## Considered Options

- **API key only** (ADR-0001 as it was): the simplest and clearly within policy, but billed per token on top of the subscription. It is kept as the selectable fallback.
- **Logging the server's CLI in with `claude login`:** this leaves a login on disk that every process on the server could use, and it can't be managed from the UI. Rejected; credentials stay in Settings (ADR-0005).
- **The Agent SDK in-process:** the Agent SDK is meant for API-key authentication, according to the same policy page, and it would add a Node or Python runtime.

## Unverified

The adapter was built from the CLI's docs, its `--help`, and real auth-error output captured without credentials. The live check is ticket #43. Still to confirm with a real token:

- that `WebSearch` and image input through `Read` work under subscription auth in `claude -p`;
- that `--json-schema` yields `structured_output` when `--tools ""` disables every tool;
- that the permission rule `Read(./**)` admits files in the working directory and nothing else;
- the exact JSON result for a usage limit (`api_error: "usage_limit_reached"` and the "resets …" text were inferred from the CLI bundle);
- that `--setting-sources ""` loads no user, project, or local settings at all.

## Consequences

- The Docker image is about 425 MB larger, because of the CLI binary. Bumping the CLI means changing its version and checksum together in the `Dockerfile`.
- The token lasts one year. The Operator renews it with `claude setup-token` and pastes it again.
- Subscription work is limited by the plan's usage windows, not by the Monthly Spending Limit, so Productions can wait hours for a reset.
- A policy change or enforcement action by Anthropic can stop the subscription backend at any time. The API-key backend is the way out.
