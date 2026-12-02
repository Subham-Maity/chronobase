# Multi-stage Dockerfile for ChronoBase headless scheduler + web/metrics console
FROM rust:1.86-bookworm AS builder
WORKDIR /app
RUN apt-get update && apt-get install -y --no-install-recommends \
    libfontconfig1-dev libxkbcommon-dev libxkbcommon-x11-dev \
    libx11-dev libxcb1-dev libwayland-dev libgl1-mesa-dev \
    && rm -rf /var/lib/apt/lists/*
COPY . .
RUN cargo build --release --locked -p chronobase --no-default-features --features software

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends \
    postgresql-client mariadb-client sqlite3 redis-tools curl ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY --from=builder /app/target/release/chronobase /usr/local/bin/chronobase
VOLUME ["/data"]
EXPOSE 8080
ENTRYPOINT ["chronobase", "--data-dir", "/data"]
CMD ["--web", "--bind", "0.0.0.0:8080"]

