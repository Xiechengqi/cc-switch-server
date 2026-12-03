# Grok OAuth 单账号反代

## Grok Build 与 Composer

Grok Build 复用 `grok_oauth` 的 Claude/Codex 接口。默认固定 `grok-4.6`。管理端列出绑定账号的完整模型目录。普通 Share 模型目录按固定/透传策略展示，权威空目录返回零项。带未识别续页、错误包或冲突模型能力的结果不会发布。过期目录只保留模型 ID 和原获取时间，推理档位、上下文与传输能力恢复为未知。WebSocket 还需要账号的独立能力开关或证据。

`grok-composer`、`composer-2.5-fast` 和 `cursor-composer-fast` 指向 `grok-composer-2.5-fast`。旧普通 Composer 和 Cursor 模式需要显式选择。Composer 只把目录验证过的 effort 发往上游，独立的 summary 可以保留。HTTP 续轮需要用户、Share、绑定与凭据代次、实际模型、相邻轮次和匹配的工具调用。客户端会话标识仅用于定位候选记录。图片、终态和实际计量按 Grok 账号独立验收。

参考实现中，grok2api 为 Build Composer 按请求隔离上游缓存，sub2api 针对 Composer 单独清理推理参数。本项目按绑定账号的模型目录决定可用档位，并分别记录客户端请求与上游实际发送的 effort。[grok2api 缓存隔离](https://github.com/chenyme/grok2api/blob/8535932b0783db2033657f36e2e1a84196c4e151/backend/internal/application/gateway/prompt_cache.go) · [sub2api 推理参数](https://github.com/Wei-Shaw/sub2api/blob/ab99d56e9626e6cd731592dae8553c9758a0efa2/backend/internal/service/openai_gateway_grok.go)

本文描述 tokenswitch-client 对 Grok/xAI OAuth 的生产边界、信任模型、数据面流程和验收方式。目标是把一个 Grok Provider 明确绑定的单个 OAuth 账号稳定暴露为 OpenAI Responses 兼容入口；不提供账号池、轮询、权重调度、配额溢出或跨 Provider 故障转移。

## R6 请求数据边界（2026-11-27，离线完成）

HTTP 四入口及 WebSocket 共用按协议路径的请求清理。只有请求 envelope 的传输控制、已知 web-search 声明中的 external-web 控制和直接 `input[]` 协议 item 的服务端 ID 属于该清理；不会递归删除工具 schema、default/examples、参数或回执里的同名业务字段。WS 的 `background` / `stream_options` 也只作用于请求 envelope。

原生 `reasoning` / `compaction` 的 `encrypted_content` 仅在存在时检查非空字符串与 8 MiB 上限，保留原始字符串，不以 base64、padding、前缀或熵猜测密文格式。非法形状在出站前报带 input 索引的错误，不丢整项历史。客户端提供的 opaque 历史被拒后不获得自动清理/重放；既有 Server proof 的受限恢复规则保持。

当前不能等价表示的 `external_web_access=false` 在出站前以既有 422 协议错误明确拒绝，避免删除限制后扩大搜索访问；原生与 preview alias / additional_tools 使用同一规则，非法类型为 400。`true` 的已审控制可以按兼容规则省略。此规则不解释 schema 中的同名 property。两个正式路径反例在原实现失败后转绿；最终 310 项 Grok 过滤测试、128 项转换、5 项协议兼容及 2207 项后端 Node 审计通过，严格 all-target Clippy/格式/生成资产检查通过。计数存在重叠，详情见增强总账 §24.1，不代表真实厂商接受性或最终全仓集成成绩。

[R6 Grok 证据与操作身份矩阵](../../assets/contract/r6-grok.json) 分开记录七类操作、两个推荐仓的提交态摘要、GR-01 回归及 GR-02/03 的门禁取舍。GR-02 保留有明确最低版本拒绝证据的 1.0.13 lineage，不把另一生成 origin 的 Build 1.0.60 或 group header 当成当前账号接受性证明。GR-03 保留未知 429 的账号级 cooldown，不因错误文本提到某个模型而猜测其他模型仍获准。新增正式路径反例验证此类错误只有一次提交、不会转账号/plane、不要求重新登录。

这两项为 `reviewed_gated_no_wire_delta`：完成当前政策复核和误触发保护，**没有启用新 Build 身份或模型级 cooldown**。若未来取得精确绑定/操作的独立真实证据，应按专项计划继续验证后启用；本地反例不能替代该证据。

当前 direct OAuth 收到 429 时优先采信有效的 `Retry-After`。否则读取 requests 和 tokens 各自的 remaining 和 reset。已耗尽窗口按最晚恢复时间写入该账号。某个已耗尽窗口缺期限时用通用 reset，再回落 60 秒。没有明确耗尽维度时取观测到的最早有效 reset。支持相对秒、带单位时长、epoch 秒或毫秒、RFC3339。账号截止时间限于 1 秒到 8 天，身份换代后的旧请求不能写入，同一身份的短期限不能覆盖更长冷却。[429 回环](../../src/proxy/forwarder/grok_r6_tests.rs)


## 能力边界

- 文本入口使用 Router Share URL 下的 `POST /v1/responses` 和 `POST /v1/chat/completions`。
- Responses WebSocket 使用同一 Share URL 下的 `GET /v1/responses`。
- 媒体入口包括图片生成/编辑和视频生成/状态查询；这些能力按账号 fail closed。
- 模型目录通过同一 Share URL 下的 `GET /v1/models` 返回，并附带 Grok catalog 的来源、新鲜度和 capability manifest v2。
- 三项私有真实验收的目录请求额外带可选 `expectedShareId/expectedProviderId`。Server 在读取目录前将它们与 Router 签名 Share 和实际选中的 Provider 核对；仅有 `providerId` 查询声明不能证明目录属于所选绑定。普通客户端无需这两个参数。
- Models、Responses HTTP/WS、Chat 和媒体入口都要求 Router 签名验证且必须携带 Share 身份。Server 不接受本地推理 token，也不提供 Provider 专属公开路径。
- 每个 `grok_oauth` Provider 必须绑定一个明确的 `grok_oauth` Account。
- 同一个生成请求只允许使用该 Provider 的绑定账号；任何错误都不能触发账号轮换或通用 Provider failover。

单账号边界用于避免重复执行、重复计费、会话漂移，以及 OAuth token、conversation id 或 turn 在账号之间串用。

## OAuth 与身份信任边界

支持浏览器 PKCE、device code 和显式粘贴 `~/.grok/auth.json` 三种导入方式。Server 不自动扫描或写入宿主机用户目录。

- 授权请求使用固定 loopback callback `http://127.0.0.1:56121/callback`、96 字节 PKCE verifier、nonce，以及 `openid profile email offline_access grok-cli:access api:access conversations:read conversations:write workspaces:read workspaces:write` scopes。
- Device start/poll 使用与数据面相同的 Grok CLI version，并发送 `x-grok-client-surface: ui`；poll 与普通 code exchange/refresh 复用受策略约束的 token URL。
- Device start 的 2xx 响应只有在 `device_code`、`user_code` 和 `verification_uri` 去除首尾空白后均非空时才被接受；空的 `verification_uri_complete` 会被省略。缺失或为零的 poll interval/expires-in 分别按 5 秒/30 分钟归一化，并限制在 5 分钟/30 分钟上限内。
- 新登录、device flow 和 auth.json 导入都必须提供已签名 ID token。Server 通过 xAI OIDC discovery/JWKS 严格校验 ES256、EC P-256 JWK、`kid`、issuer、audience、expiry/nbf 和登录 nonce。
- 本地账号 ID 从已验证的 `sub` 稳定派生。email、display name、token 文本和未验证 profile 字段都不是 principal。
- Refresh 可不返回新 ID token，但仅限账号已保存 verified subject；若返回新 ID token则必须重新验签，且 subject 必须与原账号一致。
- Device flow 完成结果中的 token 只保留到账号成功 durable 写入；写入成功后立即删除 flow 与 principal binding，写入失败则保留完成结果供同一 principal 重试。
- 同一 verified subject 重新登录时更新 token 和已验证 claims，但保留此前持久化的 Grok capability evidence。
- Discovery、JWKS、authorize 和 token endpoint 在生产构建中固定为经审计的 `auth.x.ai` HTTPS URL。测试构建可使用 loopback；生产环境变量和 Provider 都不能注入其他 OAuth、WebSocket 或 model-catalog host。
- 所有 OAuth/OIDC JSON 都按累计响应体大小读取：discovery 上限 64 KiB、device 上限 256 KiB、JWKS 和通用 token/profile 上限 1 MiB；超限响应在解析前 fail closed。

账号 token 继续由共享的加密 `accounts.json` 存储处理。控制面响应只暴露凭据是否存在和脱敏状态，不返回 access、refresh 或 ID token。

## Provider 与账号固定

一次 Grok Share 请求按以下顺序解析执行身份：

1. 校验 Router ingress 签名，根据 Share binding 的应用协议 Surface 解析一个 Provider Bundle。
2. 编译后的 RuntimePlan 必须绑定 `oauth.grok_responses` Driver。
3. 从 Provider 的 managed-account binding 解析唯一账号。
4. 检查账号登录、cooldown、配额和并发状态，并获取该账号的 in-flight lease。
5. 对即将过期的 token 执行同账号 refresh，然后物化 Authorization 和 CLI identity。

Provider 不存在、绑定缺失、账号不可用、并发饱和或处于 cooldown 时请求直接失败。即使仓库中存在第二个健康的 Grok Provider 或账号，也不会成为候选。

旧配置只要存在有效的 Grok account binding，该 binding 也是 authoritative managed OAuth 身份；残留的 `OPENAI_API_KEY` 不能把请求降级成静态凭据，也不能关闭 CLI endpoint/header contract。Grok inference endpoint 对新 profile 和 legacy compatibility plan 都固定为官方 `https://api.x.ai/v1`，配置中的 base URL override 会被忽略并产生 runtime warning。

## HTTP 与 SSE

HTTP 和 SSE 共用同一份 Grok request contract：

- OpenAI Chat Completions 先无损规范化为 Responses，请求上游固定使用 Grok CLI `/v1/responses`；非流式和 SSE 再恢复为 Chat contract。Grok 数据面不再向上游发送 `/v1/chat/completions`。
- Provider 的 single-model policy 先决定候选上游模型，默认 `grok-4.6`；随后由 Grok contract 对候选别名做最终规范化，例如 `grok-composer` 变为 `grok-composer-2.5-fast`。
- 出站使用 `Authorization: Bearer`、`x-xai-token-auth`、`x-grok-client-identifier`、`x-grok-client-version`、`x-authenticateresponse`、Grok CLI User-Agent 和稳定的 `x-grok-conv-id`。根据 2026-10-25 用户报告的上游明确版本拒绝（最低要求 `1.0.13`），默认 version/User-Agent 更新为 `1.0.13` / `grok-shell/1.0.13 (linux; x86_64)`。`x-grok-conv-group-id` 仍未启用，必须单独完成固定账号接受性验收。
- 账号 `extraHeaders` 不能覆盖 Authorization、`x-xai-token-auth`、`x-authenticateresponse`、整个 `x-grok-*` 代理身份命名空间、accept/content-type 或 hop-by-hop header；发现冲突配置时请求 fail closed，而不是静默采用账号值。该约束不代表 Server 已发送或获准发送参考项目的 client-mode/group/session 等新增头。
- Responses body 会清理不受支持的字段，并校验 reasoning、tool 和 `encrypted_content` 形状。有精确 fresh catalog capability 时，HTTP、WebSocket 与 WS→HTTP fallback 的 effort 只接受该模型有序菜单中的 `none|minimal|low|medium|high|xhigh|max`；显式 `supports_reasoning_effort=false` 会删除 effort，但保留独立的 summary 控制。没有 fresh capability 时沿用既有保守静态判断，stale catalog 不能扩大权限。Codex Responses Lite 的 `additional_tools` 接受可选的规范 `role=developer`，随后把工具提升到 xAI 顶层 tools；完全相同的声明会去重，同名不同定义、其他 role、未知字段或无法无损映射的工具仍在本地 `422` fail closed。
- 最终 Grok 工具清理会将缺失、`null` 或空数组的 `tools` 与孤立的 `tool_choice` 一起省略；对象型强制选择必须匹配清理后保留的工具类型，函数选择还必须精确匹配已声明函数名，否则省略无效选择。普通 `auto|none|required`、合法函数和 hosted 工具选择保持原有行为。HTTP Responses、Chat 转换、WebSocket `response.create` 及其 HTTP fallback 使用同一请求准备规则；不凭空注入工具。
- Claude Messages 的客户端 function tools 会转换为 xAI Responses 的扁平声明（顶层 `name` / `description` / `parameters`），Anthropic hosted web search 会转换为 xAI `web_search`，不会把 Chat Completions 专用的嵌套 `function` 对象发给 xAI。
- 普通 Responses HTTP/WS body 的 `prompt_cache_key` 由 Server 强制绑定到隔离后的 conversation id，客户端值不能覆盖；compact 请求只保留会话 header，body 必须省略 `prompt_cache_key`。
- 首次 401 允许对原账号强制 refresh 一次，再用新 Authorization 重放原请求；第二次 401 直接返回并只冷却原账号。
- 429、403、5xx、网络错误或流内错误都不能触发跨 Provider/账号重放。
- SSE 已向下游提交业务事件后不会透明重放完整请求。
- first-event deadline 只由完整业务/终态事件满足；SSE comment、ping、空 data、生命周期事件和部分 JSON 字节不续命。content 与 reasoning delta 分开做有界重复输出保护，HTTP/SSE、WebSocket 和 WS→HTTP fallback 使用同一阈值合同，触发后终止当前请求且不切换账号或 Provider。
- Responses SSE 只把单一 `event: ping`、仅含可忽略 comment/`data` 且无冲突业务类型或失败/终态语义的帧规范化为注释。非空 JSON 数据必须是对象；费用载荷可省略 `type`，显式 `type` 则必须是字符串 `ping`。数组、标量或显式非字符串 `type` 保留原帧交给主语义门禁，不能被当成计费 ping 丢弃。携带非空错误、失败状态或终态状态的 JSON 也必须原样保留，即使事件名写成 ping 也不能吞掉错误。带 `id`、`retry`、第二个 `event` 或未知字段的帧逐字节透传，不能因消除 ping 而丢失重连元数据；该规则只作用于 Grok OAuth 的 Responses SSE。旁路检查器按最早的 CR、LF、CRLF 或混合空行分帧，块末尾的 CR 等待下一块确认是否为 CRLF；超大帧直通结束后仍能恢复下一帧的正常检查。搜索/质量观察仍须满足主响应的成功终态，不因分帧变更扩权。
- Grok OAuth Responses SSE 的流首 UTF-8 BOM 会在任意分片下完整匹配后移除，避免首个 `data:` 事件被解析成未知字段；不完整或不匹配的前缀、流中间的 BOM 保留并交给既有协议门禁。此项仅规范化入站 SSE，不改变出站身份、模型或其他 Provider 的传输。
- Grok Build 参考实现会过滤私有 `response.doom_loop_check` SSE 控制事件。Server 仅在载荷 `type` 精确匹配、可选事件名一致，且无错误/终态语义或 `id`、`retry`、未知字段时把它规范化为无数据注释；歧义帧原样交给主语义门禁。此兼容规则不声称 direct-XAI OAuth 真实发送该事件，也不改变出站 wire。

OAuth 凭据发生轮换时，Server 先原子持久化候选账号快照，再发布内存状态。若 durable write 失败，新 token 会保留在内存并由后台退避重试，但 Grok 新数据面请求和 WebSocket 会返回 `503`，`/ready` 同时进入 degraded，避免重启后继续使用未持久化的旋转凭据。

## Hosted Search 响应语义

Grok Responses 的 hosted `web_search_call` 和 `custom_tool_call`/`x_search` 是服务端工具，不是需要客户端执行的普通 function tool：

- 流式和非流式桥都输出 Anthropic `server_tool_use`，随后输出匹配的 `web_search_tool_result` 或 `x_search_tool_result`。
- 事件缺失 `output_index` 时按 item id 关联 added/done/input 事件，避免把并行搜索结果附着到错误 content block。
- `url_citation` annotation 转为 `citations_delta` 或非流式 citation content，保留 URL、标题和可用的文本位置。
- `usage.server_tool_use.web_search_requests` 记录 hosted search 总数，`x_search_requests` 单独记录 X 搜索数。
- Hosted search 已由上游完成，不把 Anthropic `stop_reason` 改成 `tool_use`；只有需要下游执行的普通 function call 才使用该终态。
- 搜索能力证据和质量指标的 SSE 旁路观察遵守主 Responses transport 的声明事件/JSON `type` 一致性：冲突声明、伪 liveness 和未知 SSE 字段不产生证据。`response.done` 不是本 Server 的成功终态，`response.completed` 若携带失败状态也不能提升为成功；已见失败/完成终态后，迟到帧不会改写旁路观察。合法 `response.output_item.done` 的已完成 hosted search 先只作为候选；只有整条上游流到达 EOF、主 Responses 检查器确认成功终态且本地转换/容量检查通过，才持久化搜索能力证据。失败或中断流不会因早期工具完成事件获得能力证据；响应成功记账仍由主语义门禁判定。
- Grok SSE 即使已看到 `response.completed`，仍继续读取上游到真正的 EOF。后续冲突帧或传输错误会使整条流失败；搜索能力证据和 SSE 质量指标都只在主语义成功结束、尾部转换与容量检查通过后提交，不把先到的完成事件当作最终成功。该等待仅针对 Grok Responses SSE，不改变其他 Provider 的终态读取策略。

该转换只改变当前 Grok 响应的协议表示，不触发第二次搜索、不重放请求，也不进入 Provider/账号 failover。

## Turn 与会话

`x-grok-turn-idx` 是纯下游输入，不是 Server 状态：

- 只接受不超过 20 位、可解析为十进制 `u64` 的 header 值。
- 缺失、负数、带符号、空白、溢出或含非数字字符时完全省略上游 header，不返回客户端参数错误。
- Server 不生成、不缓存、不自增，也不从请求次数推断 turn。
- 同账号 401 重放和 WebSocket 到 HTTP fallback 复用请求开始时解析出的同一个 optional turn。

普通模型使用客户端 `x-grok-conv-id`、`x-session-id` 或请求 session metadata；缺失时生成随机 conversation id。租户/Share 场景会进行命名空间隔离。每个新的下游 HTTP `grok-composer-*` 请求都会忽略客户端 session 并生成新的 conversation id，避免错误复用 composer 会话；该请求内部的同账号 401 重放必须原样复用已经生成的 id。WebSocket 的 conversation id 在握手时确定，并在该下游连接上的所有串行 `response.create` lifecycle 以及每次可能发生的 HTTP fallback 中保持不变；需要新的 composer conversation 时必须建立新的下游 WebSocket。

## WebSocket 与 HTTP Fallback

Grok Responses WebSocket 使用固定 `wss://api.x.ai/v1/responses`，并复用 Provider、账号、会话、turn 和 in-flight lease。

- 握手首次 401 时只强刷绑定账号一次，重新物化 Authorization 后重连。
- connect/timeout、握手 5xx、stale socket、首业务事件前 send/read 错误和 close 1009 可回退到同账号 HTTP/SSE。
- 握手 400/401/403/429、已提交业务事件后的错误以及 idle timeout 不进行传输 fallback。
- fallback 请求保持原 Provider、账号、conversation id、turn 和 single-model policy。
- 裸 Responses body、nested `response.create.response` 和 flat `response.create` 使用同一清洗合同：删除 WS 不适用的 stream/background 字段、强制 `store=true`，并在带 `previous_response_id` 时删除重复 instructions。
- `websocket` capability 未验证时在连接上游前返回 `503`。
- 握手 HTTP 响应与普通 HTTP/媒体响应一样更新 entitlement header evidence，并把 403/5xx cooldown 只记录到绑定账号。

生产中 WebSocket 上游不可配置。仅 `cfg(test)` 的 Driver option `testGrokWebsocketUrl` 可指向 loopback mock。

## Grok reasoning replay 与恢复

Grok Build 对多轮 function call 可能要求上一轮返回的 opaque `reasoning.encrypted_content`。Server 使用 Grok 专用、进程内、短期 cache 补齐无状态客户端省略的 proof；它不是通用会话历史，也不是账号调度器。

- scope 哈希同时覆盖 App、Provider id/revision/runtime、Account id/incarnation、auth/token generation、规范化实际 Bearer 与 relogin 状态的域分离摘要、Share、签名用户命名空间、session、turn、model family、HTTP 或 WebSocket rail 以及 upstream plane；任一维度漂移均 miss 或在提交前 fail closed。同账号同代际换 Bearer 不能读取旧 proof，迟到的旧响应也不能写入当前身份的 replay 状态。摘要不保留明文 token，账号实例只在进程内有效。
- 只关联最近的前置 reasoning 与其后的 function call；并行 call 可共享同一 proof。重复 call id、调用名/参数被编辑、乱序或无法证明的上下文不做部分注入。
- 工具名以原始字符串参与 proof 指纹，不裁剪首尾空白；上游及客户端 `call_id` 必须非空、至多 256 字节且无首尾空白。否则不能捕获或复用该 proof。仅工具名与调用 ID 精确一致的历史可回填；这只收紧本地 replay 身份判断，不改发往 xAI 的原始调用字段。
- cache 上限为 2,048 entries、每 proof 64 calls、单 reasoning item 1 MiB、单 entry 4 MiB、总计 64 MiB、TTL 30 分钟；流式解析总输入 8 MiB，并复用严格 Responses SSE/JSON 解码器处理 LF/CRLF 和任意分片。
- HTTP JSON 只从 `status=completed` 响应捕获；SSE 和 WebSocket 只在唯一成功 `response.completed` 终态提交。流式捕获在该终态后若又收到任何 JSON（包括迟到的 output item 或错误），即废弃候选 proof；此前的 error、failed、incomplete、cancelled 也不能靠随后 completed 洗成成功。单个可选 `[DONE]` 只能在完成后出现，过早或重复均拒绝。缺成功终态的 EOF、协议错误、超限、绑定漂移和 CAS 冲突均不产生新 proof。此栅栏只保护旁路重放缓存，主响应成功仍由主语义门禁判定。
- 只有本 attempt 确实注入 cache proof，且上游在业务输出提交前返回冻结的 `missing_reasoning`、`invalid_reasoning`、`reasoning_rejected`、`invalid_encrypted_content` 或精确 decrypt/decode 错误时，才 CAS 删除被拒 snapshot 并重试一次。重试保持原 Provider、Account、Share、session、rail 和 plane，并消耗共享 attempt/10 秒窗口。
- 客户端自带 reasoning、普通 schema 400、401/403、429/capacity、5xx、传输故障以及已提交业务 delta 后的拒绝不进入 reasoning recovery。第二次明确拒绝直接终止，不再借 WS→HTTP fallback 形成第二次恢复。
- 缺少合法 `x-grok-turn-idx`、Share 或签名用户时 replay 关闭；Server 不猜测 turn。该关闭不改变原有 direct Provider 测试和基础转发语义。

CORE-N1 将上述 scope 派生、cache snapshot ownership、CAS 清理/提交以及 Provider/Account/Share generation fence 收敛到 `src/proxy/providers/grok/`。共享 `forwarder.rs` 只调用 facade 完成 HTTP/WS prepare、inspect、明确拒绝 reset 和 terminal commit；wire、固定绑定、共享 attempt/10 秒预算、一次 pre-commit 恢复与零 post-commit replay 均未改变。

本地 HTTP、分片 CRLF SSE 与 WebSocket loopback 已覆盖捕获、下一轮注入、并行 calls、一次明确拒绝恢复和 post-commit 禁止恢复；这只能建立 `fixture_verified`。推理、媒体与 remote compaction receipt 必须分别留证，缺少任一真实 receipt 时对应 operation 保持 `live_pending`。

EVID-N1 已把 Grok reference delta 迁为 append-only schema v2。原 schema-v1 文件及十个历史字段由 `269850a` committed object、文件 SHA-256 和 canonical digest 固定；三个 source snapshot 分别绑定两次干净的 grok2api 提交态与排除 6 项本地修改的 sub2api 提交态。13 条不可变 observation 现将 GR-01～05、GR-N1/N3/N4、CORE-N1/N2、LIVE-N1、GR-R1 绑定到 source/target committed object；`CORE-N2-GROK` 与 `GR-N3` 的 `fixture_verified` 只证明本仓库容量合同和 exact-scope catalog/runtime 闭环，GR-N4 仍为 `live_pending` 且没有生产 wire 改动。默认审计不读取外部仓库，只有显式 `--check-sources` 才复核外部 Git object。sub2api 的账号池/轮换、商业路由/计价和 soft quota gate 仅作为 reject evidence，不构成运行时能力。

## 脱敏质量观测

GR-N1 在 Grok Responses 的 HTTP JSON、SSE 和原生 WebSocket rail 上记录只读响应形状。指标 `tokenswitch_grok_quality_observations_total` 只包含固定的 transport/outcome、terminal/tool/visible 布尔值和 `0`、`1_7`、`8_31`、`32_127`、`128_plus` 长度桶；outcome 限于 `empty`、`tool_only`、`short_text`、`text`、`text_and_tool`、`reasoning_only`、`anomalous_dump`。观察器不保存或输出正文、reasoning、token 比例、模型、Provider/Account/Share/用户身份或 prompt。

可见输出包含 Responses 的 `output_text`/`text` 及 `refusal` 字符串；流式文本或拒答的非空 delta、done 与完成快照按优先级取证，不重复计数。空白文本 delta/done 只是占位，不会遮住完成快照中的实际文本。拒答仍使用既有长度桶和 outcome，不新增正文或账号标签，也不改变上游成功/失败判定。

`anomalous_dump` 仅表示流中出现单个至少 1024 字符的可见 bulk fragment，供后续人工评估；它不是厂商错误信号。所有分类都在原响应旁路完成，SSE 字节保持不变，不 hold、不自动重试、不切换账号、不写 cooldown，也不改变成功/失败或 terminal 语义。只有未来真实 receipt 给出明确且可复现的厂商失败码后，才可另行评审同账号、pre-commit、共享预算内的一次恢复；本指标本身不得成为恢复条件。

GR-05 的 remote compaction 保持运行时禁用。只有固定 OAuth rail 的真实上游 receipt 能证明协议存在且完成独立的 scope、AEAD、TTL、失败语义与降级评审后才可另行设计；当前不采用 Grok Web Cookie、跨账号 cache，也不采用 sub2api 的账号池、商业路由或 fallback 逻辑。

## 媒体能力

图片生成、图片编辑和视频生成分别对应 `image_generation`、`image_edit`、`video_generation`。每个入口都须满足以下条件。

1. Grok Provider Bundle 的 `grokImageGenerationEnabled`、`grokImageEditEnabled`、`grokVideoGenerationEnabled` 必须分别开启；旧配置和缺字段配置均按关闭处理。
2. 新建和已迁移的 v14 Share 按用户授权。在远程分享中编辑目标用户的「媒体生成与工具」，选择操作后保存外层供应商表单。owner 自用也要单独授权。v13 Share 按其 `capabilityPolicy` 执行。只有尚未采用这两种策略的旧 Grok Share 使用「Share 媒体权限」的三个全局开关，缺省为关闭。[Share 权限与保存](../share/extended-capabilities.md)
3. 当前绑定账号必须具有对应 capability evidence；`TOKENSWITCH_GROK_OAUTH_CAPABILITIES` 只可 bootstrap 待验证 evidence，不能绕过 Provider 或 Share 策略。

Provider 管理页可对已经开启的单项能力发起真实媒体测试；测试使用 `POST /api/providers/:id/inference-test`、当前 Provider 唯一绑定账号和隔离的 `test-share:<provider-id>` scope，尊重 Provider 开关但不伪造 Share 授权。Router Share 连接测试支持 `text`、`image_generation`、`image_edit`、`video_generation`；媒体测试只允许 Codex binding，并同时尊重 Share 和 Server 的 Provider 门禁。两种测试都使用固定安全 payload，不选择其他账号或 Provider。

成功的真实上游响应会把 `supported` evidence 持久化到绑定账号。媒体策略检查发生在 credential refresh 和上游访问之前。Provider 关闭时返回 `403 grok_media_disabled_by_provider`，旧 Share 全局开关关闭时返回 `403 grok_media_disabled_by_share`，v14 用户缺少操作权限时返回 `403 SHARE_CAPABILITY_DISABLED`。

媒体首次 401 同样只允许原账号强刷一次。视频创建成功后，request id 的 durable binding 写入 `grok-media-tasks.json`，固定创建请求 id、Provider、账号、`authIdentityGeneration`、Share、runtime、用户命名空间、TTL 和 `upstreamPlane`；它不是账号调度机制。schema v1/v2 兼容迁移到当前 schema v3，历史任务缺少创建请求 id 时保持 `None`；历史任务只有一个 direct-XAI endpoint，因此精确迁移为 `xai` plane。未知 schema/plane fail closed。状态查询只读取创建时的 binding，Provider 重绑、身份代际、runtime 或 plane 变化均返回 `409`，重启后不会丢失有效绑定；新任务的状态记录通过 `parentRequestId` 关联创建记录。

媒体请求复用文本/WS 的 CLI identity family；客户端显式提供的 `x-grok-conv-id` 在 Share/user 边界内做同样的命名空间隔离。媒体 POST 的 wire body 和逐层 gzip/deflate 解码结果都使用 32 MiB 硬上限，避免 Axum 默认 2 MiB 误拒合法图片，同时阻止压缩膨胀绕过内存边界。媒体上游 wire response 和逐层解压结果使用 64 MiB 硬上限，避免 base64 图片响应形成无界内存读取。视频状态 request id 只接受 1-128 字节 ASCII 字母、数字、`-` 和 `_`，禁止把路径、query 或 fragment 注入固定上游 URL。

Grok 图片是 direct-XAI 实验能力，不代表 Build OAuth 官方保证。图片 multipart edit 最多接受 3 张图，每张都复用统一 image primitive 校验非空、大小、允许 MIME 和 magic bytes；声明 MIME 不匹配、未知签名、超数量以及未经验证的 `mask`/`quality`/`size`/`style` 均在出站前返回 4xx，不再静默丢弃。Multipart 使用标准 MIME 解析识别媒体类型与大小写不敏感的 `boundary` 参数；伪 multipart 类型不能携带有效 boundary 混入。分片只把完整分隔行识别为 boundary，图片内容中的同名普通字节和图片末尾换行原样保留；文本字段可以不带 `Content-Type`，缺少结束边界则失败关闭。LF-only 与 CRLF 头部都按最早出现的空行结束，避免把后续图片二进制中的 CRLFCRLF 当作头部分隔符。`Content-Disposition` 仅承认 `form-data`，字段名按引号与转义规则解析；`attachment`、引号内分号和重复 `name` 不能冒充真实图片字段。图片请求强制 `Accept-Encoding: identity`。成功响应拿到 headers 后，SSE 立即提交 `: connected` 并按完整事件边界转发，JSON 先提交合法空白、完整缓冲并校验一个 JSON 文档；两种模式空闲时都每 15 秒发送心跳，且逐块执行 64 MiB 上限。首个 comment/空白提交后 wire status 固定为 `200`，后续读失败、超限或 JSON 无效只能返回流内 error，不能透明换 Provider 或替换 HTTP 状态；Provider/Share 终态记账仍使用实际结果，客户端必须消费完整 Body。

媒体请求进入与文本相同的 Usage/Router request-log 管道，但 `requestKind=image|video`、`operation` 和媒体元数据独立记录，`usageState=not_applicable`，不会伪造 token，也不会把无 token 标为 `missing` 或 `transform_error`。图片/视频记录可携带 task/status、视频 duration/resolution/aspect ratio 和有界错误信息；不保存 prompt、原始图片字节、Authorization、token 或上游私有 URL。Router 侧 Text/Image/Video 三个 Tab 读取同一 request-log 接口；Image Tab 仅按相同 canonical request id 关联 Router 已有的受控预览结果。

视频创建在出站前执行本地 DTO 校验：模型、prompt、1..15 秒 duration、aspect ratio、720p/1080p、reference 数量/互斥和 reference 最高 720p 均有稳定 4xx；`video`、`output`、`storage_options` 在透明代理模式明确拒绝。本版本维持 direct-XAI `Xai` plane，不启用无真实 entitlement/evidence 支持的 Build→XAI fallback。阶段 5 本地 worker、upload callback 和媒体归档评审结论为 **no-go**：透明代理无需持有本地媒体任务或资产，后续只有上游强制 upload callback 或产品明确要求归档时才独立立项。

## 模型目录

Share URL 下的 `GET /v1/models` 使用该 Share 的 Codex Surface 绑定账号 access token 请求固定的 Grok CLI models endpoint：

- 缓存按账号隔离，默认 TTL 为 300 秒，可通过 `TOKENSWITCH_GROK_MODELS_TTL_SECONDS` 在 1 秒到 24 小时范围内调整。
- 支持 ETag/304；成功目录记录抓取时间。
- 遇到可重试的网络或上游故障时，可返回同一绑定最近 24 小时内的完整目录，标记 `stale=true`。缺少这份目录时返回发现错误。
- 上游目录响应体上限为 1 MiB，超限按上游失败处理。
- entry 支持纯字符串以及 `id`、`model`、`modelId`、`name`、`_meta.model`、`_meta.modelId`，按该优先级选取标识；`hidden=true` 或 `_meta.hidden=true` 不对外发布。
- model ID 与 capability 在同一个 snapshot 中原子替换；scope 同时覆盖 App、Provider ID/revision/runtime fingerprint、Account/incarnation、`authIdentityGeneration`、`tokenRefreshGeneration`，以及从实际规范化 Bearer 和 relogin 状态派生的域分离摘要。相同代次直接换 token 也不能读取旧目录或 reasoning capability；缓存键不保存明文。目录请求前、401 刷新前与接受结果前复核当前账号请求身份；同代次不同 Bearer 的并行目录互不驱逐，缓存总量上限 128 条，旧代次仍会被淘汰。这些复核不是跨存储原子事务。
- capability parser 保留上游 reasoning menu 顺序并去重，过滤未知 effort；menu 内首个 `default=true` 优先，否则使用 top-level default，但 default 不属于过滤后菜单时丢弃。`false`/`0` 与字段缺失保持不同语义。
- 成功空目录是权威结果并清空旧 model/capability；last-known-good 只用于展示，`stale=true` 时运行时 capability lookup 必须 miss。
- 每个模型的 `capabilityManifestVersion=2` 展示 `supportsReasoningEffort`、`reasoningEfforts`、`reasoningDefault`、`contextWindow`、`maxOutputTokens` 和 `supportsBackendSearch`；这些元数据不会自动开启 hosted search、remote compaction，也不会改变本地 request-memory budget。
- 顶层元数据 `source`、`stale`、`fetchedAtMs` 用于区分上游获取、新鲜缓存、304 续期和历史缓存。

凭据持久化降级时，目录和生成请求均返回 `503`。目录调用在刷新前后都检查持久化状态。

Share models 和管理端 Provider 模型发现都只接受已提交 RuntimePlan 中 driver 为 `oauth.grok_responses` 的 `ManagedAccount` 引用，并要求 Provider revision、账号类型和 `authIdentityGeneration` 全部匹配。绑定缺失、类型错误或绑定的账号代次变化时，目录调用返回绑定错误。成功的空目录与发现错误分别返回。

GR-N3 的本地 fixture 已覆盖菜单顺序/去重、minimal/max、default membership、显式 false/zero、权威空目录、stale 不扩权、精确 scope 漂移、HTTP/WS 共用菜单，以及 Provider API manifest 与 `ServerState` 运行时读取闭环。它只建立 `fixture_verified`；搜索、Grok 4.7 entitlement 和 context/max 的真实接受性仍需固定账号 receipt。

不存在不带 Share 身份的公共模型列表；未签名或签名但无 Share 的 `/v1/models` 请求分别返回 `401` 或 `403`。

## 重放矩阵

| 场景 | 允许动作 | Provider/账号 |
| --- | --- | --- |
| HTTP JSON/SSE 首次 401 | 强制 refresh 后重放 1 次 | 原 Provider、原账号 |
| 媒体首次 401 | 强制 refresh 后重放 1 次 | 原 Provider、原账号 |
| WS 握手首次 401 | 强制 refresh 后重连 1 次 | 原 Provider、原账号 |
| WS 首业务事件前的受支持传输错误 | HTTP/SSE fallback 1 次 | 原 Provider、原账号 |
| 实际注入的 reasoning 被明确拒绝 | 清除该 snapshot 后恢复 1 次 | 原 Provider、原账号、原 rail |
| 第二次 reasoning 拒绝或已提交业务事件 | 返回/终止当前流 | 永不再恢复或切换 |
| 第二次 401、403、429、5xx | 返回并记录原账号状态 | 永不切换 |
| SSE/WS 已提交业务事件后中断 | 终止当前流 | 永不重放 |
| capability 未验证 | 上游零请求，返回 503 | 永不切换 |
| credential persistence degraded | 上游零请求，返回 503 | 永不切换 |

## 运行配置与观测

| 变量 | 作用 |
| --- | --- |
| `TOKENSWITCH_CLIENT_XAI_CLIENT_ID` | 覆盖 xAI public client id；通常留空 |
| `TOKENSWITCH_GROK_CLI_VERSION` | CLI version，默认 `1.0.13` |
| `TOKENSWITCH_GROK_CLI_USER_AGENT` | 完整 CLI User-Agent 覆盖 |
| `TOKENSWITCH_GROK_MODELS_TTL_SECONDS` | 模型目录缓存 TTL，默认 300 秒，范围 1-86400 秒 |
| `TOKENSWITCH_GROK_OAUTH_CAPABILITIES` | 逗号分隔的 capability bootstrap，或 `all` |

升级后需重新构建并重启 Server。已有部署若显式设置了旧的 `TOKENSWITCH_GROK_CLI_VERSION` 或 `TOKENSWITCH_GROK_CLI_USER_AGENT`，还需删除旧覆盖或同步更新；环境变量仍优先于内置默认值。在宿主机执行 `grok update` 不会修改 Server 自己发送的身份。

重点监控：

- `/ready` 和 `tokenswitch_credential_persistence_degraded`：OAuth rotation 是否已 durable。
- `tokenswitch_provider_outcome_total`：固定 Provider 的 success、401、429、5xx 和 network outcome。
- `tokenswitch_forward_retry_total`：同账号 auth/transport retry。
- `tokenswitch_codex_websocket_fallback_total`：Responses WS fallback 的 source/result。
- `tokenswitch_grok_cli_version_gate_total`：上游 CLI version gate。
- `tokenswitch_grok_model_catalog_total{source}`：目录来源与降级频率。
- `tokenswitch_grok_reasoning_replay_total{outcome}`：hit/miss、上下文不匹配、明确拒绝清除、binding drift、commit/CAS conflict。
- 账号 quota/cooldown、in-flight/max 和 warm-refresh 指标。

日志和 evidence 只能记录 Provider id、脱敏账号、状态码、request id、模型、catalog source 和时间，不能记录 token、raw OAuth/JWKS 响应或完整上游错误体。

## 真实账号验收

`grok-oauth-real.mjs` 只检查正常成功路径，固定输出 `probe_only/live_pending`：

```bash
TOKENSWITCH_SHARE_URL='https://share.example.com' \
ROUTER_API_TOKEN='<router-user-token>' \
node scripts/smoke/grok-oauth-real.mjs
```

可选变量：

- `TOKENSWITCH_GROK_MODEL`：覆盖默认 `grok-4.6`。
- `TOKENSWITCH_GROK_MEDIA_SMOKE=1`：额外执行一次短图片生成；运行前必须已显式 bootstrap 或持久化 `image_generation` evidence。
- `TOKENSWITCH_REAL_TIMEOUT_MS`：单请求超时，范围 1 秒到 5 分钟。
- `EVIDENCE_FILE=/tmp/...json`：写入脱敏结果摘要。

脚本依次通过同一个 Share URL 检查 models 元数据、Responses JSON/SSE，以及 OpenAI Chat 非流式/流式。Chat 检查严格要求非流式 `created` 为正整数，并要求所有流式 chunk 的 `created` 合法且流内一致，同时观察到 `finish_reason`、usage 和唯一 `[DONE]`。该 probe 不证明受控 401/429/version/catalog/replay/decoy 路径，不能生成 live receipt。

真实关闭门禁时，分别以 `inference`、`media`、`remote_compaction` 运行私有 receipt validator：

```bash
TOKENSWITCH_GROK_REAL_OPERATION=inference \
GROK_INFERENCE_REAL_RECEIPT_FILE=/secure/grok-inference.json \
node scripts/smoke/grok-real-receipt.mjs
```

三次运行都要求 `RUN_REAL=1`、控制面和 Share URL、固定 `GROK_OAUTH_TEST_ACCOUNT`、operation 对应的 Provider/Share/model、`TOKENSWITCH_GROK_SIGNED_USER`、`TOKENSWITCH_GROK_SESSION_ID`、`TOKENSWITCH_GROK_TURN_INDEX`，以及仓库外权限 `0600` 的私有 receipt。validator 绑定当前 target commit、Provider revision/runtime、Account auth/token generation、Share revision、签名用户 namespace、精确 model/session/turn 和 fresh catalog；同时逐项核对 checks、body hashes、measurements、恢复决策、decoy 计数与 secret scan。fixture 只能得到 `contract_verified/live_pending`，三个 operation 不互相继承。

三个 operation 在末次 Account/Provider/Share 复核后，还会经同一签名 Share 再读取一次模型目录。两次都必须是允许的权威来源、非 stale 且在接受时刻新鲜；当前完整 `data` 的摘要必须与 receipt 绑定的初次摘要一致。`upstream` 变为 `cache_fresh` 等合法来源变化不要求字面相同，但模型增删、撤下所选模型或失去目录权威会拒绝。分次读取不构成跨控制面/上游原子快照，也不证明真实 xAI entitlement。

私有 validator 对每份目录的所有模型条目还要求非空、无首尾空白且唯一的字符串 ID，不只检查所选模型；其他模型的重复 ID 或缺 ID 同样拒绝。完整 `data` 在摘要前按模型 ID 的精确字符串全序排序，不使用可能将两个不同 Unicode ID 判为相等的语言环境排序；因此 receipt 绑定及末次复核都忽略纯行顺序变化，但模型能力字段变化仍改变摘要并拒绝。此规范化只改变私有证据比较，不改变生产目录顺序或实际 xAI wire。

三个 operation 的私有 validator 都直接核对 Share 原始 `bindings`：Codex App 必须恰好有一条精确的 Grok Provider 绑定，Share 主字段必须与其对应的唯一主绑定一致，且 `enabled=true/status=active`。重复、冲突或停用的 Share 在模型目录请求前拒绝；不得把主字段合成为另一条 binding。控制面多次读取并不构成跨 API 原子快照。

控制面 `GET /api/providers` 的真实投影同时给出顶层 `revision` 和 runtime 内的 `providerRevision`；三项 validator 要求两者都是非负安全整数且相等，并要求 Share `configRevision` 明确为非负安全整数、runtime `runtimeFingerprint` 为非空白字符串。缺字段、不一致、旧式伪造的顶层 `providerRevision` 或空白 fingerprint 均在目录请求前拒绝，不能用回退值补齐 receipt scope。此处只收紧私有证据，不能替代真实账号验收或提供跨 API 原子快照。

三项 validator 还要求 OAuth Account 控制面投影中的 `hasApiKey` 与 `needsRelogin` 都明确为布尔 `false`。缺字段、`null` 或字符串 `"false"` 不能代替真实布尔值，均在 Provider 和模型目录请求前失败关闭；这不改变生产账号路由，也不证明 xAI 账号接受性。

`inference`、`media`、`remote_compaction` 的目录证据都须在验收结束时仍满足两小时新鲜窗口与最多五分钟的未来时钟偏差。validator 在末次 Account/Provider/Share 绑定复核后重查同一目录时间戳；即使取得目录时尚未过期，只要复核期间过期也拒绝。此规则仅约束私有 receipt 验收，不修改生产 Grok 目录缓存 TTL；末次复核也不是跨 API 原子事务。

三项 receipt 的 `recordedAt` 也须在最终接受时仍处于 24 小时窗口。validator 在内容校验时及末次绑定复核后，以同一接受时刻检查 receipt 和目录；复核期间任一证据过期即拒绝该 operation。此项不改变 receipt schema v1/revision 1，也不自动开启 remote compaction。

私有 receipt 在控制面请求前由同一只读描述符限量读取。读取前后比较 dev/inode、链接数、大小、权限及纳秒级 mtime/ctime；普通同 inode 原位改写若改变这些元数据，会在发网前脱敏拒绝。元数据复原或精确并发写入下的原子快照不由此证明，离线 fixture 亦不构成真实 xAI 接受性。

最终接受前还会重新解析配置的 receipt 路径，并将当前文件的 dev/inode、链接数、大小、权限及纳秒级 mtime/ctime 与读取后的指纹比较。控制面校验期间若换成另一文件，或原文件被等长原位改写并留下元数据变化，验收失败关闭。末次检查不是跨 API/文件系统原子事务，恶意元数据复原及检查后的变化仍需由受控私有文件位置和运行环境防护。

末次复核还会经 `O_NOFOLLOW` 只读描述符重读至多 1 MiB 的完整 receipt 原始字节及 EOF，并与初始快照逐字节比较；读前、读后和配置路径的文件身份继续核对。inference、media、remote_compaction 三项对抗 fixture 在控制面请求期间等长改写文件、让末次元数据读取返回旧值时，旧流程会错误接受，现在均脱敏拒绝。元数据伪装仅验证指纹不能代替内容比较，不代表普通用户能恢复真实 `ctime`；末次检查后的竞态、跨 API 原子性和真实 xAI 接受性仍未获证明。

GR-N4 的历史记录保留当时默认 `0.2.111` 与参考 Build `1.0.40` 的比较。2026-10-25 用户报告的明确 version-rejected signal 已用于将默认版本提高到上游给出的最低值 `1.0.13`；该修复不代表新版本已通过本仓库的真实验收。同一个固定 Account 的 catalog/inference 接受证据仍需补齐，`x-grok-conv-group-id` 仍必须单独证明接受性和 Share/Account 隔离。静态 UUIDv5 向量只能验证派生算法，不能把状态提升为 live，也不能授权发送新 header。

`remote_compaction` receipt 只证明上游协议证据，绝不自动开启运行时。即使 receipt 验证通过，`runtimeEnabled=false` 仍保持不变，后续还必须独立完成 scope、versioned AEAD、TTL、失败语义与降级设计评审。缺少任一输入或 receipt 时仅输出 `blocked_inputs/live_pending`。

401 强刷、WS handshake/fallback、429/cooldown、version gate 和“不跨 Provider”需要受控上游故障或抓包环境，不能由正常成功 smoke 证明，按 `docs/acceptance/real-acceptance-runbook.md` 单独留证。

## 非目标与剩余风险

- 不实现多账号调度、轮询、权重、健康 failover 或 quota spillover。
- 不实现 grok.com Web cookie 反代，不迁移 Grok Web、Tauri、Skill、MCP 或 Desktop 行为。
- 不启用 remote compaction；本地 reasoning replay 不是远程压缩、摘要服务或跨账号历史。
- 不因参考项目使用 Build `1.0.40` 或 `x-grok-conv-group-id` 就更新生产身份；GR-N4 在固定账号证据齐备前保持 `live_pending`。
- 不允许生产配置任意 OAuth、WebSocket、models 或 inference upstream。
- 本地 mock 测试不能证明真实 xAI OAuth、订阅权限、模型、媒体、WebSocket 和限流语义可用。
- Capability evidence 证明某账号曾成功使用能力，不保证其订阅未来始终保有该能力；真实 403/429 和 entitlement 变化仍需告警与人工处理。
- persistence degraded 期间若宿主机在重试成功前崩溃，内存中的最新旋转 token 可能丢失；fail-closed readiness 和数据面门禁只能缩短风险窗口，不能替代可靠磁盘。


## R4：重提交差分与进程资源归属（2026-10-27）

已只读复核推荐 grok2api 的 `e2fd7ab4` 与 sub2api 的 `ab99d56e` 提交态，后者六项未提交修改排除。参考 Build gateway 在逻辑请求外生成 Idempotency-Key，turn transient counter 可跨 selector 尝试；525/526 是排除项。目标维持当前固定绑定恢复合同：不新增自动 Idempotency-Key 或 x-grok-transient-retry，不把 5xx 转成新的生成重放。回环反例覆盖 500/503/525/526 各一次 POST，也拒绝把客户端自报的两个 header 当成受信任计数。401、明确 proof 拒绝与 WS→HTTP fallback 保留原预算和提交边界。Web/SSO consent/Imagine、质量重试/封号与本地 95% 额度 gate 未迁入；新 header 的同 rail 接受性仍缺真实回执。

原请求预算继续覆盖媒体/流/重放临时工作集；进程父预算另接入 replay proof/CAS 占位、媒体任务共享与候选快照、模型目录和 OIDC/JWKS 缓存。replay 使用有界 B-tree；新 scope 无法预留时按可选 cache miss 处理，失败的替换移除旧 proof。缓存与请求 proof clone 是两个 owner。JSON 编码大小用有限计数 writer，不先创建整份序列化副本。

媒体归属仍是 schema 4、最多 4096 项；实时读取和持久化任务共享不可变 Arc 快照，候选表在复制条目前独立预留。最后 Arc drop 才释放对应账目；容量或写盘失败保留原表，本地容量故障按 capacity shed 记录，不罚账号、不重新生成。若上游已创建任务而本地归属提交失败，仍返回失败且不透明重放；这不是上游/磁盘的原子事务。模型目录 payload 共享 Arc，保留原 128 项/身份代际门槛；拒绝新目录时返回非认证、不可自动重试的本地 503，旧授权不复活。OIDC/JWKS 各最多 8 项，父预算不足只跳过新缓存，当前文档仍须通过原有验证；不把容量当作凭据撤销。

默认父预算仍只观测。稀疏树/JWK 元数据按保守逻辑字节估算，缓存惰性过期；控制面解析/持久化序列化 scratch 和一般账号/config 存储并未因此全部计入，也无本类 RSS、生产容量或提速测量。HTTP firstTokenMs 从本次 attempt 完成绑定/并发准入后、adapter/auth refresh 前计时；WS 从 UsageTurn 开始计时，晚于 HTTP 鉴权及物理连接准备；媒体另从执行入口计时。本类未增加完整 milestone 或成功 socket-write 计量。三个 operation 的真实 receipt 仍独立 live_pending，未提交实现仍 implementationCommit=null。完整检查和同步范围见增强计划 §20.6。


Grok R4媒体快照的提交后错误对账采用临时plain store/value读取，不再为确认已提交数据申请第三份resident快照。新增预算已由live/candidate占满的提交后错误回归；临时对账/序列化scratch仍不属于完整父预算覆盖。此前完整Rust编译主动中断，不计为通过，修复后的最新验证范围见计划§20.6。

CORE-03统一时间观察已接入Grok HTTP、每回合原生WS/HTTP回退及图片/视频独立入口，当前验证状态见计划§20.10.4。HTTP从转发入口计时，媒体从请求预算建立后计时，WS从response.create数据帧计时；均不包含此前API收包和鉴权。Provider/surface/phase/result标签有限且静态，不使用账号、会话、任意path或模型文本。

ping/private control、空delta、图片connected/heartbeat和纯progress不记为首内容；完整Responses终态中的有效内容、图片结果及有效视频提交task id可单独观察。视频status响应结束仅表示本次查询完成。统一计时不改变既有first_token_ms、usage、成功、健康、deadline或恢复策略；图片带内错误的计时failed不重写原HTTP/JSON决策。HTTP body handoff不等于socket写成功；WS仅把本地sink的成功完成记为writer完成，语义终态、取消及最后已核算owner释放分别记录。新观察不放宽三项operation的live_pending或remote compaction设计门禁。


## R5 GR-01 differential evidence (2026-11-10)

`assets/contract/r5-grok.json` freezes grok2api CLI/media and sub2api idle committed sources with ten local contract groups. The shared lifecycle-only first-semantic deadline regression now explicitly includes Grok as well as Codex. A fragmented loopback case preserves long reasoning and duplicate text exactly while the downstream delays body polling; it checks a single submission and last-owner release, not socket-write completion or deployment throughput. Existing media, terminal, cancellation, generation and capacity contracts are reused. No new production wire defect was established.

The reference sub2api idle helper treats missing upstream data as idle and permits replay/failover after writing. That policy is not adopted: Server retains its existing semantic deadlines, recovery budgets and fixed identity. CLI OAuth and Web SSO remain separate. Media create/poll/cancel and remote compaction require independent receipts; chat success does not grant those operations. All real operations remain live_pending. Actual validation is recorded in enhancement plan §22.13.
