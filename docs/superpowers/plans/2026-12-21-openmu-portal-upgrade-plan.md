# OpenMU Portal 全面优化与功能升级 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Upgrade `jimmieyangcsjs/openmu-portal` into a full-featured Simplified Chinese OpenMU player portal and admin console with hidden frontend host/port + dynamic server pulse, complete MU Chinese localization synced with OpenMU PostgreSQL config, multi-item/bundle & batch preview-confirm redemption, player character workbench (period earnings, zero-drift stat reset, batch add-stats, stat simulator with gear checks, presets, unstuck/clear-PK/vault overview/reset preview), admin Chinese item code builder/templates/GM grants/catalog overrides, and a throttled live map online-player monitor.

**Architecture:** Keep the single-binary, zero-CDN, zero-OpenMU-modification Rust (`Axum 0.8` + `Tokio` + `sqlx` SQLite/PostgreSQL + `reqwest/rustls`) stack. Decompose new domain logic into focused modules (`i18n_data`, `grid`, `stats`, `catalog`, `redeem`, `snapshots`, `live_map`) while splitting new player/admin handlers and views out of the existing `handlers.rs`/`views.rs` files. Use server-rendered HTML for page shells and lightweight JSON endpoints + native JS/SVG for interactive flows (batch preview redeem, item picker, stat simulator, live map radar polling).

**Tech Stack:** Rust 2021, Axum 0.8, Tokio 1, SQLx 0.8 (`sqlite`, `postgres`, `uuid`, `chrono`), Reqwest 0.12 (`rustls-tls`), Serde / serde_json, Vanilla JS + Inline SVG + CSS.

