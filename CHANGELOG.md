# Changelog

## [0.4.0](https://github.com/underdos/ai-video-generator/compare/v0.3.0...v0.4.0) (2026-12-10)


### Features

* **app,web:** signed sandboxed Scene routes and the Coded Scenes gate page ([#81](https://github.com/underdos/ai-video-generator/issues/81)) ([66e3882](https://github.com/underdos/ai-video-generator/commit/66e3882488ac131ed71f835cd011751db7b490fe))
* **providers:** Claude writes and fixes Coded Scene code ([#84](https://github.com/underdos/ai-video-generator/issues/84)) ([f6cd62a](https://github.com/underdos/ai-video-generator/commit/f6cd62a76a6b71fdcdeb4faaa3f6cb47cb55f4a1))
* **providers:** TelegramApi sendVideo with the 50 MB bot upload limit ([#85](https://github.com/underdos/ai-video-generator/issues/85)) ([ff2428f](https://github.com/underdos/ai-video-generator/commit/ff2428f6f638fd314c37bbab4d66e818f0ddf33d))
* **renderer:** render a Coded Scene to MP4 offline in headless Chromium ([#76](https://github.com/underdos/ai-video-generator/issues/76)) ([8bdd0c5](https://github.com/underdos/ai-video-generator/commit/8bdd0c5f4ae886cf549f14196bc9515673564852))
* **renderer:** serve only the Niche assets a Scene names ([#83](https://github.com/underdos/ai-video-generator/issues/83)) ([d4a7aa5](https://github.com/underdos/ai-video-generator/commit/d4a7aa5743e98bc9b89acef9418feb4fe9570bbb))
* **scene-kit:** Scene Kit, Coded Look, style module, templates and public vendor routes ([#77](https://github.com/underdos/ai-video-generator/issues/77)) ([f659a89](https://github.com/underdos/ai-video-generator/commit/f659a892d1810e9d4736140ac8193d425a8a2654))
* **studio,renderer:** Render step picks 720 px after a slow render, retries, downgrades to a Title Card ([#82](https://github.com/underdos/ai-video-generator/issues/82)) ([ce3a7bc](https://github.com/underdos/ai-video-generator/commit/ce3a7bcda6842fabbf417d6861d35259ae7a72bb))
* **studio,telegram:** 480p Coded Scene previews and Setujui semua ([#85](https://github.com/underdos/ai-video-generator/issues/85)) ([e859194](https://github.com/underdos/ai-video-generator/commit/e85919436abc164b93f47edb4e0b41d793e4e3c4))
* **studio:** Autopilot Title Card warning in Telegram; migration for its kind ([#85](https://github.com/underdos/ai-video-generator/issues/85)) ([183d3ef](https://github.com/underdos/ai-video-generator/commit/183d3ef4c425d3b6c9ee15091f011734f79dec7b))
* **studio:** Claude call limit, Coded Scene Capability, unheld coded Visuals, one coded Production at a time ([#86](https://github.com/underdos/ai-video-generator/issues/86)) ([3524203](https://github.com/underdos/ai-video-generator/commit/352420393e35d29800dd23622566c321170dacc0))
* **studio:** Claude writes Coded Scenes; the Quality Check fixes them or Downgrades to a Title Card ([#84](https://github.com/underdos/ai-video-generator/issues/84)) ([813312c](https://github.com/underdos/ai-video-generator/commit/813312c0e07df6278168ed8b2bd2d9e6f0bd0312))
* **studio:** coded Niche Production: Scene Briefs, Coded Scenes, Render step ([#78](https://github.com/underdos/ai-video-generator/issues/78)) ([7ac1e64](https://github.com/underdos/ai-video-generator/commit/7ac1e64a1c46e04309f0d10e849672016fa365f6))
* **studio:** Coded Scenes gate after Visuals: approve all, Autopilot, signed Scene paths ([#81](https://github.com/underdos/ai-video-generator/issues/81)) ([1d67506](https://github.com/underdos/ai-video-generator/commit/1d67506971ce08445fe9ebdc9b65980b3c54cc35))
* **studio:** Niche asset library with upload limits and delete warning ([#83](https://github.com/underdos/ai-video-generator/issues/83)) ([ff59d63](https://github.com/underdos/ai-video-generator/commit/ff59d6316023f6ae16de35bae460bce82e3b8206))
* **studio:** per-Scene revise, regenerate and Title Card at the Coded Scenes gate, reopen of a coded Production ([#87](https://github.com/underdos/ai-video-generator/issues/87)) ([660d204](https://github.com/underdos/ai-video-generator/commit/660d204e1e055d97ea89002c6ca26eef19f812b8))
* **studio:** per-video estimate of a coded Niche; switch tests ([#79](https://github.com/underdos/ai-video-generator/issues/79)) ([e044fe2](https://github.com/underdos/ai-video-generator/commit/e044fe2d31abd26aebadfcd72471edece97cda38))
* **studio:** Scene Briefs written by Claude, reviewed at the Storyboard gate ([#80](https://github.com/underdos/ai-video-generator/issues/80)) ([9b6600a](https://github.com/underdos/ai-video-generator/commit/9b6600a872706fe3127894f05a4a2ec8c47a6666))
* **studio:** Scenes name Niche assets: Claude is told the list, renderer and signed route serve only those named ([#83](https://github.com/underdos/ai-video-generator/issues/83)) ([4737cf4](https://github.com/underdos/ai-video-generator/commit/4737cf428f880088b1147d75b11e9758b7c4705e))
* **web,app:** Aset Niche card with upload route, delete warning ([#83](https://github.com/underdos/ai-video-generator/issues/83)) ([f82e495](https://github.com/underdos/ai-video-generator/commit/f82e4959cbaf46f6b9303c4bc2fb14592b27acec))
* **web:** Render card on the Production page: frames, ratio, resolution, queue note ([#82](https://github.com/underdos/ai-video-generator/issues/82)) ([af2f4d0](https://github.com/underdos/ai-video-generator/commit/af2f4d012aa1e3d7d524a2b73e3c29865005f04a))
* **web:** Revision Panel and per-Scene Claude call counts at the Coded Scenes gate ([#87](https://github.com/underdos/ai-video-generator/issues/87)) ([d25c647](https://github.com/underdos/ai-video-generator/commit/d25c64733bb6a1620e57cfb92646dcc0f40a4d13))
* **web:** Sumber visual and Coded Look cards with a live sample in the Niche editor ([#79](https://github.com/underdos/ai-video-generator/issues/79)) ([bdea3d6](https://github.com/underdos/ai-video-generator/commit/bdea3d6f6631c1344022dd38b7a49fdeffa6d840))
* **web:** the Production page shows each Coded Scene's state and a Title Card's reason ([#84](https://github.com/underdos/ai-video-generator/issues/84)) ([586b123](https://github.com/underdos/ai-video-generator/commit/586b1230469ebbae8ce2e1e676fbca6d13dcc493))


### Bug Fixes

* reuse the coded-aware pipeline strip after merging [#80](https://github.com/underdos/ai-video-generator/issues/80); clippy ([#81](https://github.com/underdos/ai-video-generator/issues/81)) ([5c9f1cf](https://github.com/underdos/ai-video-generator/commit/5c9f1cf6c3bc1a11a35e53b3f8a41390fcda7b86))
* **studio:** do not tell Claude about .glb assets until a Scene can load one ([#83](https://github.com/underdos/ai-video-generator/issues/83)) ([d32d7dd](https://github.com/underdos/ai-video-generator/commit/d32d7dd2ff600944a600ccc2b0903f08b19c57b2))
* **web:** drop the duplicated 'Scene N:' prefix in Coded Scenes gate rows ([#81](https://github.com/underdos/ai-video-generator/issues/81)) ([d65670c](https://github.com/underdos/ai-video-generator/commit/d65670c4079589a17e901b11d500bf333c23ad6c))

## [0.3.0](https://github.com/underdos/ai-video-generator/compare/v0.2.0...v0.3.0) (2026-12-07)


### Features

* **images:** Runware stills with Seedream 5.5 and 5.0 Flash, the new default ([33fabae](https://github.com/underdos/ai-video-generator/commit/33fabae01f6b578f2510821a259556dc0889e78f))
* **providers:** Google Gemini provider and Nano Banana 2 stills ([e26884d](https://github.com/underdos/ai-video-generator/commit/e26884da90615c590e441a9851fbb1b171f17c3b))
* **providers:** Google Omni Flash Motion Clips ([4b74362](https://github.com/underdos/ai-video-generator/commit/4b7436236ec40efeba86e434486b68498f84282a))
* **providers:** LLM Custom accounts on OpenAI-compatible endpoints ([#66](https://github.com/underdos/ai-video-generator/issues/66)) ([da52b2d](https://github.com/underdos/ai-video-generator/commit/da52b2d01521b59da6b4c3a3a37545b2036eaf02))
* **providers:** provider-qualified media model ids and cheaper fal models ([847414e](https://github.com/underdos/ai-video-generator/commit/847414e1a7660f26b6b594b2b7d93dd130c88f3f))
* **providers:** Runware provider with Provider Accounts and runware: model ids ([75da420](https://github.com/underdos/ai-video-generator/commit/75da4202562009dd6fcdf7a6ed3600525474e7bf))
* **quality:** Quality Check on LLM Custom with a vision test on choose ([39740b6](https://github.com/underdos/ai-video-generator/commit/39740b6dce4b5cea19afe6c84c4182bbe8ac00b9)), closes [#71](https://github.com/underdos/ai-video-generator/issues/71)
* **studio:** Claude subscription tokens as Provider Accounts; activating one resumes Productions waiting on the usage limit ([7ff9262](https://github.com/underdos/ai-video-generator/commit/7ff926266887f79fc5076b7438eda4ef3896c501))
* **studio:** out of credit stops the Production as "Kredit habis" ([cc0f73f](https://github.com/underdos/ai-video-generator/commit/cc0f73f83e890a6952c3f5670f8c27e8000d0855))
* **studio:** Provider Accounts, several named keys per provider with one active ([5465ad0](https://github.com/underdos/ai-video-generator/commit/5465ad0ac468211e24c8ea38b88f12f305b43f2c))
* **video:** Runware Motion Clips with Seedance Pro Fast and Kling 2.5 Turbo, the new default ([1be8c66](https://github.com/underdos/ai-video-generator/commit/1be8c66e1fb1614e49bb183011210fdd06410128))
* **web:** Niche editor model pickers grouped by provider with estimates ([cbd1072](https://github.com/underdos/ai-video-generator/commit/cbd107256c5044ec62d7f30cd9ef5f36a273ef32))
* **web:** Settings → API Keys lists Provider Accounts (S7-01) ([0df006d](https://github.com/underdos/ai-video-generator/commit/0df006d51e6c05ffb7eddcf966d8d74aec7894f7))
* **writer:** Penulisan on LLM Custom, per-task language model, Claude & LLM settings ([4414123](https://github.com/underdos/ai-video-generator/commit/44141238ea556bbc6e3e4d108893615b6f5b93d9)), closes [#70](https://github.com/underdos/ai-video-generator/issues/70)


### Bug Fixes

* **deps:** serde_json 1.0.157 for RUSTSEC-2026-0649 and -0650 ([653c144](https://github.com/underdos/ai-video-generator/commit/653c144b03d5d3dc79ba7a6d58a130748e7cf7a3))
* **google:** a Free Tier 429 is out of credit with the upgrade hint ([#67](https://github.com/underdos/ai-video-generator/issues/67)) ([de27b40](https://github.com/underdos/ai-video-generator/commit/de27b40b8d20683c2b75dc7a77c9ac8cad2f99b1))
* **providers:** send image_size 512 for Nano Banana 2 at 0.5K ([6aa6ae3](https://github.com/underdos/ai-video-generator/commit/6aa6ae30243828dde4b0f23972745120f52248af))
* **spec-4:** review behaviour fixes (no double billing, one choice per call) ([31a12e9](https://github.com/underdos/ai-video-generator/commit/31a12e9cbc0c21fa71535adb9b626d63d84363f6))
* **studio:** usage limit and Kredit habis name the account the call used ([5c4e3a2](https://github.com/underdos/ai-video-generator/commit/5c4e3a24d791e37dc82659f3454349faf1282ae1))
* **web:** read the per-task choice before moving ClaudeSettings apart ([e65d97f](https://github.com/underdos/ai-video-generator/commit/e65d97f2fca7b3671b39ad0dd321d2faa92c3c0a))

## [0.2.0](https://github.com/underdos/ai-video-generator/compare/v0.1.0...v0.2.0) (2026-12-06)


### Features

* **app:** reset-password command for a forgotten Operator password ([2dce1b5](https://github.com/underdos/ai-video-generator/commit/2dce1b57c07deb01cbf12b94048bd56b5e9874a6)), closes [#42](https://github.com/underdos/ai-video-generator/issues/42)
* Character References in the Storyboard ([#24](https://github.com/underdos/ai-video-generator/issues/24)) ([834ce2a](https://github.com/underdos/ai-video-generator/commit/834ce2a52a4261e1b6558ff09f1cdc1465e8107e))
* delivery notes on Lines, written by both Claude backends ([c8235fd](https://github.com/underdos/ai-video-generator/commit/c8235fd24bb9e5ca8e59919f49f8f972443b9cfb))
* **design:** add pen.dev nodes for the Quality Check card and decision ([45464b9](https://github.com/underdos/ai-video-generator/commit/45464b97aa831d8913ed2a36b44f36b49a075d22))
* failed Production screen with retry from the failing step ([f55c445](https://github.com/underdos/ai-video-generator/commit/f55c445f6c0bff5862fb10fdaa3fe4dd86e21d62))
* Final Video and Publish Kit page ([20cf4ef](https://github.com/underdos/ai-video-generator/commit/20cf4efe4ff004c45cdd21a0b5528d205e08f804))
* Idea Backlog with per-Niche expiry ([#18](https://github.com/underdos/ai-video-generator/issues/18)) ([b3b54f8](https://github.com/underdos/ai-video-generator/commit/b3b54f8a2b1a600555dd2ce878cbcc7e831785dc))
* Motion Clips, Video Budget estimate, and Downgrade ([5ede074](https://github.com/underdos/ai-video-generator/commit/5ede074dd126f6a027b8816c3ddd839fbe079e57))
* multi-voice dialogue Stories with a Cast and distinct Character voices ([#23](https://github.com/underdos/ai-video-generator/issues/23)) ([5a958f6](https://github.com/underdos/ai-video-generator/commit/5a958f6a47f25dd2494af982565e3f86de3c47b7))
* **music:** generated Background Music with library fallback and ducking level ([#29](https://github.com/underdos/ai-video-generator/issues/29)) ([519f774](https://github.com/underdos/ai-video-generator/commit/519f774542605ca79f3b49a3e8fe9b56ecc87f54))
* Narrator voicing with ElevenLabs and duration fit ([7f17f1f](https://github.com/underdos/ai-video-generator/commit/7f17f1f161ce28e8f4557d635836e16dc6b86eb2))
* Niche list, empty state, and general editor ([d9d8e0e](https://github.com/underdos/ai-video-generator/commit/d9d8e0e400f73955f79e13c5612ee56c4fff3835))
* Niche style and voice settings (Gaya & Suara tab) ([4c57e02](https://github.com/underdos/ai-video-generator/commit/4c57e0251721f6708a2c65af660d26b9085685a0))
* operator setup wizard, login with lockout, and access guard ([86d3518](https://github.com/underdos/ai-video-generator/commit/86d35180f8cff40b1d07915d89c8772d5e1ca14b)), closes [#4](https://github.com/underdos/ai-video-generator/issues/4)
* pause for a budget decision when Downgrade cannot meet the Video Budget ([#27](https://github.com/underdos/ai-video-generator/issues/27)) ([e3e7b2c](https://github.com/underdos/ai-video-generator/commit/e3e7b2ca29cca6baf6d1150dc9690fe05cbc9ac4))
* Production pipeline with job queue, spending ledger, stand-ins, and compositor ([465fb23](https://github.com/underdos/ai-video-generator/commit/465fb239d8177e2e614a8c84c6516e1be4397bd1))
* Productions dashboard, two-Production cap, and live progress ([72ea2cb](https://github.com/underdos/ai-video-generator/commit/72ea2cb7a2cb61606c520b142f873123d785584c))
* **productions:** override the Narrator voice for a single Production ([ddd348a](https://github.com/underdos/ai-video-generator/commit/ddd348ab32ef42310f4607fba0d469173d8c0050))
* Produksi Baru modal, Production detail page, and worker loop ([4d5e414](https://github.com/underdos/ai-video-generator/commit/4d5e414b4354d1b2936298ee84ad9444e2c513fa))
* project skeleton with serve/work roles, migrations, health, and app shell ([f42309e](https://github.com/underdos/ai-video-generator/commit/f42309ee36c150594784094bda4425144ba7c415))
* provider API keys tested on save, encrypted, and shown masked ([da546ae](https://github.com/underdos/ai-video-generator/commit/da546ae2a3cfce63119ecc50359659e1ce6f48c0)), closes [#5](https://github.com/underdos/ai-video-generator/issues/5)
* **providers:** Azure Speech voices and provider-qualified voice ids ([cf1babf](https://github.com/underdos/ai-video-generator/commit/cf1babf1bb5cc930d87d03ca4b913ab3f7f70b5f))
* **providers:** Claude Code CLI adapter for the subscription backend ([9c7b7d0](https://github.com/underdos/ai-video-generator/commit/9c7b7d0dfd5ecb961fefe362ab9313b95ffa5bd1))
* Quality Check per Scene with retry, Downgrade, and pause ([#28](https://github.com/underdos/ai-video-generator/issues/28)) ([d55c418](https://github.com/underdos/ai-video-generator/commit/d55c41847cfd624c36a27616db250511e4370332))
* real assembly with Animated Still motion, Captions, and library music ([7dbdf8a](https://github.com/underdos/ai-video-generator/commit/7dbdf8aa81e05cef72d47a23e3c585efaea77ac8))
* Recording Gate, "Suara saya" voice and teleprompter ([#49](https://github.com/underdos/ai-video-generator/issues/49)) ([c7ee018](https://github.com/underdos/ai-video-generator/commit/c7ee018507f1fd78f197c3337f06ec1cd4f929b1))
* Recurring Characters with Character References ([#22](https://github.com/underdos/ai-video-generator/issues/22)) ([7d908ed](https://github.com/underdos/ai-video-generator/commit/7d908ed243c2bceedc7d34a71f388b0ab872167e))
* **release:** release-please, GHCR image with SBOM and provenance, gated VPS deploy with rollback ([b0ac0fe](https://github.com/underdos/ai-video-generator/commit/b0ac0fe45283ad9a9be666544093df4f6323e202))
* reopen finished Productions and delete expired Working Files ([#31](https://github.com/underdos/ai-video-generator/issues/31)) ([f234ea7](https://github.com/underdos/ai-video-generator/commit/f234ea7ee60afbbd56831fa9ed137080bc85cc52))
* schedules per Niche ([#20](https://github.com/underdos/ai-video-generator/issues/20)) ([70f69e1](https://github.com/underdos/ai-video-generator/commit/70f69e113b752eacdff86f36776a9cadf7f1dcb7))
* **sfx:** Sound Effects per Scene, generated by ElevenLabs and placed in the mix ([#30](https://github.com/underdos/ai-video-generator/issues/30)) ([514628d](https://github.com/underdos/ai-video-generator/commit/514628d04081be2ed742b2bce29b8e08e38a651e))
* spending page and Monthly Spending Limit that halts production ([64f508b](https://github.com/underdos/ai-video-generator/commit/64f508bc6dd9a2cc2799e6dd54fa6a5f75aafe6b))
* Story writing with Claude and the Story Gate ([e8156f0](https://github.com/underdos/ai-video-generator/commit/e8156f0af68de1bcfaa43f47d7f214163624e6c6))
* Storyboard stills with fal.ai and the Storyboard Gate ([e8f682e](https://github.com/underdos/ai-video-generator/commit/e8f682e7b89f61fc9b66d5e58f29d8263cbb0915))
* **studio:** a Downgrade holds the Storyboard Gate on Autopilot ([da125c4](https://github.com/underdos/ai-video-generator/commit/da125c4bdbd1009b9debbe01177d97ed7b746a90))
* **studio:** Autopilot per Review Gate ([6305824](https://github.com/underdos/ai-video-generator/commit/6305824ed961a5a4534f26de5a86fdd28ed27932))
* **studio:** change the Operator password, signing out other sessions ([a3774d4](https://github.com/underdos/ai-video-generator/commit/a3774d46ca6be0b236a96dba72e2412afc97550d))
* **studio:** Claude backend choice, subscription token, usage-limit pause ([5891c27](https://github.com/underdos/ai-video-generator/commit/5891c2763b808c57eed61268a0390b1f036526da))
* **studio:** retry a failed Production from its failing step ([a351135](https://github.com/underdos/ai-video-generator/commit/a351135757f8435c444fb8883c8e643fd75dc746))
* **studio:** trend research and Idea Gate ([54979ab](https://github.com/underdos/ai-video-generator/commit/54979abf1255c841b843c42ff0d0e5a435a349bd))
* take cleanup with ffmpeg and word alignment ([#50](https://github.com/underdos/ai-video-generator/issues/50)) ([ee65711](https://github.com/underdos/ai-video-generator/commit/ee657116aadcd2655e235612e8310bb8eb7ade69))
* **telegram:** notifications and Idea/Story Gate actions from Telegram ([#21](https://github.com/underdos/ai-video-generator/issues/21)) ([108e5aa](https://github.com/underdos/ai-video-generator/commit/108e5aac75275c362218ba95b655f50b23877592))
* **web:** Idea Gate screens and research from Produksi Baru ([e01360b](https://github.com/underdos/ai-video-generator/commit/e01360b68952873a4995f106e277853ee7b21f19))
* **web:** Niche Editor Review Gate tab ([b1e5a65](https://github.com/underdos/ai-video-generator/commit/b1e5a658a0e1c3d680284ddbbba0f1b605ca6f42))
* **web:** Pengaturan · Claude tab, Claude-limit badge, CLI wiring ([6741547](https://github.com/underdos/ai-video-generator/commit/674154723fab6ec015038f4287858c9d1f343b28))
* **web:** Settings Password tab and Keluar in the Sidebar ([db21657](https://github.com/underdos/ai-video-generator/commit/db21657aae5fa3a87bd4cf78f99081b699c73b9b))
* **web:** voice pickers grouped by provider, with Azure previews ([8631304](https://github.com/underdos/ai-video-generator/commit/86313041389da75f8b717ffaa8bd873a7bd7620c))


### Bug Fixes

* address the spec [#41](https://github.com/underdos/ai-video-generator/issues/41) code review ([75badf6](https://github.com/underdos/ai-video-generator/commit/75badf634e645bc31da2c9f9b75ce41d01b1000a))
* **budget:** include the Background Music in the Video Budget estimate ([b8a9045](https://github.com/underdos/ai-video-generator/commit/b8a9045cad881183f9011fe8db9baa5d06af3405))
* bump yanked pin-project-lite 0.2.18 to 0.2.19 ([72cb2e9](https://github.com/underdos/ai-video-generator/commit/72cb2e918e0981faf4c01e57f8b0343f5215b0d5))
* let the Idea step through the spending limit on the subscription ([06fd05c](https://github.com/underdos/ai-video-generator/commit/06fd05c2e7a13c552c5fef39d0c193c35dea0806))
* **music:** fall back to the library when generation stays unavailable ([4ce500f](https://github.com/underdos/ai-video-generator/commit/4ce500fbd72ee2375d104f4d94146a04117a4075))
* **pipeline:** exact spending limit and per-provider concurrency for paid calls ([de6f6fc](https://github.com/underdos/ai-video-generator/commit/de6f6fc683110bebd1c26e5a3e64e4c0fdb13536))
* **pipeline:** pass the Storyboard Gate on Autopilot after a Downgrade ([0cc1018](https://github.com/underdos/ai-video-generator/commit/0cc1018d1bd45563ff55bad6581075d4ca40ce16))
* **studio:** retrying research that no source answered asks every source again ([9d05eb9](https://github.com/underdos/ai-video-generator/commit/9d05eb9c2e9d9b0ba3d51865279920fac1e0e875))
* **telegram:** link the chat only with a one-time code ([6c88994](https://github.com/underdos/ai-video-generator/commit/6c889948d6b65958d4fe9bbb562949ae8501f560))
* use the time crate instead of chrono ([5f1fc7c](https://github.com/underdos/ai-video-generator/commit/5f1fc7c7f294cbb91eccc98f2977435ec0dacb63)), closes [#4](https://github.com/underdos/ai-video-generator/issues/4)
* **web:** keep the Storyboard decision bar on one row at 1440 px ([29499ce](https://github.com/underdos/ai-video-generator/commit/29499ce92dfc84853baaf070a7157effc02091a8))
* **web:** show the Final Video length in whole seconds like the player ([4e19121](https://github.com/underdos/ai-video-generator/commit/4e191213d8d09edb6b4b5762a767a10a4c67e549))
* **web:** stop the reopen page re-rendering its live estimate without end ([c840274](https://github.com/underdos/ai-video-generator/commit/c840274c7f618546f34db8c7f162dfd08ad34d00))
