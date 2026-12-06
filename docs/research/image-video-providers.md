# Cheaper image and video providers than fal.ai

Research note, read 2026-12-06 from primary sources only: official pricing pages, API docs, model schemas and the Artificial Analysis arena. **Every price below was read on 2026-12-06**, and the URL is in Sources. Prices change often. Promotions are marked. Nothing here was run against a paid account. The one live call was a keyless Pollinations request (§2.9). Anything marked *unverified* needs a check before it goes into an adapter's price table.

What the app does today: `crates/providers/src/image/fal.rs` makes stills with `fal-ai/flux-pro/v1.1` at $0.04/MP. Character stills always go to `fal-ai/flux-pro/kontext/max/multi` at $0.08/image. `crates/providers/src/video/fal.rs` makes Motion Clips with Kling v2.1 Standard by default (table: $0.05/s) or Hailuo-02 ($0.045/s). Both adapters are fal-queue clients that price each job from their own table.

Assumptions used in the cost tables:
- A 9:16 still is **1080×1920 = 2.07 Mpx**. fal bills that as **2 MP**: its FLUX.2 [flex] page bills 1920×1080 as "$0.05 × 2 megapixels" [F9].
- A Character still uses **2 reference images**.
- A Motion Clip is **5 s at 720p or 768p**, silent. The app upscales it to 1080p and throws the audio away.

## Decisions

| Question | Answer |
| --- | --- |
| Is fal itself overpriced? | **The models are, not the platform.** The same Seedream/Seedance models cost about the same on fal, Runware, Replicate and BytePlus. The app's two defaults are what's expensive. FLUX1.1 [pro] is $0.04/MP, so $0.08 a still, and has Elo 871. Kontext [max] multi is $0.08 and has Elo 931. Kling 2.1 Std is **$0.28 per 5 s on fal today**, against the $0.05/s in our table [F3, F4, F12, AA1]. |
| Cheapest acceptable paid option | **Runware, with Seedream 5.5 or 5.0 Flash for every still and Seedance 1.0 Pro Fast at 720p for clips.** Setup A costs **$0.19–0.25** instead of $0.80. Setup B costs **$0.50–0.56** instead of $1.64. Seedream 5.5 has Elo 1133 against 871 for today's default. It takes up to 10 references, so Character stills need no separate model. BytePlus ModelArk has the same list prices direct (A $0.18–0.25, B $0.49–0.56). See §4. |
| Zero-code stopgap | **Keep fal and change only the model table.** Use `fal-ai/flux-2` (FLUX.2 [dev], $0.012/MP), `fal-ai/bytedance/seedream/v4.5/edit` ($0.04, up to 10 refs) and `fal-ai/bytedance/seedance/v1/pro/fast/image-to-video` (≈$0.108 per 5 s at 720p). That gives **A $0.29, B $0.61** [F5, F7, F14]. |
| Best free option | **Cloudflare Workers AI, 10,000 free Neurons a day** [C1], with FLUX.2 [klein] 4B, which is Apache-2.0 [H2]. That's about **3 Animated-Still videos a day at $0**, references included. Past that it costs about $0.036 a video. Its quality is below today's default: Elo 838 against 871 [AA1]. **There is no ongoing free image-to-video API.** Free clips come only from one-off trial credits (§2.13). |
| Pollinations | **No longer a free API.** Generation now needs an `sk_` key and a balance in "pollen" (US dollars). Free "Quest" balance is earned through tasks, and the only setup quests are worth $0.25 [PO1, PO3]. The old keyless `image.pollinations.ai` still answered, but silently swapped in SANA at 576×1024 [PO4]. |
| Gemini API | **No free tier for image or video models.** Every Nano Banana row reads "Free Tier: Not available". **Veo was shut down in the Gemini API on 2026-10-22.** Omni Flash replaces it at about $0.07/s for 720p [G1, G2]. |
| Together AI free FLUX | **Gone.** No FLUX schnell endpoint is listed, and "Calling image models requires a positive credit balance" [T1]. |
| Self-hosting on the 4-core CPU | **Not recommended.** The open models are licensed for it: FLUX.1 schnell, FLUX.2 klein 4B, Z-Image Turbo and Wan2.2-TI2V-5B are Apache-2.0 [H1–H4]. But no primary source gives CPU timings, and Cloudflare's free tier does the same job at $0. *Unverified*, not benchmarked. |

## 1. fal.ai (current provider)

Prepaid credits. No free credits are offered on the pricing page [F1]. Every model runs on the same queue (submit, poll, fetch), so the current adapters work for any model id. Only the price table and the request body differ.

### 1a. Stills

