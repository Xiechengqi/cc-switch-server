# 本地存储与数据目录

> 状态：**权威文档**。最后核对：2026-09-11。
>
> 本目录下的所有文件都可能含 token、密钥或用户数据，**任何情况下都不得提交到 git**。

## 1. 数据目录

- 默认位置：用户目录下 `.tokenswitch-client`
- 覆盖方式：环境变量 `TOKENSWITCH_CLIENT_CONFIG_DIR`
- 目录权限：`0700`；进程持有独占文件锁 `.tokenswitch-client.lock`（`0600`）

同一数据目录同时只能被一个进程使用。离线迁移命令在服务运行时会因拿不到锁而直接失败，错误信息提示先停止 `tokenswitch-client`。实现见 `src/infra/storage.rs`。

## 2. 文件清单

| 路径 | 内容 | 敏感 |
| --- | --- | --- |
| `server.json` | 管理员密码 hash、owner email、Router 配置与密钥、client tunnel 子域、`requestBodyLimits`（三档 ingress body 上限与单请求生命周期内存预算） | 是 |
| `providers.json` | 首次 SQLite 迁移前的 Provider 配置；提交后移入只读 migration backup | 是 |
| `accounts.json` | 首次 SQLite 迁移前的 Provider 账号与 OAuth 凭据；提交后移入只读 migration backup | 是 |
| `accounts.key` | 凭据根密钥 | 是 |
| `shares.json` | 首次 SQLite 迁移前的 Share 定义；提交后移入只读 migration backup | 是 |
| `tunnels.json` | 隧道状态 | 是 |
| `email-auth.json` | 邮箱验证码登录状态 | 是 |
| `provider-health.json` | Provider 健康采样 | 否 |
| `model-pricing.json` | 模型定价表 | 否 |
| `grok-media-tasks.json` | Grok 媒体任务队列 | 否 |
| `usage/` | 首次 SQLite 迁移前的用量账目；提交后移入只读 migration backup | 部分 |
| `server-store.sqlite3` | providers/accounts/shares/usage 的事务型权威库与加密回滚 blob | 是 |
| `server-store-migration.json` | SQLite schema、源摘要与 authority 状态 marker | 否 |
| `server-store-activation-request.json` | Web 管理端提交的一次性 authority 切换请求（`pending`／`failed`），下次启动消费 | 否 |
| `account-reset-restore-fence.json` | 恢复前独立持久化的quota stream/用券安全栅栏，不进入备份且禁止manifest覆盖 | 否 |
| `share-value-quota-restore-fence.json` | USD 等值恢复安全边界；独立于备份，旧窗口不按零放行 | 含额度身份 |
| `share-value-quota-degraded.json` | shadow 金额覆盖持久化故障标记，仅阻止 USD，不阻止 Token；禁止备份覆盖 | 否 |
| `migration-backups/server-store-*/` | 权威切换时生成的一次性只读 legacy 回滚集 | 是 |
| `image-capabilities/` | 图像能力探测结果 | 否 |
| `backups/` | 备份归档（见 §5） | 是 |
| `.tokenswitch-client.lock` | 数据目录独占锁 | 否 |

`store.json` 与 `.codex-workspace-rebind-transaction.json` 为迁移/事务过程文件，不是稳定契约。

启动构建并验证 `shadow_verified` 后，以下任一触发会经 `prepared` 原子推进到
`committed`（`ActivationTrigger`）：

- **Required**：marker 已是 `prepared`（roll-forward），或显式设置
  `TOKENSWITCH_CLIENT_SQLITE_AUTHORITY=committed`。失败即启动 fail closed。
- **Requested**：Web 管理端「设置 → 通用 → 数据存储 → 迁移并重启」写入
  `server-store-activation-request.json`（`pending`）后重启。成功后删除请求；若在 `prepared`
  之前失败（shadow 无效、备份失败等），请求改为 `failed` 并带错误，Server 继续以 legacy
  文件启动，管理端显示错误并可重试或取消。
- **FreshInstall**：发布二进制（`main` 调用 `enable_fresh_install_sqlite_authority`）启动时，
  providers／accounts／shares／usage 全空即直接提交，新装 Server 不再停在 shadow。以库方式
  嵌入（测试）不启用该触发。

后两者失败时只要 marker 仍是 `shadow_verified` 就不阻止启动；一旦进入 prepared/committed，
后续启动会强制 roll-forward。marker 为
`committed` 时 SQLite 是唯一权威；根目录下重新出现的旧 JSON/JSONL 不会被反向导入，
并会在验证数据库后清理。`accounts.key` 始终留在数据库外。

## 3. 凭据加密

