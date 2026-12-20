# OpenMU Portal — 简体中文玩家门户与运营控制台

基于 **Rust（`Axum 0.8` + `Tokio` + `reqwest/rustls` + `sqlx/SQLite & PostgreSQL`）** 构建的轻量级 **OpenMU 简体中文玩家门户、兑换码系统与 8 模块运营控制台**。

编译产物为单个精简二进制文件（非 root 容器运行），**零外部 CDN、无 Node.js / Python 运行时依赖**，常驻内存约 5～15 MB，适合家用 Linux / Rocky Linux 服务器通过 Docker + Portainer + Nginx Proxy Manager 部署。

![Rust](https://img.shields.io/badge/Rust-2021-orange)
![Axum](https://img.shields.io/badge/Axum-0.8-blue)
![Language](https://img.shields.io/badge/%E7%95%8C%E9%9D%A2-%E7%AE%80%E4%BD%93%E4%B8%AD%E6%96%87-success)
![Docker](https://img.shields.io/badge/Docker-Ready-2496ED)

---

## 目录

- [架构概览](#架构概览)
- [功能清单](#功能清单)
- [前置条件](#前置条件)
- [环境变量参考](#环境变量参考)
- [部署教程](#部署教程)
  - [第一步：在 OpenMU 后台创建 API 密钥](#第一步在-openmu-后台创建-api-密钥)
  - [第二步：部署容器（方式 A：Portainer 仓库构建 / 方式 B：本地构建 + Web Editor）](#第二步部署容器)
  - [第三步：配置 Nginx Proxy Manager HTTPS 反向代理](#第三步配置-nginx-proxy-manager-https-反向代理)
- [版本更新与数据备份](#版本更新与数据备份)
- [安全设计说明](#安全设计说明)
- [常见问题排查](#常见问题排查)
- [目录结构与本地测试](#目录结构与本地测试)

---

## 架构概览

```mermaid
flowchart LR
  User["玩家 / 管理员浏览器"] -->|"HTTPS"| NPM["Nginx Proxy Manager"]
  NPM -->|"Docker 内网 (npm_default)"| Portal["openmu-portal (Rust)"]
  Portal -->|"SQLite 持久化 (/data/portal.db)"| SQLite[("兑换码 / 公告 / 设置 / 审计")]
  Portal -->|"HTTP + X-Api-Key (npm_default)"| OpenMU["openmu-server (OpenMU API)"]
  Portal -.->|"可选直连 (独立内部网络)"| PG[("openmu-postgres (PostgreSQL)")]
```

- **默认模式（零侵入）**：仅通过 OpenMU 官方 HTTP API 通信（`Web Manager` 必填，`Cash Shop` / `Operator` 可选），无需连接游戏数据库即可使用注册、登录、改密、排行、活动、兑换码发币、公告、设置与审计功能。
- **增强模式（可选）**：接入 OpenMU PostgreSQL 所在内部网络并配置 `OPENMU_PG_URL`，额外解锁全量账号查询/筛选/批量封禁、账号与角色深度编辑、洗红名、地图传送、解散战盟以及安全删除角色与账号。**无需修改或重编译 OpenMU 镜像**，也不向宿主机或 `npm_default` 暴露数据库端口。

---

## 功能清单

### 界面与交互规范
- **100% 简体中文**，所有时间统一换算为**北京时间（UTC+8）**。
- **双视觉主题**：玩家前台为暗曜石 + 古铜金奇迹风格；运营控制台为 OLED 深石板侧边栏 App Shell 布局。
- **零外部资源**：内联 SVG 矢量图标（无 Emoji 图标）、纯 Rust 生成 SVG 图形验证码与近 7 天核销趋势柱状图。
- **现代交互细节**：`@container` 响应式堆叠表格、原生 `<dialog>` 二次确认弹窗（破坏性删除强制输入精确名称确认）、`:user-invalid` 交互后表单校验与 `aria-live` 无障碍播报、Toast 通知与 `prefers-reduced-motion` 适配。

### 玩家前台（8 个页面）

| 页面 | 路径 | 说明 |
| --- | --- | --- |
| 首页 | `/` | 实时总在线人数、各游戏线状态与负载条、置顶/分类公告流、近期定时活动、连接信息与客户端下载按钮 |
| 自助注册 | `/register` | 直连 OpenMU `/api/website/accounts`，内置图形验证码与 IP 限流；支持后台一键开关并自定义提示语 |
| 登录 | `/login` | 图形验证码、IP 限流、账号锁定 `Retry-After` 提示 |
| 个人中心 | `/account` | 账号状态、在线/离线挂机快照、角色列表与坐标、`WCoinC / WCoinP / 哥布林积分` 余额及待领取明细（需 `Cash Shop` 密钥）、修改密码、个人兑换记录 |
| 兑换码中心 | `/redeem` | 支持 **`WCoinC` / `WCoinP` / `GoblinPoints`**，原子预占 + 幂等 `reference` 防重刷 |
| 全服排行榜 | `/ranking` | 角色综合榜（支持职业系筛选）+ 小游戏积分榜（全部 / 近 7 天 / 近 30 天） |
| 角色档案 | `/characters/{name}` | 职业、等级、大师等级、转生、战盟与穿戴装备属性（套装 / 卓越 / 技能 / 镶嵌孔） |
| 活动预告 | `/events` | 各游戏线定时活动时间（UTC+8）与实时倒计时 |

### 管理员运营控制台（8 个模块）

| 模块 | 路径 | 依赖 | 主要能力 |
| --- | --- | --- | --- |
| 数据总览 | `/admin` | 基础 | 核心 KPI、纯 SVG 近 7 天核销趋势图、各线路负载、最新核销与管理操作动态 |
| 兑换码管理 | `/admin/codes` | 基础 | 批量生成（1～500 个）、一键复制 / 下载 TXT、多条件筛选（关键词/状态/币种/批次备注）、批量启用/停用/删除未使用码、按当前筛选导出 CSV 或 TXT |
| 资产发放与查询 | `/admin/grants` | 基础（查余额需 `Cash Shop`） | 手动直发与扣除商城币（扣除需二次确认）、支持 `?prefill=` 预填账号、实时查询三类币余额与发放记录 |
| 核销与发放日志 | `/admin/logs` | 基础 | 全量流水检索与状态筛选、导出 CSV、超时/待核对记录**一键幂等重试** |
| 账号与角色管理 | `/admin/accounts` | `OPENMU_PG_URL`（踢下线/改密需 `Operator`） | 账号分页搜索（账号名/邮箱/角色名）、批量解封/临时封禁/永久封禁、强制踢下线、编辑状态/禁言/邮箱/语言/安全码/仓库密码/扩展仓库/仓库金币、重置密码、**角色深度编辑**（状态/红名/PK/背包扩展/Zen/地图坐标/一键洗红/一键回勇者大陆/等级/大师/转生/五维/自由点）、**解散战盟**、**永久删除角色与账号** |
| 玩家与实时运维 | `/admin/players` | 基础（运维需 `Operator`） | 全服 Top 30 巡检与装备速查；解锁后支持推送全服金色公告、查询账号在线状态、封禁/解封离线账号、重置离线密码 |
| 公告与站点设置 | `/admin/announcements` | 基础 | 公告增删改查（分类 / 置顶 / 显示开关）；即时生效的站点标题、版本说明、连接域名端口、客户端下载地址、顶部横幅、注册/兑换开关（写入 SQLite，无需重启容器） |
| 操作审计日志 | `/admin/audit` | 基础 | 完整记录后台登录/失败、制码、发币/扣币、重试、公告与设置变更、封禁/踢线/改属性/删角/删号/解散战盟及来源 IP |

---

## 前置条件

1. 已部署包含 **`Web Manager`** API 密钥角色的最新 `MUnique/OpenMU` 服务端（若「权限角色」下拉框只有 `Viewer / Operator / Administrator / Cash Shop`，请先升级 OpenMU 镜像或从最新源码构建）。
2. 服务器已安装 Docker（以及可选的 Portainer 与 Nginx Proxy Manager），`openmu-portal` 能通过 Docker 网络访问 `openmu-server`。
3. （可选）如需启用 `/admin/accounts` 账号与角色管理及删除功能，需能够访问 OpenMU 的 PostgreSQL 容器（如 `openmu-postgres:5432`）。

---

## 环境变量参考

| 环境变量 | 必填 | 默认值 | 说明 |
| --- | :---: | --- | --- |
| `OPENMU_API_KEY` | **是** | — | OpenMU **`Web Manager`** 角色 API 密钥（`omu_...`） |
| `ADMIN_PASSWORD` | **是** | — | 门户 `/admin` 登录密码（至少 8 位） |
| `SESSION_SECRET` | **是** | — | 会话签名密钥（至少 32 字符，可用 `openssl rand -hex 32` 生成） |
| `OPENMU_API_BASE` | 否 | `http://openmu-server:8080/api/website` | OpenMU 网站 API 基础地址 |
| `OPENMU_ROOT_URL` | 否 | 自动从 `OPENMU_API_BASE` 推导 | OpenMU 根地址（用于 `Cash Shop` / `Operator` API） |
| `OPENMU_CASHSHOP_KEY` | 否 | 空 | OpenMU **`Cash Shop`** 角色 API 密钥，启用余额与待领取记录查询 |
| `OPENMU_OPERATOR_KEY` | 否 | 空 | OpenMU **`Operator`** 角色 API 密钥，启用全服公告、在线检测、强制踢下线、封禁与重置密码 |
| `OPENMU_PG_URL` | 否 | 空 | OpenMU PostgreSQL 连接串，如 `postgres://postgres:密码@openmu-postgres:5432/openmu` |
| `OPENMU_TIMEOUT_SECS` | 否 | `10` | 调用 OpenMU API 超时秒数（自动限制在 `3..=60`） |
| `LISTEN_ADDR` | 否 | `0.0.0.0:3000` | HTTP 监听地址与端口 |
| `DATABASE_PATH` | 否 | `/data/portal.db` | 门户自身 SQLite 文件路径 |
| `SITE_TITLE` | 否 | `奇迹MU 玩家门户` | 默认站点标题（可在后台动态覆盖） |
| `GAME_DOMAIN` | 否 | `mu.example.com` | 默认展示的游戏连接域名（可在后台动态覆盖） |
| `GAME_PORT` | 否 | `44406` | 默认展示的游戏连接端口（可在后台动态覆盖） |
| `CLIENT_DOWNLOAD_URL` | 否 | 空 | 客户端下载链接（仅允许 `http://` 或 `https://`） |
| `ANNOUNCEMENT` | 否 | 空 | 首页顶部横幅默认提示（可在后台动态覆盖） |
| `ALLOW_REGISTRATION` | 否 | `true` | 默认是否开放玩家自助注册（可在后台动态覆盖） |
| `COOKIE_SECURE` | 否 | `true` | 是否为 Cookie 添加 `Secure` 标记；HTTPS 反代保持 `true`，纯 HTTP 内网测试改 `false` |
| `TRUST_PROXY` | 否 | `true` | 是否信任反代传递的 `X-Forwarded-For` / `X-Real-IP` |
| `SESSION_TTL_HOURS` | 否 | `24` | 玩家登录会话有效期（小时，自动限制在 `1..=168`） |
| `TZ` | 否 | `Asia/Shanghai` | 容器时区 |
| `RUST_LOG` | 否 | `info` | 日志级别 |

---

## 部署教程

### 第一步：在 OpenMU 后台创建 API 密钥

进入 OpenMU 管理后台 → **API 密钥** → **创建 API 密钥**。

> 密钥明文（`omu_...`）**只在提交后显示一次**，请立刻复制保存；创建后无需重启 OpenMU。

1. **必填：`Web Manager` 密钥 → 填入 `OPENMU_API_KEY`**
   - **应用名称**：如 `portal-web`
   - **Allowed MCP tools**：留空
   - **Owner**：留空
   - **权限角色**：选择 **`Web Manager`**
   - **Valid for (days)**：`0`（永不过期；也可设为 `365` 并定期轮换）
   - 点击 **提交** 后会弹出第二个「**网站权限**」勾选框，**全部勾选 9 项后提交**：
     `Status`、`Register`、`Ranking`、`MiniGameRanking`、`Events`、`Character`、`Login`、`ChangePassword`、`CashShopGrant`
     （若不勾选，该密钥将没有任何接口权限；后续可在密钥列表右侧点「更改 / Change」调整。）
2. **可选（推荐）：`Cash Shop` 密钥 → 填入 `OPENMU_CASHSHOP_KEY`**
   - 权限角色选 **`Cash Shop`**，其余同上，提交后直接复制。
3. **可选（按需）：`Operator` 密钥 → 填入 `OPENMU_OPERATOR_KEY`**
   - 权限角色选 **`Operator`**，其余同上，提交后直接复制（权限较高，仅在需要全服公告、踢线、封禁、重置密码时创建）。

### 第二步：部署容器

#### 方式 A：Portainer Repository 一键构建（海外服务器推荐）

1. Portainer → **Stacks** → **Add stack**，Name 填 `openmu-portal`。
2. **Build method** 选 **Repository**：
   - **Repository URL**：`https://github.com/jimmieyangcsjs/openmu-portal.git`
   - **Repository reference**：`refs/heads/main`
   - **Compose path**：`docker-compose.yml`
3. 在 **Environment variables** 添加 `.env.example` 中的必填项（`OPENMU_API_KEY`、`ADMIN_PASSWORD`、`SESSION_SECRET`、`GAME_DOMAIN` 及可选密钥/数据库串）。
4. 若需启用 `OPENMU_PG_URL`，同时在 `docker-compose.yml` 为 `portal` 服务增加 OpenMU 数据库所在内部网络。
5. 点击 **Deploy the stack**。

#### 方式 B：服务器本地构建 + Portainer Web Editor（国内网络推荐）

1. **查看 OpenMU 内部数据库网络名**（如需启用 `/admin/accounts`）：
   ```bash
   docker inspect openmu-postgres --format '{{range $k,$v := .NetworkSettings.Networks}}{{$k}} {{end}}'
   ```
   记住输出（如 `openmu_openmu-internal`）。

2. **拉取仓库并本地构建镜像**（可按需使用 `https://gh-proxy.com` 加速 GitHub 拉取）：
   ```bash
   cd /opt/mu
   git clone https://gh-proxy.com/https://github.com/jimmieyangcsjs/openmu-portal.git
   cd /opt/mu/openmu-portal
   docker build -t openmu-portal-local:latest .
   ```
   > 若构建时下载 `crates.io` 依赖超时，可临时启用 RsProxy 源构建完成后还原：
   > ```bash
   > cat > ./cargo-config.toml <<'EOF'
   > [source.crates-io]
   > replace-with = 'rsproxy-sparse'
   > [source.rsproxy-sparse]
   > registry = "sparse+https://rsproxy.cn/index/"
   > EOF
   > cp Dockerfile Dockerfile.bak
   > sed -i 's|COPY Cargo.toml Cargo.lock\* ./|COPY Cargo.toml Cargo.lock* ./\nCOPY cargo-config.toml /usr/local/cargo/config.toml|' Dockerfile
   > docker build -t openmu-portal-local:latest .
   > mv Dockerfile.bak Dockerfile
   > rm -f ./cargo-config.toml
   > ```

3. **生成 `SESSION_SECRET`**：
   ```bash
   openssl rand -hex 32
   ```

4. **在 Portainer → Stacks → Add stack → Web editor** 粘贴以下 Compose（按需调整 `LISTEN_ADDR` 与 `openmu_db.name`）：
   ```yaml
   services:
     portal:
       image: openmu-portal-local:latest
       container_name: openmu-portal
       restart: unless-stopped
       networks:
         - proxy
         - openmu_db   # 如不使用 OPENMU_PG_URL 可删掉本行及底部 openmu_db 定义
       environment:
         TZ: Asia/Shanghai
         LISTEN_ADDR: 0.0.0.0:3000
         DATABASE_PATH: /data/portal.db
         SITE_TITLE: ${SITE_TITLE:-奇迹MU 玩家门户}
         GAME_DOMAIN: ${GAME_DOMAIN:-mu.example.com}
         GAME_PORT: ${GAME_PORT:-44406}
         CLIENT_DOWNLOAD_URL: ${CLIENT_DOWNLOAD_URL:-}
         ANNOUNCEMENT: ${ANNOUNCEMENT:-}
         ALLOW_REGISTRATION: ${ALLOW_REGISTRATION:-true}
         OPENMU_API_BASE: ${OPENMU_API_BASE:-http://openmu-server:8080/api/website}
         OPENMU_API_KEY: ${OPENMU_API_KEY}
         OPENMU_CASHSHOP_KEY: ${OPENMU_CASHSHOP_KEY:-}
         OPENMU_OPERATOR_KEY: ${OPENMU_OPERATOR_KEY:-}
         OPENMU_PG_URL: ${OPENMU_PG_URL:-}
         ADMIN_PASSWORD: ${ADMIN_PASSWORD}
         SESSION_SECRET: ${SESSION_SECRET}
         COOKIE_SECURE: ${COOKIE_SECURE:-true}
         TRUST_PROXY: ${TRUST_PROXY:-true}
         SESSION_TTL_HOURS: ${SESSION_TTL_HOURS:-24}
       volumes:
         - portal-data:/data
       logging:
         driver: json-file
         options:
           max-size: "10m"
           max-file: "3"

   volumes:
     portal-data:

   networks:
     proxy:
       external: true
       name: npm_default
     openmu_db:
       external: true
       name: openmu_openmu-internal
   ```
   在 **Environment variables** 填入实际值后点击 **Deploy the stack**。容器日志出现如下输出即表示启动成功：
   ```text
   OpenMU 玩家门户启动中：监听 0.0.0.0:3000，对接 http://openmu-server:8080/api/website，余额密钥=已启用，运维密钥=已启用，数据库直连=已启用
   ```

### 第三步：配置 Nginx Proxy Manager HTTPS 反向代理

在 NPM 新增 **Proxy Host**：
- **Domain Names**：例如 `play.example.com`（建议与 OpenMU 后台域名分开）
- **Scheme**：`http`
- **Forward Hostname / IP**：`openmu-portal`
- **Forward Port**：填写与 `LISTEN_ADDR` 一致的端口（如 `3000`）
- **SSL**：选择 HTTPS 证书，开启 **Force SSL** 与 **HTTP/2 Support**

访问地址：
- 玩家前台：`https://play.example.com/`
- 门户管理后台：`https://play.example.com/admin`

> 若仅在局域网通过纯 HTTP 访问调试，请在 Compose 中临时映射端口并将 `COOKIE_SECURE` 设为 `false`，否则浏览器不会保存非 HTTPS Cookie。

---

## 版本更新与数据备份

### 更新镜像（保留全部兑换码 / 公告 / 审计数据）

```bash
cd /opt/mu/openmu-portal
# 国内服务器首次可配置只读拉取加速（切勿用代理 URL 执行 git push）
# git remote set-url origin https://gh-proxy.com/https://github.com/jimmieyangcsjs/openmu-portal.git
git pull origin main
docker build -t openmu-portal-local:latest .
```

然后到 Portainer → **Stacks** → `openmu-portal` 点击 **Update the stack**（或进容器列表点 **Recreate**）。

### 备份 SQLite 数据

全部兑换码、核销记录、公告、动态站点设置与操作审计日志均存储在 Docker 卷 `portal-data` 中的 `/data/portal.db`，可通过以下方式导出备份：

```bash
docker cp openmu-portal:/data/portal.db ./portal-backup-$(date +%Y%m%d).db
```

---

## 安全设计说明

- **兑换码防重刷**：SQLite `BEGIN IMMEDIATE` 原子预占库存与唯一流水号 `portal-<uuid>`，调用 OpenMU 幂等接口；`4xx` 确定性失败自动回滚名额，超时 / `5xx` 标记为「待核对」，保留名额供管理员一键幂等重试，不双发也不吞码。
- **会话与表单安全**：HMAC-SHA256 签名 `HttpOnly` + `SameSite=Lax` Cookie、所有 POST 均做常量时间 CSRF 校验、纯 Rust SVG 验证码一次性消费、按 IP / 账号内存限流、所有动态 HTML 严格转义防 XSS。
- **数据库与删号安全**：PostgreSQL 不接入 `npm_default` 或宿主机端口；删号/删角/修改属性前若配置了 `OPENMU_OPERATOR_KEY` 会强制校验离线状态；删除账号、删除角色和解散战盟均需原生 `<dialog>` **输入精确名称二次确认** + 服务端再次校验 + 事务清理孤儿 `ItemStorage` + 审计日志留痕。
- **密钥管理**：请勿将 `OPENMU_API_KEY`、`OPENMU_CASHSHOP_KEY`、`OPENMU_OPERATOR_KEY`、`OPENMU_PG_URL`、`ADMIN_PASSWORD`、`SESSION_SECRET` 提交至仓库。如需进一步加固管理后台，可在 NPM 的 **Custom Locations** 为 `/admin` 配置 Access List 或内网 IP 白名单。

---

## 常见问题排查

- **OpenMU 下拉框没有 `Web Manager`？**
  旧版 Docker Hub 镜像不含 `Web Manager` 角色，请升级 `MUnique/OpenMU` 至最新版本。
- **配置了 `Web Manager` 但接口返回 `403`？**
  创建密钥后弹出的第二个「网站权限」勾选框未勾全，在 API 密钥列表右侧点「更改 / Change」补齐全部 9 项即可。
- **`OPENMU_PG_URL` 连接失败？**
  1. 确认 `openmu-portal` 与 `openmu-postgres` 在同一个 Docker 内部网络（用 `docker inspect openmu-postgres` 核对真实网络名）。
  2. 若数据库密码含有 `@` `:` `/` `?` `#` `%` 等特殊字符，需先做 URL 编码（例如 `@` → `%40`）。
- **删除账号或角色时提示「战盟盟主」无法删除？**
  先在账号详情页该角色所在行点击「解散」解散战盟，再执行删除。
- **修改角色属性或金币后又变回原样？**
  玩家处于在线状态时，退出游戏会用内存存档覆盖数据库。请先点击「强制踢下线」（需 `OPENMU_OPERATOR_KEY`）后再修改。
- **纯 HTTP 访问登录后又跳回登录页？**
  检查环境变量 `COOKIE_SECURE` 是否为 `true`；仅在 HTTPS 环境下使用 `true`，纯 HTTP 局域网测试请改为 `false`。

---

## 目录结构与本地测试

```text
openmu-portal/
├── Cargo.toml / Cargo.lock
├── Dockerfile                  # 多阶段构建（rust:1-bookworm → debian:bookworm-slim）
├── docker-compose.yml          # Portainer / Compose 模板
├── .env.example                # 环境变量示例
├── src/
│   ├── main.rs                 # 路由注册与优雅停机
│   ├── config.rs               # 环境变量加载与校验
│   ├── db.rs                   # SQLite（兑换码 / 日志 / 公告 / 设置 / 审计）
│   ├── openmu.rs               # OpenMU HTTP API 客户端（WebManager / CashShop / Operator）
│   ├── pg.rs                   # OpenMU PostgreSQL 直连管理（可选）
│   ├── handlers.rs             # 前台与 8 模块后台路由处理器
│   ├── views.rs                # 服务端 HTML 渲染（前后台双主题）
│   ├── icons.rs                # 内联 SVG 矢量图标
│   ├── i18n.rs                 # 简体中文映射与北京时间格式化
│   └── security.rs             # HMAC 令牌 / 常量时间比较 / 验证码 / 限流 / 校验
└── static/
    ├── style.css               # 暗金前台 & OLED 后台样式
    └── app.js                  # 确认弹窗 / 批量操作 / 校验播报 / Toast
```

运行本地单元测试：

```bash
cargo test
```

## 许可

本项目仅供学习、个人自建服务器与社区运维参考；OpenMU 游戏服务端版权归 [MUnique/OpenMU](https://github.com/MUnique/OpenMU) 及其贡献者所有。
