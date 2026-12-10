# AI Video Generator

A personal, single-operator tool that turns a **Niche** into finished short videos end to end: it researches trending **Ideas**, writes a **Story**, plans a **Storyboard**, and produces a **Final Video** with voices and background music.

## Language

### Direction

**Operator**:
The one person who runs the tool, configures **Niches**, and passes **Review Gates**.
_Avoid_: User, customer, admin

**Niche**:
A standing content direction (topic area, language, look, voices, defaults) that every **Idea** and **Story** is produced under.
_Avoid_: Channel, category, topic

**Idea**:
A candidate video concept for a **Niche**, either proposed from trend research or given by the **Operator**.
_Avoid_: Topic, prompt, trend

**Trend Evidence**:
The sources and reasoning attached to a researched **Idea** that show why it is trending now.
_Avoid_: Signal, research notes

**Idea Backlog**:
The researched **Ideas** of a **Niche** that were not chosen yet, each expiring after a set number of days.
_Avoid_: Idea pool, queue, saved ideas

**Novelty**:
How different an **Idea** is from the videos already made in the same **Niche**; too little novelty disqualifies it.
_Avoid_: Uniqueness, freshness

**Content Rules**:
Standing limits every **Story** must obey (no identifiable real people, no copyrighted characters or brands, sourced factual claims), plus the avoid-list of its **Niche**.
_Avoid_: Policy, guardrails, safety rules

**Schedule**:
A recurring rule on a **Niche** that starts production of a new video without the **Operator** asking.
_Avoid_: Cron, cadence, job

### Writing

**Story**:
The written video: its hook, plot, and every spoken **Line**, broken into **Scenes**, written for one **Idea**.
_Avoid_: Script, naskah, screenplay

**Story Template**:
The beat structure a **Niche** asks its **Stories** to follow, by default hook, build, payoff, then an optional call to action.
_Avoid_: Structure, outline, format

**Word Budget**:
The number of words a **Story** may contain so that, once voiced, it lands near the target duration of its **Format**.
_Avoid_: Word count, length limit

**Scene**:
One continuous visual segment of a **Story** with its own visual description and the **Lines** spoken over it.
_Avoid_: Shot, clip, segment

**Line**:
One piece of speech in a **Scene**, spoken by either the **Narrator** or a **Character**.
_Avoid_: Dialogue, caption, sentence

**Recorded Line**:
A **Line** spoken in the **Operator**'s own voice ("Suara saya") instead of a TTS voice. The **Operator** records or uploads a take for it at the **Recording Gate**; the last take wins.
_Avoid_: Voice-over line, manual line

**Narrator**:
The unseen voice-over voice of a **Story**.
_Avoid_: Voice-over, host

**Character**:
A named speaking role in a **Story** with its own voice and appearance. Characters are not lip-synced.
_Avoid_: Actor, speaker, persona

**Recurring Character**:
A **Character** owned by a **Niche** that can appear across many **Stories** with the same look and voice.
_Avoid_: Mascot, host, persistent character

**Character Reference**:
The generated image that fixes a **Character**'s appearance, used to keep it consistent across every **Scene**.
_Avoid_: Character sheet, avatar, face reference

### Production

**Production**:
The making of exactly one **Final Video** from one chosen **Idea**, carrying its **Story**, **Storyboard**, generated files, spending, and progress. A finished Production can be reopened while its **Working Files** still exist.
_Avoid_: Project, job, run, episode

**Working Files**:
The intermediate files of a **Production** (voices per **Line**, stills, **Motion Clips**, **Coded Scenes**), kept for a limited time after the **Final Video** is made so the Production can be reopened cheaply.
_Avoid_: Temp files, intermediates, cache

**Dry Run**:
A **Production** made entirely with stand-in providers, which spends nothing and produces placeholder visuals and voices.
_Avoid_: Test mode, mock run, simulation

**Storyboard**:
The planned look of every **Scene**, shown as one still per **Scene** before any **Motion Clip** is generated, or as one **Scene Brief** per **Scene** before any **Coded Scene** is written.
_Avoid_: Preview, mockup

**Motion Clip**:
A **Scene** visual produced by a generative video model.
_Avoid_: AI video, generated clip

