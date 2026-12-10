# Coded Scenes: Claude writes the animation, headless Chromium renders it

A **Niche** can make every **Scene** a **Coded Scene** instead of a generated still, **Motion Clip** or **Animated Still**. Claude writes each Scene as one self-contained HTML file that animates with Three.js and GSAP. The worker renders it frame by frame in headless Chromium with software WebGL (SwiftShader), pipes the frames into ffmpeg, and hands the clip to the compositor like any other Scene visual. With Azure Speech F0 voices and the local music library, such a **Production** costs $0. Claude runs on the **Operator**'s subscription ([ADR-0007](0007-claude-through-the-subscription-cli.md)).

The Operator pays only for the Claude subscription. Image models, video models and ElevenLabs are out of budget for now. Generated stills were the one step that every Production had to pay for.

The choice is per Niche. A Production with some Coded Scenes and some generated visuals is out of scope until there is a budget for generated visuals. A coded Niche has no **Character Reference**: Characters appear in symbolic form (low-poly figures, silhouettes, icons, a name with a colour).

## The scene contract

A Coded Scene is one HTML file that Claude returns. The app writes it to disk, and a renderer that does not trust it loads it. The file:

- loads `three` through an import map and GSAP from the bundled `vendor/` folder, and loads nothing from anywhere else;
- uses only the bundled fonts;
- sets `window.DURATION` and defines `window.seek(t)`. `seek(t)` is a pure function of `t`: it positions every object, the camera, and a paused GSAP timeline (`tl.time(t)`), then renders. `requestAnimationFrame`, clocks and unseeded randomness are not allowed;
- puts on-screen words in HTML elements, above the bottom 28% of the frame. **Captions** are burned in there later, by ffmpeg, as today;
- animates in over the first 0.7 s and out over the last 0.5 s. The compositor joins Scenes with hard cuts.

`DURATION` is the Scene's audio length. Timing still comes from the voices ([ADR-0004](0004-audio-first-timeline.md)).

Claude composes Scenes from the **Scene Kit** (camera moves, text reveals, materials, particles, entrances and exits), and may add code of its own. All Scenes of a Production import one shared style module, generated from the Niche's **Coded Look** (palette, font, background, camera energy), so the Scenes look like one video.

## How it runs

- **Storyboard.** In a coded Niche, the Storyboard step writes one **Scene Brief** per Scene instead of a still prompt. The Operator reviews the Briefs at the existing Storyboard **Review Gate**. Fixing a Brief is cheaper than fixing code.
- **Writing a Scene.** One `claude -p` call per Scene. The calls run one after another. The call uses the ADR-0007 flags and `--tools ""`, and returns the HTML through `--json-schema`. The app writes the file; Claude gets no write or shell tool.
- **Revisions.** A revision is a fresh, stateless call: the current HTML plus the Operator's instruction. ADR-0007's throw-away `HOME` and `--no-session-persistence` stay. There is no `--resume`.
- **Quality Check.** The existing vision **Quality Check** judges 3 sampled frames of each rendered Scene, plus any page errors. On a fail, Claude gets the verdict and the HTML and fixes it, at most twice. After that the Scene is **Downgraded** to a **Title Card**: the Scene's key words on a moving Scene Kit background, with no Claude call. It is flagged so the Operator can regenerate it.
- **Coded Scenes gate.** A new Review Gate after the Visuals step. The Operator plays each Scene live in the browser and asks for a revision per Scene, or approves. The MP4 is rendered only after approval. **Autopilot** can pass the gate. Telegram gets a 480p preview MP4 per Scene, with approve and revise buttons.
- **Dry Run.** Every Scene is a fixed Scene Kit template and Claude is not called. The templates still go through Chromium and ffmpeg, so the render path is exercised.
- **Limits.**
  - One Chromium render at a time, and one coded Production writing at a time.
  - A Production may make at most Scenes × 6 Claude calls for its Coded Scenes. That covers the first attempt, its Quality Check and two fixes.
  - The usage-limit pause of ADR-0007 applies unchanged.
  - `total_cost_usd` is kept as an estimate, as in ADR-0007, and never counts against the **Monthly Spending Limit**.
