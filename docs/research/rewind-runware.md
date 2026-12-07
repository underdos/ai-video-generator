# rewind.ai and Runware as a third media provider

Research note, read 2026-12-07 from primary sources only. The Operator asked to "research rewind.ai as an alternative to Gemini and fal.ai" for stills and Motion Clips. Nothing was signed up for, and no key was used. The only live calls were unauthenticated GETs to see whether the hosts answer (§1.3). Anything marked *unverified* needs a check before it goes into an adapter.

Two caveats on the sources:
- `rewind.ai` and `api.rewind.ai` answer automated clients with a Cloudflare challenge (HTTP 403, "Just a moment..."). So every rewind.ai page below was read from its **Internet Archive copy**, with the snapshot date in Sources. Those copies are the site's own pages, not a write-up. They are at most 7 weeks old.
- Runware was already researched on 2026-12-06 in `image-video-providers.md` §2.1. This note re-reads its prices and adds what was missing: billing, limits, errors and terms.

Assumptions, as in `image-video-providers.md` and `gemini-media.md`:
- A video has **10 stills, 3 of them Character stills with 2 references each**. The 4-reference case is noted where it changes the price.
- Setup A is stills only. Setup B is A plus **3 Motion Clips of 5 s at 720p** (360p for Omni Flash, as the app uses it).

## Decisions

| Question | Answer |
| --- | --- |
| What is rewind.ai? | **Not the Rewind the Operator may remember.** The original Rewind (Mac screen recorder, later Limitless) was acquired by Meta on 2025-12-05. Screen and audio capture stopped on 2025-12-19 [L1]. `limitless.ai` no longer resolves in DNS. Since 2026-03-24 the `rewind.ai` domain has been an unrelated "400+ AI tools" site run by **Tactical Boar Inc.** (Virginia) [RW1, RW4, RW6]. |
| Does today's rewind.ai have an image and video API? | **Yes.** It's an OpenAI-style REST API at `https://api.rewind.ai/v1` with `sk-rewind-` bearer keys. It has `images/generations`, `images/edits` and an async `videos/generate-async` [RW2]. It runs FLUX.2 Klein, SDXL, Wan 2.2 and CogVideoX on its own GPUs. Premium models (Seedance 1.5 Pro, Nano Banana, FLUX.2 Pro, GPT Image) are resold from other providers [RW2, RW3, RW7, RW8]. |
| Is rewind.ai usable for the app? | **No.** No per-model price list is published for the premium models. There are no documented rate limits or error bodies, and no SLA. Its API host served a Cloudflare browser challenge to a plain HTTP client. Its cheap models are a tier below what the app uses now (§1). |
| Is there a similarly named real alternative? | **Runware** (`runware.ai`) is the one that fits. It has one REST endpoint and ~400 models, including the Seedream, Seedance, Nano Banana 2 and Omni Flash models the app already knows. It has prepaid credit, documented 402 and 429 errors, and terms that allow commercial API use (§2). **Recraft** has an image API but no video API and only *style* references (§3). **Replicate** is covered in `image-video-providers.md` §2.3. |
| Is Runware worth adding as a third provider? | **Yes, as the replacement for fal, not as an extra.** Against the fal models the app uses now, it's 8–34% cheaper per video. It moves stills to a model ranked well above both fal models (Seedream 5.5, Elo 1133 against 1000 and 1031). And `includeCost` returns the real charge. Keep Google for the Operator's $10 monthly AI Pro credit. See §4. |

## 1. rewind.ai today

### 1.1 What happened to Rewind

From the Limitless home page (snapshot 2026-12-01) [L1]:
- "Limitless has been acquired by Meta."
- "We will continue to support existing Pendant customers for at least another year, but we'll no longer sell the Pendant to new customers."
- "we will be sunsetting non-Pendant functionality like Rewind"
- "The Rewind app is sunsetting. The latest update disables all screen and audio capture starting December 19, 2025."
- "As of December 5, 2025, the Limitless service will no longer be available in Brazil, China, the European Union, Israel, South Korea, Turkey, and the United Kingdom."

Limitless never offered image or video generation. On 2026-12-07 `limitless.ai` and `www.limitless.ai` returned no A record: the zone answers NOERROR with only a Cloudflare SOA. Reports of the acquisition date are consistent with [L1]: TechCrunch, 2025-12-05.

