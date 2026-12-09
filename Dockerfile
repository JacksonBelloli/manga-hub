# syntax=docker/dockerfile:1

FROM node:24-slim AS frontend
WORKDIR /app

COPY package.json package-lock.json tsconfig.json vite.config.ts ./
RUN npm ci

COPY public ./public
COPY resources ./resources
RUN npm run build

FROM rust:slim-bookworm AS backend
WORKDIR /app

RUN apt-get update \
    && apt-get install -y --no-install-recommends pkg-config libssl-dev ca-certificates \
    && rm -rf /var/lib/apt/lists/*

COPY Cargo.toml Cargo.lock build.rs ./
COPY src ./src
COPY database ./database
RUN cargo build --release --locked

FROM debian:bookworm-slim AS runtime
WORKDIR /app

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl libssl3 \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --create-home --uid 10001 mangahub

COPY --from=backend /app/target/release/manga-hub /app/manga-hub
COPY --from=frontend /app/public /app/public
COPY resources/views /app/resources/views

RUN mkdir -p /app/storage/app/mangas /app/storage/logs \
    && chown -R mangahub:mangahub /app

USER mangahub

ENV APP_ENV=production \
    APP_DEBUG=false \
    APP_BASE_PATH=/app \
    SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8000 \
    INERTIA_SSR=false

EXPOSE 8000

CMD ["./manga-hub"]
