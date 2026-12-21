# OpenMU Portal 全面优化与功能升级设计文档

- **日期**：2026-12-21
- **目标仓库**：`jimmieyangcsjs/openmu-portal`（Rust + Axum 0.8 + SQLite + 可选 PostgreSQL 直连）
- **服务端对齐基准**：`MUnique/OpenMU`（`master` 分支实体模型、配置表与 API）
- **工作区路径**：`c:\Users\Administrator\Desktop\MU`（批准后检出 `openmu-portal` 并在该目录开发、测试与提交；本设计文档同步归档至仓库 `docs/superpowers/specs/2026-12-21-openmu-portal-upgrade-design.md`）

---

## 1. 意图与背景（Intent & Why）

现有的 `openmu-portal` 已具备轻量化部署、简体中文双主题 UI、基础商城币兑换码和 8 模块运营后台，但在真实开服运营中存在以下痛点：
1. **安全与观感**：玩家前台（首页与页脚）直接暴露了游戏服务器域名和端口，既不利于安全防护，也浪费了首屏展示动态服务器活力的空间。
2. **中文化不完整**：OpenMU 的定时活动接口返回的插件显示名（如 `BloodCastleStartPlugIn`、`ChaosCastleStartPlugIn`、`Moss Merchant` 等）和装备/属性词条大量仍为英文，影响中文玩家体验。
3. **兑换码形态单一且缺乏确认反馈**：仅支持三种商城币，无法发放装备、宝石、消耗品、金币或组合礼包；玩家提交后才知道内容或已使用状态，且不支持一次性粘贴批量兑换。
4. **玩家自助能力不足**：玩家无法直观看到自己在一段时间内的游戏成长与收益，洗点/加点/换流派依赖找 GM 或手动一点点点，且洗点一旦公式写错极易出现“少点/多点”的严重事故。
5. **运营提效与实时监控缺口**：后台缺乏基于 OpenMU 真实配置的中文道具制码与礼包模板；管理员也缺少按地图维度直观查看全服在线玩家分布与位置的实时监控手段。

本次升级旨在**不修改、不重编译 OpenMU 服务端**的前提下，将 `openmu-portal` 打造成面向中文服主和玩家的完整一站式门户与运营控制台。

---

## 2. 目标、非目标与反目标（Goals, Non-Goals, Anti-Goals）

### 2.1 目标（Goals）
1. **前台去连接化与动态化**：玩家前台全面移除服务器地址和端口展示，替换为实时在线/线路健康度、近期活动实时倒计时、全服榜首与活跃概况等动态模块。
2. **全量 MU 官服规范简体中文化**：彻底汉化活动列表、装备名称、套装、卓越/幸运/追加/再生/380/荧光镶嵌词条、地图、职业与线路名；内置词典叠加后台动态覆盖，且道具/配置目录直接从 OpenMU PostgreSQL 动态同步，随服务端更新自动适配。
3. **多物品/组合礼包兑换体系**：支持商城币（WCoinC / WCoinP / 哥布林积分）、金币（Zen）、任意 OpenMU 装备/宝石/消耗品及多物品组合礼包；提供单码/批量输入 → 预览校验（含精确已使用提示）→ 自选公共仓库或指定角色背包 → 确认执行全流程。
4. **角色管理与自助成长工具**：提供周期内收益分类统计可视化、**绝对零误差的守恒洗点**、自助批量加点、带装备需求联动校验的加点模拟器、多套预设保存与一键切换，以及自助脱卡、自助洗红名、背包/仓库资产总览、转生进度预览。
5. **管理员中文制码与运维升级**：提供全简体中文道具制码器、礼包模板库、GM 道具直发台、词典同步与缺失译名管理、玩家自助规则配置、批次核销看板，以及带刷新延迟/手动刷新的各地图在线玩家实时监控面板。

### 2.2 非目标（Non-Goals）
- 不修改或 Fork `MUnique/OpenMU` 服务端代码，不要求服主重新编译 OpenMU 镜像。
- 不支持玩家**在线状态下**直接修改 PostgreSQL 中的装备、Zen 或五维属性（避免退出游戏时服务端内存回写覆盖）。
- 不引入 Node.js / React / Vue 等前端构建链或外部 CDN 资源，不破坏原项目单二进制低内存部署形态。
- 不在门户中提供玩家自助修改角色等级、大师等级、转生次数或刷物品等破坏游戏平衡的作弊能力。

### 2.3 反目标（Anti-Goals — 发生即视为失败）
- **洗点多点或少点**：无论角色是否完成 1/2/3 转、220 魔轮任务、吃过正负果实，还是后期开启转生（含阶梯/倍率/替换或累加规则），洗点后总属性点绝不可多 1 点或少 1 点。
- **吞码或双发**：因玩家在线、背包/仓库空间不足、未初始化仓库或网络异常导致的兑换失败，绝不可扣减兑换码可用次数；重试绝不可重复发放道具或货币。
- **破坏背包/仓库物品网格**：写入 `data."Item"` 的 `ItemSlot` 绝不可与已有物品重叠或越界跨页，也不能把不可存仓（`IsBoundToCharacter` / `!IsStorable`）物品塞进公共仓库。
- **监控拖垮游戏服或数据库**：管理员地图监控不可在每次刷新时制造高频无节制查询风暴。
- **破坏旧数据兼容**：已有 SQLite 数据库（旧版 `redeem_codes` / `redeem_logs` / `announcements` / `site_settings`）升级启动后必须无损自动迁移，旧商城币兑换码仍可正常预览和兑换。