| Model (fal id) | Price | 1080×1920 still | Refs | Elo [AA1] |
| --- | --- | --- | --- | --- |
| `fal-ai/flux/schnell` | $0.003/MP [F2] | $0.006 | none | 741 |
| `fal-ai/z-image/turbo` | $0.005/MP [F8] | $0.010 | none | 936 |
| `fal-ai/flux-2/klein/4b` | $0.005/MP; edit $0.01/MP [F10] | $0.010 | edit: max 4 | 838 |
| `fal-ai/flux-2` (FLUX.2 [dev]) | $0.012/MP; edit $0.012/MP in+out, inputs resized to 1 MP [F5, F6] | $0.024 | edit: max 4 | 1000 |
| `fal-ai/qwen-image` | $0.02/MP [F11] | $0.04 | `qwen-image-edit-plus` $0.03/MP | 911 |
| `fal-ai/bytedance/seedream/v4/text-to-image`, `/v4/edit` | $0.03/image [F13] | $0.03 | edit | — |
| `fal-ai/bytedance/seedream/v4.5/edit` | $0.04/image [F7] | $0.04 | **up to 10** | 1031 |
| `fal-ai/nano-banana/edit` | $0.0398/image [F1] | $0.04 | multi | 987 |
| `alibaba/qwen-image-3/text-to-image` | $0.04 at 1K, $0.075 at 2K [F15] | $0.04–0.075 | — | 1076 |
| `fal-ai/flux-pro/v1.1` (**today's default**) | $0.04/MP [F3] | $0.08 | none | 871 |
| `fal-ai/flux-pro/kontext/max/multi` (**today's ref model**) | $0.08/image [F4] | $0.08 | multi (`image_urls`) | 931 |
| `fal-ai/nano-banana-2/edit` | $0.08/image (2K ×1.5) [F16] | $0.08–0.12 | up to 14 | 1145 |
| `blackforestlabs/flux-3/edit-image` | $0.048 at 1K, $0.07 at 1.5K [F17] | $0.07 | up to 10 | 1114 |

### 1b. Image-to-video (silent where the model allows it)

| Model (fal id) | 720p / 768p | 1080p | Lengths | Note |
| --- | --- | --- | --- | --- |
| `fal-ai/minimax/hailuo-02/standard/image-to-video` | $0.045/s at 768p; ~$0.017/s at 512p | — | 6 or 10 s | [F18] |
| `fal-ai/kling-video/v2.1/standard/image-to-video` (**default**) | **$0.28 per 5 s, then $0.056/s** | — | 5 or 10 s | Our table says $0.05/s, so **it has drifted** [F12] |
| `fal-ai/kling-video/v2.5-turbo/standard/image-to-video` | $0.21 per 5 s, then $0.042/s | — | 5 or 10 s | [F19] |
| `fal-ai/bytedance/seedance/v1/pro/fast/image-to-video` | $1.00 per 1M video tokens, ≈**$0.108 per 5 s** | ≈$0.243 per 5 s | 5 s default | tokens = h×w×fps×s/1024 [F14] |
| `minimax/h3-max-turbo/image-to-video` | **$0.04/s at 768p** | $0.08/s | 0.92–15 s | Standard rate since 2026-11-16, after the promotions [F20] |
| `minimax/h3/image-to-video` | $0.06/s at 768p | — | — | [F21] |
| `fal-ai/wan/v2.2-a14b/image-to-video` | $0.08/s at 720p, $0.04/s at 480p | — | billed at 16 fps | [F22] |
| `fal-ai/ltx-video-13b-distilled/image-to-video` | $0.04/s | — | — | [F23] |
| `fal-ai/pixverse/v6/image-to-video` | $0.045/s silent | $0.09/s | — | [F24] |
| `fal-ai/veo3.1/fast/image-to-video` | $0.10/s silent | $0.10/s | — | [F25] |
| `bytedance/seedance-2.0/fast/image-to-video` | $0.2419/s | — | 4–15 s | audio always on [F26] |
| `alibaba/wan-3.0-prime/image-to-video` | $0.14/s | $0.28/s | — | [F27] |

### 1c. Re-checked for the price table (ticket #57, 2026-12-06)

The fal adapters' price tables were written from these pages, re-read on 2026-12-06:

- **FLUX.2 [dev]** `fal-ai/flux-2`: "$0.012 per megapixels". `image_size` takes width and height "between 512 and 2048 pixels". Text-to-image only, no image input [F5]. A 1080×1920 still is 1.98 MP of 1024×1024 pixels, billed as 2 MP, so $0.024.
- **Seedream 4.5 Edit** `fal-ai/bytedance/seedream/v4.5/edit`: "$0.04 per images". Up to 10 `image_urls`; "If over 10 images are sent, only the last 10 will be used". `image_size` must be "between 1920 and 4096, or total number of pixels must be between 2560*1440 and 4096*4096", so the adapter asks for 1440×2560 for a 9:16 frame and keeps the first 10 references [F7].
- **Seedance 1.0 Pro Fast** `fal-ai/bytedance/seedance/v1/pro/fast/image-to-video`: "$1.00" per million video tokens, tokens = height × width × FPS × duration / 1024; "Each 1080p 5 second video costs roughly $0.243". `duration` is a string from `"2"` to `"12"`. `resolution` is 480p, 720p or 1080p, **default 1080p**, so the adapter sends `720p` and `aspect_ratio: "9:16"`. At 720×1280 and 24 fps (the fps the 1080p example implies; the page doesn't state it) a 5 s clip is 108,000 tokens, $0.108 [F14].
- **Kling 2.1 Standard**: "For 5s video your request will cost $0.28. For every additional second you will be charged $0.056." Durations `"5"` or `"10"` [F12].
- **Kling 2.1 Pro**: "$0.49" for 5 s, "$0.098" for every additional second. Durations `"5"` or `"10"` [F28].
- Hailuo 02 Standard was not re-checked; its table entry ($0.045/s, 6 or 10 s) is unchanged [F18].

## 2. Other providers

### 2.1 Runware (recommended)

- **Free:** $2 of credit for new users who sign up with a business email [R1].
- **API:** one REST endpoint, `POST https://api.runware.ai/v1`, with a bearer key [R3]. Each task has a `deliveryMethod`. With `sync`, a task still running after 120 s turns async. With `async`, you poll with a `getResponse` task. Webhooks are optional [R3, R4]. **`includeCost: true` returns the task's actual cost** [R3], so the adapter could bill what was charged instead of a price table.
- **Pricing:** published per model in `https://runware.ai/docs/models/<id>/schema.json` under `info["x-pricing"]` [R2]. Some models have fixed rates. Others are billed by compute and publish measured runs.

| Model (Runware id) | Price [R3] | 1080×1920 | Refs |
| --- | --- | --- | --- |
| `bfl-flux-1-schnell` | measured: $0.001 at 512², $0.002 at 1024², $0.0059 at 2048² (4 steps) | ≈$0.004 *(interpolated)* | — |
| `bfl-flux-2-klein-4b` | measured: $0.0011 at 1024², $0.0033 at 2048² | ≈$0.002 *(interpolated)* | max 4. Width and height must be multiples of 16, so ask for 1088×1920 and crop |
| `alibaba-z-image-turbo` | measured: $0.0023 at 1024², $0.0116 at 2048² | ≈$0.005 *(interpolated)* | — |
| `bytedance-seedream-5-0-flash` | **$0.01926/image** | $0.0193 | max 10 |
| `bytedance-seedream-5-5` | **$0.02/image up to 2.61 MP**, $0.035 for 2K, plus **$0.008 per input image** | $0.020 | max 10. Elo **1133** [AA1] |
| `bytedance-seedream-4-0` / `-4-5` | $0.03 / $0.04 | — | max 14 |

| Video model | 720p / 768p | 1080p | Lengths [R3] |
| --- | --- | --- | --- |
| `bytedance-seedance-1-0-pro-fast` | **$0.02059/s for 9:16 or 16:9** ($0.103 per 5 s); $0.00972/s at 480p | $0.04896/s | 1.2–12 s |
| `minimax-h3-lite` | $0.04/s at 768p, **on sale at $0.02/s** | — | 4–15 s. 5 images per task free, then $0.02 each |
| `minimax-h3-max-turbo` | $0.04/s at 768p | — | 5–15 s |
| `minimax-hailuo-2-3-fast` | $0.0317/s at 768p | $0.055/s | 6 or 10 s |
| `minimax-hailuo-02` | $0.056/s at 768p | $0.0817/s | 6 or 10 s |
| `klingai-2-5-turbo-standard` | $0.042/s | — | 5 or 10 s |
| `google-veo-3-1-lite` | $0.03/s at 720p silent | $0.05/s silent | 4, 6 or 8 s |
| `google-gemini-omni-flash-1-2` | $0.07/s | $0.10/s | 3–15 s |
| `alibaba-wan3-0` | $0.10/s | $0.20/s | — |
| `bytedance-seedance-2-0-mini` | $0.0817/s | — | — |

### 2.2 BytePlus ModelArk (ByteDance direct)

- **Free trial:** "Free trial of 200 images" for Seedream and "Free trial of 2m tokens" for Seedance, per model and per account [BP3]. 2M tokens is about 19 clips of 5 s at 720p. The free quota only offsets **online** pay-as-you-go inference, not batch. Once it runs out, calls fail until you activate the model [BP2].
- **API:** images are a synchronous `POST https://ark.ap-southeast.bytepluses.com/api/v3/images/generations` [BP4]. Video is a task API (create, query, list, cancel) [BP4].
- **Refs:** Seedream 5.5, 5.0-pro and 5.0-flash take up to 10 references. 5.0-lite, 4.5 and 4.0 take up to 14 [BP4].
- **Seedream image prices** [BP1]:
  - `dola-seedream-5-5-261028`: $0.020 for 0.92–2.6 Mpx, $0.035 up to 4.6 Mpx. Each input image is $0.008.
  - `dola-seedream-5-0-flash-260915`: **$0.018**. Input images are free.
  - `seedream-5-0-lite`: $0.035.
  - `seedream-4-5`: $0.04.
  - `seedream-4-0`: $0.03.
- **Seedance 1.0 Pro Fast** [BP1]:
  - **$1.00 per 1M tokens online**, $0.50 offline.
  - 720p 16:9 (1248×704) for 5 s is 102,960 tokens, **$0.10**. 10 s is $0.21. 1080p for 5 s is $0.24.
  - Offline-inference latency is *unverified*.
- **Seedance 2.0 mini**: $0.08/s at 720p. 2.0 fast: $0.12/s at 720p [BP1].

### 2.3 Replicate

- **Free:** "select models … for free, but after a bit you'll be asked to set up billing" [RE2]. Otherwise prepaid credit.
- **API:** async predictions with polling or webhooks. `Prefer: wait` holds the request open for up to 60 s [RE3].
- **Prices** from each model page's billing tiers [RE4]:
  - `black-forest-labs/flux-schnell`: $0.003/image [RE1].
  - `black-forest-labs/flux-2-klein-4b`: **$1 per 1,000 MP in and out**, so ≈$0.002 a still plus $0.001 per 1 MP reference. Max reference count *unverified* on Replicate.
  - `flux-2-dev`: $0.012/MP in and out with go_fast, $0.014 regular.
  - `bytedance/seedream-4`: $0.03.
  - `bytedance/seedream-4.5`: $0.04. Takes 1–14 refs. 1K output isn't supported; the default is 2K.
  - `google/nano-banana`: $0.039.
  - `qwen/qwen-image`: $0.025.
  - `flux-kontext-apps/multi-image-kontext-max`: $0.08.
- **Video:**
  - `minimax/h3-lite`: **$0.02/s at 768p**, 4–15 s. It's under a 50%-off banner "until end of year", so the price after the sale is *unverified*.
  - `bytedance/seedance-1-pro-fast`: $0.025/s at 720p, $0.06/s at 1080p, 2–12 s.
  - `bytedance/seedance-1-lite`: $0.036/s at 720p.
  - `wan-video/wan-2.2-i2v-fast`: $0.11 per video at 720p. That's 81 frames at 16 fps, about 5 s.
  - `minimax/hailuo-02`: $0.27 per 6 s at 768p.
  - `kwaivgi/kling-v2.5-turbo-pro`: $0.07/s.

### 2.4 Together AI

- **Free:** none. No FLUX schnell endpoint, and image models need a positive credit balance [T1].
- **API:** synchronous `POST /v1/images/generations`.
- **Image prices**, which Together calls estimates [T1]:
  - Qwen Image: $0.0058+.
  - FLUX.2 [dev]: $0.0154+.
  - Seedream 4.0: $0.03+.
  - Seedream 5.0 Lite: $0.035+.
  - FLUX.2 [pro]: $0.03+.
  - FLUX.1 Kontext [max]: $0.08/MP.
  - Nano Banana 2: $0.04657 at 512².
- **Video** is quoted per video at "the lowest resolution/duration settings", with the length mostly blank. Examples: Seedance 1.0 Lite $0.143 for 720p/5 s, Hailuo 02 $0.49 for 768p/10 s, Veo 3.1 Lite $0.05, Wan 2.7 I2V $0.10 [T1, T2]. The per-second rate is *unverified* for most rows.

### 2.5 Google Gemini API

- **Free tier:** "Not available" for every image and video model [G1].
- **Nano Banana 2.1** (`gemini-nano-banana-2.1`):
  - $30 per 1M output-image tokens, which is **$0.0336 per 1K image** and $0.0504 per 2K image [G1].
  - **Batch is half: $0.0168 per 1K image** [G1]. A 1K image is under 1080 px wide at 9:16, so it needs upscaling.
  - Up to 14 references, with consistency "for up to 4 characters" [G3].
  - Elo **1172** [AA1].
- **Nano Banana 2** (`gemini-3.1-flash-image`): $0.067 per 1K image.
- **NB 2 Lite**: $0.0336 per 1K image.
- **Nano Banana (2.5)**: $0.039, batch $0.0195 [G1].
- **Video:**
  - Omni 1.2 Flash bills 5,792 tokens/s at 720p, **≈$0.07/s**. 360p is $0.023/s and 1080p is $0.104/s. Clips are 3–15 s with native audio. Paid tier only [G1, G2].
  - Veo 3.1 Preview **was shut down in the Gemini API on 2026-10-22** [G2].
- **API:** REST with an API key. Image generation is synchronous. Batch is async.

### 2.6 DeepInfra

- **Free:** none stated. You "add a card or pre-pay" [D1].
- **API:** OpenAI-compatible, synchronous `POST https://api.deepinfra.com/v1/openai/images/generations` [D3].
- **Image prices** [D1, D2]:
  - FLUX-1-schnell: `$0.0005 × (w/1024) × (h/1024) × steps`, so **≈$0.004** for 1080×1920 at 4 steps.
  - FLUX-2-klein-4b: `$0.014 × w/1024 × h/1024`, so ≈$0.028.
  - FLUX-2-klein-9b: $0.015 per (w/1024 × h/1024).
  - FLUX-2-dev: $0.01 per (w/1024 × h/1024) at 28 steps.
  - FLUX-2-pro: $0.015.
  - Seedream-4 and 4.5: $0.04.
  - Seedream-5.5: $0.023–0.091.
  - PrunaAI p-image: $0.005.
- **Video** [D2]:
  - PrunaAI `p-video` (text, image or audio in): $0.02/s.
  - LTX-2.3-Fast: from $0.03/s.
  - Pixverse: $0.045/s.
  - FastWan2.2-TI2V-5B: $0.0225 per 5 s at 720p, but its page documents **text input only**, fixed at 5 s [D4].

### 2.7 Cloudflare Workers AI

- **Free:** **10,000 Neurons a day** on both the Free and Paid Workers plans. It resets at 00:00 UTC. Beyond it, Workers Paid charges $0.011 per 1,000 Neurons. On the Free plan, requests over the allocation fail [C1].
- **Image rates** [C1]:
  - `@cf/black-forest-labs/flux-1-schnell`: 4.80 Neurons per 512×512 tile and 9.60 per step. Its documented input is only `prompt` and `steps` (max 8). **There's no width or height**, so the output size is fixed and *unverified* [C2].
  - `@cf/black-forest-labs/flux-2-klein-4b`: 5.37 Neurons per input tile and 26.05 per output tile. A 1080×1920 output at 12 tiles is ≈313 Neurons, or $0.0034. A 1 MP reference is ≈21.5 Neurons. That's **≈3,255 Neurons, ≈3 videos a day free**, per Setup A video.
    - Whether partial tiles round up is *unverified*. Without rounding it's ≈206 Neurons per still.
    - The multipart field names, including the reference-image fields, aren't on the model page. They're *unverified* [C3].
  - `@cf/black-forest-labs/flux-2-klein-9b`: $0.015 for the first MP plus $0.002 per further MP and per input MP. "Supports multi-reference editing" [C1, C4]. **But the 9B weights carry the FLUX non-commercial license** [H2b]. Whether commercial use is allowed through Cloudflare (the page links BFL's terms) is *unverified*.
  - `@cf/black-forest-labs/flux-2-dev`: per step and per tile.
  - `@cf/leonardo/phoenix-1.0` and `@cf/leonardo/lucid-origin`: ≈$0.006–0.007 per tile, so expensive.
- **No video models** [C1].
- **API:** synchronous REST, `POST /accounts/{id}/ai/run/{model}` with an API token. It returns a base64 image [C2].
- **Rate limit:** text-to-image defaults to 720 requests a minute [C5].

### 2.8 Alibaba Model Studio (Wan, Qwen-Image, Z-Image)

- **Free quotas exist only in the Singapore region**, valid 90 days from activation [A1]:
  - `z-image-turbo`: 100 images.
  - `wan2.1-t2i-turbo` / `-plus`: 200 images.
  - `wan2.7-image`: 50 images.
  - `qwen-image-3.0`: 10 images.
  - `wan3.0-video`: 30 s.
  - `wan2.1-*` video: 50 s.
  - Wan 2.6 image-to-video: none.
- **Image prices** (Singapore) [A1]:
  - `z-image-turbo`: **$0.015/image** with `prompt_extend=false`.
  - `qwen-image-2.1-turbo`: $0.016.
  - `wan2.7-image`: $0.03. Image generation and editing.
  - `qwen-image-3.0`: $0.03 at 1K and 2K, plus $0.003 per input image.
- **Image-to-video** (Singapore) [A1]:
  - **`wan2.6-i2v-flash`, silent (`audio=false`): $0.025/s at 720p, $0.0375/s at 1080p**. With audio it's $0.05 and $0.075.
  - `wan2.2-i2v-flash`: $0.036/s at 720p.
  - `wan3.0-video`: $0.10/s at 720p.
- **Lengths:** wan2.6-i2v and i2v-flash take whole seconds from 2 to 15 [A2].
- **API:** DashScope REST, **async only**. It needs `X-DashScope-Async: enable`, then you poll `task_status` [A2]. Keys and endpoints are per region.

### 2.9 Pollinations.ai

- **Auth:** generation now needs an `sk_` key. The new endpoint without a key returned **401 "A valid API key is required"** (live call, 2026-12-06).
- **Pricing:** in "pollen", which is US dollars [PO1]. Examples [PO2]:
  - `black-forest-labs/flux.1-schnell`: $0.002/image.
  - `black-forest-labs/flux.2-klein-4b`: $0.005.
  - `tongyi-mai/z-image-turbo`: $0.004.
  - `bytedance/seedream-5.0-flash`: $0.019.
- **Free balance:** "Quest" balance comes from tasks, such as $0.25 for creating your first key and $0.25 for using an image model. Quest balance can only pay for models with `paid_only: false` [PO1, PO3].
- **Refs:** multiple reference images via repeated `image=` on `bytedance/seedream-4.0`, `google/gemini-2.5-flash-image` and `black-forest-labs/flux.2-klein-4b` [PO1].
- **API:** REST. Long jobs take `Prefer: respond-async`, then you poll `/v1/jobs/{id}` [PO1].
- **Legacy endpoint:** the keyless `image.pollinations.ai/prompt/...` still returned an image, but it was **SANA at 576×1024** when 1080×1920 was asked for. It's undocumented and not usable [PO4].
- **Commercial terms:** the terms page renders client-side and wasn't readable, so they're *unverified*.

### 2.10 MiniMax direct (Hailuo / H3)

Video [M1]:
- **MiniMax-H3-Lite: $0.04/s at 768p**, $0.025/s at 480p. The first 5 input images per task are free.
- H3-Highspeed: $0.06/s at 768p.
- H3: $0.08/s at 768p.
- **MiniMax-H3-NC** (an "extended" model served by a third party, Nunchux AI): **$0.03/s at 768p**.
- H3-Max-Turbo (served by fal): $0.04/s at 768p.
- Legacy:
  - Hailuo-2.3-Fast: $0.19 per 6 s at 768p.
  - Hailuo-02 and 2.3: $0.28 per 6 s at 768p.
  - Hailuo-02: $0.10 per 6 s at 512p.

Images [M1, M2]:
- MiniMax-H3-Image costs $0.0218 at 1K and $0.0233 at 2K for text-to-image.
- Editing with 1 reference is $0.0265 at 1K.
- The edit endpoint takes **1–16 reference images**.

Other details:
- **API:** async video tasks (create, then query by `task_id`). H3 takes 4–15 s, and 2K isn't offered on Lite [M3].
- **Free tier:** none found on the pricing page.

### 2.11 Kling direct

Prices [K1]:
- **Video:** list price is $0.14 per Unit. **Kling 3.0 is $0.084/s at 720p without audio** and $0.112/s at 1080p. Kling 3.0 Turbo is $0.112/s at 720p with audio.
- **Older models:** the page lists V2.1 and V2.5 turbo as supported, **but doesn't price them**.
- **Images:** $0.0035 per Unit.
  - Kling Image 2.1: $0.014 for text-to-image, $0.028 for image-to-image.
  - Kling Image 3.0 and O1: $0.028. "Multi-image reference generation" is supported. The maximum count is *unverified*.

Billing is by **prepaid resource packages that expire, with no carry-over**. Pack sizes and minimum purchase are rendered client-side, so they're *unverified*. There's no free tier.

### 2.12 Hugging Face Inference Providers (checked as a "free" candidate)

Free users get **no monthly credits**. PRO users get $2 a month [HF1]. It's not a free route.

### 2.13 Trial credits that make clips free for a while

None of these renew:

| Provider | Credit |
| --- | --- |
| BytePlus | 2M Seedance tokens, ≈19 clips of 5 s at 720p, plus 200 Seedream images [BP3] |
| Runware | $2 with a business email, ≈19 Seedance Pro Fast clips [R1] |
| Alibaba Singapore | 30 s of `wan3.0-video` plus 50 s of `wan2.1` [A1] |

## 3. Cost per video

Setup A is 7 plain stills plus 3 Character stills with 2 references each. Setup B is A plus 3 Motion Clips of 5 s at 720p or 768p. Prices are as of 2026-12-06. "≈" marks an interpolated or derived number.

| Route | Stills used | A | Clip model | B |
| --- | --- | --- | --- | --- |
| **fal today** (current code) | FLUX1.1 [pro] ×7, Kontext max multi ×3 | **$0.80** | Kling 2.1 Std ($0.28) | **$1.64** |
| fal, model swap only | FLUX.2 [dev] ×7, Seedream 4.5 edit ×3 | $0.29 | Seedance 1.0 Pro Fast 720p (≈$0.108) | $0.61 |
| fal, cheapest | Z-Image Turbo ×7, Seedream 4 edit ×3 | $0.16 | Seedance 1.0 Pro Fast | $0.48 |
| **Runware** | **Seedream 5.5 ×10** (+6 refs × $0.008) | **$0.25** | **Seedance 1.0 Pro Fast** ($0.103) | **$0.56** |
| Runware, cheaper | Seedream 5.0 Flash ×10 | $0.19 | Seedance 1.0 Pro Fast | $0.50 |
| BytePlus direct | Seedream 5.0 Flash ×10 (inputs free) | $0.18 | Seedance 1.0 Pro Fast online ($0.10); offline $0.05 | $0.49; offline $0.33 |
| Alibaba (Singapore) | Z-Image Turbo ×7, Wan2.7-image ×3 | $0.20 | Wan2.6-i2v-flash silent 720p ($0.125) | $0.57 |
| DeepInfra | FLUX-1-schnell ×7, Seedream-4 ×3 | $0.15 | p-video ($0.10) | $0.45 |
| Replicate | FLUX.2 klein 4B ×10 (+6 refs) | ≈$0.03 | H3-Lite 768p, on sale ($0.10) | $0.33 (sale ends 2026-12-31) |
| MiniMax direct | H3-Image 1K ×7, edit ×3 | $0.23 | H3-Lite 768p ($0.20) | $0.83 |
| Kling direct | Image 2.1 ×7, Image 3.0 ×3 | $0.18 | Kling 3.0 720p silent ($0.42) | $1.44 |
| Gemini | Nano Banana 2.1 1K ×10 (batch: $0.17) | $0.35 | Omni Flash 720p ($0.35) | $1.40 |
| Cloudflare, paid past free | FLUX.2 klein 4B ×10 (+6 refs) | ≈$0.036 | — (no video) | — |
| **(C) Cheapest "free" route** | **Cloudflare free Neurons, klein 4B ×10** | **$0 for ≈3 videos a day**, then ≈$0.036 | Trial credits (§2.13), then Seedance Pro Fast | **$0 while trial credits last**, then ≈$0.31 for the 3 clips (≈$0.35 once the stills pass the daily allowance) |

Read with care:
- The Replicate and Cloudflare klein 4B rows are cheapest, but **FLUX.2 [klein] 4B ranks below today's default** (Elo 838 against 871) and well below Seedream 5.5 (1133) [AA1].
- No arena score was found for Seedream 5.0 Flash or Seedance 1.0 Pro Fast. The image-to-video board now ranks models with audio, and these two aren't on it [AA2]. Their quality for our use is *unverified*.
- For setup C, the Cloudflare tile count, the klein request fields and the output size limits need a live check.

## 4. Recommendation

**Paid: add a Runware adapter and make Seedream 5.5 plus Seedance 1.0 Pro Fast the defaults.**

It beats the cheapest-per-row options for these reasons:
- **Seedream 5.5** costs $0.02 a still plus $0.008 a reference. It scores higher than anything the app uses today (Elo 1133) and takes up to 10 references. So the separate Character-still model (Kontext max multi, $0.08) goes away, and one model makes every still.
- **Seedance 1.0 Pro Fast at 720p** costs $0.103 per 5 s, against $0.28 for Kling 2.1 Std.
- That's **−69% on Setup A ($0.80 → $0.25) and −66% on Setup B ($1.64 → $0.56)**.
- **One key and one REST endpoint** cover every model in §2.1, so a Niche can still choose its model: Seedream 5.0 Flash, Z-Image Turbo, FLUX.2 klein, H3-Lite, Hailuo 2.3 Fast, Veo 3.1 Lite and others.
- `includeCost` returns the real charge, so the adapters can stop pricing from a hand-kept table. fal's Kling price has already drifted away from ours.
- BytePlus ModelArk has the same list prices direct, plus 200 free images and 2M free video tokens. It's a fine second choice. But it needs a ByteDance account, and its images and video use two different API styles.

**Stopgap with no new code: change fal model ids and prices in the two `MODELS` tables** (§1). That gives A $0.29 and B $0.61. Fix Kling 2.1 Std to $0.056/s while you're there.

**Free: Cloudflare Workers AI with FLUX.2 [klein] 4B.** It's about 3 Animated-Still videos a day at $0, then ≈$0.036 a video. Its quality is lower than today's. Treat it as an "economy" option for a Niche, not the default. Motion Clips have no lasting free source. Use the trial credits in §2.13, then pay ≈$0.10 a clip.

### What the app would need

1. **`Provider::Runware`** in `crates/providers/src/keys.rs`, plus a key field on the Settings page. The key is used as `Authorization: Bearer <key>` [R3]. For Cloudflare, add `Provider::Cloudflare` with an **account id plus an API token**, the same pattern as Azure Speech's key-plus-region.
2. **`RunwareImages`** (`ImageGenerator`):
   - The task is `taskType: "imageInference"`, with `model`, `positivePrompt`, `width`/`height` (Seedream takes 256–16383; FLUX.2 klein needs multiples of 16, so ask for 1088×1920 and crop) and `inputs.referenceImages` (data URIs are accepted) [R3].
   - With `includeCost: true`, `Billed` takes the returned cost.
   - `quote()` still needs a small table for the pre-run estimate.
3. **`RunwareVideos`** (`VideoGenerator`):
   - The task is `taskType: "videoInference"` with `inputs.frameImages` set to the Scene still, `duration` and `resolution: "720p"`.
   - `longest_clip` is 12 s for Seedance 1.0 Pro Fast and 15 s for H3-Lite.
4. **Async polling.** Send `deliveryMethod: "async"`, then poll a `getResponse` task until it's done [R4]. That has the same shape as the fal queue loop in `crate::fal`, so reuse its backoff and timeout. Runware's own sample runs took 31–46 s for a Seedance 1.0 Pro Fast clip and 20–39 s for a Seedream 5.5 still [R3]. Polling every few seconds with the current timeouts is enough.
5. **The Character still path** (`fal.rs::model_for`) is now hard-wired to Kontext max multi. With Seedream, the Niche's own model takes the references. So the rule becomes "this model supports references", not "switch models".
6. **Cloudflare free route** (optional): a synchronous `CloudflareImages` adapter that decodes the base64 image. Add a daily Neuron counter so the app stops at 10,000 instead of failing at 00:00 UTC. It needs no polling.

## 5. Left unverified

- Cloudflare: does a partial 512×512 tile round up? What are the multipart field names and limits for klein-4b and -9b, including max references and max size? What's flux-1-schnell's fixed output size? Is 9B output allowed for commercial use?
- Runware: interpolated compute prices for FLUX schnell, klein and Z-Image at 1080×1920. Whether Seedream 5.0 Flash charges for input images (BytePlus doesn't).
- Replicate `minimax/h3-lite` price after the year-end sale. Max references for `flux-2-klein-4b`.
- BytePlus: offline (batch) Seedance latency. The exact per-model free quota in the console catalog.
- Kling direct: prices for V2.1 and V2.5-turbo, and the minimum resource pack.
- Together: per-second video rates.
- Pollinations: commercial terms.
- Quality of Seedream 5.0 Flash and Seedance 1.0 Pro Fast for Indonesian faceless content. There's no arena score, so try a few Scenes.
- CPU self-hosting times on the 4-core VPS.

## Sources

All fetched 2026-12-06.

- [F1] fal pricing, https://fal.ai/pricing and https://fal.ai/pricing.md (prepaid credits, no free tier listed; Nano Banana $0.0398)
- [F2] https://fal.ai/models/fal-ai/flux/schnell ($0.003/MP)
- [F3] https://fal.ai/models/fal-ai/flux-pro/v1.1 ($0.04/MP)
- [F4] https://fal.ai/models/fal-ai/flux-pro/kontext/max/multi ($0.08/image)
- [F5] https://fal.ai/models/fal-ai/flux-2 ($0.012/MP)
- [F6] https://fal.ai/models/fal-ai/flux-2/edit/llms.txt ($0.012/MP in+out, max 4 images)
- [F7] https://fal.ai/models/fal-ai/bytedance/seedream/v4.5/edit/llms.txt ($0.04, up to 10 inputs)
- [F8] https://fal.ai/models/fal-ai/z-image/turbo ($0.005/MP)
- [F9] https://fal.ai/models/fal-ai/flux-2-flex ($0.05/MP; 1920×1080 = 2 MP)
- [F10] https://fal.ai/models/fal-ai/flux-2/klein/4b and https://fal.ai/models/fal-ai/flux-2/klein/4b/edit/llms.txt
- [F11] https://fal.ai/models/fal-ai/qwen-image and https://fal.ai/models/fal-ai/qwen-image-edit-plus
- [F12] https://fal.ai/models/fal-ai/kling-video/v2.1/standard/image-to-video/llms.txt ($0.28 per 5 s, +$0.056/s; 5 or 10 s)
- [F13] https://fal.ai/models/fal-ai/bytedance/seedream/v4/text-to-image and https://fal.ai/models/fal-ai/bytedance/seedream/v4/edit ($0.03)
- [F14] https://fal.ai/models/fal-ai/bytedance/seedance/v1/pro/fast/image-to-video/llms.txt ($1/M tokens; 1080p 5 s ≈ $0.243)
- [F15] https://fal.ai/models/alibaba/qwen-image-3/text-to-image
- [F16] https://fal.ai/models/fal-ai/nano-banana-2/edit
- [F17] https://fal.ai/models/blackforestlabs/flux-3/edit-image and https://fal.ai/models/blackforestlabs/flux-3/text-to-image
- [F18] https://fal.ai/models/fal-ai/minimax/hailuo-02/standard/image-to-video/llms.txt
- [F19] https://fal.ai/models/fal-ai/kling-video/v2.5-turbo/standard/image-to-video/llms.txt
- [F20] https://fal.ai/models/minimax/h3-max-turbo/image-to-video/llms.txt (promo dates; standard from 2026-11-16)
- [F21] https://fal.ai/models/minimax/h3/image-to-video
- [F22] https://fal.ai/models/fal-ai/wan/v2.2-a14b/image-to-video
- [F23] https://fal.ai/models/fal-ai/ltx-video-13b-distilled/image-to-video
- [F24] https://fal.ai/models/fal-ai/pixverse/v6/image-to-video
- [F25] https://fal.ai/models/fal-ai/veo3.1/fast/image-to-video
- [F26] https://fal.ai/models/bytedance/seedance-2.0/fast/image-to-video/llms.txt
- [F27] https://fal.ai/models/alibaba/wan-3.0-prime/image-to-video
- [F28] https://fal.ai/models/fal-ai/kling-video/v2.1/pro/image-to-video/llms.txt ($0.49 per 5 s, +$0.098/s; 5 or 10 s)
- [R1] Runware pricing and FAQ, https://runware.ai/pricing (categories image and video, pages 1–5; "$2 in free credits" with business email)
- [R2] Runware pricing docs, https://runware.ai/docs/models-api/pricing (`/docs/models/<model>/schema.json`, `info["x-pricing"]`)
- [R3] Runware model schemas, `https://runware.ai/docs/models/<id>/schema.json` for `bfl-flux-1-schnell`, `bfl-flux-2-klein-4b`, `bfl-flux-2-klein-9b`, `alibaba-z-image-turbo`, `bytedance-seedream-4-0`, `-4-5`, `-5-0-flash`, `-5-5`, `bytedance-seedance-1-0-pro-fast`, `bytedance-seedance-2-0-mini`, `minimax-h3-lite`, `minimax-h3-max-turbo`, `minimax-hailuo-02`, `minimax-hailuo-2-3-fast`, `klingai-2-5-turbo-standard`, `google-veo-3-1-lite`, `google-gemini-omni-flash-1-2`, `alibaba-wan3-0` (rates, measured runs, example latencies, `referenceImages`/`frameImages` limits, `duration`, `deliveryMethod`, `includeCost`, bearer auth, server `https://api.runware.ai/v1`)
- [R4] Runware task polling, https://runware.ai/docs/platform/task-polling
- [BP1] BytePlus ModelArk pricing, https://docs.byteplus.com/en/docs/ModelArk/1544106 (video token prices, Seedance 1.0 Pro Fast table, Seedream image prices)
- [BP2] BytePlus free inference quota, https://docs.byteplus.com/en/docs/modelark/free-inference-quota
- [BP3] BytePlus ModelArk product page, https://www.byteplus.com/en/product/modelark (site strings: "Free trial of 200 images" for Seedream, "Free trial of 2m tokens" for Seedance, "Free 500K tokens per model")
- [BP4] BytePlus image generation API, https://docs.byteplus.com/en/docs/ModelArk/1541523 (`POST …/api/v3/images/generations`; reference limits 10/14), and the video generation task API pages in the same nav
- [RE1] Replicate pricing, https://replicate.com/pricing
- [RE2] Replicate billing, https://replicate.com/docs/topics/billing.md (free limits)
- [RE3] Replicate create a prediction, https://replicate.com/docs/topics/predictions/create-a-prediction.md (`Prefer: wait`, polling, webhooks)
- [RE4] Replicate model pages (embedded billing tiers and input schema): https://replicate.com/black-forest-labs/flux-2-klein-4b, /black-forest-labs/flux-2-dev, /bytedance/seedream-4, /bytedance/seedream-4.5, /google/nano-banana, /qwen/qwen-image, /flux-kontext-apps/multi-image-kontext-max, /minimax/h3-lite, /minimax/hailuo-02, /bytedance/seedance-1-pro-fast, /bytedance/seedance-1-lite, /wan-video/wan-2.2-i2v-fast, /kwaivgi/kling-v2.5-turbo-pro
- [T1] Together AI serverless models, https://docs.together.ai/docs/serverless/models.md (image and video tables; "requires a positive credit balance")
- [T2] Together AI pricing, https://www.together.ai/pricing
- [G1] Gemini Developer API pricing, https://ai.google.dev/gemini-api/docs/pricing.md.txt (Nano Banana 2.1, 3.1 Flash Image, Flash Lite Image, 2.5 Flash Image, Omni 1.2 Flash; free tier "Not available")
- [G2] Gemini API video generation, https://ai.google.dev/gemini-api/docs/video.md.txt (Veo 3.1 Preview shut down 2026-10-22; Omni Flash 3–15 s)
- [G3] Gemini Nano Banana 2.1 model page, https://ai.google.dev/gemini-api/docs/models/gemini-nano-banana-2.1.md.txt (up to 14 refs, 4 characters)
- [D1] DeepInfra pricing, https://deepinfra.com/pricing (Flux formulas, billing)
- [D2] DeepInfra text-to-image and text-to-video lists, https://deepinfra.com/models/text-to-image, https://deepinfra.com/models/text-to-video
- [D3] DeepInfra FLUX-2-klein-4b API page, https://deepinfra.com/black-forest-labs/FLUX-2-klein-4b/api
- [D4] DeepInfra FastWan2.2-TI2V-5B, https://deepinfra.com/FastVideo/FastWan2.2-TI2V-5B-FullAttn-Diffusers
- [C1] Cloudflare Workers AI pricing, https://developers.cloudflare.com/workers-ai/platform/pricing/index.md (10,000 Neurons/day, $0.011/1k, image model rates; page dateModified 2026-11-18)
- [C2] Workers AI flux-1-schnell, https://developers.cloudflare.com/workers-ai/models/flux-1-schnell/index.md
- [C3] Workers AI flux-2-klein-4b, https://developers.cloudflare.com/workers-ai/models/flux-2-klein-4b/ and its schema-input.json (multipart only)
- [C4] Workers AI flux-2-klein-9b, https://developers.cloudflare.com/workers-ai/models/flux-2-klein-9b/index.md
- [C5] Workers AI limits, https://developers.cloudflare.com/workers-ai/platform/limits/index.md
- [A1] Alibaba Cloud Model Studio model pricing, https://www.alibabacloud.com/help/en/model-studio/model-pricing (Singapore free quotas, image and video prices)
- [A2] Wan image-to-video (first frame) API reference, https://www.alibabacloud.com/help/en/model-studio/image-to-video-api-reference (`X-DashScope-Async`, duration [2, 15], `audio=false`)
- [M1] MiniMax pricing, https://platform.minimax.io/docs/guides/pricing (video, legacy Hailuo, image examples)
- [M2] MiniMax docs index, https://platform.minimax.io/docs/llms.txt (Image Edit 1–16 refs; video task create/query)
- [M3] MiniMax Create Video Generation Task (V2), https://platform.minimax.io/docs/api-reference/video-generation-v2-create.md
- [K1] Kling API pricing, https://kling.ai/dev/pricing (embedded English price tables; Unit = $0.14 video / $0.0035 image; package rules)
- [PO1] Pollinations API docs, https://raw.githubusercontent.com/pollinations/pollinations/main/APIDOCS.md
- [PO2] Pollinations model list with pricing, https://gen.pollinations.ai/image/models
- [PO3] Pollinations quest catalog, https://gen.pollinations.ai/quests/catalog
- [PO4] Live calls 2026-12-06: `https://gen.pollinations.ai/image/<prompt>?model=flux&width=1080&height=1920` returned 401 without a key; `https://image.pollinations.ai/prompt/<prompt>?width=1080&height=1920` returned a 576×1024 JPEG tagged `sana`
- [HF1] Hugging Face Inference Providers pricing, https://huggingface.co/docs/inference-providers/pricing.md
- [H1–H4] Hugging Face model cards via `https://huggingface.co/api/models/<id>`: [H1] black-forest-labs/FLUX.1-schnell apache-2.0; [H2] FLUX.2-klein-4B apache-2.0, [H2b] FLUX.2-klein-9B flux-non-commercial-license; [H3] Tongyi-MAI/Z-Image-Turbo apache-2.0; [H4] Wan-AI/Wan2.2-TI2V-5B apache-2.0
- [AA1] Artificial Analysis text-to-image arena, https://artificialanalysis.ai/text-to-image/arena/leaderboard-text (AA-Image-T2I v2.1 Elo; FLUX.2 [dev] fixed at 1000)
- [AA2] Artificial Analysis image-to-video leaderboard, https://artificialanalysis.ai/video/leaderboard/image-to-video (AA-Video-I2V v2.1, with audio; Kling 3.0 1080p Pro fixed at 1000)
