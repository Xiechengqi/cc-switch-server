# Share Token／USD 等值双口径额度

> 状态：权威实现文档；本地／夹具验证，不是生产验收证明。真实 Provider/App 转发面保持 `live_pending`。最后核对：2026-11-18。当前全供应商与资源扩展见 [统一计量规范](universal-value-metering.md)，单位即时切换以 [转换规范](quota-unit-conversions.md) 为准。当前账本与同步加固见 [实施与 review](quota-hardening.md)，该文单独列出实际本地验证结果。

## 1. 含义与启用条件

普通授权用户可选择 Token 数量或 USD API 标价等值额度。后者是使用资格，**不扣平台钱包，不代表 Provider 真实成本或应付账单**。Share 总 Token、用户到期、App 权限、并发与上游额度照常生效。Router Share Market 托管席位也可以按 USD 等值额度出售，规则见 §12。

必须同时满足：

1. Router reader ≥10 且 heartbeat 显式声明 `usdEquivalentQuotaV1`，能力与 Router URL、installation 绑定，缓存有效期 300 秒。
2. 本地 SQLite authority 已经 `committed`；shadow 安装只能沿用 Token。
3. Router 从模型价格（LiteLLM 派生价 + 模型价格表中的管理员定价）自动派生并发布执行价目；Server 通过签名请求取得、校验、持久化，并收到匹配 ACK 后激活。
4. Share 已启用绑定须是 Registry 支持转发且具有统一计量生命周期策略的 Profile/Driver；凭据类别和 Coding Plan 不构成美元额度白名单。当前 Registry 为 40 families、93 Profiles、29 Drivers，Custom HTTP 展开 101 对。文本使用 v10/v1；已有媒体、音频内容及内置付费工具使用显式选择的 v11/v2 资源策略，按具体操作检查价格。重试的每次新生成独立准入，未知执行不能视为免费。
5. 已启用且通过上述能力检查的 Single 绑定，其实际 upstream model 应在当前 active 快照中具备 standard tier 价格。预览输出 `model_price_coverage`（模型／App／修订／排期时间）。普通授权缺价不阻断：该检查为 `ready:true, state:"unpriced"` 并保留 `reasonCode`，用量按 §3.1 记 $0；Share Market 席位仍为 `ready:false`，保存时再次检查；只在排期快照有价时提示等待生效（`tariff_not_effective`）。没有已确认价目仍阻断。Passthrough 输出 `scope=request_time`，不承诺所有调用方模型均有价，每次准入仍核实实际模型和 tier。后台保存已有授权不因该覆盖检查中断，也不清空历史。

灰度部署还必须独立核对每个启用转发面 7 个自然日、至少 100 条真实完成文本请求。缺样本的面维持 Token；本地单测通过不等于 `live_verified`。

## 2. 策略、窗口和生效

wire：`policy.valueQuota={limitUsdMicros:"10000000",tariffPolicyId:"api-equivalent-v1"}` 表示 $10，和 `tokenLimit` 互斥，周期与 anchor 沿用 `tokenPeriod`。额度为正整数 micro-USD 字符串，最高 $1,000,000,000；不是 JS 浮点金额。

Server-owned `valueMetering` 保存 `quotaPolicyEpoch/valueMeteredFromMs/effectiveFromMs/pricingRevision`。生效 / 排期 USD 和已完成 v12 单位转换的 Token 授权保留 binding。所有生成保存独立于单位的事实；普通授权缺价按带原因的显式 $0 记账（§3.1），缺证据的历史仍不当零。

普通授权单位或 USD 周期 / anchor 改动，经 v12 签名预览后保存立即生效，并承接目标当前窗口真实消费。只改 USD 额度沿用原计量起点。历史不完整、来源无法证明或在途无上界时拒绝保存，保留原策略。人工调整通过目标已用与原因建立跨单位审计映射，往返不重获额度；详细例子及协议见 [转换规范](quota-unit-conversions.md)。

已有 `pendingValueQuota` 继续按原时刻后台激活，不因升级提前生效；主动修改该排期须重新预览并即时承接。新建 Share 的兼容初始策略仍可沿用旧初始化规则，后续普通授权编辑均走 v12。市场托管合同不使用单位转换协议。

自然日／周／月为 UTC；sevenDays/thirtyDays 是既有锚定固定窗口。accountReset 需有效 source/epoch/bucket/cycle。自然窗口按准入时选择的窗口归属；请求开始早于该窗口的计量起点时，账本时间夹到计量起点，防止跨 UTC 边界产生冲突。账号来源窗口保留原始请求时间与来源归属，不做此调整。自然周期授权同时具有账号来源时，证据仍保存原始来源时间，schema9 的虚拟列和账号索引使后续账号周期转换、在途预占、并发、校准与补价按原始来源周期过滤；自然周期的金额时间不变。窗口 ID 由显式映射生成，与历史 `{:?}` 输出逐字节相同（如 `Day:<start>:<end>`、`Lifetime:0:0`）。

## 3. 准入、并发与结算

这是**请求级软上限**：宁可小幅、有界超额，也绝不误锁用户。

`state/share_value_quota.rs` 统一编排；generic forwarder 在真实模型／tier 和最终 payload 确定后、发网前调用准入。准入在 usage 读锁及 shares 提交 gate 内重新验证最新权限与策略，完成 SQLite 事实 / 风险提交后释放，再发网上游；SQLite 工作在 blocking 线程池执行；解析并校验过的价目快照按 (router, installation, revision) 进程级缓存（revision 即内容哈希，内容不可变），准入和结算共用。

`repository/server_sqlite/value_quota.rs` 在 IMMEDIATE 事务内：

1. 读取当前窗口跨 epoch 的已结算 `spent` 与在途 `pending`。`spent >= limit` → `VALUE_QUOTA_EXHAUSTED`；`spent < limit` 但 `spent + pending >= limit`（仅在途预占占满）→ `VALUE_QUOTA_BUSY`（可重试，避免把暂时状态当成到期锁死）。
2. 并发上限 = min(授权 `parallelLimit`，4)，按本 scope 窗口内 `pending` attempt 计数；超过返回 `VALUE_QUOTA_BUSY`，不是 EXHAUSTED。两端用户编辑器显示并约束新输入为 1–4（留空实效为 4）；只修改其他字段时保留历史高值，实际仍按 4。Token 并发配置不受这个 UI 上限影响。
3. 有界预占 `risk = min(available, price(inputEstimate 新输入 + outputCeiling 输出))`，按估算输入选择适用的上下文档位和请求 tier。`inputEstimate` 以请求体字节／3 为基础，识别出的内嵌 base64 图片移除载荷字节、每张按 6,000 Token 估算；其他文件按解码体积估算，schema／metadata／工具参数等不作媒体解释。6,000 是预占启发式，不是所有模型图片输入的硬上界；最终按真实用量结算。`outputCeiling` 取 Anthropic `max_tokens`、OpenAI `max_tokens/max_completion_tokens/max_output_tokens`、Gemini `generationConfig.maxOutputTokens`，夹到 [1,128000]，缺省 32000。估算与预占写入 `meta` 的 `value_attempt:*`；每条仅保存当前模型需要的精确别名族，schema9 增加维护索引。
4. attempt 身份为 (requestId, attemptId=attempt 序号)；冲突检查不含 policy epoch，策略编辑后的重试不冲突。

