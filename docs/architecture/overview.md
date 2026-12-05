# 架构总览

> 状态：**权威文档**。本文件是 tokenswitch-client 架构叙述的唯一真值来源，Router 侧对应文档为 `tokenswitch-router/ARCHITECTURE.md`，系统文档站对应 `tokenswitch-docsify`。三者出现冲突时，涉及 Server 内部结构的以本文为准，涉及 Router 内部结构与协议线格式的以 Router 仓库 `PROTOCOL.md` 为准。
>
> 最后核对：2026-10-25（Server `312d127`，Router `3a489ab`）。

## 1. 系统角色

在线市场通过已运行的 Client 反向隧道探测可用性。Client 在本进程读取 cgroup 和数据目录所在磁盘的容量，经签名控制接口向 Router 返回。

待机时间以受信 Router UTC 和本次开机的单调时钟为基准；墙钟异常暂停发送，恢复所在小时计为已用。只有回显本次小时和本代身份的响应可校时或明确撤销。资源采集核对租户 cgroup 的可见祖先，CPU 用量优先取最深层边界；磁盘按实际租户数据路径（缺省为安装用户 `$HOME/.tokenswitch-client`）确认文件系统后采样。磁盘调用设 250 毫秒等待上限，最多保留一个后台采样，待机 runtime 退出也有时限，避免不可达挂载阻塞上报或停用。托管部署支持 systemd、活动 OpenRC、约定配置目录且作为容器 PID 1 运行的 SupervisorD，nohup 降级明确提示无开机自启。

Token 路由交易系统由**三个角色**构成，运行时只有**两个进程组件**：

| 角色 | 承载组件 | 仓库 | 职责 |
| --- | --- | --- | --- |
| Client | `tokenswitch-client` | 本仓库 | 持有 Provider 账号与凭据，执行反代转发，向 Router 注册并维护隧道，管理 Share 与用量 |
| Router | `tokenswitch-router` | `/data/projects/tokenswitch-router` | 公网入口、签名校验、IngressContext 注入、SSH 反向隧道终结、区域调度 |
| Client / Share Market | `tokenswitch-router`（内置） | 同上 | Share Market（拼车位挂牌、租用与授权下发）、Client Market（主机供给、开通与租约），以及两者共用的准入与资金 |

> Router 同时承担 Router 与 Client/Share Market 两个角色，二者在同一进程内实现，不是独立服务。

以下组件已下线，**不得**被描述为当前运行时组成：

- 旧 Token Market 集成。Router 上 `/v1/markets*`、`/v1/market/*`、`/_market/proxy/*` 一律返回 `410 Gone`。
- 任何 Tauri 桌面端或外部 Provider 仓库。Server 的 Provider 产品范围由本仓库 requirements/Registry 决定，证据边界见 [`PROTOCOL_EVIDENCE.md`](../../PROTOCOL_EVIDENCE.md)。

### 1.1 资金边界

Server 不参与资金计费：不保存余额、应付账单或结算。所有 Share 生成持久记录不含正文的用量事实，Token 模式缺价不阻断；Share v10 显式协商后可保存 Router 已确认的冻结价目，用于普通 Share 的纯 USD API 标价等值配额，不代表钱包消费或 Provider 成本，详见 [双口径额度](../share/value-quotas.md)。Share Market 与 Client Market 的付费发布、报价和购买均使用 Router 的平台余额；Router 的 `disabled` / `shadow` / `enabled` 财务模式只控制新的官方渠道充值，不切换到旧的 Provider 资金轨道。`shadow` 只允许 Owner 测试充值；开放或重新开放普通用户充值须通过当前渠道及账本验收门槛。关闭充值或退回影子测试不影响既有余额的消费、转账、已发起订单的核对或成熟收益的结算，也不会恢复旧资金写入口。

Provider 的净收益完成七天沉淀后由 Router 自动计入其平台余额，可用于消费或按 Router 的规则流转；外部提现、提现地址和手动「收益转入余额」均已退役。对 Server 而言，Share Market 的租用、恢复和欠费暂停体现为 Router 经 pending Share edit 下发的 `managedGrant` `upsert`（授予/恢复）与 `revoke`（回收/暂停）；Server 落库为 `manager=routerShareMarket` 的授权并据此执行访问与限额。Client Market 通过租约状态、租户路由与工作区授权控制访问，installation 反向隧道继续承载状态核对与清理。当前资金契约以 `tokenswitch-router/docs/market-platform-wallet-implementation.md` 开头的现行说明和 `tokenswitch-router/docs/market-earnings-automatic-credit.md` 为准，不能把前者保留的旧提现规划当作当前实现。

