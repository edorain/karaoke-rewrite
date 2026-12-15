FROM rust:1.100.1-trixie AS build
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN cargo build --locked --release -p karaoke-server
RUN curl --fail --silent --show-error --location \
        https://github.com/yt-dlp/yt-dlp/releases/download/2026.12.06/yt-dlp \
        --output /build/yt-dlp \
    && echo '72dc239eb5d7706361f166198753981d5353ef2d44672d0a5034a57ce595b26d  /build/yt-dlp' \
        | sha256sum --check

FROM node:24-trixie-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates ffmpeg mpv python3 socat \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /build/target/release/karaoke-server /usr/local/bin/karaoke-server
COPY --from=build /build/yt-dlp /usr/local/bin/yt-dlp
COPY deploy/docker/karaoke-tv-player /usr/local/bin/karaoke-tv-player
RUN chmod 0555 /usr/local/bin/karaoke-tv-player /usr/local/bin/yt-dlp
ENTRYPOINT ["/usr/local/bin/karaoke-server"]
