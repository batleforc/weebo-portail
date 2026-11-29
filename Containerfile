# Two images from one file (RFC 0007 §8): `--target portal` and
# `--target operator`. Rust deps cached with cargo-chef; static musl
# binaries (rustls everywhere, no OpenSSL) on distroless static, non-root.
# Bases pinned by tag and digest.

# ── chef: Rust toolchain + cargo-chef ─────────────────────────────────────────
FROM docker.io/library/rust:1.100-slim-trixie@sha256:24516ae4487ab804e3db145c93f7240e58e225587ab9b7c62ea31a218727bf67 AS chef
# musl-tools: the C parts of ring build for the musl target. Pinned to
# trixie's version (hadolint DL3008); bump it with the base image.
RUN apt-get update && apt-get install -y --no-install-recommends musl-tools=1.2.5-3.1~deb13u1 \
    && rm -rf /var/lib/apt/lists/* \
    && rustup target add x86_64-unknown-linux-musl
RUN cargo install --locked cargo-chef@0.1.78
WORKDIR /build

# ── planner: workspace manifests → recipe.json ────────────────────────────────
FROM chef AS planner
COPY Cargo.toml Cargo.lock ./
COPY crates/ crates/
RUN cargo chef prepare --recipe-path recipe.json

# ── builder: dependencies (cached while recipe.json is unchanged), then sources ─
FROM chef AS builder
ENV CARGO_BUILD_TARGET=x86_64-unknown-linux-musl
COPY --from=planner /build/recipe.json recipe.json
RUN cargo chef cook --locked --release -p portal-http -p operator --recipe-path recipe.json
COPY Cargo.toml Cargo.lock ./
COPY crates/ crates/
RUN cargo build --locked --release -p portal-http -p operator

# ── ui-builder: the SPA, client generated from the committed spec ─────────────
FROM docker.io/library/node:24-slim@sha256:873f586f3794f52281bd039bf02c048a0be08fde619338f9941bad1eb6b34530 AS ui-builder
WORKDIR /ui
# Same version as ui/package.json `packageManager`; no install script runs.
RUN npm install -g --ignore-scripts pnpm@10.33.0
COPY ui/package.json ui/pnpm-lock.yaml ui/pnpm-workspace.yaml ./
RUN pnpm install --frozen-lockfile
COPY ui/ ./
# From ui/openapi.json, which the drift test keeps equal to the code: the UI
# stage does not wait for the Rust build.
RUN pnpm run generate && pnpm run build

# ── portal ────────────────────────────────────────────────────────────────────
FROM gcr.io/distroless/static-debian13:nonroot@sha256:8ce6dd87e9823c5b48dcfb2c8604714ccb351ce59607327bcc4957448da279b5 AS portal
COPY --from=builder /build/target/x86_64-unknown-linux-musl/release/portal /usr/local/bin/portal
COPY --from=ui-builder /ui/dist /app/ui/dist
EXPOSE 8080
# Numeric, as the chart's runAsUser (65532, distroless nonroot).
USER 65532:65532
ENTRYPOINT ["/usr/local/bin/portal"]

# ── operator ──────────────────────────────────────────────────────────────────
FROM gcr.io/distroless/static-debian13:nonroot@sha256:8ce6dd87e9823c5b48dcfb2c8604714ccb351ce59607327bcc4957448da279b5 AS operator
COPY --from=builder /build/target/x86_64-unknown-linux-musl/release/catalog-operator /usr/local/bin/catalog-operator
USER 65532:65532
ENTRYPOINT ["/usr/local/bin/catalog-operator"]