## 2. 两条链路

Server 对外暴露单端口 `:15721`，但链路语义完全不同的两条流量**不共用入口**。

### 2.1 管理面

```
浏览器 → tokenswitch-client:15721 → 内嵌 Web UI / /api /web-api 控制面 / /health /ready /metrics
```

- 由 `src/api/` 提供，鉴权走管理员会话、API Token、邮箱验证码或 Router SSO。
- 该端口**不提供推理 API 服务**给外部买家。

### 2.2 数据面

```
Code Agent CLI
  → Router Share URL（公网）
  → tokenswitch-router：验签 + 注入 IngressContext
  → SSH 反向隧道
  → tokenswitch-client：Share 绑定解析
  → Provider 账号凭据
  → 上游供应商
```

- 由 `src/proxy/` 提供，入口路由集中在 `src/api/mod.rs` 的 `inference_router()`。
- 请求身份来自 Router 注入的 IngressContext，Server 侧不接受未经 Router 签名的推理调用。

推理入口路径（以 `inference_router()` 定义为准）：`/v1/messages`、`/v1/messages/count_tokens`、`/v1/chat/completions`、`/v1/responses`、`/v1/responses/compact`、`/v1/responses/input_tokens`、`/v1/models`、`/v1/images/generations`、`/v1/images/edits`、`/v1/images/files/:token`、`/v1/videos/generations`、`/v1/videos/:request_id`、`/v1/alpha/search`、Gemini 的 `/v1beta/*`、`/gemini/v1beta/*`、`/gemini/v1/*`，以及 `/claude/*`、`/codex/*`、`/backend-api/codex/*`、无前缀与双 `/v1/v1` 等兼容别名。

## 3. 代码分层

Client 身份恢复与市场离线下架遵循 [专项契约](client-identity-recovery.md)。普通离线回收保留公钥对应的原 installationId 和域名预留；Server 不因注册返回不同 UUID 静默替换已知身份。控制隧道就绪后再恢复 Share 及其后台元数据同步。Owner 市场下架不依赖原机在线，租约、清理和本机解锁分别协调，供应商账号及加密根密钥不参与身份修复。

本地初始化使用持久 `initializedAtMs`，Router 域名冲突不重开 bootstrap、不撤销既有本地登录资格；在租 Owner 的管理限制继续优先。Router 注册、Client/Share transport 与描述 ACK 分别判定，模型健康刷新经待同步队列等待当前身份及完整 spec 的活跃 actor。`blockedReasonCode` 与 connectivity 分阶段诊断直接解释恢复原因，避免把身份修复问题显示为未初始化或持续普通重连。

`src/lib.rs` 声明的顶层模块：

| 模块 | `.rs` 数 | 职责 |
| --- | --- | --- |
| `api/` | 46 | HTTP 路由、控制面、Web UI 资产、终端会话、请求/响应类型 |
| `proxy/` | 111 | 推理转发热路径：协议适配、流式改写、重试与降级、用量计量 |
| `domain/` | 61 | 业务模型与不变量：providers / accounts / sharing / usage / router / settings |
| `clients/` | 38 | 出站客户端：OAuth 设备流与刷新、Router 客户端、隧道、DeepSeek PoW |
| `repository/` | 5 | providers / accounts / shares / usage 的 SQLite 事务型权威库与 JSON→SQLite 迁移边界 |
| `state/` | 2 | 从 `state.rs` 拆出的后台调度器与 in-flight 准入跟踪 |
| `infra/` | 8 | 基础设施：存储、凭据加解密、HTTP 客户端、备份、时间、公网 IP、网络身份 |
| `logging/` | 4 | 日志初始化、审计、捕获缓冲 |
| `self_update/` | 4 | 版本探测、升级、重启 |
| 顶层 `.rs` | 14 | `state.rs`、`admin.rs`、`setup.rs`、`cli.rs`、`metrics.rs`、`client_tunnel_provision.rs`、`provider_identity.rs` 等 |

顶层文件（共约 40.3k 行）中 `state.rs` 单文件约 33.8k 行，仍是全仓最大的单点；其余依次为 `client_tunnel_provision.rs`（约 1.4k）、`admin.rs`（约 1.3k）、`metrics.rs`（约 1.0k）、`setup.rs`（约 0.8k）。

