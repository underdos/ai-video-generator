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

FROM debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0 AS runtime
# ffmpeg is a runtime dependency of the worker (ADR-0001), with DejaVu Sans for
# burned-in Captions; curl serves the
# container health check. `upgrade` pulls in Debian security fixes released
# after the base image was built (Trivy fails the build on fixable HIGH/CRITICAL).
RUN apt-get update \
 && apt-get upgrade -y --no-install-recommends \
 && apt-get install -y --no-install-recommends ca-certificates curl ffmpeg fonts-dejavu-core \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --create-home --home-dir /app app \
 && install -d -o app -g app /app/data
WORKDIR /app
COPY --from=build /out/ai-video-generator /usr/local/bin/ai-video-generator
COPY --from=build /out/site /app/site

ENV LEPTOS_OUTPUT_NAME=ai-video-generator \
    LEPTOS_SITE_ROOT=/app/site \
    LEPTOS_SITE_PKG_DIR=pkg \
    LEPTOS_SITE_ADDR=0.0.0.0:3000 \
    LEPTOS_ENV=PROD \
    DATA_DIR=/app/data \
    RUST_LOG=info

USER app
EXPOSE 3000
# Only meaningful for roles that serve HTTP; `work`-only containers should
# override or disable it.
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
  CMD curl -fsS http://127.0.0.1:3000/health || exit 1

ENTRYPOINT ["ai-video-generator"]
