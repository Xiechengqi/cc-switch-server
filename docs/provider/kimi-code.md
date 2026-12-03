# Kimi Code 单账号反代

本文定义 tokenswitch-client 的 `kimi_code` Provider 边界。目标是把一个 Kimi Code 账号通过 Claude 或 Codex Surface 暴露给 Router Share；不实现账号池、轮询、权重、配额溢出、错误切号或跨 Provider failover。

## 固定身份

- 每个 Kimi Provider 必须显式绑定一个 `kimi_code` Account，并固定该账号的 `authIdentityGeneration`。
- Share 先选择 Surface 和 Provider，Provider 再解析唯一账号；请求 header、模型名和错误状态都不能改变这个选择。
- 首次 401 只允许刷新该绑定账号并重放一次。第二次 401、403、429、5xx、网络失败和提交后的流错误都是终态。
- 账号 identity generation 变化后旧 Provider 绑定返回冲突，必须由管理员显式重新绑定。
- OAuth 凭据继续由加密的 `accounts.json` 保存，Provider 不保存第二份 token。

## Device OAuth

控制面提供以下管理员会话接口：

- `POST /api/accounts/kimi/device/start`
- `POST /api/accounts/kimi/device/poll`
- `POST /api/accounts/kimi/device/cancel`

Device flow 使用固定 Kimi public client、`https://auth.kimi.com` 授权域和官方 device/token path。授权开始时生成一次随机设备身份，同一个 flow 的 start、poll 和最终账号 Profile 始终复用该身份。

- 每个 device code 只能有一个 poll lease；并发 poll 返回 in-progress，不会并行消费授权结果。
- Server 遵守上游 interval 和 `slow_down`，对缺省值、最大间隔、过期时间、30 秒请求超时和 256 KiB 响应体上限做有界归一。
- 完成登录必须同时得到 access token、refresh token 和 access-token JWT 中稳定的 `userId`。
- 账号 ID 从 `userId` 的哈希稳定派生。设备 ID 与该账号 Profile 一起持久化，后续 refresh 和推理继续复用。
- Cancel 删除当前 device flow；过期 flow 在访问时清理。所有 flow 写操作由 `state.rs` 域方法封装。

手工导入同样要求 access token 和 refresh token。能从 JWT 提取 `userId` 时使用稳定 principal；兼容导入无法提取时只用 token seed 派生本地 ID，首次可验证 refresh 仍必须建立稳定身份。

## Refresh 与设备身份

Kimi refresh 使用固定 token endpoint、client ID、Kimi CLI User-Agent 和账号 Profile 中保存的 `X-Msh-*` 设备头。

- Refresh receipt 必须包含 access token，并能提取稳定 `userId`。
- 新旧 `userId` 不一致时返回身份冲突并要求重新登录，不能把新 token 写入旧账号。
- Refresh token 轮换只更新当前账号；没有 replacement 时沿用原 refresh token。
- 缺失或非法的账号级设备身份会 fail closed，不临时生成另一设备冒充原账号。

## 数据面

上游 origin 固定为 `https://api.kimi.com`，但 wire 按 App 投影，而不是所有入口都使用 OpenAI Chat：

- Claude Messages：`/coding/v1/messages?beta=true`。
- Claude count_tokens：`/coding/v1/messages/count_tokens?beta=true`。
- Codex Responses/Chat：桥接到 `/coding/v1/chat/completions`。
- 模型目录：`/coding/v1/models`。

最终身份头包括 Bearer token、`KimiCLI/1.37.0`、`X-Msh-Platform: kimi_cli`、CLI version、设备名、设备型号、OS 版本和设备 ID。

账号 `extraHeaders` 不能覆盖 Authorization、User-Agent 或任何 `X-Msh-*` 设备身份头。最终 Kimi 身份在通用账号 header 合并后重新覆盖，避免历史配置改变认证设备。

模型采用权威发现 + fail-closed reviewed allowlist：

