# Thorn

[English](./README.md) | **简体中文**

专为 [Rose](https://github.com/BitrateLLC/Rose) **面板 Agent 模式** 打造的轻量级模块化控制面板 —— 基于 **TypeScript + Vue 3 + TailwindCSS v4 + daisyUI v5 + Rust + SQLite / PostgreSQL + 嵌入式 Migration 机制** 构建。

Thorn 通过持久化 WebSocket（`ws://` / `wss://`）与 `rose` Agent 对接，支持节点配置实时下发（`sync_nodes`）、用户热更新、节点运行状态与错误实时上报、带 ACK 确认的流量统计，以及将前端 `dist` 直接嵌入 Rust 单二进制与 Docker 镜像的一体化部署。

---

## 核心特性

- **原生对齐 Rose Agent 控制面协议（`GET /api/v1/agent/ws`）**：
    - 严格校验 `Authorization: Bearer <token>` 与 `X-Rose-Machine-Id: <machine_id>` 认证头。
    - 处理 Agent `hello` 握手并立即自动下发该机器最新的 `sync_nodes` 期望状态。
    - 持久化 `report_metrics` 增量数据（节点状态/错误、活跃连接、节点与用户流量、宿主机运行时长/负载/内存）并回复 `ack`，断线重连不丢不重。
    - 记录 Agent 在 `report_metrics.sync_errors` 中上报的下发失败（路由无效被拒的 `sync_nodes`、失败的 `update_users` / `update_routing`），机器状态显示为 `failed` 并写入同步日志，直到后续下发成功。
    - 保存节点、用户与路由时按 Rose Agent 的规则校验，Agent 会拒绝的配置直接返回 `400`。
    - 支持手动触发 `sync_nodes`、`force_report`。
    - 从面板升级各机器上的 Rose：查询官方最新版本，先升级一台，成功后每次最多同时升级 5 台，任何一台失败即停止。机器自行从官方仓库下载并校验，失败时恢复原版本；需要机器上的 Rose 支持 `upgrade` 指令。
- **完整覆盖 Rose 协议与传输层**：
    - 可视化配置表单 + 实时 `sync_nodes` JSON 预览，完整覆盖 Rose **16 种代理协议**（`vless`、`vmess`、`trojan`、`shadowsocks`、`snell`、`snell-v6`、`socks`、`http`、`mixed`、`dokodemo`、`anytls`、`naive`、`hysteria`、`hysteria2`、`tuic`、`masque`）与 **10 种传输层**（`tcp`、`ws`、`grpc`、`xhttp`、`httpupgrade`、`h2`、`quic`、`mkcp`、`obfs`、`shadowtls`），支持 TLS 1.3 与 REALITY 配置。
    - 新增、编辑、启停或删除节点时自动递增 `desired_revision` 并实时推送给在线 Agent。
- **IDC：售卖 Proxmox VE 云主机**：
    - 产品、IP 池、系统镜像、下单续费与升级配置，付款后由 [`Orris`](https://github.com/BitrateLLC/Orris) 自动开通，到期停机、超量限速。
    - 用户可以开关机、重装、改密码、做快照，看监控图表，在网页里打开控制台。控制台走 WebSocket（`/api/v1/idc/console/`），反向代理要放行。
    - 数据盘：在产品里填好每个步长的月价，用户就能加购、扩容、删除，重装系统时数据盘保留。只支持虚拟机，集群里的 Orris 也要是支持数据盘的版本。快照包含数据盘；备份默认不包含，可以在产品里打开。
    - 进度和取消：备份、迁移这类慢操作显示百分比。用户可以取消备份，管理员还可以取消迁移。
    - 硬盘用量：系统里装了 `qemu-guest-agent` 时，显示每个分区用了多少。
    - 附加 IP：在产品里填加购和更换 IPv4 的价格，用户自己下单。附加的 IP 要在系统里手动添加；同一台一天只能更换一次。
    - 按小时计费：在产品里填每小时价格。用户从余额里每次预付 24 小时，关机也计费；余额不够会停机，充值后自动开机；删除时退回没用完的整小时，也可以转成包月。本月已用的流量会算到下次买的同款上；被管理员停用的不能自己删除。超过「到期后自动删除」的天数同样会被删除。
    - 私有网络：在集群里选网桥和一段 VLAN，同一用户在同一集群的虚拟机就能走内网互通，每个用户一个 VLAN。多节点时交换机要放行这段 VLAN。网桥要打开 VLAN aware，否则没填 VLAN 的 IP 池不要和它共用网桥，不然客户能进入别人的内网。
    - 启动光盘：管理员在集群里挑选 PVE 上已有的 ISO，用户可以从中选一张启动。
    - 节点维护：停止往某个节点开通，或者把上面的云主机逐台迁走；迁不走的会列出原因。
    - 故障自动恢复：节点坏了，云主机在其他节点上自动启动。要有共享存储，并用 `--ha` 安装 Orris；在产品或单台云主机里打开。
    - 模板：在集群菜单里一键制作 Debian、Ubuntu、AlmaLinux、Rocky Linux 的模板，完成后自动加好镜像。
    - 配置核对：每 6 小时和 PVE 核对一次，被手动改过的会列出来，可以一键改回。硬盘变小这类改不回来的要手动处理。
    - 接管和清理：把 PVE 里手动建的机器变成某个用户的云主机，不用停机；已经从面板移除的云主机留下的机器和备份，可以在这里删除。
    - 占用过高：CPU 或上行带宽持续超过设定值时提醒管理员，可选自动限速，直到管理员解除。默认不检测。
    - 过户：管理员可以把云主机转给另一个用户。原用户可能还记得密码，过户后要让新用户改掉。按小时计费的要新用户自己开启自动扣费，否则已付的时间用完就停机。
    - 客户 API：用户在账号页新建密钥，请求时带上 `Authorization: Bearer thorn_…`。每个密钥每分钟最多 120 次，修改登录密码后全部失效。

        | 请求 | 作用 |
        | --- | --- |
        | `GET /api/v1/open/servers` | 列出云主机 |
        | `GET /api/v1/open/servers/{id}` | 查看一台 |
        | `POST /api/v1/open/servers/{id}/actions` | `{"kind": "start"}`，还可以是 `shutdown`、`reboot`、`stop`（强制关机）、`reset`（强制重启） |
- **SQLite / PostgreSQL + 事务化 Migration 机制**：
    - `backend/migrations/` 下的版本化 SQL 迁移脚本编译期嵌入 `thorn-data`，启动时按版本原子事务执行，并在 `_schema_migrations` 中校验 SHA-256 指纹。
    - 默认 SQLite：动态加载宿主机原生 SQLite 3 共享库（Linux `libsqlite3.so.0`、Windows 内置 `winsqlite3.dll`、macOS `libsqlite3.dylib`），编译 Rust 后端零 C 编译器依赖。
    - 可选 PostgreSQL（`THORN_DB_TYPE=postgres`）：纯 Rust 客户端，同样无需 libpq；表结构见 `backend/migrations/postgres/`。
- **灵活的交付与部署形态**：
    - **内置前端一体化二进制 / Docker（`--features embed-frontend`）**：编译期将前端构建产物 `dist/` 直接嵌入 `thorn-panel` 二进制，单进程默认监听 `8080` 端口。
    - **无前端托管纯后端二进制（默认）**：仅提供 API 与 WebSocket 控制面（也可通过 `THORN_STATIC_DIR` 挂载外部静态目录）。
    - **独立前端 `dist/` 产物包**：可直接部署至 Nginx / Caddy / CDN。里面是两个应用：`/admin/` 下找不到文件的路径返回 `admin/index.html`，其余返回 `index.html`。

---

## 架构与目录结构

```text
Thorn/
├── package.json                   # npm workspaces
├── apps/                          # Vue 3 + TypeScript + TailwindCSS v4 + daisyUI v5
│   ├── portal/                    # 前台：首页、登录、用户中心
│   └── admin/                     # 管理后台，网址都在 /admin 下
├── packages/
│   ├── api/                       # 请求客户端、接口和数据类型
│   ├── i18n/                      # 中英文切换和共用文字
│   ├── ui/                        # 通用组件、主题和字体
│   ├── shared/                    # 两个应用共用的业务代码：登录、账号安全、云主机操作、价格
│   └── vite-config/               # 共用的打包配置：小字体、预压缩
├── scripts/
│   ├── dev.js                     # 同时启动两个应用
│   └── build.js                   # 打包两个应用，合成一个 dist/
├── backend/                          # Rust Cargo Workspace（Data + Web 模块化单体）
│   ├── Cargo.toml                    # members = ["src/data", "src/idc-protocol", "src/web"]
│   ├── migrations/                   # SQLite 版本化 SQL 迁移脚本（postgres/ 下为 PostgreSQL 版）
│   │   ├── 0001_create_machines.sql
│   │   ├── 0002_create_nodes.sql
│   │   └── 0003_create_sync_logs.sql
│   └── src/
│       ├── data/                     # thorn-data：SQLite / PostgreSQL 驱动、迁移引擎与实体
│       │   └── src/{lib.rs, db.rs, migrations.rs, entities.rs, entities/*.rs}
│       ├── idc-protocol/             # thorn-idc-protocol：和 Orris 之间的消息，那边有一份同样的
│       └── web/                      # thorn-web：单向依赖 thorn-data
│           ├── build.rs              # 开启 `--features embed-frontend` 时嵌入根目录 dist/
│           ├── src/
│           │   ├── lib.rs            # 应用状态与路由装配
│           │   ├── main.rs           # 组合根入口
│           │   ├── shared/           # 跨模块共享基础设施（不引用 modules）
│           │   │   └── {embedded_frontend, errors, rose_protocol, security, startup}.rs
│           │   └── modules/          # 业务模块垂直切片
│           │       ├── agent/{controller, features, services}.rs
│           │       ├── machines/{contracts, controller, features, repositories}.rs
│           │       ├── nodes/{contracts, controller, features, repositories}.rs
│           │       └── system/{contracts, controller, features, repositories}.rs
│           └── tests/integration_test.rs
├── Dockerfile                        # 多阶段构建（内置前端 dist，监听 8080）
├── .github/workflows/
│   ├── ci.yml                        # 手动 workflow_dispatch 全量校验
│   └── release.yml                   # v* 标签发布：多架构 Docker 镜像 + Release 全产物
├── LICENSE                           # GNU GPL-3.0-only
├── README.md
└── README.zh-CN.md
```

---

## 快速开始

### 1. Docker 部署（推荐）

官方镜像已将前端 `dist` 内置到 `thorn-panel` 单二进制中，默认监听 `8080` 端口：

```bash
docker run -d --name thorn \
  --restart unless-stopped \
  -p 8080:8080 \
  -v thorn-data:/data \
  ghcr.io/<owner>/<repo>:latest
```

也可以本地直接从源码构建镜像：

```bash
docker build -t thorn:local .
docker run -d --name thorn -p 8080:8080 -v thorn-data:/data thorn:local
```

启动后打开面板创建管理员。初始化需要填写令牌，防止面板已经能被访问时被别人抢先注册：令牌是启动日志里的 `setup_token`（`docker logs thorn 2>&1 | grep setup_token`，每次重启会换新的）；设置了 `THORN_SETUP_TOKEN` 时就是它的值。

面板以用户 `10001` 运行。容器启动时会把 `/data` 的属主改成这个用户，旧镜像留下的数据卷可以直接用。数据库或日志目录不在 `/data` 下时，需要事先让用户 `10001` 可写；`THORN_BIND` 可能需要使用 1023 以上的端口。

默认使用 `/data/thorn.db` 里的 SQLite。改用 PostgreSQL 只需两个环境变量，例如 Docker Compose：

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

面板首次连上空库时会自动建表。已有的 SQLite 数据可以用 `import-sqlite` 一次性复制进 PostgreSQL：先停掉面板，再对同一个数据卷运行（目标库需为空，加 `--replace` 则覆盖已有内容）：

```bash
docker stop thorn
docker run --rm -v thorn-data:/data \
  -e THORN_DATABASE_URL=postgres://thorn:change-me@db-host:5432/thorn \
  ghcr.io/<owner>/<repo>:latest import-sqlite /data/thorn.db
```

复制在一个事务里完成（要么全部成功，要么什么都不写），保留所有 ID、密码与登录会话，并逐表核对行数。SQLite 文件本身不会被清空，切回 SQLite 只需改回 `THORN_DB_TYPE`。

### 2. 本地开发运行

**启动 Rust 后端**（默认监听 `0.0.0.0:8080`，SQLite 数据库位于 `backend/data/thorn.db`）：

```bash
cd backend
cargo run
```

**启动 Vue 3 前端热更新服务器**（自动代理 `/api` 与 WebSocket 至 `http://127.0.0.1:8080`）：

```bash
npm ci
npm run dev   # 两个应用都从 http://localhost:5173 打开，后台在 /admin
```

### 3. 从源码编译

需要 **Node.js 22.18+** 与 **Rust stable（2024 Edition）**（Linux 运行需安装 `libsqlite3-0`）：

```bash
# 1. 构建前端静态资源至根目录 ./dist
npm ci && npm run build

# 2. 编译「内置前端单二进制」（将根目录 dist/ 直接嵌入二进制）
cd backend
cargo build --release -p thorn-web --features embed-frontend

# 3. 编译「无前端托管纯后端二进制」
cargo build --release -p thorn-web

# 4. 运行测试（无托管模式 + 内置前端模式）
cargo test --workspace
cargo test -p thorn-web --features embed-frontend
```

### 4. 接入 Rose Agent

1. 打开 Thorn 面板（`http://127.0.0.1:8080`），点击 **「+ 添加机器」** 注册一台机器（例如 `hk-01`）。
2. 在弹窗的 **接入配置** 中复制生成的 `agent.json` 或直连命令行参数。
3. 启动 Rose 的 Agent 模式：

```bash
rose run -m agent -c agent.json
# 或直接使用命令行参数启动：
rose run -m agent \
  --panel "ws://127.0.0.1:8080/api/v1/agent/ws" \
  --machine-id "hk-01" \
  --token "<machine-token>"
```

Agent 上线后，在面板中新增、修改、启停或删除节点均会自动实时下发给 Rose Agent。

---

## 环境变量

| 环境变量                | 默认值                                           | 说明                                                  |
| :---------------------- | :----------------------------------------------- | :---------------------------------------------------- |
| `THORN_BIND`            | `0.0.0.0:8080`                                   | HTTP 与 WebSocket 监听地址                            |
| `THORN_DB_TYPE`         | `sqlite`                                         | 数据库类型：`sqlite` 或 `postgres`                    |
| `THORN_DB_PATH`         | `data/thorn.db`                                  | SQLite 数据库文件路径（`THORN_DB_TYPE=sqlite` 时）。IDC 的数据在旁边的 `thorn-idc.db`，备份时两个都要带上 |
| `THORN_DATABASE_URL`    | _(未设置)_                                       | PostgreSQL 连接串（`THORN_DB_TYPE=postgres` 时必填）  |
| `THORN_STATIC_DIR`      | _(未设置)_                                       | 可选外部前端静态目录（设置后优先于内嵌前端）          |
| `THORN_SQLITE_LIB`      | _(自动探测)_                                     | 可选自定义 SQLite 3 共享库路径                        |
| `THORN_LOG_FORMAT`      | `compact`                                        | 结构化日志格式：`compact` 或 `json`                   |
| `THORN_LOG_DIR`         | _(未设置)_                                       | 可选日志目录（开启后异步按天滚动落盘）                |
| `THORN_LOG_FILE_PREFIX` | `thorn.log`                                      | 滚动日志文件名前缀（仅在设置 `THORN_LOG_DIR` 时生效） |
| `THORN_SETUP_TOKEN`     | _(随机生成，见日志)_                             | 创建第一个管理员时要填的令牌；多个实例共用一个数据库时请设置 |
| `THORN_ALLOW_REGISTER`  | `false`                                          | 是否开放注册；在「系统设置」保存过一次后以页面开关为准 |
| `THORN_TURNSTILE`       | `true`                                           | 设为 `false` 时强制关闭 Cloudflare 人机验证，用于验证出问题、谁都登录不了的时候 |
| `TZ`                    | _(系统时区，容器里是 UTC)_ | 面板时区，如 `Asia/Shanghai`：按月付费的到期日和每月流量重置按它计算 |
| `RUST_LOG`              | `thorn_web=info,thorn_data=info,tower_http=warn` | 日志过滤级别                                          |

---

## CI 与发布

与 Rose 保持一致，推送到 `main` 分支（不带 tag）**不会**自动触发 CI，避免重复运行：

- [`.github/workflows/ci.yml`](./.github/workflows/ci.yml)：仅支持手动 `workflow_dispatch` 触发，用于在 `RUSTFLAGS="-D warnings"` 下运行前端构建、无托管/有托管双模式测试、Linux `amd64` / `arm64` 交叉编译与 Docker 构建校验。
- [`.github/workflows/release.yml`](./.github/workflows/release.yml)：推送 `v*` 标签（或手动 `workflow_dispatch`）时触发，完成全量测试后自动推送多架构 Docker 镜像（`linux/amd64` + `linux/arm64`，内置前端、监听 `8080`）至 GHCR，并在 GitHub Release 发布以下产物：
    - `thorn-<version>-linux-amd64.tar.gz` / `thorn-<version>-linux-arm64.tar.gz` — 内置前端 `dist` 的完整单二进制
    - `thorn-backend-<version>-linux-amd64.tar.gz` / `thorn-backend-<version>-linux-arm64.tar.gz` — 无前端托管的纯后端二进制
    - `thorn-frontend-<version>.tar.gz` — 前端构建产物 `dist/`
    - `SHA256SUMS.txt` — 所有压缩包的 SHA-256 校验文件

---

## 开源协议

本项目基于 **GNU General Public License v3.0（`GPL-3.0-only`）** 协议开源，详见 [LICENSE](./LICENSE)。