---

## 3. 技术约束与已核实的 OpenMU 契约（Constraints & OpenMU Facts）

经查阅 `MUnique/OpenMU` 最新源码，确认以下硬性事实：
1. **OpenMU HTTP API 边界**：
   - `WebManager`（`OPENMU_API_KEY`）：`/api/website/status`、`/accounts`、`/login`、`/accounts/{login}/password`、`/ranking`、`/minigames/ranking`、`/events`、`/characters/{name}`、`/accounts/{login}/cash-shop/grants`。**仅能发商城币，不能发道具/Zen/改属性**。
   - `CashShop`（`OPENMU_CASHSHOP_KEY`）：`/api/accounts/{login}/cash-shop` 读取余额与待领取记录。
   - `Operator`（`OPENMU_OPERATOR_KEY`）：`GET /api/is-online/{login}`、`GET /api/status`（返回 `{ state, players, playersList: [在线角色名数组] }`）、`POST /api/send/{serverId}`、`POST /api/players/{login}/disconnect`、`PUT /api/accounts/{login}/state`、`PUT /api/accounts/{login}/password`。
   - **可选 MCP 端点**：当 OpenMU 开启 `OPENMU_MCP_ENABLED=true` 时，可通过 `X-Api-Key`（需 Viewer/Operator 角色密钥）调用 `players_list` 读取游戏服内存实时坐标 `(account, character, serverId, map, x, y, level)`。
2. **OpenMU PostgreSQL 关键表结构（`OPENMU_PG_URL`）**：
   - 配置目录（`config` schema）：`ItemDefinition`、`ItemOptionDefinition`、`IncreasableItemOption`、`ItemOptionType`、`ItemOptionOfLevel`、`ItemDefinitionItemOptionDefinition`、`ItemSetGroup`、`ItemOfItemSet`、`ItemDefinitionItemSetGroup`、`AttributeRequirement`、`CharacterClass`、`StatAttributeDefinition`、`AttributeRelationship`、`ConstValueAttribute`、`GameMapDefinition`、`PlugInConfiguration`、`QuestDefinition`、`QuestReward`。
   - 玩家数据（`data` schema）：`Account`、`Character`、`StatAttribute`、`ItemStorage`、`Item`、`ItemOptionLink`、`ItemItemOfItemSet`、`CharacterQuestState`、`MiniGameRankingEntry`、`CashShopCoinGrant`。
   - 战盟数据（`guild` schema）：`Guild`、`GuildMember`。
3. **OpenMU 背包与仓库网格契约（`InventoryConstants.cs` & `Storage.cs`）**：
   - 穿戴装备槽位：`0..=11`（12 格，不参与普通背包 2D 网格）。
   - 基础背包网格：`8 列 × 8 行 = 64 格`，槽位索引 `12..=75`。
   - 扩展背包（`Character.InventoryExtensions`，范围 `0..=4`）：每页独立为 `8 列 × 4 行 = 32 格`，第 `k` 页（`k = 0..extensions`）槽位起始 `76 + k * 32`，物品不可跨页放置。
   - 公共仓库（`Account.Vault`）：基础 `8 列 × 15 行 = 120 格`（槽位 `0..=119`）；若 `Account.IsVaultExtended = true`，扩展仓独立 `8 列 × 15 行 = 120 格`（槽位 `120..=239`），同样不可跨页放置。
   - 金额上限：背包与仓库 `Money` 均为 `0..=2_000_000_000`。
4. **降级与无 PG 模式兼容**：
   - 未配置 `OPENMU_PG_URL` 时，纯商城币兑换、排行榜、活动预告、公告设置等仍正常工作；依赖 PG 的新功能（道具/Zen 兑换、玩家自助洗点/加点/模拟器/收益快照、中文道具制码器、地图玩家详情）优雅展示配置引导提示，绝不崩溃。
   - 未配置 `OPENMU_OPERATOR_KEY` 时，所有离线写操作提示风险或按后台安全策略限制（默认：有 `Operator` 密钥时强制校验离线；无 `Operator` 密钥时后台可配是否允许“风险自担离线确认勾选”）。

---

## 4. 架构方案对比与选型（Approaches）

我们评估了三种落地架构，并最终选定 **方案一**：

| 方案 | 简述 | 权衡 | 结论 |
| --- | --- | --- | --- |
| **方案一：单 Rust 二进制 + 领域模块化 + 局部 JSON 接口** | 延续 `Axum 0.8 + SQLite + sqlx(PG) + 原生 HTML/CSS/JS`，将大文件拆分为领域模块；主页面服务端渲染，复杂交互（预览兑换、道具检索、加点模拟、地图轮询）由轻量 JSON API + 原生 JS/SVG 驱动 | 100% 保持零侵入 OpenMU、零 CDN、5～15 MB 内存、Portainer 一键部署；原生 JS 需做好模块化封装 | **已选定** |
| 方案二：Fork OpenMU 增补专用 REST API | 修改并重编译 OpenMU 服务端提供在线发道具/洗点/地图坐标接口 | 可实现在线改数据，但破坏零侵入原则，上游更新合并与重编镜像维护成本极高 | 放弃 |
| 方案三：Rust API + Vue/React SPA 重构 | 前后端彻底分离，引入 Node/Vite 前端工程 | 组件化开发快，但显著拉长 Docker 构建耗时、违背极简零依赖架构 | 放弃 |