### 3.1 api/

- 平铺模块：`accounts` `providers` `shares` `router` `usage` `settings` `events` `backup` `self_update` `session` `logs` `models` `debug` `error` `request_audit` `provider_health_scheduler` `subscription_quota`。
- 子目录：`control/`（Router 控制面与 `/_share-router/*` 探针）、`invoke/`（`/web-api/invoke/*` 兼容派发）、`web/`（内嵌资产、运行时上下文、覆盖率视图）、`terminal/`（运维终端会话）、`types/`（对外类型）。
- 路由定义集中在 `app_router()`，是接口的唯一权威来源。

### 3.2 proxy/

平铺文件按供应商与关注点划分，主要有 `forwarder.rs`（转发主循环）、`adapters.rs`/`transforms.rs`/`stream_transforms.rs`（协议改写）、`streaming.rs`、`retry_policy.rs`、`request_governance.rs`、`usage.rs`，以及供应商专属的 `claude_oauth.rs` `codex_models.rs` `codex_request_policy.rs` `copilot_model_map.rs` `copilot_optimizer.rs` `grok.rs` `kimi.rs`/`kimi_runtime.rs` `kiro.rs` `qoder.rs`/`qoder_runtime.rs` `deepseek.rs` 等；子目录 `cursor/`（Agent 协议桥接）、`kiro/`、`deepseek/`、`providers/`、`execution/`、`forwarder/`、`codex_instructions/`。

Cursor 的 live h2 session 与 completed Responses context 是两个独立状态域。`session.rs` 仅保存可续传的 h2 writer/tool-call 映射，并对相同 Running conversation 返回冲突；`response_state.rs` 仅保存有界、规范化、无凭据的 input/output items，用于 `previous_response_id` 新开 run。该短期 continuation context 也适用于 `store=false`，但只存在于进程内且不形成可查询的 Responses 资源。二者都按 Provider、rail、runtime、credential identity、Share/user 等维度 fencing，不能互相降级或跨 scope 查找。

`tool_schema.rs`/`tool_resolver.rs` 在客户端边界校验声明工具；required/named 请求由 `agent_driver.rs` 在业务输出提交前缓冲，最多三次同绑定 semantic attempt。它不执行工具，也不引入 Provider/账号选择或跨 rail fallback。

### 3.3 domain/

| 子域 | 关键文件 |
| --- | --- |
| `providers/` | `store.rs`/`store_v2.rs`（S1/S2 存储格式）、`credentials.rs`、`registry.rs`、`matrix.rs`、`model_routing.rs`、`storage_migration.rs` |
| `accounts/` | `store.rs`、`oauth.rs`、`login.rs`、`claude_subscription.rs`、`grok_subscription.rs`、`capability_evidence.rs`、`subscription_expiry.rs` |
| `sharing/` | `shares.rs`、`invariants.rs`、`retired_fields.rs`、`router_contract.rs`、`share_router_domain.rs`、`credential_source.rs`、`token_period.rs`、`legacy_token_market_migration.rs` |
| `usage/` | `store.rs`、`query.rs` |
| `router/` | `namespace.rs` |
| `settings/` | `config.rs`、`ui_settings.rs` |

Provider 展示身份由 Registry + 本地 presentation 契约派生，作为协商后的
`appProviders.*[].providerIdentity` 同步到 Router；与 App 协议、执行/健康指纹及租约
不可变快照隔离。两产品独立消费版本化的同源图标数据，不共享或复制 UI 组件。
详见 [供应商展示契约](../provider/presentation.md)。

### 3.4 clients/

- `oauth/`：Claude、Codex、Copilot、Grok、Kimi、Kiro、Amazon Q、Qoder、CodeBuddy 和 Trae 的设备流、JWKS、刷新、模型目录与配额查询。
- `router/`：`client.rs`、`tunnel.rs`、`ingress.rs`、`control_store.rs`、`email_auth.rs`。
- `deepseek/`：含 `pow.rs`。
- 顶层：`coding_plan_quota.rs`、`ollama_cloud.rs`。

## 4. 强约束

Server 启动以本地持久状态就绪为监听边界，Router 注册和隧道恢复随后在后台执行。SQLite 权威实例流式校验历史，运行时按需读取报表、额度和健康证据，近期详情缓存受条数、字节与进程保留预算约束。启动与升级恢复的顺序、兼容要求和观测字段见 [启动恢复与历史用量](startup-recovery.md)。

