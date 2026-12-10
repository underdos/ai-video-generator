# syntax=docker/dockerfile:1
#
# One image for every role: `ai-video-generator` (serve + work, the default),
# `ai-video-generator serve`, or `ai-video-generator work`.
#
# Base images are pinned by digest so builds are reproducible; Dependabot
# (.github/dependabot.yml) bumps the digests. Keep both stages on the same
# Debian release so the binary's glibc matches the runtime.

FROM rust:1-trixie@sha256:a089a104fd16213868771886c1975112d67643045402da01cdce676090f1bd44 AS build
ARG CARGO_LEPTOS_VERSION=0.3.11
WORKDIR /src

RUN rustup target add wasm32-unknown-unknown \
 && curl -fsSL "https://github.com/leptos-rs/cargo-leptos/releases/download/v${CARGO_LEPTOS_VERSION}/cargo-leptos-x86_64-unknown-linux-gnu.tar.gz" \
    | tar -xz --strip-components=1 -C /usr/local/cargo/bin

COPY . .
# rust-toolchain.toml is honoured here; cargo-leptos fetches the Tailwind CLI,
# wasm-bindgen, and wasm-opt itself.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target,sharing=locked \
    cargo leptos build --release \
 && mkdir -p /out \
 && cp target/release/ai-video-generator /out/ \
 && cp -r target/site /out/site

# The Claude Code CLI for the subscription backend (ADR-0007), pinned to one
# version and checked against the SHA-256 in that release's manifest
# (https://downloads.claude.ai/claude-code-releases/<version>/manifest.json,
# platform linux-x64). To bump it, change both ARGs together. The image never
# holds a login: the Operator's token arrives per call from Settings → Claude.
FROM rust:1-trixie@sha256:a089a104fd16213868771886c1975112d67643045402da01cdce676090f1bd44 AS claude
ARG CLAUDE_CODE_VERSION=2.1.336
ARG CLAUDE_CODE_SHA256=5d3404165dbce2799e52375361a3704151c927cdb1c7d2b42ec7847aa21f26da
RUN curl -fsSL -o /usr/local/bin/claude \
      "https://downloads.claude.ai/claude-code-releases/${CLAUDE_CODE_VERSION}/linux-x64/claude" \
 && echo "${CLAUDE_CODE_SHA256}  /usr/local/bin/claude" | sha256sum -c - \
 && chmod 0755 /usr/local/bin/claude

# chrome-headless-shell for the Coded Scene renderer (ADR-0009), pinned to one
# Chrome for Testing version and checked against its SHA-256 (of
# https://storage.googleapis.com/chrome-for-testing-public/<version>/linux64/chrome-headless-shell-linux64.zip).
# To bump it, change both ARGs together: download the zip, run `sha256sum`,
# and run the renderer tests against the new binary first (docs/agents/spec-1/ENV.md).
FROM debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0 AS chrome
ARG CHROME_HEADLESS_SHELL_VERSION=159.0.8154.6
ARG CHROME_HEADLESS_SHELL_SHA256=77a6442fd3c8acd3bef9e1067fc26f5ef464277d22f0e8cb58dc3e4077a3e458
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl unzip \
 && curl -fsSL -o /tmp/chrome-headless-shell.zip \
      "https://storage.googleapis.com/chrome-for-testing-public/${CHROME_HEADLESS_SHELL_VERSION}/linux64/chrome-headless-shell-linux64.zip" \
 && echo "${CHROME_HEADLESS_SHELL_SHA256}  /tmp/chrome-headless-shell.zip" | sha256sum -c - \
 && unzip -q /tmp/chrome-headless-shell.zip -d /opt \
 && mv /opt/chrome-headless-shell-linux64 /opt/chrome-headless-shell \
 && chmod 0755 /opt/chrome-headless-shell/chrome-headless-shell

FROM debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0 AS runtime
# ffmpeg is a runtime dependency of the worker (ADR-0001), with DejaVu Sans for
# burned-in Captions; curl serves the container health check. The lib* packages
# are the shared libraries chrome-headless-shell links against (its own
# deb.deps, minus what the slim image already has); Scenes use bundled fonts.
# `upgrade` pulls in Debian security fixes released after the base image was built (Trivy fails the build on fixable HIGH/CRITICAL).
RUN apt-get update \
 && apt-get upgrade -y --no-install-recommends \
 && apt-get install -y --no-install-recommends ca-certificates curl ffmpeg fonts-dejavu-core \
      libasound2t64 libatk-bridge2.0-0t64 libatk1.0-0t64 libatspi2.0-0t64 libdbus-1-3 libdrm2 \
      libexpat1 libgbm1 libglib2.0-0t64 libnspr4 libnss3 libx11-6 libxcb1 libxcomposite1 \
      libxdamage1 libxext6 libxfixes3 libxkbcommon0 libxrandr2 \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --create-home --home-dir /app app \
 && install -d -o app -g app /app/data
WORKDIR /app
COPY --from=build /out/ai-video-generator /usr/local/bin/ai-video-generator
COPY --from=build /out/site /app/site
COPY --from=claude /usr/local/bin/claude /usr/local/bin/claude
COPY --from=chrome /opt/chrome-headless-shell /opt/chrome-headless-shell

ENV LEPTOS_OUTPUT_NAME=ai-video-generator \
    LEPTOS_SITE_ROOT=/app/site \
    LEPTOS_SITE_PKG_DIR=pkg \
    LEPTOS_SITE_ADDR=0.0.0.0:3000 \
    LEPTOS_ENV=PROD \
    DATA_DIR=/app/data \
    CLAUDE_BIN=/usr/local/bin/claude \
    CHROME_BIN=/opt/chrome-headless-shell/chrome-headless-shell \
    RUST_LOG=info

USER app
EXPOSE 3000
# Only meaningful for roles that serve HTTP; `work`-only containers should
# override or disable it.
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
  CMD curl -fsS http://127.0.0.1:3000/health || exit 1

ENTRYPOINT ["ai-video-generator"]
