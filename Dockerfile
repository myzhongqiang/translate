FROM rust:1-slim AS build
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release
FROM debian:bookworm-slim AS whisper
RUN apt-get update && apt-get install -y --no-install-recommends git cmake g++ make ca-certificates curl && rm -rf /var/lib/apt/lists/*
RUN git clone --depth 1 https://github.com/ggml-org/whisper.cpp /w && cd /w && cmake -B build -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF && cmake --build build -j4 --target whisper-cli
RUN curl -L -o /model.bin https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.bin
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ffmpeg ca-certificates python3 python3-pip curl bzip2 intel-media-va-driver mesa-va-drivers vainfo && rm -rf /var/lib/apt/lists/*
RUN pip install --no-cache-dir --break-system-packages sherpa-onnx
RUN mkdir -p /app/sensevoice && cd /tmp && curl -L -o sv.tar.bz2 https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17.tar.bz2 && tar xjf sv.tar.bz2 && cp sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17/model.int8.onnx sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17/tokens.txt /app/sensevoice/ && rm -rf /tmp/sv.tar.bz2 /tmp/sherpa-onnx-sense-voice*
WORKDIR /app
COPY --from=build /build/target/release/nbc-translate ./nbc-translate
COPY --from=whisper /w/build/bin/whisper-cli ./whisper-cli
COPY --from=whisper /model.bin ./model.bin
RUN curl -L -o font.ttf https://raw.githubusercontent.com/notofonts/noto-cjk/main/Sans/OTF/SimplifiedChinese/NotoSansCJKsc-Thin.otf
COPY sensevoice.py ./
VOLUME /data
EXPOSE 8080
CMD ["./nbc-translate"]