文本计量允许图片／文档理解输入和客户端工具；schema、工具参数与签名等调用方数据不解释为资源。声明的供应商工具、音频等资源另经 `resource_request_plan` 生成计划与价格校验；v13 操作权限始终独立执行，不能因文本分类而绕过禁用的生成能力。具体能力与计量覆盖见 [独立扩展能力](extended-capabilities.md)。

服务 tier 准入与结算共用 `canonical_service_tier`：缺省／`auto`／`default`／`standard` → standard，`priority`、`flex` 原样，其他（如 `scale`）无价。请求 tier 的原始事实保持不变；转换前捕获的上游实际 tier 单独保存在可选本地字段 `reportedServiceTier/reportedServiceTierConflict`。上下游 tier 不同按较高价格保守结算；未知／冲突不视为精确用量。已入账尝试继续使用准入时绑定的规则。

### 结果分类结算

SQLite v11 为新准入尝试写入 `settlement_version=2`。表中的完整回执规则仍适用。中断、未取得用量的 5xx、缺少模型证据、推测的 Token 与媒体数量统一进入回执等待期。可核实的维度进入额度，费率按冻结价目计算，缺失的输入不会触发长上下文加价。剩余预占和并发名额最多保留 60 秒后到期。下一次同用户准入会先处理过期行，后台每 15 秒处理到期批次。仍在运行的异步媒体任务沿用任务本身的有效期。到期后保留未核实标记，按原尝试收到完整回执时可以向上或向下修订，并记录金额变化。旧版尝试默认保留当时的账目。

下表列出 v1 的历史结算规则。

| 结果 | 金额 | 状态 |
| --- | --- | --- |
| 未发网（连接／DNS／TLS 失败、发网前的提前错误、客户端发网前离开） | $0 | observed |
| 上游认证拒绝 401 且无用量 | $0；已观测用量优先 | observed |
| 完整第一方 HTTPS 错误响应：匹配实际 vendor 域名、标准错误体、没有 usage／输出，状态为 400/403/404/413/422/429/529 | $0，持久化 `upstream_declared_rejection` | observed |
| 同样证据条件的其他 5xx | 仅估算输入价格，不加输出上限和资源；不低于已有观测金额 | conservative |
| 中转／自定义域名、网页专用运行时、非标准／不完整错误体 | 按原未知／中断规则；HTTP 状态本身不能证明免费 | conservative |
| 完整、单 attempt、模型与 tier 证据一致 | 精确价 | observed（缓存 TTL 合并量为 conservative） |
| 多 attempt 但有最终用量；观测 tier 与准入不同 | 精确价（tier 取较高价） | conservative |
| 流中断（客户端取消、上游断开、停机）或截断 | 已观测部分用量，输出 = max(上报输出, ceil(已流出文本 UTF-8 字节/3))，以 outputCeiling 封顶；未观测输入用 inputEstimate | conservative |
| 结果未知（非流式发网后客户端断开、首字节超时、读体错误、模型／tier 证据不符；Market 席位结算时缺价） | max(已观测用量的价格, 该 attempt 预占) | conservative |
| 普通授权显式 zero 且部分缺价 | 仅缺价维度 $0，已知文本和资源继续计价；`unpricedReason` 记原因 | 完整精确证据 observed，其余 conservative |
| 结果未知且无任何用量证据与预估（本地 429/400 拒绝、无用量取消） | $0，`unpricedReason=usage_unobserved` | conservative |

已流出文本字节由流用量累加器统计（Anthropic text/thinking/partial_json、OpenAI content/reasoning/tool 参数、Responses `*.delta`、Gemini parts text），作为可选日志字段 `valueStreamedTextBytes` 保存（旧日志兼容，不导出给 Router）。

每个准入成功的 attempt 都会结算：forwarder 在准入后持有终结守卫，未被用量日志结算前若 `forward()` 提前返回或 future 被丢弃，就按阶段（未发网／上游错误／未知）异步调用 `settle_value_attempt_outcome`。守卫结算以 `synthetic:` 摘要写当前修订，任何真实用量日志（同修订或更高修订）都会取代它；同一 attempt 的第二次结果结算是 no-op，不会双计。窗口状态只有 observed／conservative／pending（以及 blocked）；`unavailable` 不再是终态，旧行由清扫器或对账解决。

免费 attempt 的重试：重试前 forwarder **同步等待**前一 attempt 的结算（`ValueAttemptGuard::settle_now`，结算后解除 drop 钩子），再 `continue 'attempt`，因此重试准入不会因旧行仍计入并发／预占而得到 `VALUE_QUOTA_BUSY`。前一 attempt 结算为 $0 时重试作为新 attempt（attemptId+1）重新准入：
- Claude 连接失败（`is_connect()`，请求未写出）；
- HTTP 200 流在任何业务输出之前出现上游错误：Anthropic `error` 事件、语义／协议错误（`semantic_protocol_error`）、首事件读取失败、Responses 语义失败帧（overflow／capacity 重试）、Claude body-stage 重试。这些 attempt 标记为上游错误（`mark_upstream_error`），无用量日志时按 $0 结算；若随后有真实用量日志，按其用量计价。
其它发网后重试（首字节超时、发网后的发送错误、按状态码的重试等）独立准入，先处理旧 attempt 的证据及风险，再按剩余额度判断新生成。

完整的遗留尝试清扫（`state/background.rs`）在启动及之后每 5 分钟运行。对开始时间早于 max(进程启动时刻, now − (最长 Provider 请求超时 + 5 分钟)) 仍为 pending（含旧 `unavailable`）的 attempt，按尝试冻结的规则读取持久化用量日志，未结束的流视为中断。没有回执时，v1 按原预占结算，v2 释放剩余风险并保留已证实金额。候选在只读事务中选出，优先处理已到回执期限的尝试，再处理陈旧的 `pending` 和旧 `unavailable`，每次最多 400 条；随后以每批 25 条的短 IMMEDIATE 写事务结算。每条 attempt 在自己的 savepoint 中结算，失败（如检查点损坏）只回滚该条并阻断该 (scope, window)，其余照常提交。准入并发只统计**本 scope 当前窗口**的 `pending` 行；旧 Token shadow 遗留的 `unavailable` 行不计入并发、无预占，不会阻挡任何用户。

