# Build from the workspace root: docker build -f server/Dockerfile .
FROM rust:1-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY . .
RUN cargo build --release --locked -p lastdose-server

FROM alpine:3.25
RUN apk upgrade --no-cache && adduser -D -H -u 10001 app && install -d -o app /data
COPY --from=build /src/target/release/lastdose-server /usr/local/bin/
USER app
ENV LASTDOSE_ADDR=0.0.0.0:24961 LASTDOSE_DATA=/data
HEALTHCHECK --interval=60s --timeout=3s CMD wget -qO- http://127.0.0.1:24961/healthz || exit 1
ENTRYPOINT ["lastdose-server"]
