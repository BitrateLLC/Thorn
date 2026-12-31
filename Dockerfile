# syntax=docker/dockerfile:1.7

# ---- Stage 1: Build the two Vue 3 apps (public site and admin console) ----
FROM node:22-alpine AS frontend-builder
WORKDIR /src
COPY package.json package-lock.json ./
COPY apps/admin/package.json ./apps/admin/
COPY apps/portal/package.json ./apps/portal/
COPY packages/api/package.json ./packages/api/
COPY packages/i18n/package.json ./packages/i18n/
COPY packages/shared/package.json ./packages/shared/
COPY packages/ui/package.json ./packages/ui/
COPY packages/vite-config/package.json ./packages/vite-config/
RUN npm ci
COPY tsconfig.base.json ./
COPY scripts/ ./scripts/
COPY packages/ ./packages/
COPY apps/ ./apps/
# 侧边栏显示的版本号；镜像里没有 .git，不传时显示 dev
ARG THORN_VERSION
RUN npm run build

# ---- Stage 2: Build Rust backend with embedded frontend dist ----
FROM rust:1-bookworm AS backend-builder
WORKDIR /src
COPY backend/ ./backend/
COPY --from=frontend-builder /src/dist ./dist
RUN cargo build --release --manifest-path backend/Cargo.toml -p thorn-web --features embed-frontend

# ---- Runtime base shared by source and prebuilt targets ----
FROM debian:bookworm-slim AS runtime-base
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates libsqlite3-0 tzdata \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 10001 thorn \
    && useradd --uid 10001 --gid thorn --no-create-home --home-dir /data --shell /usr/sbin/nologin thorn \
    && install -d -o thorn -g thorn /data
# 面板以 thorn 用户运行；入口脚本先把旧镜像用 root 写的数据卷改成它的
COPY --chmod=0755 docker-entrypoint.sh /usr/local/bin/docker-entrypoint.sh
WORKDIR /data
# 数据库：默认 SQLite（文件在 /data 卷里）；改用 PostgreSQL 时设
# THORN_DB_TYPE=postgres 和 THORN_DATABASE_URL=postgres://user:pass@host:5432/thorn
ENV THORN_BIND=0.0.0.0:8080 \
    THORN_DB_TYPE=sqlite \
    THORN_DB_PATH=/data/thorn.db \
    THORN_LOG_FORMAT=compact \
    RUST_LOG=thorn_web=info,thorn_data=info,tower_http=warn
VOLUME ["/data"]
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/docker-entrypoint.sh"]

# ---- Fast multi-arch CI target using prebuilt embedded binaries ----
FROM runtime-base AS runtime-prebuilt
ARG TARGETARCH
COPY docker-bin/linux-${TARGETARCH}/thorn-panel /usr/local/bin/thorn-panel
RUN chmod 0755 /usr/local/bin/thorn-panel

# ---- Default target: full multi-stage build from source ----
FROM runtime-base AS runtime
COPY --from=backend-builder /src/backend/target/release/thorn-panel /usr/local/bin/thorn-panel
RUN chmod 0755 /usr/local/bin/thorn-panel
