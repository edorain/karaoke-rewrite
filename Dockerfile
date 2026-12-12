FROM rust:1.100.1-trixie AS build
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN cargo build --locked --release -p karaoke-server

FROM debian:trixie-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends mpv socat \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /build/target/release/karaoke-server /usr/local/bin/karaoke-server
COPY deploy/docker/karaoke-tv-player /usr/local/bin/karaoke-tv-player
RUN chmod 0555 /usr/local/bin/karaoke-tv-player
ENTRYPOINT ["/usr/local/bin/karaoke-server"]
