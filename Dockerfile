# --- 빌드 단계 ---
FROM rust:1-slim-bookworm AS build
WORKDIR /src

# 의존성만 먼저 빌드해서 캐시한다. 소스만 바뀌면 이 층은 다시 쓰인다.
COPY Cargo.toml Cargo.lock ./
COPY crates/tk-core/Cargo.toml crates/tk-core/Cargo.toml
COPY crates/tk-cli/Cargo.toml crates/tk-cli/Cargo.toml
COPY crates/tk-bot/Cargo.toml crates/tk-bot/Cargo.toml
RUN for c in tk-core tk-cli tk-bot; do mkdir -p crates/$c/src && echo 'fn main() {}' > crates/$c/src/main.rs && touch crates/$c/src/lib.rs; done \
 && cargo build --release -p tk-bot -p tk-cli \
 && rm -rf crates/*/src

COPY crates crates
RUN touch crates/*/src/*.rs && cargo build --release -p tk-bot -p tk-cli

# --- 실행 단계 ---
FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates tzdata \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 --home-dir /data tk \
 && mkdir -p /data && chown tk /data

COPY --from=build /src/target/release/tk-bot /usr/local/bin/tk-bot
COPY --from=build /src/target/release/tk /usr/local/bin/tk

USER tk
ENV TK_DB=/data/tk.db
VOLUME /data
CMD ["tk-bot"]