以下规则来自根目录 [`AGENTS.md`](../../AGENTS.md)，在此复述以便架构读者一次看全；两处冲突时以 `AGENTS.md` 为准。

### 4.1 依赖方向

- `domain` **不得**依赖 `api`、`clients`、`proxy`。
- `proxy` **不得**依赖 `api/http` 或 `clients`。
- 转发热路径需要触发出站 OAuth / Router 客户端时，必须经由 `state.rs` 或控制面编排方法封装状态读写、锁与持久化策略。

### 4.2 状态写入

- 新代码禁止在 `state.rs` 之外对 `ServerStateInner` 的存储字段 `.write().await` 后直接改数据；必须走 `ServerStateInner` 的域方法。
- 跨存储写操作按字段声明顺序取锁：
  `config → providers → accounts → usage → shares → ui_settings → sessions → oauth_logins`。
- shares 写路径已收敛到 `mutate_shares_immediate` / `try_mutate_shares_immediate` / `mutate_shares_debounced` / `mutate_share` / `replace_shares` / `validate_share_invocation`；调用方不得再感知立即保存或 debounce 落盘细节。
- Share 用户配置通过 `userGrantEdits` 增量提交，并与显式 `userUsageEdits` 在同一 quota mutation 中完整校验、原子提交；未修改用户不推进 revision。Router 同步 RPC 与异步队列共用 `editContext`，成功回执和 Share 一同持久化，重试不得重复执行用量校准。Provider Bundle 编辑器冻结 Share 基线版本，未编辑到期项时保留原始绝对到期时间。
- Custom Provider Bundle 的协议/认证绑定修改走 `POST /api/provider-bundles/:id/rebind-custom` 或同义 Web invoke 的 preview/apply；完整草稿、Provider 版本与关联 Share 配置版本绑定到预览令牌。普通保存与显式重绑定共用候选校验和 Provider 提交协调器，多 App 原子提交；单 Provider 重绑定不能绕过 Bundle 边界。停用 App 不要求凭据或运行时。Web 编辑器在供应商已保存、分享保存失败时保留两个阶段各自的基线；网络写入结果不确定时先只读回查，不自动重复写入。
- Custom 的 `credentialSourceScope=surface` 只决定凭据独立存储，不禁止验证同源分享。分享域按有效服务/租户地址、认证载体、唯一主凭据和具名附加认证头判断同源；与转发共用唯一凭据解析规则，不按 App、Bundle ID、裸域名或无标签密钥集合猜测。仅规范化当前协议的终端版本后缀与尾斜杠；含查询、fragment、userinfo 或编码路径的模糊地址不参与复用。只读 `GET /api/provider-bundles/:id/share-preflight` 和 `get_provider_bundle_share_preflight` 不返回密钥或容量指纹，写路径仍在引用锁下重新验证。凭据变更沿用提交协调器刷新 HMAC 容量池，保留用量和用户授权；旧单 App 隔离池在完整性修复时重派生。显式重绑定也不得悄悄更换已被 Share 引用的兼容 Provider 类型；只改协议而不改有效凭据来源时容量池保持稳定。无法复用的单 App 隔离回退使用实际启用绑定，不取任意首项。


Buddy 的固定模型表单通过受认证的 `fetch_buddy_account_models` Web invoke 获取当前所选账号目录，支持尚未保存的新增和编辑草稿。预览作用域与 Provider 运行时作用域隔离，复用有界目录缓存和受审解析器；它不创建 Provider，也不保存模型选择。

Buddy Driver revision 3 仅从精确账号、站点和受审 CLI 通道目录读取模型的 `supportsImages`。图片输入在 Claude / Chat / Responses / Gemini 转换前校验原生结构，在 canonical Chat 边界按实际模型授权并校验数量、base64、MIME 与内嵌大小；auto 同时匹配图片、工具和推理需求，固定模型不兼容时拒绝。图片和 HTTPS URL 原样转发，不增加 Server 图片下载或生成能力。公开和管理目录及模型选择器使用同一能力投影，原请求体、内存、绑定、恢复和严格流终态边界继续适用。

