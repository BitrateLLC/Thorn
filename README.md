# Thorn

**English** | [简体中文](./README.zh-CN.md)

A lightweight, modular control panel for [Rose](https://github.com/BitrateLLC/Rose) in **Agent Mode** — built with **TypeScript + Vue 3 + TailwindCSS v4 + daisyUI v5 + Rust + SQLite / PostgreSQL + Embedded Migrations**.

Thorn communicates with `rose` agents over persistent WebSocket connections (`ws://` / `wss://`), providing real-time node configuration dispatch (`sync_nodes`), zero-downtime user updates, live node status & error reporting, traffic telemetry with ACK verification, and single-binary or Docker deployment with the frontend embedded directly inside the Rust executable.

---

## Key Features

- **Native Rose Agent Control Plane (`GET /api/v1/agent/ws`)**:
    - Strict compatibility with `rose-agent` headers (`Authorization: Bearer <token>` and `X-Rose-Machine-Id: <machine_id>`).
    - Handles agent `hello` handshakes and immediately pushes the machine's desired `sync_nodes` revision.
    - Persists `report_metrics` deltas (node status/errors, active connections, per-node & per-user traffic, host uptime/load/memory) and replies with `ack` so no traffic is lost or double-counted across reconnects.
    - Records the commands the agent reports in `report_metrics.sync_errors` (a `sync_nodes` refused for invalid routing, a failed `update_users` or `update_routing`): the machine shows `failed` and the sync log says why, until a later command succeeds.
    - Checks nodes, users and routing against Rose Agent's rules when they are saved, so a configuration the agent would refuse is a `400`.
    - Supports manual `sync_nodes` and `force_report` commands.
    - Upgrades Rose on the machines: looks up the newest official release, upgrades one machine first and then up to 5 at a time, and stops at the first failure. Each host downloads and verifies the release itself and goes back to the old one if it fails; the installed Rose must support the `upgrade` command.
- **Full Rose Protocol & Transport Coverage**:
    - Visual editor + live `sync_nodes` JSON preview for all **16 Rose proxy protocols** (`vless`, `vmess`, `trojan`, `shadowsocks`, `snell`, `snell-v6`, `socks`, `http`, `mixed`, `dokodemo`, `anytls`, `naive`, `hysteria`, `hysteria2`, `tuic`, `masque`) and **10 transports** (`tcp`, `ws`, `grpc`, `xhttp`, `httpupgrade`, `h2`, `quic`, `mkcp`, `obfs`, `shadowtls`), plus TLS 1.3 and REALITY settings.
    - Automatic `desired_revision` increment and real-time WebSocket dispatch whenever nodes are created, edited, toggled, or deleted.
- **IDC: Selling Proxmox VE Servers**:
    - Products, IP pools, system images, orders, renewals and upgrades. Once paid, [`Orris`](https://github.com/BitrateLLC/Orris) sets the server up; it is stopped when it expires and slowed down when its traffic is used up.
    - Customers start, stop and reinstall their servers, change passwords, take snapshots, see usage charts and open a console in the browser. The console is a WebSocket (`/api/v1/idc/console/`) that a reverse proxy has to let through.
    - Data disks: set a price per step in the product, and customers add, enlarge and delete disks that stay when they reinstall. Virtual machines only, and the cluster needs an Orris that knows them. Snapshots include them; backups only do if the product says so.
    - Progress: slow work such as backups and moves shows how far it is. Customers can cancel a backup, administrators also a move.
    - Disk usage: shows how full each partition is if `qemu-guest-agent` runs in the system.
    - Further addresses: set prices for adding and changing IPv4 addresses in the product, and customers order them on their own. An added address has to be set up inside the system by hand; a server can change one address a day.
    - Paying by the hour: set an hourly price in the product. Customers prepay 24 hours at a time from their balance, also while the server is off. It stops when the balance runs out and starts again after a top-up. Deleting it refunds the whole hours left, and it can be turned into a monthly one. Traffic used that month counts for the next server of the same product, and one an administrator suspended cannot be deleted by its owner. Servers that stay expired are deleted after the days set for that, like all others.
    - Private networks: pick a bridge and a range of VLANs in the cluster, and the virtual machines of one customer in that cluster reach each other on a VLAN of their own. With several nodes the switch has to let these VLANs through. Make the bridge VLAN aware; otherwise no IP pool without a VLAN may share it, or customers could get into the networks of others.
    - Boot discs: pick from the ISOs that are on PVE, and customers can start their servers from them.
    - Node maintenance: stop setting up servers on a node, or move the ones on it away one by one. Those that cannot move are listed with the reason.
    - Automatic recovery: if a node fails, its servers start on another one. Takes shared storage and an Orris installed with `--ha`; switch it on in the product or for a single server.
    - Templates: makes templates of Debian, Ubuntu, AlmaLinux and Rocky Linux from the cluster's menu, and adds the image for them.
    - Comparing: every 6 hours the servers are compared with PVE. What was changed by hand is listed and can be changed back with one click, but for things like a disk that grew.
    - Taking over and clearing up: turns machines made by hand in PVE into servers of a user without stopping them, and deletes machines and backups of servers that are no longer in the panel.
    - Busy servers: tells administrators when CPU or outgoing traffic stays above a limit, and can slow the server down until an administrator lifts it. Off by default.
    - New owners: administrators can hand a server to another user. The old owner may still know the password, so the new one should change it. A server paid by the hour is only charged to the new owner once they agree, and stops when the time that is paid is over if they do not.
    - API for customers: they create keys on the account page and send `Authorization: Bearer thorn_…`. A key may make 120 requests a minute, and changing the login password ends all of them.

        | Request | What it does |
        | --- | --- |
        | `GET /api/v1/open/servers` | Lists the servers |
        | `GET /api/v1/open/servers/{id}` | Shows one |
        | `POST /api/v1/open/servers/{id}/actions` | `{"kind": "start"}`, or `shutdown`, `reboot`, `stop` (force off), `reset` (force restart) |
- **SQLite / PostgreSQL + Transactional Migration Engine**:
    - Versioned SQL migrations under `backend/migrations/` are embedded into `thorn-data`, executed transactionally on startup, and verified via SHA-256 checksums in `_schema_migrations`.
    - SQLite by default: dynamically loads the host SQLite 3 shared library (`libsqlite3.so.0` on Linux, `winsqlite3.dll` on Windows, `libsqlite3.dylib` on macOS) — zero C compiler required to build the Rust backend.
    - Optional PostgreSQL (`THORN_DB_TYPE=postgres`) through a pure-Rust client, again without libpq; its schema lives in `backend/migrations/postgres/`.
- **Flexible Deployment Modes**:
    - **All-in-One Binary / Docker (`--features embed-frontend`)**: Embeds the compiled Vue 3 `dist/` directly into `thorn-panel` at build time and serves the panel + API + WebSocket on port `8080`.
    - **Standalone Backend Binary (default)**: Pure API + WebSocket backend (optionally serves external static files via `THORN_STATIC_DIR`).
    - **Standalone Frontend Bundle (`dist/`)**: Ready for Nginx / Caddy / CDN hosting. It holds two apps: serve `admin/index.html` for paths under `/admin/` that match no file, and `index.html` for the rest.

---

## Architecture & Directory Layout

```text
Thorn/
├── package.json                   # npm workspaces
├── apps/                          # Vue 3 + TypeScript + TailwindCSS v4 + daisyUI v5
│   ├── portal/                    # Public site: home, sign-in, user center
│   └── admin/                     # Admin console, served under /admin
├── packages/
│   ├── api/                       # HTTP client, endpoints and data types
│   ├── i18n/                      # Language switch and shared texts
│   ├── ui/                        # Generic components, theme and fonts
│   ├── shared/                    # Shared by both apps: sign-in, security, servers, prices
│   └── vite-config/               # Shared build setup: small fonts, precompression
├── scripts/
│   ├── dev.js                     # Starts both apps
│   └── build.js                   # Builds both apps into one dist/
├── backend/                          # Rust Cargo Workspace (Data + Web modular monolith)
│   ├── Cargo.toml                    # members = ["src/data", "src/idc-protocol", "src/web"]
│   ├── migrations/                   # Versioned SQLite SQL migrations (PostgreSQL ones in postgres/)
│   │   ├── 0001_create_machines.sql
│   │   ├── 0002_create_nodes.sql
│   │   └── 0003_create_sync_logs.sql
│   └── src/
│       ├── data/                     # thorn-data: SQLite / PostgreSQL drivers, migration runner, entities
│       │   └── src/{lib.rs, db.rs, migrations.rs, entities.rs, entities/*.rs}
│       ├── idc-protocol/             # thorn-idc-protocol: messages to and from Orris, which has the same copy
│       └── web/                      # thorn-web: depends strictly on thorn-data
│           ├── build.rs              # Embeds root dist/ when `--features embed-frontend` is set
│           ├── src/
│           │   ├── lib.rs            # AppState & router composition
│           │   ├── main.rs           # Composition root
│           │   ├── shared/           # Cross-cutting infrastructure (never imports modules)
│           │   │   └── {embedded_frontend, errors, rose_protocol, security, startup}.rs
│           │   └── modules/          # Vertical feature slices
│           │       ├── agent/{controller, features, services}.rs
│           │       ├── machines/{contracts, controller, features, repositories}.rs
│           │       ├── nodes/{contracts, controller, features, repositories}.rs
│           │       └── system/{contracts, controller, features, repositories}.rs
│           └── tests/integration_test.rs
├── Dockerfile                        # Multi-stage build (embedded frontend, exposes 8080)
├── .github/workflows/
│   ├── ci.yml                        # Manual workflow_dispatch full verification
│   └── release.yml                   # Tag v* release: multi-arch Docker + Release assets
├── LICENSE                           # GNU GPL-3.0-only
├── README.md
└── README.zh-CN.md
```

---

## Quick Start

### 1. Docker (Recommended)

The official image embeds the built frontend directly into the `thorn-panel` binary and listens on port `8080`:

```bash
docker run -d --name thorn \
  --restart unless-stopped \
  -p 8080:8080 \
  -v thorn-data:/data \
  ghcr.io/<owner>/<repo>:latest
```

Or build locally from source:

```bash
docker build -t thorn:local .
docker run -d --name thorn -p 8080:8080 -v thorn-data:/data thorn:local
```

Then open the panel and create the administrator. Setup asks for a token, so that nobody else can claim a panel that is already reachable: it is `setup_token` in the start-up log (`docker logs thorn 2>&1 | grep setup_token`; a restart makes a new one), or the value of `THORN_SETUP_TOKEN` if you set it.

The panel runs as user `10001`. On start, the container makes that user the owner of `/data`, so volumes from older images keep working. A database or log directory outside `/data` has to be writable for user `10001` already, and `THORN_BIND` may need a port above 1023.

SQLite at `/data/thorn.db` is the default. Switching to PostgreSQL takes two environment variables, for example with Docker Compose:

```yaml
services:
  thorn:
    image: ghcr.io/<owner>/<repo>:latest
    restart: unless-stopped
    ports: ["8080:8080"]
    environment:
      THORN_DB_TYPE: postgres
      THORN_DATABASE_URL: postgres://thorn:change-me@db:5432/thorn
    depends_on:
      db:
        condition: service_healthy
  db:
    image: postgres:17
    restart: unless-stopped
    environment:
      POSTGRES_USER: thorn
      POSTGRES_PASSWORD: change-me
      POSTGRES_DB: thorn
    volumes: [thorn-pg:/var/lib/postgresql/data]
    healthcheck:
      test: ["CMD-SHELL", "pg_isready -U thorn"]
      interval: 5s
volumes:
  thorn-pg:
```

The panel creates its tables on first start against an empty database. To bring existing SQLite data along, stop the panel and run `import-sqlite` against the same volume (the target must be empty; `--replace` overwrites it):

```bash
docker stop thorn
docker run --rm -v thorn-data:/data \
  -e THORN_DATABASE_URL=postgres://thorn:change-me@db-host:5432/thorn \
  ghcr.io/<owner>/<repo>:latest import-sqlite /data/thorn.db
```

The copy runs in one transaction (all or nothing), keeps every id, password and login session, and checks row counts table by table. The SQLite file is left as it is, so switching back only takes resetting `THORN_DB_TYPE`.

### 2. Local Development

**Start the Rust backend** (listens on `0.0.0.0:8080`, SQLite DB at `backend/data/thorn.db`):

```bash
cd backend
cargo run
```

**Start the Vue 3 dev server** (proxies `/api` and WebSocket to `http://127.0.0.1:8080`):

```bash
npm ci
npm run dev   # both apps at http://localhost:5173, the admin console under /admin
```

### 3. Build from Source

Requires **Node.js 22.18+** and **Rust stable (2024 Edition)** (plus runtime `libsqlite3-0` on Linux):

```bash
# 1. Build frontend assets to ./dist
npm ci && npm run build

# 2. Build all-in-one binary with embedded frontend
cd backend
cargo build --release -p thorn-web --features embed-frontend

# 3. Build standalone backend binary (no embedded frontend)
cargo build --release -p thorn-web

# 4. Run tests (both standalone and embedded-frontend modes)
cargo test --workspace
cargo test -p thorn-web --features embed-frontend
```

### 4. Connect a Rose Agent

1. Open the Thorn panel (`http://127.0.0.1:8080`) and click **Add Machine** (`hk-01`, etc.).
2. Open **Connect Config** to copy the generated `agent.json` or CLI command.
3. Start Rose in Agent mode:

```bash
rose run -m agent -c agent.json
# or directly via flags:
rose run -m agent \
  --panel "ws://127.0.0.1:8080/api/v1/agent/ws" \
  --machine-id "hk-01" \
  --token "<machine-token>"
```

Once connected, any node created, edited, toggled, or deleted in Thorn is automatically dispatched to the live Rose agent.

---

## Environment Variables

| Variable                | Default                                          | Description                                                                    |
| :---------------------- | :----------------------------------------------- | :----------------------------------------------------------------------------- |
| `THORN_BIND`            | `0.0.0.0:8080`                                   | HTTP & WebSocket listen address                                                |
| `THORN_DB_TYPE`         | `sqlite`                                         | Database engine: `sqlite` or `postgres`                                        |
| `THORN_DB_PATH`         | `data/thorn.db`                                  | Path to the SQLite database file (when `THORN_DB_TYPE=sqlite`). Servers sold under IDC live in `thorn-idc.db` next to it: back up both |
| `THORN_DATABASE_URL`    | _(unset)_                                        | PostgreSQL connection string (required when `THORN_DB_TYPE=postgres`)          |
| `THORN_STATIC_DIR`      | _(unset)_                                        | Optional external frontend `dist` directory (overrides embedded assets if set) |
| `THORN_SQLITE_LIB`      | _(auto)_                                         | Optional custom path to SQLite 3 shared library                                |
| `THORN_LOG_FORMAT`      | `compact`                                        | Structured log format: `compact` or `json`                                     |
| `THORN_LOG_DIR`         | _(unset)_                                        | Optional directory for non-blocking daily rolling log files                    |
| `THORN_LOG_FILE_PREFIX` | `thorn.log`                                      | Rolling log filename prefix when `THORN_LOG_DIR` is set                        |
| `THORN_SETUP_TOKEN`     | _(random, in the log)_                           | What creating the first administrator asks for; set it when several instances share a database |
| `THORN_ALLOW_REGISTER`  | `false`                                          | Public sign-up until 系统设置 is saved once; the switch there decides from then |
| `THORN_TURNSTILE`       | `true`                                           | `false` turns Cloudflare Turnstile off whatever 系统设置 says, in case nobody can sign in |
| `TZ`                    | _(system, UTC in the container)_                 | Panel time zone, such as `Asia/Shanghai`, for monthly terms and traffic resets |
| `RUST_LOG`              | `thorn_web=info,thorn_data=info,tower_http=warn` | Tracing log level filter                                                       |

---

## CI & Release

Consistent with Rose, pushing directly to `main` without a tag does **not** trigger CI automatically:

- [`.github/workflows/ci.yml`](./.github/workflows/ci.yml): Manual `workflow_dispatch` only — runs frontend build, workspace tests (standalone + embedded), Linux `amd64`/`arm64` cross-compilation, and Docker build verification under `RUSTFLAGS="-D warnings"`.
- [`.github/workflows/release.yml`](./.github/workflows/release.yml): Triggered on pushing a `v*` tag (or manual `workflow_dispatch`). Runs the full test suite, publishes a multi-arch (`linux/amd64`, `linux/arm64`) Docker image to GHCR (port `8080`, embedded frontend), and creates a GitHub Release containing:
    - `thorn-<version>-linux-amd64.tar.gz` / `thorn-<version>-linux-arm64.tar.gz` — All-in-one binary with embedded frontend
    - `thorn-backend-<version>-linux-amd64.tar.gz` / `thorn-backend-<version>-linux-arm64.tar.gz` — Standalone backend binary without embedded frontend
    - `thorn-frontend-<version>.tar.gz` — Built frontend `dist/` bundle
    - `SHA256SUMS.txt` — Combined SHA-256 checksums for all archives

---

## License

This project is licensed under the **GNU General Public License v3.0 (`GPL-3.0-only`)**. See [LICENSE](./LICENSE) for details.