原生 Gemini 的模型在 URL 中：额度与日志使用该真实路径模型。Gemini 金额模式仅允许 `generateContent`／`streamGenerateContent`。

### 3.1 未定价用量（普通授权 $0）

普通授权（Owner 与被授权用户，scope 无 `entitlementId`）支持 `unpricedUsage=zero|reject`。既有缺省 zero 不变，新能力策略草稿默认 reject。reject 在发网前拒绝缺价模型、tier 或资源；zero 仅将缺价维度按 $0 记录，有价文本及其他资源继续预占和结算。完整模型缺价时冻结 `{"unpricedReason":…}` 标记；资源部分缺价保留真实冻结价卡和资源证据，后续可以补价重算。数量为 0 的资源维度不定价也不阻断。没有用量或预估的未知 attempt 记 `usage_unobserved`。Share Market 席位与市场试用保持严格拒绝。

需协商 `valueQuotaUnpricedPolicyV1` 才能向 Router 发布 reject 策略；旧 reader 不支持时拒绝 descriptor 发布并保留本地策略，不能删掉 reject 再允许旧控制面保存成 zero。

新修订激活时记录持久任务 `value_reprice_due`，后台每秒按页（游标持久、可重入、事务内无网络）用事实中的 Token／资源重算仍处于**未结束窗口**的价格类原因行，更新金额、`pricing_revision`、冻结价目并推进水位；已结束窗口与 `usage_unobserved` 保持 $0。schema 7 为 `value_quota_attempts` 增加可空 `unpriced_reason` 与部分索引。

Router 声明 `valueQuotaUnpricedV1` 后，`ValueQuotaStatus` 才附带 `unpricedRequests`、`unpricedTokens`、`unpricedModels`（≤20，排序，不含 `usage_unobserved`）；转换预览 `coverage` 始终附带 `unpricedFacts`、`unpricedTokens`、`unpricedModels`，未定价行不阻断转换。

## 4. 价目和双端协议

线格式权威为 Router `PROTOCOL.md §13`。执行价目纯函数在 `domain/usage/value_pricing.rs`；Server 不运行时抓取 LiteLLM，也不读取 Router 钱包。快照 schema v1 最多 4 MiB／10,000 模型，规范 SHA-256。协议黄金向量在 `tests/fixtures/share-value-pricing-v1.json`。

Server→Router 使用通用 installation Ed25519 envelope，金额端点的 payload 一律以**规范 JSON** 签名并发送：递归按字节序排序所有对象键（`clients/router/client.rs::canonical_json_value`）。本仓启用了 serde_json `preserve_order`，否则嵌套 `status` 会按字段顺序签名而被 Router 的排序重序列化验签拒绝。双端共享向量 `tests/fixtures/share-value-signed-payload-v1.json`。

| POST 路径 | action |
| --- | --- |
| `/v1/shares/value-pricing/fetch` | `share_value_pricing_fetch` |
| `/v1/shares/value-pricing/ack` | `share_value_pricing_ack` |
| `/v1/shares/value-pricing/active` | `share_value_pricing_active`；需 Router 声明 `valuePricingActivationV1` |
| `/v1/shares/:share_id/value-quota-watermarks` | `share_value_quota_watermark` |
| `/v1/shares/value-quota-watermarks` | `share_value_quota_watermarks`；需 `valueQuotaWatermarkBatchV1` |

价目拉取 payload 为 `{"knownRevision":"<本地最新已安装 revision>"}`（已安装并 ACK 的排期 revision 优先，否则 active；尚无安装时为 `{}`）。Router 的发布 revision 是**全局**的（不区分 installation）：`knownRevision` 等于 Router 当前发布 revision **且本 installation 有 ACK** 时回 `{"unchanged":true,"revision":"<rev>"}`，否则回完整响应。unchanged 时不安装、不 ACK、不改 Share；完整响应为已安装的修订时仍重 ACK，以恢复 Router 丢失的证据。Router 重新发布旧 active 修订时，取消与之不符的 pending，避免激活已撤回调价。新 revision 安装、ACK、激活后也不需要改写 binding。调价只影响新的 attempt，旧 attempt 用冻结费率。

- **旧 Router 兼容**：本变更之前构建的 Router 对任何非空 fetch payload 回 400（“fetch payload must be empty”）。Server 收到携带 `knownRevision` 的请求被 400 拒绝时立即用 `{}` 重试，并在内存中按 Router URL 记住“不支持 knownRevision”；进程重启或 Router heartbeat 能力声明 `valuePricingKnownRevisionV1` 时清除。
- **未来生效的价目**：Router 最新 revision 尚未到 `effectiveFrom` 时，Server 收到即校验、存储并 ACK，在 `meta` 记录排期（`value_tariff_pending:*`，不改 schema）。独立本地任务每秒激活到期排期，准入 IMMEDIATE 事务再次检查并原子选择修订，**不再等待 heartbeat**；断连／重启仍可激活。期间旧 active revision 继续用于准入，`knownRevision` 发送已排期 revision，Router 回 unchanged，不再每次重下最多 4 MiB 的快照。已有 attempt 重放沿用冻结修订；更新且已生效的 revision 会直接激活并清除排期。
- **激活证据独立于 ACK**：协商 `valuePricingActivationV1` 后，heartbeat 后用签名 `share_value_pricing_active` 上报 `{revision,storageSchema:3}`。失败只等待下一轮重报，不阻断水位。Router 对本 installation ACK、生效时间、签名时间和 180 秒新鲜度独立校验；只收到 ACK／旧 Server 未发 active 回执时不显示“已激活”。Router-first 部署；旧 Router 不声明能力时不调用 active 端点。本地元数据激活不依赖此回执成功。
- **ACK 丢失恢复**：Router 若在 descriptor 同步时发现金额授权绑定的价目 revision 未被本 installation ACK（如 Router DB 恢复／installation 清理），返回 409 `value_pricing_ack_missing`、`details.revisions`。Server 对其中本地已安装的 revision 重发与正常流程相同的签名 ACK，然后**只重试一次** descriptor 同步；本地未安装的 revision 记 warn、授权保持原样。再次失败交回调用方正常的重试节奏（不会热循环）。

