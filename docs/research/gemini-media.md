# Gemini API for stills and Motion Clips (Nano Banana 2, Omni Flash)

Research note, read 2026-12-06 from Google's own docs at `aistudio.google.com/docs` (the `ai.google.dev/gemini-api/docs` URLs redirect there). Nothing was run against a paid key. Items marked *unverified* must be checked by the adapter ticket before they go into code.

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
- `image_size` is `0.5K`, `1K` (default), `2K` or `4K`, uppercase ("Lowercase parameters (e.g., 1k) will be rejected"). 0.5K exists only on `gemini-3.1-flash-image`.
- *Unverified*: `9:16` in the aspect-ratio list. The examples show 1:1, 5:4 and 16:9, and the model page adds 1:4, 4:1, 1:8 and 8:1. Check the full list on the image-generation page.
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
- Response: `steps[].content[]` with `type: "video"`, `mime_type: "video/mp4"` and base64 `data`. *Unverified*: videos over 4 MB may come back as `delivery: "uri"` instead, fetched with `GET /v1beta/files/{id}` until ACTIVE and then `.../files/{id}:download?alt=media`. The adapter must handle both.
- Rate limits: Free "Not supported"; Tier 1 is 8 RPM and 40 RPD.

### Key check and errors [E1, K1]

- No documented free call was found for checking a key. *Unverified*: `GET /v1beta/models` with the key header. An invalid key is HTTP 401 ("The API key is missing, invalid, or expired"), body `{"error": {"code", "message"}}`.
- New keys from 2026-05-28 are "auth keys"; "The Gemini API rejects requests from unrestricted standard keys."
- Out of credit: prepaid balance at $0 gives **402** `payment_required` ("Your Prepay credit balance is depleted"). A spend cap gives **429** `RESOURCE_EXHAUSTED`. A billing account's monthly tier cap pauses service until the next cycle (no code given). A daily quota is 429 `quota_exceeded`; a per-minute limit is 429 `rate_limit_exceeded`. The docs mix snake_case codes and `RESOURCE_EXHAUSTED`, so match both. A free-tier key calling a paid-only model gets a 429 with no specific code.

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
- [A1] https://antigravity.google/terms
- [AL1] https://www.alibabacloud.com/help/en/model-studio/token-plan-permissions-and-usage
