# Codex OAuth 单账号反代

本文描述 tokenswitch-client 对 OpenAI/Codex OAuth 的生产边界、账号绑定、数据面行为和验收方式。目标是把 Provider Bundle 明确绑定的 ChatGPT OAuth 账号稳定暴露给 Codex/OpenAI-compatible 客户端；不提供账号池、轮询、权重调度、配额溢出或跨账号故障转移。

## R5 离线差分

`assets/contract/r5-codex-oauth.json` 固定 CLIProxyAPI `681ce41b`、codex2api `b6a827f` 的 committed-source 摘要和十组本仓合同。既有实际回环回归覆盖 stale/wrong/duplicate interrupt、迟到/缺失 ACK、旧物理连接、孤立工具输出和提交后断流；部分 refresh 响应与加密 journal 重启夹具增加了明确的 Codex 参数，未复制 driver 或改变生产 wire。

部分 token 响应保持 `outcome_unknown` 与 `immediate_relogin`，不复用可能已消费的 refresh token 试另一端点；journal 用例只验证已验证凭据进入本地提交边界后的恢复与身份栅栏，不证明 JWT 或厂商接受性。正式 Profile 仍是 `claude.openai_oauth` / `codex.openai_oauth`；其他既有兼容入口不扩展 Bundle 权限。SIWC 单独评估，不扩展 workspace/credential fallback、create 后重放或私有 commentary 签名。所有真实 operation 保持 `live_pending`。

## 能力边界

- 文本入口包括 Router Share URL 下的 `POST /v1/responses`、`POST /v1/chat/completions` 及兼容别名。
- 原生 compact 入口包括同一 Share URL 下的 `POST /v1/responses/compact` 及兼容别名。
- Responses WebSocket 使用同一 Share URL 下的 `GET /v1/responses` 及兼容别名。
- Codex 专用 surface 包括 models manifest、alpha search、图片生成和图片编辑。
- 所有推理入口都要求 Router 签名验证且必须携带 Share 身份；Server 不接受本地推理 token。
- 每个 `codex_oauth` Provider Bundle 必须绑定一个明确的 `codex_oauth` Account。
- 一次请求从开始到结束只使用解析出的 Provider、账号和 workspace；任何错误都不能触发通用 Provider failover 或账号轮换。

单账号边界用于避免重复执行、重复计费、会话漂移，以及 OAuth token、workspace、WebSocket 连接或 prompt cache identity 在账号之间串用。

## 账号中心选择

`accounts.json` 持久化 `activeCodexOauthAccountId`。`GET /api/accounts` 的 `codexOauth` 字段和 Web 兼容命令 `auth_get_status` 的 `codex_oauth` 字段都返回以下状态：

| 状态 | 含义 | 账号中心 |
| --- | --- | --- |
| `unconfigured` | 没有 Codex OAuth 账号 | 无默认操作目标 |
| `ready` | 已解析出唯一活动账号 | quota 等独立账号操作使用该账号 |
| `needs_selection` | 存在多个账号但没有有效的显式选择 | 要求先选择账号中心操作目标 |

只有一个账号时，该账号自动成为账号中心操作目标，不要求额外写入选择。存在两个或更多账号时，管理员可在 Web 中选择账号中心目标，或调用：

```http
POST /api/accounts/codex/active
Content-Type: application/json

{"accountId":"<codex-oauth-account-id>"}
```

兼容命令 `auth_set_default_account` 的 Codex 分支执行同一操作。该选择不参与数据面路由，也不会改变任何 Provider Bundle 或 Share binding。

## 与 Provider 解耦

选择账号中心目标时，Server：

1. 验证目标账号存在且类型为 `codex_oauth`。
2. 只更新并持久化 `accounts.json` 中的 `activeCodexOauthAccountId`。
3. 不修改 `providers.json`、Provider revision、RuntimePlan 或 Share binding。
4. 不改变任何 Share binding 的执行身份。

数据面执行身份只能在 Provider Bundle 编辑器中通过账号绑定变更。Share 请求始终使用其 Bundle 已提交的账号，即使账号中心选择了另一个 Codex 账号也不会漂移。

## OpenAI 信任边界

- Device OAuth 与官方 CLI PKCE OAuth 共用 Server 登录状态机；远程管理保留官方 `http://localhost:1455/auth/callback`，只接受完整 callback URL 回传。
- OpenAI JWKS 固定为 `https://auth.openai.com/.well-known/jwks.json`，issuer 固定为 `https://auth.openai.com`。
- ID token audience 固定为官方 Codex client ID；access token audience 固定为 `https://api.openai.com/v1`。
- ID/access JWT 只接受 RS256，并校验 `kid`、issuer、audience、expiry 和 nbf；未知 `kid` 会刷新 JWKS 缓存后再判定。
- 身份合并必须同时得到非空 verified subject 和 verified `chatgpt_account_id`。subject 是本地 principal，workspace 只用于上游 `chatgpt-account-id`，二者不能互相替代。
- 同 subject 重新登录复用稳定派生的本地账号 ID；refresh 返回不同 subject 时 fail closed。
- authorize、token、quota、models、alpha search、inference、Images 和 WebSocket endpoint 固定为经审计的 OpenAI/ChatGPT 生产 origin，Provider 配置不能把 OAuth 凭据导向自定义 host。
- Server 不自动读取或写入宿主机用户的 `~/.codex/auth.json`。
- Codex CLI identity 的显式环境变量优先级最高；否则使用成功同步的原子缓存或内置 `0.144.1`，且绝不降到内置版本以下。后台只接受 OpenAI Codex GitHub latest release 中严格的三段稳定 semver，网络失败不阻断启动。

账号 token 使用共享的加密 `accounts.json` 持久化。控制面只返回凭据存在性、脱敏身份、状态和 quota，不返回 access token、refresh token、ID token、extra headers、profile 或 raw 上游载荷。

## Referral Provider 控制面

邀请能力位于 OpenAI OAuth Provider 配置页，不属于 Share 推理数据面。管理员调用 eligibility、send 或 tracking 时必须提交 Provider id 和当前 expected revision；Server 只解析该 Provider/Bundle 已提交的唯一 Codex OAuth 账号、身份代际和 verified workspace。

- 固定访问 ChatGPT consumer referral endpoint，默认 program/entrypoint 为 `codex_referral_consumer` / `persistent`。
- eligibility 返回的 offer、grant、发送/奖励容量、规则和确认要求是唯一权益依据；UI 不把“邀请必得 1000 credits”写成固定承诺。
- 每次最多发送 10 个规范化且去重的邮箱；响应体上限 1 MiB，并区分业务 403 与 Cloudflare HTML challenge。
- cookie client 按 Provider 绑定身份、identity generation 和 workspace 隔离且有界复用，不能跨账号共享。
- 首次 401 只强刷同一 Provider 账号并重读同一 expected revision 后重试一次；Provider 已变更、账号代际变化或 workspace 变化时直接冲突。

Referral 不读取账号中心 active account，不遍历账号，也不会创建 Share 或改变 Share binding。

## Banked Reset Provider 控制面

Banked Reset 与 Referral 是两套独立的 ChatGPT 能力。历史提交 `ed8d123` 删除的是旧 `/referrals/invite/eligibility`、`/wham/referrals/eligibility_rules`、`/wham/referrals/invite` 邀请流程；reset-credit 的查询与消费后来已经恢复，邀请能力则由上一节的 Provider-scoped consumer Referral 控制面替代。不得恢复旧 `codex_banked_reset_invite` 命令。

- quota refresh 并发查询 `/wham/usage?supports_rewardless_invites=true` 和 `/wham/rate-limit-reset-credits`，按 workspace 合并次数、明细、来源、fresh/stale 状态和最早到期时间。
- ChatGPT 后台查询/消费使用固定生产 origin、Bearer、`ChatGPT-Account-Id`、官方 Codex identity 配对，以及 `codex-1` beta、attach、fetch 和 priority 请求头。外部项目的 Desktop UA/TLS 模拟不进入 Server。
- Provider 卡片只从已缓存 quota 显示可用次数和最多三个到期倒计时，不发起额外查询，也不提供消费按钮。
- 手动消费只位于 Provider 编辑控制面并要求确认。fresh 完整明细存在时提交所选真实 `credit_id`；usage 报告 `availableCount > 0` 但明细不可用、stale 或缺真实 id 时省略 `credit_id`，由 OpenAI 选择可用 credit。
- 手动消费固定 Provider revision、账号、identity generation 和 verified workspace；进程锁、跨进程文件锁、同账号一次 401 refresh、原 redeem request id 复用和成功后的同账号强制 quota refresh 均保持不变。

Grok OAuth 没有对应的 Banked Reset credit 协议。TokenRouter 也明确标记 xAI 未开放 reset-credit 接口；Grok 的“重置”只表示 weekly/monthly billing period 及请求限流的 `resetsAt` 倒计时。Server 已将 weekly、monthly、credits、on-demand、prepaid 和 spending-limit quota 投影到通用 Provider footer，因此不能为 Grok 复用 OpenAI 的 `/rate-limit-reset-credits/consume`、按钮或 Share 自动消费策略。

## Provider 与账号固定

一次 Share 请求按以下顺序解析执行身份：

1. 校验 Router ingress 签名，从 Share 身份解析唯一的 Codex Surface。
2. 编译后的 RuntimePlan 必须与已提交的 Provider revision、类型和账号身份代际一致。
3. 对 `codex_oauth` Driver，解析 Provider Bundle 明确绑定的账号。
4. 检查账号登录、cooldown、quota 和并发状态，并获取该账号的 in-flight lease。
5. 对即将过期的 token 执行同账号 refresh，再物化 Authorization、workspace 和 Codex CLI identity headers。

