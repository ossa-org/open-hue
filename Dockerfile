# syntax=docker/dockerfile:1
FROM --platform=$BUILDPLATFORM rust:1.100-slim-bookworm AS plugin
ARG BUILDARCH TARGETARCH
ENV CARGO_TARGET_DIR=/bookworm
WORKDIR /src
RUN case "$TARGETARCH" in \
        amd64) debian=amd64 gcc=x86_64-linux-gnu rust=x86_64-unknown-linux-gnu ;; \
        arm64) debian=arm64 gcc=aarch64-linux-gnu rust=aarch64-unknown-linux-gnu ;; \
        arm) debian=armhf gcc=arm-linux-gnueabihf rust=armv7-unknown-linux-gnueabihf ;; \
        riscv64) debian=riscv64 gcc=riscv64-linux-gnu rust=riscv64gc-unknown-linux-gnu ;; \
        *) echo "there is no build for $TARGETARCH" >&2 && exit 1 ;; \
    esac \
    && echo "$rust" > /triple \
    && mkdir -p .cargo \
    && printf '[build]\ntarget = "%s"\n' "$rust" > .cargo/config.toml \
    && rustup target add "$rust" \
    && if [ "$BUILDARCH" != "$TARGETARCH" ]; then \
        apt-get update \
        && apt-get install -y --no-install-recommends "gcc-$(echo "$gcc" | tr _ -)" "libc6-dev-$debian-cross" \
        && printf '[target.%s]\nlinker = "%s-gcc"\n' "$rust" "$gcc" >> .cargo/config.toml; \
    fi
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/bookworm \
    cargo build --release --locked -p open-hue-plugin \
    && install -D "/bookworm/$(cat /triple)/release/open-hue-plugin" /package/bin/open-hue-plugin
COPY open-home.json LICENSE-MIT LICENSE-APACHE THIRD-PARTY-LICENSES.txt /package/
COPY web /package/web
RUN case "$TARGETARCH" in amd64) arch=x86_64 ;; arm64) arch=aarch64 ;; *) arch="$TARGETARCH" ;; esac \
    && mkdir /out \
    && tar -czf "/out/open-hue-open-home-linux-$arch.tar.gz" -C /package .

FROM scratch
COPY --from=plugin /out /
