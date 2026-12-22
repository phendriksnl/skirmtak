# SkirmTAK draaien met Docker, Podman, Unraid of Kubernetes

SkirmTAK is één statische Rust-binary met een ingebouwde **first-startup installatiewizard**.
Je hoeft geen losse database, Java of Python-runtime te draaien.

## 1. Docker Compose of Podman Compose (snelste start)

```sh
docker compose up -d
# of met Podman:
podman compose up -d
```

## 2. First-startup web-wizard

1. Open de container-log en kopieer de eenmalige setup-code:
   ```sh
   docker logs skirmtak | grep -i "setup"
   ```
2. Open **`http://<server-ip>:8080/`** in je browser.
3. Doorloop de automatische **first-use installatiewizard** (servernaam, eerste admin-account, spelers, optioneel openbaar meekijken & PMR446).
4. Daarna is je server direct klaar — alle gegevens, CA-certificaten, uploads, avatars en `skirmtak.toml` staan veilig in **`/data`**.

## 3. Unraid

Gebruik de template **`deploy/docker/unraid-template.xml`** (persistent pad `/mnt/user/appdata/skirmtak → /data`).

## 4. Kubernetes

```sh
kubectl apply -f deploy/docker/kubernetes.yaml
```

> Let op: gebruik `replicas: 1` en `strategy: Recreate` zolang SQLite de primaire opslag is.

## Poorten

| Poort | Protocol | Doel |
|---|---|---|
| `8080` | TCP | Webapp, REST-API & first-startup wizard |
| `8089` | TCP | CoT over mutual TLS (ATAK / iTAK / WinTAK) |
| `8443` | TCP | Marti HTTPS API (data packages & sync) |
| `8446` | TCP | Certificaat-inschrijving (quick-connect) |
| `8883` | TCP | Ingebouwde MQTT/TLS broker |
| `14550` | UDP (optioneel) | MAVLink → CoT drone-brug (`SKIRMTAK_MAVLINK_UDP=0.0.0.0:14550`) |
