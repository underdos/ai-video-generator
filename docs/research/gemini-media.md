# Gemini API for stills and Motion Clips (Nano Banana 2, Omni Flash)

Research note, read 2026-12-06 from Google's own docs at `aistudio.google.com/docs` (the `ai.google.dev/gemini-api/docs` URLs redirect there). Nothing was run against a paid key. Items marked *unverified* must be checked by the adapter ticket before they go into code. Ticket #58 (Nano Banana 2 adapter) re-read the docs on 2026-12-06 and settled the image items; see "Verified for the image adapter (#58)" below. Ticket #60 (Omni Flash adapter) settled the video items the same day; see "Verified for the video adapter (#60)". The live check (#62) confirms them against a real key.

## Why Google

The Operator subscribes to Google AI Pro. Through the Google Developer Program, that plan gives **"$10 GenAI and Cloud monthly credit"** ("$10 per user per month with Google AI Pro", "Start building in AI Studio, Gemini platform or any Google product") [D1]. Paid-tier Gemini API calls are the only part of AI Pro that a server can use. Flow credits (1,000 a month, plus 50 a day) and the Gemini app have no API [D2].

Billing caveats [B1]:
- "Prepay users must first purchase Prepaid credits before any eligible Google Cloud credits" are applied. Eligible credits are then consumed before prepaid funds. *Unverified*: whether the Developer Program credit counts as "eligible", and the minimum prepaid purchase.
- The $300 Google Cloud welcome credit cannot be used for the Gemini API.

## Models

| Use | Model id | Price (paid tier, Standard) | Free tier |
|---|---|---|---|
| Stills and Character stills | `gemini-3.1-flash-image` (Nano Banana 2) | 0.5K $0.045, 1K $0.067, 2K $0.101, 4K $0.151 per image [P1] | Not available |
| Motion Clips | `gemini-omni-1.2-flash` (Omni Flash) | 360p $0.023/s, 720p ≈$0.07/s, 1080p $0.104/s, 4K $0.209/s [P1] (*summary, not verbatim*) | Not available |

`gemini-omni-1.1-flash` is deprecated and routes to 1.2 from 2026-12-03. Veo was shut down in the Gemini API on 2026-10-22.

Per video (10 stills, 3 with Characters, plus 3 Motion Clips of 5 s for setup B):

| | A (stills only) | B (A + 3 clips) |
|---|---|---|
| Nano Banana 2 at 1K + Omni 360p | $0.67 | $1.02 |
| Nano Banana 2 at 0.5K + Omni 360p | $0.45 | $0.80 |
| Nano Banana 2 at 1K + Omni 720p | $0.67 | $1.72 |

So the $10 monthly credit covers about 15 Animated-Still videos at 1K, or about 22 at 0.5K. Past the credit, Google costs more than fal with the cheaper models ($0.29 / $0.61, see `image-video-providers.md`).

## API

Both models use the **Interactions** endpoint, authenticated with the `x-goog-api-key` header [I1, V1]:

```
POST https://generativelanguage.googleapis.com/v1beta/interactions
x-goog-api-key: $KEY
Content-Type: application/json
Api-Revision: 2026-05-20
```

### Stills [I1, M1]

```json
{
  "model": "gemini-3.1-flash-image",
  "input": [
    {"type": "text", "text": "<styled prompt>"},
    {"type": "image", "mime_type": "image/png", "data": "<base64 reference>"}
  ],
  "response_format": {"type": "image", "aspect_ratio": "9:16", "image_size": "1K"}
}
```