**Spec:** [2026-12-21-openmu-portal-upgrade-design.md](file:///C:/Users/Administrator/.gemini/antigravity/brain/c93415e4-9831-4882-a255-51994e55123e/2026-12-21-openmu-portal-upgrade-design.md) (will be copied into `docs/superpowers/specs/2026-12-21-openmu-portal-upgrade-design.md` in Task 1).

## Global Constraints

- Zero external CDN assets, zero Node.js/Python runtime or frontend build tools; everything compiles into one Rust binary.
- Zero modifications to `MUnique/OpenMU` server source code; interact strictly through OpenMU's existing HTTP API (`WebManager`, `CashShop`, `Operator`, optional `/mcp`) and PostgreSQL (`OPENMU_PG_URL`).
- 100% Simplified Chinese user-facing UI; all timestamps formatted in Beijing Time (`UTC+8`); all dynamic HTML strictly escaped via `views::esc`.
- Player-facing HTML pages must NEVER display `game_domain` or `game_port`.
- All write operations to OpenMU PostgreSQL (item/Zen delivery, stat reset, batch add-stats, preset switch, unstuck, clear-PK) require offline verification when `OPENMU_OPERATOR_KEY` is configured.
- Every state-changing POST endpoint requires constant-time CSRF verification (`constant_time_str_eq`).
- Existing SQLite databases (`portal.db`) must migrate losslessly on startup without breaking legacy coin codes or logs.
- Graceful degradation when `OPENMU_PG_URL` or `OPENMU_OPERATOR_KEY` or `OPENMU_CASHSHOP_KEY` is absent.

## Review Focus

1. **Batch redeem edge cases (dedup, already-used timestamp, bound-item vault lock)**: Pasting duplicate codes, previously-used codes by the same account, and bound/non-storable items in one batch must deduplicate cleanly, show exact Beijing timestamps for already-used codes, forbid Vault selection when any item is bound/non-storable, and never mutate stock during preview. *(Pinned in Task 7 tests)*
2. **Legacy SQLite lossless migration**: Opening an existing `portal.db` created with the original `CHECK (coin_type IN ('WCoinC','WCoinP','GoblinPoints'))` constraint and populated rows must migrate cleanly, preserve all historical rows/FKs, and accept new `Bundle`/`Item`/`Zen` codes. *(Pinned in Task 5 tests)*
3. **Stat reset conservation across classes & anomalies**: Resetting stats on Dark Lord (leadership increasable) vs non-Dark Lord (leadership fixed), with 1st/2nd/220/3rd quests, fruit points, resets, or corrupted under-base stats must preserve 100% of spendable points without ever gaining or losing 1 point. *(Pinned in Task 4 tests)*
4. **2D inventory/vault page-boundary collision**: Allocating a `2×4` item when page 0 has only 1 free row left at the bottom must NEVER straddle the page boundary (`slot 68..75` into `76+` for inventory, or `row 14 -> row 15` for extended vault); it must advance cleanly to page 1. *(Pinned in Task 3 tests)*
5. **Live map cache throttling & player HTML zero-leak**: Rapid `/admin/api/live-map?force=1` requests within 3s must return cached snapshots without hammering OpenMU/PG; rendered player pages (`/`, `/account`, `/redeem`, `/ranking`, `/events`) must never contain `game_domain` or `game_port`. *(Pinned in Task 8 and Task 9 tests)*

---

## File Structure

- **Create**:
  - `docs/superpowers/specs/2026-12-21-openmu-portal-upgrade-design.md` — Archived approved spec
  - `docs/superpowers/plans/2026-12-21-openmu-portal-upgrade-plan.md` — Archived implementation plan
  - `src/i18n_data.rs` — Static MU S6E3 Simplified Chinese dictionary (all events, maps, classes, item groups, high-frequency S6E3 items across 16 groups, options, excellent, harmony, guardian, socket Seed Spheres, ancient sets)
  - `src/grid.rs` — OpenMU 2D inventory & vault grid collision detector & multi-item batch allocator
  - `src/stats.rs` — Conservation stat reset, point breakdown estimator, batch add validator, preset applicator, simulator formula evaluator, equipped-item requirement checker
  - `src/catalog.rs` — Dynamic OpenMU PG `config.*` loader, `Arc<RwLock<OpenMuCatalog>>` cache, three-layer translation resolver (`i18n_overrides` -> `i18n_data` -> OpenMU raw name), `ResetFeaturePlugIn` parser
  - `src/redeem.rs` — `RewardEntry` / `RewardBundle` model, batch code parser, preview engine, upfront grid-checked confirm orchestrator, mixed-bundle coin-only retry logic
  - `src/snapshots.rs` — 60-minute background character snapshot collector, visit debouncer, 1d/7d/30d period earnings aggregator
  - `src/live_map.rs` — Dual-channel (optional MCP memory -> fallback `/api/status` + single PG query) online map distribution service with 5s TTL + singleflight lock + 3s manual-refresh cooldown
  - `src/handlers_player.rs` — New player routes (batch redeem JSON preview/confirm, character workbench, period earnings, stat reset, batch add-stats, simulator API, presets CRUD/apply, unstuck, clear-PK)
  - `src/views_player.rs` — Player HTML renderers for upgraded home pulse, batch preview/confirm redeem center, account vault/bag asset overview, and character workbench (SVG charts, stat simulator, preset manager)
  - `src/handlers_admin_ext.rs` — New admin routes (catalog items/options JSON, bundle code generation, templates CRUD, GM item/Zen grant + account characters JSON, catalog sync & i18n override CRUD, live-map page & JSON API)
  - `src/views_admin_ext.rs` — Admin HTML renderers for Chinese item code builder, batch summary dashboard, templates library, GM item grant panel, catalog/i18n manager, and live-map 256×256 SVG radar monitor
- **Modify**:
  - `src/main.rs` — Register new modules, initialize `CatalogCache`/`LiveMapService`/snapshot background task, mount all new player & admin routes
  - `src/config.rs` — Add optional `OPENMU_MCP_ENABLED` / `OPENMU_MCP_URL` config fields
  - `src/i18n.rs` — Upgrade `event_name_zh`, add `server_name_zh`, `item_group_zh`, `item_name_zh`, `ancient_set_zh`, `attribute_name_zh`, `resolve_override`
  - `src/icons.rs` — Add needed inline SVG icons (`map`, `radar`, `sliders`, `layers`, `package`, `sparkles`, `compass`, `book`)
  - `src/db.rs` — Lossless SQLite migration (`redeem_codes` v2, `redeem_logs` extensions, `reward_templates`, `i18n_overrides`, `stat_presets`, `character_snapshots`, `player_action_logs`), expanded `EffectiveSettings`, new CRUD & batch analytics queries
  - `src/pg.rs` — Add catalog SQL loaders, atomic item/Zen delivery, atomic stat reset/add/preset/PK-clear with optional Zen fee, vault/inventory asset query, minigame period query, batch snapshot query, online players-by-names query
  - `src/openmu.rs` — Add `operator_server_status` (`GET /api/status`), `mcp_list_live_players`, and `cash_shop_grant_via_cashshop_key` (supporting negative fee deduction & refund)
  - `src/handlers.rs` — Add new fields to `AppState`, wire home highlights, update `admin_settings_post` for B4 fields, update `admin_retry_log_post` to delegate mixed-bundle retry
  - `src/views.rs` — Remove `game_domain:game_port` from `layout` & `home_page`, replace with dynamic pulse & highlights, upgrade `events_page` & `character_page` full Chinese rendering, add sidebar links for Templates / Catalog / Live Map, add B4 settings form fields
  - `static/app.js` & `static/style.css` — Add interactive JS controllers (live event countdowns, batch redeem preview/confirm, stat simulator + gear check, Chinese item picker & bundle builder, live-map radar & smart polling) and matching dark-gold / OLED admin styles
  - `README.md` & `.env.example` — Document new features and optional `OPENMU_MCP_ENABLED` / `OPENMU_MCP_URL` variables

---

### Task 1: Workspace Bootstrap, Spec/Plan Archival & Module Scaffolding

**Files:**
- Create: `c:\Users\Administrator\Desktop\MU\*` (initialized from `jimmieyangcsjs/openmu-portal`)
- Create: `docs/superpowers/specs/2026-12-21-openmu-portal-upgrade-design.md`
- Create: `docs/superpowers/plans/2026-12-21-openmu-portal-upgrade-plan.md`
- Modify: `src/config.rs`

**Interfaces:**
- Produces: Bootstrapped git repository in `c:\Users\Administrator\Desktop\MU` with `Config::openmu_mcp_url: Option<String>` and passing baseline `cargo test`.

- [ ] **Step 1: Populate workspace from `jimmieyangcsjs/openmu-portal` and initialize git repo**
  Copy extracted `openmu-portal-main` contents into `c:\Users\Administrator\Desktop\MU`, run `git init`, set remote `origin` to `https://github.com/jimmieyangcsjs/openmu-portal.git`, and archive the spec and plan into `docs/superpowers/specs/` and `docs/superpowers/plans/`.

- [ ] **Step 2: Run baseline unit tests**
  Run: `cargo test`
  Expected: All existing tests pass (`config`, `db`, `security`).

- [ ] **Step 3: Add `openmu_mcp_url` test and field in `src/config.rs`**
  Write unit test `derives_mcp_url_when_enabled` asserting `derive_mcp_url("http://openmu-server:8080", true, None) == Some("http://openmu-server:8080/mcp".to_string())`, `derive_mcp_url("http://openmu-server:8080", false, None) == None`, and custom URL override works. Add `pub openmu_mcp_url: Option<String>` to `Config` driven by `OPENMU_MCP_URL` or `OPENMU_MCP_ENABLED=true`.

- [ ] **Step 4: Run `cargo test` and commit**
  Run: `cargo test`
  Expected: PASS.
  Commit: `chore: bootstrap openmu-portal workspace and archive upgrade spec/plan`

---

### Task 2: Full MU Simplified Chinese Dictionary & Event/Item/Option Translation

**Files:**
- Create: `src/i18n_data.rs`
- Modify: `src/i18n.rs`
- Modify: `src/main.rs` (declare `mod i18n_data;`)

**Interfaces:**
- Consumes: `HashMap<(String, String), String>` overrides map (keyed by `(category, source_key)`).
- Produces:
  - `i18n::event_name_zh_with(name: &str, overrides: &HashMap<(String, String), String>) -> String`
  - `i18n::event_name_zh(name: &str) -> String`
  - `i18n::server_name_zh(name: &str) -> String`
  - `i18n::item_group_zh(group: i16) -> &'static str`
  - `i18n::item_name_zh(group: Option<i16>, number: Option<i16>, raw_name: &str, overrides: &HashMap<(String, String), String>) -> String`
  - `i18n::ancient_set_zh(name: &str, overrides: &HashMap<(String, String), String>) -> String`
  - `i18n::attribute_name_zh(name: &str) -> String`
  - `i18n::option_type_zh(t: &str) -> String`
  - `i18n::map_name_zh_with(map_name: Option<&str>, overrides: &HashMap<(String, String), String>) -> String`

- [ ] **Step 1: Write failing unit tests in `src/i18n.rs`**
  Test `event_names_match_openmu_plugin_resources` covering exact OpenMU strings:
  - `"BloodCastleStartPlugIn"` -> `"血色城堡"`
  - `"DevilSquareStartPlugIn"` -> `"恶魔广场"`
  - `"ChaosCastleStartPlugIn"` -> `"赤色要塞"`
  - `"IllusionTempleStartPlugIn"` -> `"幻影寺院"`
  - `"KanturuStartPlugIn"` -> `"坎特鲁噩梦塔"`
  - `"Golden Invasion"` -> `"黄金部队入侵"`
  - `"Red Dragon Invasion"` -> `"火龙王入侵"`
  - `"White Wizard Invasion"` -> `"白巫师入侵"`
  - `"Happy Hour"` -> `"双倍经验欢乐时光"`
  - `"Wandering Merchants"` -> `"流浪商人来访"`
  - `"Moss Merchant"` -> `"莫斯神秘商人"`
  - `"Raklion Event"` -> `"冰霜巨蛛事件"`
  - `"Crywolf Event"` -> `"狼魂要塞攻防战"`
  - `"Castle Siege"` -> `"罗兰攻城战"`
  - `"Doppelganger event"` -> `"生魂广场"`
  - `"Imperial Guardian event"` -> `"帝国要塞"`
  Test `item_and_option_translations_and_override_precedence` asserting `(14, 13)` -> `"祝福宝石"`, `(14, 14)` -> `"灵魂宝石"`, `(12, 15)` -> `"玛雅之石"`, `"Jewel of Harmony Option"` -> `"再生强化"`, `"Maximum Health"` -> `"最大生命值"`, and confirming an `overrides` entry beats the static dictionary.

- [ ] **Step 2: Run test to verify failure**
  Run: `cargo test i18n::tests`
  Expected: FAIL (missing functions & `"BloodCastleStartPlugIn"` returns raw English).

- [ ] **Step 3: Implement `src/i18n_data.rs` and upgrade `src/i18n.rs`**
  Populate `src/i18n_data.rs` with:
  - All 16 OpenMU item group labels (`0=剑类武器`, `1=斧类武器`, `2=权杖与锤`, `3=矛类武器`, `4=弓弩与箭矢`, `5=法杖与魔书`, `6=盾牌`, `7=头盔`, `8=铠甲`, `9=护腿`, `10=护手`, `11=靴子`, `12=翅膀/披风/莹之石/技能珠`, `13=宠物/饰品/门票`, `14=宝石/药水/宝箱/材料`, `15=魔法卷轴`).
  - Curated comprehensive MU S6E3 Chinese item lookup table by `(group, number)` and normalized English name (all jewels, bundled jewels, fruits, potions, tickets, chaos mix materials, 1st/2nd/3rd wings & capes, mainstream weapons/armor sets/shields for all 7 classes, rings/pendants/pets, skill orbs & scrolls).
  - Full S6E3 ancient set names, item option types (including `"Jewel of Harmony Option"`, `"Ancient Bonus Option"`, `"Socket Bonus Option"`, `"Blue/Black/Gold Fenrir Option"`, `"Dark Horse Option"`), and OpenMU `Stats` attribute display names (HP/MP/SD/AG/damage/defense/excellent/socket Seed Sphere effects).
  Implement normalized matching and three-layer override resolution in `src/i18n.rs`.

- [ ] **Step 4: Run tests and verify pass**
  Run: `cargo test i18n::tests`
  Expected: PASS.

- [ ] **Step 5: Commit**
  `git add src/i18n.rs src/i18n_data.rs src/main.rs && git commit -m "feat(i18n): add full OpenMU event, item, option, and ancient set Chinese localization"`

---

### Task 3: OpenMU 2D Inventory & Vault Grid Collision Engine

**Files:**
- Create: `src/grid.rs`
- Modify: `src/main.rs` (declare `mod grid;`)

**Interfaces:**
- Produces:
  - `pub struct GridSpec` with `GridSpec::vault(extended: bool)` and `GridSpec::inventory(extensions: u8)`
  - `pub struct OccupiedItem { pub slot: u8, pub width: u8, pub height: u8 }`
  - `pub struct ItemFootprint { pub width: u8, pub height: u8, pub label: String }`
  - `pub enum GridAllocError { InvalidSize(String), OutOfSpace { failed_item: String, width: u8, height: u8, allocated: usize, total: usize } }`
  - `pub fn allocate_slots(spec: &GridSpec, existing: &[OccupiedItem], incoming: &[ItemFootprint]) -> Result<Vec<u8>, GridAllocError>`
  - `pub fn count_free_cells(spec: &GridSpec, existing: &[OccupiedItem]) -> usize`

- [ ] **Step 1: Write failing unit tests in `src/grid.rs`**
  Tests covering:
  - `inventory_starts_at_slot_12_and_ignores_equipped_slots_0_to_11`
  - `vault_starts_at_slot_0_and_supports_extended_page_120_to_239`
  - `does_not_cross_inventory_page_boundary` (Review Focus #4: base 8×8 bag filled through row 6, row 7 empty; placing a `2×4` item with `extensions = 1` must skip row 7 and place at slot `76`, NOT slot `68`)
  - `does_not_cross_vault_page_boundary` (Review Focus #4: base 8×15 vault filled through row 13, row 14 empty; placing a `1×2` item with `extended = true` must place at slot `120`, NOT slot `112`)
  - `batch_allocation_packs_multiple_items_without_overlap_and_fails_atomically_when_full`

- [ ] **Step 2: Run test to verify failure**
  Run: `cargo test grid::tests`
  Expected: FAIL (`allocate_slots` not defined).

- [ ] **Step 3: Implement `src/grid.rs`**
  Represent storage as `Vec<GridPage { start_slot: u8, cols: u8, rows: u8 }>`:
  - `GridSpec::vault(false)` -> `[Page(0, 8, 15)]`; `vault(true)` -> `[Page(0, 8, 15), Page(120, 8, 15)]`
  - `GridSpec::inventory(ext)` -> `[Page(12, 8, 8)]` plus `0..ext.min(4)` pages `[Page(76 + k*32, 8, 4)]`
  Map each `existing` item into its page's `cols×rows` boolean occupancy matrix (ignoring slots `< 12` for inventory). For each `incoming` item (sorted largest area first for optimal packing while returning slots mapped back to original input order), scan pages sequentially row-major `(y in 0..=rows-h, x in 0..=cols-w)` for the first all-free rectangle, mark occupied, or return `GridAllocError::OutOfSpace`.

- [ ] **Step 4: Run tests and verify pass**
  Run: `cargo test grid::tests`
  Expected: PASS.

- [ ] **Step 5: Commit**
  `git add src/grid.rs src/main.rs && git commit -m "feat(grid): add OpenMU 2D inventory and vault collision allocator"`

---

### Task 4: Zero-Drift Conservation Stat Reset, Simulator Formulas & Gear Check

**Files:**
- Create: `src/stats.rs`
- Modify: `src/main.rs` (declare `mod stats;`)

**Interfaces:**
- Produces:
  - `pub struct ClassStatMeta { pub class_number: u8, pub class_name: String, pub is_master_class: bool, pub base_strength: i32, pub base_agility: i32, pub base_vitality: i32, pub base_energy: i32, pub base_leadership: i32, pub leadership_increasable: bool, pub max_stat_value: i32, pub points_per_level: i32, pub relationships: Vec<StatRelationship>, pub base_consts: Vec<StatConstValue> }`
  - `pub struct CurrentStats { pub level: i32, pub master_level: i32, pub resets: i32, pub level_up_points: i32, pub strength: i32, pub agility: i32, pub vitality: i32, pub energy: i32, pub leadership: i32, pub used_fruit_points: i32, pub used_neg_fruit_points: i32 }`
  - `pub struct ResetPlan { pub new_strength: i32, pub new_agility: i32, pub new_vitality: i32, pub new_energy: i32, pub new_leadership: i32, pub reclaimed_points: i32, pub new_level_up_points: i32, pub total_pool_before: i64, pub total_pool_after: i64 }`
  - `pub struct StatDelta { pub strength: i32, pub agility: i32, pub vitality: i32, pub energy: i32, pub leadership: i32 }`
  - `pub struct EquippedReqCheck { pub slot: i32, pub item_name_zh: String, pub unmet: Vec<String> }`
  - `pub fn compute_conservation_reset(meta: &ClassStatMeta, cur: &CurrentStats) -> ResetPlan`
  - `pub fn validate_batch_add(meta: &ClassStatMeta, cur: &CurrentStats, delta: &StatDelta) -> Result<CurrentStats, String>`
  - `pub fn compute_preset_apply(meta: &ClassStatMeta, cur: &CurrentStats, target: &StatDelta) -> Result<CurrentStats, String>`
  - `pub fn evaluate_equipped_requirements(equipped: &[EquippedItemReq], stats: &StatDelta, level: i32) -> Vec<EquippedReqCheck>`
  - `pub fn estimate_point_breakdown(meta: &ClassStatMeta, cur: &CurrentStats, quest_bonus_points: i32, reset_bonus_points: i32) -> PointBreakdown`

- [ ] **Step 1: Write failing unit tests in `src/stats.rs`**
  Tests covering (Review Focus #3):
  - `conservation_reset_preserves_exact_points_for_blade_master_with_quests_fruits_and_resets` (e.g., 3rd class Blade Master Lv.400 with 220 Marlon quest + 3rd quest + fruit + 5 resets -> `total_pool_before == total_pool_after`, `reclaimed_points` exact, `leadership` untouched)
  - `conservation_reset_reclaims_leadership_only_for_dark_lord_line` (Dark Lord/Lord Emperor `leadership_increasable == true` reclaims leadership back to `25`; Dark Knight `leadership_increasable == false` leaves leadership untouched)
  - `conservation_reset_never_subtracts_points_when_stat_below_base` (corrupted stat `< base` clamps delta to 0)
  - `batch_add_rejects_overflow_negative_or_non_dl_leadership`
  - `preset_apply_conserves_points_and_rejects_when_pool_insufficient`
  - `equipped_gear_requirement_check_flags_unmet_stats`

- [ ] **Step 2: Run test to verify failure**
  Run: `cargo test stats::tests`
  Expected: FAIL (`compute_conservation_reset` not defined).

- [ ] **Step 3: Implement `src/stats.rs`**
  Implement exact conservation math using `i64` intermediates, defensive non-negative clamping, leadership gating via `meta.leadership_increasable`, preset application via `compute_conservation_reset` followed by delta allocation, reference `PointBreakdown` (base level points, quest bonus, fruit net, reset bonus, remainder/other), and equipped gear requirement check.

- [ ] **Step 4: Run tests and verify pass**
  Run: `cargo test stats::tests`
  Expected: PASS.

- [ ] **Step 5: Commit**
  `git add src/stats.rs src/main.rs && git commit -m "feat(stats): add zero-drift stat reset, batch add, preset apply, and gear requirement checker"`

---

### Task 5: SQLite Lossless Schema Migration & New Portal Persistence

**Files:**
- Modify: `src/db.rs`

**Interfaces:**
- Consumes: `crate::i18n::beijing_offset`
- Produces:
  - Extended `EffectiveSettings` with B4 fields (`allow_stat_reset`, `daily_stat_reset_limit: i32`, `stat_reset_fee_type: String`, `stat_reset_fee_amount: i32`, `allow_batch_add_stats`, `allow_self_unstuck`, `allow_self_clear_pk`, `clear_pk_fee_type: String`, `clear_pk_fee_amount: i32`, `live_map_refresh_secs: i32`, `show_home_highlights: bool`)
  - Extended `RedeemCodeRow` (`reward_kind`, `reward_payload`, `template_id`) & `RedeemLogRow` (`reward_summary`, `reward_payload`, `delivery_target`, `items_delivered`, `coin_progress_json`)
  - New structs & CRUD: `RewardTemplateRow`, `I18nOverrideRow`, `StatPresetRow`, `CharacterSnapshotRow`, `BatchSummaryRow`
  - New methods on `Db`:
    - `create_bundle_codes_batch(...)`
    - `inspect_code_for_account(raw_code: &str, login_name: &str) -> Result<CodeInspectResult, String>` (read-only preview helper returning previous redemption timestamp if already used by account)
    - `reserve_redeem_v2(raw_code: &str, login_name: &str, delivery_target: &str, reward_summary: &str, reward_payload: &str) -> Result<RedeemReservationV2, RedeemReserveError>`
    - `mark_redeem_items_delivered(log_id: i64) -> Result<(), String>`
    - `update_redeem_coin_progress(log_id: i64, progress_json: &str) -> Result<(), String>`
    - `list_batch_summaries() -> Result<Vec<BatchSummaryRow>, String>`
    - `list_templates`, `create_template`, `update_template`, `delete_template`, `get_template`
    - `list_i18n_overrides`, `upsert_i18n_override`, `delete_i18n_override`, `load_i18n_override_map`
    - `list_stat_presets`, `save_stat_preset` (enforces max 10/char), `delete_stat_preset`, `get_stat_preset`
    - `count_today_player_actions(login_name: &str, character_id: &str, action_types: &[&str]) -> Result<i64, String>` (Beijing natural day)
    - `log_player_action(login_name: &str, character_id: &str, action_type: &str, detail: &str) -> Result<(), String>`
    - `insert_character_snapshots(rows: &[NewCharacterSnapshot]) -> Result<usize, String>`, `list_character_snapshots_since(...)`, `prune_old_snapshots(days: i64)`

- [ ] **Step 1: Write failing unit tests in `src/db.rs`**
  Tests covering (Review Focus #2):
  - `migrates_legacy_sqlite_schema_without_losing_rows_and_accepts_bundle_codes`: manually create legacy `redeem_codes` (with strict `CHECK (coin_type IN ('WCoinC','WCoinP','GoblinPoints'))`) + `redeem_logs`, insert legacy rows, run `Db::migrate()`, verify legacy rows & FKs intact AND inserting a `Bundle` code with `amount = 0` succeeds.
  - `inspect_code_reports_already_used_timestamp_without_consuming_stock`
  - `stat_presets_enforces_limit_of_10_per_character_and_crud`
  - `daily_player_action_quota_counts_beijing_day_and_templates_i18n_crud_work`

- [ ] **Step 2: Run test to verify failure**
  Run: `cargo test db::tests`
  Expected: FAIL (missing methods & fields).

- [ ] **Step 3: Implement lossless migration & new queries in `src/db.rs`**
  Use `PRAGMA foreign_keys = OFF` inside a single migration transaction when `redeem_codes` lacks `reward_kind` to recreate `redeem_codes` without the restrictive `coin_type CHECK`, copy all rows preserving `id`, rename, and re-enable `PRAGMA foreign_keys = ON`. Use `PRAGMA table_info(redeem_logs)` to add missing columns safely. Create all 5 new tables and indexes. Implement all CRUD and analytics methods.

- [ ] **Step 4: Run tests and verify pass**
  Run: `cargo test db::tests`
  Expected: PASS.

- [ ] **Step 5: Commit**
  `git add src/db.rs && git commit -m "feat(db): add lossless SQLite v2 migration for bundles, templates, presets, snapshots, and i18n overrides"`

---

### Task 6: Dynamic OpenMU Catalog Sync, PG Gameplay Operations & OpenMU HTTP/MCP Client

**Files:**
- Create: `src/catalog.rs`
- Modify: `src/pg.rs`
- Modify: `src/openmu.rs`
- Modify: `src/main.rs` (declare `mod catalog;`)

**Interfaces:**
- Consumes: `crate::i18n`, `crate::grid`, `crate::stats`, `crate::config::Config`
- Produces:
  - `catalog::OpenMuCatalog` + `catalog::CatalogCache` (`new()`, `refresh_from_pg(&OpenMuPg)`, `snapshot()`, `search_items(group, q, overrides, limit)`, `get_item_detail(id, overrides)`, `list_untranslated(overrides)`, `reset_config() -> Option<ParsedResetConfig>`)
  - `pg::OpenMuPg` new methods:
    - `load_catalog_raw() -> Result<OpenMuCatalog, String>`
    - `list_account_characters_for_player(login_name: &str) -> Result<Vec<PgPlayerCharSummary>, String>`
    - `get_player_character_detail(login_name: &str, char_name: &str) -> Result<Option<PgPlayerCharWorkbench>, String>`
    - `get_account_asset_overview(login_name: &str) -> Result<Option<PgAccountAssets>, String>` (A4 vault + all char bags Zen & jewel counts)
    - `deliver_bundle_pg(login_name: &str, target: &DeliveryTarget, zen: i32, items: &[PgNewItemSpec], catalog: &OpenMuCatalog) -> Result<PgDeliveryReceipt, String>` (atomic row-lock + 2D grid check + insert `data."Item"`, `ItemOptionLink`, `ItemItemOfItemSet` + update `Money`)
    - `precheck_delivery_pg(login_name: &str, target: &DeliveryTarget, zen: i32, items: &[PgNewItemSpec], catalog: &OpenMuCatalog) -> Result<(), String>` (read-only pre-check before touching SQLite stock)
    - `apply_character_stats_atomic(char_id: Uuid, new_stats: &CurrentStats, zen_fee: i32, vault_id: Option<Uuid>) -> Result<(), String>`
    - `player_clear_pk_atomic(char_id: Uuid, zen_fee: i32, vault_id: Option<Uuid>) -> Result<(), String>`
    - `query_minigame_period_stats(char_id: Uuid, since: DateTime<Utc>) -> Result<Vec<PgMiniGamePeriodRow>, String>`
    - `capture_recent_character_snapshots(limit: i64) -> Result<Vec<NewCharacterSnapshot>, String>` (single-SQL batch query including `Account.WCoinC/WCoinP/GoblinPoints`)
    - `capture_account_character_snapshots(login_name: &str) -> Result<Vec<NewCharacterSnapshot>, String>`
    - `list_online_characters_by_names(names: &[String]) -> Result<Vec<PgOnlineCharInfo>, String>`
    - `list_all_maps() -> Result<Vec<PgMapOption>, String>`
  - `openmu::OpenMuClient` new methods:
    - `operator_server_status() -> Result<OperatorServerStatus, String>` (`GET /api/status` returning `players` + `players_list`)
    - `mcp_list_live_players() -> Result<Vec<McpLivePlayer>, String>` (JSON-RPC call to `openmu_mcp_url` tool `players_list`)
    - `cash_shop_adjust_coins(login_name, coin_type, signed_amount, reason, reference) -> GrantOutcome` (via `OPENMU_CASHSHOP_KEY` `/api/accounts/{login}/cash-shop/grants`)

- [ ] **Step 1: Write failing unit tests in `src/catalog.rs` and `src/openmu.rs`**
  Tests covering:
  - `parses_openmu_reset_plugin_configuration_legacy_and_tiered` (matching `ResetProgressionCalculator.cs` rules: required level tiers, point tiers, legacy `PointsPerReset * nextReset`, Zen multiplier, required reset item)
  - `catalog_search_matches_both_chinese_and_english_and_lists_untranslated`
  - `parses_openmu_mcp_players_list_jsonrpc_response` and `parses_operator_status_players_list`

- [ ] **Step 2: Run tests to verify failure**
  Run: `cargo test catalog::tests`
  Expected: FAIL.

- [ ] **Step 3: Implement `src/catalog.rs`, `src/pg.rs` additions, and `src/openmu.rs` additions**
  Verify all SQL table/column identifiers against the OpenMU EF Core snapshot checked in recon (`config."ItemDefinition"`, `config."ItemOptionDefinition"`, `config."IncreasableItemOption"`, `config."ItemOptionType"`, `config."ItemDefinitionItemOptionDefinition"`, `config."ItemSetGroup"`, `config."ItemOfItemSet"`, `config."ItemDefinitionItemSetGroup"`, `config."AttributeRequirement"`, `config."CharacterClass"`, `config."StatAttributeDefinition"`, `config."AttributeRelationship"`, `config."ConstValueAttribute"`, `config."PlugInConfiguration"`, `data."Item"`, `data."ItemOptionLink"`, `data."ItemItemOfItemSet"`, `data."ItemStorage"`, `data."MiniGameRankingEntry"`). Ensure Zen fee deduction in `apply_character_stats_atomic` and `player_clear_pk_atomic` charges character inventory first and spills over into `Account.Vault` inside the same PG transaction.

- [ ] **Step 4: Run tests and verify pass**
  Run: `cargo test catalog::tests openmu::tests`
  Expected: PASS.

- [ ] **Step 5: Commit**
  `git add src/catalog.rs src/pg.rs src/openmu.rs src/main.rs && git commit -m "feat(catalog,pg,openmu): add dynamic OpenMU catalog sync, atomic PG item/stat ops, and operator/MCP live clients"`

---

### Task 7: Multi-Item & Batch Redemption Engine

**Files:**
- Create: `src/redeem.rs`
- Modify: `src/main.rs` (declare `mod redeem;`)

**Interfaces:**
- Consumes: `crate::db`, `crate::pg`, `crate::openmu`, `crate::catalog`, `crate::i18n`
- Produces:
  - `pub enum RewardEntry { Coin { ... }, Zen { ... }, Item { ... } }` (Serde tagged enum matching Spec §5.3.2)
  - `pub struct CoinGrantProgress { pub index: usize, pub coin_type: String, pub amount: i32, pub reference: String, pub status: String, pub grant_id: Option<String>, pub error: Option<String> }`
  - `pub enum DeliveryTarget { Vault, Character { id: Uuid, name: String } }`
  - `pub fn parse_batch_codes(raw: &str, max_count: usize) -> (Vec<String>, Vec<String>)` (unique normalized codes + duplicates removed)
  - `pub fn summarize_rewards_zh(entries: &[RewardEntry], catalog: &OpenMuCatalog, overrides: &HashMap<(String, String), String>) -> String`
  - `pub async fn preview_batch_codes(state: &AppState, login_name: &str, raw_input: &str) -> BatchPreviewResponse`
  - `pub async fn confirm_batch_codes(state: &AppState, login_name: &str, codes: &[String], target: Option<DeliveryTarget>) -> BatchConfirmResponse`
  - `pub async fn retry_redeem_log_idempotent(state: &AppState, log: &RedeemLogRow) -> Result<String, String>`

- [ ] **Step 1: Write failing unit tests in `src/redeem.rs`**
  Tests covering (Review Focus #1):
  - `parse_batch_codes_splits_dedups_uppercases_and_caps_at_20`
  - `preview_classifies_valid_already_used_with_timestamp_expired_disabled_not_found_and_duplicate`
  - `preview_forbids_vault_when_any_item_is_bound_or_non_storable`
  - `coin_progress_tracking_skips_already_succeeded_entries_on_retry_and_never_redelivers_items`
  - `summarize_rewards_zh_renders_chinese_bundle_description`

- [ ] **Step 2: Run test to verify failure**
  Run: `cargo test redeem::tests`
  Expected: FAIL.

- [ ] **Step 3: Implement `src/redeem.rs`**
  Implement batch parsing, read-only preview with full reward localization & vault eligibility flags, upfront combined PG precheck (`precheck_delivery_pg` across all valid codes before reserving ANY stock), per-code reservation & execution (PG items/Zen -> `mark_redeem_items_delivered` -> per-index CashShop grants updating `coin_progress_json`), and `retry_redeem_log_idempotent` which honors `items_delivered == 1` and only retries unconfirmed coin sub-grants.

- [ ] **Step 4: Run tests and verify pass**
  Run: `cargo test redeem::tests`
  Expected: PASS.

- [ ] **Step 5: Commit**
  `git add src/redeem.rs src/main.rs && git commit -m "feat(redeem): implement multi-item bundle and batch preview-confirm redemption engine"`

---

### Task 8: Character Period Earnings Snapshots & Live Map Monitor Service

**Files:**
- Create: `src/snapshots.rs`
- Create: `src/live_map.rs`
- Modify: `src/main.rs` (declare `mod snapshots; mod live_map;`)

**Interfaces:**
- Consumes: `crate::db`, `crate::pg`, `crate::openmu`, `crate::catalog`, `crate::i18n`
- Produces:
  - `snapshots::SnapshotCoordinator` (`new()`, `spawn_background_loop(state)`, `maybe_capture_for_account(&Db, &OpenMuPg, login_name)` with 10-min debounce, `compute_period_earnings(snapshots, minigames, redeem_logs, days: i64) -> PeriodEarnings`)
  - `live_map::LiveMapService` (`new()`, `get_snapshot(openmu, pg, catalog, overrides, force: bool) -> Result<LiveMapSnapshot, String>` with 5s TTL, singleflight `tokio::sync::Mutex`, 3s minimum manual-refresh cooldown, MCP-first + `/api/status`+PG fallback)

- [ ] **Step 1: Write failing unit tests in `src/snapshots.rs` and `src/live_map.rs`**
  Tests covering (Review Focus #5):
  - `period_earnings_computes_exp_level_reset_zen_deltas_and_daily_buckets`
  - `period_earnings_handles_single_initial_snapshot_gracefully`
  - `live_map_cache_respects_ttl_and_3s_force_refresh_cooldown` (confirming repeated `force=true` calls within 3s return cached snapshot with `throttled: true` and do not invoke fetcher twice)
  - `live_map_groups_players_by_map_sorted_by_population_desc`

- [ ] **Step 2: Run tests to verify failure**
  Run: `cargo test snapshots::tests live_map::tests`
  Expected: FAIL.

- [ ] **Step 3: Implement `src/snapshots.rs` and `src/live_map.rs`**
  Implement pure calculation functions + async wrappers cleanly so unit tests exercise caching, cooldown, grouping, and period aggregation directly without external network/PG dependencies.

- [ ] **Step 4: Run tests and verify pass**
  Run: `cargo test snapshots::tests live_map::tests`
  Expected: PASS.

- [ ] **Step 5: Commit**
  `git add src/snapshots.rs src/live_map.rs src/main.rs && git commit -m "feat(snapshots,live-map): add character period earnings snapshots and throttled live map monitor service"`

---

### Task 9: Player Portal UI & Routes (Hide Host/Port, Full Chinese Events/Armory, Batch Preview Redeem, Character Workbench & Simulator)

**Files:**
- Create: `src/handlers_player.rs`
- Create: `src/views_player.rs`
- Modify: `src/handlers.rs` (add `catalog`, `snapshots`, `live_map` to `AppState`; wire home Top-3 & PG overview)
- Modify: `src/views.rs` (remove `game_domain:game_port` from `layout` & `home_page`; add dynamic server pulse & highlights; full Chinese in `events_page` & `character_page`; upgrade `account_page` with character workbench links & A4 vault/bag overview)
- Modify: `src/icons.rs`, `src/main.rs`, `static/app.js`, `static/style.css`

**Interfaces:**
- Consumes: `crate::catalog`, `crate::redeem`, `crate::stats`, `crate::snapshots`, `crate::grid`, `crate::i18n`
- Produces:
  - Player JSON & POST endpoints:
    - `POST /api/redeem/preview`
    - `POST /api/redeem/confirm`
    - `GET /account/characters/{name}` (Character Workbench: period tabs `1d/7d/30d`, earnings KPIs & SVG chart, stat reset card with breakdown & daily quota, batch add-stats, stat simulator + A1 gear check, presets list, A2 unstuck, A3 clear-PK, A5 reset preview)
    - `POST /account/characters/{name}/reset-stats`
    - `POST /account/characters/{name}/add-stats`
    - `POST /account/characters/{name}/presets/save`
    - `POST /account/characters/{name}/presets/{id}/apply`
    - `POST /account/characters/{name}/presets/{id}/delete`
    - `POST /account/characters/{name}/unstuck`
    - `POST /account/characters/{name}/clear-pk`

- [ ] **Step 1: Write failing view/handler tests in `src/views.rs` (or `src/views_player.rs`)**
  Tests covering (Review Focus #5):
  - `player_pages_never_render_game_domain_or_port`: render `home_page`, `redeem_page`, `events_page`, `ranking_page`, `account_page` with `game_domain = "secret-mu-host.internal"` and `game_port = 55901`; assert NONE of the rendered HTML outputs contain `"secret-mu-host.internal"` or `"55901"`.
  - `events_page_renders_chinese_for_openmu_plugin_names`: assert `"BloodCastleStartPlugIn"` renders `"血色城堡"` and never leaks raw `"BloodCastleStartPlugIn"`.
  - `character_workbench_renders_earnings_svg_simulator_and_presets_safely`.

- [ ] **Step 2: Run test to verify failure**
  Run: `cargo test views::tests`
  Expected: FAIL (`home_page` & `layout` currently render `game_domain` and `game_port`).

- [ ] **Step 3: Implement `src/handlers_player.rs`, `src/views_player.rs`, and update `views.rs`, `handlers.rs`, `icons.rs`, `main.rs`, `static/app.js`, `static/style.css`**
  - Remove `game_domain` and `game_port` from `layout()` footer and `home_page()` hero; replace with live server pulse card (online count, healthy lines ratio, next event with client-side live countdown `data-start-utc`) + Top-3 leaders & server stats strip.
  - Upgrade `/redeem` & `/account` quick-redeem to support single/batch textarea, interactive preview panel (showing exact already-used timestamps, reward cards, vault vs character radio selector with bound-item lock, online status), confirmation dialog, and per-code results.
  - Build `/account` A4 asset overview (vault Zen + character Zen total + jewel counts + read-only Chinese item lists).
  - Build `/account/characters/{name}` workbench with:
    - Period selector (`今日` / `近 7 天` / `近 30 天`), classified earnings cards, pure SVG bar/line chart.
    - Conservation stat reset form showing point breakdown, remaining daily quota (`today / limit`), optional fee badge, and red A1 gear-conflict warning list in confirmation dialog.
    - Batch stat allocation form (+10/+50/+100/all quick buttons, leadership only for DL/LE).
    - Client-side JS Stat Simulator powered by embedded JSON (`ClassStatMeta` + `EquippedItemReq`) with live derived stats (HP/MP/SD/AG/ATK/MATK/DEF/ASPD/Rates), real-time A1 red gear conflict warnings, one-click "存为预设" and "按此方案应用".
    - Presets table (up to 10/char) with one-click switch & delete.
    - A2 unstuck, A3 clear-PK, and A5 OpenMU reset progression preview card.

- [ ] **Step 4: Run tests and verify pass**
  Run: `cargo test`
  Expected: All unit tests PASS, including player zero-leak test.

- [ ] **Step 5: Commit**
  `git add src/ static/ && git commit -m "feat(portal): hide host/port, localize events/armory, add batch preview redeem and character workbench"`

---

### Task 10: Admin Console Upgrade (Chinese Item Code Builder, Templates, GM Item Grant, Catalog/i18n Manager, Rules, Live Map Monitor) & Full Verification

**Files:**
- Create: `src/handlers_admin_ext.rs`
- Create: `src/views_admin_ext.rs`
- Modify: `src/views.rs` (admin sidebar links for Templates, Catalog, Live Map; B4 self-service settings form; B5 batch summary + Chinese bundle builder on `/admin/codes`; B2 GM item grant panel on `/admin/grants`)
- Modify: `src/handlers.rs` (wire B4 settings save, mixed-bundle retry, bundle CSV/TXT export)
- Modify: `src/main.rs` (mount all new `/admin/*` routes and spawn background snapshot task)
- Modify: `static/app.js`, `static/style.css`, `README.md`, `.env.example`

**Interfaces:**
- Consumes: `crate::catalog`, `crate::redeem`, `crate::live_map`, `crate::db`, `crate::pg`, `crate::openmu`
- Produces:
  - Admin routes:
    - `GET /admin/api/catalog/items` (group + keyword search returning Chinese & English labels)
    - `GET /admin/api/catalog/item/{id}` (allowed levels, skill, luck, options, excellent, ancient sets, max sockets)
    - `GET /admin/api/accounts/{login}/characters` (AJAX character list for GM direct grant)
    - `POST /admin/codes/generate-bundle` (multi-item/combo redeem code generation + optional save-as-template)
    - `GET /admin/templates`, `POST /admin/templates/save`, `POST /admin/templates/{id}/delete`
    - `POST /admin/grant-bundle` (B2 GM direct item/Zen grant to vault or character)
    - `GET /admin/catalog`, `POST /admin/catalog/refresh`, `POST /admin/catalog/override`, `POST /admin/catalog/override/{id}/delete`
    - `GET /admin/live-map`, `GET /admin/api/live-map` (with `?force=1` support + TTL/cooldown enforcement)

- [ ] **Step 1: Write failing admin view/renderer tests in `src/views_admin_ext.rs`**
  Tests covering:
  - `admin_live_map_renders_refresh_controls_radar_and_chinese_map_names`
  - `admin_bundle_builder_and_templates_render_with_csrf_and_chinese_groups`

- [ ] **Step 2: Run test to verify failure**
  Run: `cargo test views_admin_ext::tests`
  Expected: FAIL.

- [ ] **Step 3: Implement `src/handlers_admin_ext.rs`, `src/views_admin_ext.rs`, admin sidebar/forms in `src/views.rs`/`src/handlers.rs`, JS controllers in `static/app.js`, styles in `static/style.css`, and wire `src/main.rs`**
  - Chinese Item/Bundle Builder JS widget (shared by `/admin/codes`, `/admin/templates`, and `/admin/grants`): pick group (0..15) or search Chinese/English keyword -> fetch `/admin/api/catalog/item/{id}` -> dynamically render ONLY OpenMU-supported options in Simplified Chinese -> add multiple Currency/Zen/Item rows into a live bundle preview list.
  - B1 Templates library (`/admin/templates`), B2 GM Direct Item/Zen Grant (`/admin/grants`), B3 Catalog Sync & Untranslated Chinese Override Editor (`/admin/catalog`), B4 Self-Service Rules (`/admin/announcements`), B5 Batch Summary Dashboard & enhanced CSV/TXT export (`/admin/codes`).
  - Live Map Monitor (`/admin/live-map` + `/admin/api/live-map`): map distribution cards, interactive 256×256 SVG coordinate radar with color-coded dots & hover tooltips, searchable online player table with quick links/disconnect, refresh interval dropdown (Manual / 15s / 30s / 60s / 120s), `visibilitychange` auto-pause, manual refresh button, and data-source indicator (`内存实时坐标` / `实时在线名单 · 最近存档坐标`).
  - Update `README.md` and `.env.example` with the new features and optional `OPENMU_MCP_ENABLED` / `OPENMU_MCP_URL` settings.

- [ ] **Step 4: Run full verification suite**
  Run: `cargo test && cargo clippy --all-targets -- -D warnings && cargo build --release`
  Expected: Zero test failures, zero clippy warnings, release binary compiles cleanly.

- [ ] **Step 5: Commit**
  `git add . && git commit -m "feat(admin): add Chinese item code builder, templates, GM item grants, catalog sync, and live map monitor"`
