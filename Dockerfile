# Stage 1: Build statically-linked release binary
FROM rust:1-alpine AS builder
RUN apk add --no-cache musl-dev gcc perl make
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY web ./web
RUN cargo build --release

# Stage 2: Minimal runtime image (~15 MB, ARM64 + AMD64)
FROM alpine:3.21
RUN apk add --no-cache ca-certificates tzdata
WORKDIR /app
COPY --from=builder /app/target/release/i36-controller /usr/local/bin/i36-controller
COPY --from=builder /app/web/locales /app/web/locales
RUN mkdir -p /data

ENV I36_BIND=0.0.0.0:8090
ENV I36_DB_PATH=/data/i36_controller.db

EXPOSE 8090
VOLUME ["/data"]

ENTRYPOINT ["/usr/local/bin/i36-controller"]
