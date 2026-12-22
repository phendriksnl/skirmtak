# Multi-arch container image rond de statische SkirmTAK-binary (Docker, Podman, Unraid, Kubernetes).
# Gebruik met pre-gebouwde release-binaries in `dist/` (via `scripts/build.sh`):
#   docker build --platform linux/amd64 -t ghcr.io/phendriksnl/skirmtak:0.2.0 .
FROM gcr.io/distroless/static-debian12:nonroot

ARG TARGETARCH=amd64
COPY --chmod=0755 dist/skirmtak-x86_64 /tmp/skirmtak-amd64
COPY --chmod=0755 dist/skirmtak-aarch64 /tmp/skirmtak-arm64

# Kies per architectuur de juiste statische binary in één buildstage (zonder shell in runtime):
FROM scratch AS amd64-bin
COPY --from=0 /tmp/skirmtak-amd64 /skirmtak

FROM scratch AS arm64-bin
COPY --from=0 /tmp/skirmtak-arm64 /skirmtak

FROM ${TARGETARCH}-bin AS selected

FROM gcr.io/distroless/static-debian12:nonroot
COPY --from=selected --chmod=0755 /skirmtak /usr/local/bin/skirmtak

VOLUME ["/data"]
WORKDIR /data

# 8080: Webapp & API (first-startup web-wizard bij lege database)
# 8089: CoT over mTLS (ATAK / iTAK / WinTAK)
# 8443: Marti HTTPS API (data packages & sync)
# 8446: Certificaat-inschrijving (quick-connect)
# 8883: Ingebouwde MQTT/TLS broker
EXPOSE 8080 8089 8443 8446 8883

ENTRYPOINT ["/usr/local/bin/skirmtak", "--config", "/data/skirmtak.toml", "serve"]
