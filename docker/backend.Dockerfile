# syntax=docker/dockerfile:1.7
#
# Backend image: the Field Tactics game server only.
#
# Build context is the repository root:
#   docker build -f docker/backend.Dockerfile -t field-tactics-server .
#
# The WASM crate is part of the Cargo workspace but has nothing to do with the
# server, so only its manifest is copied (with an empty lib) to let the
# workspace and Cargo.lock resolve without building wasm-bindgen.

FROM rust:1-bookworm AS build
WORKDIR /app

# Recorded in every replay so a bundle names the engine that produced it,
# e.g. --build-arg ENGINE_BUILD=$(git rev-parse --short HEAD).
ARG ENGINE_BUILD=dev
ENV ENGINE_BUILD=${ENGINE_BUILD}

COPY Cargo.toml Cargo.lock ./
COPY field-tactics-core/ field-tactics-core/
COPY field-tactics-server/ field-tactics-server/
COPY field-tactics-wasm/Cargo.toml field-tactics-wasm/Cargo.toml
RUN mkdir -p field-tactics-wasm/src && : > field-tactics-wasm/src/lib.rs

RUN --mount=type=cache,id=field-tactics-cargo-registry,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,id=field-tactics-server-target,target=/app/target,sharing=locked \
    cargo build --release --locked --package field-tactics-server \
    && cp target/release/field-tactics-server target/release/game-admin /usr/local/bin/ \
    && mkdir -p /state

# A static busybox is the only extra program in the runtime image; it provides
# wget for the health check.
FROM busybox:1.37-musl AS tools

# distroless/cc: glibc and libgcc, no shell, no package manager, non-root user.
FROM gcr.io/distroless/cc-debian12:nonroot AS runtime

COPY --from=tools /bin/busybox /busybox
COPY --from=build /usr/local/bin/field-tactics-server /usr/local/bin/field-tactics-server
# Deploys quiesce the server around a snapshot with
# `docker exec <service> game-admin quiesce|release`; it talks to the admin
# listener on 127.0.0.1:9090, which is never published.
COPY --from=build /usr/local/bin/game-admin /usr/local/bin/game-admin
# An empty directory the server may write to. Mount a volume here and set
# STATE_DIR=/var/lib/field-tactics to keep games across restarts; a new named
# volume takes this directory's owner (nonroot, uid 65532).
COPY --from=build --chown=65532:65532 /state /var/lib/field-tactics

ENV FIELD_TACTICS_PORT=8080 \
    FIELD_TACTICS_CORS_ORIGIN="" \
    RUST_LOG="field_tactics_server=info,tower_http=info"

EXPOSE 8080

# 127.0.0.1, not localhost: busybox wget resolves localhost to ::1 first.
# Exec form cannot expand variables, so this assumes the default port.
HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
    CMD ["/busybox", "wget", "--quiet", "--output-document=/dev/null", "http://127.0.0.1:8080/api/health"]

# Run with `init: true` (docker run --init) so signals and zombies are handled;
# the server itself shuts down gracefully on SIGTERM.
USER nonroot
ENTRYPOINT ["/usr/local/bin/field-tactics-server"]