- `kimi-for-coding`、`kimi`、`kimi-code` 以及登记的 Claude 风格 aliases 映射为 wire model `kimi-for-coding`。
- `kimi-for-coding-highspeed` 使用同名上游模型。只有账号目录列出这个 ID 时，Share 才展示高速档。
- `kimi-k3` 和 `k3` 映射为 wire model `k3`。
- Kimi Profile 默认使用配置的固定模型，显式切换到透传后按上述别名解析，未知 ID 返回 400。没有 Profile 的旧记录可从本地配置推导固定模型。[模型策略](../../src/domain/providers/model_routing.rs#L85)
- 管理端 `POST /api/providers/:id/fetch-models` 主动读取绑定账号的 `/coding/v1/models`，返回已适配的上游 ID、显示名和原始模型描述。签名 Share 的 `GET /v1/models` 从同一份目录按实际模型展开公开别名。两端使用相同的取数时间。管理端的再次拉取可以在五分钟有效期内更新 Share 目录。
- 回执显式还有下一页时，管理端返回 502。Share 的来源为 `kimi_models_incomplete`，已有完整目录时携带其原始时间和 `stale=true`。首次发现未完时返回空选项与未知时间。固定模型只公布能解析到该目标的别名。
- Share 目录的 `upstreamDefaultReasoningEffort` 来自该模型行，`defaultReasoningEffort` 表示本地省略 effort 的策略。K3 的本地值为 `max`。单次实际发包值见请求记录的 `effective_reasoning_effort`。已知输入模态取模型声明与当前适配器支持范围的交集。
- 上游成功返回空数组时，两端的可选项都为空，账号留下目录可用、当前无模型的观测。能力面板按账号身份代次和取数时刻展示这项观测，有效期 24 小时。目录缓存另按当前凭据核对，每次成功拉取可以更新观测。只有陌生 ID、缺少 ID 的记录、非数组或坏 JSON 视为协议异常，清除该绑定的旧目录。管理端返回 502，Share 返回空列表和 `kimi_models_unavailable`。网络、408、429、5xx 的暂时失败可以读取同一绑定 24 小时内的缓存，返回 `kimi_models_cache`、`stale=true` 和原取数时间。
- 缓存和并发取数按 App、Provider 版本及运行配置、账号实例、身份与 token 代次、实际 Bearer 及设备身份摘要隔离。目录请求结束、同账号 401 恢复、缓存返回和能力观察写入都会核对绑定。容量不足时，管理端返回 503，Share 的来源为 `kimi_models_capacity_rejected`。[账号目录](../../src/state.rs) · [发现解析](../../src/proxy/kimi_runtime.rs)
- 生成先应用 Provider 的模型映射，再将本地登记的别名转成上游模型。当前生成入口不逐请求读取目录。目录中移除的已适配模型仍可被显式请求，上游决定该账号的实际调用结果。目录原始行里的协议、effort、图片或工具字段保留作上游声明。[选模](../../src/proxy/kimi.rs) · [管理与签名 Share 回归](../../src/api/mod.rs)

## Thinking 与工具续接

- K3 reasoning effort 只允许规范化后的 `low`、`high`、`max`，缺省为 `max`；启用 thinking 时固定 `thinking.keep=all`。
- `kimi_code` 在通用格式桥前校验源请求的 thinking、reasoning、output_config 和输出 token 同义项。坏容器/类型、未知或空 effort、启用与关闭冲突、不同输出上限返回 400，零生成/刷新。K3 的 minimal/low、medium/high、xhigh/max 可合并；其他模型的两个不同档位不按 K3 规则视为等价。
- 正的精确 thinking token budget 返回 400，并引导选择 effort，不再近似成离散档位。零预算明确关闭。驼峰/下划线字段逐项校验，冲突不按优先级丢弃；省略仍使用既有模型默认。
- `requested_reasoning_effort` 保留合法源档位，`effective_reasoning_effort` 只从最终准备的 Kimi body 读取，并在每次准备前清空；这些字段不证明上游已经执行。schema/default、工具正文和 signed history 中的同名业务字段不参与源控制解析。
- Claude Messages 使用 Kimi 所有的 `clear_thinking_20251015` edit；Chat bridge 只在 Kimi thinking 合同下回填 reasoning history。
- signed thinking replay 使用组装本次出站凭据的账号快照，匹配 App、Provider 版本、运行配置、账号实例、凭据及设备身份摘要、Share、签名用户哈希、session 和 model family。缓存只接受带签名 thinking 与 tool-use 的完整 assistant turn，单条/总容量、block 数量和 TTL 都有上限。
- 非流与流式写入都在提交前重新验证 Provider、Share 和同一份账号凭据范围；流式只在 `message_stop` 提交，因此即使上游连接暂不 EOF，也能保存完整合法 turn。错误、未知 delta、截断或代际漂移不写入。
- 仅当本次确实应用 replay 且上游返回 400/422 时 CAS 删除对应旧值，避免一个失败请求清理另一会话或更新后的内容。
- replay 的 hit、miss、content mismatch、上游拒绝、过期与 CAS 冲突使用固定枚举 metric；不携带 Provider、Account、Share、用户或 session 标签。

## 额度与 Share 周期

OAuth 使用绑定账号读取 `/coding/v1/usages`，静态 Kimi Coding Plan 使用其 Provider 的 Key 读取。两者共用按窗口归一的领域解析器，支持次数、剩余次数、嵌套使用比例和旧格式百分数。月总和月代码各自展示。OAuth 供应商卡显示当前绑定和凭据代次的额度。账号级七天窗口只有一个合法未来结束时间时，Share 才采纳这次观测，重复观测保留本周期已用量。[窗口解析](../../src/domain/providers/coding_plan/kimi.rs) · [Share 周期](../../src/domain/sharing/quota_cycle_source.rs)

## 资源与 Chat schema

Replay 内容、Kimi 与 Copilot 目录快照以及 singleflight 登记、持锁者和等待者接入既有进程 `ResidentMemoryBudget`。默认观测逻辑字节量，配置 `TOKENSWITCH_PROCESS_MEMORY_BUDGET_MB` 时执行父级硬门槛；payload 与稀疏索引容量采用保守估计，不是 allocator/RSS 测量。Replay 使用独立复制的 `Bytes::from_owner`，目录使用共享不可变 Arc payload，删除索引或淘汰后仍计费，直到最后一个 Bytes clone/slice 或目录快照释放。singleflight 按每个缓存独立加锁，取消等待不会清除另一个活动 flight 的预约。 目录 HTTP 读取前预约既有 2 MiB 响应上限，解析前以实际编码量 ×256 +64 KiB 作保守临时预约；解析结果携带实际 payload 预约跨异步身份复核并移交缓存，不存在发布前的无预约等待窗口。小于这些本地保守需求的父预算可拒绝发现；默认仍只观测。

Replay 的原有 1024 项、单条 8 MiB、总 64 MiB、512 blocks 与一小时 TTL 保持；Kimi/Copilot 目录分别最多 64/32 项，发现响应各限 2 MiB，fresh 五分钟、stale 最长一天。容量不足可放弃可选 replay 保留，流式累积器也只放弃 replay，不因此改变推理终态、重试、refresh、账号健康或 cooldown。目录的权威替换先撤销旧缓存；新预约失败不能复活旧 fresh/stale 授权。Copilot 必需的目录/flight admission 以本地 503 拒绝；Kimi 管理发现标记 capacity-unavailable。固定标签记录 retention refused，不能计作鉴权失败。

Kimi Chat 的 function parameters（含 legacy functions）在已有四入站桥接之后展开本地 JSON Pointer `$ref`，处理嵌套引用与兄弟断言；冲突断言保持合取，不降级为弱类型提示。default/const/enum/examples 中的 JSON 是实例数据，保留字面量。循环、缺失/远程引用及会改变引用作用域的 `$id`/dynamic/anchor 结构在本地拒绝。每个 schema 输入和输出限 256 KiB，8192 个展开节点、64 层，单请求展开 schema 总量限 1 MiB；这些是本地保守预算。Claude 原生 input_schema 不据 Chat 参考改写。范围、来源和本地负例见 `assets/contract/r5-kimi-code.json`；真实 schema 接受性仍 live_pending。

## 验收边界

本仓离线 Kimi 回归覆盖 device poll 串行化、slow-down、稳定设备身份、JWT principal、账号 Profile round-trip、header 最终覆盖、Claude/Codex 的实际出站 endpoint、权威/空/stale/协议漂移模型目录、模型 allowlist、K3 effort、signature-only/placeholder/parallel-tool thinking replay、同账号单次 401 和 Provider/Account/token 代际漂移。真实 Kimi Code 账号仍需分别验证：

- device 登录与 refresh-token 轮换；
- Claude/Codex 两个 Surface 的非流和流式文本；
- tools、图片、首个 401、第二个 401、429 和中途断流；
- `kimi-for-coding`、`kimi-for-coding-highspeed`、`k3` 与未知模型拒绝；
- 日志、控制面和持久化文件不泄露 token。

缺少真实账号证据时只能标记 offline/fixture verified，不能标记 live verified。

## R7 条件能力研究

CLIProxyAPI `47f18e4d82bd72f7d2b5ecf5ede93e4837a4625e` 有直接 `/coding/v1/responses` 的 JSON/SSE executor 和 `.ai` 的授权/API host，但其 helper/fixture 不能证明本项目固定设备、账号、模型与完整 Responses 生命周期的接受性。Server 继续使用上述 Messages/Chat 路由及固定 `.com` 身份，不在 404 后换协议，也不根据文件名、域名 suffix 或错误自动迁移站点。NATIVE-01、KM-02 按增强计划 §26.3 记录为 `reviewed_gated_no_wire_delta`；重开需独立同 rail 证据。这些结论不适用于静态 Kimi Coding API key Profile 的认证合同。
