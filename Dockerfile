# syntax=docker/dockerfile:1
#
# One image for every role: `ai-video-generator` (serve + work, the default),
# `ai-video-generator serve`, or `ai-video-generator work`.

ARG RUST_VERSION=1
ARG DEBIAN_RELEASE=trixie

FROM rust:${RUST_VERSION}-${DEBIAN_RELEASE} AS build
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

FROM debian:${DEBIAN_RELEASE}-slim AS runtime
# ffmpeg is a runtime dependency of the worker (ADR-0001); curl serves the
# container health check.
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl ffmpeg \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --create-home --home-dir /app app
WORKDIR /app
COPY --from=build /out/ai-video-generator /usr/local/bin/ai-video-generator
COPY --from=build /out/site /app/site

ENV LEPTOS_OUTPUT_NAME=ai-video-generator \
    LEPTOS_SITE_ROOT=/app/site \
    LEPTOS_SITE_PKG_DIR=pkg \
    LEPTOS_SITE_ADDR=0.0.0.0:3000 \
    LEPTOS_ENV=PROD \
    RUST_LOG=info

USER app
EXPOSE 3000
# Only meaningful for roles that serve HTTP; `work`-only containers should
# override or disable it.
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
  CMD curl -fsS http://127.0.0.1:3000/health || exit 1

ENTRYPOINT ["ai-video-generator"]
