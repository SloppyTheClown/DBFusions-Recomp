# the relay as a container, see "In a container" in README.md
FROM rust:1-alpine AS build
WORKDIR /relay
COPY Cargo.toml Cargo.lock ./
COPY src src
# the tests run on what is shipped
RUN cargo test --release --locked && cargo build --release --locked

FROM alpine:3
COPY --from=build /relay/target/release/fusions-relay /usr/local/bin/fusions-relay
# Unraid's nobody:users
USER 99:100
EXPOSE 24874
VOLUME /data
HEALTHCHECK --interval=60s --timeout=5s CMD wget -qO /dev/null http://127.0.0.1:24874/ || exit 1
ENTRYPOINT ["fusions-relay", "--listen", "0.0.0.0:24874", "--data", "/data"]
