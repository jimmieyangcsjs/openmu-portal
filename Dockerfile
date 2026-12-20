# Stage 1: 编译静态/精简 Release 二进制
FROM rust:1-bookworm AS builder

WORKDIR /app

# 先缓存依赖编译层
COPY Cargo.toml Cargo.lock* ./
RUN mkdir -p src static \
    && echo 'fn main() {}' > src/main.rs \
    && cargo build --release \
    && rm -rf src

# 复制真实源码与静态资源并编译
COPY src ./src
COPY static ./static
RUN touch src/main.rs && cargo build --release

# Stage 2: 极简运行镜像
FROM debian:bookworm-slim

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --no-create-home --shell /usr/sbin/nologin portal \
    && mkdir -p /data \
    && chown -R portal:portal /data

WORKDIR /app
COPY --from=builder /app/target/release/openmu-portal /app/openmu-portal

USER portal
ENV LISTEN_ADDR=0.0.0.0:3000 \
    DATABASE_PATH=/data/portal.db \
    RUST_LOG=info

VOLUME ["/data"]
EXPOSE 3000

CMD ["/app/openmu-portal"]
