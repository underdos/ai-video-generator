# UI Design

The only source of truth for UI is [`ai-video-studio.pen`](./ai-video-studio.pen), opened and read through the **pen.dev MCP**. Tickets reference **pen.dev node IDs**, never images. An agent building UI reads the referenced node with the MCP and implements from the live design.

## How to build UI from a ticket

1. Open `design/ai-video-studio.pen` in pen.dev and connect the pen.dev MCP. Every call takes `uri: file://<repo>/design/ai-video-studio.pen`.
2. Read the design tokens: `execute` → `Print(GetVariables())`. Map each variable to a CSS custom property with the same name (`$accent` → `--accent`). Never hard-code hex values.
3. Read the screen or component by ID: `execute` → `Print(Get("<nodeId>", {depth: 6, resolveInstances: true}))`. For a visual check, use `TakeScreenshot(["<nodeId>"])`.
4. For a pixel-precise starting point, export the node: `Export(["<nodeId>"], "html-tailwind", "<scratch>/x.html", {includeLayerIds: true})`. The export writes resolved hex colors, so swap them back to token variables. Then port the markup into Leptos `view!` + Tailwind. Each element carries `data-pencil-id` for traceability.
5. Build reusable components first (table below), then screens. Reuse a component if it already exists in the code.
6. Verify the running page against `TakeScreenshot` of the same node.

Node IDs are stable as long as nodes are edited in place. Do not copy-paste a frame to replace it, because that generates new IDs. Each ticket also cites the screen code (for example `S1-11`) as a fallback when an ID changes.

## Foundations

| Node ID | Frame |
|---|---|
| `zmq3p` | 00 · Design Tokens (+ document variables) |
| `HluU0` | 01 · Component Library |
| `YgVws` | 02 · Screen Index |

## Components

| Node ID | Component | Variants |
|---|---|---|
| `JmGBh` | Button | kind: primary/secondary/ghost/danger · size: md/sm |
| `BPl4T` | Icon Button | |
| `dNAFQ` | Badge | tone: neutral/accent/success/warning/danger/info |
| `imTes` | Eyebrow Tag | |
| `NDD41` | Chip | |
| `NaCvY` | Input | state: default/focus/error/disabled |
| `WtD56` | Textarea | |
| `VAUvW` | Select | |
| `hgMKi` | Toggle | state: on/off |
| `wq3uo` | Toggle Row | |
| `nw8P1` | Segment | state: active/default |
| `C4IJn` | Segmented Control | |
| `c16YJO` | Checkbox | state: checked/unchecked |
| `t3bJs` / `CSf2S` | Tab / Tabs | state: active/default |
| `VOsf5` | Wizard Steps | |
| `JRJl9` | Nav Item | state: active/default |
| `ZZSDG` | Sidebar | ends with a Keluar (logout) item `sObkj` |
| `ySovT` | Top Bar | |
| `aYmgU` | Alert | tone: info/warning/danger/success/accent |
| `s9yvTh` | Pipeline Step | state: done/active/gate/pending/failed |
| `E3wqS9` | Progress | |
| `gFyoC` | Toast | |
| `NkwNL` | Skeleton Block | |
| `lS8P0` | Stat Tile | |
| `xbtjG` | Modal | |
| `nFIUT` | Empty State | |
| `BWq1Y` | Production Row | |
| `nXCJM` | Idea Card | |
| `FDcvJ` | API Key Row | |
| `hE9BM` | Audio Player | |
| `CCkM8` | Line Row | optional Delivery Note slot `X5mQGO` (hidden by default; text `lzaMM`) |
| `VCyoo` | Scene Card | |
| `Vi6YX` | Storyboard Tile | |
| `g4HP7C` | Character Card | |
| `eCuax` | Video Player | |

## Screens

UI copy is in Bahasa Indonesia. US numbers refer to the user stories in spec issue #1.