- **Resolution.** The default is the Niche's **Format** at 1080 px on the short side, 30 fps. If rendering takes more than 10× the Scene's duration, the default drops to 720 px.

## Isolation

The HTML is code written by a model, so it never runs where it could do harm:

- **On the server**, Chromium runs headless with request interception. It serves only the Scene's folder and the bundled `vendor/` and fonts; every other request is aborted. It has a render timeout per Scene and is a separate process that the worker kills when it finishes.
- **In the Operator's browser**, the live preview runs in an `<iframe sandbox="allow-scripts">` without `allow-same-origin`, from a URL with a CSP that blocks network access. The Scene can't reach the app's session or API.
- **Frames** go straight from the screenshot to ffmpeg's stdin. No PNG frames are written to disk.

## Measured (prototype on branch `prototype/coded-scene`, 2026-12-10, 4-core build server, no GPU)

- **Render time for 10 s at 30 fps, 1080×1920:**
  - 56 s for a Claude-written Scene (5.6× its duration);
  - 74 s for a heavier hand-written one (7.4×);
  - 43 s for the heavy one at 720×1280 (4.3×).
  - About 96% of the time is the screenshot (software GL plus readback). `seek()` takes 1–3 ms. There were no errors, and every request outside the Scene folder was aborted.
- **One Scene from Claude** (Sonnet, medium effort, no tools): 36 s, about 5.4k output tokens, $0.061 by `total_cost_usd`. It worked on the first try and followed the contract. It had visible defects that the Quality Check is there to catch: the final shape was cropped at the frame edge, and text overlapped it.
- **A 60 s video** (6 Scenes) therefore costs about 3.6 min of Claude and $0.37 by `total_cost_usd`, up to about 3× that with every fix, plus 6–7.5 min of rendering at 1080 px.
- **How much of the subscription's quota a video uses was not measured.** The `-p` result has no quota figure.

## Considered Options

- **Remotion:** it is React-based and adds a bundler. It is licensed per company above a small size. Its frame model is close to `seek(t)`, but Claude writes plain HTML and Three.js more reliably, and the live preview needs no build.
- **Motion Canvas:** 2D only. The point was 3D camera motion.
- **Claude writes SVG or CSS only, rendered by ffmpeg:** it would need no browser, but it has no 3D, and drawing it would mean another renderer.
- **Self-hosted image or video models:** out of scope since spec #64, and the server has no GPU.
- **Claude writes files with tools, and iterates by rendering them itself:** it uses more quota and is harder to sandbox. Returning the HTML through the schema keeps Claude tool-free, and the app owns the files.
- **One Claude call for the whole video:** a failure would redo every Scene, and the answer would be very long. Calls per Scene keep failures local.
- **`--resume` for revisions:** it needs a session kept on disk, which ADR-0007's throw-away `HOME` rules out. Sending the current HTML costs about 2k input tokens.

## Consequences

- The Docker image grows by about 300 MB for `chrome-headless-shell` (282 MB on disk), plus its libraries and the bundled fonts. Bumping Chromium is pinned with a version and checksum, like the `claude` CLI.
- A coded Production waits longer for its pictures. Rendering takes minutes per video, and Claude's usage windows can pause it for hours. Nothing is spent.
- Quota is the real limit. Coded Scenes call Claude far more than writing a Story does, and they share the plan's windows with the Operator's own Claude use.
- Everything in ADR-0007's policy section applies with more weight: the pipeline is unattended and uses the subscription heavily. The way out is still the API-key backend. It costs about $0.06 per Scene attempt at today's measurement.
- A coded Niche can't have photographic or realistic visuals, lip-sync, or Character References. Mixing per Scene is the planned next step, once generated visuals are affordable.
