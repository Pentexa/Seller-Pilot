# syntax=docker/dockerfile:1

# --- derleme aşaması ---
FROM rust:slim-bookworm AS builder
WORKDIR /app

COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY .sqlx ./.sqlx

# Sorgular derleme zamanında .sqlx üzerinden doğrulanır (canlı DB gerekmez).
ENV SQLX_OFFLINE=true
RUN cargo build --release --workspace

# --- çalışma aşaması ---
FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY --from=builder /app/target/release/sellerpilot-api /usr/local/bin/sellerpilot-api
COPY --from=builder /app/target/release/sellerpilot-worker /usr/local/bin/sellerpilot-worker
COPY --from=builder /app/target/release/keygen /usr/local/bin/sellerpilot-keygen
COPY --from=builder /app/target/release/migrate /usr/local/bin/sellerpilot-migrate

EXPOSE 8080
CMD ["sellerpilot-api"]