---

## 5. 模块与功能详细设计

### 5.1 玩家前台去连接化与动态展示
- **全面移除连接信息**：
  - 删除首页 Hero 右侧 `game_domain` 与 `game_port` 展示区，删除玩家前台页脚中的 `连接：domain:port`（`game_domain` / `game_port` 配置字段可保留在后台设置中供管理员自查或后续备用，但**玩家前台所有 HTML 输出中均不渲染**）。
- **替换为动态信息面板**：
  - 首页 Hero 右侧升级为**实时服务器脉搏卡**：实时总在线人数、在线线路数 / 总线路数、总体负载百分比进度条，以及“下一场最近开启的活动名称 + 实时客户端秒级倒计时”。
  - 首页新增**全服动态速览条**（并发拉取并短缓存 30s）：当前综合榜 Top 3 强者徽章（角色名、中文职业、转生/等级、战盟），若有 PostgreSQL 连接还可展示全服角色总数 / 活跃战盟数（可通过后台设置开关）。

### 5.2 全量 MU 简体中文化与动态词典同步（含 B3）
1. **彻底修复活动名称汉化**：
   - OpenMU `UpcomingEvents.GetName` 会输出无空格插件名（如 `BloodCastleStartPlugIn`、`DevilSquareStartPlugIn`、`ChaosCastleStartPlugIn`、`IllusionTempleStartPlugIn`、`KanturuStartPlugIn`）和带空格事件名（如 `Golden Invasion`、`Red Dragon Invasion`、`White Wizard Invasion`、`Happy Hour`、`Wandering Merchants`、`Moss Merchant`、`Raklion Event`、`Crywolf Event`、`Castle Siege`、`Doppelganger event`、`Imperial Guardian event`、`Skeleton King`、`Loren Deep`、`Medusa`、`Santa` 等）。
   - `event_name_zh` 先归一化（去空格/下划线/大小写及尾部 `StartPlugIn`/`PlugIn`/`Event`），再查三层映射：**SQLite 管理员自定义覆盖 → 内置 MU 官服规范全量映射表 → 原始文本**。
   - 同时对 `ServerEvents.server_name`（如 `GameServer 0` → `游戏线路 1` 或保留自定义中文名）与活动倒计时增加前端每秒本地递减刷新。
2. **装备、属性、套装、地图、职业全量汉化 ［设计拍板］**：
   - 静态词典（`src/i18n_data.rs`）确保 **100% 覆盖全部系统级枚举**（全部 OpenMU 定时事件与入侵、全部 S6E3 地图、全职业 1/2/3 转、全部装备选项类型/卓越/再生/380/荧光镶嵌词条、全部主流套装名）以及 **S6E3 全 16 大类高频核心道具**（全宝石/组合宝石、全 1/2/3 代翅膀与披风、门票/合成材料/果实/药水、全职业主流武器与防具套装、首饰、守护宠物、常见技能卷轴，按 `(Group, Number)` 与英文名双键精确映射）。
   - 对于长尾冷门道具或 OpenMU 未来版本新增道具，自动展示 OpenMU 数据库原名并在后台 `/admin/catalog` 标为“待补充中文译名”，管理员可随时在线一键汉化并持久化至 SQLite `i18n_overrides`。
   - 角色公开档案页 `/characters/{name}` 的穿戴装备名、套装名、选项类型与属性词条全部走中文翻译渲染。
3. **动态目录同步（随 OpenMU 服务端更新）与 B3 译名管理**：
   - `CatalogCache`（`Arc<RwLock<OpenMuCatalog>>`）：启动时（若有 `OPENMU_PG_URL`）及管理员点击「同步服务端目录」时，从 OpenMU PG 一次性加载：
     - `ItemDefinition`（含 `Id`, `Group`, `Number`, `Name`, `Width`, `Height`, `Durability`, `MaximumItemLevel`, `MaximumSockets`, `IsBoundToCharacter`, `IsStorable`, `SkillId`, `IsActive`）
     - 每个道具允许的 `ItemOptionDefinition` 及子项 `IncreasableItemOption`（含 `OptionTypeId`, `Number`, `Name`, `PowerUpDefinition`, 级别选项）
     - 每个道具允许的 `ItemSetGroup`（套装）及 `ItemOfItemSet`
     - `CharacterClass`（基础属性、成长关系 `AttributeRelationship`、常数值 `ConstValueAttribute`、可加点标记 `IncreasableByPlayer`）
     - `GameMapDefinition`、`PlugInConfiguration`（解析 `ResetFeaturePlugIn`）
   - 后台新增 `/admin/catalog`（词典与目录同步页）：展示 OpenMU 物品/选项/套装/地图同步状态、一键刷新缓存、筛选“尚未有中文译名”的条目，管理员可直接在线编辑保存简体中文译名到 SQLite `i18n_overrides(category, source_key, zh_label, updated_at)`，立即在全站生效。

### 5.3 多物品/组合礼包兑换码系统（单码 + 批量 + 预览确认）

#### 5.3.1 SQLite 数据模型（向后兼容迁移）
保留现有 `redeem_codes` 和 `redeem_logs` 表，通过启动时 `PRAGMA table_info` 检测并增量 `ALTER TABLE` + 新建表实现无损升级：
- `redeem_codes` 扩展字段：
  - `reward_kind TEXT NOT NULL DEFAULT 'coin'`（`'coin' | 'bundle'`）
  - `reward_payload TEXT NOT NULL DEFAULT ''`（JSON 序列化的 `Vec<RewardEntry>`；旧记录为空时自动等价于单个 `[Coin(coin_type, amount)]`）
  - `template_id INTEGER`（可选关联礼包模板 ID）