动态水位与静态 descriptor 分离，只同步生效或排期中的金额授权。协商 `valueQuotaWatermarkBatchV1` 后按最多 64 项且 payload 最多 192 KiB 分批（控制入口 256 KiB），用量提交或守卫结算后由 5 秒合并任务推送；心跳负责保活与维护。每轮网络预算 5 秒，游标公平轮转；单项失败、遗漏、重复 ACK 或 ACK 未持久化只重试对应投影。无法取得同步锁时，推送重新排队，心跳不等待网络锁。

旧 Router 最多发送 16 个单项／轮、单请求上限 3 秒、整轮网络预算 5 秒；保留公平游标。所有 SQLite 投影与 ACK 读写均在 blocking 池。相同投影保活阈值为 45 秒，Router 陈旧阈值为 180 秒；旧 Router 超过约 48 个金额授权仍有展示延迟限制，应升级批量协议。

`cacheCreationTtlV1` 独立协商，规则不变。

## 5. 状态、错误码、校准与隐私

Server Web 管理 invoke：`preview_share_value_quota`、`get_share_value_quota_status`、`edit_share_value_quota_usage`；Router 控制面 `/_ctl/preview_value_quota`、`/_ctl/edit_value_usage`。预览只读，不创建 epoch、coverage 或消费记录。预览顶层与每行都带英文 `reason` 和稳定机器码 `reasonCode`：`ready`、`scheduled_next_window`、`metered_from_now`、`unverified_surface`、`pricing_unavailable`、`storage_unavailable`、`router_upgrade_required`、`blocked_needs_reconcile`、`invalid_policy`。预览中的策略校验错误按行返回 `invalid_policy`；管理端点上剩余错误映射为 400（校验）／409（revision 冲突）／404／503（存储），不再是 500。

状态行 `meteringStatus` 为 observed、conservative、pending、blocked、scheduled；单个用户读取失败时只该行返回 `unavailable` 与 `reasonCode`，不让整张列表失败。当前 policy 已是生效中的 USD 时，一律报告当前窗口的真实状态（即使另有排期中的 USD policy，校准仍可用）；只有当前 policy 不是 USD（或尚未生效）且有排期 USD policy 时才报 `scheduled`。排期信息放在独立字段 `pendingValueQuota={effectiveFromMs,limitUsdMicros}`（仅 Server UI 行，不进入 Router 投影）。

用量校准（`edit_share_value_quota_usage`、`/_ctl/edit_value_usage`）的错误：非生效 USD 授权或窗口不可用 → 409 `value_quota_not_active`；目标非法（低于已观测、越界、clear 带 target、批量重复等）→ 400 `quota_target_invalid`；revision／operation 冲突 → 409 `quota_revision_conflict`；Share 不存在 404；存储 503 `quota_unavailable`；不再有 500。编辑响应中读取失败的行返回 `{"email","error":{"code"}}` 而不是降级状态行，客户端合并时不会覆盖正确数据。

推理错误码：

| 条件 | HTTP | code | 可重试 |
| --- | --- | --- | --- |
| 已结算用量达到额度 | 403 | `value_quota_exhausted`，消息含 `resets at <RFC3339>`（lifetime 无重置），错误 details 带 `resetsAt` | 否 |
| 并发上限或在途预占占满 | 429 | `value_quota_busy`，`Retry-After: 2` | 是 |
| 私有 Share 授权已撤销 | 403 | `tokenswitch_forbidden` | 否 |
| 缺价策略／市场席位确定的模型、tier、资源缺价 | 400 | `price_unavailable` | 否 |
| 资源策略不覆盖请求类型 | 400 | `resource_policy_required` | 否 |
| 无已确认价目／价目未生效等暂时状态 | 503 | `price_unavailable` | 否 |
| SQLite busy／locked | 503 | `quota_unavailable`，`Retry-After: 5` | 是 |
| 其他（窗口待对账、未就绪等） | 503 | `quota_unavailable` | 否 |

指标 `share_value_quota_rejections_total{reason=exhausted|busy|price_unavailable|quota_unavailable}`。准入错误为类型化 `ValueQuotaRejection`，映射方 downcast，不再匹配字符串。

金额校准独立于 Token `usageRebase/userUsageEdits`：set/clear 带 config CAS、grant revision、window、幂等 operationId、actor 和审计理由。**不再要求精确 `expectedWatermark`**（任何请求都会推进水位，Owner 永远无法保存）；改为在应用时校验 target ≥ 已观测量，字段保留并写入审计。批量同一事务全成或全败；活跃市场 grant（含 USD 席位）只读，不提供人工校准。

**对账 = 对某窗口执行 `set`**，同一事务内：(1) 把该窗口中开始时间早于清扫器同一陈旧阈值（max(进程启动, now − (最长请求超时 + 5 分钟))）仍 pending（含旧 unavailable）的 attempt，以及已到回执期限的 attempt，按各自冻结的规则收敛。仍在有效期内的异步任务和未到期预占继续等待；(2) 从 attempt／gap 行重建该 scope 的全部日检查点；(3) 若阻断记录带有 Router 水位（Router ACK 领先），先把全局水位计数器 `value_quota_watermark_v1` 抬到至少该值，使本次调整记录的水位为 Router 水位 + 1 以上，下一次同步领先而不会再次阻断；(4) 清除该 scope/window 的阻断、旧的 scope 级阻断和旧全局标记；审计记录写明处理数量与 Router 水位。提交后再清除该 scope 的恢复 fence（文件，幂等）。

## 6. 保留、恢复与运维

schema 9 增加维护索引，schema 11 增加结算版本、回执等待期限、到期索引和修订审计。每次 admission、修订同步更新按 UTC 日的检查点，带校验和及记录数核对；损坏的检查点只让该用户准入失败，经 `set` 对账重建。金额从不对 SQLite TEXT 做浮点 SUM。

故障作用域：
- 结算无法应用时，只回滚 USD savepoint（Usage／Token 证据照常提交），并写 `meta` 键 `value_quota_blocked:{scope}:{windowId}`；其他用户、其他窗口不受影响。旧的全局 `value_quota_degraded_v1` 不再写入也不再强制。旧版 shadow 计量写入的 `share-value-quota-degraded.json` 不再加载或强制：启动时删除并记 info（预览 `metering_storage` 只看 Token 体系的 `quota_usage_degraded`）。连作用域阻断都写不进时，整条用量写入失败并按普通存储错误处理。
- Router ACK 水位领先本地时只阻断该 scope 的该窗口（后续窗口照常），阻断记录（JSON）保存 Router 已确认的最高水位，供 `set` 对账越过它。
- 托管 backup restore 前写入的 `share-value-quota-restore-fence.json` 仍保留：fence 覆盖的窗口状态报告 `blocked`、准入拒绝；Owner 核对真实历史后对该窗口执行 `set` 即清除该 scope 的 fence。