Buddy 生成线格式集中在 `proxy/buddy_wire.rs`，保留 CLI 2.142.0 的受审请求行为；目录和认证使用各自边界。runtime 只合并结果完整、ID 唯一的相邻纯工具声明；完整结果被指令隔开时拒绝，不重排指令或吞掉结果。实时目录内部保存有界排除 reason 并计入常驻内存，管理发现只附排除数量，生成拒绝带固定原因，不放宽模型准入。上游默认推理档位选择与字段编码独立，未证实的新身份、编码或模型不自动启用。

CodeBuddy / WorkBuddy Bundle 的可选 `buddyLoginSite` 是新登录／导入的管理偏好，只接受 `cn` / `intl`，随现有多 Surface 原子保存和 revision 校验落盘；旧请求省略时保留原值。反代仍使用绑定账号 profile 的实际站点，偏好不参与 runtime fingerprint 或账号身份。Web 依次使用保存偏好、精确匹配产品/账号/身份世代的 `ManagedAuthAccount.buddy.site`、国际站作为默认值，派生默认不写草稿；绑定账号实际站点单独只读显示，未知不猜测。登录与导入互斥，进行中的操作固定启动时站点。

AuthCenter 的入口元数据与组件统一在类型化注册表中维护，并按 `/api/accounts/capabilities` 过滤；UI 矩阵审计对照 Rust 的托管账号 ownership 检查遗漏，既有 `trae_solo` 缺口以 `known_gap` 在 Web runtime contract 中登记，不能伪称已支持。CodeBuddy / WorkBuddy 使用各自入口和同一套已有认证组件；此处的站点选择仅在当前页面按产品隔离保留，账号行读取实际 `buddy.site`，账号管理不直接改写 Provider 绑定。成功导入即刷新共享视图，表单异步结果仍受原操作 scope 约束。

认证的完整草稿预检为 `POST /api/provider-bundles/validate-draft` / `validate_provider_bundle_draft`，要求管理员会话和 Provider 契约，使用与保存相同的候选校验；`shareEnabled` 表示待开启分享的意图，不允许绕过已存在的 Share 引用。该操作没有持久化或上游调用，不验证真实上游接受性，也不代替 apply 的版本/引用锁校验。Provider 修改只重新检查受影响 Share 的 Custom 来源约束，无关历史异常不阻塞其他 Provider。冲突细节使用固定 reason 和 App/Share 标识及无密钥认证描述；前端仅对真正的 revision/preview conflict 提示刷新。

### 4.3 UI 独立性

Custom 认证推荐由 Registry 的 `defaultProtocol` / `defaultAuthSchemes` 权威声明，前端仅在新建或明确选择推荐时解析；保存的是具体 `customBinding`，编辑已保存记录时固定保留，不在运行时跟随新默认值切换。高级兼容设置默认折叠，普通密钥输入统一称为 API Key。纯 domain 的 `static_auth_carrier` 同时服务转发、分享同源校验及脱敏诊断，既有 v1 source digest 和容量池算法不变。

Custom 新建显示名默认 `Custom Provider`，使用中性的滑杆图标，新建和编辑页面均不提供“快捷预设”。启用 App 与协议/认证默认值仍以 Registry 为准，接口启用、上游协议、高级认证兼容设置和模型策略通过各自的表单明确配置，不通过连接模板批量覆盖。Registry 中的 Custom recipe 仅保留为兼容声明和覆盖证据，不作为 UI 操作入口；`claude_auth` 等协议能力不受影响。既有名称、图标、绑定、模型策略与凭据不做自动迁移，缺失 Custom 图标仅在展示层使用默认图标。

Web UI 只以本仓库产品需求、Server API 和 `assets/contract/web-runtime-contract.json` 为实现依据；禁止从 tokenswitch 或其他外部项目批量复制组件、样式、locale 与页面结构。

### 4.4 自动模型健康检查

Server 与 Router 的自动监测固定使用 **Codex → Claude → Gemini**，仅跳过未启用、无有效绑定或不支持可执行探针的 App；不按最近成功、失败、限流或额度切换接口。Share 按自己的启用范围选择一个代表 App。存在活跃 Share 的 Bundle 只检查这些 Share 的代表目标；没有活跃 Share 的 Bundle 则选一个 Bundle 代表 App，普通独立 Provider 仍按自身探测能力检查。

