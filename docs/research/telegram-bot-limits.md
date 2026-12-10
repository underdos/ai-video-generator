# Telegram Bot API limits for Coded Scene previews

Research note, read 2026-12-10 from <https://core.telegram.org/bots/api> (ticket #85, spec #75). Nothing was run against the real Telegram.

- **`sendVideo` size:** "Bots can currently send video files of up to 50 MB in size; this limit may be changed in the future." Telegram clients play MPEG4 videos; other formats may arrive as a document. The same 50 MB applies to `sendDocument` and `sendAudio`.
- **Local Bot API server:** "Upload files up to 2000 MB". The app talks to the cloud API (`api.telegram.org`) and does not run a local server, so 50 MB is the limit.
- **Caption:** 0 to 1024 characters after entities parsing. Our captions are one short line.
- **Upload:** `multipart/form-data` with the file under the `video` field; `duration`, `width`, `height` and `supports_streaming` are optional.
- **App limit:** `providers::telegram::MAX_VIDEO_BYTES` is 50 * 1000 * 1000, the smaller (decimal) reading of "50 MB", so a file near the limit is never refused. A 480p preview of a 10 s Scene is a few hundred KB to a few MB, so the limit is a safety net.
- **Over the limit:** the preview is not uploaded; the bot sends that Scene's heading with a "Putar S{n} di web ↗" link to the Coded Scenes Gate page instead (and the same when an upload fails).