### 1.2 Who runs rewind.ai now

The About page (snapshot 2026-12-01) [RW4]:
- "This site is not affiliated with the original Rewind AI (the Mac app and Pendant, later Limitless). That product shut down in December 2025 after Meta acquired Limitless".
- "Model inference is handled by a FastAPI service on NVIDIA A100 GPUs hosted at Vultr."
- "Self-hosted models: FLUX.2 Klein, SDXL, CogVideoX and Wan 2.2 run on our own GPUs at the lowest token cost. 500+ external models: GPT-4, Claude, Gemini and hundreds of others from major providers, each billed per token from the same balance."

Terms (last updated 2026-10-27) [RW5]: "an agreement between you and Tactical Boar Inc., a Virginia corporation with its address at 1001 N Randolph St, 204, Arlington, VA 22201". Changelog [RW6]: "Rewind.ai launched on March 24, 2026". Enterprise plans go "up to $4,999/mo".

### 1.3 API

From the API page (snapshot 2026-10-21) [RW2] and the tool pages [RW3, RW7, RW8]:
- Base `https://api.rewind.ai`, header `Authorization: Bearer sk-rewind-YOUR_KEY`. "One key reaches every tool on Rewind.ai, billed in tokens." "Add tokens, then mint your sk-rewind- key".
- Stills: `POST /v1/images/generations` with `{"prompt", "model", "size": "1024x1024"}`, for example `black-forest-labs/flux.2-klein-4b` (free tier) or `black-forest-labs/flux.2-pro` (paid).
- Edits: `POST /v1/images/edits`, multipart, with **one** `file` field in the example [RW8]. Whether it takes several reference images is *unverified*. That decides Character stills.
- Video: `POST /v1/videos/generate-async` with `{"model": "bytedance/seedance-1-5-pro", "prompt", "duration": "4s", "aspectRatio": "1:1"}`. It returns `{"id": "...", "status": "QUEUED"}`, "then poll GET /v1/jobs/:id until "COMPLETED"; the .mp4 is at output.urls[0]" [RW7].
- 9:16: the web tools list "9:16 Portrait" for video and "9:16 Tall" for images (locked until sign-in) [RW3, RW7]. The API `size` value for a 9:16 still is *unverified*.
- Image-to-video: the video page says "Attach a photo with the image button … The model animates your picture" [RW7]. The API field for the image is *unverified*, because no example shows it.
- Model ids are listed at `/v1/models` and `/v1/providers` [RW2]. Both sit behind the same Cloudflare challenge, so they couldn't be read.
- **Live check, 2026-12-07:** an unauthenticated `GET https://api.rewind.ai/v1/models` from the build server got HTTP 403 with a Cloudflare "Just a moment..." challenge page, not a JSON 401. Whether a request with a valid key gets through from a server is *unverified*. If it doesn't, the API can't be used from our backend.

### 1.4 Price and billing

Pricing page (snapshot 2026-11-26) [RW9]:
- Subscriptions: "Basic $5 /month 500K tokens/month", "Pro $19 /month 2.2M tokens/month + API access", "Business $49 /month 6.2M tokens/month". Pro says "≈ 1,100 images / 110 video generations".
- Token packs, one-time, "Tokens do not expire": $7 for 700K, $15 for 1.7M, $60 for 7.7M, $150 for 21M, $500 for 80M, $2000 for 360M. That's **$0.0100 down to $0.0056 per 1,000 tokens**. The page says "Mastercard only".
- Free: "every account starts with a one-time 10,000 token bonus and gets 5,000 free tokens a day" [RW4].
- **API access is listed as a Pro feature** [RW9]. The API page says only "Add tokens, then mint your sk-rewind- key" [RW2]. Whether a token pack alone unlocks the API is *unverified*.
- Refunds: "One-time token packs can be refunded within 14 days of purchase if the tokens have not been used. Partially used packs are not refundable." Payments go through Square [RW10].

Per-request token costs. The pages show only:
- A self-hosted still: "~2,000 tokens · FLUX.2 Klein · 1024×1024 square" [RW3]. That's **$0.011–0.020 a still**, depending on the pack.
- A video: the Generate button on the default model (Wan 2.2 TI2V 5B, 1 s) reads "5K" [RW7]. "≈ 25 video generations" per 500K tokens [RW9] implies about 20K tokens a clip, so **≈$0.11–0.20 a clip**. Both figures are derived. The clip length and model behind them are *unverified*.
- **Premium models** (Seedance 1.5 Pro, Nano Banana, FLUX.2 Pro, Kling 3.0, Hailuo 2.3): no token price in any static page. The site renders it client-side or after sign-in. *Unverified.*

