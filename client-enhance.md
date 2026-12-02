# cc-switch-server 订阅账号反代对比与增强计划

2026-12-02 对照了 `/data/projects/proxy` 下 20 个本地参考仓与 `/data/projects/cc-switch-server`（包名 `tokenswitch-client`）。分析起点为 `8335f2be4276`，当时工作区已有部分供应商修复。分析沿着固定账号的实际请求路径，核对登录与刷新、模型准入、发包、流结束、工具续轮、错误恢复及用量。11 月已经修复的 Qoder 流终态、公共 SSE 行尾、Copilot 输出上限和 Grok 429 窗口作为回归对照。[基线提交](https://github.com/Xiechengqi/tokenswitch-client/commit/8335f2be4276acfe3ca4a63ca217e14f13f49eb6) · [前轮实施记录](tokenswitch-client-enhance.md#enhance-subscriptions-20261130) · [产品覆盖](docs/provider/coverage.md)

## 2026-12-02 实施结果

基线与工作区共复现 11 项问题。9 项 P1 影响生成内容、工具续轮、Share 可用性或用量记录。2 项 P2 分别影响 Copilot 的套餐预判和 Codex 断流后的响应关联。下表按请求路径给出修复及回归入口。当前集成基线为 `89c7350`，相对于分析起点 `8335f2b` 新增的提交是独立的租户工作区聊天删除。

| 供应商及问题编号 | 已实现的行为 | 离线复核入口 |
| --- | --- | --- |
| Antigravity IDE、Agy CLI、Google Gemini Key、Custom Gemini Native（1、5、9、11） | 逐候选验证流终态。IDE 与 Agy 继续读到 EOF，同一候选的迟到正文、工具或矛盾终态触发协议错误，其他候选、引用和用量可继续到达。续轮只从可唯一归属、正常停止的候选恢复签名。v1internal 原生分段保留检查点，日志记为 `incomplete`。缺检查点或投影到 Claude 时报告协议错误；已交付的前缀保留。累计用量逐字段合并，显式零生效。 | [四入口分块转发](src/proxy/forwarder/r5_timing_tests.rs) · [两通道续轮、分段与稀疏用量](src/proxy/forwarder/antigravity_r5_tests.rs) · [先读正文再放行尾帧](src/proxy/forwarder/antigravity_native_tests.rs) |
| CodeBuddy、WorkBuddy 国内与国际（2、3） | 一次生成须收到合法 choice 结束原因、唯一 DONE 及正常 EOF。缺结束原因时，整包返回 502，流保留前缀并交付失败事件，最终日志均为 502。两产品 × 两站 × 三入口 × 两模式分别重放缺终态和分帧用量，共 48 组。原始输入 11、缓存 3、输出 7，对应非缓存输入 8、Responses 总计 18。 | [48 组 Share 转发](src/proxy/forwarder/codebuddy_http_tests.rs) · [工具执行前参数校验](src/proxy/codebuddy/tool_contract.rs) · [WorkBuddy 本地金额账本](src/proxy/forwarder/workbuddy_value_tests.rs) |
| Kiro、Amazon Q（4） | Kiro 工具结果保留文本与具名引用的顺序，复用普通工具的名称映射。当前引用校验声明，历史引用可在后来移除 schema 后重放。Amazon Q 的端点缺少原生引用证据，收到这种请求时在生成前给出 400。 | [当前轮、历史轮与长名称](src/proxy/kiro.rs) · [两个端点的实际发送次数及正文](src/proxy/forwarder/kiro_feature_tests.rs) |
| Grok OAuth（6） | 上游 502、503 只影响当次请求。两个 Share 依次访问同一账号时，第二次可直接恢复。上游明确返回 429 时，仍按该账号的 Retry-After 或耗尽窗口阻断所有相关 Share。 | [两份 Share、两次请求及多窗口对照](src/proxy/forwarder/grok_r6_tests.rs) |
| Qoder Global OAuth、Global PAT、CN OAuth（10） | 明确禁用的资源包保留在明细中，可支配余额、容量、耗尽和限流恢复只看可用桶。桶全部禁用时余额未知，保留有效限流。旧字段缺省沿用既有行为，新的耗尽快照保留原有的较晚期限。 | [可用与禁用桶矩阵](src/clients/oauth/quota.rs) · [三条凭据路径、序列化重读与 Share 准入](src/clients/oauth/qoder.rs) |
| GitHub Copilot（7） | 模型目录保留 `billing.restricted_to`。按账号、GitHub 域及凭据代次读取官方计划和 SKU，同账号的并发查询合并。已知不匹配的模型从发现结果移除，发送前重新检查已准备的请求；权益仍未知时，对外报告 `planStatus=unverified`，由已认证上游裁决显式请求。 | [目录冲突与套餐](src/clients/oauth/copilot_models.rs) · [并行发现、生成次数和准备后降级](src/proxy/forwarder/copilot_native_tests.rs) |
| Codex HTTP OAuth（8） | 仅从本次尝试最终交付的 Responses 生命周期事件采集 ID 和模型。在 EOF、传输错误及容量错误的本地 `response.failed` 中按已知字段回填。工具 item、被丢弃的重试前缀和其他响应不参与。 | [中断前后与容量重试转发](src/proxy/forwarder.rs) · [缺字段及冲突 ID](src/proxy/response_semantics.rs) |
| Claude OAuth | 为 Messages 增加 `safeguard_results` 的兼容性回归，核对整包字段、SSE 的 `message_delta.delta`、工具 ID、出站 safeguards 及 beta。 | [Claude 原生端到端夹具](src/proxy/forwarder/claude_r5_tests.rs) |

Cursor、Trae、Ollama、Kimi、DeepSeek、OpenCode Zen，以及静态套餐和其余账号类型的依据逐项列在下方矩阵。自动续段、跨区或原生新端点、实际 credits 扣费和实验标签的升级继续使用「需补证的能力」中的逐操作条件。参考仓版本、离线测试和账号线上权益分别记录。[逐类对照](#逐类对照) · [需补证的能力](#需补证的能力) · [协议证据](PROTOCOL_EVIDENCE.md)

### 整体复核

- **Copilot 套餐与目录。** 发现 API、内部模型 ID 列表和发包前检查都消费同一套餐判断。复核时发现只过滤 API 描述符会留下内部模型 ID。现在对外返回的两份列表同时过滤，原始目录仍以该账号和凭据代次为键保留，套餐升级后可重新筛选。[目录过滤](src/clients/oauth/copilot_models/resident.rs#L78) · [发现、生成与降级回归](src/proxy/forwarder/copilot_native_tests.rs#L1330)
- **工具和流错误。** Amazon Q 的回环使用含 `defaultModel` 的本账号目录，分别计数目录查询和生成，确保 400 确实来自工具引用检查。Buddy 的有效工具样本带 `finish_reason=tool_calls`，另用缺业务终态样本核对失败。Gemini 的候选校验一旦拒绝非法尾帧，之后的收尾也报告失败。[Amazon Q/Kiro 回环](src/proxy/forwarder/kiro_feature_tests.rs#L441) · [Buddy 工具夹具](src/proxy/codebuddy/tool_contract.rs) · [Gemini 候选校验](src/proxy/gemini_semantics.rs)
- **既有兼容性用例。** 更名后的 Router 使用 `tokenswitch-router-ingress-v2`，Server 的 v1 兼容窗口使用同前缀的 v1 域。两个固定测试向量仍按旧域计算。按相同的测试密钥和载荷独立重算两份向量。SQLite 的旧写入测试继续执行 v10 形状的插入与更新，重复迁移后与仓库声明的当前版本核对，再验证失败请求的统计。[签名向量](src/clients/router/ingress.rs#L396) · [SQLite 历史写入](src/repository/server_sqlite/history_tests.rs#L124)

### 离线验收

| 检查 | 结果 |
| --- | --- |
| 完整 Rust 测试 | 最终工作区运行 `RUST_MIN_STACK=67108864 cargo test --locked --offline --jobs 1 --no-fail-fast -- --test-threads=4`。5,016 项通过，0 项失败，7 项按仓库默认设置跳过。通过项包括 4,871 项库测试、1 项二进制测试、142 项 API 合同，以及 Cursor 夹具和租约协议各 1 项。跳过项涉及 Ollama 实号、隔离内存环境、指定 Bun 运行时和性能基准。 |
| 编译、格式与静态分析 | `cargo check --locked --offline`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、对含 `include!` 文件的全量 rustfmt 检查及 `git diff --check` 均通过。 |
| 后端静态审计 | `node --test scripts/audit/*.test.mjs` 通过 2,093 项。Provider Phase 0 的 6 项包含在此总数内，另以 `TOKENSWITCH_ROUTER_ROOT=/data/projects/cc-switch-router` 校验了 19 个写入点及 Router 兼容清单。 |
| 产品与文档 | 产品覆盖生成物、静态 UI 注册矩阵、协议桥接、Token Market 解耦、文档索引和来源审计通过。按本地 Git 提交逐一核对了文中的 107 个固定提交链接。 |

本轮验收使用本地 HTTP/SSE 回环、内存或临时 SQLite 库和静态合同。线上计量与权益的验收条件列在文末。[需补证的能力](#需补证的能力)

### 产品覆盖口径

| 核对口径 | 当前值和解释 |
| --- | --- |
| 账号、Provider 与 App | 账号管理枚举 23 类。17 类持有推理凭据（16 类原生 OAuth 加 DeepSeek 导入），6 类账号记录用于兼容元数据（Cursor SDK Key、Ollama Cloud、Bedrock、NVIDIA、DeepSeek API 的推理凭据由 Provider 持有，另有只读的退役 Gemini CLI）。产品要求覆盖 29 个 ProviderType、49 个 ProviderType/App 组合，其中 Claude 26、Codex 20、Gemini 3。UI 审计另报 53 个 UI 组合、17 个账号中心条目。[账号枚举](src/domain/accounts/managers.rs#L1036) · [覆盖表](docs/provider/coverage.md#L11) |
| 产品族与 Profile | Registry 登记 40 个 family、93 个 Profile、29 个 driver。76 个 Profile 允许创建（72 个可见、4 个隐藏 Web），另有 17 个仅供既有记录。标为 experimental 的 67 个由 51 个可见可创建项、4 个隐藏可创建项、12 个历史项组成。[Registry](assets/contract/provider-registry.json) |
| Gemini 客户端 API | 可创建且可用的四类为 Antigravity IDE OAuth、Agy CLI OAuth、Google Gemini API Key、Custom。前三类各占一项 ProviderType/App 组合，Custom 通过 Profile 和 driver 的组合额外开放。Custom 的四种上游是 Gemini Native、Anthropic Messages、OpenAI Chat、OpenAI Responses，计数、嵌入等动作按绑定驱动判断。旧计划的 61 个组合已随入口收敛而过时。[绑定和动作](src/domain/providers/gemini_ingress.rs) |
| 验证等级 | 操作证据索引共 242 条，233 条夹具、9 条历史，242 条均为 `live_pending`。按操作分为 232 条 forward、8 条 test、2 条 discovery。本文另列模拟上游的实际观察。[操作证据](assets/contract/provider-conformance-evidence.json) |

## 实施前的工作区快照

| 项目 | 开始实施时的源码与离线结果 | 当时确定的验收工作 |
| --- | --- | --- |
| 1 · Antigravity 工具签名 | 流与整包已按候选索引收集，普通 `STOP` 才允许补签。按工具历史匹配出多个候选时放弃回填。两条 OAuth 通道均已通过“下一次上游实际收到哪个签名”的回归，重复调用 ID、候选缺终态或被过滤也有覆盖。[收集](src/proxy/antigravity_replay.rs#L1241) · [唯一匹配](src/proxy/antigravity_replay.rs#L574) · [两通道回环](src/proxy/forwarder/antigravity_r5_tests.rs#L383) | 保留这组回归。第 5 项改读取时机、第 9 项区分分段后，再验候选签名按时发布及取消后的缓存。 |
| 2 · Buddy 结束判定 | 解码器要求合法 `finish_reason`、唯一 `[DONE]` 和干净 EOF，整包聚合器移除了默认 stop。用基线的 24 组缺终态输入复测，12 个非流请求得到 502，12 个流请求交付前缀后发出错误，日志均记 502，每组只生成一次。[解码器收尾](src/proxy/codebuddy.rs#L423) · [合法结束原因](src/proxy/codebuddy.rs#L869) | 将两产品 × 两站点 × 三入口 × 两模式的异常样本纳入常规回归，覆盖已交付的前缀和完整工具参数。 |
| 3 · Buddy 分帧用量 | 整包聚合器已按字段合并。重放 24 组 11 / 3 / 7 样本，三入口的日志均有非缓存输入 8、缓存读 3、输出 7，Responses 总量恢复为 18。[累计快照合并](src/proxy/codebuddy.rs#L1240) · [嵌套字段合并](src/proxy/stream_transforms.rs#L3555) | 固化显式零、重复快照、消费记录与 Share 对账。金额验收要有可归属的扣减记录。 |
| 5 · Gemini 候选终态 | 单测验证同一候选结束后拒绝迟到正文、接收独立引用和 usage。四入口的正式转发回归仍失败。IDE / Agy 另有按单帧终态提前结束读取的分支，分块到达的元数据会受影响。[候选校验](src/proxy/gemini_semantics.rs#L156) · [四入口回归](src/proxy/forwarder/r5_timing_tests.rs#L1384) | 先修读取结束条件。各入口的分块实测见下表。 |
| 4、6、7、8 · Kiro、Grok、Copilot、Codex | 当前构造器仍将工具引用文本化，Grok 仍把普通 5xx 写作账号限流，Copilot 描述符仍省略套餐约束，Codex 两个本地失败帧构造器仍缺少已交付的身份。[Kiro](src/proxy/kiro.rs#L1745) · [Grok](src/proxy/grok.rs#L1439) · [Copilot](src/clients/oauth/copilot_models.rs#L314) · [Codex](src/proxy/forwarder.rs#L34100) | 按第 4、6、7、8 项的正反例分别实施。 |

**第 5 项的分块结果。** 上游发出候选 0 的正文及 `STOP`，确认第一个客户端数据块已经交付后，才放行一个尾帧。与把若干帧写进同一块的测试相比，这个次序能检出转发器是否继续读取。五种尾帧各测四个入口，共 20 组，每组上游生成 1 次。错误发生时 HTTP 头已经提交，表中的 502 是 RPC 错误码和最终请求日志的状态。[正式转发夹具](src/proxy/forwarder/r5_timing_tests.rs#L1384) · [已有整块 grounding 夹具](src/proxy/forwarder/antigravity_r5_tests.rs#L59)

| 单独到达的尾帧 | Google Gemini Key、Custom Gemini Native | Antigravity IDE、Agy CLI 的 Gemini 入站 |
| --- | --- | --- |
| 同一候选的新正文，或将结束原因改为 `MAX_TOKENS` | 均拦截，发出 Google RPC 错误，日志 502 | 客户端只看到首块，尾部无 RPC 错误，日志 `completed/200` |
| 独立 `usageMetadata`，输入 11、输出 7 | 客户端收到两字段，日志也记录 11 / 7 | 客户端和日志均缺少两字段 |
| 已结束候选的独立 `citationMetadata` | 引用 URI 送达 | 引用 URI 未送达 |
| 候选 1 的正文及 `STOP` | 候选 1 送达 | 候选 1 未送达 |

公开 Google Key 与 Custom 的 `http.gemini_native` 驱动都启用了等待 EOF 的观察器。v1internal 经过通用终态探测器时，只要单个上游事件中出现的候选都带结束原因，探测器就能置位 `Completed`。流主循环随后可直接进入收尾，因此后续网络读取没有发生。修复位置包括主循环和探测器。在现有取消、空闲和总时限内继续读取其他候选和合法元数据。独立保留已完成候选的提前签名发布条件。验收时对同一组输入分别采用合块、分块、跨事件边界切块，并核对客户端收到的字节、RPC 状态和最终日志。[公开 Native 选择](src/proxy/forwarder.rs#L4733) · [等待 EOF 的分支](src/proxy/terminal_detector.rs#L351) · [单事件终态判定](src/proxy/terminal_detector.rs#L366) · [主循环结束读取](src/proxy/forwarder.rs#L6050) · [既有提前续轮](src/proxy/forwarder.rs#L42673)

## 基线提交上复现的八项问题

以下实际结果对应提交 `8335f2be4276`。前表记录了同一条件在实施起点的变化。基线代码链接固定到该提交。

### 1. Antigravity 两条 OAuth 通道混合不同候选的工具签名 · P1

一次 Gemini 响应可用 `candidate.index` 标识候选，每个事件中的数组位置可以重新从 0 开始。本仓主解析器按索引维护结束状态。签名收集器每次取 `candidates.first()`，把各事件的 parts 合并到同一份 content。后到的独立签名可以补给紧邻的无签名工具调用，所取候选带非空 `finishReason` 即可提交缓存。账号、凭据代次和 Share 校验都能通过，因为这次混合发生在**同一请求内**。[候选结束状态](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/gemini_semantics.rs#L85) · [签名归属](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/antigravity_replay.rs#L689) · [收集入口](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/antigravity_replay.rs#L1315) · [发布缓存](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/providers/antigravity/mod.rs#L645)

回环使用 `0: functionCall(call-a, lookup)` → `1: 独立签名 + STOP` → `0: STOP`。两条 OAuth 通道均在下一次 `functionResponse(call-a)` 的**上游请求体**中发出了候选 1 的签名。对照组把签名和 STOP 都放在调用所属的候选 0，只需两帧即可正确恢复。两种通道 × 两种签名归属共四组，每组两次生成。断言位置是第二次发包的 `/request/contents/1/parts/0/thoughtSignature`。CLIProxyAPI 的结束探测和 Manager 的收集逻辑也会读数组首项，不能直接拿这段代码修复。[参考结束条件](https://github.com/router-for-me/CLIProxyAPI/blob/52532d8f3d082d21360a192c6d76c8783847de97/internal/runtime/executor/antigravity_reasoning_replay.go#L750) · [参考收集](https://github.com/lbjlaq/Antigravity-Manager/blob/148838519e12b2f27aec227a4e789e9bacde2f49/src-tauri/src/proxy/mappers/gemini/collector.rs#L114)

**实施与验收**　让流式与整包回放共用候选键和可发布终态。按上一轮的候选及可用的工具 ID、名称、参数匹配续轮，只补回能唯一归属的签名。单候选缺省索引兼容现有回复。多个候选归属不明时跳过自动补签，对稀疏或极大索引按缓存预算设限。保持单候选已完成但连接仍开着时的续接，以及缓存限额、过期和代次校验。回归覆盖候选交换顺序、同名调用、同一 ID 在不同候选重现、未结束和过滤候选、刷新后迟到的帧。验收直接检查下一次上游请求体。[原有提前续接回归](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/forwarder.rs#L42670)

### 2. CodeBuddy / WorkBuddy 会把缺少结束原因的回复交付为成功 · P1

上游返回一个含 `delta.content="partial"`、`finish_reason=null` 的 choice，再发 `[DONE]` 和正常 EOF。两种产品、两个站点各测三种入口和两种响应模式，共 24 组，每组只产生一次上游生成。HTTP 均为 200。三个非流式入口都把缺少业务终态的回复标为成功，流式入口之间也出现分歧。[解码器收尾](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/codebuddy.rs#L423) · [整包默认 stop](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/codebuddy.rs#L1100)

| 客户端入口 | 非流式实际结果 | 流式实际结果 |
| --- | --- | --- |
| Chat Completions | 聚合器补出 `finish_reason="stop"` | 转发片段和 `[DONE]`，没有 choice 结束原因，请求日志记 `completed` |
| Claude Messages | `stop_reason="end_turn"` | 已交付文本，随后发 `error` |
| OpenAI Responses | `status="completed"` | 已交付文本，随后发 `response.failed` |

Hub 的聚合器也把默认 finish 设为 stop，cli2api 以 DONE 结束读取。本仓的 Ollama Chat 已能区分 choice 结束和传输结束，提供了更合适的内部对照。[Hub 聚合](https://github.com/niyouqianma/workbuddy2api-hub/blob/b14108926feb5bf8b00755692d59944a38faff37/wb_proxy.py#L20989) · [cli2api 聚合](https://github.com/caigee-cmd/cli2api/blob/845a4953814d497f13825255e2d8b52c4a84e98d/internal/providers/workbuddy/sse.go#L39) · [Ollama 双重终态](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/ollama.rs#L11)

**实施与验收**　在 Buddy 共享解码层同时要求合法的 choice 终态、唯一 DONE、干净 EOF。对 stop、tool_calls、length、content_filter 逐项保留原义，继续允许独立 usage 尾帧。缺少业务终态时，非流式返回上游协议错误，已提交的流通过所属协议报告失败，日志记失败并保留已观测用量。现有单测允许纯 DONE 后正常 EOF，要同步调整该断言，保留其对重复 DONE、DONE 后业务数据的检查。在上述 24 组外再验纯 DONE、role-only、工具参数未闭合和重复终态，上游生成始终为 1 次。[现有终态断言](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/codebuddy.rs#L1640) · [现有三入口回环](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/forwarder/codebuddy_http_tests.rs#L1264)

### 3. Buddy 非流式聚合覆盖先前的用量字段 · P1

同一合法文本回复先发 `finish_reason=stop`，再用两次 `choices=[]` 分别报告 `prompt_tokens=11, prompt_tokens_details.cached_tokens=3` 和 `completion_tokens=7`，最后 DONE 和 EOF。两产品、两站点、三种入口和两种响应模式共 24 组。[整块覆盖位置](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/codebuddy.rs#L1205) · [聚合调用链](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/forwarder.rs#L22236)

| 观察位置 | 流式 | 非流式 |
| --- | --- | --- |
| Chat Completions | 两个独立 usage 帧都交付 | usage 仅剩 `completion_tokens=7`，输入和缓存字段缺失 |
| Claude Messages | 非缓存输入 8、缓存读 3、输出 7 | 输入 0、输出 7，缓存读 3 丢失 |
| OpenAI Responses | 总输入 11（含缓存 3）、输出 7、总计 18 | 输入 0、缓存 0、输出 7、总计 7 |
| 三入口请求日志 | 非缓存输入 8、缓存读 3、输出 7 | 输入和缓存读均为空，输出 7 |

非流聚合逐包替换整个 usage，最后一个仅含输出的快照覆盖前面的输入。金额还经过单独的 `raw_usage` 观测路径，本轮没有金额账本的差额证据。[原始计量观测](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/forwarder.rs#L21672) · [Buddy 字段口径](docs/provider/codebuddy-oauth.md)

**实施与验收**　按字段合并同一次调用的累计快照，区分缺失和显式零，保留最新有效值。沿用 Buddy 已验证的缓存别名和包含关系，让客户端、请求日志和计量各自从同一组可归属字段投影。用上述 11/3/7 样本、重复整包、显式零、稀疏尾包、冲突字段、错误中携带用量分别验收。检查 Share 金额账本是否受影响，只能依据可归属的真实 token/credits 记录断言金额。Qoder 的逐字段写回和本仓 WorkBuddy 金额夹具可复用。[Qoder 累计快照](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/qoder.rs#L550) · [WorkBuddy 计量测试](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/forwarder/workbuddy_value_tests.rs)

### 4. Kiro 丢失 ToolSearch 结果中的工具引用 · P1

`tool_result.content=[{"type":"tool_reference","tool_name":"look"}]` 会被转成上游 `[{"text":""}]`。在引用前后加入文本，结果只有 `before\nafter`。使用正式请求构造器，当前轮、历史轮分别重放，两种输入的四个组合均得到该结果。工具调用与结果 ID 配对仍存在，因而调用方没有收到参数错误。kiro.rs 会保留结构和相对顺序，对当前轮的引用校验工具定义，同时允许历史轮在后续请求未重声明 schema 时回放。[本仓构造](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/kiro.rs#L642) · [文本化位置](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/kiro.rs#L1745) · [参考转换与校验](https://github.com/ZyphrZero/kiro.rs/blob/9e7718383f0c2c5c2cc4649d885f20873dcaa8a2/src/anthropic/converter.rs#L1526) · [参考历史回归](https://github.com/ZyphrZero/kiro.rs/blob/9e7718383f0c2c5c2cc4649d885f20873dcaa8a2/src/anthropic/converter.rs#L5390)

**实施与验收**　先将无法保真的输入显式报告给调用方。对已证实能承载引用的 Kiro 端点，复用本仓工具名称映射，在原位置写出具名引用。验证纯引用、混合文本、长名称映射、当前轮缺 schema、历史轮已卸载 schema、普通工具结果与图片。合法形状核对最终请求 JSON，拒绝形状的上游生成数为 0。Amazon Q 共用部分转换，分别取得其支持依据，再启用相应原生形状。[本仓工具映射](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/kiro/tool_bridge.rs) · [Q 区域与 origin](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/domain/providers/amazon_q.rs)

### 5. Gemini 原生流允许已结束候选继续产生正文 · P1

用 Google Gemini API Key 的正式转发入口发出 `index=0, text=early, finishReason=STOP`，再发同索引 `text=later`。两段均交付，日志为 `completed/200`。把第二帧改为同索引的 `MAX_TOKENS`，两种互相矛盾的结束原因均交付，日志变为 `incomplete/200`。对照中，第二个候选正常生成、全局 usage 单独到达，均正确完成。根因是 `GeminiTerminal::observe` 记录了 `finished`，后续仍可更新该候选，截断状态还会影响整个请求。[本仓候选状态](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/gemini_semantics.rs#L85) · [公开入口回环基础](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/forwarder/r5_timing_tests.rs#L960) · [参考 length/filter 语义](https://github.com/anomalyco/opencode/blob/cd0d037d68f389230c6452f846b3a43635cf2bf9/packages/ai/test/provider/gemini.test.ts#L1790)

**实施与验收**　把结束原因保存在候选索引下，提交异常帧前先校验。同索引晚到的正文、工具或矛盾终态应得到协议错误。保留其他候选的正常输出、全局 usage 及有原协议依据的迟到 grounding/citation 元数据。已发前缀保持可读，并产出 Google RPC 错误或相应下游失败事件。分别验公开 Key、Antigravity IDE、Agy 和 Custom 的 Gemini Native 绑定。整包、分块、跨 chunk 的状态一并复核。此项与第 1 项可以共用候选索引规则。[本仓聚合](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/streaming.rs#L83) · [晚到 grounding 的对照](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/forwarder/antigravity_r5_tests.rs#L58)

### 6. Grok 上游短暂 5xx 会让固定账号的下一次请求收到本地 429 · P1

direct OAuth 遇到任意 5xx 时，`parse_cooldown_until_ms` 给出两分钟时限。转发层把它写入绑定账号的 `rate_limited_until`。Share 在发送下一次独立请求前读取该字段，以 `account_rate_limit` 拒绝。健康探测侧已经能分别表示 `upstream` 和 `rateLimit`。[状态码映射](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/grok.rs#L1439) · [账号写入](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/forwarder.rs#L20822) · [账号判定](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/domain/accounts/store.rs#L494) · [Share 读取](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/domain/sharing/model_health.rs#L522) · [健康类别](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/api/provider_health_scheduler.rs#L1594)

回环四次分别使用新的固定账号和 Share。每组同一模型连续发起两次独立的 Responses 请求，上游第一次返回表中状态，若收到第二次请求就返回成功。首个错误均无额度或 reset 提示。

| 首次上游状态 | 首次客户端状态 | 紧随其后的客户端状态 | 两次合计到达上游 | 首次请求后的账号期限 |
| --- | --- | --- | --- | --- |
| 502 | 502 | 429 | 1 | 约 120 秒 |
| 503 | 503 | 429 | 1 | 约 120 秒 |
| 400 | 400 | 200 | 2 | 无 |
| 429 | 429 | 429 | 1 | 约 60 秒 |

sub2api 区分服务故障、模型拥塞和额度超限。它对普通 5xx 也设两分钟冷却，随后允许调度其他账号。本仓固定单账号时，同样的冷却会直接中断服务并对客户端报告额度限制。参考价值在于错误分类及作用范围。[参考 5xx 分支](https://github.com/Wei-Shaw/sub2api/blob/ab99d56e9626e6cd731592dae8553c9758a0efa2/backend/internal/service/grok_upstream_failure.go#L172) · [参考 team/model 窗口](https://github.com/Wei-Shaw/sub2api/blob/ab99d56e9626e6cd731592dae8553c9758a0efa2/backend/internal/service/grok_team_rate_limit.go#L58)

**实施与验收**　没有账号级限额证据的普通 5xx 只进入请求错误与 Provider 健康记录。复跑表中四组，502/503 组的首次错误各交付一次，第二次独立请求应能发给同一账号并得到桩的 200。上游的 429 继续按有效 Retry-After、耗尽的 requests/tokens 窗口和既有兜底策略处理。另验凭据轮换、较晚旧期限、多 Share 共用账号，以及首段已交付后上游失败。历史期限若缺少可辨别的来源，按既有 TTL 自然到期，保留已有的真实限额。模型专属额度另外取证。[现有 429 回归](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/forwarder/grok_r6_tests.rs#L398) · [绑定代次写入](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/state.rs#L15880)

### 7. Copilot 模型准入遗漏账号套餐限制 · P2

magpie 的历史目录有同时满足 `policy.state=enabled`、`model_picker_enabled=true`、可用 Messages 端点的模型，另以 `billing.restricted_to` 指定套餐。其测试区分普通个人订阅、教育 SKU、Pro+、商业订阅。目标已有短期 token、域名、端点和目录新鲜度约束，但描述符未保留这组限制。额度刷新把 `copilot_plan/access_type_sku` 存进该账号的 `raw.copilotUsage`。[参考目录样本](https://github.com/yetone/magpie/blob/156725f8a20d3e22ba1d36a4f2cb5e932c26d965/internal/provider/testdata/copilot-models-2026-08-01.json) · [参考 SKU 判定](https://github.com/yetone/magpie/blob/156725f8a20d3e22ba1d36a4f2cb5e932c26d965/internal/provider/copilot_entitlement.go#L14) · [本仓描述符](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/clients/oauth/copilot_models.rs#L314) · [账号快照写入](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/clients/oauth/quota.rs#L5812)

回环让模型仅允许 `business/pro_plus` 且其余条件全部满足。在同一模拟目录下，`individual`、`individual + free_educational_quota`、`business` 三个绑定账号都向模拟 Messages 上游生成了 1 次，桩均回 200。本地提前拦截的预期是个人和教育两组生成 0 次，business 组生成 1 次。参考项目报告其真实上游曾回 400，本轮状态码来自模拟服务。[参考套餐对照](https://github.com/yetone/magpie/blob/156725f8a20d3e22ba1d36a4f2cb5e932c26d965/internal/provider/copilot_plan_models_test.go#L8) · [本仓推理计划](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/state.rs#L17557)

**实施与验收**　在账号目录描述符中保存受限套餐，使用同账号、同凭据代次的官方计划/SKU，以 SKU 区分教育等特例。受限模型遇到明确不匹配应在发现和生成两端一致排除。权益未知或过期时合并同账号的刷新。刷新后仍未知则标记“套餐待核实”，显式请求沿用现有已认证目录与端点准入，由上游确认权益。无限制模型沿用现有路径。magpie 的未知套餐对照同样保留已发现模型。冲突重复行、套餐升降级、GHES/public、目录撤权、准备后权益变化都要复核。明确拒绝的生成数为 0，匹配组为 1。管理页的显示名或根据额度推算的档位仅供展示。[目录去重与冲突](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/clients/oauth/copilot_models.rs#L267) · [现有发送前回归](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/state/copilot_inference_tests.rs)

### 8. Codex HTTP 流中途失败时丢失已交给客户端的响应 ID · P2

固定 Codex OAuth 账号的 `response.created` 已交付 `id=resp_research, model=gpt-probe`，随后发出可见文本。普通 EOF 和上游容量错误这两种结束方式均只生成 1 次、均返回 `response.failed`。合成失败事件的 `response` 对象均没有原 ID 和模型。按 ID 归集事件的 SDK/日志很难把失败归回本轮。codex2api 在自己的 HTTP relay 中只从实际交付的生命周期帧采集元数据，还测试了过滤、合并写和未交付的重试前缀。[参考记录点](https://github.com/james-6-23/codex2api/blob/bf61584192077c340e9c7f3cadf2f7631e3d6c21/proxy/handler.go#L3653) · [参考回归](https://github.com/james-6-23/codex2api/blob/bf61584192077c340e9c7f3cadf2f7631e3d6c21/proxy/stream_break_test.go#L61) · [本仓常规错误](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/forwarder.rs#L34097) · [本仓容量错误](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/openai_capacity_shed.rs#L371)

**实施与验收**　在产生最终下游字节的这一层，记录本次尝试已对外发布且通过校验的响应标识，使两种合成错误共用。原样保留上游自带的失败终态。缺字段时按实际观察逐字段填充。用“仅 ID”“仅模型”“重试前丢弃的前缀”“不同 ID 冲突”“工具 item ID”“客户端取消”验证，不得引入额外生成。HTTP OAuth 先落地，API Key 和 WS 只在各自入口证实同一缺口时接入。[已有提交后不重放回归](https://github.com/Xiechengqi/tokenswitch-client/blob/8335f2be4276acfe3ca4a63ca217e14f13f49eb6/src/proxy/forwarder.rs#L55667)

## 实施前工作区补充复现的三项问题

### 9. Antigravity 长回复的 CONTINUATION 被计为整轮完成 · P1

CLIProxyAPI 把 `CONTINUATION` 识别为当前生成分段结束。它为 Claude 桥接和原生客户端分别测试了带令牌的后续分段。OpenCode 的 Gemini 客户端也使用候选携带的 `continuationToken` 接回下一段，并区分缺令牌、客户端超时和真正的 `MAX_TOKENS`。Server 的候选状态只排除空值及 `FINISH_REASON_UNSPECIFIED`，Claude 桥把未识别的结束原因映射为 `stop_sequence`。这与工具结果发起的下一轮、Codex 的 `previous_response_id` 是三个独立操作。[CLIProxyAPI 分段判定](https://github.com/router-for-me/CLIProxyAPI/blob/52532d8f3d082d21360a192c6d76c8783847de97/internal/runtime/executor/helps/antigravity_continuation.go#L167) · [Claude 整包对照](https://github.com/router-for-me/CLIProxyAPI/blob/52532d8f3d082d21360a192c6d76c8783847de97/internal/runtime/executor/antigravity_continuation_test.go#L581) · [OpenCode 分段传输](https://github.com/anomalyco/opencode/blob/cd0d037d68f389230c6452f846b3a43635cf2bf9/packages/ai/src/protocols/gemini.ts#L798) · [Server 候选结束原因](src/proxy/gemini_semantics.rs#L20) · [Messages 映射](src/proxy/transforms.rs#L7670)

IDE / Agy × Claude / Gemini × SSE / 整包共 8 个组合。每组分别输入带令牌的 `CONTINUATION`、缺令牌的 `CONTINUATION`、同时有令牌的 `MAX_TOKENS`、正常 `STOP`，共 32 次。桩在首段放入可见正文。32 次均只发起 1 次上游生成，HTTP 状态均为 200。两种 `CONTINUATION` 在 Claude 侧都得到 `stop_sequence`，原生 Gemini 保留原原因及上游实际给出的令牌。两条通道的流日志均把该分段记作 `completed`。带令牌的 `MAX_TOKENS` 仍按长度结束。原生协议的调用方可以观察到分段，Claude 调用方收到的却是本轮已经结束的信号。[复跑入口与账号绑定](src/proxy/forwarder/antigravity_r5_tests.rs#L36) · [现有流式停止映射](src/proxy/stream_transforms.rs#L2620)

**实施与验收**　先让候选状态、日志和 Claude 投影区分“需要下一段”与整轮完成。原生 Gemini 保留上游令牌和分段原因，缺令牌且无法继续时报告协议错误。暂不接续的 Claude Messages 在响应提交前返回能识别分段原因的上游错误，已提交流保留前缀并发送一次 `error`。自动续段单独排期，在相应通道验证令牌往返后，仅在固定账号、同模型、同一候选能确定对应关系时开启。验收时逐段核对正文交付次数，签名仅由明确完成的候选发布。重复令牌、取消、超时或额度耗尽时停止。一次普通重试不得重发已交付的生成。若开启显式续段，两段成功的预期上游次数为 2，分别核对每段计量与客户端合并用量。公开 Google Key 与 Custom Gemini Native 单独取证。[OpenCode 缺令牌和长度对照](https://github.com/anomalyco/opencode/blob/cd0d037d68f389230c6452f846b3a43635cf2bf9/packages/ai/test/provider/gemini.test.ts#L2262) · [续段用量口径](https://github.com/anomalyco/opencode/blob/cd0d037d68f389230c6452f846b3a43635cf2bf9/packages/ai/src/protocols/gemini.ts#L517)

### 10. Qoder 把禁用资源包的剩余额度计入可用余额 · P1

cli2api 在计算可支配额度时排除 `available=false` 的资源包，详情仍保留其数值。Server 解析了 `available` 并在 `extra_usage` 记录它，但求 `positive_remaining`、总容量和总余额时遍历全部桶。有正余额的禁用包因此可以覆盖 `isQuotaExceeded=true`，并请求清除与本次重置时刻相等的既有账号限流。这会影响 Share 的本地准入判断，上游仍自行执行套餐限制。[参考求和](https://github.com/caigee-cmd/cli2api/blob/845a4953814d497f13825255e2d8b52c4a84e98d/internal/providers/qoder/quota.go#L38) · [参考禁用包用例](https://github.com/caigee-cmd/cli2api/blob/845a4953814d497f13825255e2d8b52c4a84e98d/internal/providers/qoder/quota_test.go#L83) · [本仓求和](src/clients/oauth/quota.rs#L1605) · [条件清除期限](src/domain/accounts/store.rs#L1567) · [Share 所用的账号判断](src/domain/accounts/store.rs#L548)

复用正式额度解析器，基础包为已用 100 / 总量 100，组织包总量 50、剩余 40。前三组只改变组织包的可用标志。当前 `false`、`true` 与省略标志均算出总量 150、剩余 40，报告 `available` 并请求条件清除限流。去掉组织包则报告总量 100、剩余 0、`exhausted`，设置到期时刻。若禁用包只有 `available=false`、没有数值，当前报告 `unknown`。这五组输入定位在控制面解析器，未向真实 Qoder 发起推理。[账号额度更新](src/clients/oauth/quota.rs#L1541) · [已有多桶对照](src/clients/oauth/quota.rs#L8713)

**实施与验收**　从同一组可支配桶得出容量、剩余量、使用率、耗尽标志和限流变更。保留所有桶的原始详情，以及当前对缺失值、个人零容量、冲突别名的处理。以上样本中，禁用组织包与去掉它应同为 100 / 0 且耗尽，可用组织包与旧版省略标志仍为 150 / 40。另验附加包被禁用、没有任何可判定桶、限流期限不同及较晚的旧快照。对 Global OAuth、Global PAT、CN OAuth 独立核对刷新结果、持久化及 Share 准入。付费生成与目录明确标价为零的模型是否共享账号阻断，需要独立的模型权益证据。[现有未知余额回归](src/clients/oauth/quota.rs#L8786) · [参考可支配桶条件](https://github.com/caigee-cmd/cli2api/blob/845a4953814d497f13825255e2d8b52c4a84e98d/internal/providers/qoder/quota.go#L26)

### 11. Antigravity 非流式聚合覆盖分帧上报的输入和缓存 token · P1

IDE 和 Agy 为非流式客户端从上游 SSE 聚合整包。候选状态内部逐字段观察用量，成功响应却用最后一次出现的整块 `usageMetadata` 覆盖前值，随后从成功 JSON 生成客户端输出和日志。Manager 也保留最后一个用量对象。已有的整份 usage 尾帧能通过，无法检出两帧各含一半字段的情形。[本仓顶层字段写入](src/proxy/streaming.rs#L1076) · [成功与错误用量路径](src/proxy/forwarder.rs#L30416) · [Manager 取最后一份 usage](https://github.com/lbjlaq/Antigravity-Manager/blob/148838519e12b2f27aec227a4e789e9bacde2f49/src-tauri/src/proxy/mappers/gemini/collector.rs#L106)

用含文本、STOP 和 `promptTokenCount=11, cachedContentTokenCount=3` 的帧开头，再单发 `candidatesTokenCount=7`，最后发送候选 0 的引用元数据。两账号类型 × 两入口 × 两模式共 8 组，所有请求都只生成 1 次。Gemini SSE 交付两份 usage，整包只剩输出 7。Claude SSE 最终为非缓存输入 8、缓存读 3、输出 7，整包变为输入 0、输出 7。两种客户端的流式日志均记录原始输入 11、缓存读 3、输出 7，非流日志只保留输出 7。此样本的所有帧一起交给回环上游写出。网络分次送达的行为另见第 5 项。[聚合入口](src/proxy/forwarder.rs#L4746) · [既有完整用量回归](src/proxy/forwarder/antigravity_r5_tests.rs#L59)

**实施与验收**　按 Gemini 字段语义合并一次生成中的累计快照，保留可归属的未知扩展及计量明细，显式零覆盖，缺失字段沿用上次观测。同一快照重复两次，数值应保持一致。验上面的 11 / 3 / 7、整份快照、仅输出、先 usage 后引用、迟到错误、合法的另一候选以及上述样本切成多个网络块。原生响应、Claude 投影和两种日志都应保留相应口径，缺少官方 token 或 credits 时保持未知。Share 金额另按原始可归属账目核对。先改共用的 v1internal 聚合器，公开 Key / Custom 由各自实际调用路径决定是否受影响。[用量归一](src/proxy/gemini_semantics.rs#L102) · [已验证的另一种稀疏快照合并](src/proxy/qoder.rs#L550)

## 逐类对照

下表保留实施前的逐类判断，从凭据的持有者跟到实际发送请求的驱动。括号中的标识对应产品清单里的 ProviderType。相同表行中的产品仍要分别验收，尤其是不同站点、不同登录来源与带相同名称的模型。静态 Coding Plan、隐藏 Web、Custom 在 Profile 层区分。本轮已实施项按问题编号回查文首。[实施结果](#2026-12-02-实施结果) · [Provider 清单](assets/contract/server-provider-requirements.json) · [Profile 及绑定](assets/contract/provider-registry.json)

| 账号类型或入口 | 参考实现和当前实现 | 增强或复核条件 |
| --- | --- | --- |
| Antigravity IDE OAuth（`antigravity_oauth`）、Agy CLI OAuth（`agy_oauth`） | CLIProxyAPI 对回放区分会话和任务来源，Manager 收集签名时也取首个候选。本仓分别绑定产品、账号、项目、Share、会话及凭据代次。Agy 的额度另走 `retrieveUserQuotaSummary`。当前工作区的终态及签名收集均使用候选索引。 [CLIProxyAPI 回放](https://github.com/router-for-me/CLIProxyAPI/blob/52532d8f3d082d21360a192c6d76c8783847de97/internal/runtime/executor/antigravity_reasoning_replay.go#L202) · [Manager 收集器](https://github.com/lbjlaq/Antigravity-Manager/blob/148838519e12b2f27aec227a4e789e9bacde2f49/src-tauri/src/proxy/mappers/gemini/collector.rs#L114) · [本仓候选回放](src/proxy/antigravity_replay.rs#L1241) · [Agy 额度](src/clients/oauth/quota/agy.rs#L57) | 已有唯一补签回归。优先处理 IDE 与 CLI 延迟到达的尾帧、分段结束及非流式计量（5、9、11），同时保留多轮工具与轮换回归。参考仓的 Compact 使用自己生成的摘要封装，原生 Compact 仍需独立操作证据。[参考封装](https://github.com/router-for-me/CLIProxyAPI/blob/52532d8f3d082d21360a192c6d76c8783847de97/internal/runtime/executor/helps/antigravity_compaction.go#L25) · [本仓 Compact 条件](src/proxy/antigravity_compaction.rs#L7) |
| Claude 订阅（`claude_oauth`）、官方 API Key（`claude`）、Custom bearer（`claude_auth`） | CLIProxyAPI 把缺 `message_stop` 计为异常。codex2api 新增 `dangerous-tool-use-2026-09-03`。本仓 OAuth 已支持这个 beta，Messages 会按请求组装，count_tokens 单独清理生成字段，流检查内容块、工具 JSON 与结束顺序。API Key 和 bearer 另走静态凭据。[参考终态](https://github.com/router-for-me/CLIProxyAPI/blob/52532d8f3d082d21360a192c6d76c8783847de97/internal/runtime/executor/claude_executor_stream.go#L465) · [codex2api 的 Claude OAuth beta 回归](https://github.com/james-6-23/codex2api/blob/bf61584192077c340e9c7f3cadf2f7631e3d6c21/proxy/claude_auto_mode_test.go#L19) · [本仓 beta](src/proxy/claude_oauth.rs#L1950) · [本仓消息状态](src/proxy/anthropic_semantics.rs#L325) | 为客户端升级增加 JSON 与 SSE 的 `safeguard_results` 响应字段断言，连同现有 advisor 生成与计数用例验收。参考仓 Claude → Chat 的工具参数增量只适用于实际发生该方向转换的入口。[参考计数测试](https://github.com/router-for-me/CLIProxyAPI/blob/52532d8f3d082d21360a192c6d76c8783847de97/internal/runtime/executor/claude_executor_beta_policy_test.go#L447) · [参考增量](https://github.com/router-for-me/CLIProxyAPI/blob/52532d8f3d082d21360a192c6d76c8783847de97/internal/translator/claude/openai/chat-completions/claude_openai_response.go#L327) |
| OpenAI/Codex 订阅（`codex_oauth`）、OpenAI API Key 与兼容端点（`codex`） | 订阅驱动使用 Responses HTTP 或 WS。代码中的 `ResponsesWebSocketPool` 专指符合会话和握手条件时复用的**上游 Responses WebSocket**。codex2api 为 HTTP Responses relay 的已发起响应保留标识，本仓常规错误帧和容量错误帧有各自的构造点。[参考断流](https://github.com/james-6-23/codex2api/blob/bf61584192077c340e9c7f3cadf2f7631e3d6c21/proxy/handler.go#L3653) · [本仓 WS 复用](src/proxy/forwarder.rs#L685) · [本仓协商回归](src/proxy/forwarder/codex_r6_tests.rs) | 修复客户端可见的失败响应关联。HTTP OAuth、API Key 直通和 WS 桥分别验收。关于 Claude 历史中的 `commentary/final_answer`，参考仓会按模型和消息位置推断。本仓已经记录有损投影，在取得同一模型的对照前保留现有行为。[参考 phase](https://github.com/router-for-me/CLIProxyAPI/blob/52532d8f3d082d21360a192c6d76c8783847de97/internal/translator/codex/claude/codex_claude_request.go#L69) · [本仓 phase](src/proxy/responses_phase.rs#L42) |
| 公开 Google Gemini Key（`gemini`）、旧 Gemini CLI（`gemini_cli`）、Custom | OpenCode 的 Google 测试区分生成截断、过滤候选及 prompt 层阻止。本仓公开 key 走原生协议，旧 CLI 已退役。Custom 可将 Gemini 入站桥接到 Messages、Chat、Responses，也可选 Gemini Native。[参考候选夹具](https://github.com/anomalyco/opencode/blob/cd0d037d68f389230c6452f846b3a43635cf2bf9/packages/ai/test/provider/gemini.test.ts#L1784) · [本仓候选语义](src/proxy/gemini_semantics.rs#L85) · [当前入口及操作](src/domain/providers/gemini_ingress.rs) | 公开 Key 与 Custom Gemini Native 已通过第 5 项分块正反例。只在实际承载原生候选的路径上改状态机。另外三种 Custom 上游继续按各自协议验收。旧 CLI 的登录、刷新和新建维持退役政策。[兼容说明](docs/provider/gemini-cli.md) |
| Cursor OAuth（`cursor_oauth`）、Cursor SDK Key（`cursor_apikey`） | OmniRoute 合并同一 key 的并发换票，活跃 h2 流承接工具结果，冷启动由完整历史重建。本仓的 SDK Key 归 Provider，OAuth 属绑定账号。凭据缓存和挂起工具分别有作用域，重名或过期的工具 ID 有专门处理。[参考换票](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/services/cursorApiKeyAuth.ts#L147) · [参考 h2 续接](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/executors/cursor.ts#L1335) · [本仓凭据范围](src/proxy/cursor/credential_cache.rs#L36) · [本仓工具会话](src/proxy/cursor/session.rs#L1324) | 既有回归覆盖取消时关闭 h2 两端、相同会话 ID 按作用域并存、挂起工具会话自然过期。后续在 OAuth 与 SDK Key 上分别验证热续接、冷重建、并发工具和换票后的用量归属。[取消回归](src/proxy/cursor/lifecycle_tests.rs#L162) · [挂起与过期](src/proxy/cursor/session.rs#L1156) |
| Grok OAuth（`grok_oauth`） | sub2api 按 requests、tokens 解析 reset，grok2api 的 Build 流按真实生成进展计空闲时间，慢读期间停止该时钟。本仓 direct 的多维 429、无效提示回落、代次隔离已有回归。实测普通 502/503 会写两分钟账号冷却，下一次独立请求在发包前收到 429。[参考窗口](https://github.com/Wei-Shaw/sub2api/blob/ab99d56e9626e6cd731592dae8553c9758a0efa2/backend/internal/pkg/xai/quota.go#L165) · [Build 计时](https://github.com/chenyme/grok2api/blob/8535932b0783db2033657f36e2e1a84196c4e151/backend/internal/infra/provider/cli/semantic_streamidle.go#L39) · [本仓错误分类](src/proxy/grok.rs#L1439) · [本仓 429 验证](src/proxy/forwarder/grok_r6_tests.rs#L520) | 将基础设施短暂故障与账号额度的作用域分开验证。team/model 窗口要取得同账号 A 限流、B 成功的对照，Build 和 Web 的观察分别留存。[参考作用域](https://github.com/Wei-Shaw/sub2api/blob/ab99d56e9626e6cd731592dae8553c9758a0efa2/backend/internal/service/grok_team_rate_limit.go#L58) |
| Kiro（`kiro_oauth`） | kiro.rs 保留 ToolSearch 的结构化引用，区分当前轮和历史轮，还能成对映射非兼容工具 ID。本仓按 CLI/IDE origin 生成请求，EventStream/CRC、推理、工具、缓存用量已有处理。工具结果数组在请求构造时被压成文本。[参考引用转换](https://github.com/ZyphrZero/kiro.rs/blob/9e7718383f0c2c5c2cc4649d885f20873dcaa8a2/src/anthropic/converter.rs#L1476) · [参考 ID 映射](https://github.com/ZyphrZero/kiro.rs/blob/9e7718383f0c2c5c2cc4649d885f20873dcaa8a2/src/anthropic/converter.rs#L1922) · [本仓请求](src/proxy/kiro.rs#L1736) · [本仓响应](src/proxy/kiro/response.rs) | 优先消除静默丢失。ID 长度/字符边界另做请求与结果成对回放，确认实际端点的要求后再改 ID 映射。 |
| Amazon Q（`amazon_q_oauth`） | 与 Kiro 共用部分消息构造和事件解码。Q 有自己的 `ListAvailableModels`、usage、CLI origin 和区域清单。kiro.rs 的 tokenUsage 是一次调用的快照，可供解码对照。[参考 metadata](https://github.com/ZyphrZero/kiro.rs/blob/9e7718383f0c2c5c2cc4649d885f20873dcaa8a2/src/kiro/model/events/metadata.rs) · [Q 合同](src/domain/providers/amazon_q.rs) · [本仓发现](src/clients/oauth/amazon_q_runtime.rs#L540) | Q 另验 ToolSearch 是否接受相同结构。对缺证据的形状在发送前返回明确错误。保留区域隔离、权威空目录和分页总时限的对照。 |
| Qoder（`qoder_cosy`） | qoder2api-hub 分别把 length 和 content_filter 投影成 Responses 的不完整原因。本仓已有 Global OAuth、Global PAT、CN OAuth 三种通道，目录约束、用量逐字段合并、成功终态后发布续接及取消不发布均已有实现。[参考映射](https://github.com/shuishuipingan/qoder2api-hub/blob/2b0981c99166d681cdc8c9b38629c8c1b7306634/qoder_proxy.py#L10886) · [参考 Messages 拒答](https://github.com/shuishuipingan/qoder2api-hub/blob/2b0981c99166d681cdc8c9b38629c8c1b7306634/qoder_anthropic_web.py#L444) · [本仓 COSY 解码](src/proxy/qoder.rs#L550) · [本仓取消回归](src/proxy/forwarder/qoder_http_tests.rs#L1884) · [终态后立即续接](src/proxy/forwarder/qoder_http_tests.rs#L1960) | 保留三种凭据独立的拒答、长度截断、取消、并发领取续接与稀疏用量对照。额度控制面补上禁用组织包、附加包的可支配余额判定（10），并在 Share 准入处验证。 |
| CodeBuddy（`codebuddy_oauth`）、WorkBuddy（`workbuddy_oauth`） | Hub 分桌面、CLI 和 VSCode 出站身份。cli2api 的推理以 CLI 通道为主，目录含模型级 reasoning。codebuddy2openai 提供国内 Chat 最小对照。workbuddy-switch 的用量扫描处理截断的 total 和边界重复。本仓已区分产品和站点，按账号保存刷新状态，用量历史扫描也处理截断。[参考身份](https://github.com/niyouqianma/workbuddy2api-hub/blob/b14108926feb5bf8b00755692d59944a38faff37/wb_identity.py#L472) · [CLI 目录](https://github.com/caigee-cmd/cli2api/blob/845a4953814d497f13825255e2d8b52c4a84e98d/internal/providers/workbuddy/catalog.go#L16) · [最小 Chat](https://github.com/HanHan666666/codebuddy2openai/blob/8804ad6a774be236c32647a08980866557d9b3dd/converter.py#L357) · [官方用量扫描](https://github.com/changexbc/workbuddy-switch/blob/22b318c1f44b335c2222e444abcc2d0f74e160f7/crates/wb-switch-core/src/modules/official_usage.rs#L403) · [本仓控制面](src/clients/oauth/codebuddy.rs#L1329) | 现有工作区已通过两种产品 × 两站的终态和稀疏用量样本（2、3）。将这些发包、日志和错误投影断言固化。相同 UID、共享模型名及同一份模拟回包均不能推定两种产品权益互通。 |
| Trae 国内 SOLO（`trae_solo`）、国内 raw（`trae_raw_chat`）、国际 raw（`trae_raw_chat_intl`） | trae2api-hub 将两站 raw_chat 与国内 SOLO 的 llm_utils_chat 分开。本仓 SOLO 验证结构化工具，raw 的工具模拟须显式开启。国内动态目录、国际显式模型各有准入规则。[参考 SOLO](https://github.com/shuishuipingan/trae2api-hub/blob/f7b75787680c7aded6b277aee05ddfc7fbac4ba8/trae_proxy.py#L6325) · [参考 raw](https://github.com/shuishuipingan/trae2api-hub/blob/f7b75787680c7aded6b277aee05ddfc7fbac4ba8/trae_client.py#L669) · [本仓 raw](src/proxy/trae/raw.rs#L25) · [本仓目录](src/proxy/trae_runtime.rs#L418) | raw 图片、SOLO 拒绝图片、目录撤权与国际显式模型作为三路对照。评估 SOLO 图片要用同一 `function`、账号和模型验证图片理解。参考仓本地图片桩仅能验证编解码。[参考图片测试](https://github.com/shuishuipingan/trae2api-hub/blob/f7b75787680c7aded6b277aee05ddfc7fbac4ba8/test_issue_solo_images.py) · [本仓四桥接图片测试](src/api/providers/trae_enhancement_tests.rs#L435) |
| Ollama Cloud（`ollama_cloud`） | 官方 daemon 的 `/v1/responses` 注册在自己的中间件和 ChatHandler 上。9router 的 Ollama 转换输入是本地 NDJSON。本仓两种入口以 Provider 持有的 Cloud key 走 Chat 桥，要求 finish_reason 后才接受 DONE，另有稀疏 usage 与并行工具回归。[官方路由](https://github.com/ollama/ollama/blob/b68b112bd8868d6278250d7d4bdfafa5cbf035c8/server/routes.go#L1925) · [NDJSON 转换](https://github.com/decolua/9router/blob/eb712ca821f0ba6bc41043fbd14494c5af5daba5/open-sse/translator/response/ollama-to-openai.js#L20) · [本仓终态](src/proxy/ollama.rs#L11) · [本仓 Cloud 回归](src/proxy/forwarder/ollama_r5_tests.rs) | 如引入 Cloud 原生 Responses，固定直连 Cloud origin、key 和模型，验工具的第二轮、长度终态及实际用量。可复用现有 Ollama 终态约束完善 Buddy。 |
| GitHub Copilot（`github_copilot`） | CLIProxyAPI 以绑定账号的目录选择 Messages、Chat 或 Responses，Decisions 单独确认。magpie 用模型的 `billing.restricted_to` 和权益 SKU 解释可用性。本仓已按短期凭据、GitHub 域名、origin 和模型能力限制发包，目录描述符缺套餐限制。[参考端点](https://github.com/router-for-me/CLIProxyAPI/blob/52532d8f3d082d21360a192c6d76c8783847de97/internal/auth/copilot/catalog.go#L292) · [套餐样本](https://github.com/yetone/magpie/blob/156725f8a20d3e22ba1d36a4f2cb5e932c26d965/internal/provider/copilot_plan_models_test.go#L8) · [本仓目录](src/clients/oauth/copilot_models.rs#L314) · [发送前校验](src/state.rs#L17557) | 优先处理当前支持端点的模型准入。Decisions 另作为非流式操作研究，先确定产品是否有调用方、账号是否明确声明，以及请求/结果的独立契约。 |
| Kimi Code（`kimi_code`） | 桌面 cc-switch 把授权域名与推理域名按地区成对设置。本仓设备授权固定在 `auth.kimi.com`，生成、发现、用量固定在 `api.kimi.com`。Claude 用 Messages，Codex 经 Chat 投影。K3 稀疏根 usage、显式零与未知已有测试。参考位置为桌面仓 `9efcac594` 的 `src-tauri/src/services/kimi_oauth/mod.rs:31`。[桌面仓来源](SOURCE_PROVENANCE.json) · [本仓域名](src/domain/kimi_cli.rs#L11) · [本仓推理](src/proxy/kimi.rs#L234) | 国际 `.ai` 与原生 Responses 各需要同账号的授权、刷新、发现、生成资料。分别核对 K3 与其他模型。静态 Kimi Coding Plan 的 key 另见下表。[K3 用量对照](src/proxy/forwarder/kimi_r7_tests.rs#L460) |
| DeepSeek 网页账号（`deepseek_account`）、DeepSeek API Key（`deepseek_api`） | OmniRoute Web 按推理和正文路径解码，识别 FINISHED 后的尾部。本仓 Web 支持凭据导入，缓存按账号、凭据代次与会话隔离，PoW 有取消处理。静态 key 有独立 Messages/Chat 路径。[参考 Web 流](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/executors/deepseek-web.ts#L218) · [本仓 Web 会话](src/proxy/deepseek_runtime.rs#L28) · [本仓 Web 协议](docs/provider/deepseek-web.md) | 缓存会话失效与 401 分开计创建次数、生成次数和可见输出。复用/重建已有回归。OmniRoute 已为部分静态 key 配置 Responses URL。评估本仓直连要拿到同账号模型的一次完整工具续轮、失败终态和可核对用量。[会话失效与 401 对照](src/proxy/forwarder.rs#L49577) · [参考静态配置](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/config/providers/registry/deepseek/index.ts) · [既有研究证据](assets/contract/r7-conditional-research.json) |
| AWS Bedrock（`aws_bedrock`）、NVIDIA（`nvidia`）、OpenRouter（`openrouter`） | Bedrock 按 AK/SK SigV4 或 bearer 进入 Converse，基于 messageStop 解码。NVIDIA 使用兼容 Chat。OpenRouter 的 Claude/Codex Profile 分别使用 Messages/Responses。参考仓的 OpenRouter 默认 Chat 配置不能代表本仓所有 Profile。[参考 Bedrock](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/executors/bedrock.ts#L584) · [NVIDIA](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/config/providers/registry/nvidia/index.ts#L3) · [OpenRouter](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/config/providers/registry/openrouter/index.ts#L5) · [本仓 Bedrock](src/proxy/bedrock.rs#L128) · [本仓 Registry](assets/contract/provider-registry.json) | Bedrock 双凭据保留 CRC、签名 thinking、guardrail、stop_sequence 和碎片工具验收。NVIDIA/OpenRouter 的未知模型或模型级拒绝按该模型记录。 |
| OpenCode Zen（`opencode_zen`） | 目录推荐 zen-gate。其免费模型筛选及多协议结束帧可供对照。本仓无需订阅凭据，按目录和模型选实际协议，有界聚合并等待干净 EOF。[参考免费目录](https://github.com/LAGcomcom/zen-gate/blob/58fa1b7bd98662696ff92777c3c7e4957058b111/internal/lane/catalog.go#L48) · [参考 Messages](https://github.com/LAGcomcom/zen-gate/blob/58fa1b7bd98662696ff92777c3c7e4957058b111/internal/gateway/anthropic.go#L303) · [本仓路由](src/proxy/opencode_zen/catalog.rs#L490) · [本仓流](src/proxy/opencode_zen/stream.rs) | 保留目录撤下、取消、暂停、截断及有界续接的本地验收。其他免费来源、付费 API Key、跨账号切换不能当作本仓 Zen 通道的能力。 |
| 隐藏 Web 和兼容 Profile | Grok Web、Perplexity Web 各有 Claude/Codex 两个隐藏可创建 Profile。Web SSE 中可出现替换旧文本的快照。本仓先读完有界响应再生成客户端输出。另有旧 Google OAuth、历史 Gemini 与三种 `legacy_compat` Profile。[参考 Perplexity 补丁](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/executors/perplexity-web/protocol.ts#L449) · [本仓 Web 聚合](src/proxy/web_session.rs#L434) · [Web 合同](assets/contract/web-session-registry.json) | Web 流优化先测首段延迟、保留字节、取消，再用替换/撤回样本证明哪些文本可以提前输出。旧数据的读取、删除与新建/转发分别按 Registry 测试。 |

### 账号刷新与额度

- **Claude 与 Codex OAuth。** CLIProxyAPI 在 Claude token 轮换后保留已知的账号与组织身份，在 Codex 用文件锁避免重复使用已被轮换的 token。本仓提交原生刷新结果时比对账号身份代次与 token 刷新代次。回归时分别计数换票请求与生成请求，检测两个并发请求只使用最终有效身份，以及已交付内容的请求不会因随后发生刷新而重新生成。[Claude 刷新](https://github.com/router-for-me/CLIProxyAPI/blob/52532d8f3d082d21360a192c6d76c8783847de97/internal/runtime/executor/claude_executor_auth.go#L149) · [Codex 并发轮换回归](https://github.com/router-for-me/CLIProxyAPI/blob/52532d8f3d082d21360a192c6d76c8783847de97/internal/runtime/executor/codex_executor_auth_test.go#L1211) · [本仓旧结果丢弃](src/state.rs#L12493)
- **Codex 的 429、重置券与 Share 周期。** CLIProxyAPI 分别测试账号和模型的额度错误。本仓 Share 周期提取器在 `rate_limit` 内寻找唯一的 604800 秒窗口，限流时点、重置券操作及 Share 周期分别有各自的证据来源。以后调整错误投影或套餐展示时，验同账号短窗口单独耗尽、七天窗口移动、旧快照晚到及重置券操作重复送达。同一张券的重复回执只应作用一次，最终检查周期边界和该周期的已用额。[参考额度范围](https://github.com/router-for-me/CLIProxyAPI/blob/52532d8f3d082d21360a192c6d76c8783847de97/internal/runtime/executor/codex_executor_retry_test.go#L14) · [本仓周窗口](src/domain/sharing/quota_cycle_source.rs#L593) · [重置券处理](src/state/account_reset.rs#L873)
- **Qoder 与 Buddy 的站点身份。** Qoder Global PAT 通过独立端点换取 job token，设备登录另有刷新与身份回执。CodeBuddy/WorkBuddy 的产品、站点、套餐和官方请求用量各有来源。验证用两站相同 UID、并发刷新和旧响应晚到，将凭据提交、目录刷新、生成和账本分别计数。这样可检出错用另一种登录来源或把不完整用量扫描写成完整结果。[Qoder 交换](src/clients/oauth/qoder.rs#L636) · [Qoder 刷新回执](src/clients/oauth/qoder.rs#L984) · [Buddy 资源扫描](src/clients/oauth/codebuddy.rs#L1127) · [参考逐请求记录](https://github.com/changexbc/workbuddy-switch/blob/22b318c1f44b335c2222e444abcc2d0f74e160f7/crates/wb-switch-core/src/modules/official_usage.rs#L403)

### 静态 Coding Plan

每种产品或区域各有 Claude、Codex 两个 Profile，共 20 个。Claude 全部走 Messages。下表的额度来源和 Codex 实际上游来自相应 Profile 的 manifest。用同一模型 ID 在两个地区进行测试仍需两份凭据。[套餐与逐 Profile 来源](assets/contract/coding-plan-registry-manifest.json) · [本仓固定 URL 校验](src/domain/providers/coding_plan.rs#L230)

| 产品或地区 | Codex 上游 | 参考差异及验收 |
| --- | --- | --- |
| Kimi Coding API Key | Chat | Provider 持有套餐 key，额度适配器为 `kimi`。分别验 Messages/Chat、缓存计量及额度快照过期。[参考静态配置](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/config/providers/registry/kimi/coding-apikey/index.ts) |
| 智谱 GLM 国内、国际 | Chat | 固定 `open.bigmodel.cn` / `api.z.ai`，各用 `zhipu` 额度适配器，分别验区域 origin、模型和缓存周期。[参考 Z.ai](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/config/providers/registry/zai/index.ts) |
| 百炼 Coding Plan 国内、新加坡 | Chat | 国内和国际固定不同 DashScope 域名，额度适配器为 `unavailable`。按各区域测 Messages/Chat。只有取得同套餐官方用量接口才能显示余额。[参考套餐](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/config/providers/registry/bailian-coding-plan/index.ts) |
| MiniMax 国内、国际 | Responses | `minimax` 适配器按域名取用量，参考仓按模型处理不同窗口。对账要包含到期时刻、重叠窗口与空返回，尤其区分无观测和用量零。[参考 remains](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/services/usage/minimax.ts#L19) |
| 火山引擎北京 | Responses | `volcengine` 额度在固定控制面读取，生成 key 和额外计量凭据各按用途校验。用缺少计量凭据、正常推理的组合检验两者独立。[本仓控制面约束](src/domain/providers/coding_plan.rs#L381) · [参考火山配置](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/config/providers/registry/volcengine/index.ts) |
| 小米 MiMo 中国、新加坡 | Responses | 两个区域均为 `unavailable` 额度。9router 的 OpenAI 出站选 Chat，而本仓选 Responses。每站用固定 key 实测工具 ID、工具参数时序与终态，再决定是否调整协议。[参考路由](https://github.com/decolua/9router/blob/eb712ca821f0ba6bc41043fbd14494c5af5daba5/open-sse/executors/xiaomi-tokenplan.js#L12) |

## 原实施顺序与验收条件

| 批次 | 改动与依赖 | 交付条件 |
| --- | --- | --- |
| 一 · 已交付正文与计量 | 优先修 IDE / Agy 的过早收尾（5）和非流原生 usage 聚合（11），再在同一套候选语义上识别分段（9）。保留已经具备的唯一补签（1）。Buddy 的终态和用量（2、3）可以独立补上常规转发回归。 | 四种 Gemini 入站分别通过分块正反例。候选 1、usage 和引用均可迟于候选 0 的 STOP。同一候选的迟到正文只产生一次错误。两种账号、两种输出模式均能对上 11 / 3 / 7。长回复分段不再伪装成 Claude 停止序列。 |
| 二 · 固定账号的可用性与请求内容 | Grok 按错误来源写冷却（6），Qoder 按可消费额度桶更新账号状态（10）。两者分别测试 Share 准入。Kiro 的 ToolSearch 引用（4）可独立修正，Amazon Q 单验端点。 | 502 / 503 后的新请求能抵达原 Grok 账号，上游 429 的限流窗口生效。Qoder 禁用包保留展示、从可用额剔除且不会误清有效期限。Kiro 正例检查发送的工具引用及顺序，拒绝用例的上游生成数为 0。 |
| 三 · 准入和诊断 | Copilot 目录与发包前共用同账号套餐判断（7）。Codex 在已交付生命周期事件中取回 id / model（8）。 | 已知套餐不匹配时发现和生成一致拒绝。未知权益保留已有路径。中途断流的失败和已发响应可按 id 关联，重试前丢弃的事件不污染下一次尝试。 |
| 四 · 需要真实上游证据的能力 | 第 9 项的自动续段在确认相应通道后独立启用。Kimi 国际区、Ollama Cloud 原生 Responses、Trae SOLO 图片及其他条件项见下表。 | 每项给出对应账号、区域、模型、客户端入口、实际操作及恢复对照。达到该操作的条件后再调整 Profile 能力或成熟度。 |

实施时将每节的输入加入仓库夹具，分别断言上游生成次数、客户端实际输出、请求日志和 Share 计量。账号写入复用 `state.rs` 域方法，以绑定代次拒绝迟到的更新。第一批可分别交付候选读取、累计用量和分段判定。对已交付正文的同一请求，仅在实施经验证的显式续段时追加上游生成。每批更新协议证据并核对产品覆盖要求。[协议证据](PROTOCOL_EVIDENCE.md) · [产品覆盖](docs/provider/coverage.md) · [账号写入约定](AGENTS.md)

### 需补证的能力

| 能力 | 能改变实施决定的最小证据 |
| --- | --- |
| Antigravity IDE、Agy 自动续段 | 在对应通道用同一账号、模型和候选取得真实 `CONTINUATION`，以收到的检查点请求下一段。核对两次生成、一次交付每段正文、逐段用量和取消后的行为。两个通道分别验收。[两通道分段回环](src/proxy/forwarder/antigravity_r5_tests.rs#L446) |
| Amazon Q 原生工具引用 | 在该产品和区域的绑定账号上完成 ToolSearch 和实际被引用工具的下一轮调用，核对时序、工具名和配对 ID。当前 Kiro 的原生请求样本与 Amazon Q 的本地拒绝均可对照。[两产品的请求与生成计数](src/proxy/forwarder/kiro_feature_tests.rs#L441) |
| Copilot Decisions | 绑定账号目录明确声明 `/v1/decisions`，真实非流请求及结果可与现有客户端的需求对应。只有 Decisions 的模型继续从普通聊天目录中排除。[参考非流处理](https://github.com/router-for-me/CLIProxyAPI/blob/52532d8f3d082d21360a192c6d76c8783847de97/sdk/api/handlers/openai/openai_decisions_handlers.go) · [现有端点枚举](src/domain/accounts/copilot.rs#L4) |
| Antigravity Compact、Codex phase | 前者需要目标通道的请求/结果和续轮可用证据。后者要用同模型、同一段 Claude 工具历史，验证相位恢复前后的实际效果。两者分别决策。[本仓 Compact 门控](src/proxy/antigravity_compaction.rs) · [本仓 phase 观测](src/proxy/responses_phase.rs) |
| Grok Build 语义超时、team/model 429 | 对同一通道分别注入纯心跳、持续正文、下游慢读，记录首段与空闲时点。缩小额度作用域要有同账号、同窗口、不同模型的拒绝与成功对照。[参考 Build 时钟](https://github.com/chenyme/grok2api/blob/8535932b0783db2033657f36e2e1a84196c4e151/backend/internal/infra/provider/cli/semantic_streamidle.go#L39) · [参考 team/model](https://github.com/Wei-Shaw/sub2api/blob/ab99d56e9626e6cd731592dae8553c9758a0efa2/backend/internal/service/grok_team_rate_limit.go#L58) |
| Kimi 国际区及原生 Responses、Ollama Cloud 原生 Responses、Trae SOLO 图片 | 分别取得同一产品/地区/账号/模型的发现及实际操作结果。工具含第二轮，图片含依赖图片内容才能答对的样本。每项单独决定是否开放。[本仓条件研究](assets/contract/r7-conditional-research.json) · [Trae 合同](assets/contract/r6-trae.json) |
| Buddy 跨周期 credits、付费套餐 quota 和实验标签 | WorkBuddy-Daily 用 `CapacityType` 及对应的周期/到期字段区分月包和逐笔到期资源，本仓已解析精确余额。用同站点且跨重置边界的套餐、资源包和官方逐请求记录对账，分别验证余额、到期和本次扣减。其他套餐按各自额度来源验证。评估实验标签时逐 Profile、逐操作附真实回执、负例和错误恢复结果。[WorkBuddy 到期判定](https://github.com/L0NE-6/WorkBuddy-Daily/blob/71bc8fe42a02c00e94b069c9da518f9c13422bf4/credits_report.py#L247) · [本仓余额](src/clients/oauth/quota.rs#L923) · [操作证据](assets/contract/provider-conformance-evidence.json) |

## 复核方法与证据边界

以下路径相对于 `/data/projects/proxy`。有供应商导航的目录按其 `AGENTS.md` 选择首选项目。Gemini、Kimi、Copilot 等没有同名专项目录的类型按具体协议定位。链接使用本地读到的 Git 提交，指向同一子仓的符号链接只计一次。

| 目录 | 本轮读取的参考项目与提交 | 对照用途 |
| --- | --- | --- |
| `Antigravity/` | CLIProxyAPI `52532d8f3`、Antigravity-Manager `14883851` | 签名回放、候选和分段结束、Compact、SSE 聚合用量 |
| `Claude/`、`Codex/` | 同一 CLIProxyAPI、codex2api `bf615841` | Claude OAuth 的 beta、生成与计数，Codex 的 HTTP 流、响应身份和 WS 协商 |
| `Cursor/` | OmniRoute `443d66996d` | SDK Key 换票、h2 工具续接。另读其静态套餐、DeepSeek 与隐藏 Web 的实现 |
| `Grok/` | grok2api `8535932b`、sub2api `ab99d56e9` | Build 时钟、direct OAuth 错误、限流维度与作用范围 |
| `Kiro/` | kiro.rs `9e77183` | ToolSearch、工具名称/结果转换与 EventStream |
| `Qoder/` | qoder2api-hub `2b0981c`、cli2api `845a4953` | 首选 Hub 核对 COSY 到 Messages / Responses 的拒答和截断。额外交叉核对 cli2api 的禁用资源包与账户可用余额 |
| `CodeBuddy/` | workbuddy2api-hub `b141089`、cli2api `845a4953`、workbuddy-switch `22b318c`、codebuddy2openai `8804ad6`、WorkBuddy-Daily `71bc8fe4` | 分别用于出站身份与聚合、CLI 数据面、登录与官方用量、国内 Chat、到期额度。指南另列的 workbuddy-cliproxy 在本地供应商目录缺失 |
| `Trae/` | trae2api-hub `f7b7578` | 国内 SOLO、两站 raw_chat、图片和工具 |
| `Ollama/` | 官方 ollama `b68b112b` | daemon 的 Responses 路由及 Chat 处理器 |
| `OpenCode/` | zen-gate `58fa1b7`、opencode `cd0d037d68` | Zen 免费目录与多协议终态，Gemini 候选、安全反馈及续段检查点 |
| `magpie/`、`9router/`、`cc-switch/` | magpie `156725f8a`、9router `eb712ca8`、桌面 cc-switch `9efcac594` | Copilot 套餐与 SKU、Ollama NDJSON 和小米套餐、Kimi 地区及域名 |

共 20 个去重的本地参考仓，含额度工具 WorkBuddy-Daily。基线与当前工作区分别使用本地夹具和隔离副本核对。真实账号中这些边缘帧的出现频率、生产端套餐开放范围及实际扣费仍待实测。

### 基线提交的离线验证

| 验证项目 | 结果及覆盖内容 |
| --- | --- |
| 产品与 UI 两项审计 | 覆盖清单和 UI 矩阵均通过。两套审计分别核对产品声明、UI 注册及账号中心。 |
| 已有 Rust 定向回归 | 55 项全部通过。包括 Antigravity 终态提前续轮与晚到 grounding、Claude beta/计数、Codex WS 握手、Cursor h2 取消、Grok 多维 429、两种 Buddy、Copilot 目录限制、Qoder 续接、Trae、Kiro/Amazon Q、Ollama、Kimi 及静态凭据等。首次用默认测试线程栈运行，在 Trae 图片用例栈溢出。以 64 MiB 测试线程栈重跑同一组通过。 |
| 隔离副本中的定向诊断 | 9 个临时用例、71 组输入。Buddy 48 组，Antigravity 6 组（4 组两轮 HTTP、2 组收集器对照），公开 Gemini 4 组，Grok 4 组两次独立请求，Kiro 4 组请求构造，Copilot 3 组，Codex 2 组。这 71 组记录修复前行为，已有回归的 55 项单独统计。 |

复查时可从仓库根目录运行下列命令。两条审计可直接重跑。后三个 Rust 用例是 55 项里的代表性现有回归，其中 Grok 用带明确限额响应头的模拟上游作对照，Buddy 覆盖合法终态下混合 SSE 行尾，Antigravity 覆盖上游未断开时已可开始下一轮。基线八项异常的输入和待断言字段列在第 1 至 8 项，实施时应把这些样本写入相应的测试模块。[Grok 回归](src/proxy/forwarder/grok_r6_tests.rs#L398) · [Buddy 回归](src/proxy/forwarder/codebuddy_http_tests.rs#L1560) · [Antigravity 回归](src/proxy/forwarder.rs#L42670)

```bash
node scripts/audit/audit-provider-coverage.mjs --check
node scripts/audit/audit-ui-provider-matrix.mjs --check
export RUST_MIN_STACK=67108864
cargo test --locked --offline --lib grok_direct_429_cools_the_bound_account_until_its_exhausted_windows_recover
cargo test --locked --offline --lib codebuddy_mixed_sse_line_endings_reach_all_surfaces_without_losing_usage
cargo test --locked --offline --lib antigravity_stream_commits_replay_at_terminal_before_upstream_eof
```

### 实施前工作区的复测

| 样本 | 结果 |
| --- | --- |
| 两项静态审计 | 产品覆盖和 UI 矩阵均通过。29 个 Server ProviderType，23 个账号类型，17 个账号中心条目。 |
| 正在改动的三组模块 | 工作区的 12 项定向 Rust 回归通过 11 项。`gemini_finished_candidate_rejects_late_content_on_four_ingresses` 在 IDE 入站断言缺少 Google RPC 错误。隔离副本逐入口继续验证了 Agy 的相同表现。 |
| 其余既有行为 | 16 项定向回归通过，涵盖 Claude advisor 计数、Codex WS 协商、Cursor h2 取消、Grok 429、Qoder 续轮终态、Trae 模型撤权、Ollama 工具及长度终态、Copilot 发包限制、Kiro CRC、Amazon Q 空目录、Kimi 推理强度、DeepSeek 401、Bedrock CRC、Zen 终态、隐藏 Web 和静态 Profile 路由。 |
| 隔离副本的新增核对 | 共 113 组不同输入。Buddy 缺业务终态及分帧用量 48 组。Antigravity 分段及 STOP / 长度对照 32 组。Antigravity 原生稀疏 usage 8 组。四种 Gemini 入站分块尾帧 20 组。Qoder 正式额度解析器 5 组。前 108 组每组观察到 1 次上游生成。分段样本重复读取停止字段只计一次。 |

上述诊断在临时副本中运行，只增加测试桩。复查四入口失败和两个已通过的对照，可在实施前的工作区运行下列命令。第 9 至 11 项给出了复建临时样本所需的字段及断言。离线结果反映这些输入下的实现行为，线上出现频率、账号权限与实际扣费仍需对应操作的真实记录。

```bash
RUST_MIN_STACK=67108864 cargo test --locked --offline --lib gemini_finished_candidate_rejects_late_content_on_four_ingresses
RUST_MIN_STACK=67108864 cargo test --locked --offline --lib antigravity_followup_uses_only_its_candidate_signature_on_both_rails
RUST_MIN_STACK=67108864 cargo test --locked --offline --lib only_metadata_or_another_candidate_can_follow_a_gemini_finish
```