- 新增 `reward_templates` 表（B1 礼包模板库）：
  - `id, name, description, reward_payload TEXT NOT NULL, created_at, updated_at`
- `redeem_logs` 扩展字段：
  - `reward_summary TEXT NOT NULL DEFAULT ''`（中文奖励摘要，用于个人中心与后台日志展示）
  - `reward_payload TEXT NOT NULL DEFAULT ''`（实际发放快照 JSON）
  - `delivery_target TEXT NOT NULL DEFAULT 'cashshop'`（`'cashshop' | 'vault' | 'character:<char_name>' | 'mixed'`）
  - `items_delivered INTEGER NOT NULL DEFAULT 0`（标志组合包中 PG 道具/Zen 是否已落库，用于商城币超时重试时**绝不重复发道具**）
  - `coin_progress_json TEXT NOT NULL DEFAULT ''`（记录组合包中每笔商城币子项的独立 `reference` 与发放状态，确保部分失败重试时仅补发未确认的币项）
- **注意旧表 `CHECK` 约束**：旧 `redeem_codes.coin_type` 有 `CHECK (coin_type IN ('WCoinC','WCoinP','GoblinPoints'))` 且 `amount > 0`。为保证无损迁移不重建旧表或安全重建表，迁移时采用 SQLite 标准表重建事务（`CREATE TABLE redeem_codes_v2` → 复制旧数据 → `DROP` → `RENAME`）放宽 `coin_type` 支持 `'Bundle' / 'Zen' / 'Item'` 及 `amount >= 0`，彻底兼容新老数据。

#### 5.3.2 奖励项 Schema（`RewardEntry`）
```rust
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RewardEntry {
    Coin { coin_type: String, amount: i32 }, // WCoinC | WCoinP | GoblinPoints
    Zen { amount: i32 },                     // 1..=2_000_000_000
    Item {
        definition_id: Uuid,                 // OpenMU config."ItemDefinition"."Id"
        group: i16,
        number: i16,
        name_fallback: String,               // 兜底英文名
        quantity: u16,                       // 1..=50（不可叠加装备按件占格，可叠加消耗品/宝石可按堆叠或单格处理，按 OpenMU Durability 规则）
        level: u8,                           // 0..=15
        durability: Option<f64>,             // None=使用默认耐久
        has_skill: bool,
        has_luck: bool,
        option_level: u8,                    // 0..=7（对应 +4..+28 追加或生命恢复）
        excellent_option_ids: Vec<Uuid>,     // 对应 config."IncreasableItemOption"."Id"
        ancient_set_item_id: Option<Uuid>,   // 对应 config."ItemOfItemSet"."Id"
        ancient_bonus_level: u8,             // 5 或 10（+5/+10 套装属性）
        socket_count: u8,                    // 0..=5（默认生成空镶嵌孔；莹之石词条在装备/背包/档案页完整汉化展示）
        harmony_option_id: Option<Uuid>,
        harmony_level: u8,
        has_guardian_option: bool,           // 380 强化
        expires_hours: Option<i64>,          // 限时道具（写入 data."Item"."ExpiresAt"）
    },
}
```
> **［设计拍板 · 镶嵌装备范围］**：制码器与 GM 直发默认生成带 `0..=5` 个**空荧光镶嵌孔**的装备（由玩家在游戏内自行镶嵌莹之石），同时全站角色档案与资产总览对所有已有荧光镶嵌（莹之石与奖励属性）做完整简体中文翻译；如后续需要后台预镶嵌具体莹之石，数据结构已预留向后兼容扩展空间。
>
> **关于 OpenMU 物品堆叠与耐久规则**：在 OpenMU 中，部分消耗品/宝石（如药水、部分门票）靠 `Durability` 表示数量，而多数宝石（祝福/灵魂/生命/玛雅/创造等默认 `Durability = 1`）按单件占 1×1 格存储；实现时以 `config."ItemDefinition"."Durability"` 与物品类型为依据，默认按单件生成 `quantity` 个独立 `Item`（或对 `Durability > 1` 的可堆叠药水允许指定耐久），预览时明确显示将占用的格子数。

#### 5.3.3 玩家单码 & 批量兑换流程（预览 → 自选仓库/背包 → 确认）
1. **输入支持**：`/redeem`（以及 `/account` 快捷区）升级为支持**单个输入或批量粘贴**（多行/逗号/分号/空格自动切分、自动去重、转大写，单批上限 20 个码）。
2. **第一步：校验与预览（`POST /api/redeem/preview`）**：
   - 不消耗任何库存，逐码查询数据库并结合当前登录账号历史记录返回详细诊断：
     - **可用**：列出该码包含的所有货币、Zen 与道具卡片（完整中文名称、强化 `+N`、技能/幸运/追加/卓越词条/套装/镶嵌孔/限时、单件尺寸 `W×H`）。
     - **本账号已兑换过**：明确标红提示**「您已于 YYYY-MM-DD HH:MM:SS 兑换过此码」**（同时展示该码原本包含什么奖励的只读摘要，或按安全策略展示状态与时间，消除玩家疑惑）。
     - **已被领完 / 已过期 / 已停用 / 不存在 / 批次内重复**：分别给出清晰状态徽章与中文说明。
   - 若批次中存在至少 1 个可用码，汇总所有可用码的总奖励清单（合并同类货币与 Zen、列出全部待发道具及所需格数）。
   - **目标选择器（当包含道具或 Zen 时自动出现）**：
     - 单选：**「账号公共仓库」** 或 **「指定角色背包（下拉列出该账号所有角色及当前金币/职业/等级）」**。
     - 若待发道具中存在 `IsBoundToCharacter = true` 或 `IsStorable = false` 的物品，自动禁用「公共仓库」并标明原因：“包含角色绑定物品，仅可发放至指定角色背包”。
     - 同步展示当前账号在线检测状态（已配置 `Operator` 密钥时自动检查并提示“当前离线，可安全发放”或“检测到您正在游戏中，请先完全退出游戏后再点击确认兑换”）。