### 1.5 Limits, errors, terms

- Rate limits: none published. Enterprise sells "dedicated rate limits" and "API access with rate limits reserved for your account" [RW11]. "No plan carries a formal uptime SLA" [RW12].
- Error format for an empty balance or a rate limit: **not documented**. *Unverified.*
- Automated use is allowed through the API only: "Do not access the Services with scripts or bots other than through our API." [RW5]
- Commercial use depends on the model: "Commercial use of an output is subject to the license of the model that produced it." "Most AI models in the Services are run by external providers, such as OpenRouter, OpenAI and Google. When you use such a model, your request and files are sent to that provider and are processed under its terms." [RW5]
- The status snapshot showed "Partial Outage", with the image server "Degraded (timeout)" [RW12]. One snapshot proves nothing about uptime, but no SLA is offered.

### 1.6 Verdict on rewind.ai

Not worth an adapter:
- Its own GPUs run only the low tier. FLUX.2 Klein 4B is Elo 838 against 1000 for FLUX.2 [dev], which the app uses on fal [AA1 in `image-video-providers.md`]. Wan 2.2 TI2V 5B and CogVideoX 1.5 5B sit below Seedance 1.0 Pro Fast.
- The models we'd want are resold from upstream providers at an unpublished token rate, so a price advantage over Runware or fal is unlikely and can't be checked.
- No limits, error contract or SLA are published. The operator launched in March 2026. The API host challenges non-browser clients.

## 2. Runware

### 2.1 Account, billing, free credit

- "Pricing is usage-based with free test credits ($2 with a business email signup, no credit card required)." [RU1]
- "You pay for what each request uses, in USD, with **no subscription and no minimum spend**. Your balance is deducted as you generate and it never expires." [RU2]
- **Minimum top-up is $20**: "You add funds to each balance on its own, from $20". Auto top-up "starts at $20". There's an optional "monthly auto top-up limit, from $20" and a low-balance email "when the balance drops below 10% of your last top-up" [RU3].
- Inactive workspaces: "After 6 months with no activity, **a workspace loses its API keys** and auto top-up is turned off" [RU3]. That's worth a note on the Settings page.
- Refunds: "Refunds (if any) will be at the Company's discretion and will only be in the form of credits for the Services." [RU8]

### 2.2 API and auth

- **`POST https://api.runware.ai/v1`**, JSON array of tasks, header `Authorization: Bearer <API_KEY>` [RU4]. A WebSocket API (`wss://ws-api.runware.ai/v1`) also exists. REST is enough for us.
- Responses: `{"data": [...]}` per task. "A failed task comes back in `errors`" [RU4].
- Image and video tasks: `imageInference` and `videoInference`. `deliveryMethod` is `sync` by default for Seedream and `async` for Seedance. Async results come back through `getResponse` polling. `includeCost` "Include task cost in the response." [RU5, RU7]
- After a dropped connection, "Sending the task again runs and bills it a second time". Look the task up by `taskUUID` with `getTaskDetails` instead [RU4].

### 2.3 Models and prices (re-read 2026-12-07 from each model's `schema.json`, `info["x-pricing"]`) [RU5]

Stills:

| Runware id | Price | 9:16 | References |
| --- | --- | --- | --- |
| `bytedance-seedream-5-5` | "$0.02 per image" up to "1.5K (2.61 MP)", $0.035 at 2K, **"$0.008 per input image"** | width and height 256–16383, so 1080×1920 (2.07 MP) is in the $0.02 tier | `referenceImages` 1–10 |
| `bytedance-seedream-5-0-flash` | "$0.0193 per image". **No input-image rate is listed**, and "The rate card on the model's page lists every unit that model bills by" [RU2], so references are free | 256–16383 | 1–10 |
| `bytedance-seedream-4-5` | "$0.04 per image" | — | — |
| `google-nano-banana-2` | 0.5K "$0.0466", 1K "$0.0689" per image, "$0.00028 per input image" | 384×688 and 768×1376 are allowed sizes | — |
| `google-nano-banana-2-1` | 1K "$0.0336", 2K "$0.0504" | 768×1376 | 1–14 |
| `bfl-flux-2-dev` | compute-billed. Measured: "1024×1024 · steps 20" $0.0131 | — | — |