实现见 `src/infra/credentials.rs` 与 `src/domain/providers/store_v2.rs`。

- 根密钥文件 `accounts.key`，也可由环境变量 `TOKENSWITCH_CLIENT_ACCOUNTS_ENCRYPTION_KEY` 提供（base64，标准与 URL-safe 两种编码都接受）。
- 根密钥按用途派生出两把子密钥，info 串固定：
  - Provider：`tokenswitch-client/provider-credentials/v1`
  - Account：`tokenswitch-client/account-credentials/v2`
- 密码学算法：**XChaCha20-Poly1305**（24 字节 nonce）。
- `provider_key_id()` 由 Provider 子密钥派生出稳定标识，用于判断密文是否与当前密钥匹配。

`tokenswitch-client config print` 输出的是脱敏摘要：**不得**打印密码 hash、API token hash、Router 私钥、`control_secret` 或任何 Provider / 账号 token。

## 4. 用量存储

迁移前的格式实现见 `src/domain/usage/store.rs`，目录 `usage/`：

| 文件 | 说明 |
| --- | --- |
| `manifest.json` | 元数据，`USAGE_SCHEMA_VERSION = 2`，兼容读取v1 |
| `requests.json` | 明细快照 |
| `events/YYYY-MM-DD.jsonl` | 事件日志，`USAGE_JOURNAL_VERSION = 1` |
| `rollups.json` | 聚合桶 |

这些文件在 migration backup 中用于离线降级。committed 运行态改为
`usage_records` 单记录 UPSERT，以 `request_id` 为 CAS/幂等键，不再在请求热路径同步
重写快照或 JSONL。关键 legacy 常量：

- 明细保留 `USAGE_DETAIL_RETENTION_DAYS = 32` 天
- 聚合桶粒度 `USAGE_ROLLUP_BUCKET_MS = 60_000`（1 分钟）
- 每 `USAGE_COMPACT_EVERY_EVENTS = 500` 个事件触发一次压实

计量口径与字段语义见 [`usage-accounting.md`](usage-accounting.md)；Share 维度的用量重基线见 [`../share/user-usage-rebase.md`](../share/user-usage-rebase.md)。

账号周期另在UsageStore中保留精简毫秒ledger/revisions，不受32天详情裁剪；与详情同次journal/SQL提交。v1精简账策略为retainAllExactRevisions，25万告警/100万限制新有限账号配额准入，不自动删账。ShareStore保存周期事件、公共游标、兑换回执与人工基线。详见[账号周期恢复与回退](../share/account-reset.md)。

SQLite schema v3 另增 USD 等值 snapshots／coverage／attempts／revisions／adjustments／daily checkpoints，与 usage revision 同事务更新；不对金额 TEXT 做浮点聚合，不随详情清理归零。终态有界压缩保留最高修订及去重身份，未知用量不压缩；百万 attempt／4 GiB 仅告警而非删账限额。托管恢复覆盖前写独立 fence，Router 水位领先则冻结，不能删标记消除真实使用量。具体限制见 [value-quotas.md](../share/value-quotas.md)。

## 5. 备份

实现见 `src/infra/backup.rs`：

- 目录 `backups/`，每个备份带 `manifest.json`
- 自动备份策略来自 `ui-settings.json`：默认每 12 小时执行一次并保留 3 份；`backupIntervalHours = 0`
  表示停用自动创建，但仍执行保留数清理。设置保存后运行时立即重新计算，无需重启
- 手动与自动备份都按当前 `backupRetainCount` 裁剪；服务启动时会立即清理超额备份，以及历史版本
  遗留的、符合 Server 生成 ID 格式但缺少 `manifest.json` 的不完整目录
- 新备份先写入同文件系统的私有 staging 目录，文件与 manifest 落盘后再原子 rename；创建失败不会
  暴露新的 `backup-*` 目录。SQLite 权威模式同时包含 `server-store.sqlite3` 与 migration marker
- 创建、列出、裁剪、删除、重命名与恢复由 `ServerState` 的备份协调器串行化，避免保留清理与
  pre-restore 安全备份并发修改同一目录
- 恢复为两阶段：先 stage 再 validate，校验不过不落地
- quota恢复在覆盖前独立写restore fence，恢复后换同步stream、提高coverage并暂停新用券；缺失历史不计零。当前没有用券reconcile解锁接口，不能删fence绕过。backup/reload已统一reference/provider/workspace/quota→各persistence gate顺序，见账号周期文档。
- 目录 `0700`、文件 `0600`

对应 API：`GET/POST /api/backup`（别名 `/api/backups`）、`POST /api/backup/:id/restore`。