3. **第二步：确认兑换（`POST /api/redeem/confirm`）**：
   - 前端将预览确认的**有效码列表 + 目标选择（`vault` / `character:<id>`）**连同 CSRF 提交。
   - 服务端执行严格预检（预占库存之前）：
     - 若含道具/Zen：强校验 `OPENMU_PG_URL` 已启用；若有 `Operator` 密钥强校验账号离线；读取目标 `ItemStorage`（仓库或角色背包，核验已初始化）、校验 Zen 加和不超过 `2,000,000,000`；使用**2D 网格放置引擎（`src/grid.rs`）**一次性为整批所有道具模拟分配空位（支持基础页与扩展页独立排布），任一道具放不下则**整批拒绝或精确提示缺少空间，绝不扣减任何兑换码库存**。
   - 逐码事务落地与部分失败策略 **［设计拍板］**：
     - **批量前置整批网格校验**：预检阶段将本批全部可用码的待发道具合并模拟排布；若目标仓库/背包空间不足，**整批前置拒绝、零扣减任何码库存**并提示所需格数，让玩家清理空间或取消勾选部分码后重试。
     - **批量中段单码隔离**：逐码执行时，若某个码在并发下已被他人领完或校验失败，仅回滚/跳过该单码，已成功的码保留成功结果并在结果卡片逐条汇报。
     - **混合礼包部分失败处理**：SQLite `BEGIN IMMEDIATE` 预占库存 → 若含道具/Zen，先在 PostgreSQL 单事务中锁定目标 `ItemStorage` 并写入全部道具与 Zen（失败则立即回滚 SQLite 预占名额）→ 落库成功后标记 `items_delivered = 1` → 再依次调用 OpenMU 幂等发币接口（每项独立 `reference = "{base}-c{idx}"` 并更新 `coin_progress_json`）。若在 `items_delivered = 1` 后某笔商城币遇到异常/4xx，**不回滚已入库的道具、不退还兑换码名额**，将流水标记为 `uncertain` 并记录未完成币项，管理员在「核销与发放日志」点击「幂等重试」时**仅补发未确认的商城币子项**，绝不重发道具。
   - 返回逐码执行结果汇总卡片（成功几条、跳过几条、实际到账位置与明细）。

---

### 5.4 角色管理工作台（收益统计 + 零误差洗点 + 批量加点 + 模拟器 + 预设 + A1～A5）

在玩家前台 `/account` 的「我的角色」表格中，为每个角色新增 **「角色管理」** 入口，进入专属工作台 `/account/characters/{name}`（服务端严格校验角色归属当前登录账号）。

#### 5.4.1 周期内游戏收益统计（分类 + 可视化）
- **数据来源融合**：
  1. **门户轻量角色快照（SQLite `character_snapshots`）**：
     - 字段：`id, login_name, character_id, character_name, captured_at, level, master_level, resets, experience, master_experience, inventory_money, vault_money, w_coin_c, w_coin_p, goblin_points`
     - 采集策略：后台 Tokio 定时任务每 60 分钟通过**单条纯 PostgreSQL 批量查询**（`data."Character"` 关联 `data."Account"` 及其 `WCoinC`/`WCoinP`/`GoblinPoints` 与 `ItemStorage` 金额，不触发任何 HTTP 扇出）对近期活跃角色写一次快照；玩家打开 `/account` 或角色管理页时也触发一次带 10 分钟防抖的即时快照；自动清理 90 天前的旧快照。
  2. **OpenMU 小游戏记录**：按周期查询 `data."MiniGameRankingEntry"`（若存在）统计该角色血色城堡/恶魔广场/赤色要塞等参与场次、累计积分与最高分。
  3. **商城与兑换收益**：按周期聚合 SQLite `redeem_logs`（成功记录）及 OpenMU `data."CashShopCoinGrant"`。
- **展示效果**：
  - 周期切换标签：`今日` / `近 7 天` / `近 30 天`。
  - 分类 KPI 卡片（带净增量正负高亮徽章）：
    - **成长进度**：等级增量、经验值净增长、大师等级/大师经验增量、转生次数变化。
    - **金币与货币**：角色背包 Zen 变动、公共仓库 Zen 变动、周期内商城币入账（WCoinC / WCoinP / 哥布林积分）。
    - **副本与活动**：小游戏参与场次、总积分、最佳单场分。
    - **兑换收获**：周期内通过兑换码获得的货币与道具笔数。
  - **纯 SVG 可视化图表**：近 7 天 / 30 天每日经验增量与金币变化柱状/折线图（延续门户暗金美学，零外部 JS 库）。
  - *首次部署提示*：若角色快照刚建立不足 1 周期，友好展示“已开始记录角色成长快照，将随您的游戏进程自动累计周期收益”，同时立即展示当前总资产、历史小游戏与兑换记录。

