FROM rust:1.101-slim-bookworm AS build
RUN apt-get update && apt-get install -y --no-install-recommends build-essential pkg-config && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY web ./web
COPY scripts ./scripts
RUN bash scripts/build-ui.sh
RUN cargo build --release --locked -p lowkye
FROM debian:bookworm-slim
RUN mkdir /data && chown 10001:10001 /data
COPY --from=build /src/target/release/lowkye /usr/local/bin/lowkye
USER 10001:10001
ENV LOWKYE_DATA=/data LOWKYE_BIND=0.0.0.0:8080
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/lowkye"]
CMD ["serve"]