| Code | Node ID | Screen | US |
|---|---|---|---|
| S1-01 | `qupck` | Login | 2 |
| S1-02 | `ZgaEq` | Setup Wizard · Password | 1, 2 |
| S1-03 | `zHCAh` | Setup Wizard · API Keys | 3, 4, 5, 7 |
| S1-04 | `HqoXy` | Pengaturan · API Keys | 3–7 |
| S1-05 | `yvwLz` | Niche · Empty | 9 |
| S1-06 | `y6aQI` | Niche · List | 9, 32 |
| S1-07 | `i3anS` | Niche Editor · Umum | 9–11, 14, 15, 17, 43 |
| S1-08 | `GnNQG` | Niche Editor · Gaya & Suara | 12, 13, 18, 19, 80 |
| S1-09 | `IJKVE` | Produksi · Dashboard | 32, 86, 91 |
| S1-10 | `lkV41` | Produksi Baru · Modal | 22, 28, 32, 98 |
| S1-11 | `gycBB` | Story Gate · Review | 42–48, 50 |
| S1-12 | `YdxI8` | Story Gate · Revisi Berjalan | 49 |
| S1-13 | `f2QOiI` | Storyboard Gate · Review | 58, 59, 61, 63, 64 |
| S1-14 | `O1sOtF` | Produksi · Detail Berjalan | 51, 54, 55, 71, 91 |
| S1-15 | `OgKVQ` | Produksi · Dry Run | 98, 99 |
| S1-16 | `LUMK3` | Produksi · Gagal | 73, 92, 93 |
| S1-17 | `Pd2Ph` | Final Video & Publish Kit | 81, 83–85, 96 |
| S2-01 | `W9ARBI` | Idea Gate · Riset Berjalan | 23 |
| S2-02 | `ghzDE` | Idea Gate · Pilih Idea | 24–27, 37–40 |
| S2-03 | `wkXmQ` | Cadangan Ide | 29–31 |
| S2-04 | `dRqvB` | Niche Editor · Review Gate | 16, 20, 41, 67 |
| S2-05 | `EEg8M` | Niche Editor · Jadwal | 33–36 |
| S2-06 | `F9ZTFP` | Pengaturan · Telegram | 87–90 |
| S2-07 | `cMdk2` | Telegram · Notifikasi & Aksi Gate | 87–90 |
| S3-01 | `dTwU8` | Niche Editor · Characters | 21, 53, 57 |
| S3-02 | `TrwIz` | Story Gate · Dialog Multi-Character | 46, 52, 53 |
| S3-03 | `Tyvml` | Storyboard Gate · Character References | 56, 57 |
| S4-01 | `TxMyE` | Storyboard Gate · Motion Clip & Budget | 60, 62, 65, 66, 70 |
| S4-02 | `d8OqL` | Produksi · Jeda Keputusan Budget | 67 |
| S4-03 | `X0x1s` | Produksi · Quality Check | 73–75 |
| S4-04 | `FFO24` | Pengeluaran | 68, 69 |
| S4-05 | `HRRE0` | Produksi · Batas Bulanan Tercapai | 68, 90 |
| S5-01 | `lab9Q` | Niche Editor · Musik & SFX | 76–79 |
| S5-02 | `u9D2y` | Produksi · Buka Ulang | 94, 95 |
| S5-03 | `LQ34C` | Final Video · Working Files Kedaluwarsa | 96, 97 |
| S6-01 | `j2m749` | Pengaturan · Password | #41: 1–3 |
| S6-02 | `kydox` | Pengaturan · Claude (Langganan CLI / API key) | #41: 6–10 |
| S6-04 | `NzsmP` | Pemilih Suara · Penyedia (ElevenLabs / Azure / Suara saya) | #41: 12, 15 |
| S6-05 | `eYbyw` | Recording Gate · Daftar Line | #41: 16, 17, 24, 25 |
| S6-06 | `rKhAN` | Recording Gate · Teleprompter | #41: 18, 20, 21 |
| S7-01 | `cYlQv` | Pengaturan · API Keys · Multi-akun | #54: 1–6, 9 |
| S7-02 | `pa3h5` | Pengaturan · Claude · Multi-akun | #54: 7–8 |
| S7-03 | `GY1Bp` | Niche Editor · Model per Penyedia | #54: 10, 12, 16–22 |
| S7-04 | `MANmR` | Produksi · Kredit Habis | #54: 23–25 |
| S8-01 | `taBso` | Pengaturan · API Keys · Runware & LLM Custom | #64: 1–3, 11–13 |
| S8-02 | `BtCy5` | Pengaturan · Claude & LLM · Model per Tugas | #64: 14–17, 21 |
| S8-03 | `u1dxVa` | Niche Editor · Model Runware | #64: 4–6, 10 |
| S9-01 | `w3nkX` | Niche Editor · Visual Coded (sumber visual `dVV4A`, Coded Look `FU0L5`, Aset Niche `WYQWo`) | #75: 1–13 |
| S9-02 | `Ymg6C` | Storyboard Gate · Scene Brief | #75: 14–19 |
| S9-03 | `dS7zm` | Coded Scenes Gate · Live Preview & Revisi | #75: 29–36, 38 |
| S9-04 | `KuEzO` | Produksi · Render Coded Scene | #75: 26, 39–42, 44 |
| S9-05 | `I2vTSL` | Telegram · Preview Coded Scenes | #75: 37 |

Spec #41 also edited two Spec 1 screens in place: S1-04 (`HqoXy`) gained the Azure Speech key row (`G9P7V`) and a Claude tab, and S1-11 (`gycBB`) shows each Line's delivery note. There is no S6-03; the Azure row lives on S1-04.

Spec #75 (Coded Scenes) edited S2-04 (`dRqvB`) in place: it gained a Coded Scenes Gate card (`cmLO1`, #75: 36). The Screen Index gained Slice 9 (`BQq2h`). The S9 screens draw the live Scene preview, the Coded Look samples and the Telegram previews as placeholder shapes; at runtime they are Claude's rendered Scenes.

Image slots (style presets, storyboard stills, thumbnails, Character References) are dark red gradient placeholders, because AI image generation in pen.dev returned empty results. At runtime they show generated content anyway.