#### 5.4.2 绝对零误差的属性点重置（洗点）
- **核心算法（守恒法为主 + 公式拆解核验为辅）**：
  1. 从 `OpenMuCatalog` 读取该角色 `CharacterClass` 的 `StatAttributeDefinition` 列表，筛选 `IncreasableByPlayer == true` 的属性集合 `S`（通常为力量/敏捷/体力/智力，圣导师系额外包含统率）及其初始 `BaseValue[a]`。
  2. 在 PostgreSQL 事务中加锁读取角色当前 `LevelUpPoints` 及 `data."StatAttribute"` 中 `a ∈ S` 的当前值 `Current[a]`。
  3. **守恒校验与回收**：
     - 若存在 `Current[a] < BaseValue[a]`（异常存档），按 `delta[a] = 0` 且不强制倒扣，防止凭空扣点；正常情况下 `delta[a] = Current[a] - BaseValue[a]`。
     - `reclaimed_points = Σ delta[a]`（使用 `i64` 累加防溢出）。
     - `new_level_up_points = current_level_up_points + reclaimed_points`。
     - 将每个 `a ∈ S` 更新为 `BaseValue[a]`，将 `Character.LevelUpPoints` 更新为 `new_level_up_points`。
     - **数学不变量**：重置前 `LevelUpPoints + Σ Current[a]` ≡ 重置后 `new_level_up_points + Σ BaseValue[a]`。因此 1 转/2 转/220 魔轮任务补差/3 转送点、正负果实点数（`UsedFruitPoints` / `UsedNegFruitPoints`）、未来开启转生（`ResetConfiguration` 阶梯/累加/替换）赠送点全部 **100% 精确守恒，零误差**。
  4. **透明拆解展示**：同时计算并展示「当前总可分配点池」「当前已投入五维」「未分配点数」，以及基于 OpenMU 配置推算的参考构成（基础升级点 / 转职与 220 任务点 / 果实净点 / 转生点）供玩家直观确认。
- **每日次数限制与费用规则 ［设计拍板］**：
  - 玩家自助洗点与一键切换预设**默认免费**。
  - SQLite 新增 `player_action_logs(id, login_name, character_id, action_type, detail, created_at)`，按**北京时间自然日**统计当日洗点/切换预设次数。
  - 管理员可在后台设置「每日允许洗点/切预设总次数」（默认 `3` 次，`0` 表示不限制），以及可选费用（默认 `0` 免费）：
    - 若配置为 **Zen 费用**：在同一 PostgreSQL 原子事务内优先扣除角色背包 Zen，不足时自动从公共仓库 Zen 补足；总额不足则拒绝操作。
    - 若配置为 **WCoinC / WCoinP / 哥布林积分费用**：要求已配置 `OPENMU_CASHSHOP_KEY`；先查询确认余额 ≥ 费用，再通过 OpenMU 官方 `CashShop` 负额幂等扣费接口扣款后执行 PG 洗点/洗红事务（若 PG 失败则自动调用正额幂等退款接口并写审计日志），避免直接篡改 `Account` 币字段与 `CashShopCoinGrant` 冲突。
  - 执行前强校验账号离线（已配 `Operator` 密钥时）+ 二次确认弹窗。
- **穿戴装备需求冲突策略 ［设计拍板］**：
  - 对齐 OpenMU 原生 `ResetCharacterAction` 行为与玩家“先洗点→紧接着批量加点再进游戏”的常见操作路径，**不因身上穿着装备而硬拦截洗点或切换预设**；但会在洗点确认弹窗与加点模拟器中以**醒目红色列表**标出所有因属性不足将暂时无法生效的穿戴装备（需二次确认），引导玩家洗点后立即使用「自助批量加点」或「切换预设」补足需求后再登录游戏。

#### 5.4.3 自助批量加点
- 玩家输入要追加的 `力量 / 敏捷 / 体力 / 智力`（圣导师系额外显示 `统率`）增量，提供快捷步进按钮（`+10` / `+50` / `+100` / `+500` / `全加此项`）。
- 前端实时计算剩余自由点与结果值；后端在 PG 事务中强校验：账号离线、全部增量 ≥ 0、增量总和 ≤ 当前 `LevelUpPoints`、加点后单项不超过 OpenMU `AttributeDefinition.MaximumValue`（默认 `65535`），原子扣减 `LevelUpPoints` 并累加 `StatAttribute`。

#### 5.4.4 加点模拟器 + A1 装备穿戴需求联动校验
- 后端下发该角色当前职业的 OpenMU `AttributeRelationship` 系数表、初始 `BaseValue`、当前总可分配点池（已加 + 自由点），以及**当前穿戴装备（槽位 0..=11）的中文名与实际五维需求**。
- 前端纯原生 JS 实时计算模拟面板：
  - 拖拽滑块或输入目标五维，即时显示剩余点数与模拟衍生属性：**生命值 HP、魔法值 MP、防护值 SD、体力值 AG、最小/最大物理攻击、魔法攻击、防御力、攻击速度、攻击成功率、防御成功率**（严格按 OpenMU `CharacterClass` 的 `AttributeRelationship` 与 `ConstValueAttribute` 公式计算）。
  - **A1 装备需求联动检查**：逐件比对角色当前已穿戴装备的力/敏/体/智/统需求；若模拟方案中某项低于某件装备需求，立即在模拟区高亮警示（如“龙王之铠 +13 需要力量 482，当前模拟 420，将无法生效”）。
  - 模拟器底部提供两个快捷操作：**「保存为加点预设」** 和 **「按此方案直接应用（洗点并加点）」**。

