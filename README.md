# OpenMU 简体中文玩家门户与运营控制台（Rust）

基于 **Rust (`Axum 0.8` + `Tokio` + `reqwest/rustls` + `sqlx/SQLite & PostgreSQL`)** 构建的轻量级 **OpenMU 简体中文玩家门户、兑换码系统与 8 页运营控制台**。编译后仅单个二进制文件，零外部 CDN、无 Node/Python 运行时，常驻内存仅约 5～15 MB，非常适合家用 Rocky Linux + Docker + Portainer + NPM 环境。

## 界面与功能亮点

- **100% 简体中文 & 零外部依赖**：内联 SVG 矢量图标（无 Emoji 图标）、原生 `<dialog>` 二次确认弹窗、响应式 `@container` 堆叠表格、交互后表单校验（`:user-invalid`）、Toast 提示、遵循 `prefers-reduced-motion`
- **双视觉主题**：玩家前台采用暗曜石 + 古铜金奇迹奇幻风格；管理员后台采用 OLED 深石板侧边栏 App Shell 风格

### 玩家前台（7 个页面）
- **首页（`/`）**：实时总在线人数、各游戏线状态与负载条、置顶/分类公告流、近期定时活动（北京时间 UTC+8）、客户端下载与连接提示
- **自助注册（`/register`）**：直连 OpenMU `/api/website/accounts`，内置纯 Rust SVG 图形验证码与 IP 限流；支持后台一键开关并自定义提示语
- **登录与个人中心（`/login`、`/account`）**：账号状态、在线 / 离线挂机快照、角色列表与坐标、`WCoinC / WCoinP / 哥布林积分` 余额及待领取明细（配 `Cash Shop` 密钥时显示）、修改密码、个人兑换记录
- **兑换码中心（`/redeem`）**：支持 **`WCoinC` / `WCoinP` / `GoblinPoints`**，SQLite `BEGIN IMMEDIATE` 原子预占 + 唯一 `reference` 幂等防重刷，超时/5xx 自动标为「待核对」
- **全服排行榜（`/ranking`）**：角色综合榜（职业系筛选）+ 小游戏积分榜（全部 / 近 7 天 / 近 30 天）
- **角色档案（`/characters/{name}`）**：职业、等级、大师等级、转生、战盟与穿戴装备属性（套装 / 卓越 / 技能 / 镶嵌孔）
- **活动预告（`/events`）**：各线路定时活动北京时间与实时倒计时

### 管理员运营控制台（8 个独立模块）
- **数据总览（`/admin`）**：核心 KPI 卡片、纯 SVG 近 7 天核销趋势柱状图、游戏服务器实时负载、最新核销与操作动态
- **兑换码管理（`/admin/codes`）**：批量生成（1～500 个）、一键复制 / 下载 TXT、按关键词/状态/币种/批次备注筛选、批量启用/停用/删除未使用码、按当前筛选导出 CSV 或 TXT
- **资产发放与查询（`/admin/grants`）**：手动直发与扣除商城币（扣除需 `<dialog>` 二次确认）、实时查询玩家 `WCoinC / WCoinP / 哥布林积分` 余额与发放明细（需 `OPENMU_CASHSHOP_KEY`）
- **核销与发放日志（`/admin/logs`）**：全量流水查询与筛选、导出 CSV、异常/超时记录一键幂等重试（复用原 `reference`，绝不双发）
- **账号与角色管理（`/admin/accounts`，需 `OPENMU_PG_URL`）**：分页浏览/搜索全部游戏账号（支持按账号名/邮箱/旗下角色名）、批量封禁/临时封禁/解封、强制踢下线（配合 `OPENMU_OPERATOR_KEY`）、编辑账号状态/邮箱/安全码/仓库密码/扩展仓库/仓库金币/禁言时长、深度编辑角色（等级/大师/转生/五维/自由点/金币/红名/地图坐标/一键洗红/一键回勇者大陆）、解散战盟、以及带「离线校验 + 输入精确名称二次确认 + 清理孤儿仓库/背包 + 审计留痕」的**永久删除角色与删除账号**
- **玩家与实时运维（`/admin/players`）**：全服 Top 30 巡检与角色装备速查；配置 `OPENMU_OPERATOR_KEY` 后解锁**推送全服金色公告**、**查询账号在线状态**、**封禁/解封离线账号**、**管理员重置离线密码**
- **公告与站点设置（`/admin/announcements`）**：公告增删改查（分类 / 置顶 / 显示开关），以及即时生效的站点标题、版本说明、连接域名端口、客户端下载地址、顶部横幅、注册/兑换开关（写入 SQLite，无需重启容器）
- **操作审计日志（`/admin/audit`）**：完整记录后台登录、登录失败、批量制码、发币/扣币、重试、公告与设置变更、封禁/重置密码等关键操作与来源 IP

