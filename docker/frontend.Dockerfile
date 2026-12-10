# syntax=docker/dockerfile:1.7
#
# Frontend image: the SvelteKit static site behind nginx, which also proxies
# /api/ (REST and WebSocket) to the `backend` service.
#
# Build context is the repository root:
#   docker build -f docker/frontend.Dockerfile -t field-tactics-frontend .
#
# Stages:
#   1. wasm      Rust rules core -> WebAssembly (wasm-pack, target web)
#   2. site      pnpm install + SvelteKit static build
#   3. runtime   nginx serving the build

FROM rust:1-bookworm AS wasm

RUN rustup target add wasm32-unknown-unknown
RUN --mount=type=cache,id=field-tactics-cargo-registry,target=/usr/local/cargo/registry,sharing=locked \
    cargo install wasm-pack --version 0.13.1 --locked

WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY field-tactics-core/ field-tactics-core/
COPY field-tactics-wasm/ field-tactics-wasm/
# The server is a workspace member but is not built here: its manifest and an
# empty lib let the workspace and Cargo.lock resolve.
COPY field-tactics-server/Cargo.toml field-tactics-server/Cargo.toml
RUN mkdir -p field-tactics-server/src && : > field-tactics-server/src/lib.rs

RUN --mount=type=cache,id=field-tactics-cargo-registry,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,id=field-tactics-wasm-target,target=/app/target,sharing=locked \
    wasm-pack build field-tactics-wasm --release --target web --out-dir ../frontend/src/lib/pkg

# Any current LTS works; the pnpm version comes from frontend/package.json
# ("packageManager") through corepack.
FROM node:24-bookworm-slim AS site
ENV COREPACK_ENABLE_DOWNLOAD_PROMPT=0 \
    CI=true
RUN corepack enable

WORKDIR /app/frontend
COPY frontend/package.json frontend/pnpm-lock.yaml frontend/pnpm-workspace.yaml ./
# The shared accounts packages are vendored tarballs (scripts/vendor-accounts.mjs).
COPY frontend/vendor/ ./vendor/
RUN --mount=type=cache,id=field-tactics-pnpm-store,target=/root/.local/share/pnpm/store,sharing=locked \
    pnpm install --frozen-lockfile

COPY frontend/ ./
COPY --from=wasm /app/frontend/src/lib/pkg/ ./src/lib/pkg/
RUN pnpm build

# nginx's stable branch (even-numbered). Move to the next stable line when
# nginx publishes one.
FROM nginx:1.30-alpine AS runtime

RUN rm -rf /usr/share/nginx/html/*
COPY docker/nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=site /app/frontend/build/ /usr/share/nginx/html/

EXPOSE 80

# 127.0.0.1, not localhost: busybox wget resolves localhost to ::1 first.
HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
    CMD wget --quiet --spider http://127.0.0.1/healthz || exit 1

CMD ["nginx", "-g", "daemon off;"]
