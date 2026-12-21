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

FROM node:24-trixie-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl ffmpeg mpv fonts-noto-cjk python3 socat \
    && rm -rf /var/lib/apt/lists/*
COPY deploy/docker/karaoke-tv-player /usr/local/bin/karaoke-tv-player
COPY --chmod=0555 deploy/docker/karaoke-relay.py /usr/local/bin/karaoke-relay
RUN chmod 0555 /usr/local/bin/karaoke-tv-player
ENTRYPOINT ["/usr/local/bin/karaoke-server"]

FROM runtime AS instrumentals
ARG KARAOKE_TORCH_VARIANT=cu126
RUN apt-get update \
    && apt-get install -y --no-install-recommends python3-venv \
    && rm -rf /var/lib/apt/lists/* \
    && python3 -m venv /opt/karaoke-demucs \
    && /opt/karaoke-demucs/bin/pip install --no-cache-dir \
        --index-url "https://download.pytorch.org/whl/${KARAOKE_TORCH_VARIANT}" \
        "torch==2.8.0+${KARAOKE_TORCH_VARIANT}" "torchaudio==2.8.0+${KARAOKE_TORCH_VARIANT}" \
    && /opt/karaoke-demucs/bin/pip install --no-cache-dir demucs==4.0.1 soundfile==0.13.1 \
    && /opt/karaoke-demucs/bin/pip check \
    && mkdir /opt/karaoke-demucs/model \
    && curl --fail --silent --show-error --location \
        https://dl.fbaipublicfiles.com/demucs/hybrid_transformer/955717e8-8726e21a.th \
        --output /opt/karaoke-demucs/model/955717e8-8726e21a.th \
    && echo '8726e21a993978c7ba086d3872e7608d7d5bfca646ca4aca459ffda844faa8b4  /opt/karaoke-demucs/model/955717e8-8726e21a.th' \
        | sha256sum --check
COPY --chmod=0555 deploy/docker/karaoke-demucs.py /usr/local/bin/karaoke-demucs
COPY deploy/docker/karaoke_audio.py /usr/local/bin/karaoke_audio.py
RUN /usr/local/bin/karaoke-demucs --check
ENV KARAOKE_DEMUCS_VARIANT=${KARAOKE_TORCH_VARIANT}
COPY --from=build /build/target/release/karaoke-server /usr/local/bin/karaoke-server
COPY --from=build --chmod=0555 /build/yt-dlp /usr/local/bin/yt-dlp

FROM runtime AS roformer-deps
RUN apt-get update \
    && apt-get install -y --no-install-recommends build-essential python3-dev python3-venv \
    && rm -rf /var/lib/apt/lists/* \
    && python3 -m venv /opt/karaoke-roformer \
    && /opt/karaoke-roformer/bin/pip install --no-cache-dir \
        --index-url https://download.pytorch.org/whl/cu126 \
        torch==2.8.0+cu126 torchaudio==2.8.0+cu126 torchvision==0.23.0+cu126 \
    && /opt/karaoke-roformer/bin/pip install --no-cache-dir \
        audio-separator==0.49.1 onnxruntime==1.32.0 librosa==0.11.0 audioread==3.1.0 soundfile==0.13.1 \
    && /opt/karaoke-roformer/bin/pip check

FROM runtime AS instrumentals-roformer
COPY --from=roformer-deps /opt/karaoke-roformer /opt/karaoke-roformer
COPY --chmod=0555 deploy/docker/karaoke-roformer.py /usr/local/bin/karaoke-roformer
COPY deploy/docker/karaoke_audio.py /usr/local/bin/karaoke_audio.py
RUN /opt/karaoke-roformer/bin/python -c 'from audio_separator.separator import Separator; import soundfile, torch'
COPY --from=build /build/target/release/karaoke-server /usr/local/bin/karaoke-server
COPY --from=build --chmod=0555 /build/yt-dlp /usr/local/bin/yt-dlp

FROM runtime AS default
COPY --from=build /build/target/release/karaoke-server /usr/local/bin/karaoke-server
COPY --from=build --chmod=0555 /build/yt-dlp /usr/local/bin/yt-dlp