---

## 第一步：在 OpenMU 后台创建 API 密钥

进入 OpenMU 管理后台 → **API 密钥** → **创建 API 密钥**：

| 环境变量 | 必填 | OpenMU 权限角色 | 用途 |
| --- | :---: | --- | --- |
| `OPENMU_API_KEY` | **必填** | **`Web Manager`** | 注册、登录、改密、在线状态、排行、活动、角色档案、兑换码与手动发币 |
| `OPENMU_CASHSHOP_KEY` | 可选 | **`Cash Shop`** | 个人中心与后台读取 `WCoinC / WCoinP / 哥布林积分` 存档余额与待领取记录 |
| `OPENMU_OPERATOR_KEY` | 可选 | **`Operator`** | 后台推送全服金色公告、查账号是否在线、强制踢下线、封禁/解封离线账号、重置离线密码 |
| `OPENMU_PG_URL` | 可选 | PostgreSQL 直连 | 启用 `/admin/accounts` 完整账号/角色查询、编辑、洗红名、传送、解散战盟、删除角色与删除账号 |

> 即使只填写 `OPENMU_API_KEY`，所有核心玩家门户、兑换码发放、公告和审计功能均可完整运行；另外两项密钥随时可在 Portainer 中补填后重启生效。

---

## 第二步：上传代码到 GitHub

在 `openmu-portal` 目录执行：

```bash
git init
git add .
git commit -m "feat: OpenMU Rust Simplified Chinese player portal and admin console"
git branch -M main
git remote add origin https://github.com/<你的用户名>/<你的仓库名>.git
git push -u origin main
```

---

## 第三步：在 Portainer 使用堆栈部署

1. 登录 Portainer → **Stacks** → **Add stack**。
2. **Name** 填 `openmu-portal`。
3. **Build method** 选择 **Repository**。
4. 填写 GitHub 仓库地址、分支 `refs/heads/main`、Compose 路径 `docker-compose.yml`（私有仓库勾选 Authentication 填 GitHub Token）。
5. 在 **Environment variables** 添加变量（参考 `.env.example`）：
   - `OPENMU_API_KEY`：**必填**，`Web Manager` 角色密钥（`omu_...`）
   - `ADMIN_PASSWORD`：**必填**，登录 `/admin` 的强密码（≥ 8 位）
   - `SESSION_SECRET`：**必填**，≥ 32 位随机字符（`openssl rand -hex 32`）
   - `OPENMU_CASHSHOP_KEY`：可选，`Cash Shop` 角色密钥
   - `OPENMU_OPERATOR_KEY`：可选，`Operator` 角色密钥
   - `OPENMU_API_BASE`：默认 `http://openmu-server:8080/api/website`（同在 `npm_default` 内网，无需暴露端口）
6. 点击 **Deploy the stack**。首次构建 Rust 镜像约 2～5 分钟，后续启动约 1 秒。

> 如 NPM 网络名不是 `npm_default`，请同步修改 `docker-compose.yml` 底部的 `networks.proxy.name`。

---

## 第四步：在 NPM 配置 HTTPS 反代

在 **Nginx Proxy Manager** 新增 **Proxy Host**：
- **Domain Names**：例如 `play.example.com`（建议与 OpenMU 后台域名分开）
- **Scheme**：`http`
- **Forward Hostname / IP**：`openmu-portal`
- **Forward Port**：`3000`
- **SSL**：选择你的 HTTPS 证书并开启 Force SSL

> 纯局域网 HTTP 测试时，请将 `COOKIE_SECURE` 设为 `false`，否则浏览器不会发送非 HTTPS Cookie。

---

## 安全与备份提示

- **绝不要**将 `OPENMU_API_KEY`、`ADMIN_PASSWORD`、`SESSION_SECRET` 提交到 GitHub，仅在 Portainer 环境变量中配置。
- 如需进一步加固 `/admin`，可在 NPM 的 **Custom Locations** 中为 `/admin` 配置 Access List 或内网 IP 白名单。
- 全部兑换码、公告、动态设置、核销流水与审计日志保存在 Docker 卷 `portal-data` 内的 `/data/portal.db`，定期备份此文件即可。