**Animated Still**:
A **Scene** visual produced from one generated image with added camera motion.
_Avoid_: Ken Burns clip, slideshow

**Coded Scene**:
A **Scene** visual that Claude writes as animation code and the app renders itself, so it costs no money. A **Niche** uses either Coded Scenes for every **Scene** or generated visuals.
_Avoid_: Three.js clip, code video, HTML scene

**Scene Brief**:
The written plan of one **Coded Scene**: its visual idea, on-screen words, camera movement, and the **Scene Kit** parts it uses. It stands in for the still in the **Storyboard**.
_Avoid_: Scene prompt, shot list

**Scene Kit**:
The app's fixed set of ready-made animation parts (camera moves, text reveals, materials, particles, entrances and exits) that **Coded Scenes** are built from.
_Avoid_: Template library, components

**Coded Look**:
The visual style a **Niche** gives its **Coded Scenes**: palette, font, background style, and camera energy.
_Avoid_: Theme, style preset

**Title Card**:
A **Scene** visual of the **Scene**'s key words on a moving background, built from the **Scene Kit** without Claude. It is what a **Coded Scene** is **Downgraded** to.
_Avoid_: Fallback scene, placeholder

**Video Budget**:
The spending limit of one **Production**, which decides how many **Scenes** become **Motion Clips** instead of **Animated Stills**.
_Avoid_: Cost cap, quota

**Monthly Spending Limit**:
The global spending ceiling across all **Niches** in a calendar month; reaching it halts all production.
_Avoid_: Global budget, cap

**Downgrade**:
Turning a planned **Motion Clip** into an **Animated Still**, to stay within the **Video Budget** or after a failed **Quality Check**; or turning a **Coded Scene** that keeps failing its **Quality Check** into a **Title Card**.
_Avoid_: Fallback, degrade

**Quality Check**:
An automatic judgement of whether a generated **Scene** visual matches its description and is free of visible defects.
_Avoid_: QA, validation, review

**Background Music**:
The music bed under a **Final Video**, lowered automatically whenever a **Line** is spoken.
_Avoid_: BGM, soundtrack, audio

**Sound Effect**:
A short non-speech sound tied to a moment in a **Scene**.
_Avoid_: SFX, foley

**Captions**:
The word-by-word spoken text burned into a **Final Video**, timed to the voices.
_Avoid_: Subtitles, subs

**Format**:
The aspect ratio (9:16 or 16:9) and target duration of a video.
_Avoid_: Size, resolution, layout

**Final Video**:
The finished video file, with visuals, voices, and background music mixed together.
_Avoid_: Output, render, export

**Publish Kit**:
The title, description, hashtags, and thumbnail that come with a **Final Video**, ready for the **Operator** to upload manually.
_Avoid_: Metadata, SEO pack

### Control

**Review Gate**:
A pause where the **Operator** approves, edits, or rejects an **Idea**, a **Story**, a **Storyboard**, or a **Production**'s **Coded Scenes** before production continues.
_Avoid_: Checkpoint, approval step

**Recording Gate**:
A pause right after the **Story** is approved, only for a **Production** with any **Recorded Lines**, where the **Operator** records a take for each of them before the other **Lines** are voiced. **Autopilot** never passes it.
_Avoid_: Voice booth, recording step

**Autopilot**:
A **Review Gate** setting where the gate approves itself without waiting for the **Operator**. It is set per gate, per **Niche**.
_Avoid_: Auto mode, mode otomatis

**Provider Account**:
One named, saved set of credentials (a key, and a region where the provider needs one) for a provider such as fal.ai or the Claude subscription. A provider can hold several; exactly one is active, every call to that provider uses it, and only the **Operator** switches it.
_Avoid_: Profile, key slot, credential set

**LLM Custom**:
The **Operator**'s own language model, reached through an OpenAI-compatible endpoint (vLLM, Ollama, llama.cpp server, LM Studio) and saved as a **Provider Account** with a base URL, a model name, and an optional key. Settings → Claude & LLM can give Penulisan or the **Quality Check** to it instead of Claude; trend research always stays on Claude.
_Avoid_: Local model, self-hosted LLM, custom provider