Router 主调度 UTC 半小时槽，Server 本地 scheduler 兜底：同一 App/Provider 最近 45 分钟已有相同 health fingerprint 的 Router cycle 结果时不主动探测。两者使用同一 Provider 执行锁；本地先检查时，Router 可复用同 UTC 半小时、同 health fingerprint 的原始 scheduled 结果，保留原测试时间、状态和重试次数，持久化后才通知 Router。手动测试和后续确认不替换已固定的周期结果；等待执行的本地目标和 Router batch 在持锁后重新核对当前选择。既有同接口重试和瞬态失败确认仍可能消耗额外请求，单代表接口不等于强制每槽一次网络调用。

旧 `testApp` 字段只保留 wire/storage 兼容，不再允许人工指定自动检查接口；Web UI 只读显示自动结果，无探针时显示不支持。旧接口的 Bundle 测试模型不自动迁到新的代表 App；模型优先级为本 App override → 属于本 App 的 Bundle override → 本 App Server 默认值。每 App 的 `modelProbe` 仍服务手动诊断，手动连接测试可逐接口执行，不改变自动调度策略。历史其他接口记录保持真实，不删除或重写为新策略的结果。代表性探测不证明其他未测接口可用；本策略减少重复探测，不消除上游免费模型的全局限流。

手动验证与周期统计分层：受认证的 `/_share-router/share-runtime` 根响应可额外返回 `manualModelHealth`（最新真实手动结果及有效期内最新非正常结果，最多两条）和 Server 当前 `modelHealthDegradedThresholdMs`。证据来自当前代表 App、Provider、测试模型及 health fingerprint 完全匹配的已接受 `tokenswitch-manual` 检查日志，有效期 65 分钟；保留原始检查状态和耗时，不用调度的容错可用状态替代，也不传出错误正文或账号。Router 用它更新独立 `liveModelHealthStatus` 卡片投影，不改写周期槽、热力图、信誉、service readiness、调度或结算。最新非正常结果随同交付，避免断线期间多次成功点击掩盖先前失败。该扩展仅在控制响应根对象，不改变 descriptor 签名或旧契约结构，支持新旧版本交错升级。

检查结果、调度资格和隧道连通性是独立信号。Share runtime 保留真实的 Healthy／Degraded／Unhealthy 观测；即使首个瞬态失败仍暂时允许调度，HTTP 429 也不能显示为成功。Router 以当前代表 App 和当前配置的固定周期证据统一卡片颜色：检查异常先黄，最近三次全失败红，证据缺失或过期灰，恢复需逐步排出最近失败；不据此改动 Server 的瞬态容错或市场资金结算。

### 4.5 Antigravity OAuth 退役决策