## 6. 写入规则

跨存储写操作必须按字段声明顺序取锁：

```
config → providers → accounts → usage → shares → ui_settings → sessions → oauth_logins
```

新代码禁止在 `state.rs` 之外对 `ServerStateInner` 的存储字段 `.write().await` 后直接改数据。shares 写路径只允许经由 `mutate_shares_immediate` / `try_mutate_shares_immediate` / `mutate_shares_debounced` / `mutate_share` / `replace_shares` / `validate_share_invocation`。完整规则见 [`../../AGENTS.md`](../../AGENTS.md)。

## 7. 迁移

跨版本数据迁移步骤见 [`../guide/data-migration.md`](../guide/data-migration.md)。Provider 存储格式迁移实现在 `src/domain/providers/storage_migration.rs`；历史 Token Market 数据的一次性清理在 `src/domain/sharing/legacy_token_market_migration.rs`（仅历史清理，不是可用能力）。

### 7.1 SQLite schema 与不变量

实现见 `src/repository/server_sqlite.rs`，当前 schema version 为 10。历史迁移保留各自 checksum，并通过独立迁移追加。启动恢复、有界缓存及按需读取见 [启动恢复与历史用量](startup-recovery.md)。

- `providers` 主键为 `(app, provider_id)`，保留 revision、credential generation 和原始 S2 密文 record；
- `accounts` 主键为 `(provider_type, account_id)`，保留 auth identity/token refresh generation 和原始字段级密文；
- `provider_accounts`、`shares`、`share_bindings` 使用 foreign key 校验 Provider/Account/Share 图；
- `usage_records` 以 request id 为主键，按创建时间和 Share 建索引，payload 保留未知扩展字段；可兼容的 `usage_query_schema_v1` 扩展增加派生查询列及 Provider/探测身份/导出序列索引，独立 checksum 与索引在同一事务安装，基础 schema 仍为 v10，旧 v10 writer 可继续维护这些派生索引；
- `quota_usage_entries` 按request/revision保存精简账项、唯一watermark、来源/用户/开始毫秒索引与payload SHA256；metadata digest及完整水位连续性另校验，详情replace不删除精简账；
- v3 `value_quota_*` 保存 USD 等值额度的执行价目快照、请求预占及尝试结算；这是使用限额账本，不是平台资金；
- v4 `market_settlement_requests/market_settlement_receipts` 保存原市场 entitlement 的完整 admission／最终消费证据和不可变撤权回执，独立于展示日志保留；`market_settlement_ack_outbox` 在网络确认与 Share 标记持久化之间提供崩溃重试。真实归档起点及升级／ACK 规则见 [Share 市场退租](../share/market-termination.md)；
- `legacy_blobs` 保存原始加密 JSON/JSONL 字节，供一个发布窗口内精确 DB→legacy 回滚；`accounts.key` **不进入 SQLite**，回滚仍必须同时持有数据目录根密钥。

所有时间写入 SQLite 时使用 Unix 毫秒并限制在 signed 64-bit 范围。所有 generation
必须非负且不会在导入时重编号。数据库开启 `foreign_keys=ON`、`trusted_schema=OFF`、
WAL、`synchronous=FULL`、5 秒 busy timeout 和 1000 page auto-checkpoint；这些参数是
schema v1 的明确崩溃合同，后续只能凭故障/性能数据修改。每个连接的页缓存设置为 4 MiB，临时排序使用磁盘，以控制历史查询工作集。

各版本迁移事务提交后原子补 marker；数据库已升级而 marker 仍是旧版本时按 authority 幂等恢复，不重新导入旧 JSON。未知更高 schema 拒绝。写入新 schema 后不可直接换旧 binary；回退必须保留新 reader／账本，旧 schema 迁回须另设计离线迁移。

### 7.2 Shadow import、切换与验证

Server 已持有数据目录独占锁后，启动会执行以下过程：

1. 读取 providers/accounts/shares/usage 源文件，按相对路径、长度和 SHA-256 生成总摘要；
2. 在随机临时路径创建 SQLite，单事务写入全部表；
3. 校验逐表计数、Provider/Account 关键 generation 哈希、foreign-key graph 与 `integrity_check`；
4. Account/Provider payload 只能取自磁盘密文，禁止序列化内存明文；非空 Provider S1 会拒绝导入，须先迁到 S2；
5. checkpoint、fsync 后原子替换影子数据库，原子写 `shadow_verified` marker；
6. 管理员在 Web 管理端请求「迁移并重启」、停服后运行
   `tokenswitch-client config migrate-server-store --apply`，或显式设置
   `TOKENSWITCH_CLIENT_SQLITE_AUTHORITY=committed` 再启动（空数据目录的首次启动自动进行），
   生成确定路径的只读 migration backup，依次持久化 DB/marker 的 `prepared` 与 `committed`；
