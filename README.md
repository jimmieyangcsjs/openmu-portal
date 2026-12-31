# OpenMU Portal — 简体中文玩家门户与运营控制台

基于 **Rust（`Axum 0.8` + `Tokio` + `reqwest/rustls` + `sqlx/SQLite & PostgreSQL`）** 构建的轻量级 **OpenMU 简体中文玩家门户、多物品礼包兑换系统与 11 模块运营控制台**。

编译产物为单个精简二进制文件（非 root 容器运行），**零外部 CDN、无 Node.js / Python 运行时依赖**，常驻内存约 5～15 MB，适合家用 Linux / Rocky Linux 服务器通过 Docker + Portainer + Nginx Proxy Manager 部署。

![Rust](https://img.shields.io/badge/Rust-2021-orange)
![Axum](https://img.shields.io/badge/Axum-0.8-blue)
![Language](https://img.shields.io/badge/%E7%95%8C%E9%9D%A2-%E7%AE%80%E4%BD%93%E4%B8%AD%E6%96%87-success)
![Docker](https://img.shields.io/badge/Docker-Ready-2496ED)

---

## 目录

- [架构概览](#架构概览)
- [功能清单](#功能清单)
  - [当前设置与 X 店清单（`/settings`）](#当前设置与-x-店清单settings)
  - [掉落与装备图鉴（`/drops`）](#掉落与装备图鉴drops)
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
- [后续优化与延后处理项（Backlog）](#后续优化与延后处理项backlog)

---

## 架构概览

```mermaid
flowchart LR
  User["玩家 / 管理员浏览器"] -->|"HTTPS"| NPM["Nginx Proxy Manager"]
  NPM -->|"Docker 内网 (npm_default)"| Portal["openmu-portal (Rust)"]
  Portal -->|"SQLite v2 (/data/portal.db)"| SQLite[("兑换码 / 礼包模板 / 加点预设 / 收益快照 / 汉化覆盖 / 公告 / 审计")]
  Portal -->|"HTTP + X-Api-Key (npm_default)"| OpenMU["openmu-server (WebManager / CashShop / Operator / 可选 MCP)"]
  Portal -.->|"可选直连 (独立内部网络)"| PG[("openmu-postgres (动态目录 / 2D 格子 / 角色与属性管理)")]
```

- **默认模式（零侵入）**：仅通过 OpenMU 官方 HTTP API 通信（`Web Manager` 必填，`Cash Shop` / `Operator` 可选），无需连接游戏数据库即可使用注册、登录、改密、排行、全汉化活动预告、商城币单码/批量兑换、公告、设置与审计功能。
- **增强模式（推荐）**：接入 OpenMU PostgreSQL 所在内部网络并配置 `OPENMU_PG_URL`，额外解锁：
  - **多物品组合礼包与 GM 直发**：随 OpenMU 服务端动态同步道具/属性/套装/镶嵌/限时目录，支持单码或批量预览确认兑换，自选「公共仓库」或「指定角色背包」并自动执行 2D 格子碰撞与离线预检（不吞码）。
  - **玩家角色管理工作台**：周期收益快照趋势图（今日 / 近 7 天 / 近 30 天）、零误差守恒洗点（完整保留 1/2/3 转任务、果实与转生赠点）、自助批量加点、OpenMU 实时加点模拟器（含装备穿戴需求红字预警）、最多 10 套加点预设切换、脱离卡死、自助洗红与转生进度预览。
  - **运维深度管理与实时监控**：各地图在线玩家实时监控与 256×256 坐标雷达图（开启 `OPENMU_MCP_ENABLED=true` 可读内存实时坐标，否则自动回退 `/api/status` + PG 存档坐标）、道具目录热同步与在线补译、全量账号查询/批量封禁、账号角色深度编辑与安全删除。
  - **零侵入部署**：**无需修改或重编译 OpenMU 镜像**，也不向宿主机或 `npm_default` 暴露 PostgreSQL 端口。

---

## 功能清单

### 界面与交互规范
- **100% 简体中文**，所有时间统一换算为**北京时间（UTC+8）**。
- **双视觉主题**：玩家前台为暗曜石 + 古铜金奇迹风格；运营控制台为 OLED 深石板侧边栏 App Shell 布局。
- **零外部资源**：内联 SVG 矢量图标（无 Emoji 图标）、纯 Rust 生成 SVG 图形验证码与近 7 天核销趋势柱状图。
- **现代交互细节**：`@container` 响应式堆叠表格、原生 `<dialog>` 二次确认弹窗（破坏性删除强制输入精确名称确认）、`:user-invalid` 交互后表单校验与 `aria-live` 无障碍播报、Toast 通知与 `prefers-reduced-motion` 适配。

### 玩家前台（11 个页面）

| 页面 | 路径 | 说明 |
| --- | --- | --- |
| 首页 | `/` | **完全隐藏服务器地址与端口**；展示实时在线脉搏、线路健康度、下场定时活动实时倒计时、全服概况、勇者大陆巅峰三强、置顶/分类公告流与客户端下载 |
| 自助注册 | `/register` | 直连 OpenMU `/api/website/accounts`，内置图形验证码与 IP 限流；支持后台一键开关并自定义提示语 |
| 登录 | `/login` | 图形验证码、IP 限流、账号锁定 `Retry-After` 提示 |
| 个人中心 | `/account` | 账号状态、角色实时列表与「角色管理」入口、**实时显示游戏内积分「小霸王币」余额（支持 CashShop Key 或 PG 直连读取）**、**公共仓库与角色金币/宝石/物品总览 (A4)**、修改密码、个人兑换记录 |
| 角色管理工作台 | `/account/characters/{name}` | **当前小霸王币余额展示**、**自助角色改名（同步游戏规则：纯英文/数字 3～10 字符，含中文 UTF-8 ≤10 字节最多 3 字，强制要求下线后改名）**、**周期收益分析（今日/近7天/近30天）+ 纯 SVG 趋势图**、**零误差守恒洗点**、**自助批量加点**、**OpenMU 实时加点模拟器 + A1 装备需求实时红字预警**、**最多 10 套加点预设保存与一键切换**、**A2 脱离卡死**、**A3 自助洗红**、**A5 转生进度预览** |
| 礼包兑换中心 | `/redeem` | **统一单币制「小霸王币」（原哥布林币，底层枚举 `GoblinPoints`）** + 游戏金币 (Zen) + 装备/宝石/套装/镶嵌组合礼包；支持**单码与批量输入（最多 20 个）**、**兑换前汇总小霸王币/Zen/道具数量与已使用时间提示**、**自选「公共仓库」或「指定角色背包」**（2D 网格碰撞 + 离线预检，不吞码），并直链 `/settings#xshop` |
| 全服排行榜 | `/ranking` | 角色综合榜（支持职业系筛选）+ 小游戏积分榜（全部 / 近 7 天 / 近 30 天） |
| 角色档案 | `/characters/{name}` | 职业、等级、大师等级、转生、战盟与**全简体中文穿戴装备/词条/套装**档案 |
| 活动预告 | `/events` | 全简体中文 OpenMU 定时活动排期（UTC+8）与客户端每秒自动刷新倒计时 |
| 当前设置与 X 店 | `/settings` | 汇总本服单币制经济、在线挂机赠币（`30 小霸王币/时`）、7/30 天持久 Buff、255 瓶精华药水、昆顿/金银箱 6 卓越 70% 分布与 **X 店全部 98 款 / 130 档商品实时查询** |
| 掉落与图鉴 | `/drops` | **融合 OpenMU S6 默认规则与本服实时定制**：53 张地图 / 341 条怪物掉落、38 套远古套装、**实时库校准昆顿 +1～+5（67/74/72/58/60 件）与金/银箱（39/36 件）6 条卓越 70% 池**、物品 `+0～+15` 强化预览与 X 店关联跳转 |

### 当前设置与 X 店清单（`/settings`）

- **实时库叠加 + 快照兜底**：内置 `static/server_settings.json`（同步自 `mu-client-zh v1.0.5` 与 `OpenMU-YANG` 配置）；当配置了 `OPENMU_PG_URL` 时，自动每 60 秒只读叠加线上 `GoblinPointsForPlayTimePlugIn`、精华药水耐久度、7 个定制宝箱卓越参数与 X 店在售数量/价格（无库直连或查询异常时无缝回退快照）。
- **核心服规透明展示**：启用货币 **`小霸王币`**（停用货币 `W Coin(C)` = **游戏点数**、`W Coin(P)` = **促销点数** 已停用，独立区分）、真实在线挂机 **`30 小霸王币/时`**、下架洗点果实、限时装备统一 30 天、17 种常用消耗 Buff 死亡不掉与跨下线/重启持久化、精华药水（`14/70, 71, 94, 133`）`255 瓶/组`、中文角色名 UTF-8 ≤10B / 战盟名 ≤8B、客户端 `v1.0.5` & 服务端 `OpenMU-YANG` 更新摘要。
- **宝箱卓越分布（`DefaultDropGenerator.cs` 精确公式 `1 + Bin(5, 0.70)`）**：第 1 条必出、第 2～6 条每条独立 `70%`（平均 `4.50` 条，满 6 全卓越概率 **`16.81%`**）。
- **X 店商品浏览器（`/settings#xshop`）**：覆盖 7 大分类（增益 Buff 26 / 药水宝箱 17 / 宠物坐骑 8 / 变身饰品 11 / 过渡装备 15 / 副本门票 7 / 精选扩容 14）、共 **98 款礼包 / 130 个规格档位**，支持关键词/道具编号搜索、7天/30天/255瓶筛选与价格排序。
- **安全边界**：公开页面与 `GET /api/settings/current` 绝不输出 `GAME_DOMAIN`、`GAME_PORT`、内网 IP、数据库地址或 API 密钥。

### 掉落与装备图鉴（`/drops`）

面向玩家的独立查询中心，采用门户统一的暗曜石 + 古铜金主题，**无需配置 `OPENMU_PG_URL` 或额外环境变量**，也不会输出真实服务器域名与端口。

- **零依赖内置数据**：数据直采自 `MUnique/OpenMU` `VersionSeasonSix` 默认配置（结合简体中文装备/怪物/套装译名），经整数索引归一化后打包为 `static/drops_data.json`（原始 **`376.5 KB`** / gzip 后 **`47.6 KB`**），随 Rust 二进制静态内嵌，通过 `GET /static/drops_data.json`（`max-age=3600`）按需加载。
- **6 个功能标签页（支持 URL Hash 直达）**：

| 标签页 | 直达地址 | 内容说明 |
| --- | --- | --- |
| 地图与怪物掉落 | `/drops#drop` | 覆盖 `53` 张地图 / `341` 条刷怪配置；支持关键词检索、按地图下拉筛选、展开/收起全部，以及点击底部颜色图例一键筛选类别 |
| 远古套装与属性 | `/drops#sets` | 完整收录 `38` 套远古套装（`115` 个套装部件），展示适用职业、底子系列、各部件单件 `+5/+10` 加成与 **2 件～全套阶梯激活属性**，并附普通整套防具强化奖励规则（全套 PVM 防御成功率 +10%，全套 +10～+15 额外防御 +5%～+30%） |
| 装备图鉴与反查 | `/drops#items` | 覆盖 `500` 件涉及物品；支持职业筛选 + 快捷胶囊（远古套装 / 镶宝 / 380级守护 / 宝石 / 首饰 / 武器 / 防具 / 盾牌 / 技能与羊皮卷），反查普通与卓越掉落怪物等级段及地图 |
| 词条与强化属性 | `/drops#options` | 集中查询卓越属性词条（物理/魔法/防御）、常规 `+1～+15` 强化成长表、幸运与生命宝石追加、380 级守护 PVP 属性、再生宝石属性范围及镶宝荧光 6 系（火/冰/雷/水/风/土）1～5 级数值表 |
| 全局与专属掉落 | `/drops#special` | 全局规则、地图专属掉落、入侵/活动等 `57` 条特殊掉落组 |
| 宝箱与礼盒 | `/drops#boxes` | 收录 **`46` 个宝箱/礼盒掉落组**：含与线上库实时校准的 **昆顿 +1～+5（`67 / 74 / 72 / 58 / 60` 件）** 与 **金箱 (`14/123`, `39` 件) / 银箱 (`14/124`, `36` 件)** 本服定制 **6 条卓越 / 70% 追加率**标注、X 店在售关联跳转与快速筛选胶囊 |

- **MU 经典语义色系图例**：针对暗色背景调校高对比配色——翡翠绿 **卓越物品**、天青蓝 **远古套装底子**（蓝标 **`套`**）、鎏金琥珀 **宝石**（仅包含玛雅/祝福/灵魂/生命/创造；同在 0.1% 宝石组里的 `酒` 与 `回城卷轴` 单独标为浅灰「宝石组杂物」）、玫瑰粉 **首饰/指环/项链**、钴蓝 **镶宝装备**、暖橙 **380 级守护**（橙标 **`380`**）、魅紫 **技能石/卷轴/羊皮卷**、赤红 **武器**、板岩灰蓝 **防具**、青铜青 **盾牌**、浅灰 **药水/杂物**。
- **物品详情弹窗（`<dialog>`）**：点击任意标签或表格行弹出属性卡片，支持拖动滑块实时预览 **`+0～+15` 强化属性**（攻击力/魔法力/宠物力/防御力/防御率/耐久度），查看穿戴需求、适用职业、特殊规则，并可一键跳转所属远古套装或掉落地图。
- **OpenMU 默认掉落规则说明**：
  - 常规怪物掉落：金币 `50%`、普通随机 `30%`（`怪Lv - 12 < DropLv ≤ 怪Lv`，排除镶宝）、全局宝石组 `0.1%`、随机卓越 `0.01%`（按 `怪Lv - 25` 段，必带技能与 ≥1 条卓越属性）。
  - `115` 个标 **`套`** 部件表示属于远古套装底子；OpenMU 默认仅在赤色要塞等专属奖励中直接产出套装属性。
  - `51` 件镶宝装备默认被 `DefaultDropGenerator.cs` 排除出常规随机掉落池，需服务端手动配置 `SocketItem` 掉落组或宝箱/活动产出。
  - `守护宝石` 不在全局 `0.1%` 宝石组内，默认仅在 **魔炼之地**（`0.1%`）掉落，`守护宝石碎片` 在 **狼魂要塞**（`2%`）掉落。
- **数据更新方式**：本页展示的是 OpenMU `Season 6` 默认掉落与属性；如果后续定制修改了服务端掉落率、刷怪配置或升级游戏版本，只需重新生成并替换 `static/drops_data.json` 后重新构建镜像即可生效。

### 桌面启动器公开 API（`/api/launcher/*`）

为 `mu-launcher` 桌面启动器提供结构稳定的公开 JSON 接口（**零 API 密钥暴露，完全不影响上述网页端路由与安全策略**）：

| 接口 | 方法 | 鉴权 / 限流 | 说明 |
| --- | --- | --- | --- |
| `/api/launcher/bootstrap` | `GET` | 公开（12s 内存缓存） | 返回在线人数、各线路 `players`/`max_players`/`load_percent`/`load_level`（`smooth`/`busy`/`crowded`/`offline`）、公告、活动倒计时（UTC）、Top 3 榜单与 `launcher_config`（版本、`max_clients`、`register_enabled`、`manifest_url`、`download_url`）。**不包含服务器地址与端口** |
| `/api/launcher/captcha` | `GET` | 公开 | 获取 `{ id, svg_data_uri }` 图形验证码（仅用于启动器注册） |
| `/api/launcher/login` | `POST` | **免验证码**；IP 总限流 `20次/5分钟` + `(IP, login_name)` **仅计失败次数** `8次/5分钟` | JSON `{ login_name, password }` 校验账号；成功后返回 `{ ok: true, login_name, target: { encoded, mask } }`（`server_host`/`server_port`/`chat_server_port` 仅在此经 HTTPS + XOR/Base64 混淆下发） |
| `/api/launcher/register` | `POST` | **保留一次性验证码** + `allow_registration` + IP 限流 `8次/10分钟` | JSON `{ login_name, password, email, captcha_id, captcha_code }` 调 OpenMU 注册账号 |
| `/api/launcher/manifest` | `GET` | 公开 | 读取 `LAUNCHER_PATCH_DIR/manifest.json`（未配置返回 `404`） |
| `/api/launcher/files/{*path}` | `GET` | 公开 | 只读托管 `LAUNCHER_PATCH_DIR` 下差异补丁文件（严格阻止 `..`、反斜杠、盘符与越界软链） |

> 差异补丁清单 `LAUNCHER_PATCH_DIR/manifest.json` 示例（可由打包脚本自动生成，**不含完整多 GB `Data/` 首包**）：
>
> ```json
> {
>   "version": "1.0.0",
>   "generated_at": "2026-12-23T06:00:00Z",
>   "files": [
>     {
>       "path": "mu-launcher.exe",
>       "sha256": "<64位小写hex>",
>       "size": 12345678,
>       "url": "/api/launcher/files/mu-launcher.exe"
>     }
>   ]
> }
> ```

### 管理员运营控制台（11 个模块）

| 模块 | 路径 | 依赖 | 主要能力 |
| --- | --- | --- | --- |
| 数据总览 | `/admin` | 基础 | 核心 KPI、纯 SVG 近 7 天核销趋势图、各线路负载、最新核销与管理操作动态 |
| 兑换码管理 | `/admin/codes` | 基础（道具需 `PG`） | **简体中文多物品/装备/宝石/货币组合礼包制码器**（动态同步 OpenMU 支持的强化/技能/幸运/追加/卓越/套装/再生/380/镶嵌/限时）、经典单币速制、**B5 批次核销汇总看板**、一键复制/下载、筛选与批量操作、导出 CSV/TXT |
| 礼包模板库 (B1) | `/admin/templates` | 基础（道具需 `PG`） | 保存常用活动/新手/补偿礼包模板，一键跳转到制码或 GM 直发 |
| 资产发放与查询 | `/admin/grants` | 基础（道具需 `PG`，查余额需 `Cash Shop`） | **B2 GM 直发游戏内道具/礼包/Zen**（自选公共仓库或指定角色背包，自动 2D 碰撞检测）、手动直发/扣除商城币、实时余额查询 |
| 核销与发放日志 | `/admin/logs` | 基础 | 全量流水检索、显示中文奖励明细与发放目标、导出 CSV、支持混合礼包的**安全幂等重试**（绝不重复发放已写入道具或已成功币种） |
| 各地图在线监控 | `/admin/live-map` | `Operator` + `PG`（可选 `MCP`） | **各地图实时在线人数分布、256×256 SVG 坐标雷达图与在线玩家明细**；支持双通道（开启 `OPENMU_MCP_ENABLED=true` 时取内存实时坐标，否则自动回退 `/api/status` + PG 存档坐标）、5 秒服务端缓存 + 3 秒手动刷新冷却、可调刷新频率（手动/15s/30s/60s/120s）与标签页隐藏自动暂停 |
| 账号与角色管理 | `/admin/accounts` | `OPENMU_PG_URL`（踢下线/改密需 `Operator`） | 账号分页搜索、批量封禁/解封、强制踢下线、账号与角色深度编辑、洗红名、回城、解散战盟、永久删角/删号 |
| 玩家与实时运维 | `/admin/players` | 基础（运维需 `Operator`） | 全服 Top 30 巡检、全服金色公告、在线查询、封禁/解封与重置离线密码 |
| 道具目录与汉化 (B3) | `/admin/catalog` | `OPENMU_PG_URL` | **随 OpenMU 服务端更新一键热同步**最新道具/职业公式/地图/转生插件配置，并支持在线补译未汉化道具与自定义中文覆盖词条 |
| 公告与站点设置 | `/admin/announcements` | 基础 | 公告管理、基础站点参数与 **B4 玩家自助规则配置**（洗点/切换预设每日上限与费用、批量加点/脱离卡死/洗红开关、地图监控默认刷新间隔） |
| 操作审计日志 | `/admin/audit` | 基础 | 完整记录后台登录与各项管理操作明细及来源 IP |

---

## 前置条件

1. 已部署包含 **`Web Manager`** API 密钥角色的最新 `MUnique/OpenMU` 服务端（若「权限角色」下拉框只有 `Viewer / Operator / Administrator / Cash Shop`，请先升级 OpenMU 镜像或从最新源码构建）。
2. 服务器已安装 Docker（以及可选的 Portainer 与 Nginx Proxy Manager），`openmu-portal` 能通过 Docker 网络访问 `openmu-server`。
3. （推荐）如需启用多物品礼包兑换/GM 直发、角色管理工作台（周期收益、守恒洗点、批量加点、预设）、动态道具目录同步、各地图在线监控以及 `/admin/accounts` 账号角色管理功能，需接入 OpenMU 的 PostgreSQL 容器（如 `openmu-postgres:5432`）并配置 `OPENMU_PG_URL` 与 `OPENMU_OPERATOR_KEY`。
4. （可选）若希望 `/admin/live-map` 显示 OpenMU 服务端内存级实时坐标，可在 OpenMU 开启 MCP 服务后配置 `OPENMU_MCP_ENABLED=true`。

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
| `OPENMU_OPERATOR_KEY` | 否 | 空 | OpenMU **`Operator`** 角色 API 密钥，启用在线离线强校验、地图在线监控、全服公告、强制踢下线、封禁与重置密码 |
| `OPENMU_PG_URL` | 否 | 空 | OpenMU PostgreSQL 连接串，如 `postgres://postgres:密码@openmu-postgres:5432/openmu`，启用道具礼包发放、角色工作台、动态目录同步与账号角色深度管理 |
| `OPENMU_MCP_ENABLED` | 否 | `false` | 是否启用 OpenMU MCP 实时坐标通道；未开启或 MCP 不可用时自动回退为 `/api/status` + PG 存档坐标 |
| `OPENMU_MCP_URL` | 否 | 自动推导为 `{OPENMU_ROOT_URL}/mcp` | 自定义 OpenMU MCP 端点 URL（填写后自动启用 MCP 通道） |
| `OPENMU_TIMEOUT_SECS` | 否 | `10` | 调用 OpenMU API 超时秒数（自动限制在 `3..=60`） |
| `LISTEN_ADDR` | 否 | `0.0.0.0:3000` | HTTP 监听地址与端口 |
| `DATABASE_PATH` | 否 | `/data/portal.db` | 门户自身 SQLite 文件路径（自动无损升级至 v2 schema） |
| `SITE_TITLE` | 否 | `奇迹MU 玩家门户` | 默认站点标题（可在后台动态覆盖） |
| `GAME_DOMAIN` | 否 | `mu.example.com` | 游戏服务器域名（网页前台与 `/api/launcher/bootstrap` **均不输出**；仅在 `POST /api/launcher/login` 成功后随混淆 `target` 下发给启动器） |
| `GAME_PORT` | 否 | `44406` | 游戏服务器端口（同上，仅在启动器登录成功后下发） |
| `LAUNCHER_CHAT_PORT` | 否 | `45980` | 随启动器登录成功目标一并下发的聊天服务器端口 |
| `LAUNCHER_MAX_CLIENTS` | 否 | `5` | 经 `/api/launcher/bootstrap` 下发的本地多开客户端上限（自动限制在 `1..=32`） |
| `LAUNCHER_LATEST_VERSION` | 否 | `1.0.0` | 启动器最新版本号 |
| `LAUNCHER_MIN_VERSION` | 否 | `1.0.0` | 启动器最低可用版本号（低于此版本时启动器硬拦截启动） |
| `LAUNCHER_PATCH_DIR` | 否 | 空 | 启动器差异补丁与 `manifest.json` 的只读静态目录（容器内挂载，如 `/patches`） |
| `LAUNCHER_DOWNLOAD_URL` | 否 | 回退 `CLIENT_DOWNLOAD_URL` | 强制更新或首包下载引导链接（仅允许 `http://` 或 `https://`） |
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
   cd /opt
   git clone https://gh-proxy.com/https://github.com/jimmieyangcsjs/openmu-portal.git
   cd /opt/openmu-portal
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
         # 注意：若使用桌面启动器，此项会被登录成功后用于直连游戏，请填实际开放 44406 的游戏服域名
         GAME_DOMAIN: ${GAME_DOMAIN:-openmu.example.com}
         GAME_PORT: ${GAME_PORT:-44406}
         CLIENT_DOWNLOAD_URL: ${CLIENT_DOWNLOAD_URL:-}
         ANNOUNCEMENT: ${ANNOUNCEMENT:-}
         ALLOW_REGISTRATION: ${ALLOW_REGISTRATION:-true}
         OPENMU_API_BASE: ${OPENMU_API_BASE:-http://openmu-server:8080/api/website}
         OPENMU_API_KEY: ${OPENMU_API_KEY}
         OPENMU_CASHSHOP_KEY: ${OPENMU_CASHSHOP_KEY:-}
         OPENMU_OPERATOR_KEY: ${OPENMU_OPERATOR_KEY:-}
         OPENMU_PG_URL: ${OPENMU_PG_URL:-}
         OPENMU_MCP_ENABLED: ${OPENMU_MCP_ENABLED:-false}
         OPENMU_MCP_URL: ${OPENMU_MCP_URL:-}
         ADMIN_PASSWORD: ${ADMIN_PASSWORD}
         SESSION_SECRET: ${SESSION_SECRET}
         COOKIE_SECURE: ${COOKIE_SECURE:-true}
         TRUST_PROXY: ${TRUST_PROXY:-true}
         SESSION_TTL_HOURS: ${SESSION_TTL_HOURS:-24}
         # 启动器 API 可选配置（差异补丁目录需同时在 volumes 中挂载）
         LAUNCHER_CHAT_PORT: ${LAUNCHER_CHAT_PORT:-45980}
         LAUNCHER_MAX_CLIENTS: ${LAUNCHER_MAX_CLIENTS:-5}
         LAUNCHER_LATEST_VERSION: ${LAUNCHER_LATEST_VERSION:-1.0.0}
         LAUNCHER_MIN_VERSION: ${LAUNCHER_MIN_VERSION:-1.0.0}
         LAUNCHER_PATCH_DIR: ${LAUNCHER_PATCH_DIR:-}
         LAUNCHER_DOWNLOAD_URL: ${LAUNCHER_DOWNLOAD_URL:-}
       volumes:
         - portal-data:/data
         # - /opt/mu/patches:/patches:ro   # 启用增量更新时取消注释并设 LAUNCHER_PATCH_DIR=/patches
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

### 第四步：配置桌面启动器对接与增量补丁（可选）

如果使用 `mu-launcher` 桌面启动器对接本门户，请在部署后额外确认以下 4 点：

1. **务必核对 `GAME_DOMAIN` 与 `GAME_PORT`**：启动器调用 `POST /api/launcher/login` 登录成功后，会使用这里的 `GAME_DOMAIN`、`GAME_PORT` 与 `LAUNCHER_CHAT_PORT`（默认 `45980`）作为游戏直连地址下发给客户端内存。如果门户域名与游戏服域名不同（例如门户在 `play.example.com`、游戏服在 `game.example.com`），**`GAME_DOMAIN` 必须填游戏服域名**，不要填门户域名。
2. **启用增量补丁目录**（如暂不需要自动更新，将 `LAUNCHER_PATCH_DIR` 留空并注释挂载卷即可，不影响登录、注册和看板）：
   ```bash
   mkdir -p /opt/mu/patches
   ```
   在 Compose 中添加只读挂载 `- /opt/mu/patches:/patches:ro` 并设置 `LAUNCHER_PATCH_DIR=/patches`。后续发布新版本时，将打包脚本生成的 `manifest.json` 及差异文件（如 `mu-launcher.exe`、`Main.exe`、`Override/Data/`）直接上传至 `/opt/mu/patches/` 即可生效，**无需重启容器**。
3. **调整多开上限与强更版本**：
   - `LAUNCHER_MAX_CLIENTS`（默认 `5`）：控制启动器本地允许同时运行的 `Main.exe` 数量上限。
   - `LAUNCHER_MIN_VERSION`：高于玩家本地启动器版本时，启动器会硬拦截启动并提示更新。
4. **部署后验证接口**：
   ```bash
   curl -sS https://play.example.com/api/launcher/bootstrap
   ```
   确认返回 JSON 中包含 `online_players`、`servers`、`events`、`launcher_config`，且**不包含** `GAME_DOMAIN` 与 `GAME_PORT`。若已配置补丁目录，可再验证 `https://play.example.com/api/launcher/manifest`。

---

## 版本更新与数据备份

### 更新镜像（保留全部兑换码 / 公告 / 审计数据）

```bash
# 门户拉取并重建镜像
cd /opt/openmu-portal && git pull origin main && docker build -t openmu-portal-local:latest .

# 服务端拉取并重建镜像（严格使用 /opt/mu/src 作为构建上下文；如有服务端改动一并执行）
cd /opt/mu && git remote -v && git pull origin master && docker build -f /opt/mu/src/Startup/Dockerfile -t openmu-local:latest /opt/mu/src
```

> 国内服务器首次拉取可按需配置只读加速地址（`git remote set-url origin https://gh-proxy.com/https://github.com/jimmieyangcsjs/openmu-portal.git`，切勿用代理 URL 执行 `git push`）。

然后到 Portainer → **Stacks** → `openmu-portal` 点击 **Update the stack**（或进容器列表点 **Recreate**，**勿勾选 `Re-pull image`**）。

> **Docker 构建加速与规范（`Dockerfile` / `.dockerignore`，`74e149d`）**
> - **BuildKit 持久化缓存**：自动挂载 `portal-cargo-reg`（`/usr/local/cargo/registry`）、`portal-cargo-git`（`/usr/local/cargo/git`）与 `portal-target`（`/app/target`），不加 `# syntax=docker/dockerfile:1`（避免国内拉取前端镜像超时）。改代码重编时保留 `touch src/main.rs` 强制更新主 crate，同时直接复用全部已编译依赖 crate，产物拷出至 `/out/openmu-portal`。
> - **并行 Thin LTO 默认加速**：默认 `CARGO_PROFILE_RELEASE_LTO=thin`、`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=4`，避免每次小改动触发单线程 fat LTO 链接卡顿；如需极限体积可传入 `--build-arg CARGO_PROFILE_RELEASE_LTO=true --build-arg CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`。
> - **构建上下文瘦身**：`.dockerignore` 已忽略 `docs` 与 `README.md`。
> - **维护要求**：首次构建用于填充缓存卷，从第二次拉代码重编起明显提速；平时**勿随意执行 `docker builder prune`**，否则会清空缓存卷。

### 备份 SQLite 数据

全部兑换码、核销记录、公告、动态站点设置与操作审计日志均存储在 Docker 卷 `portal-data` 中的 `/data/portal.db`，可通过以下方式导出备份：

```bash
docker cp openmu-portal:/data/portal.db ./portal-backup-$(date +%Y%m%d).db
```

---

## 安全设计说明

- **前台隐匿服务器地址与端口**：玩家前台全部页面（含首页、登录、个人中心与脚本数据）及 `/api/launcher/bootstrap` 均不输出游戏服务器域名/IP 与端口；游戏连接目标仅在 `POST /api/launcher/login` 身份校验通过后经 HTTPS + XOR/Base64 混淆下发给启动器，随后由启动器经一次性命名管道写入客户端内存。
- **启动器公开 API 防护**：`/api/launcher/*` 绝不返回任何 OpenMU API 密钥；登录接口虽按设计免验证码，但启用 IP 总限流（`20次/5分钟`）+ `(IP, login_name)` **仅计失败次数**限流（`8次/5分钟`，避免恶意锁号或误伤同 IP 多开切换）；注册接口仍强制一次性 SVG 验证码；补丁文件路由对路径组件与 `canonicalize()` 真实路径双重校验，防止目录穿越与软链逃逸。
- **多物品组合礼包防重刷 & 零吞码**：
  - 兑换前强制展示物品/货币明细与已使用状态；含游戏内道具或 Zen 的礼包在预占名额**之前**校验目标账号离线状态与 2D 网格连续空位，不满足条件直接拦截提示且**绝不消耗兑换码**。
  - SQLite `BEGIN IMMEDIATE` 原子预占库存与唯一流水号 `portal-<uuid>`；混合礼包独立记录 `item_delivered` 与 `coin_delivered` 阶段状态，单码/批量兑换出现超时或部分失败时标记为「待核对」，管理员在 `/admin/logs` 执行幂等重试时跳过已完成阶段，**绝不双发道具或商城币**。
- **零误差守恒洗点与自助防护**：
  - 写属性前通过 `Operator` 接口执行 **Fail-Closed 离线检测**（检测不可用时宁可拒绝也不盲写），并在 PostgreSQL 内以 `SELECT ... FOR UPDATE` 行锁保护角色记录。
  - 洗点采用守恒恒等式 `new_pool = old_pool + Σ(old_stat - class_base_stat)`，自动完整保留 1/2/3 转任务、果实与转生插件的全部赠点，不漏点也不多点；支持后台配置免费洗点/切预设的每日次数上限与费用，并在失败时自动退还商城币。
- **会话、表单与导出安全**：HMAC-SHA256 签名 `HttpOnly` + `SameSite=Lax` Cookie、所有 POST 均做常量时间 CSRF 校验、纯 Rust SVG 验证码一次性消费、按 IP / 账号内存限流、所有动态 HTML 严格转义防 XSS、CSV 导出自动中和 `= / + / - / @` 公式注入。
- **实时地图监控性能保护**：`/admin/live-map` 内置 5 秒服务端全局缓存与 3 秒手动刷新冷却，防止高并发轮询压垮服务端；支持可调刷新间隔（手动 / 15s / 30s / 60s / 120s）并在浏览器标签页切至后台时自动暂停轮询。
- **数据库与删号安全**：PostgreSQL 不接入 `npm_default` 或宿主机端口；删号/删角/解散战盟均需原生 `<dialog>` **输入精确名称二次确认** + 服务端再次校验 + 事务清理孤儿 `ItemStorage` + 审计日志留痕。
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
- **OpenMU 升级版本后，新增道具、地图或转生插件配置未立即出现在后台？**
  前往 `/admin/catalog` 点击「立即同步目录」，系统会直接从 OpenMU PostgreSQL `config.*` 表重新拉取最新定义，并在同一页面支持对新道具进行在线简体中文补译。
- **兑换含道具/Zen 的兑换码提示「角色在线」或「空间不足」？**
  写入游戏内物品与金币前必须先彻底退出游戏角色，并确认所选目标（公共仓库 8×15 或指定角色主背包 8×8）具备足够的连续空闲格子且 Zen 未超 20 亿上限；拦截失败时**不会消耗兑换码**，清理背包或下线后可重新兑换。
- **各地图在线监控显示「存档坐标」而非「实时坐标」？**
  未开启 MCP 时，系统会自动使用 `Operator` 的 `/api/status` 在线列表结合 PG 存档坐标展示（离线安全且零侵入）；如需服务端内存级实时坐标，请在 OpenMU 启用 MCP 服务后配置 `OPENMU_MCP_ENABLED=true`。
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
├── Dockerfile                  # 多阶段构建（rust:1-bookworm → debian:bookworm-slim，BuildKit 缓存 + Thin LTO）
├── docker-compose.yml          # Portainer / Compose 模板
├── .env.example                # 环境变量示例
├── docs/superpowers/           # 架构升级设计文档与实现计划归档
├── src/
│   ├── main.rs                 # 路由注册、后台状态装配与优雅停机
│   ├── config.rs               # 环境变量加载与校验（含 MCP 配置推导）
│   ├── db.rs                   # SQLite v2 无损迁移（礼包码 / 模板 / 预设 / 快照 / 汉化覆盖 / 公告 / 审计）
│   ├── drops.rs                # 掉落与装备图鉴页处理器与内置静态资源路由（/drops）
│   ├── settings_page.rs        # 当前服规设置与 X 店 98 款商品清单页（/settings，PG 实时叠加 + 快照兜底）
│   ├── catalog.rs              # 动态同步 OpenMU PG config.* 道具/职业/地图/转生目录
│   ├── grid.rs                 # OpenMU 公共仓库 (8×15) 与角色主背包 (8×8) 2D 网格碰撞分配器
│   ├── stats.rs                # 零误差守恒洗点、批量加点、预设校验与装备穿戴需求计算
│   ├── redeem.rs               # 多物品组合礼包与批量预览确认兑换引擎（含幂等重试）
│   ├── snapshots.rs            # 角色周期收益快照采集与今日/7日/30日差值聚合
│   ├── live_map.rs             # 各地图在线监控服务（MCP/Status 双通道、5s 缓存、3s 冷却）
│   ├── openmu.rs               # OpenMU HTTP/MCP 客户端（WebManager / CashShop / Operator / MCP）
│   ├── pg.rs                   # OpenMU PostgreSQL 原子事务操作（道具写入 / 洗点加点 / 角色与账号管理）
│   ├── handlers.rs             # 核心前台与基础后台路由处理器
│   ├── handlers_player.rs      # 玩家批量兑换预览确认与角色管理工作台处理器
│   ├── handlers_admin_ext.rs   # 后台礼包制码器、模板库、GM 直发、目录汉化与地图监控处理器
│   ├── launcher_api.rs         # 启动器公开 JSON API（状态看板 / 免验证码登录 / 注册 / 补丁托管）
│   ├── views.rs                # 服务端 HTML 渲染骨架（暗金前台 & OLED 后台双主题）
│   ├── views_player.rs         # 玩家批量兑换预览、角色工作台、收益 SVG 与加点模拟器视图
│   ├── views_admin_ext.rs      # 后台制码器、模板库、GM 直发、目录补译与 256×256 雷达图视图
│   ├── icons.rs                # 内联 SVG 矢量图标
│   ├── i18n.rs                 # 简体中文翻译引擎与北京时间（UTC+8）格式化
│   ├── i18n_data.rs            # OpenMU 活动 / 道具 / 词条 / 套装完整简体中文词典
│   └── security.rs             # HMAC 令牌 / 常量时间比较 / 验证码 / 限流 / XSS 与 CSV 防护
└── static/
    ├── style.css               # 暗金前台 & OLED 后台样式（含 /drops MU 色系样式）
    ├── app.js                  # 确认弹窗 / 实时加点模拟器 / 礼包构建器 / 地图监控轮询 / Toast
    ├── drops.js                # /drops 交互式掉落表、套装筛选与 +0～+15 详情弹窗
    ├── drops_data.json         # OpenMU S6 掉落 + 本服定制宝箱/X店关联数据（~402 KB raw）
    ├── settings.js             # /settings X 店分类、搜索、规格筛选与价格排序
    └── server_settings.json    # 当前服规、挂机/Buff/药水/宝箱卓越与 98 款 X 店快照（~51 KB）
```

运行本地单元测试与静态检查（当前包含 50 项核心单元测试）：

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
```

---

## 后续优化与延后处理项（Backlog）

以下为当前版本代码审查中识别的非阻塞小幅优化项，不影响核心功能与数据安全，记录在此方便后续版本按需跟进：

- [ ] **无备注兑换码批次快捷筛选对齐**（`src/db.rs`、`src/views_admin_ext.rs`）：B5 批次汇总看板将空备注聚合为 `'(未分组)'`，后续可将「查看本批」链接同步支持按空备注精确筛选。
- [ ] **后台概览累计发币统计展开组合包**（`src/db.rs`）：`get_stats` 当前按 `redeem_logs.coin_type` 汇总发放总额，后续可将 `Bundle` 类型记录内部包含的商城币金额一并计入总览 KPI。
- [ ] **混合礼包商城币 4xx 拒绝文案细化**（`src/redeem.rs`）：当组合包内道具/Zen 已写入成功但后续商城币发放被服务端 `4xx` 确定性拒绝时，进一步细化提示文案区分「明确拒绝」与「超时待核对」。
- [ ] **加点预设名称长度与单项上限前后端一致**（`src/views_player.rs`、`src/handlers_player.rs`）：统一前端输入框 `maxlength`（当前 32）与后端校验上限（当前 30），并按职业真实 `class_meta.max_stat_value` 替代硬编码 `65535` 钳位。
- [ ] **内嵌脚本 JSON 与复制按钮安全加固**（`src/views_player.rs`、`src/views_admin_ext.rs`、`src/views.rs`）：在 `escape_script_json` 中补充转义 `<!--`、`-->`、`\u2028`、`\u2029`，并将内联 `onclick="copyLiteral(...)"` 统一迁移为 `data-copy` 事件委托。
- [ ] **转生进度预览累加模式总点数展示**（`src/catalog.rs`）：当 OpenMU 转生插件配置为 `points_tiers` 为空且 `replace_points_per_reset == false`（累加模式）时，前端预览卡片补充展示累计总赠点数（仅影响前端预览展示，不影响守恒洗点算法）。
- [ ] **实时地图监控雷达细节与并发微调**（`src/live_map.rs`、`static/app.js`、`src/catalog.rs`）：
  - 跳过将无有效坐标（`map_number == -1`）的玩家绘制在 `(0, 0)` 点位；
  - 雷达图区分 PK 红名玩家与 GM 角色标记配色，支持点击雷达点位高亮对应玩家明细行；
  - 地图列表新增「仅看有人地图 / 全部地图」切换开关，展示 MCP 回退至存档坐标的具体原因，并将手动刷新冷却倒计时向上取整；
  - 为后台懒加载目录刷新增加单飞（singleflight）互斥锁，避免并发请求重复拉取。

---

## 最新同步记录（2026-12-30 · `v1.0.15` 补充）

- **货币译名严格区分（对齐 `mu-client-zh v1.0.15` & `OpenMU-YANG`）**：`Goblin Points` 保持 **`小霸王币`**（最高优先级，唯一启用）；停用与独立货币不再混称小霸王币，改为 `W Coin / W Coin(C)` → **`游戏点数`**（国服 `#2883`）、`W Coin(P)` → **`促销点数`**、`Bonus Points` → **`奖励点数`**（国服 `#2885`）。更新 `static/server_settings.json`（`client_version: v1.0.15` 与 `changelog`）。

## 同步记录（2026-12-30 · `v1.0.14`）

- **全量国服 S6 官方汉化标准三端同步（对齐 `mu-client-zh v1.0.14`）**：
  - 同步更新 `static/drops_data.json`（物品 **41**、套装部件 **11**、地图/特殊掉落文本 **12** 处）、`static/server_settings.json`（`client_version: v1.0.14`、`updated_at: 2026-12-30`、X 店商品 **40** 处 / 规格项 **51** 处、死亡保留组名称与 `changelog`）及 `src/i18n_data.rs`（物品映射与幸运套装共 **110** 处）。
  - 核心变更：`13/45` `维持之印 → 贡献印章`、`15/24` `昏睡羊皮纸`、`15/28` `魔力强化法书`、`15/29` `闪电轰顶法书`、`15/33` `嗜血之龙羊皮纸`、`12/23` `致命圣印卷轴`、`13/64..65` `强化恶魔`/`强化天使`、幸运套装 `amis` `亚米斯的 → 亚米斯的传承`；修复 `src/i18n_data.rs` 历史对调/错位（`2/15↔2/18`、`4/22..24`、`12/7`、`12/12`、`12/32..34`、`14/66↔14/67`）及 `drops_data.json` `拉娜 Rena → 奇迹通宝 Rena`。
  - 严格保留 `小霸王币`（`currency.legacy_alias`）、`13/62..63`（`治愈之印`/`神圣之印`）及 `14/15` Web 可读译名 `奇迹金币`；所有 Buff / 镶嵌数值保持与线上 `mudb` 一致。
  - 对齐配套仓库：`mu-client-zh` **`v1.0.14`**（附 `localization/zh-CN/standard-zh-CN/` 全量工程标准）、`OpenMU-YANG` `master`。

## 历史同步记录（2026-12-29）

- **国服权威资料站术语同步（[`mu.dvg.cn`](https://mu.dvg.cn/)，`cn-s20-20260802`）**：
  - 同步更新 `static/drops_data.json`（物品 **77**、怪物 **32**、远古套装 **38** 及宝箱/特殊掉落文本 **11** 处）、`static/server_settings.json`（`client_version: v1.0.13`、`updated_at: 2026-12-29`、`合成保护符咒`；保留 `currency.legacy_alias`）、`src/i18n_data.rs`（**97** 行）。
  - 修复多项历史对调与错位（如 `圣光权杖`/`弹奏权杖`、`碧影魔弓`/`神羽之弓`、`魔灵`/`风影`/`恒翼`/`霸王`/`神圣火焰`/`暴风毁灭`/`刀锋`、`霹雳回旋斩之石`/`雷霆裂闪之石`、`丛林召唤者的角`/`天魔菲尼斯的羽毛`、`巨齿兽`/`铁脊怪`、`丛林生命体`/`丛林残暴者`、`哈德的..贝加的` 全部 38 套远古套装、`召唤术师`、`羊皮卷`、`小霸王币`）。
  - **后台默认语言兜底（`b71ec0b`）**：`src/handlers.rs:2208` 后台编辑账号留空 `language_iso_code` 时默认回退从 `"en"` 改为 `"zh"`。
  - **Docker 构建加速（`74e149d`）**：`Dockerfile` 引入 BuildKit 缓存挂载（`portal-cargo-reg` / `portal-cargo-git` / `portal-target`）与默认 Thin LTO（`CARGO_PROFILE_RELEASE_LTO=thin`、`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=4`），`.dockerignore` 补充忽略 `docs` 与 `README.md`。
  - 对齐配套仓库：`mu-client-zh` **`v1.0.13`**（`5ef0fec`）、`OpenMU-YANG` `master` **`ba3d91cb`**（含 `C1 70 F3 70` v1 属性快照 `be7a9cac`/`0a528723`、全量双语默认公告、新建账号默认 `"zh"` 与任务击杀进度双语化 `0ca422a0` 及单次发布 Dockerfile 优化）。

---

## 版本更新记录

- **2026-12-31（三端汉化与数据对齐）**：依据国服 S6 官方 `Data/Local` 文本基准 + `mu-client-zh v1.0.18` 裁决（`C-01`~`C-14`）：移除 `(12, 26)`，`492` 统一为 `神秘商人摩斯`，修正 `(14, 66)/(14, 67)` 与道具/套装/Drops/X店文案，货币展示统一为 `小霸王币` / `游戏点数` / `促销点数`（保留枚举/表单值兼容）。

---

## 许可

本项目仅供学习、个人自建服务器与社区运维参考；OpenMU 游戏服务端版权归 [MUnique/OpenMU](https://github.com/MUnique/OpenMU) 及其贡献者所有。
