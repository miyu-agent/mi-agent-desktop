# 编译和测试用的环境。发行版在 Ubuntu 22.04（glibc 2.35）里编译，在更新的系统上都能运行；测试要新一些的 git，用 Ubuntu 26.04。
ARG BASE=ubuntu:22.04
FROM $BASE
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update -q && apt-get install -qy --no-install-recommends ca-certificates curl git python3 python3-cairo python3-pil gcc lld libc6-dev pkg-config \
    libwayland-dev libxkbcommon-dev libharfbuzz-dev libfreetype-dev libfontconfig-dev \
    libturbojpeg0-dev librsvg2-2 libgdk-pixbuf-2.0-0 libxml2-utils fonts-noto-cjk fonts-noto-color-emoji fonts-dejavu imagemagick procps && rm -rf /var/lib/apt/lists/*
ARG RUST=1.101.0
ENV RUSTUP_HOME=/opt/rustup PATH=/opt/cargo/bin:$PATH
RUN curl -sSf https://sh.rustup.rs | CARGO_HOME=/opt/cargo sh -s -- -y --profile minimal --default-toolchain $RUST
WORKDIR /src