2026-12-05 退役个人 Antigravity 订阅的两个推理驱动，包括 IDE / Hub（`antigravity_oauth`）和 Agy（`agy_oauth`）。旧标识用于读取账号、配置、Share 引用和历史账本。运行时不再编译这两个供应商的执行计划。[推理与历史数据](../provider/antigravity-oauth.md#推理与历史数据)

Agy 官方网页可以让远程管理员把授权码粘回管理页。认证中心用编译时内置的 OAuth 注册完成 PKCE 换码，保存 Google 账号及其签发的 Client ID，并刷新与当前注册匹配的凭据。AntigravityManager 的账号授权使用本机回调。Server 的固定 HTTPS 流程由本地 TLS fixture 验证，真实 Google 首绑和刷新待验收。[协议证据](../../PROTOCOL_EVIDENCE.md#2026-12-05--agy-hosted-authorization-code) · [认证与发行](../provider/antigravity-oauth.md)

## 5. 相关文档

- 协议与 Router 契约：[`router-contract.md`](router-contract.md)
- 本地持久化与数据布局：[`storage.md`](storage.md)
- 用量计量：[`usage-accounting.md`](usage-accounting.md)
- Share 访问模型：[`../share/access-policy.md`](../share/access-policy.md)
- 文档索引：[`../README.md`](../README.md)


WorkBuddy 中国站个人账号可选每日签到由账号控制面持有，默认关闭。账号存储中的 `buddyCheckins` 随 JSON / SQLite 原子持久化；`state/account_checkin.rs` 封装身份/生命周期围栏、状态先查、持久化意图、单账号任务和重试调度，外部签到 HTTP 仅在 `clients/oauth/codebuddy/checkin.rs`。所有 App / Provider / Share 共用账号结果，推理路径和 Router 不执行签到。确认后仅更新实际资源包并复用现有账号 metadata / Router 同步，不更改官方用量、分享额度和推理冷却。具体合同见 [WorkBuddy OAuth](../provider/workbuddy-oauth.md#中国站个人账号每日签到)。


### R5 公共计时和驻留所有权

统一 `TimingSlot` 在 Registry 已解析的执行 driver 边界准入全部 28 个 ProviderType；两个隐藏网页 driver 分别使用固定 `grok_web_session` / `perplexity_web_session`，共 30 个有限标签。一次 request 的 Provider/surface 固定，既有恢复各自开始 attempt。首语义排除 role-only、空 delta、keepalive/usage；HTTP 只记 body handoff。DeepSeek completion 的 headers 等待不包含 session 创建与 PoW；网页完整缓冲后才观察语义，未改成 token 流式。没有单请求预算的 driver 只附生命周期 token，实际传输及响应 Bytes 的 clone/slice 延续最后 owner；既有预算回调保留。

DeepSeek session 与 Trae catalog 使用共享不可变 payload，索引、payload 和 64 个独立活动 single-flight 都接进程父账本。DeepSeek 保留 256条/30分钟；Trae 保留128条、32 MiB缓存、8分钟fresh/24小时stale，超本类缓存上限时可返回仍计费的当前结果而不发布。替换、淘汰、失效与缓存析构不提前释放仍被调用方持有的对象；容量错误为503，不能触发登录失效或跨scope恢复。

网页 runtime 在发网前为每个配置scope预留受限 session/auth 槽（最多1024 scope，session id≤512字节）；401/403失效标记不因TTL、容量或降低父限额而消失，仅凭据/配置scope代际变化或删除收回。无生产task写入。旧八类与Kimi/Copilot既有预算不重建；Gemini持久Account投影与Antigravity短期API复制不冒称独立长期缓存。上述为逻辑估算和所有权边界，不是RSS全覆盖或性能收益；合同见 `assets/contract/r5-shared-core.json`，真实operation仍live_pending。

## 在线 Client 租约的管理接口审计

`market_lease::Workspace` 在 installation 目录锁内恢复操作日志，以进程重启清空上一工作区的缓存、连接和后台任务。认证层先校验 Router ingress，再按 Axum 匹配的路由模板、命令名、租约域名和本地 grant 校验角色。以下分类覆盖已上架或租期内的 Web/API 入口；新增路由需要显式进入对应清单。

| 入口 | 租期内允许的身份及范围 |
|---|---|
| `/_ctl/market/{check,command,status}` | 仅带 installation 控制密钥 HMAC、有效时间和一次性 nonce 的 Router。命令必须满足持久化序号和租约状态。 |
| `/_ctl/market/{upgrade,upgrade-status}` | 带 installation HMAC。租期内按有效 grant、租约 ID 和买家身份授权，只能查询同一租约的任务。空闲时仍按 owner 委托校验。 |
| `/_ctl/` 中的 Share 管理回执 | 已签名控制通道，固定的 Share 设置、配额、核验与撤权处理程序；租期结束后可完成对账。 |
| `/web-api/market/{workspace,token,backups}`、备份恢复 | 当前租户可操作当前工作区。通过租户域名和 Router 买家账号验证身份。备份按文件白名单导出和校验恢复，排除 installation 身份和日志。 |
| 账号与 Provider、Share、用量、Web invoke | `api/market_workspace.rs` 的 `tenant_path` 与 `workspace_command` 列出允许的路由模板和命令。需要租户域名和与授权一致的已验证身份。 |
| 推理和 Share 内部观测 | 仅当前租约域名下已签名的 Share 路由。回环推理另外检查真实连接对端、租户 Bearer 令牌和 `X-Workspace-Share`。 |
| 安装身份、Router 绑定、Web Terminal | 租期内关闭物理控制台与本机管理。开租结束已有 PTY，租户也无法使用 Web Terminal。 |
| `/web-api/market/upgrade-policy` 与受控运维命令 | 租户在本租约目录保存自动升级策略，可重启、升级和回滚至支持独占管理的版本。操作回执按租约保存。 |
| 静态 Web、版本、健康与登录引导 | 可以启动页面和认证流程。其余管理请求按默认拒绝处理。 |

owner 的操作系统 root 权限仍能直接读盘。买家在结账时确认该边界。控制台密码只保存在 installation 中。Router 确认交还后 owner 使用原密码重新认证。控制消息、报价和退租线格式见 Router 的 PROTOCOL.md。
