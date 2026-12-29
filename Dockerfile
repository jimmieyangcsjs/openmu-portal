# Stage 1: 编译 Release 二进制（启用 BuildKit 缓存与 Thin LTO 加速重编）
FROM rust:1-bookworm AS builder

WORKDIR /app

# 默认使用 thin LTO + 并行 codegen-units，显著缩短每次拉代码后的链接耗时；
# 如需极限体积可传入 --build-arg CARGO_PROFILE_RELEASE_LTO=true --build-arg CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
ARG CARGO_PROFILE_RELEASE_LTO=thin
ARG CARGO_PROFILE_RELEASE_CODEGEN_UNITS=4
ENV CARGO_PROFILE_RELEASE_LTO=${CARGO_PROFILE_RELEASE_LTO} \
    CARGO_PROFILE_RELEASE_CODEGEN_UNITS=${CARGO_PROFILE_RELEASE_CODEGEN_UNITS}

COPY Cargo.toml Cargo.lock* ./
COPY src ./src
COPY static ./static

RUN --mount=type=cache,id=portal-cargo-reg,target=/usr/local/cargo/registry \
    --mount=type=cache,id=portal-cargo-git,target=/usr/local/cargo/git \
    --mount=type=cache,id=portal-target,target=/app/target \
    mkdir -p /out \
    && touch src/main.rs \
    && cargo build --release \
    && cp /app/target/release/openmu-portal /out/openmu-portal

# Stage 2: 极简运行镜像
FROM debian:bookworm-slim

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --no-create-home --shell /usr/sbin/nologin portal \
    && mkdir -p /data \
    && chown -R portal:portal /data

WORKDIR /app
COPY --from=builder /out/openmu-portal /app/openmu-portal

USER portal
ENV LISTEN_ADDR=0.0.0.0:3000 \
    DATABASE_PATH=/data/portal.db \
    RUST_LOG=info

VOLUME ["/data"]
EXPOSE 3000

CMD ["/app/openmu-portal"]
