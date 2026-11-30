# Leptos UI styled with Tailwind v4, built from pen.dev node IDs

The web UI is Leptos styled with Tailwind v4. The design source is `design/ai-video-studio.pen`. Design variables map 1:1 to CSS custom properties with the same names (`$accent` → `--accent`), and components use them through Tailwind arbitrary values (`bg-[var(--accent)]`), never hard-coded hex. UI tickets reference pen.dev node IDs, not images. Implementers read the node through the pen.dev MCP and may start from its `html-tailwind` export, which ports almost 1:1 into `view!` markup.

## Considered Options

- **Plain CSS / CSS modules, or a Rust-native styling crate**: every design value would have to be translated by hand. pen.dev's design-to-code export targets Tailwind, so Tailwind keeps the path from design to code shortest and most precise.
- **Screenshots in tickets**: rejected. Pictures drift from the design and can't be inspected for exact spacing, tokens, or component variants.

## Consequences

- The Leptos build needs the Tailwind v4 CLI step (for example, through cargo-leptos's Tailwind integration).
- Design nodes must be edited in place to keep their IDs stable. Tickets also cite the screen code (`S1-11`, and so on) as a fallback.