7. 验证 committed DB 后移除根目录 legacy 源，后续启动从 SQLite 加载必要运行状态，历史详情与精确额度按需读取。

在临时库创建、事务提交或替换前失败不会改变上一个已验证数据库。Required 触发的切换
失败会使启动 fail closed，Requested／FreshInstall 在 `prepared` 前失败则保留 legacy 权威并
记录原因；已有 `committed` marker 时禁止从旧文件反向覆盖数据库。

### 7.3 权威切换与崩溃状态机

冻结的状态机为：

```text
legacy_authoritative + shadow_verified
  → prepared (DB、源摘要、回滚集全部验证)
  → committed (SQLite reader/writer 成为唯一权威)
```

- `prepared` 前的进程退出：删除临时文件或继续使用上一份 shadow；
- `prepared` 后的进程退出：必须按 marker/source digest 确定性 roll forward，不能双写猜测；
- `committed` 后：禁止重新从 legacy 导入，legacy 只存在于带时间戳的只读 migration backup；
- 降级/回滚：停服、取得数据目录锁、使用 `legacy_blobs` 加现有 `accounts.key` 导出到新目录，验证后再替换；
- SQLite 备份在既定锁序下冻结 writer、执行 WAL checkpoint，再纳入 manifest；仓储层同时
  提供 online backup API 给离线/故障验证，不复制未 checkpoint 的 WAL 主文件。
- Provider/Account/Share 写入分别使用短事务；跨三域的 Codex workspace rebind 使用单一
  `persist_reference_graph` 事务；Usage 热路径只 UPSERT 一条记录。

离线操作先停服，所有命令都会取得数据目录独占锁：

```bash
# 只读预检；不创建 DB 或 marker
tokenswitch-client --config-dir "$CONFIG_DIR" config migrate-server-store

# 显式切换 SQLite 权威；重复执行可安全恢复或确认 committed
tokenswitch-client --config-dir "$CONFIG_DIR" config migrate-server-store --apply

# 从当前 committed 权威导出到一个尚不存在的新目录
tokenswitch-client --config-dir "$CONFIG_DIR" config migrate-server-store \
  --rollback-export /secure/new-legacy-directory
```

回滚导出会重新生成当前 Usage，而不是回放迁移时的旧 Usage blob，并复制物理
`accounts.key`。如果根密钥只由 `TOKENSWITCH_CLIENT_ACCOUNTS_ENCRYPTION_KEY` 提供，离线旧版
进程也必须获得完全相同的环境密钥。导出不会替换当前数据目录；管理员应先在隔离目录
验证旧版读取，再停服执行受控目录切换。

### 7.4 故障注入门禁

迁移测试覆盖：临时库失败、事务失败、replace 前进程退出、旧 shadow/marker 保持、
密文无明文泄漏、online backup `integrity_check`、legacy export、重复迁移、source digest
漂移、foreign-key 破坏，以及 backup、DB prepared、marker prepared、DB committed、marker
committed、legacy retire 的每个崩溃点 roll-forward。staged restore 还会在系统临时目录中从
密文 rollback payload 只读重建 Provider/Account/Share，并核对逐表数量、generation hash 与
subscription reference graph；不会修改 stage。损坏 DB/WAL 必须 fail closed；committed 后
重新出现或损坏的 legacy 文件不得成为读取来源。

Share 单位转换使用 SQLite schema 6：单位无关 facts、历史准备游标、永久转换 / settings 回执、调整映射和 Token shadow 区间不依赖报表 retention。异步 ownership 可引用未定价事实。策略、调整、回执在同一 IMMEDIATE 事务提交，详情见 [额度单位转换](../share/quota-unit-conversions.md)。schema 7 为 `value_quota_attempts` 增加可空 `unpriced_reason`（普通授权缺价的显式 $0 原因）及部分索引，见 [双口径额度 §3.1](../share/value-quotas.md#31-未定价用量普通授权-0)。

## OpenCode Zen 可丢弃目录缓存

`opencode-zen-catalog.json` 是固定公开免费车道的最后成功模型目录和受限容量声明缓存，不是凭据、Provider 配置或协议证据输入。原子落盘，读取上限 1 MiB；8 分钟 fresh、最多 24 小时 stale，过期/未来时间/非法快照不恢复。删除后重新在线拉取；不改变 SQLite 权威边界。见 [OpenCode Zen](../provider/opencode-zen.md)。
