# Rust orchestrator, AI models via external APIs, ffmpeg for compositing

"Full Rust" means every line of code we write is Rust (Axum server, Leptos UI, background worker). It does not mean running models in Rust: the LLM, image, video, voice, and music models are called over HTTP APIs, and the **Final Video** is composited by shelling out to the `ffmpeg` binary. Good generative video models are only available through hosted APIs or GPU-heavy Python stacks, so running them in-process (candle/burn) would cost far more and give worse results.

## Consequences

- `ffmpeg` is a required runtime dependency of the worker, even though it is not Rust.
- Provider quality, pricing, and outages are outside our control. Each provider sits behind a Rust trait so a model can be swapped without touching the pipeline.
- Partly superseded by [ADR-0007](0007-claude-through-the-subscription-cli.md): Claude can also run through the Operator's subscription with the Claude Code CLI, a second external binary next to `ffmpeg`.