Motion Clips:

| Runware id | Price | 9:16 | Lengths |
| --- | --- | --- | --- |
| `bytedance-seedance-1-0-pro-fast` | **"$0.0206 per second" for "9:16 · 720p"** ($0.103 per 5 s), $0.00972/s at 480p, $0.049/s at 1080p | 704×1248 at 720p, 1088×1920 at 1080p | `duration` 1.2–12 s. `frameImages` takes exactly 1 |
| `google-gemini-omni-flash-1-2` | 360p "$0.02 per second", 720p "$0.07 per second" | — | — |
| `klingai-2-5-turbo-standard` | "$0.042 per second" ($0.21 per 5 s) | — | 5 or 10 |
| `minimax-h3-lite` | 768p "$0.04 per second", **on sale at $0.02/s** "until December 31, 2026" | — | — |

Kling 2.1 Standard, the app's fal fallback, isn't in Runware's catalog. The catalog has Kling 2.5 Turbo, 2.6, 3.0, 4.0 and O1 [RU6].

### 2.4 Rate limits and concurrency [RU9]

- "**There is no fixed limit on concurrent requests.**" Throughput is bounded by a per-organization limit "counted in results per second", which "sits far above typical traffic". Each response reports `X-RateLimit-Limit`, `-Burst`, `-Remaining` and `-Reset`.
- The summary recommends "2-4 concurrent requests". The app's own job concurrency is already in that range.
- "Models from third-party providers are subject to the provider's own rate limits … Provider throttling appears as our errors".

### 2.5 Errors [RU10, RU9, RU11]

| Case | HTTP | Body `errors[].code` | Retry? |
| --- | --- | --- | --- |
| Bad or deleted key | 401 | `invalidApiKey` ("Invalid API key. Get one at https://runware.ai/signup") | no |
| **Out of credit** | **402** "Your account balance is insufficient." | *unverified*: the raw code isn't documented (re-checked 2026-12-07 in the full docs, [RU13]). The SDKs map it to `quota` ("Insufficient credits; prompt the user to top up"). The Python SDK's mapper sends every raw code containing `Credits`, `Quota` or `Balance`, plus `quotaExceeded` and `paymentRequired`, to `quota` [RU14], so the raw code is likely one of those shapes. The app goes by the HTTP status alone | no |
| Model queue full | 429 + `Retry-After` | `serviceOverloaded`, with `retryAfter` seconds. "rejected before it enters the queue, so retrying it cannot run it twice" | yes, after `retryAfter` |
| Org rate limit | 429 + `Retry-After` | `inferenceRateLimitExceeded`. "the request **was not processed**" | yes |
| Request too large | 429 | `inferenceRateLimitRequestTooLarge` | no, split it |
| Upstream | 503 / 504, or 500 | e.g. `timeoutProvider`, `providerRateLimitExceeded` | yes, with backoff |

Body shape: `{"errors": [{"code", "message", "parameter", "taskType", "taskUUID", "retryAfter", "documentation"}]}`. So the mapping matches our Google one: **402 is a fatal out-of-credit error, 429 and 5xx are retryable, and 400, 401 and 403 are fatal.** One difference: on a multi-task request, `data` and `errors` can both be present. The app sends one task per request, so that never happens.

### 2.6 Terms (last updated 2 December 2026) [RU8]

- "You may use the Services for lawful commercial purposes, including generating Outputs for commercial use, except you may not: (i) resell or provide the Services on a standalone basis (e.g. as a competing API/service) without Runware's written permission". Our app consumes outputs inside its own product, so that's fine.
- "You will access the Services only through the interfaces we provide or document, including our website, dashboard, APIs, SDKs and command-line tools." There's no clause against an automated backend. The anti-bot clauses are about scraping the *Site*.
- "For Partner Models, Runware has obtained rights from the model owner that permit you to use Outputs generated using those Partner Models for commercial purposes".
- C2PA marking and an invisible watermark are optional: "Content Marking is a **workspace setting**, off by default." [RU12]