终态超过 30 天后每分钟最多整理 100 条冗余旧修订；永久保留最高修订、冻结价卡、估算、别名与资源计划。超过 90 天的终态元数据按状态游标每次最多各 100 条无损 zstd 压缩，含 SHA-256 校验、4 MiB 解压与内存窗口上限。attempt 身份、金额、检查点、转换事实及能力回执不删除，迟到观测、重放与 lifetime 单位转换仍可使用。存量完整别名表按每次 100 行游标瘦身。

旧价目每日回收一次：仅删除早于 90 天、无 attempt／历史转换准备／当前或排期价目／重算任务引用的快照，每个 installation 至少留最新 3 版。维护不执行 VACUUM，不宣称已释放数据库文件占用。索引覆盖终态时间分页及尚未整理的修订；压缩缩小明细体积，但永久账证仍随请求数增长。`diagnostics` 为管理端读，按 shareId 做 json_extract 全扫描，不在请求路径上。

回滚至不支持 v10 的二进制前，必须显式撤销或切回 Token 策略，等待双端 ACK。验证和生产部署是两个独立门槛。

## 7. 本地验证记录（2026-10-30）

- `cargo clippy --locked --all-targets -- -D warnings` 通过；`RUST_MIN_STACK=67108864 cargo test --locked --quiet -- --test-threads=4`：3,936 项单元测试、132 项集成测试通过，默认 3 项 ignored，0 失败。10 万条容量夹具另行显式运行并通过；另外两项环境驱动测试未运行。
- 原生文本后端本地 HTTP 夹具覆盖四种入口 × 流式／非流式 × 正常／异常响应模型，共 16 组；验证发网前持久准入、精确 `$0.018` 结算、软超限后的拒绝、未知模型及未覆盖 Gemini 动作不发网且不制造金额占用。没有真实凭据或外部上游。
- Node 静态审计 1,911 项、纯 smoke 工具测试 13 项、Web 额度／批量策略／i18n 纯逻辑测试 29 项通过；Web 类型检查和生产构建通过。实际 `scripts/smoke/smoke-local.sh` 的本地健康、登录、Provider／Share 创建链路通过。
- 100,000 条最小终态 attempt 的 lifetime 累计精确、作用域索引命中；本机一次查询约 52 ms。这不是并发压测、吞吐或生产 SLO 证明。
- `RUN_TESTS=0 RUN_REAL=0 scripts/release-readiness.sh`：`failures=0`、`decision=blocked`，因为聚合本地检查显式跳过且没有真实／部署输入；不能据此标记发布或生产验收通过。格式、生成契约、SQLite 权威边界、产品／Web 边界、文档索引及空白检查通过。

本地代码验证为 `local_verified`，真实流量验收保持 `live_pending`；没有执行截图、浏览器或其他 UI 自动化。

## 8. 就绪诊断和受控启用（2026-10-31）

预览返回 `capabilityReady` 与 `checks[]`，独立报告 `router_protocol`、`sqlite_authority`（committed／prepared／shadow_verified／unavailable）、`metering_storage`、`acknowledged_tariff` 和每个**已启用 app** 绑定的 `text_surface`（app／profileId／driverId）；Provider Bundle 中已绑定但未启用的 app（常见于该 app 没有凭据）不承载请求，不参与就绪和保存校验，转发时每个请求仍单独校验运行面。任一基础条件失败均返回全部诊断及空 rows，不继续查询用户窗口；config revision 不匹配仍返回冲突。基础能力与用户 coverage 分开，不能因一个用户历史不完整禁用全体用户的单位选择。Server Web 和 Router 都可重新检查，后台检查不覆盖显式策略确认预览。

执行价目不再单独编辑：Router 在启动和每次改价后，把「设置 → 模型价格」（LiteLLM 派生价 + 管理员为未定价模型填的价）冻结成快照并自动发布，替换已有价目时 60 秒后生效。快照按价格显示的回退链物化各 tier／上下文行，长上下文按含缓存的输入判定，缺 1h 写价按 5m 计；美元额度扣的就是用户看到的价格。Server `PricingSnapshot::model` 与显示使用同一模型身份剥离（厂商前缀、路径、`-thinking`／`[1m]`／`-v1:0`、日期戳等），共用 `tests/fixtures/share-value-model-identity-v1.json`。普通授权调用未定价模型照常转发并按 $0 计量（§3.1），定价生效后自动重算未结束窗口；Market 席位仍需先定价。最新发布与当前 active 快照分开，等待未来发布不使旧快照失效。

