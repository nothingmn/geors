# geors-sidecar: the composed API over the geors engine.
#
# Build from the repository root, so the engine crates are in the build
# context:
#
#   docker build -f sidecar/Dockerfile -t geors-sidecar:local .
#
# The sidecar is its own Cargo workspace (`sidecar/Cargo.toml`) whose path
# dependencies point at `crates/*` in this repository; the root workspace
# (`geors-cli`) is not built here and its targets are not in the context.

FROM rust:1-slim-bookworm AS build
WORKDIR /src

# Only what the sidecar's build needs. `--locked` keeps the sidecar's own
# Cargo.lock authoritative, so an image build cannot quietly resolve a
# different axum/hyper than the one this was tested with.
COPY crates ./crates
COPY sidecar ./sidecar
RUN cd sidecar && cargo build --release --locked

# Distroless, non-root, no shell: the sidecar links the engine, so the
# container is one process and nothing else. chrono-tz embeds the timezone
# database, so no tzdata is needed at runtime.
FROM gcr.io/distroless/cc-debian12:nonroot

COPY --from=build /src/sidecar/target/release/geors-sidecar /usr/local/bin/geors-sidecar

ENV GEORS_DATA=/data \
    GEORS_BIND=0.0.0.0:2323 \
    GEORS_LOG=info

EXPOSE 2323
USER nonroot:nonroot
ENTRYPOINT ["/usr/local/bin/geors-sidecar"]