- Reference images are extra `image` parts. Limits: "Up to 4 images of characters to maintain character consistency", up to 10 of objects, 14 in total. Inline data is capped at about 14 MB raw (20 MB request body).
- `image_size` is `512`, `1K` (default), `2K` or `4K`, uppercase ("Lowercase parameters (e.g., 1k) will be rejected"). The smallest size is called 0.5K in the docs, but the API takes it only as `512`. In prod on 2026-12-07, `0.5K` was rejected with "400 Bad Request: The value '0.5K' is not supported for 'response_format.image_size'. Supported values: '512', '1K', '2K', '4K'." The model id keeps `@0.5K`, and the adapter sends `512`. 512 exists only on `gemini-3.1-flash-image`.
- `9:16` is accepted (verified by #58, see below). At 9:16, 0.5K is 384×688 and 1K is 768×1376.
- Response: a `steps` array; the step with `type: "model_output"` holds a content block with `type: "image"` and base64 `data`.

### Motion Clips [V1]

```json
{
  "model": "gemini-omni-1.2-flash",
  "input": [
    {"type": "image", "mime_type": "image/png", "data": "<base64 first frame>"},
    {"type": "text", "text": "<styled prompt>"}
  ],
  "response_format": {"type": "video", "aspect_ratio": "9:16", "duration": "5s", "resolution": "360p"}
}
```

- Image-to-video: the first frame is an `image` part before the text ("You can provide a reference image with your text prompt").
- `aspect_ratio`: "9:16" or "16:9" (default 16:9).
- `duration`: "any whole second from 3 to 15 seconds", default 10s. Over 15 s is an invalid-argument error. So a clip can be asked for at exactly the Scene's length, rounded up, with a minimum of 3 s.
- `resolution`: 360p, 720p (default), 1080p (upscaled), 4k (upscaled).
- The model always generates audio. The Compositor discards it, as it does for fal clips.
- Response: `steps[].content[]` with `type: "video"`, `mime_type: "video/mp4"` and base64 `data`. `uri` delivery has to be asked for (`response_format.delivery: "uri"`); see #60's findings below.
- Rate limits: Free "Not supported"; Tier 1 is 8 RPM and 40 RPD.

### Key check and errors [E1, K1]

- Key check: `GET /v1beta/models` (models.list), see #58's findings below. An invalid key is HTTP 401 ("The API key is missing, invalid, or expired"), body `{"error": {"code", "message"}}`.
- New keys from 2026-05-28 are "auth keys"; "The Gemini API rejects requests from unrestricted standard keys."
- Out of credit: prepaid balance at $0 gives **402** `payment_required` ("Your Prepay credit balance is depleted"). A spend cap gives **429** `RESOURCE_EXHAUSTED`. A billing account's monthly tier cap pauses service until the next cycle (no code given). A daily quota is 429 `quota_exceeded`; a per-minute limit is 429 `rate_limit_exceeded`. The docs mix snake_case codes and `RESOURCE_EXHAUSTED`, so match both. A free-tier key calling a paid-only model gets a 429 with no specific code; its message names the Free Tier and `limit: 0` (see Errors).

## Verified for the image adapter (#58)

Re-read on 2026-12-06 from [I1], [M1], [IA1], [E1], [K1], [ML1], [R1] and [B1]. What the adapter (`providers::image::GoogleImages`, `providers::google`) does with each:

- **9:16.** The image-generation page's aspect-ratio table lists 1:1, 1:4, 1:8, 2:3, 3:2, 3:4, 4:1, 4:3, 4:5, 5:4, 8:1, **9:16**, 16:9 and 21:9 ("Gemini Nano Banana 2.1 and Gemini 3.1 Flash Image add 1:4, 4:1, 1:8, and 8:1"). Its resolution table gives 9:16 as 384×688 at 0.5K ("512px (0.5K) (Gemini 3.1 Flash Image only)") and 768×1376 at 1K. The table was read through a page summary, not copied verbatim. The adapter sends `aspect_ratio` from the frame (`9:16`, or `16:9` for a horizontal Niche). Stills come back smaller than 1080×1920, and the Compositor scales them up like any other still.
- **Request.** Image settings go in `response_format: {type: "image", aspect_ratio, image_size}`, an object (some Python and JS examples pass a one-element list). `generation_config` holds only `thinking_level`. Input parts are `{"type": "text", "text"}` and `{"type": "image", "mime_type", "data"}`. The image examples send `Api-Revision: 2026-05-20`; the Interactions overview's example doesn't, and the docs don't say it is required. The adapter sends it to pin the shape. `response_format.mime_type` exists (an example asks for `image/jpeg`), but the default output format isn't stated. The adapter doesn't ask for one; it reads the block's `mime_type`, or sniffs the bytes when that is missing.
- **References.** "Up to 4 images of characters to maintain character consistency", 10 of objects, 14 in total. The adapter sends the first 4 Character References after the text part, in order. Inline input is capped at about 14 MB raw (20 MB body). That figure is from a CLI note, the only limit given.
- **Response.** *Still unverified:* the docs give no verbatim response JSON, only the SDK path: `interaction.steps`, then `step.type == "model_output"`, then `step.content[]` with `type == "image"` and base64 `data`. Thought steps carry draft images in `step.summary` and are skipped. "The `interactions.create` response only returns model-generated steps." Generated images are only ever shown inline; nothing mentions a URI for images. The adapter's recorded bodies follow that path, so #62 should record a real one.
- **Key check.** models.list is `GET https://generativelanguage.googleapis.com/v1beta/models` [ML1]. Its only example passes `?key=`; the API-key page uses the `x-goog-api-key` header for other calls. The docs don't say whether models.list is billed. It generates nothing, so it is treated as free. The adapter sends `GET /v1beta/models?pageSize=1` with the header, so the key stays out of URLs and logs. 401 `authentication` ("The API key is missing, invalid, or expired.") and 403 `permission_denied` are Rejected. 5xx, 429 and timeouts are Unavailable. *Still unverified:* which status an unrestricted standard key gets ("The Gemini API rejects requests from unrestricted standard keys", no code given).
- **Errors.** The error page's format is `{"error": {"code": "<snake_case>", "message"}}`, with no `status` or `details`. Codes: 402 `payment_required` ("Your Prepay credit balance is depleted." "Don't retry: the request won't succeed until credits are added."), 429 `rate_limit_exceeded` (per minute or second), 429 `quota_exceeded` (daily). The spend-based limit appears only in prose on the rate-limits page: "the API returns a `429 RESOURCE_EXHAUSTED` error". A billing account's monthly tier cap "pauses service ... until the start of the next billing cycle", and no status is given. The adapter's mapping, all in `providers::google`:
  - 402, or `payment_required`, is out of credit (fatal).
  - A 429 is out of credit (fatal) only when its `error.message` says spend cap, billing, prepay or credit (any case). `RESOURCE_EXHAUSTED` alone doesn't count: Google's standard error format (`{"error": {"code": 429, "message", "status": "RESOURCE_EXHAUSTED"}}`) reports every 429 that way, rate limits included (code review of spec #54, 2026-12-06).
  - A 429 whose `error.message` says "free tier" or "limit: 0" (any case) is out of credit (fatal) too (spec #64, US 22). The Free Tier has 0 quota for every image and video model (AI Studio rate-limit page, 2026-12-07), so a retry never succeeds until the Operator upgrades the tier. The message passed on is Google's, followed by " Upgrade tier Google (perlu billing aktif)." when Google's message already names `https://ai.dev/rate-limit`, or by " Upgrade tier Google di https://ai.dev/rate-limit (perlu billing aktif)." when it doesn't. The refusal recorded in production on 2026-12-07 (fixture `recorded/google/free_tier.json`): "429 Too Many Requests: Rate limit exceeded for model gemini-3.1-flash-image (limit: 0 requests per day on Free Tier). Please upgrade your tier at https://ai.dev/rate-limit". Before this rule it was retried as a rate limit, for ever.
  - Every other 429 (`rate_limit_exceeded`, `quota_exceeded`, a plain `RESOURCE_EXHAUSTED`) and 5xx are retryable.
  - 400, 401 and 403 are fatal.
  - Failed requests are not billed ("request still counts against quota", tokens "Not billed").
- **Model.** The image-generation page now says "Recommended for all new projects to use Nano Banana 2.1" (`gemini-nano-banana-2.1`) and calls `gemini-3.1-flash-image` the "previous-generation high-efficiency workhorse model". The adapter stays on `gemini-3.1-flash-image` as the spec says, because 0.5K exists only there. Prices are unchanged from [P1]: 0.5K $0.045 ("747 tokens"), 1K $0.067.

## Verified for the video adapter (#60)

Re-read on 2026-12-06 from [V1], [IA1], [IR1], [F1], [FR1] and [P1]. Neither page shows a last-updated date. The Omni and pricing pages were partly read through a page summary; items from a summary are marked. What the adapter (`providers::video::GoogleVideo`, with `providers::google`) does with each:

- **Model.** "Effective December 3, 2026, all API requests to `gemini-omni-1.1-flash` automatically route to `gemini-omni-1.2-flash`". The adapter sends `gemini-omni-1.2-flash` and refuses anything else.
- **Request.** Image-to-video puts the image part first, then the text ("Put your image first for single-image prompts"). The image part is `{"type": "image", "data": <base64>, "mime_type": ...}`. `generation_config.video_config.task: "image_to_video"` exists, but the page says "Always try natural-language prompting without `task` first", so the adapter leaves it out. The Interactions reference types `response_format` as "`ResponseFormat` or `ResponseFormat` `array`". The adapter sends one object, as the video examples do.
- **`response_format` fields.** `type: "video"`. `aspect_ratio` is "9:16" or "16:9" ("Landscape (16:9) is the default"), taken from the frame. `duration` is `"3s" to "15s" (default: "10s")`, and over 15 s is an invalid-argument error. (First/last-frame interpolation and extension are limited to 3–10 s; we use neither.) The adapter asks for the requested length rounded up to a whole second, clamped to 3–15 s. `resolution` is "360p", "720p", "1080p" or "4k", and "The default resolution is 720p". The adapter always names 360p or 720p.
- **Response (inline).** Verbatim from the video page: `"steps": [ ..., { "type": "model_output", "content": [ { "type": "video", "mime_type": "video/mp4", "data": "AAAAIGZ0eXBpc29t..." } ] } ], "id": "v1_...", "status": "completed", "model": "gemini-omni-1.2-flash", "object": "interaction"`. "The convenience field `interaction.output_video` is SDK-only." The call is synchronous: the create response holds the clip. The docs give no generation time, so the adapter allows 10 minutes per call.
- **Inline or `uri`.** Inline base64 is the default. URI delivery happens only when asked for: "Use the `delivery="uri"` parameter in `response_format` to retrieve generated videos that are larger than 4MB." The best-practices list says "For videos larger than 4MB (>720p when available), use `delivery="uri"`" and "Service-hosted URI delivery requires `store=true`". The overview says the default is already `store=true`. The adapter asks 360p clips inline. A 360p clip of up to 15 s should stay under 4 MB, but no bitrate is documented. It asks 720p clips with `delivery: "uri"` and `store: true`, because a 15 s 720p clip may pass 4 MB. It reads whichever form comes back.
- **`uri` form.** The example's `uri` is `https://generativelanguage.googleapis.com/v1beta/files/...:download?alt=media`. The SDK examples disagree on extracting the id (`split("/")[-1]`, `"files/abc-123" -> "abc-123"`, regex `files\/([a-zA-Z0-9]+)`). The adapter takes the segment after `files/`, up to `:` or `?`. "The `uri` field is only guaranteed to be present in the initial creation response", so it is read from there.
- **Files.** files.get is `GET /v1beta/files/{file}`. Its `state` is one of `STATE_UNSPECIFIED`, `PROCESSING` ("cannot be used for inference yet"), `ACTIVE` or `FAILED`, and `error` is a Status. The Omni examples poll every 5 s until `ACTIVE`, then `GET /v1beta/files/$FILE_ID:download?alt=media`. The Files reference lists no download method, so that path comes only from the Omni example. Files are "automatically deleted after 48 hours". The adapter polls every 5 s, for up to 5 minutes, then downloads. It sends both calls to the configured Gemini base with the `x-goog-api-key` header (the docs show both `?key=` and the header), never to the host in the `uri`. `FAILED`, or no `ACTIVE` by the deadline, is retryable. A refusal on these calls goes through the same mapping as the interaction, so 402 is out of credit.
- **Audio.** "The model generates a video with audio based on your text description." Nothing turns it off. The Compositor discards it.
- **Prices** (pricing page, through a summary): 360p $0.023/s ("1,931 tokens per second"), 720p ≈$0.07/s ("5,792 tokens per second of 720p video"). No free, batch or flex price. The adapter bills $0.023 or $0.07 for each second asked for, so a 5 s clip costs $0.115 or $0.35.
- **`Api-Revision`.** No Omni or video example sends it. The shared client sends `2026-05-20` on every interaction, as for images. Not verified for video. #62 should check it.
- *Still unverified:* the real `uri` response and File bodies (field names are from the reference; the test bodies are written from them), the size of real 360p and 720p clips, whether `store: true` is truly needed for URI delivery, and the generation time.

## Not usable

- **Google Antigravity**: its image tool (Nano Banana 2) is internal, for UI mockups only. Its terms forbid "repurposing the Antigravity harness to act as a raw model proxy for an external agent loop or inference backend" [A1].
- **Gemini 4 Hydrogen**: output is text only ("Image generation: not-supported") [M2].
- **Alibaba Model Studio Token Plan** (Wan models): "must not be used for automation scripts, custom application backends" [AL1].

## Sources

- [D1] https://developers.google.com/program/plans-and-pricing
- [D2] https://support.google.com/flow/answer/16526234
- [B1] https://aistudio.google.com/docs/billing
- [P1] https://aistudio.google.com/docs/pricing
- [I1] https://aistudio.google.com/docs/image-generation
- [M1] https://aistudio.google.com/docs/models/gemini-3.1-flash-image
- [M2] https://aistudio.google.com/docs/models/gemini-4-hydrogen
- [V1] https://aistudio.google.com/docs/omni and https://aistudio.google.com/docs/video
- [E1] https://aistudio.google.com/docs/api-errors and https://aistudio.google.com/docs/rate-limits
- [K1] https://aistudio.google.com/docs/api-key
- [IA1] https://aistudio.google.com/docs/interactions
- [ML1] https://aistudio.google.com/api-reference/models/list-models
- [IR1] https://aistudio.google.com/api-reference/interactions-api/create-interaction
- [F1] https://aistudio.google.com/docs/files
- [FR1] the Files API reference (files.get, File resource), linked from [F1]
- [R1] https://aistudio.google.com/docs/rate-limits
- [A1] https://antigravity.google/terms
- [AL1] https://www.alibabacloud.com/help/en/model-studio/token-plan-permissions-and-usage