#### 5.4.5 多套加点预设保存与一键切换
- SQLite 新增 `stat_presets` 表：`id, login_name, character_id, name, note, strength, agility, vitality, energy, leadership, created_at, updated_at`（单角色上限 10 套，唯一名校验）。
- 支持从“当前角色加点”一键另存为预设，或从“加点模拟器”保存预设，支持重命名与删除。
- **一键切换预设**：
  - 离线校验 + 每日次数配额校验（与洗点共用每日配额）。
  - 在单个 PG 事务内：先按守恒公式计算角色当前总可用点池，校验预设要求的增量总和 `Σ (preset[a] - base[a])` 是否 ≤ 总可用点池（以及各项 ≥ `base[a]` 且 ≤ 上限）；若不足则拒绝并告知差多少点；充足则一次性将五维设为预设值、余数写入 `LevelUpPoints`，绝不丢点。

#### 5.4.6 A2～A5 玩家便利功能
- **A2 自助脱卡（一键回勇者大陆）**：离线校验 + 后台开关，将角色位置重置为勇者大陆 `(125, 125)`。
- **A3 自助洗红名**：离线校验 + 后台开关 + 可选 Zen/WCoin 费用（默认免费），仅在角色处于红名/PK > 0 时可点击，清除 `PlayerKillCount = 0`、`State = 3`、`StateRemainingSeconds = 0`。
- **A4 账号背包与公共仓库资产总览**：在 `/account` 展示当前账号公共仓库金币 + 各角色背包金币合计，以及仓库/各角色背包中常见宝石（祝福、灵魂、生命、玛雅、创造、再生、守护、守护宝石组合等）的数量汇总与物品中文清单（只读）。
- **A5 转生进度预览**：解析 OpenMU `config."PlugInConfiguration"` 中 `ResetFeaturePlugIn` 的启用状态与 `Configuration` JSON；若服务端已启用转生，自动套用与 `ResetProgressionCalculator.cs` 一致的阶梯计算逻辑，在角色管理页展示“当前转生 / 下次转生所需等级、所需 Zen、所需材料及转生后可得属性点”；未启用时不干扰界面。

---

### 5.5 管理员后台升级（中文道具制码 + 模板库 + GM 直发 + 规则配置 + 实时地图监控）

#### 5.5.1 中文道具制码器 & B1 礼包模板库 & B5 批次看板
- `/admin/codes` 制码表单升级为双模式（或统一组合生成器）：
  - **快捷单货币模式**（兼容老习惯，一步生成 WCoinC / WCoinP / 哥布林积分码）。
  - **多物品 / 组合礼包模式**：
    - 可从 **礼包模板库** 一键载入，或动态添加多条奖励项（货币 / Zen / 游戏内道具）。
    - **中文道具选择器**：按 OpenMU 16 个物品大类筛选 + 中英文关键词实时检索（调用 `/admin/api/catalog/items`）；选中具体道具后，表单通过 `/admin/api/catalog/item/{id}` 动态渲染**该道具合法的属性选项**（强化等级范围 `0..=MaximumItemLevel`、武器技能开关、幸运开关、追加等级、所属卓越词条多选、所属套装下拉、镶嵌孔 `0..=MaximumSockets`、再生/380、限时小时数、数量），全程简体中文显示。
    - 可勾选“同时保存为礼包模板”以便后续复用。
- **B1 礼包模板库（`/admin/templates`）**：独立管理已保存的礼包模板（新增、编辑、复制、删除、一键跳去生成兑换码、一键跳去 GM 直发）。
- **B5 批次核销看板与增强导出**：
  - 在 `/admin/codes` 顶部增加批次汇总折叠/卡片视图（按备注/批次分组统计总数、已核销、剩余、核销率与奖励内容中文摘要）。
  - CSV/TXT 导出新增“奖励明细（中文）”列。

#### 5.5.2 B2 GM 道具直发台
- 在 `/admin/grants` 页面新增 **「手动发放游戏道具 / Zen」** 面板，复用与制码器完全一致的中文道具与组合礼包选择器。
- 管理员填写目标账号、选择发往「公共仓库」或「指定角色背包」（输入账号后 AJAX 加载该账号旗下角色列表），服务端校验离线 + 2D 网格空间 + 写入 PG + 写入 `redeem_logs` 与 `admin_audit_logs`。

#### 5.5.3 B4 玩家自助服务规则配置
- 在 `/admin/announcements` 的「站点运行参数」中新增**玩家自助功能配置区**（写入 SQLite `site_settings`，即时生效）：
  - 开放玩家自助洗点与预设切换（开关，默认开）
  - 每日洗点/切换预设最大次数（数字，`0` = 不限，默认 `3`）
  - 洗点费用类型与金额（`免费` / `Zen` / `WCoinC` / `WCoinP` / `GoblinPoints`，默认免费 `0`）
  - 开放玩家自助批量加点（开关，默认开）
  - 开放玩家自助脱卡回城（开关，默认开）
  - 开放玩家自助洗红名（开关，默认开）及费用（默认免费 `0`）
  - 地图在线监控默认自动刷新间隔（默认 `30` 秒，可选关闭/15/30/60/120）
  - 首页显示全服排行榜与统计概览（开关，默认开）

