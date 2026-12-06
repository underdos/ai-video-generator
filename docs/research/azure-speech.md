# Azure Speech word timings and alignment (spike #44)

Spike for spec #41, ticket #44. Researched 2026-12-06 from primary sources only. There are no Azure or ElevenLabs credentials, so **nothing here has been run against a live service**. Everything marked *unverified* waits for the live check in #43.

Adapters this feeds: `AzureSpeech` (#47) must return `Voiced { audio, duration_ms, words: Vec<WordTiming { word, start_ms, end_ms }> }` (`crates/providers/src/speech.rs`). The new `Aligner` (#50) takes audio plus the Line text and returns `Vec<WordTiming>`. `VoiceCatalog` (`crates/providers/src/voices.rs`) returns `Voice { id, name, description, preview_url }`.

## Decisions

| Question | Answer |
| --- | --- |
| TTS route on F0 | **The Speech WebSocket synthesis protocol** (`wss://{region}.tts.speech.microsoft.com/...`) with `wordBoundaryEnabled`. One connection per Line returns the audio, `WordBoundary` metadata (offset and duration per word) and a `SessionEnd` with the total length. |
| Are its word timings confirmed? | **Partly.** Word-boundary events with offset and duration in ticks are documented for the Speech SDK [L5]. The wire protocol under them is **not** documented on Learn. It comes from the open-source Speech SDK for JavaScript [G1–G6]. Whether id-ID standard voices emit them is unverified. |
| Batch Synthesis API (`wordBoundaryEnabled`) | **Not usable on F0.** The quotas page lists batch synthesis as "Not available for F0" [L3]. Its 400 error list includes using an F0 resource [L1]. The `[nnnn].word.json` shape is documented and is recorded below in case the Operator moves to S0. |
| TTS fallback | Real-time REST `POST {region}.tts.speech.microsoft.com/cognitiveservices/v1` (audio only, documented [L4]), then align with the Aligner. This costs an alignment call per Line and makes Azure voices depend on the ElevenLabs key, so use it only if the WebSocket route fails in #43. |
| Aligner for Recorded Lines | **ElevenLabs Forced Alignment** (`POST /v1/forced-alignment`). It takes audio plus text, lists Indonesian, and returns word `start`/`end` in seconds [E1, E2]. It costs the same as ElevenLabs Speech to Text, $0.20 per audio hour on batch [E3]. If it fails, fall back to the proportional split. |
| Why not Azure STT as the Aligner | On F0, Azure gives only **real-time** STT [P1]. The short-audio REST API documents word timings only inside pronunciation assessment [L6], and pronunciation assessment doesn't support id-ID [L2]. Fast transcription has word timestamps and id-ID, but it isn't offered on F0 [L3, P1]. Every STT route is also a transcription that has to be mapped back to the script. Forced alignment starts from the script. |
| F0 quotas | **0.5 million neural TTS characters a month. 5 audio hours of real-time STT a month**, shared between standard and custom. Batch isn't supported [P1]. Real-time TTS rate: **20 transactions per 60 seconds**, not adjustable [L3]. Real-time STT: **1 concurrent request** [L3]. |
| Documented quota/rate error | REST TTS and the voice list return **HTTP 429** "You exceeded the quota or rate of requests allowed for your resource" [L4]. The SDK source maps **403 Forbidden** to "a free subscription that ran out of quota" [G7]. Which of the two an exhausted monthly F0 quota returns over REST or WebSocket is **unverified**. |
| Voices | id-ID: `id-ID-GadisNeural` (F), `id-ID-ArdiNeural` (M). There are also HD and MAI variants, which F0 can't be shown to use (see Voices). For en-US, use the standard and multilingual `*Neural` voices from the voice-list endpoint. Southeast Asia (`southeastasia`) supports neural TTS, HD voices, real-time and fast transcription [L7]. |

## 1. TTS word timings

### 1a. Batch Synthesis API: documented, but not on F0

- `PUT https://{resource}.cognitiveservices.azure.com/texttospeech/batchsyntheses/{id}?api-version=2024-04-01` with `"properties": {"wordBoundaryEnabled": true}`. Poll `GET` on the same URL until `status` is `Succeeded` or `Failed`. Then download the ZIP from `outputs.result`, which holds `0001.wav`, `summary.json` and `0001.word.json` [L1].
- `0001.word.json` gives per-word `AudioOffset` and `Duration` **in milliseconds**, punctuation included [L1]:

  ```json
  [
    { "Text": "The", "AudioOffset": 50, "Duration": 137 },
    { "Text": "rainbow", "AudioOffset": 200, "Duration": 350 },
    { "Text": ".", "AudioOffset": 1700, "Duration": 100 }
  ]
  ```
- Documented latency: about 50% of outputs within 10–20 s and 95% within 120 s [L1]. That's slow for one Line, against sub-second real-time synthesis.
- **F0:** the quotas table lists the batch synthesis REST limit as "Not available for F0" [L3]. The 400 error list includes "You tried to use a *F0* Speech resource, but the region only supports the *Standard* Speech resource pricing tier" [L1]. The pricing page lists only "Neural 0.5 million characters free per month" for F0 [P1]. **Conclusion:** don't build on it for F0. It's a reasonable S0 route later.

### 1b. WebSocket synthesis: recommended

The Speech SDKs synthesise over a WebSocket and raise a `WordBoundary` event per word. Learn documents the event: it "reports the current word's time offset, in ticks, from the beginning of the output audio" [L5]. The SDK's own doc comment says the duration is "in ticks (100 nanoseconds)" [G4]. It's real-time synthesis, so the F0 real-time limits apply: 20 transactions per 60 s and 64 KB of SSML per turn over WebSocket [L3].

There's no Rust SDK, so the adapter has to speak the protocol itself. Everything below is read from `microsoft/cognitive-services-speech-sdk-js` at commit `3489f3ee8f15a1ef47aac5207a196869a4338a7e` (master, 2026-12-06). **It is not a published API contract.**

**Connect.**
- `wss://{region}.tts.speech.microsoft.com/tts/cognitiveservices/websocket/v1` [G1].
- The path was `/cognitiveservices/websocket/v1` until SDK commit `6820ca47a7` (2025-05-13) changed it [G1h]. *Unverified* which one the service accepts today, so try the new one first.
- Headers: `Ocp-Apim-Subscription-Key: {key}` [G6], and `X-ConnectionId: {32 hex}` [G1].
- A 403 on the upgrade means bad auth or quota [G3].

**Frames.**
- Text frame: header lines `Name: value\r\n`, then `\r\n`, then the body [G5].
- Binary frame: a 2-byte big-endian header length, the header text, then the payload [G5].
- Every message carries `Path`, `X-RequestId` (one 32-hex id per Line), `X-Timestamp` (ISO 8601) and, if there is a body, `Content-Type` [G2].

**Client sends, in order.**
1. `Path: speech.config`, `application/json`: the `context.system` and `context.os` identification block [G3, G8].
2. `Path: synthesis.context`, `application/json` [G3]:

   ```json
   {"synthesis":{"audio":{"outputFormat":"audio-48khz-192kbitrate-mono-mp3",
     "metadataOptions":{"wordBoundaryEnabled":true,"punctuationBoundaryEnabled":false,
       "sentenceBoundaryEnabled":false,"bookmarkEnabled":false,"visemeEnabled":false,
       "sessionEndEnabled":true}},
     "language":{"autoDetection":false}}}
   ```
   The `outputFormat` value is any name from the REST output list [L4]. 48 kHz formats invoke the high-fidelity model, and 24 kHz is the native rate [L4].
3. `Path: ssml`, `application/ssml+xml`: `<speak version='1.0' xml:lang='id-ID'><voice name='id-ID-GadisNeural'>…</voice></speak>`, with the Line text XML-escaped [G3].

**Service sends** [G3].
- `turn.start`.
- `response`, whose `audio.streamId` names the stream.
- Binary `audio` frames: append each payload to the output.
- `audio.metadata`: JSON `{"Metadata":[{"Type":"WordBoundary","Data":{"Offset":…,"Duration":…,"text":{"Text":"…","Length":…,"BoundaryType":"WordBoundary"}}}]}` [G4m].
  - `Type` is one of `WordBoundary`, `SentenceBoundary`, `Bookmark`, `Viseme` or `SessionEnd`.
  - `BoundaryType` is one of `WordBoundary`, `PunctuationBoundary` or `SentenceBoundary` [G4b].
  - The SDK takes the total audio length from `SessionEnd`'s `Data.Offset` [G9].
- `turn.end`: done, close with 1000. The SDK treats close code 1007 as bad request parameters and other non-1000 codes as connection failures [G3].

**Map to `Voiced`.**
- Keep `Type == "WordBoundary"` with `BoundaryType == "WordBoundary"`.
- Set `start_ms = Offset / 10_000` and `end_ms = (Offset + Duration) / 10_000`, using integer division (floor). The SDK samples round with `(ticks + 5000) / 10000` instead [L5]. The examples in section 5 assume floor.
- Set `word = text.Text`.
- Set `duration_ms` from `SessionEnd`, or from the audio itself.
- For the ledger, billable characters are everything in the SSML except the `<speak>` and `<voice>` tags [L8]. Count them against the 0.5M F0 allowance and record $0.

**New dependency:** the workspace has no WebSocket client today. Only `reqwest` with `json` and `rustls-tls` is present. This route needs one, e.g. `tokio-tungstenite` with rustls.

**HD voices and word boundaries.**
- The HD page lists word-boundary support explicitly for **Dragon HD Omni** voices [L9]. Footnote 2 of the voice table says Azure Speech voices support word boundary "just like other Azure Speech voices" [L2].
- The id-ID HD voices are `DragonHDLatestNeural`, not Omni.
- **Unverified** whether they emit word boundaries.

### 1c. Fallback: REST synthesis, then align

- `POST https://{region}.tts.speech.microsoft.com/cognitiveservices/v1` [L4].
- Headers: `Ocp-Apim-Subscription-Key` (accepted alongside Bearer, per the auth section), `Content-Type: application/ssml+xml`, `X-Microsoft-OutputFormat: audio-48khz-192kbitrate-mono-mp3` and `User-Agent` (required, under 255 characters).
- The SSML body is as above. The response body is audio. Audio over 10 minutes is truncated.
- Statuses: 400, 401, 415, **429** "You exceeded the quota or rate of requests allowed for your resource", 502 and 503 [L4].
- Then call the Aligner (section 2) with the audio and the Line text.

## 2. Alignment for Recorded Lines

### ElevenLabs Forced Alignment: recommended

- `POST https://api.elevenlabs.io/v1/forced-alignment`, `multipart/form-data`, header `xi-api-key` [E1, E4].
- Fields:
  - `file`: the audio. "All major audio formats." The API reference says under 1 GB, the capability page says 3 GB and 10 hours.
  - `text`: plain string, no JSON wrapping, no diarization [E1, E2].
- 200 response:
  - `characters[] {text, start, end}` and `words[] {text, start, end, loss}`, with times in **seconds** (double).
  - A top-level `loss`, the average alignment loss.
- The only documented error is 422 `{"detail":[{loc,msg,type}]}` [E1]. The existing `music::refusal` already formats that shape.
- **Languages:** the capability page lists 29 languages, Indonesian among them [E2].
- **Price:** the same rate as the Speech to Text API [E2]. That's $0.20 per audio hour for batch (Scribe v2 or v3), billed per second with no minimum [E3]. A 10-second take costs about $0.00056.
  - *Unverified* whether alignment bills at the batch rate or the realtime rate ($0.22/h).
  - The free plan includes 4.5 hours of Scribe batch [E3]. *Unverified* whether alignment draws on it.
- **Mapping:** `start_ms = round(start * 1000)` and `end_ms = round(end * 1000)`. Keep `words` in order.
  - `loss` can gate a fallback: if it's very high, use the proportional split. The threshold should be set from live takes in #43.
  - *Unverified:* whether `words[].text` keeps the script's punctuation attached ("dunia,") or strips it.

### Azure Speech to Text: what the docs promise for Indonesian

| Route | id-ID | Word timestamps | On F0 | Notes |
| --- | --- | --- | --- | --- |
| Fast transcription `POST {resource}.cognitiveservices.azure.com/speechtotext/transcriptions:transcribe?api-version=2025-10-15` | ✅ [L2] | ✅ `phrases[].words[] {text, offsetMilliseconds, durationMilliseconds}` [L10] | ❌ quotas say "Not applicable" [L3]; F0 pricing lists real-time transcription only [P1] | $0.36 per hour in `southeastasia` on S0 [P2]. Display form only, so "dua puluh" may come back as "20" and must be mapped back to the script. |
| Batch transcription (`wordLevelTimestampsEnabled`) | ✅ [L2] | ✅ [L11] | ❌ "Not available for F0" [L3, P1] | Asynchronous, so too slow per take. |
| Short-audio REST `POST {resource}.cognitiveservices.azure.com/stt/speech/recognition/conversation/cognitiveservices/v1?language=id-ID&format=detailed` | ✅ real-time [L2] | Only with pronunciation assessment (`Words[].Offset/Duration` in ticks) [L6], and pronunciation assessment has no id-ID [L2] | ✅ (real-time) | Up to 60 s of audio. WAV PCM 16 kHz mono or OGG Opus only [L6]. The SDK sends `wordLevelTimestamps=true` on this same path over WebSocket [G10]. Whether REST accepts it is undocumented, so try it in #43. |
| Real-time WebSocket STT with `RequestWordLevelTimestamps` | ✅ | ✅ (SDK feature) [G10] | ✅ 5 h a month, 1 concurrent | A second undocumented protocol to implement (audio streaming). Not worth it while forced alignment exists. |

None of the Azure pages state word-timestamp **accuracy** for Indonesian.

## 3. Free quotas and failure modes

**F0 allowances** [P1, P2]:
- Text to speech (Neural): **0.5M characters a month**.
- Speech to text: **5 audio hours a month** of real-time transcription, shared between standard and custom. "Batch is not supported."
- The Retail Prices API lists free meters only for `Free Speech To Text`, `Free Text To Speech Characters` and the custom equivalents. There's no free HD or fast-transcription meter [P2].

**F0 limits** [L3]. None of them can be adjusted.

| Limit | F0 | S0 |
| --- | --- | --- |
| Real-time TTS transactions | **20 per 60 s** | 30 TPS |
| Audio per TTS request | 10 min | 10 min |
| SSML per WebSocket turn | 64 KB | 64 KB |
| Real-time STT concurrency | **1** | 100 |
| Batch synthesis, batch transcription, fast transcription | not available | available |

**Documented errors.**
- TTS REST and the voice list: `429 Too many requests`, "You exceeded the quota or rate of requests allowed for your resource" [L4]. Learn adds that most TTS 429s come from backend capacity for a voice in a region, not quota, and says every client should retry 429s [L3].
- Batch synthesis: 429 means "up to 100 requests per 10 seconds" [L1].
- Short-audio STT: 400, 401 or 403 [L6], or `RecognitionStatus` `NoMatch`, `InitialSilenceTimeout`, `BabbleTimeout` or `Error` in a 200 body.
- SDK source: `CancellationErrorCode.Forbidden` is "an quota overrun on existing key", and the message is "The recognizer is using a free subscription that ran out of quota" [G7]. `TooManyRequests` is "the number of parallel requests exceeded the number of allowed concurrent transcriptions" [G7]. A WebSocket upgrade answered with 403 ends the synthesis turn [G3].

**Adapter rule (proposed):**
- 429: `ProviderError` retryable.
- 403 on a key that tested fine: fatal, with a message that names the F0 quota (US 14), e.g. "Azure menolak: kuota gratis (F0) bulan ini habis atau batas 20 permintaan/menit tercapai".
- 401: fatal, "bad key or wrong region".
- Confirm in #43 which status a real exhausted quota returns.

## 4. Voices

From the Learn voice table [L2]. Voices with footnote ^1 are in public preview. Footnote ^2 marks multilingual voices. Footnote ^4 means HD GA regions are listed on the regions page.

| Locale | Type | Voice |
| --- | --- | --- |
| id-ID | Standard (neural) | `id-ID-GadisNeural` (Female) |
| id-ID | Standard (neural) | `id-ID-ArdiNeural` (Male) |
| id-ID | Neural HD | `id-ID-Gadis:DragonHDLatestNeural`^1,2 (Female) |
| id-ID | Neural HD | `id-ID-Ardi:DragonHDLatestNeural`^1,2 (Male) |
| id-ID | Neural HD Flash | `id-ID-Sari:MAI-Voice-2-Flash`^1 (Female) |
| id-ID | Neural HD Flash | `id-ID-Cahya:MAI-Voice-2-Flash`^1 (Male) |

**en-US** has 31 standard and 29 multilingual neural voices, plus 39 Neural HD, 9 HD Flash and 10 HD Omni [L2].
- Standard examples: `en-US-AvaNeural`, `AndrewNeural`, `EmmaNeural`, `BrianNeural`, `JennyNeural`, `GuyNeural`, `AriaNeural`, `DavisNeural`, `ChristopherNeural`, `MichelleNeural`, `SteffanNeural`.
- Multilingual examples: `en-US-AvaMultilingualNeural`, `AndrewMultilingualNeural` and others.
- The catalog should take these from the voice-list endpoint, not hard-code them.

**Southeast Asia** [L7]:
- `southeastasia` has neural TTS, MAI voices, the batch synthesis API, HD voices and "voices and styles in preview".
- For STT it has real-time, fast and batch transcription.
- HD Flash voices are documented in `eastus`, `westeurope` and `southeastasia` [L9].

**Can F0 use HD?** Nothing says yes.
- F0 pricing lists only "Neural" characters [P1].
- Retail prices have a separate paid `Neural HD Text to Speech` meter at $22 per 1M characters, and no free HD meter [P2].
- The id-ID HD voices are preview voices.
- **Recommendation:** list only `VoiceType: "Neural"` voices whose `ShortName` has no `:` (that drops `DragonHD…` and `MAI-Voice…` names). Revisit after #43.

**Voice-list endpoint.**
- Regional: `GET https://{region}.tts.speech.microsoft.com/cognitiveservices/voices/list`. The SDK builds this path [G11]. Learn now shows the resource-endpoint form `https://{resource}.cognitiveservices.azure.com/tts/cognitiveservices/voices/list` [L4].
- Auth header: `Ocp-Apim-Subscription-Key`.
- Fields: `Name`, `DisplayName`, `LocalName`, `ShortName`, `Gender`, `Locale`, `LocaleName`, `StyleList`, `SecondaryLocaleList`, `SampleRateHertz`, `VoiceType`, `Status` and `WordsPerMinute` [L4].
- The response has no preview URL, so `Voice.preview_url` is `None`.
- `Voice.description` can be built from `Gender` and `LocaleName`.
- Filter by `Locale` starting with the Niche's ISO 639-1 language (`id-`, `en-`). The spec asks for en-US specifically.
- Listing voices isn't billed as synthesis characters, but whether it counts toward the 20/60 s transaction limit is undocumented.

## 5. Recorded-style examples for Seam 2 tests

Shapes follow the cited schemas. **Values are constructed, not captured from a live call.** Replace them with real recordings after #43.

**Azure voice list (trimmed)**: `GET /cognitiveservices/voices/list` → 200

```json
[
  {"Name":"Microsoft Server Speech Text to Speech Voice (id-ID, GadisNeural)","DisplayName":"Gadis","LocalName":"Gadis","ShortName":"id-ID-GadisNeural","Gender":"Female","Locale":"id-ID","LocaleName":"Indonesian (Indonesia)","SampleRateHertz":"48000","VoiceType":"Neural","Status":"GA","WordsPerMinute":"120"},
  {"Name":"Microsoft Server Speech Text to Speech Voice (id-ID, ArdiNeural)","DisplayName":"Ardi","LocalName":"Ardi","ShortName":"id-ID-ArdiNeural","Gender":"Male","Locale":"id-ID","LocaleName":"Indonesian (Indonesia)","SampleRateHertz":"48000","VoiceType":"Neural","Status":"GA","WordsPerMinute":"120"},
  {"Name":"Microsoft Server Speech Text to Speech Voice (id-ID, Gadis:DragonHDLatestNeural)","DisplayName":"Gadis:DragonHDLatest","LocalName":"Gadis:DragonHDLatest","ShortName":"id-ID-Gadis:DragonHDLatestNeural","Gender":"Female","Locale":"id-ID","LocaleName":"Indonesian (Indonesia)","SampleRateHertz":"24000","VoiceType":"Neural","Status":"Preview","WordsPerMinute":"120"},
  {"Name":"Microsoft Server Speech Text to Speech Voice (en-US, JennyNeural)","DisplayName":"Jenny","LocalName":"Jenny","ShortName":"en-US-JennyNeural","Gender":"Female","Locale":"en-US","LocaleName":"English (United States)","StyleList":["assistant","chat","newscast"],"SampleRateHertz":"48000","VoiceType":"Neural","Status":"GA","WordsPerMinute":"152"}
]
```

The Gadis HD entry's `DisplayName`, `SampleRateHertz` and `Status` are guesses. It's there so the filter that drops `:` names has something to drop.

**Azure TTS WebSocket**: the frames a mock server sends for "Halo dunia, apa kabar?" with `id-ID-GadisNeural`. Text frames are shown as `headers⏎⏎body`.

```text
Path: turn.start
X-RequestId: 0f8fad5bd9cb469fa16570867728950e
Content-Type: application/json; charset=utf-8

{"context":{"serviceTag":"7d3b…"}}
```
```text
Path: response
X-RequestId: 0f8fad5bd9cb469fa16570867728950e
Content-Type: application/json; charset=utf-8

{"context":{"serviceTag":"7d3b…"},"audio":{"type":"inline","streamId":"5c0a61e5d6214d0d9d3f2e6b8a1c4f77"}}
```
```text
Path: audio.metadata
X-RequestId: 0f8fad5bd9cb469fa16570867728950e
Content-Type: application/json

{"Metadata":[
 {"Type":"WordBoundary","Data":{"Offset":1000000,"Duration":3375000,"text":{"Text":"Halo","Length":4,"BoundaryType":"WordBoundary"}}},
 {"Type":"WordBoundary","Data":{"Offset":4500000,"Duration":4250000,"text":{"Text":"dunia","Length":5,"BoundaryType":"WordBoundary"}}},
 {"Type":"WordBoundary","Data":{"Offset":8750000,"Duration":1000000,"text":{"Text":",","Length":1,"BoundaryType":"PunctuationBoundary"}}}
]}
```
```text
(binary) [u16 BE header length] "Path: audio\r\nX-RequestId: 0f8f…950e\r\nX-StreamId: 5c0a…4f77\r\n" + <mp3 bytes>
```
```text
Path: audio.metadata
X-RequestId: 0f8fad5bd9cb469fa16570867728950e
Content-Type: application/json

{"Metadata":[
 {"Type":"WordBoundary","Data":{"Offset":11250000,"Duration":2875000,"text":{"Text":"apa","Length":3,"BoundaryType":"WordBoundary"}}},
 {"Type":"WordBoundary","Data":{"Offset":14250000,"Duration":5000000,"text":{"Text":"kabar","Length":5,"BoundaryType":"WordBoundary"}}},
 {"Type":"SessionEnd","Data":{"Offset":21000000}}
]}
```
```text
Path: turn.end
X-RequestId: 0f8fad5bd9cb469fa16570867728950e

```

The expected `words` are:
- Halo 100–437
- dunia 450–875
- apa 1125–1412
- kabar 1425–1925

Expected `duration_ms` is 2100. The comma is dropped.

The `turn.start` and `response` bodies beyond `audio.streamId` aren't documented. The SDK reads only `audio.streamId` [G3]. Mock failure cases:
- upgrade refused with 401, 403 or 429;
- close 1007 before `turn.end`;
- no `WordBoundary` at all, which should fail rather than return empty `words`.

**Azure batch synthesis word file**: the documented shape, kept for an S0 route. See 1a.

**Azure TTS REST 429** (body undocumented; treat the status as authoritative):

```http
HTTP/1.1 429 Too Many Requests
Content-Type: application/json

{"error":{"code":"429","message":"Requests to the Synthesize Operation under Azure Speech API have exceeded rate limit of your current Speech F0 pricing tier."}}
```

The body above is invented. The adapter must not parse it for meaning.

**ElevenLabs Forced Alignment**: `POST /v1/forced-alignment` (file = take, text = "Halo dunia, apa kabar?") → 200

```json
{
  "characters": [
    {"text":"H","start":0.12,"end":0.18},{"text":"a","start":0.18,"end":0.26},
    {"text":"l","start":0.26,"end":0.33},{"text":"o","start":0.33,"end":0.44},
    {"text":" ","start":0.44,"end":0.47}
  ],
  "words": [
    {"text":"Halo","start":0.12,"end":0.44,"loss":0.21},
    {"text":"dunia,","start":0.47,"end":0.93,"loss":0.18},
    {"text":"apa","start":1.18,"end":1.41,"loss":0.25},
    {"text":"kabar?","start":1.44,"end":1.98,"loss":0.2}
  ],
  "loss": 0.21
}
```

The `characters` array is trimmed. The expected `words` are:
- Halo 120–440
- dunia, 470–930
- apa 1180–1410
- kabar? 1440–1980

Failure: 422.

```json
{"detail":[{"loc":["body","text"],"msg":"Field required","type":"missing"}]}
```

## 6. Left for the live check (#43)

1. Whether the TTS WebSocket path `/tts/cognitiveservices/websocket/v1` on `{region}.tts.speech.microsoft.com` accepts an F0 key in `Ocp-Apim-Subscription-Key`, or only the old `/cognitiveservices/websocket/v1`.
2. Whether `id-ID-GadisNeural` and `id-ID-ArdiNeural` emit `WordBoundary` metadata, how punctuation and numbers appear in `text.Text`, and whether the offsets line up with the audio.
3. Whether `speech.config` is required or can be omitted.
4. Which status (403 or 429) and body an exhausted F0 monthly quota returns, over REST and over WebSocket. Also whether the 20/60 s limit counts WebSocket turns and voice-list calls.
5. Whether F0 can use the id-ID HD or MAI voices at all, and whether they emit word boundaries.
6. Whether the regional voice-list URL works with an F0 key, and the exact id-ID entries (HD `ShortName` format, `Status`).
7. ElevenLabs Forced Alignment:
   - Indonesian quality on real takes;
   - whether `words[].text` keeps punctuation;
   - a `loss` threshold for falling back to the proportional split;
   - whether it bills at batch rates, draws on the plan's Scribe hours, and reports cost in a header.
8. Optional: whether short-audio REST honours `wordLevelTimestamps=true` for id-ID. That would give a free Azure-only Aligner on F0, up to 60 s per take.

## Sources

Microsoft Learn pages were fetched as Markdown on 2026-12-06. Each page's `updated_at` is shown where the page gave one.

- [L1] Batch synthesis API, https://learn.microsoft.com/en-us/azure/ai-services/speech-service/batch-synthesis (updated 2026-11-30). Batch synthesis properties: https://learn.microsoft.com/en-us/azure/ai-services/speech-service/batch-synthesis-properties
- [L2] Language and voice support, https://learn.microsoft.com/en-us/azure/ai-services/speech-service/language-support (STT locales, fast transcription locales, TTS voice table and footnotes, pronunciation-assessment locales)
- [L3] Quotas and limits, https://learn.microsoft.com/en-us/azure/ai-services/speech-service/speech-services-quotas-and-limits
- [L4] Text to speech REST API, https://learn.microsoft.com/en-us/azure/ai-services/speech-service/rest-text-to-speech (auth, voice list, regional endpoints, request headers, status codes, output formats)
- [L5] How to synthesize speech (events table, WordBoundary in ticks), https://learn.microsoft.com/en-us/azure/ai-services/speech-service/how-to-speech-synthesis
- [L6] Speech to text REST API for short audio, https://learn.microsoft.com/en-us/azure/ai-services/speech-service/rest-speech-to-text-short
- [L7] Supported regions, https://learn.microsoft.com/en-us/azure/ai-services/speech-service/regions (STT and TTS tabs, `southeastasia` row)
- [L8] Text to speech overview, billable characters: https://learn.microsoft.com/en-us/azure/ai-services/speech-service/text-to-speech
- [L9] High-definition voices, https://learn.microsoft.com/en-us/azure/ai-services/speech-service/high-definition-voices
- [L10] Fast transcription, https://learn.microsoft.com/en-us/azure/ai-services/speech-service/fast-transcription-create
- [L11] Create a batch transcription, https://learn.microsoft.com/en-us/azure/ai-services/speech-service/batch-transcription-create
- [P1] Azure Speech pricing, Free (F0) table, https://azure.microsoft.com/en-us/pricing/details/speech/. Pay-as-you-go prices on that page render client-side and weren't readable.
- [P2] Azure Retail Prices API, `https://prices.azure.com/api/retail/prices?$filter=armRegionName eq 'southeastasia' and productName eq 'Azure Speech'`. Returns Fast Transcription $0.36/h, S1 Speech To Text $1/h, S1 Neural TTS $15/1M, Neural HD TTS $22/1M and the `Free …` meters.
- [G1] `src/common.speech/SpeechSynthesisConnectionFactory.ts`, https://github.com/microsoft/cognitive-services-speech-sdk-js/blob/3489f3ee8f15a1ef47aac5207a196869a4338a7e/src/common.speech/SpeechSynthesisConnectionFactory.ts. [G1h] Path change in commit https://github.com/microsoft/cognitive-services-speech-sdk-js/commit/6820ca47a7
- [G2] `src/common.speech/SpeechConnectionMessage.Internal.ts` and `HeaderNames.ts` (same commit)
- [G3] `src/common.speech/SynthesisAdapterBase.ts` (message paths, `synthesis.context`, `ssml`, close codes, 403 handling) and `SynthesisContext.ts` (`metadataOptions`)
- [G4] `src/sdk/SpeechSynthesisWordBoundaryEventArgs.ts` (duration in ticks). [G4m] `src/common.speech/ServiceMessages/SynthesisAudioMetadata.ts`. [G4b] `src/sdk/SpeechSynthesisBoundaryType.ts`
- [G5] `src/common.speech/WebsocketMessageFormatter.ts` (text and binary framing)
- [G6] `src/common.speech/CognitiveSubscriptionKeyAuthentication.ts` and `HeaderNames.AuthKey = "Ocp-Apim-Subscription-Key"`
- [G7] `src/sdk/CancellationErrorCodes.ts` and `src/common.speech/EnumTranslation.ts`
- [G8] `src/common.speech/SpeechServiceConfig.ts`
- [G9] `src/common.speech/SynthesisTurn.ts` (`audioDuration` from `SessionEnd`)
- [G10] `src/common.speech/QueryParameterNames.ts` (`wordLevelTimestamps`), `ConnectionFactoryBase.ts` and `SpeechConnectionFactory.ts` (`/speech/recognition/conversation/cognitiveservices/v1`)
- [G11] `src/common.speech/SynthesisRestAdapter.ts` (`https://{region}.tts.speech…/cognitiveservices/voices/list`)
- [E1] ElevenLabs API reference, Create Forced Alignment, https://elevenlabs.io/docs/api-reference/forced-alignment/create
- [E2] ElevenLabs Forced Alignment capability page, https://elevenlabs.io/docs/overview/capabilities/forced-alignment (languages, pricing note, limits)
- [E3] ElevenLabs API pricing, https://elevenlabs.io/pricing/api (Speech to Text FAQ: batch $0.20/h, realtime $0.22/h, per-second billing; free plan includes 4.5 h Scribe batch)
- [E4] ElevenLabs OpenAPI, https://api.elevenlabs.io/openapi.json (`forced_alignment` operation, `xi-api-key` header, multipart body)
