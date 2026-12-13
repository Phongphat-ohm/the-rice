# =============================================================================
# The Rice — Cloud Sync & REST API Server (the-rice-server)
# Multi-stage Rust release build targeting Managed PaaS (Railway / Fly.io / Render)
# =============================================================================

# --- Stage 1: Builder ---
FROM rust:1-slim-bookworm AS builder

WORKDIR /app

# Create a container-scoped workspace manifest excluding src-tauri (GUI crate)
RUN printf '[workspace]\nresolver = "2"\nmembers = ["crates/the-rice-core", "crates/the-rice-server"]\n\n[workspace.package]\nversion = "2.0.0"\nedition = "2021"\nauthors = ["The Rice Mill"]\n\n[workspace.dependencies]\nserde = { version = "1", features = ["derive"] }\nserde_json = "1"\nthiserror = "2"\nargon2 = "0.5"\nrand_core = { version = "0.6", features = ["std"] }\nchrono = { version = "0.4", features = ["serde"] }\nuuid = { version = "1", features = ["v7", "serde"] }\n' > Cargo.toml

# Copy workspace crates (including sqlx migrations)
COPY crates/the-rice-core crates/the-rice-core
COPY crates/the-rice-server crates/the-rice-server

# Build optimized release binary (uses pure-Rust rustls, no OpenSSL dev packages needed)
RUN cargo build --release -p the-rice-server --bin the-rice-server \
    && strip /app/target/release/the-rice-server

# --- Stage 2: Minimal Runtime ---
FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system therice \
    && useradd --system --gid therice --no-create-home therice

COPY --from=builder /app/target/release/the-rice-server /usr/local/bin/the-rice-server

USER therice

ENV PORT=8080
ENV RUN_MIGRATIONS=true
ENV LOG_FORMAT=json
ENV RUST_LOG=the_rice_server=info,tower_http=info

EXPOSE 8080

HEALTHCHECK --interval=30s --timeout=5s --start-period=15s --retries=3 \
    CMD curl -fsS "http://127.0.0.1:${PORT:-8080}/health" || exit 1

ENTRYPOINT ["/usr/local/bin/the-rice-server"]