现有 `shadow_verified` 不代表完成 SQLite 权威迁移。空数据目录首次启动直接提交；已有数据的 Server 由管理员在「设置 → 通用 → 数据存储」点「迁移并重启」（一次性请求，下次启动在目录锁内执行，`prepared` 前失败则保留 legacy 并显示原因），或按 [官方 Server SQLite Authority 迁移](../guide/data-migration.md#server-sqlite-authority) 停服运行 `config migrate-server-store --apply`。禁止在线强改 marker。迁移后重启并验证旧授权、Provider 和用量。

未提交时，价目同步与水位同步在 `router_supports_value_quotas` 直接跳过（每进程记一条 info 日志）；`get_share_value_quota_status` 省略 `diagnostics` 而不是返回 500。预览中 `acknowledged_tariff` 失败时带 `blockedBy`：存储未提交为 `sqlite_authority`，Router 未协商为 `router_protocol`，经 Router 代理且价目未发布时为 `tariff_published`（Router 补充）。界面只把无 `blockedBy`（或其阻塞项已通过）的失败项当作根因，按 router_protocol、sqlite_authority、metering_storage、tariff_published、acknowledged_tariff、text_surface 排序，行内显示首个根因及 +N，其余列为「等待：…」。

部署顺序为 Router 再 Server。Router 自动发布价目，等 Server 安装及 ACK 激活后，在对应 Share 重新检查；用户策略仍须单独确认覆盖起点或排期。故障不能靠删除 ledger、恢复旧库或清除安全标记绕过。此代码变更未自动切换任何生产存储或发布估值；真实灰度继续 `live_pending`。

## 9. 本轮验证与整体 review（2026-10-31）

- `cargo clippy --locked --all-targets -- -D warnings`、格式及空白检查通过。`value_quota_` 定向测试 18 项通过、1 项既有容量测试默认 ignored；价目域纯测试 8 项也通过（与定向测试部分重叠，不重复累计）。本轮未重跑第 7 节的全量 Rust 测试或 10 万条容量测试。
- 本地 HTTP 夹具扩展为 8 个原生／自定义入口组合 × 流式／非流式 × 正常／异常模型，共 32 组。正常精确结算 `$0.018`，异常模型保留风险；发网前持久准入、缺价和未覆盖 Gemini 动作拒绝仍通过。无真实凭据或外部 Provider。
- Web 额度／批量策略／传输／i18n 纯测试 34 项、类型检查及 Vite 生产构建通过，`web-dist` 与源同步。既有大 chunk 提示不作失败，构建体积审计通过。Provider 覆盖、UI 矩阵、文档索引、SQLite 权威、产品／Web 边界、i18n literals 和运行时契约审计通过。
- Review 发现并修复自定义 HTTP 响应模型证据遗漏：这些 profile 的报告模型和 sticky conflict 现在进入持久计量路径，但不会因此绕过 profile／driver 准入。两端就绪检查与显式策略确认独立，旧账号／Share／revision 响应不能恢复旧能力；非法预览或配置冲突不能当成功处理。

这是本地代码验证，不是生产或视觉验收；没有截图、浏览器／UI 自动化、远程迁移或部署，真实灰度保持 `live_pending`。截至本轮收尾未发现已知阻塞性代码问题，修改尚未提交或推送。

## 10. 第二轮修正（2026-10-31）

本节对应上文 §2–§6 的新语义：有界预占与每用户并发、结果分类结算与终结守卫、清扫器、作用域阻断与 `set` 对账、取消 shadow 计量与新的生效规则、类型化错误码、规范签名 payload 与 `knownRevision` 拉取。schema 与迁移校验和未改动。

当时已知限制：响应 tier 证据缺口已由 §14 的增量字段与转换前观察补齐。SQLite 连接仍按调用打开（未做连接池，以免备份恢复替换数据库文件后复用旧句柄）。本节当时只做 `cargo check`／格式检查，未运行测试。

## 11. 第三轮修正（2026-10-31）

对应上文 §2–§6：旧 Router 的 `knownRevision` 400 回退、descriptor 409 `value_pricing_ack_missing` 的 ACK 恢复（单次重试）、Router 水位领先后的 `set` 越过水位、移除旧 degraded 标记、重试前同步结算与预发上游错误免费重试、清扫器逐行 savepoint／读写事务分离／pending 优先、`meteringStatus` 只在非 USD 生效时报 scheduled、校准错误码与编辑响应错误行、保活 45 秒、未来价目先安装并 ACK、用量日志只结算匹配 attempt、`set` 使用清扫器陈旧阈值、证明为空的自然周期立即生效。schema 与迁移校验和未改动。本轮只运行 `cargo check`／`cargo clippy`／格式检查，新增和修改的测试未运行。

## 12. Share Market USD 席位（托管授权）

Router 托管授权（`manager=routerShareMarket`）的 managed upsert 可携带 `policy.valueQuota`，与 `tokenLimit` 互斥，在任意市场阶段（`trial`、`paid` 或无阶段的免费席位）都可接受；`accountReset` 仍被拒绝。新试用预算跟随席位单位：USD 字段 `trialValueLimitUsdMicros`／`trialValueAllowanceUsdMicros` 与 Token 字段互斥；旧冻结 Token 试用仍按原规则。试用预算与席位自身的周期额度同时执行，详见 [试用协议](market-trials.md)。

计量按合同（`entitlementId`）隔离，Market ledger scope 为 (Router, installation, Share, email, entitlementId)；普通授权不序列化 entitlementId，旧账本键保持不变：

- 合同第一次以 USD 策略应用时新建 binding：`valueMeteredFromMs = effectiveFromMs = 应用时刻`，`begin_coverage(now)`。同一 email 此前的合同或普通授权在同一窗口的用量因 entitlement scope 被隔离，同毫秒和迟到结算也不会串账。托管授权**从不**排期（`pendingValueQuota`），不使用“零请求”窗口证明，也不把 coverage 回拨到窗口起点。
- 同一 entitlement 之后的 upsert（trial → paid、计费暂停 revoke 后恢复、App 范围升级、完整性修复重发）沿用原 binding（计量起点与 epoch 不变），只刷新 `pricingRevision`；只有金额、`tokenPeriod` 或 anchor 变化时才生成新的 `quotaPolicyEpoch`。sevenDays／thirtyDays 在付费 upsert 时重新物化 anchor，窗口随之从付费开始重算；自然周期中试用期用量计入同一窗口，与 Token 模式一致。不同 entitlement（即使同一 email）一律新建 binding。
- 新建或策略变化需要与普通 USD 策略相同的门槛（Router v10＋`usdEquivalentQuotaV1`、SQLite authority 已提交、已启用绑定全部通过文本计量运行面、已激活价目）。不满足时 managed 操作失败（`VALUE_QUOTA_UNSUPPORTED_PROVIDER_SURFACE`／`VALUE_QUOTA_ROUTER_UPGRADE_OR_COMMITTED_STORAGE_REQUIRED`／`VALUE_QUOTA_SNAPSHOT_UNAVAILABLE`），Router 拉取路径与 `/_ctl/apply_share_settings` 都经由同一 ShareStore 提交（`prepare_value_bindings_with_context`），因此活动的托管 USD 授权不会无 binding 落盘。已绑定授权的后台重新准备失败只记 warn，不中止整个 ShareStore。

准入（`admit_share_value_text`）、状态行与水位同步对托管授权与普通授权一视同仁；有效并发仍为 min(`parallelLimit`, 4)。用量校准（`edit_share_value_quota_usage`、`/_ctl/edit_value_usage`）对托管授权返回 400 `quota_target_invalid`；普通预览中的托管用户行仍为 `invalid_policy`（只读）。

能力声明：预览 `checks[]` 末尾固定包含 `{"code":"market_seat_quota","ready":true}` 和 `{"code":"market_trial_value","ready":true}`，分别表示本构建支持 USD 席位和一次性 USD 试用。它们始终 ready，不影响 `capabilityReady`／`reasonCode`；Router 缺失相应声明时禁止 USD 席位／新的正金额 USD 试用。Server Web 只列出失败的检查，因此这两项不显示；托管授权行与普通 USD 授权一样显示美元额度与周期，但不可校准。

一次性试用在周期 admission 的同一事务内附加合同／scope 预算检查，在途预占一并扣除；试用索引保留跨合同金额，且每次终态结算原子保存最高试用金额，保证“先保守结算、后真实下修”及崩溃／压缩也不重新开放免费预算。正常周期 meter 仍按最新真实金额；动态 `trialValueUsedPicos` 使用最高值镜像，与 Token 共用 `usageRevision`。缺持久化 Market request receipt 或更换 entitlement 的竞态拒绝发网。

Router 的“本期 API 等值／实际折扣”是 Router 保留日志与窗口末端目录价格的展示估算，不是该账本的权威额度，不改变任何钱包和 Provider 结算。标称折扣按 30 天满额折算，Token／lifetime／免费席位不推算。

本节只做 `cargo check`／格式检查，新增测试未运行。

## 13. 新增授权的初始已用金额（2026-11-03）

Router 用户编辑弹窗和 Server 原生 Bundle 用户编辑器在 USD 模式显示“已消耗额度（美元等值，当前周期）”。已有授权读取权威状态；未同步／待生效显示未知，不伪造零。已有生效授权可展开独立“立即校准”，提示其不随外层保存／取消回滚；市场托管用户保持只读。Token 数量与 USD 输入分开保存草稿，不互相换算，金额编辑保留全部 12 位小数精度。

对于已保存 Share 的真正新增普通用户，可选填初始已用金额，留空／零不补录，非零须审计原因（最多 1000 UTF-8 字节）。预览构建能力 `value_usage_initialization` 必须明确存在，且当前用户行 `canInitializeUsage=true`、有 `windowId`、策略立即生效；仅 v10 或全局 ready 不足以授权初始化。旧 Server 不支持时只关闭初始化，不影响原有额度设置。

- 普通 settings patch 携带 `userValueUsageInitializations={email:{targetPicos,windowId,reason}}`，与新用户 USD 策略和 `editContext` 一起提交。Router 只在初始化时补充真实登录 `actor`，本地 patch 覆盖为本地 Owner，不信任表单身份。
- 原生 `save_provider_bundle_share` 携带同名 map 与稳定 `valueUsageOperationId`。整个规范化命令指纹进入 `bundle-value:<operationId>` 回执；相同请求可重试，不同 payload 冲突，Share 已删除不能返回假成功。初始化草稿固定相对到期时间的基准，避免响应丢失后重试仅因时间流逝而改变请求。
- State 域方法沿用 workspace → quota → usage → shares 的锁顺序，准备新授权及金额绑定；SQLite IMMEDIATE 事务中同时写 Share、授权、初始人工偏移、审计、水位和保存回执，提交成功后才发布内存。失败全部回滚这些内容，提交后 checkpoint 异常可根据持久 snapshot 调和，重试不重复补录。绑定准备可能留下安全 coverage 证据，不代表金额／授权部分提交。
- 检查历史授权（含撤销）、保留用量汇总、原始请求、精确 Token 记录和 USD attempt／checkpoint／gap／adjustment；任何既有历史、恢复 fence、市场托管、非即时策略或变化的窗口均拒绝初始化。不能删除再添加来清零，也不能混合同用户 Token 和 USD 补录。合法历史只能走独立校准。
- `targetPicos` 为非负规范整数字符串，上限 $1,000,000,000；不经浮点计算、不从旧 Token 推算，也不触碰钱包／市场钱款。批次上限 500，全成或全败；初始化校验／冲突返回 400／409，存储不可用 503，不返回笼统 500。

协议权威仍为 Router `PROTOCOL.md §13.3`。本功能只扩展已验证文本配额管理，不扩大 Provider 支持面、不改变执行费率或真实上游验收状态。两端前端及承载 Share 的 Server 应配套更新；无新增 schema 迁移。

### 13.1 本轮验证与 review

- `cargo test --locked opening_usd --lib`：9/9，通过授权／偏移／回执原子提交、批次及 Share 写失败全回滚、相同请求重试、变更 payload 拒绝、已删除 Share、历史用量／恢复 fence 和保存时跨周期保护。金额账本／转发相关回归 44 通过，显式 opt-in 的十万请求容量测试未运行；Share 授权域回归 78/78 通过。
- 四个纯 Node 环境前端测试文件共 63/63 通过：金额解析与全精度、初始化能力门槛、Bundle 草稿／稳定重试、四语言词条及本地／Router 会话切换后的迟到校准响应隔离。前端类型检查和生产构建通过，`web-dist` 已同步。
- Rust `cargo check --locked --tests`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo fmt --check` 与全体独立 Rust 源文件格式检查通过；Provider writer 证据已由官方脚本生成并校验，完整 `scripts/audit/*.test.mjs` 通过。SQLite 权威存储、Provider coverage／UI matrix、文档索引、Web i18n／运行时契约及产物体积审计通过。

整体 review 重点为事务边界、可信 actor、旧 wire 指纹、草稿取消／重试、市场只读和跨周期／跨账号隔离，未发现未解决的阻断项。未截图、未运行浏览器或 UI 自动化、未操作远程系统，也未把本地夹具结果作为真实上游或生产验收；未提交、推送或部署。

## 14. WorkBuddy 与已实现跨协议路径（2026-11-04）

> 此节保留该阶段的实现与验收记录。供应商范围、重试及资源排除规则已由 [全供应商计量](universal-value-metering.md) 取代；历史测试数字不是本轮执行结果。

本轮扩展的是 USD 等值**用量额度**，不是让 Server 向用户扣钱包。原有 Token 配额、Share Market 租金／补偿、试用合同与历史 ledger 不重写，不增加 schema 迁移。

### 14.1 支持范围与模型身份

- 自定义 HTTP：Claude／Gemini 各四种、Codex 三种现有上游 driver，共 11 对 profile／driver；Codex 的 Responses／Chat 两个入口分别验证，合计 14 个自定义下游入口组合。只复用现有转换，不宣称支持 Registry 尚未实现的 Codex→Gemini。
- WorkBuddy：精确允许三 App 的 `*.workbuddy_oauth + special.workbuddy_oauth`，覆盖 Messages、Responses、Chat、Gemini 四个文本入口及流式／非流式。CodeBuddy 即使共用转发实现仍不因此获得金额能力。
- 固定 WorkBuddy 模型按真实 resolver 的规范化标识验价；`auto` 若能在准备阶段解析到具体模型，按该模型准入。最终仍为 `auto/default/default-model` 时，Market 席位在生成前返回 `price_unavailable`／`model_unresolved`；普通授权按 $0 计量并记原因。两者都不猜测执行模型，也不把积分当美元。Passthrough 的价格覆盖仅承诺逐请求检查。
- 原始请求和转换后最终 payload 都必须是可计量文本；媒体、服务端付费工具、其他 OAuth、Web Session、Coding Plan 继续拒绝。普通客户端 function tool 和缓存文本沿用原有语义。

### 14.2 准入与结算边界

WorkBuddy 专用 early-return 分支已接入同一个 SQLite admission：完成认证／目录准备、最终模型／tier／payload 确定后，先持久化 attempt，才发送生成请求。目录查询不等于生成，也不制造使用金额。

每次认证恢复使用独立 attempt；只有明确无用量的失败可自动重试，且须同步结算旧 attempt，之后重新核验模型、价格、授权及预算。已有输出或用量后不自动重放。发送后无响应、超时、流截断、取消或下游转换失败不能靠 HTTP 错误码冒充免费请求。终结守卫跟随实际 response body，即使 body 从未被消费便丢弃，预占也会收敛；重启仍由既有清扫器兜底。

在上游响应转换／模型补写前收集独立 model、tier、usage 证据，错误 HTTP body 也观察；同一网络分片先产生输出、后出现错误时，不丢弃先前用量。WorkBuddy 的响应模型缺失或冲突不能把合成模型当精确证据。反复发送的累计 usage 不做加总；缓存规范化只执行一次，显式零不被估算覆盖，未知写缓存 TTL 使用既有保守价。上报 tier 与请求 tier 分开保存，不覆盖原始请求事实。

这些路径复用普通授权与 Market entitlement 的 ledger／预占／试用预算，不另建并行账本。v2 中，错误响应里可以归属到模型和费率的用量进入已用额度。模型或 tier 证据冲突时，剩余预占按回执期限释放。旧尝试沿用 v1 保守结算。

### 14.3 两端诊断与更新

`text_surface`／`model_price_coverage` 诊断携带 App、Provider、profile、driver 及适用的模型。Router 市场就绪接口只透传有界字段白名单，核验配置 revision、必要能力及每项检查；不暴露凭据、任意上游正文或把失败检查当成功。

两端配额编辑器与 Router 市场车位编辑器可展开查看具体阻塞路径；不透明模型提示选择具体模型，缺价才提示配置对应价格。旧无 `checks` 的 Router 就绪响应继续兼容，旧 Server 缺能力声明时仍不能出售 USD 车位。

先更新 Router，再更新承载 Share 的 Server，等待已有价格快照就绪后重新检查；无需删除或重建授权、用量和租用合同。若 WorkBuddy 当前使用不透明默认模型，应由管理员显式选择并定价具体模型，本轮不自动改生产 Provider 配置。回滚仍须先切回 Token 并完成双端确认。

### 14.4 本轮验证与整体 review

- Server 金额相关 `value_` 回归 90 项通过；显式 opt-in 的十万请求容量测试保持未运行。WorkBuddy／CodeBuddy 完整 HTTP 回归 46/46、流用量解析 138/138、Usage Store 33/33、流日志更新 5/5 通过；严格 Clippy（all targets、warnings as errors）通过。原生／自定义 18 个下游入口组合覆盖流式／非流式与正常／异常模型。WorkBuddy 四入口另覆盖实际发网前持久准入、缓存显式零、累计用量、模型／tier 证据、试用预算、认证重试及中断／取消。
- 完整后端 Node 审计 2128/2128，Web 四个纯 Node 环境文件 41/41 通过。全体独立 Rust 源文件（含 `include!`）格式检查、Provider writer 证据、Provider coverage／UI matrix、文档索引、SQLite 权威／Web 边界、i18n／运行时契约、转换覆盖及产物体积审计通过。Web 类型检查与 Vite 生产构建通过，内嵌产物已更新。
- Router 金额回归 31/31、市场 543/543，前端金额与传输 34/34、Share Market 85/85 通过；编译（含测试代码）、格式、类型检查及有关静态审计通过。Webpack 生产构建通过；默认 Turbopack 曾因 Google Fonts 下载连接失败，不计为通过。

Review 修正了四类容易混淆的边界：① 未读与部分读取后取消都触发对应 pending 日志的异步终结；② 过滤掉的模型／tier 预告帧、错误 HTTP body、同分片输出后报错仍保留原始证据；③ 不完整用量及传输结果未知不得变成零费用或触发重放；④ 明确无生成／用量的上游拒绝仍可按零结算，不把它误认作超时。另复核独立 retry attempt、未知 tier 的保守价、缓存计数守恒、Market entitlement／试用 scope 隔离及其他 OAuth 继续拒绝。

Review 后未发现尚未解决的阻断性代码问题。过滤套件有重叠，以上不是全部 Rust 测试或真实上游验收。离线 release-readiness 的 `failures=0` 仅表示该次离线审计无失败；因显式跳过聚合全量测试及缺少真实凭据／部署输入，结果仍为 `blocked_inputs`。未运行本地启动 smoke、容量压测、截图或浏览器／UI 自动化，未做生产迁移、部署、提交或推送；真实验收保持 `live_pending`。

## 15. 全供应商及资源扩展（2026-11-10）

当前规范见 [全供应商美元等值额度](universal-value-metering.md)。普通、批量、市场席位和试用均可显式选择 v1 文本或 v2 资源策略；已有 Token/v1 授权与冻结合同不自动迁移。Router 迁移 111、Server schema 5；先升级 Router，再升级 Server。未知结果保留有界风险，异步视频轮询回写原生成 attempt，连接恢复不新增生成计费。

本轮验证范围仅为编译（含测试目标）、类型、格式和静态审计；回归用例须在 CI 执行。所有真实 Provider/App 验收仍为 live_pending，未部署、未改远端配置。

## 16. 单位即时切换（2026-11-11）

普通授权当前采用 schema 6 / Share v12，详见 [转换规范](quota-unit-conversions.md)。本节及 §2–§3 的新语义取代历史验证记录中的“取消 shadow”与“新增转换自动排下期”规则；历史测试数字不代表本轮执行。


2026-11-17 独立能力增量：Token/USD/无限额均受 Share 操作权限控制；切换额度单位不改变操作集合，也不重置历史用量。部分缺价仅标记缺价维度，已知费用继续记账；资源原生量不伪造 Token。核心 schema8 增加能力/续接/异常证据与永久能力设置回执，详见 [独立扩展能力](extended-capabilities.md)。本轮已实际执行本地回归与组件/浏览器验证，原文历史仅编译记录不代表本轮验证范围；真实验收仍 live_pending。

## 17. 权威额度明细与历史减免

安装签名端点 `/_ctl/value_quota_breakdown` 在同一 SQLite 读事务中读取金额水位、模型分组和人工调整。普通周期按准入毫秒归属，账户重置周期使用原账户来源、代次、分桶及来源时钟。返回前以整数 picoUSD 校验模型合计与账本金额、各尝试剩余预占与窗口风险。请求日志的保留期限不影响这份账本。

`/_ctl/legacy_quota_credit` 由 Router 代已认证的 Share 管理者调用。它仅对当前普通授权窗口内、已按 v1 保守入账且保留了匹配原始文本取消日志和冻结价目的尝试提供减免预览。确认时验证预览摘要并校验实际金额差额，在同一事务中写入逐笔回执、操作者、原因和新水位。处理过的尝试接受后续真实回执。未能核实身份、已丢失日志或属于市场合同的尝试保持原账。