#### 5.5.4 管理员后台：各地图在线玩家实时监控（`/admin/live-map`）
- **侧边栏新增独立模块**：「实时地图监控」（置于「玩家与实时运维」分组下）。
- **双通道数据获取（自动择优、零侵入）**：
  1. **高精度内存通道（可选）**：当配置 `OPENMU_OPERATOR_KEY` 且配置了 `OPENMU_MCP_URL`（或启用 `OPENMU_MCP_ENABLED=true` 指向 `{openmu_root_url}/mcp`）时，调用 OpenMU MCP `players_list`（JSON-RPC over HTTP），直接拿到游戏服内存级实时 `(account, character, serverId, map, x, y, level)`，再辅以 PG 一次性补齐职业/转生/战盟名称。
  2. **标准零配置通道（默认兜底）**：使用 `OPENMU_OPERATOR_KEY` 调用 OpenMU 原生 `GET /api/status` 拿到实时在线角色名列表 `playersList`，再用单次 PostgreSQL `WHERE c."Name" = ANY($1)` 查询读取每个在线角色的账号、职业、等级/大师/转生、所在地图、最近存档坐标 `(X, Y)`、红名状态与战盟。
  - 前端始终清晰标注当前数据源徽章：`内存实时坐标` 或 `实时在线名单 · 最近存档坐标`。
- **性能保护与节流机制**：
  - **服务端短缓存 + 单飞互斥**：`LiveMapCache`（TTL 默认 5 秒，手动强制刷新最小间隔 3 秒），避免多个后台窗口或高频点击同时冲击 OpenMU 与 PostgreSQL。
  - **前端智能轮询控制**：
    - 顶部提供刷新模式下拉框：`仅手动刷新` / `每 15 秒` / `每 30 秒（默认）` / `每 60 秒` / `每 120 秒`（记入浏览器 `localStorage`，且遵循后台默认设置）。
    - 提供显眼的 **「立即手动刷新」** 按钮（带加载中禁用态与上次刷新北京时间）。
    - 监听浏览器 `visibilitychange` 事件：后台标签页不可见时自动暂停定时轮询，切回前台时恢复，进一步降低无效请求。
- **动态展示交互**：
  - **各地图人数分布卡片**：按在线人数降序展示当前有玩家的地图（中文地图名、在线人数、占比进度条、活跃线路标签）；支持切换查看“仅有人地图 / 全部地图”与按角色名/账号/战盟实时搜索过滤。
  - **256×256 SVG 迷你坐标雷达图**：选中某张地图后，右侧/下方渲染该地图的 `0..255 × 0..255` 网格雷达，动态绘制所有该地图在线玩家的坐标点（安全区/红名/GM 不同颜色区分，带悬停 Tooltip 显示角色名、职业、等级、坐标 `(X, Y)`，点击点位高亮对应表格行）。
  - **该地图玩家明细表**：展示角色名、所属账号、职业、等级/大师/转生、坐标 `(X, Y)`、战盟、红名状态，并支持一键跳转「账号详情」「角色编辑」「查看装备」及「强制踢下线」。

---

## 6. 代码模块化与留给实现者的边界（Left to Builder）

为避免单文件过度膨胀并保障可维护性，本次开发将按领域拆分 Rust 模块（保留现有 URL 路由向后兼容）：
- `src/i18n.rs` + `src/i18n_data.rs`：时间、状态与完整 MU 官服规范静态简体中文词典（活动/物品/词条/套装/地图/职业）。
- `src/catalog.rs`：OpenMU PostgreSQL `config.*` 动态目录加载、缓存与结合 SQLite `i18n_overrides` 的统一翻译查询层。
- `src/grid.rs`：OpenMU 2D 背包/仓库网格碰撞检测与最优空位分配引擎（覆盖普通仓/扩展仓、普通包/扩展包 0～4 页，附全量单元测试）。
- `src/stats.rs`：守恒洗点算法、OpenMU 属性构成核算、职业衍生属性公式导出、穿戴装备需求核算（附 1/2/3 转、220、果实、转生、圣导师统率全场景单元测试）。
- `src/snapshots.rs`：角色周期收益快照采集任务（后台定时 + 访问防抖）与 1d/7d/30d 分类聚合计算。
- `src/live_map.rs`：双通道（MCP 内存 / `/api/status`+PG）在线玩家地图分布采集与 TTL 防穿透缓存。
- `src/redeem.rs`：多物品/组合礼包兑换码预览校验、批量兑换编排、在线与网格前置检查及幂等发放/回滚引擎。
- `src/db.rs` / `src/pg.rs` / `src/openmu.rs`：分别收敛 SQLite 存储、PG 读写操作与 OpenMU HTTP/MCP 客户端。
- `src/handlers/` 与 `src/views/`：按模块拆分前台（`portal`、`character`、`redeem`）与后台（`admin_codes`、`admin_catalog`、`admin_live_map` 等），`static/app.js` 与 `static/style.css` 保持原生零外部依赖。

**留给实现阶段决定的工程细节**：
- 具体的 CSS 类名、响应式断点微调、SVG 图标补充。
- SQLite 迁移的精确 SQL 脚本细节与索引命名。
- 单元测试的具体夹具构造方式（需覆盖 `grid`、`stats`、`redeem`、`i18n`、`snapshots`、`live_map` 核心路径，并确保 `cargo test` 全部通过）。