Share 不存在、没有 Codex binding、Surface 已禁用、绑定过期、账号需要重登、处于 cooldown、quota 耗尽或并发饱和时，请求直接失败。系统不会查询另一个 Codex Provider 或账号。账号中心是否选择 active account 不影响该判定。

models manifest、alpha search、Provider 网络测试、模型发现、Images、HTTP、SSE、WebSocket 和 WS 到 HTTP fallback 使用同一 Bundle 绑定账号规则。账号中心 quota refresh 可独立使用 active account；credential persistence degraded 时，需要 OAuth 凭据的出站操作在网络前返回 `503`。

`/v1/models?client_version=...` 的 Codex manifest 由 Router 签名 Share 选择绑定账号。私有真实验收会额外发送 `expectedShareId`、`expectedProviderId`；Server 在任何上游 manifest 请求前，将它们与签名 Share 和实际选中的 Provider 比较，不一致返回冲突。普通 Codex 客户端无需发送这两个可选的验收作用域参数；它们不会转发给 OpenAI，也不能替代 Router 签名。

`gpt_6_astra` 与 `ws_prewarm` 私有验收中的前置普通 `/v1/models?app=codex` 目录也携带同一对预期 Share/Provider 参数，并要求恰好一次目录请求。普通 `providerId` 查询不决定 Server 选择的 Provider；目录作用域与绑定账号 manifest 必须分别核对。公开 [OpenAI Docs 的 List models](https://developers.openai.com/api/reference/resources/models/methods/list) 只定义平台模型列表信息，不能代替此处的 Router Share 绑定或 ChatGPT 订阅账号真实 entitlement。

## Share 执行策略

OpenAI OAuth 的消耗策略保存在 Share，而不是账号池或全局调度器中。Bundle Share 和单 Provider Share 都可独立配置：

- `allowPersonalCredits`：正常 Codex 使用窗口耗尽时，仅当固定账号存在可用 personal credits 且未达到 overage limit，当前 Share 才继续可用。其他 Share 不继承该开关。
- `autoConsumeBankedReset`：当前 Share 的固定账号存在 fresh、workspace 精确匹配、`available`、`codex_rate_limits` 且带真实 credit id 的临期券时，才允许自动消费。
- `bankedResetExpiryLeadMinutes`：临期窗口为 10 到 10080 分钟，默认 60；候选按最早到期选择。
- `previousResponseCacheEnabled`：只为当前 Share 和签名用户展开可重放的工具上下文。

自动 Reset 在 quota 阻断判定前运行，但不会扫描账号。不可逆消费前会重读 Share revision/policy、Codex binding、RuntimePlan fingerprint、账号 identity generation、verified workspace 和候选 credit。手动与自动路径共用账号进程锁及 `<config-dir>/.codex-banked-reset-locks/` 文件锁；自动请求 ID 由 Share/runtime/workspace/credit 稳定派生，手动请求则在锁内只生成一次随机 ID，两者在 401 refresh 后都复用原 ID，成功后强制刷新同一账号 quota。任一重读不一致都停止消费，不尝试其他账号。

模型容量类 429 只为当前 Share 的 `(share, runtime fingerprint, lowercase model)` 写入五分钟 cooldown；明确 `usage_limit_reached` 或已耗尽的 Codex window 仍标记固定账号级 cooldown。模型 cooldown 不切模型，账号 cooldown 不换号，两者都不触发 Provider failover。

## Responses 出站协议

官方 OAuth 的 `POST /v1/responses/compact` 仍保留下游公开路由，但上游 transport 已统一为普通 `/responses`：Server 将 input 规范为数组，去重 direct input-level trigger，并把唯一的 `{"type":"compaction_trigger"}` 放在最后，同时强制 `stream=true`、`store=false` 并补齐 `reasoning.encrypted_content`。Server 消费完整上游 SSE 后向 compact 调用方返回一个 JSON response；`response.output_item.done` 可回补终态的空 output，failed、缺终态、超限、解析错误和断流都按协议失败。普通 `/responses` 自带 trigger 时只规范顺序，绝不再改道到 `/responses/compact`。非官方 Responses Provider 继续使用自身声明的 compact endpoint。

最终 HTTP sanitizer 只删除顶层精确 `type=response.create`，不会触碰 input/content/tool 中的嵌套 `type`。工具 schema walker 会递归删除 schema 内的 `type:null`，覆盖 `properties`、`items`、`$defs`/`definitions`、dependent schemas 和组合器，并同样处理 Responses Lite 的 `input[].type=additional_tools`；function 根 schema 缺 type 时补为 object。`collaboration.*` 保留工具在任何 sanitizer 前即跳过，保证声明原样透传。

Codex OAuth 的非 Lite 请求在最终顶层 `tools` 为空或缺失时删除 `parallel_tool_calls`；有非空顶层工具时保留客户端设置。Responses Lite 是独立例外：只要最终模型能力门控保留 Lite 信号，无论顶层工具是否存在、是否只有 `input[].additional_tools`，或图片工具清洗后是否为空，都显式发送 `parallel_tool_calls=false`，并设置 `reasoning.context=all_turns`。此规则在普通 Responses、Compact、原生 WebSocket 和 WS→HTTP fallback 的最终准备路径生效；Account extra header 不能覆盖代理管理的 Lite header。明确不支持 Lite 的最终模型保持非 Lite 清理规则，代理不注入 Lite body 约束，也不转发 Lite header/WS marker。

Responses Lite 请求信号在模型 policy 完成后，以最终映射模型的 manifest `use_responses_lite` 能力门控。明确不支持时同时删除 HTTP header 和 WS metadata marker，且不执行 Lite body mutation；明确支持时保留；未知模型保持兼容透传。内置快照中 `gpt-6-astra`、Sol/Terra/Luna 和 `codex-auto-review` 支持 Lite，5.5/5.4/5.4-mini/5.3 Codex Spark/5.2 不支持；实时 manifest 的明确值逐字段优先，且绑定 Account identity generation，内置项不代表当前账号 entitlement。

`gpt-6-astra` 在冷启动目录中声明 text/image、`max` reasoning、priority 与 Responses Lite 兼容能力。结构化输出的字符串 `minLength` / `maxLength` 只在最终模型为 Astra、最终传输为原生 WebSocket 且 Lite 已启用时保留；HTTP、WS→HTTP fallback、非 Lite 和其他模型继续删除这些约束。该例外不作用于工具参数 schema。

Codex 429 继续按证据决定作用域：`usage_limit_reached` 或已耗尽的 5h/7d 窗口冷却当前 Account；缺少账号额度证据的 model-capacity/模型限流只冷却 Share/runtime/model。`tokenswitch_codex_rate_limit_scope_total` 以有界标签记录作用域、原因、证据与 `gpt_6_astra|other` 模型族。当前没有证据证明 Astra 的 `usage_limit_reached` 是独立额度，因此不会改为模型级，也不接入已被参考项目回退的 Prism 旁路。

已有 `x-codex-turn-metadata` 和 body `client_metadata` 会在 HTTP、同账号 401 replay、原生 WebSocket、WS→HTTP fallback 与 Dedicated Images 的最终出站点统一清洗：workspace path 变为 account/auth-generation/workspace/runtime 分域的稳定占位符，remote URL 集合删除，非空 commit hash 变为稳定 40 位十六进制占位值。清洗幂等，不凭空新增客户端未携带的身份字段；malformed 或超过 32 KiB 的可选 turn metadata header 直接丢弃且不回显原文。

`x-codex-routing-hint` 是 Server 独占的可回滚 HTTP 行为。默认关闭；开启后只从最终 body 合成最终模型，已验证 `service_tier=priority` 时追加 `;tier=priority`。客户端值会被删除，Account extra header 同名值会被拒绝。WebSocket handshake 在首个 turn 最终模型未知且连接可复用，因此始终删除该 header，避免发送 stale hint。

## Previous Response 续传

OpenAI OAuth 上游最终会删除不支持的 `previous_response_id`。Share 显式开启续传缓存后，Server 会在最终 body 清洗前尝试展开本地上下文，并在成功 `response.completed` 后记录下一轮所需的工具项：

- namespace 为 Share id、规范化签名 principal、Provider id/revision、RuntimePlan fingerprint、Account id/进程内实例/身份与刷新代次、凭据摘要、verified workspace 和 response id；缺 principal 时禁用，不创建匿名共享空间。同 workspace 下更换账号或同代次直接变更凭据不会复用旧工具上下文；摘要不保留明文凭据。
- `previous_response_id` 是不透明身份，读取时保留客户端原文；缓存键只接受非空、长度至多 512 字节且无首尾空白的精确 ID，不把 `" resp"` 与 `"resp"` 合并。上游返回的 ID 也不裁剪后入库。带未配对 tool output 的无效/未命中 ID 仍在发网前按下述 `response_context_unavailable` 失败关闭。
- HTTP 在最终 OAuth Authorization 确定后复核作用域：已注入历史上下文而身份漂移时发网前返回 409；不依赖旧上下文的成功请求只在最终凭据作用域写入。WebSocket 每轮核对连接 Authorization 与当前账号，不一致时要求重连。
- 只缓存 tool call 和 tool call output，要求非空 `call_id` 并删除上游 server item `id`；message、reasoning、`encrypted_content`、image 和 web-search 内容都不缓存。
- 当前 input 已有同一 `(type, call_id)` 时不重复注入。普通 continuation 的 cache miss 保持原有清洗/转发行为；只有请求同时携带 `previous_response_id` 和当前未配对 tool output、因而确实依赖旧 call context 时，cache miss 才在下游提交前返回稳定 `409 invalid_request_error`，`code=response_context_unavailable`、`param=previous_response_id`。
- 工具 `call_id` 同样是不透明身份：只用裁剪结果判断是否全空，缓存、注入、判重和缺历史判断均保留原始字节；`" call-a "` 与 `"call-a"` 不合并。工具结果还须匹配对应调用类型，单有相同 ID 的另一种工具调用不构成可续链的配对。`tool_search_output` 与兼容的 `tool_search_call_output` 都只匹配 `tool_search_call`；带 `previous_response_id` 却缺历史调用时，两种结果均在 HTTP/WS 发网前按 409 失败关闭。
- HTTP 非流聚合、SSE、WebSocket 和 WS 到 HTTP fallback 共用该语义；只有 completed 写入，failed/incomplete/error 清空当前轮状态。
- TTL 为 10 分钟；单条最多 8 MiB、200 items，全进程最多 64 MiB、2000 条，并按最近最少使用淘汰。expired、按条目/字节淘汰和 oversized/item-limit 拒绝会留下最多 2 分钟、全进程最多 4000 个且带完整 scope 的 tombstone；Prometheus 同时发布 current/high-water entries/bytes、tombstone、hit/miss/expiry/eviction/rejection 和 required-context-unavailable 统计。

该缓存只弥补 ChatGPT OAuth `store=false` 下的工具续传，不保存完整对话，也不能跨 Share、用户、runtime、账号 workspace 或重绑后的 Provider 使用。

## HTTP、SSE 与 Images

- Responses/Chat 请求先执行 Codex body sanitizer、model capability 和官方 CLI identity contract。最终出站契约始终覆盖为 `store=false`，OpenAI OAuth Responses（包括 compact body-signal）上游始终使用 `stream=true`，不信任 Claude/Codex/Gemini 入站适配器或客户端传入的这两个字段。
- 客户端 `stream=true` 时继续得到协议转换后的 SSE；客户端 `stream=false` 时，Server 增量消费同一上游 SSE，在收到合法终止事件后聚合为单个 Responses JSON 文档。终止事件中的 usage 同时写入本地日志和 Router 同步；解析错误、缺终止事件、上游失败、超时或断流也各自写入一条终态日志并完成 Share/Provider outcome 收尾，不把“上游必须流”误报成“客户端请求了流”。
- FAST 完全由 Provider 的 `codexFastMode` 控制：客户端的 `service_tier`/`serviceTier` 不能开启或关闭它。推理等级仍由客户端选择，OpenAI `reasoning.effort`/`reasoning_effort`、Claude `output_config.effort`/`thinking.effort` 和 Gemini `generationConfig.thinkingConfig.thinkingLevel` 的显式值均记录为 requested effort，转换后的最终出站值记录为 effective effort；`low`、`medium`、`high`、`xhigh`、`max` 保持不变，仅把非 wire 别名 `ultra` 规范为 `max`。
- 首次 401 只允许对原账号强制 refresh 一次，再以同一 Provider、账号、workspace、session 和请求 body 重放。
- 第二次 401、429、403、5xx、网络错误或流内错误都不能切换 Provider/账号。
- `server_is_overloaded` / `slow_down` 是请求级容量降载，不是账号故障。HTTP SSE、下游非流聚合、Images 和 WS→HTTP fallback 在尚未向下游提交业务输出时，允许对同一 binding 做有界重试（最多再发两次，含短抖动，仍受总 retry 预算约束）。Share pin 禁止换号，但不禁止这条同账号重试。重试成功不得留下第一次失败的 Provider outcome；用尽后也不得因此写入账号 cooldown。
- 已向下游提交业务输出后绝不透明重放完整生成。此时把 `server_is_overloaded` / `slow_down` 改写为客户端可退避的 `server_error`，保留原始 message；`rate_limit_exceeded` 与 `invalid_request` 不改码、不走容量重试。
- `TOKENSWITCH_PROXY_SEMANTIC_GUARD_ENABLED=0` 时没有生命周期缓冲，无法静默重试，只做已写出帧的错误码改写。
- 启动期 `response.content_part.added` / `response.output_item.added` 只有在已知文本 part 真正为空时才按 Lifecycle 缓冲：`text` 为空且 `annotations`、`logprobs` 均缺失或为空数组；非空引用、logprobs 或未知 part 字段视为 Business。可缓冲的 message/reasoning/function_call/custom_tool_call 输出项本身也只接受各自已知的身份、状态及空内容字段；未知 item 字段或非字符串身份元数据视为 Business，立即关闭透明恢复窗口。正常空数组公告仍保留兼容；HTTP JSON/SSE、WebSocket 和 WS→HTTP fallback 复用同一分类器。官方 [Responses 类型参考](https://developers.openai.com/api/reference/resources/responses) 列出 `output_text.annotations`；这不证明私有 Codex 订阅实际会发该组合。
- Token 换票 / refresh / Device 流使用与推理同源的官方 `originator` + User-Agent，凭据面不发 `version` 头。推理面继续配对 `originator` / User-Agent / `version`。关闭 Codex 版本同步并长期停在内置 `0.144.1` 会提高被上游优先降载的概率。
- 非流式 `response.failed` 和 SSE semantic failure 会保留 OpenAI 错误语义；容量降载的改码是唯一例外。
- Responses Lite、custom/freeform tool、`tool_search`、usage 四桶和 `response.completed.output` 恢复使用同一执行身份：空 output 可按已完成项的索引顺序重建，索引缺失项另行追加；非空 output 保持终态字段权威，只用相同索引的 `response.output_item.done.item.id` 补缺失、`null` 或空白 ID，不覆盖已有 ID、工具参数和其他内容。HTTP SSE、下游非流聚合与 WebSocket 采用相同规则。
- 普通 Responses HTTP/SSE、下游非流聚合、Dedicated Images 和 WS→HTTP fallback 共用有界增量 transport decoder：支持任意 chunk 边界、LF/CRLF/单 CR、多行 `data` 与 EOF tail，业务载荷必须是 UTF-8 JSON object。只丢弃 comment、无 data 控制帧、精确 `ping`/`keepalive`、仅含对应 `type` 的 JSON liveness，以及 `type=keepalive` 且只额外含非负 `u64` 整数 `sequence_number` 的 JSON 心跳；SSE `event` 与 JSON `type` 必须匹配，重复顶层键不能伪装为心跳。HTML、普通文本、JSON scalar/array、冲突 liveness 和其他坏 payload 均 fail closed；无 `event` 的未知 JSON 不被当作心跳静默丢弃，而继续交给业务语义检查。下游 Responses SSE 被重编码为单行 JSON data 的 canonical event，并固定使用 `text/event-stream; charset=utf-8`、`no-store/no-transform`、`X-Accel-Buffering: no` 与 `nosniff`。
- `response.completed`、`response.failed` 和 `response.incomplete` 是 Responses 终态；`[DONE]` 与非标准 `response.done` 都不能单独证明成功。提交后协议故障使用合法 `response.failed` 帧和 `upstream_stream_protocol_error`，不再追加 `[DONE]`；usage 记录 `protocol_error`，而不是把坏 SSE 伪装成普通断流。
- Codex OAuth 普通 Responses 的 HTTP 与原生 WS 出站 `include` 只包含必需的 `reasoning.encrypted_content`，以及客户端在数组中显式请求时的 `web_search_call.action.sources`。其他或畸形值不会透传，重复项合并；不会仅因声明 `web_search` 工具就自动请求来源。该边界不改变独立 Images 和 compact 请求。
- 普通 HTTP Responses 上游 SSE 若先发 `error` 帧再发 `response.completed` 或 `response.incomplete`，流式语义检查以先到错误为失败终态，非流聚合也拒绝把该序列汇成正常 JSON；原错误码和消息保留用于内部失败分类，公开容量拒绝码仍按既有策略映射为 `server_error`。单独 `error` 后 EOF、`[DONE]` 或后续 `response.failed` 仍走既有失败路径；没有先到错误的正常 `response.incomplete` 保持未完成终态。这是本地冲突终态门禁，不推断厂商真实会发送该序列。
- `response.completed` 若显式携带 `response.status`，其值必须为 `completed`；`incomplete`、其他状态及非字符串值均为矛盾终态，在 JSON/SSE 语义提交前按协议错误拒绝。缺少 status 的既有兼容响应仍按完成事件处理；直接分类器也不会把显式矛盾状态判成成功。
- 同一已解码上游批次内，终态后最多接受一个可选 `[DONE]`；重复结束标记会在转发或非流聚合前判为协议错误，不把两个 `[DONE]` 都传给下游。流式转发在确认终态后主动结束并取消上游 body，因此此检查不宣称观察到随后才到达的批次，也不要求上游必须发送 `[DONE]`。官方 OpenAI Docs 的 [Responses streaming 指南](https://developers.openai.com/api/docs/guides/streaming-responses) 以 `response.completed` 作为成功完成事件；`[DONE]` 是此处的兼容性尾标记，不是成功依据。
- 同一已解码上游批次内，`response.completed` 等首个终态之后若又出现完成、失败、不完整或错误帧，流式检查和非流聚合均按本地协议错误失败；不会把先成功后失败的矛盾批次记为成功。普通后置 JSON 与单个可选 `[DONE]` 仍沿用既有处理。流式转发可能在首批终态后取消上游 body，因此此门槛只承诺已解码批次内的一致性，不声称能观察后续网络批次；离线反例也不能证明真实订阅账号权益。
- 首事件 timeout 是每次实际上游尝试从发送请求之前开始的一次绝对预算，HTTP headers、lifecycle 和 liveness 都不重置；首个业务/终态事件之后才切换到 business-idle 预算。OAuth refresh 属于请求准备，使用独立 30 秒有界 singleflight，不消耗首事件预算；原账号首次 401 强刷后重放时会为这次新尝试创建一份完整的新预算，但仍不得更换账号或 Provider。SSE 未完成事件和完整事件分别受 2 MiB 与 128 MiB 上限约束，Dedicated Images 继续使用自身更严格的累计上限。
- 普通文本 SSE 只在首个业务或终态事件已经提交后启动 `: keepalive`，默认 15 秒；首包前不发 comment。心跳有独立下游时钟，不推进上游 first-event/idle deadline，因而不会把真实上游静默伪装成健康流。`TOKENSWITCH_CODEX_RESPONSES_KEEPALIVE_MS=0` 可关闭，非零值限制为 5 到 60 秒。
- `TOKENSWITCH_CODEX_RESPONSES_SSE_NORMALIZER_ENABLED=0` 仅用于事故回滚，默认必须开启。`TOKENSWITCH_OUTBOUND_HTTP2_KEEPALIVE_ENABLED=1` 可实验性启用活动 HTTP/2 连接的协议级 PING，默认关闭；interval/timeout 默认 45/20 秒并分别限制为 10..300 秒与 5..60 秒。它不替代 Responses 业务首事件、idle 和 terminal 判定。
- Images generation/edit 使用固定 Codex bridge、身份头和 body 上限；401 重放后仍返回原始上游错误 body，不用另一个账号掩盖错误。
- models manifest 与 alpha search 只访问固定 ChatGPT Codex endpoint，并采用同账号一次 401 refresh 边界。

下游流式请求先创建 `usageState=pending` 的日志；终止后更新为 `observed`、`missing`、`parse_error` 或 `interrupted`，并递增 `usageRevision`。下游非流但上游被强制为 SSE 的请求直接创建一条同语义的终态日志。显式观测到的全零 usage 仍是 `observed`，与未收到 usage 严格区分。Router 只接受同一 `requestId` 的相同或更高 revision，避免迟到的 pending 覆盖终态。

### Responses 兼容与诊断边界

- 工具和 response-format schema 的清洗只发生在 schema-aware 节点。活动 `\p{}`、`\P{}` 与 octal NUL `\0` pattern 会被删除；偶数反斜线、文本 `\u005c0`、合法 `\x00`、description/default/enum 中的同名内容原样保留。`/text/format/schema` 与 `/text/format/json_schema/schema` 共用同一有界归一化：composition branch 只裁剪不可见的 required key，纯 object 在完全没有字段来源时才删除 orphan required，`$ref`/`$dynamicRef` 节点保持 opaque。
- Codex OAuth 最终 sanitizer 只删除 `input[*]` item 顶层的 `internal_chat_message_metadata_passthrough`、`author`、`recipient`、`prompt_cache_breakpoint`，以及协议定义的 `content[*]`/`output[*]` part 上的 `prompt_cache_breakpoint`。普通嵌套 JSON、文本、arguments、字符串 output、顺序和顶层非 input 数据不会递归改写；Responses、Compact、WebSocket 与 WS→HTTP fallback 使用同一规则。
- SSE framing 同时校验 declared `event` 与 JSON payload `type`。标准客户端只接收公开 Responses 事件闭集；通过官方 Codex identity 识别的原生客户端也只额外接收 `codex.response.metadata`。`responsesapi.*`、`codex.rate_limits`、其他私有/未知 `codex.*` 与任一名字不一致的伪装帧均被过滤，公开 error/terminal 仍保留。
- Responses→Chat 的连续工具轮只复用最近一次真实 reasoning；新 reasoning 会替换缓存，user/system 边界会清空。没有真实内容时不添加字段，绝不生成 `[reasoning unavailable]` 占位文本。
- JSON、SSE、WebSocket 和 WS→HTTP fallback 会有界记录上游自报 model、来源、与实发 model 的 mismatch，以及首帧/终态冲突。终态声明优先；WebSocket 只有真实终态才提交，断流和取消不提交中间观察。字段只写本地 UsageLog/Web API，不覆盖 `actualModel`，不改变响应、路由、计费、retry/fallback，也不扩展 Router Share usage payload。

上述行为对应 CX-N5～CX-N12，状态均为 `fixture_verified`。它们只证明本地协议和诊断守恒，不证明模型 entitlement、生产 WebSocket 性能或真实上游对 schema/steering 的长期接受性。

### Images 兼容与资源边界

Codex OAuth 图片入口覆盖 Share URL 下的 `POST /v1/images/generations`、`POST /images/generations`、`POST /v1/images/edits` 和 `POST /images/edits`。Provider 的 `codexImageTransport` 在发送前固定本次传输：默认 `responses` 将请求转换成同一绑定账号的 Responses `image_generation` tool 调用；显式 `images` 是实验性专用 Images 直连，访问同一 Codex origin 下的 `/images/generations` 或 `/images/edits`。两种方式均发送 `stream=true`、`response_format=b64_json`（专用 Images）和唯一的 `Accept: text/event-stream`。Responses 成功 body 必须为 SSE；直连另接受完整 Images JSON，按实际线格式增量解析，不依据 `Content-Type` 猜测成功。下游 generation/edit 仍分别回放为 `image_generation.*` / `image_edit.*` 或 Images JSON。`n` 当前只接受 `1`。

- Responses 文本驱动默认 **`gpt-6.2-sol`**；`codexImageResponsesModel` 可为透传模式配置独立文本驱动，留空恢复默认。已有显式 single-model 策略优先，图片内联继续处理策略执行后的请求体；实发模型、额度准入和 `actualModel` 始终一致，`requestedModel` 保留图像模型及尺寸别名。
- 专用 Images 的顶层 `model` 是图像模型，普通文本 single-model 映射不改写该字段；它没有文本驱动，`actualModelSource=codex_images_direct`。切换传输不迁移文本模型设置。
- 未显式指定时不再注入 `reasoning.effort=medium`。Responses 的显式 effort 经过最终模型策略校验；专用 Images 明确拒绝 reasoning effort。Dedicated Images 请求不携带 Responses Lite header。
- Responses 文本驱动复用绑定账号、身份代次和客户端版本隔离的实时 manifest。新鲜目录明确缺失模型（含有效空目录）会在生成前拒绝；未加载、加载失败和过期目录保持 unknown，不从静态能力快照推断账号权益。图片输入能力也不代表图片生成权限。
- 上游明确拒绝当前文本驱动时，日志标记 `image_text_model_unavailable`，保留原始 HTTP 错误 body；该错误不计整个 Provider 失败或图片模型不可用。不引入模型、传输或账号 fallback；首次 401 仍仅刷新原绑定账号一次。
- 直连的 JSON/SSE、图片输入/输出校验、终态/EOF、心跳、URL capability、usage 和取消共用现有生命周期。partial 不计完成图片，completed/data 的输出数量是实际资源证据；原生直连不预留文本驱动费用。2.5 型号原有独立 live gate 保持，新增可识别型号不会自动获得权益。

参考协议证据是 CLIProxyAPI `38fe92950` 的专用 Images 路径和 codex2api `8ecd1860` 的独立文本驱动及参数处理；本地回环验证不代表真实账号、Cloudflare 或定价验收。默认驱动改为 6.2-sol 是本项目的明确配置选择，两个传输的真实生图验收均保持 `live_pending`。

- 输入模型只接受 `gpt-image-*`；`gpt-image-2-2k` 和 `gpt-image-2-4k` 会规范化为 `gpt-image-2` 及对应方向尺寸。
- `response_format` 支持 `b64_json` 和 `url`；同时校验 `size`、`quality`、`background`、`output_format`、`moderation`、`input_fidelity`、`output_compression`、`partial_images` 和 `stream` 的类型、范围及组合关系。
- edit 支持 JSON image URL/data URI 和 multipart `image`/`image[]`/`mask`。每张输入图最多 20 MiB、所有输入图和 mask 合计最多 32 MiB、input image 最多 16 张、mask 最多 1 张；MIME 必须与 PNG/JPEG/GIF/WebP/BMP/AVIF 签名一致。为容纳 32 MiB 图片经 base64 后的膨胀和 multipart 元数据，Codex Images HTTP decoded envelope 上限为 48 MiB；图片解码后的聚合上限仍为 32 MiB。共享 Images 路由上的 Grok media wire/decoded body 继续限制为 32 MiB。
- 远程图片只允许 HTTP(S)，逐次校验 redirect、DNS 全部解析结果和最终 MIME/signature，阻止私网、loopback、保留地址、协议降级与 DNS rebinding，并使用 10 秒单图、30 秒批次和 4 路并发上限。
- 单张解码后输出最多 48 MiB，Codex Images 成功流累计最多 72 MiB，以容纳 48 MiB 图片的 base64 膨胀和 SSE/JSON 元数据。输出必须是合法 base64，且实际 PNG/JPEG/WebP 签名必须与上游声明格式一致；能识别的图片会记录实际宽高，无法识别尺寸时仍保留上游 size 元数据。

下游 `stream=true` 会立即发送 `: connected`，空闲期间每 15 秒发送 `: keepalive`；partial、completed 和 error 按 Images SSE 事件输出。`stream=false` 仍保持一个合法 JSON 文档：先发送 JSON 合法空白，并每 15 秒发送空白心跳，最终再写入 JSON 对象。这样 Cloudflare 可以持续看到源站字节，而 Server 不需要把整个生成结果缓冲到内存后才响应。

首个有效上游事件使用 `STREAM_FIRST_BYTE_TIMEOUT_MS`，之后使用 `STREAM_IDLE_TIMEOUT_MS`。`response.failed`、`response.incomplete`、cancel/error 事件、缺失终止事件的 EOF、超限、网络错误和超时都不会记为 Provider 成功。客户端中断会记为 HTTP `499`/`client_cancelled`，并在 usage 与 Share 终态记账完成后归还账号与 Share in-flight lease。`TOKENSWITCH_PROXY_SEMANTIC_GUARD_ENABLED=0` 只回滚普通 Responses 的语义提交门禁，不关闭图片传输的最小 lifecycle/terminal 检查。

由于首个空白或 SSE comment 已提交 HTTP headers，后续流内失败不能再把 wire status 从 `200` 改成 `502/504`：stream 模式返回 `event: error`，JSON 模式返回标准 error JSON；本地 usage log 的 `statusCode`、`streamStatus` 和 `errorMessage` 记录真实终态。调用方不能只看初始 HTTP 200 判断图片成功，必须消费完整 Body 并验证 completed/data 或 error。

### `response_format=url`

URL 模式不会返回伪造或上游私有 URL。Server 将解码后的图片放入持久化 capability store，并返回同源 `/v1/images/files/<256-bit-token>`：

- token 具有 256-bit 随机熵并只标识短期文件能力；GET/HEAD 仍必须经同一 Router Share ingress，token 不能绕过 Router 鉴权。
- TTL 为 1 小时，最多 128 项、合计 256 MiB；达到上限会淘汰最旧项。默认目录是 `<config-dir>/image-capabilities`，也可用 `TOKENSWITCH_IMAGE_STORE_DIR` 指定绝对路径或相对 config dir 的路径。过期、孤立、元数据损坏、长度或 SHA-256 不匹配的条目会在启动、读写或命中校验时清理。
- payload 先以 `0600` 数据文件原子落盘，随后才提交带长度、MIME、SHA-256 和过期时间的元数据；所有读写通过同一锁文件串行化。因此同一目录中的 URL 可跨进程重启继续使用，也可由挂载该目录的其他副本读取。
- 多副本共享目录必须支持跨进程 advisory file lock、同一文件系统内的 atomic rename 和目录同步，并让所有副本以兼容的文件权限访问。无法满足这些条件时，每个副本使用独立 store，并对生成请求及后续 GET/HEAD 配置粘性回源。
- 下载响应带 `private, no-store`、`nosniff`、准确 Content-Type/Length，不应被 Cloudflare Cache、浏览器或下游代理持久化。
- GET 在读取 payload 前向进程父预算准入；分配大小取已校验 metadata 长度，并核对文件长度、读取末端和 SHA-256。返回 Bytes 的最后一个 clone/slice 释放才归还 payload owner。HEAD 也完整验证 SHA，但只使用最多 64 KiB 的可复用 buffer，返回原始 Content-Length 与空 body。容量拒绝返回本地 503，不删除仍有效的文件；256 MiB 是磁盘总量上限，不是进程内存阈值。
- public origin 固定使用 Router 签名 ingress context 中的 Share host，并生成 HTTPS URL；普通 Host、forwarded header 和环境变量都不能改写它。

### Cloudflare Proxy

Capability URL 的 host 来自 Router 签名 context，不依赖 Worker 转发时的源站 Host。Worker 必须把上游 Body 当作 `ReadableStream` 原样返回，例如 `new Response(upstream.body, { status, headers })`；不能调用 `.text()`、`.json()`、`.arrayBuffer()`，也不能先聚合完整响应。还必须：

- 透传或正确生成公开 Host、`CF-Visitor`/`X-Forwarded-Proto`，不要覆盖 Server 的 `Cache-Control: no-store` 和 `X-Accel-Buffering: no`。
- 对 Images SSE/JSON 关闭 Worker 自定义缓冲、响应重写和 cache；允许至少每 15 秒一个很小的 chunk 立即流向客户端。
- `/v1/images/files/<token>` 的 GET/HEAD 必须继续经过同一个 Router Share URL 并携带 Router 用户令牌；Router 为其生成签名 Share ingress 后才可到达共享同一 `TOKENSWITCH_IMAGE_STORE_DIR` 的任一 Server 副本。副本没有共享目录时才要求回到生成实例，不要缓存 capability 响应。
- 确认 WAF、请求体和上传规则允许 Codex Images 的 48 MiB HTTP envelope（解码图片聚合仍为 32 MiB）；真实验证首块、15 秒以上生成、URL 下载和客户端取消。

Cloudflare 524 是否消失、Worker 是否实际 flush 小 chunk、订阅账号是否拥有 image entitlement，仍是外部部署/真实 OAuth gate，离线测试不能替代。

`/metrics` 暴露 capability insert/hit/miss/expiry/corruption/eviction、当前条目与字节数，以及 Responses/Images/Grok 图片传输的首字节、心跳次数和最大静默时间。共享目录下的 size gauge 是各进程最近一次扫描到的 store 快照，不是跨副本聚合值。

## WebSocket 与 HTTP Fallback

Codex Responses WebSocket 会有界保留闲置的上游物理 WS，供后续下游连接复用；这是连接缓存，与供应商账号池无关。默认最多 64 条、闲置 5 分钟、寿命 55 分钟；`TOKENSWITCH_CODEX_WS_CACHE_MAX_CONNECTIONS=0` 禁止留存。

R6 的缓存身份由最终握手快照生成：完成账号覆盖、客户端协商合并、metadata 清洗和 routing hint 移除后，再按进程、Provider/runtime、Share/已认证用户、session、endpoint、凭据/workspace/CLI 身份及协商值隔离。Header 名与顺序归一化；beta、turn-state、timing-metrics、attestation、响应裁剪参与协商身份，逐轮 `x-client-request-id` 与 `x-codex-turn-metadata` 不导致连接碎片。正常建连、目标重建和同账号 401 刷新共用此边界。

每个缓存 socket 仅保留至多 32 个成功 response ID 的 SHA-256 摘要。客户端引用仍在缓存中的同作用域 ID，但更改协商条件时，在上下文注入和生成提交前返回 `409 response_context_unavailable`，保留原连接；过期、已淘汰或未知 ID 不因本机制获得远程续接能力。原有 `previous_response_id` 清理与可选本地工具上下文策略继续适用。

仅 managed Codex Responses 生成支持 `X-Codex-Exclude` 的受限集合 `tools`、`usage.attribution`：合并多值、去空白/重复并输出固定顺序；空白等同省略，总大小最多 1 KiB；未知项和 `usage` 等宽裁剪在发包前拒绝。HTTP、WS、同账号重建和 WS→HTTP 共用规范值，根 usage 的 token 与本地计量仍保留。账号 extra headers 不可覆盖此协商；models/search 与普通 OpenAI-compatible Provider 不接入该头。R6 当前回归与 review 状态见增强总账 §24.2，所有真实厂商接受性仍为 `live_pending`。

- 同一下游连接中的每个 `response.create` 串行执行。
- connect/timeout、握手 5xx、stale cached socket，以及成功发送 `response.create` 前的 send 错误可以回退到 HTTP/SSE。
- `response.create` 一旦成功发送，上游 read/close/首事件超时（包括 close 1009）都只终止当前生命周期，不进行 transport fallback；握手 400/401/403/429 和 idle timeout 同样不回退。
- fallback 复用原 `ProviderExecution`、账号、workspace、session、request body 和 in-flight lease，不重新进入 Router。
- 首次握手/HTTP 401 只强刷原账号一次；不会借 fallback 获得额外的 refresh 或 Provider failover 次数。
- `response.create` 一旦成功发送到上游，后续失败只终止当前 lifecycle，不重放整个请求。
- 一个上游写入尚未完成时，writer actor 使用容量 8 的有界队列，只接受顶层 `type=response.steer`，或带非空且至多 512 bytes 的 `response_id`、精确 `mode=discard_partial_items` 的 `type=response.interrupt` Text/Binary 帧（中断还须匹配当前物理连接和活动 response），并保持原始 wire bytes；控制帧计入同一请求内存预算。队列满、第二个 `response.create`、嵌套伪装及 Grok/其他 Provider 数据帧仍按原有规则拒绝，不阻塞 WebSocket Ping/Pong 或下游取消。
- 原生中断只发送到同一物理连接、精确活动 response；重复请求不再次发网，同连接已结束 ID 的迟到请求幂等忽略，未知/错 ID 或非法 mode 只返回不回显请求 ID 的本地错误。已结束 ID 最多 32 条且不跨连接。
- 原生 `response.interrupt.accepted/failed` 是控制结果，保留上游原始 ACK 内容；`failed.error` 不能改记为生成失败，ACK 也不计首 token、生成终态或 idle 进展。未请求、重复、错 ID/连接的 ACK 不交给其他轮次；真实生成错误仍独立终止生成。
- 中断排队后最多等待真实 ACK 30 秒。生成终态先到仍等待 ACK，并拒绝下一轮 create；ACK 到齐前的连接不能回池。ACK 缺失返回本地 `response.interrupt.failed/error.code=interrupt_acknowledgement_missing`（`error.source=proxy`）并丢弃连接，不重连、不重放。已结束的生成不再制造第二个终态或 usage。
- HTTP fallback 的发送/退避阶段收到中断时保持本地拒绝；SSE 读取阶段只有精确匹配的有效中断才收到本地 `response.interrupt.failed/error.code=interrupt_not_supported`（`error.source=proxy`），原生成继续。HTTP 无法确认厂商停止或履行 `discard_partial_items`，因此不伪造 accepted/incomplete，不丢弃部分 output。实际关闭客户端连接仍走现有取消和 usage 路径。
- 精确闭集及形状的 `response.metadata`、`codex.response.metadata`、`codex.rate_limits`、`rate_limits.updated` 独立于业务内容：不推进首 token、业务提交或 first/idle deadline；活动响应前置帧仍有界缓冲，空闲期迟到 metadata 不交给下一轮。未知类型/字段保留原有保守业务语义，错误优先。账户额度观察与本次 token 用量仍是不同入口；R4-CX-02 的方言和异步发布合同见下文。
- SSE 可见集合没有扩大：普通客户端仍过滤私有 metadata，native Codex SSE 的额外允许项仍只有 `codex.response.metadata`；SSE event 名和 payload.type 冲突继续拒绝。metadata 不计首内容并不撤销已发出 create 的 transport 提交。
- 上游 Text/Binary 业务帧必须是顶层 JSON object；坏 JSON、scalar 和 array 都按协议错误终止，即使 `TOKENSWITCH_PROXY_SEMANTIC_GUARD_ENABLED=0` 也不会绕过这项 transport 校验。WebSocket Ping/Pong/Close 控制帧仍按协议独立处理。
- `codexWebsocketEnabled=false` 可关闭 WS，但不影响 POST Responses HTTP/SSE。

## Context Overflow 自动压缩

`TOKENSWITCH_CODEX_OVERFLOW_AUTO_COMPACT=1` 可启用保守的 context overflow 恢复，默认关闭。它只作用于 Codex OAuth 的 HTTP Responses、Chat 和 Responses SSE，不作用于其他 Driver，也不替代显式 `/responses/compact`。

当首次响应为 HTTP 400，或在任何业务输出提交前出现 `response.failed` 且错误为 `context_length_exceeded` 时：

1. 保留第一个 system/developer item 和最近约 200 KiB 的上下文。
2. 最多把较早的 512 KiB 文本送到同一 Provider、同一账号做低 reasoning 摘要；单 item 文本最多取 8 KiB。
3. 用摘要替换早期上下文并修复 orphan tool call/output；摘要失败时改用明确的省略标记。
4. 使用原 URL、鉴权、workspace、session、模型和 `ProviderExecution` 重试原请求一次。

自动压缩至少要求 4 个 input items，摘要超时为 120 秒。最新单个 input item 超过约 200 KiB 时保守跳过，因为只压缩旧上下文通常无法恢复该请求。一次顶层请求最多压缩一次，内部摘要不会递归触发 compact，也不会调用顶层 Router。已经提交业务输出的 SSE 不压缩、不回放。

WebSocket 生命周期及其 HTTP fallback 不在自动压缩范围内：握手或传输错误仍按上一节的 transport fallback 规则处理，但上游接受 `response.create` 后的语义失败不会自动 compact 或重放。需要自动恢复时应使用 POST Responses/Chat 或 Responses SSE；也可由客户端显式调用 `/responses/compact`。

内部摘要是一次真实模型调用，其 usage 单独记录为 `dataSource=codex_overflow_compact_summary`；最终重试继续记录原请求 usage。运维应把该额外 token 消耗纳入容量和审计评估。

### GPT Image 2.5 quota/cache evidence gate

`gpt-image-2.5`、`gpt-image-2.5-flare` 与 `gpt-image-2.5-sunburst` 必须分别取得真实绑定账号的 generation、multipart edit、Responses SSE/JSON、model normalization、size/quality、usage、error 和 quota/cooldown 脱敏 receipt。`scripts/smoke/codex-real-receipt.mjs` 将它们固定为三个独立 operation，并绑定 target commit、Account generation、Provider、Share revision 与 exact model；每份 receipt 还必须证明 capability 重启、多副本共享目录、Cloudflare flush、零 model fallback 和零 post-commit replay。当前三者均为 `live_pending` 且 receipt 为 `null`，不会进入 registry、模型目录或 UI，Dedicated Images 在发网前明确拒绝；任一基础模型成功也不能外推另外两个 variant 的 entitlement。

在三个 variant 尚未逐项通过前，不实施 2.5 专属 quota refresh、缓存或性能路径。未来评估仍必须保持 prompt/图片不进入日志或 receipt，只保存计数、大小、格式和脱敏错误；现有单图 48 MiB、累计 72 MiB 输出上限与持久化 capability store 继续作为通用资源边界，不能被外部项目的商业计价逻辑改写。

### WS prewarm evidence gate

当前不创建或合成 WS prewarm lifecycle。`ws_prewarm` receipt 必须同时证明上游接受该生命周期、至少五个 benchmark sample 的 cold/prewarmed P50 TTFB 实际收益、同 session 两轮只建立一个上游连接，以及固定 Provider/Account 的严格恢复边界，才可进入后续启用评审。届时 pool key 至少包含 Provider、Account、auth/token generation、runtime、model/feature profile；取消、credential generation 或 runtime 漂移必须销毁连接。现有 WS→HTTP 恢复继续只发生在 `response.create` 成功发送前，共用总 attempt budget；发送后禁止重放。fixture 最多产生 `contract_verified/live_pending`，不能替代真实 upstream receipt 或基准。

`scripts/smoke/codex-images-real.mjs` 仍可用于显式付费的人工诊断，但输出固定为 `probe_only/live_pending`，失败输出不包含 prompt、token 或原始 upstream body，且不能提升上述四个 operation。

## OAuth 刷新与持久化

OAuth refresh 在账号单飞锁内完成，并在发布新 token 前持久化完整候选 `accounts.json`。如果旋转 token 已到达提交点但 durable write 失败，Server 保留内存中的新 token、进入 credential persistence degraded，并后台指数退避重试。

- `/ready` 在 degraded 时返回 `503`。
- 新 Codex OAuth 数据面、quota、models、alpha search 和 Provider test 不再出站。
- 旧的成功重试不能清除更新一代持久化失败。
- `refresh_token_reused` 立即隔离账号；不会通过切换账号继续请求。

五项私有 receipt 的 `recordedAt` 都必须在最终接受时仍处于 24 小时窗口（未来时钟偏差最多五分钟）。validator 在内容校验时和末次 Account/Provider/Share 绑定复核后各检查一次；复核期间过期即拒绝该 operation。此规则不自动开启 Images 或 WS prewarm，也不改变生产 Codex wire 或 receipt schema v1/revision 1；末次快照不是跨 API 原子事务。

五项 validator 还按 Server 的真实 Share 投影校验控制面绑定：`bindings` 已包含 `share.app` 主条目，Codex App 必须在原始数组中恰好一条精确匹配所选 Provider；主字段也必须与其对应的唯一条目一致，Share 须明确 `enabled=true/status=active`。重复、冲突或停用时，在模型目录或 Account manifest 请求前失败关闭。此检查只收紧私有验收证据，不改变生产 Share 选择，也不使多次控制面读取成为原子快照。

五项 validator 还要求控制面按真实 `ProviderView` 明确提供顶层 `revision` 与 runtime `providerRevision`，两者均为非负安全整数且相等；Share `configRevision` 也必须明确为非负安全整数，runtime `runtimeFingerprint` 必须是非空白字符串。旧 mock 的虚构顶层 `providerRevision`、缺失或冲突的真实两份 revision 不能补齐 scope 或 Provider binding digest。Astra、三个 Image 2.5 变体与 WS prewarm 的缺 revision、空白 fingerprint 和旧式字段反例均在模型目录或 Account manifest 发网前脱敏拒绝。该门槛只提高证据作用域完整性，不改变生产 wire、receipt schema v1/revision 1，亦不把离线 fixture 提升为真实账号接受性。

`gpt_6_astra` 与 `ws_prewarm` 的私有验收在末次 Account/Provider/Share 复核后，还会通过同一签名 Share 和预期 Provider 栅栏重读普通 Codex 目录及绑定账号 manifest。两次完整目录 `data` 的所有模型 id、manifest `models` 的所有 slug 均须为非空字符串、无首尾空白且各自唯一，所选模型在两份列表中也须恰好一次；目录与 manifest 分别按 id/slug 确定性排序后比较完整摘要。模型增删或能力字段变化会拒绝接受，单纯行顺序变化不会。现有 schema-v1 receipt 不含这两份摘要，因此此门槛只证明一次验收期间的稳定性，不是跨 API 原子快照或真实账号权益证明。三个 Image 2.5 operation 不走这条模型/WS 门槛，仍需各自独立真实 receipt。

私有 receipt 在任何控制面请求前，从同一只读描述符限量读取。读取前后还比较设备号、inode、链接数、大小、权限以及纳秒级 mtime/ctime；同 inode 等长原位改写若改变这些元数据，也会脱敏拒绝。此门槛不能证明恶意元数据复原下的原子文件快照，亦不能替代真实账号的厂商接受性证据。

最终接受前还会重新解析配置的 receipt 路径，并将当前文件的设备号、inode、链接数、大小、权限及纳秒级 mtime/ctime 与读取后的指纹比较。控制面校验期间若换成另一文件，或原文件被等长原位改写并留下元数据变化，验收失败关闭。末次检查不是跨 API 和文件系统的原子事务；恶意元数据复原及检查后的变化仍需依赖私有文件位置与运行环境防护。

末次复核还会经 `O_NOFOLLOW` 只读描述符重读至多 1 MiB 的完整 receipt 原始字节与 EOF，并与最初验收的字节逐一比较；读前、读后以及配置路径的文件身份继续核对。Astra、三个 Image 2.5 变体与 WS prewarm 五项对抗 fixture 在控制面请求期间等长改写文件、让末次元数据读取返回旧值时，旧流程会错误接受，现在全部脱敏拒绝。元数据伪装只证明不能用元数据代替内容比较，不代表普通用户能恢复真实 `ctime`；末次检查后的并发变化、跨 API 原子性以及真实上游接受性仍不由此保证。

## 验收清单

- 0/1/2 个 Codex OAuth 账号分别得到 `unconfigured`、自动 `ready`、`needs_selection`，这些状态只约束账号中心操作。
- `needs_selection` 不阻断具有完整账号绑定的 Share 数据面。
- 选择账号中心目标后，Provider、Share、revision 和 RuntimePlan 均保持不变；进程重启后账号中心选择保持。
- Share 只使用其 Bundle 的绑定账号；并发饱和、cooldown、quota 耗尽及第二次 401 时其他 Provider/账号上游请求数为零。
- HTTP、SSE、Images、WS 握手和 WS 到 HTTP fallback 的首次 401 都只刷新同一账号一次。
- Claude/Codex/Gemini 经 OpenAI OAuth 转出的普通 Responses 最终出站均为 `store=false`、`stream=true`；客户端非流请求得到单个 JSON，成功终止 SSE usage 记录为 `observed` 而不是零值占位，失败聚合则按 `missing`、`parse_error` 或 `interrupted` 记录并保留已明确观测到的 usage。
- Router 收到 pending 后可由更高 `usageRevision` 的终态覆盖；低 revision 重放不能回退状态，显式 observed zero 与 missing/parse error/interrupted 在 API 和 UI 中保持可区分。
- WS 只在 `response.create` 成功发送前 transport fallback；发送后的 read/close/首事件超时不重放。
- overflow compact 默认关闭；开启后仅 HTTP Responses/Chat 和 Responses SSE 重试一次，摘要 usage 独立记录，摘要失败使用省略标记，超大最新 item 与 WebSocket lifecycle 不重放。
- credential persistence degraded 时 `/ready` 为 503 且所有 Codex OAuth credentialed surface 零上游请求。
- Referral eligibility/send/tracking 固定 Provider revision、账号和 workspace；reward 数量来自实时 eligibility，首次 401 只刷新该账号，Cloudflare challenge 不误报成无资格。
- Personal credits、自动 Reset、模型 cooldown 和 previous-response cache 分别按 Share/runtime 执行；切换 Share、用户、workspace、账号代际或 Provider revision 后不得命中旧状态。
- 自动 Reset 的同一候选在并发请求、进程重启锁竞争和 401 重试下只使用同一幂等 ID，其他账号上游请求数为零。
- SSE/WS 续传只保留 tool call/call output，failed/incomplete 不写入，缺签名 principal 时始终 cache miss。

真实 OAuth、compact body-signal、Lite capability、routing hint、订阅权限、图片能力和长连接生产可用性仍需要按 [`real-acceptance-runbook.md`](../acceptance/real-acceptance-runbook.md) 使用专用测试账号取证；当前没有可用真实 OAuth 凭据时统一标记为 `live_pending`，离线测试不能替代真实上游验收。

## Responses 检查器失败状态（2026-10-10）

本地 Responses SSE 检查器一旦在 `push` 或 `finish` 拒绝协议、容量或缺失终态错误，后续调用不能将同一条流恢复为成功，已记录的成功终态也不再对外可见。首次错误保留原有分类，后续错误使用固定本地文字；正常 `response.completed`、失败/不完整终态和可选唯一 `[DONE]` 的处理不变。此规则不修改 Codex OAuth 出站 wire，也不能替代五项真实 operation receipt。

## WebSocket 降级 HTTP 后的中断（R4，2026-10-27）

此前按匹配 ID 在本地停止读取并合成 `response.incomplete`，不能证明上游接受中断，也不能保证已完成/部分 item、previous-response 和最终 usage 的一致性。R4 改为上述明确 unsupported 合同，保留已输出数据并继续当前生成。若真实生成 error 已先到达，后续有效匹配中断仍先收口该真实 `response.failed`；不能把它改记为客户端取消或控制成功。

当前工作树的 metadata/control 分类与中断状态是本仓离线协议修复。phase 采用下述标准文本降级合同；独立缓存及下述临时工作集已接入父预算；统一性能里程碑及回退 WS 写入观测已实现，实际 Server 小样本已通过，正式测量与本类 review 仍在进行；五项真实 operation receipt 保持 `live_pending`。参考源码和 loopback 测试不证明厂商接受性，也不证明当前工作树具有 implementation commit。

## 非目标

- 不实现多账号池、轮询、权重、session affinity 选账号或按负载选择账号。
- 不实现 quota spillover、cooldown 换号、401 换号或跨 Provider 自动故障转移。
- 不允许用 Provider endpoint override、环境变量或请求 header 改写 OAuth/JWKS/ChatGPT 生产 trust boundary。
- 不保证上游账号自身的订阅、风控、地域和模型 entitlement。


## 被动额度观察与进程父预算（R4，2026-10-27）

`rate_limits.primary/secondary`（`window_minutes`）及旧 `rate_limit.primary_window/secondary_window`（`limit_window_seconds`）映射为同一稀疏快照；`response.metadata` / `codex.response.metadata` 只采用额度头白名单。绝对 reset 优先于相对值，乘法、加法和窗口边界均检查；无效/溢出值不成为期限。每个显式 bucket selector 都必须是默认 `codex`，额外 metered/Spark bucket 和混合方言不覆盖主窗口。missing 不变成零，显式 `0`、`false` 保留；credits 只有同时存在两个合法布尔标志才更新，未提供 balance 时保留旧值。每字段按观察时间合并，时间相同的冲突保留先前值，重复帧幂等。

HTTP 和 WS 入口提取有界快照后立即返回；最多 64 个排队身份，每项向进程父预算保守预留 8 KiB，100ms 合并批次，数据库失败最多尝试三次。队列满、预算拒绝、关闭观察或持久化失败不影响当前生成，也不请求额外生成/刷新/试号；既有权威 quota 查询负责恢复。`TOKENSWITCH_CODEX_QUOTA_OBSERVER=0` 可关闭新入口；该环境项在 ServerState 加载时固定，更改需重启。队列不保留原始帧、请求、credentials 或 routing headers。

发布由 state 域方法完成，核对 Provider revision/绑定、账号 incarnation、auth/token generation 及权威查询时间；旧 token、删除重建账号及乱序字段不能污染新快照。`Account.codexPassiveQuota` 是带时间的被动观察，不修改本次 token 统计、权威 quota 查询结果或账号 cooldown。只有经过审核的 weekly duration/reset 才进入既有 quota-cycle 观察，仍有精确身份和 token 栅栏；不能把 metadata 当成新的 Share 消耗。重启保留已持久化快照，不恢复进行中的队列；过期观察不能作为新周期的 fresh 证据。

现有 request reservations 共用进程父账本，默认 `TOKENSWITCH_PROCESS_MEMORY_BUDGET_MB=0` 仅观测，可按部署测量配置硬上限。父预算不足时子预算不增加，当前请求保持 sticky exhausted；缩容和 RAII 释放不受阈值下降或 exhaustion 阻挡，Bytes 的共享 owner 只记一次。指标 `tokenswitch_process_resident_memory_*` 是逻辑保留字节及 owners/rejections，不代表 RSS，配置、运行库内存和尚未接入的独立缓存不在这个口径内。各 Provider 的缓存归属和容量验收仍需逐类 review。

Codex 独立缓存也使用同一父账本：模型目录按模型/能力字符串及固定容量索引保留 owner；previous-response 缓存另计 JSON 分配容量、完整 scope、索引估值与 tombstone。其原有 64 MiB/8 MiB 上限继续指编码字节，新 `current_retained_bytes` / `high_water_retained_bytes` 指标与之区分。缓存容量拒绝不会改变账号健康或触发重放；所需 previous-response 上下文缺失仍沿用原有严格拒绝合同，不能退化成新会话。

previous-response 注入的临时工作集与长期缓存分开核算。state 在持锁回调中借用缓存，proxy 先准入再复制工具项，不再深拷贝整个缓存或当前 input。JSON 解析前使用有界结构估值准入，成功后以 retained capacity 加工具配对索引估值调整；lookup 完整 scope 临时 key 也在克隆前预留。去重/清理/合并与精确长度的再序列化都有请求/父预留。HTTP 输出接回现有 Bytes owner；WS 输出预留移交到 turn normalized owner。当前处理容量不足时保留 capacity 错误，不伪装成 required-context miss、不处罚 Provider，也不触发 HTTP replay；真正身份隔离或缺失上下文仍保留原有严格合同。解析器/集合索引仍是逻辑估值，不能等同 RSS。

WS reader 在活动 turn 使用原请求 reservation，在空闲期使用父 reservation；帧排队后切换 turn 不改写其 owner，也不重复计费。完整读消息随 owner 一起移交，最后释放时才归还；读队列满时等待中的帧也被核算。连接 wrapper、队列槽位和连接池索引使用有界逻辑估值，reader/writer 任务持有共享 owner，abort 后任务真正退出才全部释放。空闲帧超过父预算时丢连接、走本地 capacity 错误，不重放生成；缓存索引无法准入时仅不缓存连接。

referral 的会话 key/entry/索引 owner 随缓存和进行中的客户端 clone 保留，淘汰不提前释放仍在使用的 owner。原有 64 会话、每 host 最多 2 个 idle 连接继续生效。Reqwest 的 cookie、TLS、HTTP 池和 Tokio/Tungstenite 内部占用不在直接可核算范围内；索引估值也不是精确 allocator 数字，仍需结合实际 Server RSS 采样决定部署硬阈值。


## 压缩候选的初始测量（R4-CX-05，未启用新 wire）

独立探针 `scripts/bench/codex-request-compression.py` 只用宿主 libzstd 3级压缩合成 JSON，不启动 Server、不发请求、不执行参考项目；冻结数据见 `assets/contract/codex-r4-compression-probe.json`。本次每组51次、libzstd 1.4.8，背景有 Rust 编译与后端测试；输入和探针 SHA-256 已记录，解压逐字节一致。下表是编码器 CPU 与 body 字节，不能解释为真实传输、Rust Server RSS、TTFT、取消释放或厂商接受性。

| 合成样本 | 原始 body | zstd body | 编码 CPU p50 / p95 / p99（ms） |
| --- | ---: | ---: | --- |
| short | 55 | 64 | 0.004349 / 0.004489 / 0.00547 |
| long_history | 976896 | 4138 | 0.187492 / 0.222197 / 0.33589 |
| tool_history | 1467494 | 400524 | 7.519249 / 7.588899 / 7.672596 |
| base64_entropy | 1048625 | 786942 | 1.402079 / 1.538795 / 1.608276 |

短请求出现体积增大，工具历史有明显 CPU 成本；高度重复的长历史压缩率不能代表所有真实请求。各 worker 的峰值 RSS 增量约 0.4～4.0 MB，只反映此 Python/libzstd 探针的构造、压缩和回环校验。当前继续保持原有出站编码，未新增 Content-Encoding、协商式下游压缩或 WS 压缩。同输入实际Server的四路径时间/取消/慢读与整进程RSS已独立冻结，见下文；该基线没有启用压缩，也不能证明压缩后网络收益或真实端点接受性。本轮决定维持当前编码并关闭候选；未来启用仍需端点/rail接受回执、codec scratch预算及flush/重试合同，不采用通用400/415后明文重发。


## message phase 的映射与回放边界（R4-CX-01）

| 路径 | phase 合同 |
| --- | --- |
| 原生 Responses 请求、JSON 与 SSE | 保留原 message item 的 phase；工具和真实 reasoning 走各自原有路径 |
| Responses → Messages | commentary/final_answer 均为公开 text；每个 message item 独立文本块，保留顺序。标准 Messages 无 phase 字段，回放只能恢复普通 assistant 文本 |
| Responses → Chat | commentary/final_answer 按顺序合并为标准 content；真实 reasoning 仍独立，标准 Chat 无 phase 字段，不能从 content 反推原阶段 |
| Responses 历史 → 其他协议 | 明确降级为普通 assistant 文本；不制造 phase、thinking 签名或 encrypted_content，也不增加依赖私有 marker 的旁路协议 |

流式转换按 item identity 捕获 commentary/final_answer；稀疏 done 缺 phase 时保留已捕获值，冲突或未知值归为固定 unrecognized 分类，不保留任意原字符串。原有每 item 的 delta 去重继续使用；独立 completed 集合保证 done-only 的最终回答仍输出一次，重复旧 item 的快照不能关闭更新的文本块。缺 phase 的旧请求继续使用普通文本规则。

`tokenswitch_responses_phase_downgrade_total` 仅使用有界 target、direction、phase 标签，每次转换对每种显式阶段最多记录一次，区分请求历史降级和响应降级。没有以公开 commentary 冒充 reasoning；真正的 encrypted reasoning 仍使用既有带认证封装回放，文本与工具不借用其签名。转换状态中的 phase、item identity、去重集合、工具参数及 usage 保留量计入单请求预算和进程父账本；没有新增跨请求 phase cache。此合同有意保留文本，不承诺在缺少标准载体的协议上无损恢复阶段。


## 转发时间观测（R4-CORE-03）

`tokenswitch_forward_milestone_seconds` 记录本地单调时钟里程碑；`scope=request/attempt` 分开统计。HTTP request 的起点是进入转发器，已经过 API 入口鉴权和 body 接收；WS 每个 `response.create` 从收到数据帧开始，连接握手前的入口处理不在该 turn 内。attempt 从本次准备开始，重试等待另计，不重置 request 起点。原有 `first_token_ms` 起点和用量合同保持不变。

| phase | 含义与适用范围 |
| --- | --- |
| admission / send_started / headers | 已通过 Share/账号转发准入、开始发请求、收到 HTTP 或新 WS 握手响应头；复用 WS 连接不虚构新响应头 |
| first_semantic | 沿已有审核分类观察到首个 Business；metadata、control、心跳、空启动和单独终态不制造内容，未知事件仍按既有保守分类 |
| http_body_handoff | 非空 data frame 交给 HTTP Body 的调用方；不证明 socket 写完或客户端已读 |
| upstream_write_completed / downstream_write_completed | 本地 WS sink 的发送操作返回成功；队列项绑定入队时的 attempt，保守 `Sent` 返回不代替 writer 成功 |
| terminal | attempt 的语义终态；request 只发布最终接受 attempt 的终态时间，失败后恢复的中间 attempt 不提前结束 request |
| owner_released | 最后一个已核算的 request budget owner 销毁；尚存 Bytes clone/slice 或 actor 持有者时不提前报告，不能解释为全进程 RSS 已归还 |

`tokenswitch_forward_wait_seconds` 区分 retry、headers、upstream_read、upstream_write、downstream_write、downstream_demand、cancel_drain。读取区间限于实际等待调用，不跨 HTTP yield 把下游暂停算成上游读取；downstream_demand 是两次取 body 之间的时间，不是 socket 写耗时。cancel_drain 只表示明确取消至已核算 owner 的末次释放，不代替异步用量结算完成。并行区间可能重叠，不得相加成 request 总耗时。

`tokenswitch_forward_timelines_total` 和 `tokenswitch_forward_duration_seconds` 使用 complete/incomplete/failed/cancelled/retried/unfinished 有界结果；未归类异常及没有受审核终态的路径保留 unfinished，不推断成功。所有新标签仅含固定 Provider 类型、surface、scope、phase、result，不含账号、用户、session、response ID、模型名或工具参数。这些观测不驱动重试、终态、token、Share 限额或 Provider 健康策略。部分功能关闭时可缺少相应里程碑。

本切片只证明上述观测与既有转发/资源语义的离线合同。同输入实际Rust Server的p50/p95/p99、取消、阻塞与整进程RSS已完成下文的离线测量；它不证明生产提速或厂商接受。本类选择本轮保持现有HTTP/下游/WS编码，真实接受性继续live_pending。


## 实际 Server 测量与本轮压缩决定

`scripts/bench/codex-server-probe.py` 显式运行 Linux 下的独立 ignored 测试，装配真实 API router 和正常签名 Share ingress，只使用固定合成绑定和启动前核对过的回环 HTTP/WS runtime plan。子进程清除显式出站代理并固定进程父预算为0（仅观测），不改变正常 Server 的配置。四种输入复用 codec 探针生成器；native WS、WS HTTP fallback、HTTP SSE、HTTP JSON 与取消/8 MiB慢读共22行，小样本已全部通过。正式报告已冻结在`assets/contract/codex-r4-server-probe.json`：19条普通/取消行各101次、三条慢读行各31次，合计2012次measured generation，另排除110次warmup；每次恰好一次上游生成，全部request owner及high-water回调达到预期。分位数按nearest-rank计算，31次慢读的p99等于该行最大值，完整数字见计划§20.4。

每项5次warmup在最后request owner释放和high-water回调后排除；Server首语义内容、客户端首到达、终态、WS实际sink完成、取消drain和最后已核算owner释放分别统计，操作等待可以重叠。WS turn延迟不含连接握手，HTTP转发时钟不含先前API接收/鉴权。准备输入字节先于WS envelope，实际上游规范化应用字节另计，均不包含传输封装。

慢读采用16个已完成512 KiB message item和稀疏终态重建，每个SSE未完成事件保持现有2 MiB上限；客户端每chunk/frame延迟5ms，HTTP分块仍由传输决定。RSS包含同一debug测试进程内Server、假上游、客户端、collector、sampler和allocator retention，不是隔离生产Server RSS或容量依据。仅观测默认值保持不变，未新增HTTP出站、下游或WS压缩。全部行的整进程采样RSS峰值为318.34 MiB；请求owner释放后，物理socket/actor owner仍可短暂保留，不能等同全进程逻辑量或RSS归零。本轮压缩候选以keep_current_encoding关闭，未来启用需独立端点接受、scratch预算、协商/flush/重试合同及传输收益。完整方法、数字、失败试运行边界和本类review见计划§20.4。