### 2.7 Key check (settled in #65, 2026-12-07) [RU15, RU16]

The app checks a new key with **`accountManagement` / `getDetails`**: `POST /v1` with `[{"taskType": "accountManagement", "taskUUID": <fresh>, "operation": "getDetails"}]` and the bearer key.
- It's a utility task that reads the workspace's details and runs no model, so it costs nothing. The docs document a 200 with `data[0]` holding `organizationName`, `balance`, `team`, `apiKeys` and `usage`. The app reads only the status and stores none of it.
- A bad, deleted or expired key gets 401 `invalidApiKey` like any task. 5xx counts as "provider unavailable".
- Why not `getTaskDetails` on a random UUID: for an unknown task it answers `taskNotFound` [RU16], and the docs don't give that answer's HTTP status. A valid key would then come back as an error that has to be told apart from a refusal.
- *Unverified:* whether a key of a `Developer`-role member, or a key with narrowed permissions, gets 403 on `accountManagement`. The docs list no key scopes. If it does, the check would refuse a key that can still run models. Watch for it in the live check (#72).
- Fixtures: `crates/providers/tests/recorded/runware/` (built from the docs' examples, not recorded from a live call).

### 2.8 Seedream stills (settled in #68, 2026-12-07) [RU5, RU7]

Re-read from both models' `schema.json`:
- **AIRs** (`info["x-air-id"]`, the `model` field's `const`): `bytedance:seedream@5.5` and `bytedance:seedream@5.0-flash`. The app's ids are `runware:bytedance:seedream@5.5` and `runware:bytedance:seedream@5.0-flash`.
- **References** go in `inputs.referenceImages`, not at the top level: an array of 1–10 strings, each a UUID, URL, data URI or plain base64. The adapter sends the first 10 as data URIs.
- **Size:** `width` and `height` are 256–16383 each and must come together. They can't be combined with `resolution` (Seedream 5.5 defaults `resolution` to `2K` when neither is given). The adapter sends the frame size, 1080×1920 (2.07 MP), which is in Seedream 5.5's $0.02 tier.
- **Prices:** Seedream 5.5 has `output` rates of $0.02 up to 2.61 MP, $0.035 up to 4.63 MP and $0.079 up to 8.29 MP, plus an `inputImage` rate of $0.008. Seedream 5.0 Flash has a single `output` rate, `amount` 0.01926 (shown as "$0.0193 per image"), and no input-image rate. The list prices use the `amount`.
- **Output:** `outputType` is `URL` (the default), `base64Data` or `dataURI`, and the answer carries `imageURL`, `imageBase64Data` or `imageDataURI`. The adapter asks for `base64Data`, so a still needs no second request after it's paid for. It still reads a URL (output URLs last 7 days [RU7]) or a data URI.
- **Sync wait:** "a task still running after 120 seconds continues as an async task and comes back with status 'processing'" [RU7]. The adapter then polls `getResponse` with the same `taskUUID` (the request holds only `taskType` and `taskUUID`) and never sends the task again.

### 2.9 Motion Clips (settled in #69, 2026-12-07) [RU5, RU7, RU17]

Re-read from both models' `schema.json` and the task polling page:
- **AIRs** (`info["x-air-id"]`, the `model` field's `const`): Seedance 1.0 Pro Fast is `bytedance:2@2`, Kling 2.5 Turbo Standard is `klingai:6@0`. The app's ids are `runware:bytedance:2@2` and `runware:klingai:6@0`.
- **First frame:** `inputs.frameImages`, an array of exactly 1 (`maxItems: 1`, "This model only supports the first frame"), each a UUID, URL, data URI or base64, at least 300×300 px and at most 10 MB. The adapter sends the Scene's still as a data URI.
- **Seedance size:** `width`/`height` must be one of the schema's fixed pairs; 9:16 at 720p is **704×1248**. `resolution: "720p"` is the alternative ("automatically matches the aspect ratio from the input") and can't be combined with `width`/`height`. The adapter sends 704×1248, which is exactly the "9:16 · 720p" rate.
- **Seedance length:** `duration` is a `number`, 1.2–12, default 5, with no step. The adapter sends the Scene's length rounded up to a whole second, clamped to 1.2–12 (so 1.2 only for Scenes up to 1 s).
- **Kling:** `duration` is an integer enum `[5, 10]`; no `width`, `height` or `resolution` field (the first frame sets the shape). A Scene longer than 5 s gets 10 s, and the Compositor trims it.
- **Prices:** Seedance "9:16 · 720p" `amount` 0.02059 per `durationSecond` (shown as "$0.0206 per second"); Kling a single rate, 0.042 per second. The list prices use the `amount`.
- **Delivery:** `deliveryMethod` `async` (the schema's default for both) returns an acknowledgment; `getResponse` by `taskUUID` returns `status: "processing"` (with `progress`), then `success` with `videoURL` and `cost`, or the failure in `errors`. `outputType` is `URL` only. Output URLs last 7 days.
- **No double billing** ("Recovering a long task" [RU7]): "every task that runs is billed". An async submit with no reply may be sent again **with the same `taskUUID`**: "If the first one arrived, the repeat … is refused with `conflictTaskUUID` and the first one keeps running … If it never arrived, this one runs." The adapter polls the `taskUUID` after a dropped submit and sends the same task again only when the poll answers `taskNotFound`. A clip not ready in 10 minutes fails retryably and the adapter remembers its task (in memory, per worker process) so the retry polls it.
- *Unverified:* the HTTP status of `conflictTaskUUID` and of `getResponse`'s `taskNotFound` (only `getTaskDetails`'s `taskNotFound` body is documented); the adapter goes by the code. The fixtures `video_inference_async.json`, `get_response_video_*.json`, `task_not_found.json` and `conflict_task_uuid.json` were built from the docs, not recorded.

## 3. Other "Re…" names checked

- **Recraft** (`recraft.ai`) [RC1]:
  - It has an image API: "OpenAI-compatible, from $0.007 per image". `recraftv4_1` is $0.035 at 1K, and `9:16` is accepted.
  - References are **style** references only: "`style_reference_urls` … 1 to 10 image URLs", "Creates a style". There's no character-consistency input.
  - **The API has no video endpoint.** Video appears only under "Recraft Studio".
  - Rate limit: "100 images per minute and 5 requests per second per user". Units: "1 USD = 1,000 API units".
  - It's not a fit for Motion Clips or Character stills.
- **Reve** (`reve.com`): `api.reve.com` returned 503 "unconditional drop overload" on 2026-12-07, so nothing could be read. *Unverified.*
- **Replicate**: see `image-video-providers.md` §2.3.

## 4. Comparison and recommendation

### 4.1 Unit prices

| Use | fal (app today) | Google Gemini (app today) | Runware | rewind.ai |
| --- | --- | --- | --- | --- |
| Plain still, 9:16 | FLUX.2 [dev] $0.024 (2 MP) | Nano Banana 2: $0.045 (512) / $0.067 (1K) | **Seedream 5.0 Flash $0.0193**, Seedream 5.5 $0.02. NB 2: $0.0466 / $0.0689 | FLUX.2 Klein 4B ≈$0.011–0.020 *(derived)*. Premium *unverified* |
| Character still, up to 4 refs | Seedream 4.5 Edit $0.04 | Nano Banana 2 (same price, ≤4 characters) | Seedream 5.0 Flash $0.0193 (refs free). Seedream 5.5 $0.02 + $0.008/ref ($0.036 with 2, $0.052 with 4) | *unverified* (edit endpoint shows 1 file) |
| Clip, 5 s | Seedance 1.0 Pro Fast 720p $0.108. Kling 2.1 Std $0.28 | Omni Flash: 360p $0.115 / 720p $0.35 | **Seedance 1.0 Pro Fast 9:16 720p $0.103**. Omni Flash: 360p $0.10 / 720p $0.35. Kling 2.5 Turbo Std $0.21 | Wan 2.2 5B ≈$0.11–0.20 *(derived)*. Seedance 1.5 Pro *unverified* |
| Free tier | none | none for image and video (paid tier only). The Operator's AI Pro gives $10/month credit | $2 trial with business email | 5,000 tokens/day ≈ 2 small stills |
| Billing | prepaid | prepaid or postpaid Cloud billing | prepaid, **from $20**, never expires | token packs from $7, Mastercard only. API may need Pro $19/month |

### 4.2 Per video

| Route | A (stills) | B (A + 3 clips) |
| --- | --- | --- |
| **fal today:** FLUX.2 [dev] ×7, Seedream 4.5 Edit ×3, Seedance Pro Fast | $0.29 | $0.61 |
| fal with Kling 2.1 Std clips | $0.29 | $1.13 |
| **Google today:** NB 2 512 ×10, Omni 360p | $0.45 | $0.80 |
| Google: NB 2 1K ×10, Omni 360p | $0.67 | $1.02 |
| **Runware:** Seedream 5.5 ×10 (6 refs), Seedance Pro Fast 720p | **$0.25** (4 refs each: $0.30) | **$0.56** (4 refs: $0.61) |
| **Runware, cheapest:** Seedream 5.0 Flash ×10, Seedance Pro Fast 720p | **$0.19** | **$0.50** |
| Runware, Google models: NB 2 512 ×10, Omni 360p | $0.47 | $0.77 |
| rewind.ai self-hosted: FLUX.2 Klein ×10, Wan 2.2 5B | ≈$0.11–0.20 *(derived)* | ≈$0.45–0.80 *(derived)* |

### 4.3 Recommendation

**Don't add rewind.ai.** It's a new consumer aggregator on a reused domain. Its premium prices aren't published, and it has no documented limits or errors. It resells the same upstream models, and its API host challenges server clients. Its own models are below today's quality.

**Add Runware as the third provider, used as fal's replacement.** It's a moderate win, not an urgent one:
- **Stills:** fal's FLUX.2 [dev] for plain stills and Seedream 4.5 Edit for Character stills both become **one model**.
  - Seedream 5.5 ($0.02, +$0.008 per reference, Elo 1133) is the quality default.
  - Seedream 5.0 Flash ($0.0193, references free) is the economy choice. It has no arena score, so try a few Scenes first.
  - Both take up to 10 references, so the separate Character-still model goes away.
- **Motion Clips:** fal's Seedance 1.0 Pro Fast becomes **the same model on Runware** ($0.103 against $0.108 per 5 s at 9:16 720p). fal's Kling 2.1 Std ($0.28) becomes Kling 2.5 Turbo Std ($0.21) where a Niche wants Kling.
- Savings against today's fal setup: **A $0.29 → $0.19–0.25, B $0.61 → $0.50–0.56**. That's $0.04–0.11 a video, or 8–34%. The bigger gain is still quality, plus `includeCost` billing the real charge.
- **Keep Google** for Nano Banana 2 and Omni Flash while the $10 monthly AI Pro credit covers them. Runware sells the same two models at about the same price (Omni 360p is $0.02/s against $0.023/s). So if the credit lapses, Runware can take them over with no new adapter.
- After that, fal is needed only if a Niche wants a model Runware doesn't carry. Kling 2.1 is the one case today.

### 4.4 What the adapter would need

These details aren't in `image-video-providers.md` §4:
- **Key:** a `Provider::Runware` key in Provider Accounts, checked with `accountManagement` / `getDetails` (§2.7).
- **Error mapping** (§2.5):
  - 402 is out of credit (fatal).
  - 429 waits `Retry-After` or `retryAfter`, then retries.
  - 5xx retries with backoff.
  - 400, 401 and 403 are fatal.
  - Don't resend a task whose connection dropped. Poll it by `taskUUID` instead, because a resend bills twice.
- **Sizes:** Seedream at 1080×1920. Seedance 9:16 at 720p is a fixed 704×1248 (or `resolution: "720p"`, which "automatically matches the aspect ratio from the input"). Nano Banana 2 at 384×688 or 768×1376.
- **Settings note:** tell the Operator that a Runware workspace loses its keys after 6 months without activity, and that top-ups start at $20.

## 5. Left unverified

- rewind.ai: premium model token prices; whether API keys need the Pro plan; whether `api.rewind.ai` lets a keyed server request past Cloudflare; the multi-reference edit input; the image-to-video request field; 9:16 `size` values; error bodies and rate limits.
- Runware: the raw `errors[].code` for a 402. Whether `accountManagement` refuses keys of some roles (§2.7). Quality of Seedream 5.0 Flash on our Scenes.
- Reve: everything (docs host down).

## Sources

rewind.ai pages were read from Internet Archive copies, because the live site and API return a Cloudflare challenge to non-browser clients. The snapshot timestamp is in each URL.

- [L1] Limitless home page, "Limitless has been acquired by Meta" with FAQ, http://web.archive.org/web/20261201125321/https://www.limitless.ai/ . Live `limitless.ai` and `www.limitless.ai`: no DNS A record on 2026-12-07.
- [RW1] rewind.ai home, http://web.archive.org/web/20261117100853/https://rewind.ai/
- [RW2] rewind.ai API, http://web.archive.org/web/20261021045439/https://rewind.ai/api/
- [RW3] rewind.ai AI Image Generator, http://web.archive.org/web/20261201095051/https://rewind.ai/image/
- [RW4] rewind.ai About, http://web.archive.org/web/20261201095051/https://rewind.ai/about/
- [RW5] rewind.ai Terms of Service (last updated 2026-10-27), http://web.archive.org/web/20261030015057/https://rewind.ai/terms/
- [RW6] rewind.ai Changelog, http://web.archive.org/web/20261030015152/https://rewind.ai/changelog/
- [RW7] rewind.ai AI Video Generator, http://web.archive.org/web/20261201141805/https://rewind.ai/video/
- [RW8] rewind.ai AI Image Editor, http://web.archive.org/web/20261101105327/https://rewind.ai/image/edit/
- [RW9] rewind.ai Pricing, http://web.archive.org/web/20261126171228/https://rewind.ai/pricing/
- [RW10] rewind.ai Refund Policy (last updated 2026-10-12), http://web.archive.org/web/20261019200930/https://rewind.ai/refund/
- [RW11] rewind.ai Enterprise, http://web.archive.org/web/20261030015057/https://rewind.ai/enterprise/
- [RW12] rewind.ai Status, http://web.archive.org/web/20261203223618/https://rewind.ai/status/
- Live check 2026-12-07: `https://rewind.ai/`, `https://rewind.ai/pricing`, `https://api.rewind.ai/` and `https://api.rewind.ai/v1/models` all returned HTTP 403 with a Cloudflare "Just a moment..." challenge.
- [RU1] Runware llms.txt, https://runware.ai/llms.txt ("$2 with a business email signup, no credit card required")
- [RU2] Runware pricing, https://runware.ai/docs/models-api/pricing.md
- [RU3] Runware accounts, https://runware.ai/docs/models-api/accounts.md (balances "from $20", auto top-up, inactive accounts)
- [RU4] Runware authentication, https://runware.ai/docs/models-api/authentication.md
- [RU5] Runware model schemas, `https://runware.ai/docs/models/<id>/schema.json` for `bytedance-seedream-5-5`, `bytedance-seedream-5-0-flash`, `bytedance-seedream-4-5`, `bytedance-seedance-1-0-pro-fast`, `google-nano-banana-2`, `google-nano-banana-2-1`, `bfl-flux-2-dev`, `google-gemini-omni-flash-1-2`, `klingai-2-5-turbo-standard`, `minimax-h3-lite`
- [RU6] Runware model catalog, https://runware.ai/docs/models/index.json
- [RU7] Runware task polling, https://runware.ai/docs/models-api/task-polling.md
- [RU8] Runware Legal Terms (last updated 2 December 2026), https://runware.ai/terms
- [RU9] Runware rate limits, https://runware.ai/docs/models-api/rate-limits.md
- [RU10] Runware errors, https://runware.ai/docs/models-api/errors.md
- [RU11] Runware TypeScript SDK errors, https://runware.ai/docs/tools/typescript/errors.md
- [RU12] Runware content marking, https://runware.ai/docs/models-api/content-marking.md
- [RU13] Runware full docs, https://runware.ai/docs/llms-full.txt (read 2026-12-07; "402 Payment Required - Your account balance is insufficient." is the only Models API mention)
- [RU14] Runware Python SDK error mapping, https://github.com/Runware/runware-python/blob/main/runware/errors.py (read 2026-12-07)
- [RU15] Runware account management, https://runware.ai/docs/models-api/account-management.md
- [RU16] Runware task details, https://runware.ai/docs/models-api/task-details.md
- [RU17] Runware video inference, https://runware.ai/docs/models-api/video-inference.md (read 2026-12-07)
- [RC1] Recraft API for agents, https://www.recraft.ai/docs/api-reference/agents.md , and docs index https://www.recraft.ai/docs/llms.txt
- fal and Google prices: `docs/research/image-video-providers.md` §1c and `docs/research/gemini-media.md` (read 2026-12-06).
