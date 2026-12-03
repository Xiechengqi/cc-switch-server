# tokenswitch-client 订阅账号反代对比与增强计划

## 2026-12-03 · Cursor 退役与 Grok Build

此前的 Cursor OAuth 和 SDK Key 增强、选模及实号验收条目作为退役前的记录。当前这两种类型只有读兼容，替代流程是新建 Grok OAuth、确认账号目录和手动改绑 Share。旧工具会话及已用额度归属原账号。

Grok 普通 Share 目录按固定模型与透传策略展示。管理员保存的 Grok 供应商可拉取绑定账号目录，WebSocket 另查账号证据。Composer fast 仅转换明确别名，冷目录保留 summary，按绑定恢复有工具证明的相邻轮次。后续实号验收核对同一绑定的模型、两轮工具、图片和真实用量。[迁移步骤](docs/provider/cursor.md) · [Grok 协议](docs/provider/grok-oauth.md)

整体 review 验证了旧 Cursor Share 的签名请求返回 410、历史 Gemini 接口仍可预览、过期目录撤回能力声明，以及透传目录排除需要重新选模的旧选择器。本地 Rust 测试 4,730 项通过、8 项忽略，Web 测试 473 项通过，Node 审计 1,998 项和冒烟脚本测试 13 项通过。静态检查与二进制启动冒烟通过。离线发布检查为 `blocked_inputs`，真实订阅和部署验收待补。

## 当前增强计划

2026-12-02 按供应商目录的 `AGENTS.md` 复核了 20 个去重参考仓，并逐项对照 TokenSwitch Client 的本地实现。基线为 `7149228e5efb`，当前实施结果位于工作树。[各目录首选仓与提交](#参考快照与基线验证)

账号管理清单有 23 类，含 16 类原生 OAuth、1 类 DeepSeek 导入账号、5 类静态凭据兼容记录和 1 类退役的 Gemini CLI。按实际驱动另核对了公开 Key、Custom、10 种产品与地区组合的 Coding Plan、Zen 和隐藏 Web。产品合同列出 29 个 ProviderType 和 49 个 App/ProviderType 组合，其中 24 个为核心组合、25 个为 Server 扩展。注册表另有 93 个 Profile。Gemini 对外入口限定为 Antigravity IDE、Agy CLI、Google Gemini API Key 和 Custom。[Gemini 入口](src/domain/providers/gemini_ingress.rs#L11) · [账号清单](src/domain/accounts/managers.rs#L1037) · [产品合同](assets/contract/server-provider-requirements.json) · [逐类对照与下一项验收](#各账号类型的后续验收)

### 本轮落地与剩余验收

| 优先级与范围 | 当前工作树中的行为 | 回归入口 |
| --- | --- | --- |
| P1 · Custom Gemini Native | 签名 Share 请求 `green`、绑定固定 `models/blue+1` 时，五种动作都发往编码后的 `models/blue%2B1`。计数和批量嵌入里的模型引用随之改写。流式保留 `alt=sse`，日志分别记录 `green` 和 `blue+1`。 | [签名路由、目录和账本](src/api/gemini_bound_catalog_tests.rs) |
| P1 · GitHub Copilot | 原生 Responses SSE 用首次 added 的输出项 ID 对齐同索引、同类型的后续事件和最终输出。两个不同的函数调用各自用原 `call_id` 提交第二轮。已一致的事件保留原始 SSE 字节。 | [原生转发与两轮工具](src/proxy/forwarder/copilot_native_tests.rs) · [分片与终态](src/proxy/stream_transforms/copilot_item_ids.rs) |
| P2 · 通用 HTTP 目录 | Messages 以 `after_id`、OpenAI 风格的游标列表以 `after`、Gemini 以 `pageToken` 续页。整次读取共用 16 页、8 MiB 和一个期限。遇到坏行、重复游标、未识别的续页或后页失败则丢弃整次结果。Messages 和 OpenAI 风格目录拒绝同 ID 的矛盾描述，Gemini 检查同 ID 的方法集合。成功的空数组可发布。 | [分页与校验](src/api/providers/http_catalog.rs) · [Gemini 预算回归](src/api/providers/gemini_catalog.rs) · [管理 API 换 Key 回归](tests/api_contract.rs#L11168) |
| P2 · Kimi OAuth | 上游明确还有后页时，管理刷新返回发现不完整。Share 可展示同一凭据范围内上次完整目录及其原时间，并标记过期。别名列出实际目标的已知上下文、模态和推理档。K3 上游默认档和本地省略时实发的 `max` 分开显示。 | [账号目录和签名 Share](src/api/mod.rs) · [缓存与过期](src/proxy/kimi_runtime/resident.rs) · [出站策略](src/proxy/kimi.rs) |
| P2 · Trae | 管理和 Share 显示有效的上下文及输出上限。SOLO 的默认窗口和显式 max mode 窗口分开。国内 raw 仅在模型明确支持时列出图片，明确禁用时在生成前拒绝图片。缺少声明时仍能沿 raw 通道传图。 | [管理与签名 Share](src/api/providers/trae_enhancement_tests.rs) · [发包边界](src/proxy/trae/enhancement_tests.rs) |
| P2 · CodeBuddy、WorkBuddy | 管理端列出账号候选。固定为具体目标时，Share 只公开该目标和配置中启用的对应别名。透传列出可执行模型，固定 `auto` 以 `selection=request_dependent` 表示。目标已撤权时返回空选项。 | [两产品、两站、实际发包](src/api/providers/buddy_share_tests.rs) · [目录投影](src/api/models.rs) |

下一步需要真实订阅输入的决策包括 Claude 不同套餐是否可按账号主动发现、Cursor 撤权与生成的关系、Grok 限流的模型范围，以及 Kimi 同一国内账号的省略／显式 effort。其他站点和操作各自的取证条件见逐账号表。242 项操作证据的实号状态均为 `live_pending`。[逐账号验收](#各账号类型的后续验收) · [操作证据](assets/contract/provider-conformance-evidence.json)

### 整体复核（2026-12-03）

- **换 Key 期间的目录归属。** 用管理 API 建立 Custom 绑定，让旧 Key 的第二页停在本机上游。通过 PATCH 仅轮换 Key 后放行第二页，该次发现返回 409。下一次发现使用新 Key，只返回新修订对应的一个模型。Gemini 收到其他协议的续页标志、Kimi 返回失败信封附空数组时，也有回归防止半份目录或错误回执成为成功空表。[换 Key 的 HTTP 回归](tests/api_contract.rs#L11168) · [Gemini](src/api/providers/gemini_catalog.rs) · [Kimi](src/proxy/kimi_runtime.rs)
- **目录能否解释下一次生成。** CodeBuddy、WorkBuddy 的国内和国际绑定共验证 16 次签名目录。每组分别向固定目标请求另一个模型和已公布的别名，再测透传，以及固定 `auto` 的文本、图片和工具请求。24 次生成均只发一次，实际目标符合该组规则。Kimi 的固定 K3 和普通档各自仅列出映射到同一出站模型的别名，绑定目录缺少高速档时，固定高速档返回空表。[Buddy 目录和发包](src/api/providers/buddy_share_tests.rs) · [Kimi 固定与透传](src/proxy/kimi.rs)

| 本轮验收 | 最终结果 |
| --- | --- |
| Rust 全量离线测试 | `cargo test --offline --no-fail-fast -- --test-threads=4` 共 **5,071 通过、0 失败、8 忽略**。其中库 4,925 项、主程序 1 项、集成 145 项。rustdoc 正常退出，当前有 0 个文档用例。 |
| 后端与合同 | Node 后端审计 **2,093 通过**，smoke 脚本单测 **13 通过**。产品覆盖、UI 矩阵静态审计、Phase 0 写入清单、协议证据、依赖方向和文档索引均通过。 |
| 构建与本机服务 | Rust 全源格式检查（含 `include!`）、Clippy 全目标且告警作错、`cargo check`、`cargo build` 均通过。Web TypeScript 检查通过，临时目录的 Vite 生产构建与仓内 `web-dist` 逐文件一致。本机 HTTP smoke 通过了服务启动、登录、创建供应商和 Share。 |
| 实号及发布范围 | 离线 readiness 在 `RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 下为 `blocked`、`failures=0`。脚本内测试已跳过，上述全套本地检查独立执行。实号输入缺失，本轮未执行 UI 自动化或部署测试。 |

### 修复前的复现与验收设计

以下为同一基线上观察到的问题和实施依据。

#### P1 · Custom 的 Gemini Native 固定模型

固定为 `blue` 时，签名 List 只列 `models/blue`。客户端请求 `green`，模拟上游收到 `models/green:generateContent`，日志却为 requested=`green`、actual=`blue`。同一固定配置请求 `blue` 时，URL 和日志一致。切到透传后，请求任一模型，URL 和日志均与请求一致。根因是固定策略写入了实际模型，原生 URL 构造随后直接沿用入站路径。客户端实际调用的模型、计量归属和管理配置因此可能不同。

在生成、流式、计数和嵌入的原生动作 URL 中使用编译后选定的模型，保留动作和支持的查询参数。按动作校验正文里有协议含义的资源名，尤其是批量嵌入的子请求。对同一请求分别断言目录、实际 URL、出站次数、requested/actual 及 Share 计量归属。Google API Key 的 Profile 仅允许透传，作为独立对照。IDE、Agy 的 v1internal 与 Custom 跨协议桥各有自己的构造器。CLIProxyAPI 也用已选的模型和动作组成原生 URL。[固定策略](src/proxy/provider_ops.rs#L708) · [URL 构造](src/proxy/adapters.rs#L2120) · [目录策略](src/api/models.rs#L183) · [参考出站](https://github.com/router-for-me/CLIProxyAPI/blob/1c0d1cd5fea1cb2aeda5a06358bf74ae9277a3cd/internal/runtime/executor/gemini_executor.go#L195)

#### P1 · GitHub Copilot 原生 Responses 流的输出项 ID

重放 magpie 仓中的 Copilot SSE 样本。上游生成 1 次，下游和日志都是 200，收到 1 个 completed、0 个 failed。按 `output_index` 将 added、delta、done 和最终 `response.output` 对齐，4 项分别出现 **3、6、8、5** 个不同的 ID。样本中的函数 `call_id` 始终一致。同协议分支可直接交付原始帧。按 item ID 合并流的客户端因而可能重复显示正文或无法结束已开始的搜索。

在该席位选中原生 Responses 且以 SSE 输出时，以本次响应中相应索引首次 added 的 ID 对齐后续引用及终帧，检查类型相容。覆盖交错的正文、推理、搜索、函数参数以及 completed/incomplete/failed。验证每个索引只有一个 ID，两个独立工具能完成第二轮。保留已有一致帧的字节、`call_id`、响应 ID、用量及取消语义，截断仍按失败结算，生成次数仍为 1。[同协议转发](src/proxy/stream_transforms.rs#L310) · [本仓原生流回归](src/proxy/forwarder/copilot_native_tests.rs#L284) · [参考修正](https://github.com/yetone/magpie/blob/caae3c14a286d6f325cfe424eabd6c85125d375b/internal/gateway/itemids.go#L38) · [参考夹具与正常帧对照](https://github.com/yetone/magpie/blob/caae3c14a286d6f325cfe424eabd6c85125d375b/internal/gateway/itemids_test.go#L17)

#### P2 · 通用 HTTP 发现与 Kimi OAuth 分页

三个 Custom 上游协议（Messages、Chat、Responses）各通过管理 API 测 6 种 HTTP 200 回执。合法空数组、错误对象、缺数组三种结果均为 0 行，混有坏行时返回 1 行，重复 ID 返回 2 行，带续页标志时仅返回第一页。18 次均标记 `outcome=success`、`source=upstream`，每次只发 1 次 GET。通用解析会对缺数组取空、跳过坏行。Kimi 用独立解析器，在合成的两页目录中也只读 1 页即标新鲜，管理端只剩 `kimi-for-coding`，Share 的 `kimi-k3` 随之消失。Kimi 对缺数组已有错误处理。参考仓中的真实历史样本只有一页，线上是否会返回多页仍待取证。

通用路径先验证响应的外层状态、必需数组及 ID，再按协议去重和读取续页。Anthropic 的游标为 `has_more/last_id → after_id`。OpenAI 兼容端依具体回执约定处理续页，没有续页字段时仍支持单页。Kimi 在全页合并后再筛已适配模型，确认 Kimi 的续页协议前，显式未完的回执应返回发现不完整。两条路径各自覆盖完整空表、重复或缺游标、后页失败、同账号换票。整次操作共用期限和体积上限，仅完整回执可作为新的权威目录。Google 原生的 `nextPageToken` 已有独立实现可借用预算与失败规则。[通用读取与解析](src/api/providers.rs#L4293) · [通用行解析](src/api/providers/http_catalog.rs) · [Kimi 读取](src/proxy/kimi_runtime.rs#L291) · [Gemini 分页](src/api/providers/http_catalog.rs) · [参考分页失败处理](https://github.com/yetone/magpie/blob/caae3c14a286d6f325cfe424eabd6c85125d375b/internal/catalog/live_paged_test.go#L125) · [带加号的 Anthropic 游标](https://github.com/james-6-23/codex2api/blob/1ba6a9ed2bd8f3fd7f39459ec2ef30eddd42013c/auth/claude_api_key_test.go#L72)

#### P2 · Kimi Code OAuth 的模型能力与默认推理档

重放 magpie 的国内目录原件。6 个上游 ID 中有 3 个通过本仓白名单。管理端的 `k3` 声明上下文 **1,048,576**、默认 `high`，Share 的 `kimi-k3` 只有 ID、object 和 owner。对同一绑定的 Chat 请求，省略 effort 实发 `max`，显式 `low` 实发 `low`。本仓 K3 合同规定省略时使用 `max`。OmniRoute 另有上游声明默认 `max` 的样本。

从当前绑定的已知模型行生成 Share 别名描述，公布可表达的上下文、推理档、输入模态与本驱动所支持的交集。将上游声明的默认档、本地默认档和实际发包值分别表示，缺字段时保持未知。先补描述和诊断，再用同账号同版本的 Messages/Chat 分别发送省略 effort、显式 low 和显式 max 的请求，对照实号结果后再决定是否调整默认策略。历史目录新增 ID、视频或动态工具仅作为待验证的能力。静态 Kimi Key 走 Coding Plan 的独立合同。[别名投影](src/api/mod.rs#L2263) · [本仓默认策略](src/proxy/kimi.rs#L213) · [当前合同](docs/provider/kimi-code.md#L66) · [国内样本](https://github.com/yetone/magpie/blob/caae3c14a286d6f325cfe424eabd6c85125d375b/internal/catalog/testdata/kimi-code-cn-models-2026-10-31.json) · [另一种默认档](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/tests/unit/kimi-coding-model-discovery.test.ts#L73)

#### P2 · Trae 国内 raw 与 SOLO 的 Share 模型描述

同一条 raw 目录在管理端显示上下文 **200,000**、最大输出 **32,000**、`images=true`。签名 Share 只报 text，两项长度都缺失。`contextWindowMax` 为显式 JSON null 时，读取器在转为数字前就选中了这个字段，未回落到普通上下文。输出上限写死为空。SOLO 有普通/最大上下文 **200,000/1,000,000**，Share 返回 **1,000,000**、text，同样丢失 **32,000** 输出上限。管理端 raw 的图片标志来自通道类型，原始样本没有逐模型视觉声明。

先按正数解析最大、普通上下文再回落，透传有效输出上限。对 SOLO 分清默认窗口与需显式 max mode 的窗口。raw 明确支持或禁用图片时按模型声明和驱动取交集。缺声明时区分“通道可传图”和“模型可理解图”。以同一目录分别验管理端、Share、长度边界与图片输入，SOLO 继续按现行文本合同验收，国际 raw 继续按显式模型独立验。Hub 分开解析默认/最大上下文、输出限额和禁用多模态标志。[管理目录](src/api/providers.rs#L4496) · [Share 投影](src/api/mod.rs#L2012) · [raw 描述符](src/proxy/trae_runtime.rs#L944) · [参考视觉能力与窗口](https://github.com/shuishuipingan/trae2api-hub/blob/f7b75787680c7aded6b277aee05ddfc7fbac4ba8/trae_proxy.py#L3643)

#### P2 · CodeBuddy 和 WorkBuddy 固定模型的 Share 选项

两个产品 × 国内/国际两站 × 固定/透传共 8 组签名请求，每组生成一次且返回 200。国内固定 `hy3` 时 Share 同时列出 `glm-5.2`，客户端选后者实际发 `hy3`。国际固定 `default-model` 时选 `fast-model` 也发往固定目标。透传时相同请求分别实发 `glm-5.2` 和 `fast-model`。生成执行了固定策略，差距在 Share 把管理端的整份账号目录直接公布为客户端可选项。

管理端保留账号可选的全部上游目标。Share 在固定为具体模型时只列能映射到该目标的名称，能力取自最终目标。透传时列出本账号准入的模型。固定 `auto` 按现有请求内容和账号目录选择候选，对外应显示选择器并说明能力取决于实际命中。验收覆盖四种绑定、固定目标被撤、目录空、启用的别名以及带工具或图片的 auto。Hub 的别名仅在目标存在时发布，并复制其能力。[Share 分支](src/api/mod.rs#L1643) · [请求与实际模型](src/proxy/providers/codebuddy/mod.rs#L85) · [auto 选模](src/proxy/codebuddy_runtime.rs#L799) · [参考别名目录](https://github.com/niyouqianma/workbuddy2api-hub/blob/9990a7a98684cceb64daa40e90575a01b8317c31/wb_proxy.py#L14422)

### 原实施次序与待做的实号验收

1. **先修会改变请求结果的两项 P1。** Custom 原生模型路由和 Copilot 输出项分别落在请求和响应路径，可以独立合入。各自通过正式转发入口，将客户端所见、模拟上游收到的内容和最终日志关联到同一次调用。把脱敏等价样本留在本仓，外部参考仓只用于这次协议研究。
2. **再修目录完整性，随后修逐模型描述和选模。** 优先处理通用 HTTP 和 Kimi 的未完目录，再用完整快照验收 Kimi 的别名与能力。Trae 和 Buddy 可各用同一绑定、同一份目录对照管理与签名 Share。管理端用来配置上游目标，应能看到账号候选。Share 客户端列出的具体模型应有相应的路由和能力。[现有绑定目录选择](src/api/models.rs#L98) · [账号发现与写入](src/state.rs#L17889)
3. **Claude OAuth 的账号级发现先作试点。** 本仓的管理发现和绑定 Share 返回带版本的 `claude_code_wire_profile`，时间来自静态快照。CLIProxyAPI 可对照显式 effort 出站，codex2api 另有用订阅 OAuth 查询分页模型目录的实现。先用两个不同套餐分别核对目录、一次允许的生成及明确拒绝的模型，再决定是否给管理端加按账号主动发现。返回静态来源、完整空目录、权限拒绝和临时故障应可区分。另需验证目录可见性与现有 Fable 套餐判定的关系。[本仓目录](src/clients/oauth/claude_models.rs#L21) · [套餐判定](src/proxy/forwarder.rs#L8487) · [参考 OAuth 发现](https://github.com/james-6-23/codex2api/blob/1ba6a9ed2bd8f3fd7f39459ec2ef30eddd42013c/auth/claude_oauth.go#L642)
4. **其余供应商按具体决策取证。** Cursor OAuth 需要同账号目录撤权前后的生成结果。Grok direct 需要同窗模型 A 限流而 B 成功的对照。Codex 需要指定客户端收到 WS 过载后实际重连与生成次数。Antigravity IDE 与 Agy 分开核验项目权益、工具续轮和计量，Kiro 与 Amazon Q 分开核验工具引用与额度，Qoder 分开核验三种凭据的目录和续轮。Ollama Cloud 的原生 Responses 要用 Cloud key 做第二轮工具调用。其他静态套餐、导入账号、公开 Key 及兼容入口的具体样本和退出条件在逐类表中。[逐类验收](#各账号类型的后续验收) · [账号取证顺序](#账号取证顺序) · [各静态套餐的出站协议](#静态-coding-plan)

### 实施前的复核证据

两批既有 Rust 回归共 **35 项通过**。覆盖 Claude 的请求与实际 effort、Codex 最终握手及重置券、Gemini 两个原生 Profile 的分页和嵌入、Antigravity/Agy 撤权、Copilot 席位和断流、Cursor 两种凭据、Grok 429、Kiro/Amazon Q、Qoder 三种凭据、Buddy、Trae、Kimi、Ollama、DeepSeek、静态套餐与退役入口。产品覆盖与 UI 矩阵两项审计均通过。另在当前源码的临时副本运行 **5 个诊断用例**，分别观察管理端 `POST /api/providers/:id/fetch-models`、签名 Share 的 List/Get、实际出站请求和客户端 SSE。上述故障现象来自本机模拟上游。Copilot 与 Kimi 的上游样本可在所引参考提交找到。两类测试都没有调用实际订阅账号。[Gemini 双 Profile 回归](src/api/gemini_bound_catalog_tests.rs) · [产品覆盖](docs/provider/coverage.md) · [操作证据](assets/contract/provider-conformance-evidence.json)

操作证据表中 233 项为夹具验证、9 项为历史记录，242 项的实号状态均为 `live_pending`。评审某个 Profile 的实验标签时，使用该账号、该地区的实际回执，并记录模型、客户端版本、终态与用量来源。

## 各账号类型的后续验收

下表按绑定凭据和实际出站协议列出参考差异及下一项验收。目录、生成、计量和撤权分别核对。多产品复用同一驱动时，每种绑定单独留样。本轮复现与已有修复分别见对应章节。[当前待办](#当前增强计划) · [上轮目录改进](#上轮已实施的目录改进)

| 产品及凭据 | 本仓与参考实现的对照 | 下一项可验收的工作 |
| --- | --- | --- |
| Claude 订阅 `claude_oauth` | 原始 Messages 和每次准备后的请求分别提取显式 effort，模型映射和签名修复后可记录不同值。CLIProxyAPI 的推理适配器同样写 `output_config.effort`，其 OAuth 更新另保存套餐层级。本仓套餐解析已有 usage、bootstrap、profile 等来源优先级。管理发现返回静态 wire profile，按账号主动发现可先独立取证。[Share 与导出](src/proxy/forwarder/claude_effort_tests.rs#L105) · [套餐来源](src/domain/accounts/claude_subscription.rs#L192) · [参考 effort](https://github.com/router-for-me/CLIProxyAPI/blob/1c0d1cd5fea1cb2aeda5a06358bf74ae9277a3cd/internal/thinking/provider/claude/apply.go#L78) · [参考 OAuth 身份](https://github.com/router-for-me/CLIProxyAPI/blob/1c0d1cd5fea1cb2aeda5a06358bf74ae9277a3cd/internal/auth/claude/identity.go) | 主动与被动额度、模型周窗、旧快照重载已做本地回归。按真实套餐分别验证登录、刷新后身份及低／中／高请求。未知等级保持空，CountTokens 和生成的额度、日志分别核对。 |
| OpenAI / Codex OAuth `codex_oauth` | CLIProxyAPI 分别测试账号用量耗尽、模型容量不足和 WS 连接数上限。本仓从唯一的七天窗口计算 Share 周期，另按兑换回执判定重置券状态。面向客户端的 HTTP 和 WS 断流均已有响应 ID 回归。Codex 只在最终协商头合入后计算用于复用同会话上游 Responses WebSocket 的键。[握手构造](src/proxy/forwarder.rs#L13940) · [参考错误范围](https://github.com/router-for-me/CLIProxyAPI/blob/1c0d1cd5fea1cb2aeda5a06358bf74ae9277a3cd/internal/runtime/executor/codex_executor_retry_test.go#L14) · [本仓周期选择](src/domain/sharing/quota_cycle_source.rs#L600) · [重置券回执](src/clients/oauth/codex_reset_credits.rs#L243) | 5 小时窗口的单位、短窗耗尽、兑换后 Share 重置和回执去重已有本地回归。HTTP 和 SSE 的过载退避已验证。下一步用指定版本的客户端分别记录原生 WS 收到错误后重连、重试及生成次数，判断其是否依赖 1013 关闭码。跨重连的工具上下文也按账号及执行通道校验归属。[协商与重建回归](src/proxy/forwarder/codex_r6_tests.rs#L824) · [codex2api 的跨连接上下文对照](https://github.com/james-6-23/codex2api/blob/1ba6a9ed2bd8f3fd7f39459ec2ef30eddd42013c/proxy/responses_ws_native_context_test.go#L118) |
| Antigravity IDE `antigravity_oauth`、Agy CLI `agy_oauth` | 当前工作树的目录保留 `supportsThinking`、`thinkingBudget`，并在发现 API 投影每个模型的 `thinkingLevel`、原始别名与冲突标记。CLIProxyAPI 的目录夹具含数值 100（规范化为 xhigh），也有蛇形字段。目录级别、请求中的推理控制和实际账号权益是三项独立事实。[当前模型目录](src/clients/oauth/antigravity_models.rs) · [发现输出](src/api/providers.rs#L5106) · [参考目录样本](https://github.com/router-for-me/CLIProxyAPI/blob/1c0d1cd5fea1cb2aeda5a06358bf74ae9277a3cd/sdk/auth/antigravity_models_test.go#L974) | IDE 的缺失分数已贯穿模型桶、Web 与 Share。目录拒绝标志与签名 Share 已有本地回归。实号在 IDE 和 Agy 分别验证目录声明的推理等级与账号实际接受的等级。两条通道各自验签名与续段，Agy 的额度单用 retrieveUserQuotaSummary 取证。Manager 对 `fetchAvailableModels` 模型的 `quotaInfo` 仅含重置时间时推断剩余为零，本仓该目录缺比例时保留空值。按同模型、同时刻对照 IDE 额度接口，再判断该推断适用于哪种回执。[本仓目录比例](src/clients/oauth/antigravity_models.rs#L681) · [参考额度语义](https://github.com/lbjlaq/Antigravity-Manager/blob/148838519e12b2f27aec227a4e789e9bacde2f49/src-tauri/src/modules/quota.rs#L1728) · [Agy 额度](src/clients/oauth/quota/agy.rs#L57) |
| Google Gemini API Key `gemini`、Custom 的 Gemini 入口 | OpenCode 的 Gemini 客户端会显式用检查点重发。本仓的公开原生驱动把检查点原值交还调用方，两种 OAuth 则走 v1internal。四种入口实际支持的动作可以由绑定驱动逐项核对。[参考续段](https://github.com/anomalyco/opencode/blob/cd0d037d68f389230c6452f846b3a43635cf2bf9/packages/ai/src/protocols/gemini.ts#L798) · [本仓入口与动作](src/domain/providers/gemini_ingress.rs) | Google Key 和 Custom 原生的分页、逐模型动作与嵌入已做回环验收。Custom 固定模型的五种动作已核对实际 URL、正文和日志。自动续段另按每个通道取得两段输出、各段 token 和取消样本，核清用量是累计还是增量。Custom 桥到 Chat、Responses、Messages 时按实际出站协议验收。 |
| Cursor OAuth `cursor_oauth`、Cursor SDK Key `cursor_apikey` | OmniRoute 用账号请求 `AvailableModels`，对包括空目录在内的结果自行补入四个选择器。本仓管理端现在只返回上游列出的可用 ID。OAuth Share 提供本地别名，SDK Share 用绑定 key 的目录添加命名空间。管理端取数在账号重建或凭据代次变化时丢弃旧回执。[参考代码与空目录用例](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/tests/unit/cursor-available-models.test.ts) · [本仓绑定与刷新](https://github.com/Xiechengqi/tokenswitch-client/blob/da751ef7033235ffe4e46277f0a5309f6ff685a0/src/api/cursor_models.rs) · [signed Share 及管理回归](https://github.com/Xiechengqi/tokenswitch-client/blob/da751ef7033235ffe4e46277f0a5309f6ff685a0/src/api/providers/cursor_catalog_tests.rs) | 优先取 OAuth 同模型的目录、生成及撤权三份回执，验证是否可按账号目录控制推理。OAuth 和 SDK Key 各自复核双工具热续接、冷重建和取消，记录换票数、生成数及请求归属。[h2 生命周期](https://github.com/Xiechengqi/tokenswitch-client/blob/da751ef7033235ffe4e46277f0a5309f6ff685a0/src/proxy/cursor/lifecycle_tests.rs) · [逐项验收](docs/provider/cursor.md) |
| Grok OAuth `grok_oauth` | grok2api 的 Build 流按有效生成进展计算空闲，只把等上游读取的时间算进预算。sub2api 另按 team/model 记录限流。本仓 direct 已区分 502/503 与 429，后者按耗尽维度解析期限，两个 Share 绑定同账号的回归已通过。[参考语义时钟](https://github.com/chenyme/grok2api/blob/8535932b0783db2033657f36e2e1a84196c4e151/backend/internal/infra/provider/cli/semantic_streamidle.go#L39) · [参考限流范围](https://github.com/Wei-Shaw/sub2api/blob/ab99d56e9626e6cd731592dae8553c9758a0efa2/backend/internal/service/grok_team_rate_limit.go#L58) · [本仓两 Share 对照](src/proxy/forwarder/grok_r6_tests.rs#L679) | direct 读取超时已有四类回环。下一步区分账号级与模型级 429，核对同一固定账号上两个 Share 的可用性。同一窗口内应有模型 A 被限、模型 B 成功的回执，单独记录请求维度与 token 维度的重置时间。 |
| Amazon Q `amazon_q_oauth`、Kiro `kiro_oauth` | Q 有独立的区域、模型目录和权益，同名模型按各自目录准入。kiro.rs 按 `metadataEvent.tokenUsage` 读取上游快照中的缓存读写字段。cli2api 的 Kiro 路径已移除本地缓存估价。本仓在收到权威字段时采用上游值。其余路径按 prompt cache 估算且带来源标记。kiro.rs 的图片缩放增加了按字节限制的跨请求缓存。[Q 目录](src/clients/oauth/amazon_q_runtime.rs) · [参考上游用量](https://github.com/ZyphrZero/kiro.rs/blob/9b56eba494ea6f082e5dcc20f24e4459a54c3289/src/kiro/model/events/metadata.rs#L16) · [另一实现的计量决定](https://github.com/caigee-cmd/cli2api/blob/b45063780d05e4bb9864f5005fe183385919f421/internal/providers/kiro/usage.go#L73) · [本仓估算](src/proxy/kiro.rs#L4132) · [参考图片缓存](https://github.com/ZyphrZero/kiro.rs/blob/9b56eba494ea6f082e5dcc20f24e4459a54c3289/src/image_resize.rs#L171) | 停止序列与用量尾帧的两种顺序已有双入口回归。Kiro 的 Share 目录已按描述符公开已知模型上限。Amazon Q 在同一查询期限内读取分页，明确拒绝会使旧目录失效。计量另用显式零、只有总数和完整缓存字段分别核对客户端、Share 和导出的数值与来源。Kiro 的 ToolSearch 在参考仓有结构化引用和转为工具名文本两种做法，先用同模型验证第二轮实际调用。Amazon Q 单独取证。已有重复图片的本地耗时及内存测量。引入跨请求缓存前还缺实际图片复用率。 |
| Qoder `qoder_cosy` 的 Global OAuth、Global PAT、CN OAuth | Hub 将长度与内容过滤分别投影为 Responses 不完整原因。cli2api 区分禁用额度包。本仓 COSY 终态验证后才发布续接引用，PAT 单独换 job token。管理端和签名 Share 现在读取同一账号目录，管理端返回公开别名对应的路由键。三通道的可消费额度持久化、Share 准入及并发续轮领取有本地回归。[Hub 终态对照](https://github.com/shuishuipingan/qoder2api-hub/blob/2b0981c99166d681cdc8c9b38629c8c1b7306634/tests/_test_web_response.py#L1203) · [参考额度测试](https://github.com/caigee-cmd/cli2api/blob/b45063780d05e4bb9864f5005fe183385919f421/internal/providers/qoder/quota_test.go#L86) · [本仓官方额度解析](src/clients/oauth/quota.rs#L1541) · [续轮](src/proxy/qoder_runtime.rs#L1968) | 逐种凭据重放续期、并行工具续轮与禁用额度桶。Global PAT 的 job token 单独计数。本仓已覆盖目录换版、撤权或到期后阻止旧请求发出。下一步按三种凭据核对实际撤权时刻与下一次生成结果。[本仓在途目录回归](src/proxy/forwarder/qoder_http_tests.rs#L1234) · [参考分站快照](https://github.com/shuishuipingan/qoder2api-hub/blob/2b0981c99166d681cdc8c9b38629c8c1b7306634/qoder_catalog.py#L1719) |
| CodeBuddy `codebuddy_oauth`、WorkBuddy `workbuddy_oauth`，各有国内与国际站 | 本仓按绑定账号的目录默认档发包，分别记录请求档和实际档。Hub 可保留目录接受的请求档位，cli2api 按模型选择档位及出站字段。workbuddy-switch 提供按站点扫描官方用量的实现，codebuddy2openai 与 WorkBuddy-Daily 分别可核对国内 Chat 和资源包到期。[本仓默认档合同](docs/provider/codebuddy-oauth.md#L333) · [本仓出站回归](src/proxy/codebuddy_runtime.rs#L1861) · [参考档位选择](https://github.com/caigee-cmd/cli2api/blob/b45063780d05e4bb9864f5005fe183385919f421/internal/providers/workbuddy/mapping.go#L29) · [Hub 档位映射](https://github.com/niyouqianma/workbuddy2api-hub/blob/9990a7a98684cceb64daa40e90575a01b8317c31/wb_proxy.py#L17861) · [官方历史](https://github.com/changexbc/workbuddy-switch/blob/22b318c1f44b335c2222e444abcc2d0f74e160f7/crates/wb-switch-core/src/modules/official_usage.rs#L33) · [国内出站](https://github.com/HanHan666666/codebuddy2openai/blob/8804ad6a774be236c32647a08980866557d9b3dd/converter.py#L357) · [资源包到期](https://github.com/L0NE-6/WorkBuddy-Daily/blob/71bc8fe42a02c00e94b069c9da518f9c13422bf4/credits_report.py#L273) | 两产品两站的固定目标、透传和自动选择已按签名 Share 实发验收。字符串错误帧已有修复。用请求 low、目录默认 high 的组合核对 Share 的 requested / effective。按产品、站点和绑定凭据复查目录撤权及同日跨周期 credits。UID 相同也需分别验证目录、刷新和官方扣减记录。官方用量扫描已有 3000 行截断、跨窗口去重和停滞回归。[请求与出站档记录](src/proxy/forwarder.rs#L21592) · [用量扫描对照](src/clients/oauth/codebuddy.rs#L3407) |
| Trae 国内 SOLO `trae_solo`、国内 raw `trae_raw_chat`、国际 raw `trae_raw_chat_intl` | Hub 的 SOLO 用结构化工具，raw_chat 支持图片，国际 raw 有独立 Bearer 和数据面。本仓三个驱动各自绑定。SOLO 拒绝图片，raw 的文本工具模拟须显式开启。国内目录变更会撤销旧的准备结果，国际走显式模型。[参考 SOLO](https://github.com/shuishuipingan/trae2api-hub/blob/f7b75787680c7aded6b277aee05ddfc7fbac4ba8/trae_proxy.py#L6324) · [参考 raw](https://github.com/shuishuipingan/trae2api-hub/blob/f7b75787680c7aded6b277aee05ddfc7fbac4ba8/trae_client.py#L703) · [本仓 raw](src/proxy/trae/raw.rs) · [撤权及国际路径](src/proxy/forwarder/trae_r7_tests.rs#L145) | 国内目录的窗口、输出长度和图片声明已有绑定回归。按三条通道分别实测登录、轮换、模型、首段和工具第二轮。国际 raw 单验用户指定模型。新版 Hub 接受用户消息内联的 PNG、JPEG、WebP 和 GIF。按指定 function 和模型分别发送图片专有信息与无图对照，在同一账号上核对模型确实读到图片及对应计量。[Hub 图片限制](https://github.com/shuishuipingan/trae2api-hub/blob/f7b75787680c7aded6b277aee05ddfc7fbac4ba8/trae_proxy.py#L6185) · [本仓 SOLO 入口](src/proxy/forwarder/trae_r6_tests.rs#L358) |
| GitHub Copilot `github_copilot` | CLIProxyAPI 将 Decisions 单独作为非流式操作。magpie 利用套餐与 SKU，教育账号可以与付费账号共享 plan 字符串。本仓管理端发现和生成前的校验已使用目录 `billing.restricted_to`、账号权益和端点，未知套餐显式标为 unverified。签名 Share 已复用绑定席位目录，并按固定或透传策略选择可见模型。[参考端点](https://github.com/router-for-me/CLIProxyAPI/blob/1c0d1cd5fea1cb2aeda5a06358bf74ae9277a3cd/internal/runtime/executor/copilot_executor.go#L315) · [参考 SKU](https://github.com/yetone/magpie/blob/caae3c14a286d6f325cfe424eabd6c85125d375b/internal/provider/copilot_entitlement.go#L12) · [本仓回归](src/proxy/forwarder/copilot_native_tests.rs#L1330) | 有限 premium、组织池、套餐标签及 Share 月界已用官方回执形状离线验收。原生 Responses 的输出项 ID 和双工具续轮已有回环回归。用套餐升降级、企业域和短票轮换分别核对发现与生成。Decisions 需账号目录声明、已知调用方和真实非流终态，再单独定义操作。 |
| Kimi Code OAuth `kimi_code` | OmniRoute 从账号目录提取协议、effort、上下文和模态。CLIProxyAPI 的 Home 专项在其给定能力下把 K3 的 `max` 映射为 `high`。本仓管理端展示原始声明，Share 投影本地别名，实际请求按本仓 K3 参数合同发送。静态 Key 用独立的套餐配置。桌面仓 `55f5db084:src-tauri/src/services/kimi_oauth/mod.rs` 按账号配对 .com 和 .ai 域名，本仓 OAuth 固定使用 .com。[参考模型发现](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/tests/unit/kimi-coding-model-discovery.test.ts) · [Home 特定行为](https://github.com/router-for-me/CLIProxyAPI/blob/1c0d1cd5fea1cb2aeda5a06358bf74ae9277a3cd/internal/runtime/executor/kimi_home_model_capabilities_test.go#L52) · [本仓发现和生成](docs/provider/kimi-code.md) | 显式未完的目录和按实际目标投影的别名描述已有回环回归。国内账号再取同设备、同模型的目录、生成与撤权回执，核对声明默认档、本地默认档和逐次实际 effort。国际区另验同账号授权、生成及额度域名。原生 Responses 验工具第二轮及截断。OAuth 与静态套餐的周窗重放已做本地回归。 |
| Ollama Cloud `ollama_cloud` | 本仓用 Provider 的 Cloud key，把客户端请求桥接到 Chat。官方 daemon 的 Responses 路由另有 cloud passthrough 与 ChatHandler。9router 的本地 NDJSON 使用不同转换器。[官方路由](https://github.com/ollama/ollama/blob/b68b112bd8868d6278250d7d4bdfafa5cbf035c8/server/routes.go#L1925) · [9router NDJSON](https://github.com/decolua/9router/blob/eb712ca821f0ba6bc41043fbd14494c5af5daba5/open-sse/translator/response/ollama-to-openai.js) · [本仓流回归](src/proxy/forwarder/ollama_r5_tests.rs) | 保留 finish 后的合法尾部 usage，以及迟到内容应失败的回归。Cloud 原生 Responses 另用 Cloud key 验同模型工具第二轮、长度终止及计量。[端点证据](assets/contract/r7-conditional-research.json) |
| DeepSeek 导入账号 `deepseek_account`、API Key `deepseek_api` | 网页凭据支持会话复用，OmniRoute 对 FINISHED 后的搜索元数据留短暂读取窗口。本仓区分过期会话重建与 401，静态 Key 另走 Messages/Chat。两种凭据来源和域名分开验收。[参考尾帧](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/executors/deepseek-web-done-terminator.ts#L34) · [本仓会话](src/proxy/deepseek_runtime.rs) · [独立端点研究](assets/contract/r7-conditional-research.json) | Web 编译、尾读、取消及 Share 对账已纳入回归。下一步用实际搜索请求核对引用到达延迟，复核 750 毫秒的取值，并对 401 与会话失效分别计数创建和生成。Key 的原生 Responses 需完整工具续轮和失败终态回执。 |
| Bedrock `aws_bedrock`、`nvidia`、`openrouter`、官方 Key `claude` / `codex`、Bearer `claude_auth` 和 Custom | Bedrock 有 AK/SK 和 bearer，两条凭据均进 Converse。流须校验 CRC、messageStop 和尾部 metadata。NVIDIA 的两个 Profile 与 OmniRoute 同走 Chat，参考目录为部分模型单列工具能力。参考 OpenRouter 的默认 Chat 和独立 key 验证，需和本仓按 Profile 使用的 Messages/Responses 区分。Custom bearer、Key、不同上游协议按具体绑定验收。[参考 Converse](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/executors/bedrock.ts#L584) · [参考 OpenRouter](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/config/providers/registry/openrouter/index.ts) · [本仓 Bedrock](src/proxy/bedrock.rs#L360) · [Custom 及静态驱动](assets/contract/provider-registry.json) | 按凭据和驱动回归生成、工具和错误映射。公开目录单验可读性，凭据有效性用需要认证的操作检验。NVIDIA 按具体模型核对工具能力。Custom Gemini Native 已有候选分段回归，其他三种 Custom 上游现已按协议读取完整目录并拒绝错误信封。[参考 NVIDIA](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/config/providers/registry/nvidia/index.ts) · [本仓静态绑定](src/proxy/provider_ops/static_r5_tests.rs#L2) |
| OpenCode Zen `opencode_zen`、隐藏 Grok Web / Perplexity Web、退役 Gemini CLI `gemini_cli` | 首选 zen-gate 用免费目录按模型选择实际协议。本仓 Zen 不需要 OAuth 账号，等待合法终态及正常 EOF。cli2api 新增的 Go 用量窗口属于另一种账号与套餐。隐藏 Web 遇到替换旧文本的快照，先聚合再投影。退役 CLI 只有旧记录读兼容。[Zen 目录](https://github.com/LAGcomcom/zen-gate/blob/58fa1b7bd98662696ff92777c3c7e4957058b111/internal/lane/catalog.go#L48) · [Go 套餐窗口](https://github.com/caigee-cmd/cli2api/blob/b45063780d05e4bb9864f5005fe183385919f421/internal/providers/opencode/quota.go#L162) · [参考协议收尾](https://github.com/LAGcomcom/zen-gate/blob/58fa1b7bd98662696ff92777c3c7e4957058b111/internal/lane/stream.go#L428) · [Perplexity 替换事件](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/executors/perplexity-web/protocol.ts#L449) · [本仓 Web 会话](src/proxy/web_session.rs) · [退役说明](docs/provider/gemini-cli.md) | Zen 保留目录撤权、暂停续轮、缺终态回归。Web 若要提早发首段，先用替换和撤回样本验证已发文本的可修订性。退役 CLI 验旧记录读取和新建拒绝。 |
| 静态 Coding Plan 的 10 种产品与区域组合 | Kimi、智谱国内/国际、百炼国内/新加坡各走 Messages/Chat。MiniMax 国内/国际、火山北京、小米中国/新加坡走 Messages/Responses。参考小米 Token Plan 的 OpenAI 出站是 Chat。百炼和小米在本仓的额度来源标为 unavailable。[本仓 20 个 Profile](assets/contract/coding-plan-registry-manifest.json) · [参考小米出站](https://github.com/decolua/9router/blob/eb712ca821f0ba6bc41043fbd14494c5af5daba5/open-sse/executors/xiaomi-tokenplan.js#L13) · [逐套餐对照](#静态-coding-plan) | Kimi 两种凭据已有相同时间窗的离线对照，实号按同套餐、同一观测时刻核对。MiniMax 零倒计时已有双窗口回归，具名模型桶须按同站套餐核对作用域。其余按区域逐一验工具 ID、终态及缓存用量。火山分别测生成 key 和计量凭据。对缺官方额度的套餐保留未知状态。 |

### 账号取证顺序

操作索引中的 242 项都待实号验证，其中 233 项有本地夹具、9 项有历史证据。每项记录绑定账号的匿名标识、区域、实际模型、请求与响应、终态和用量来源。Cursor 和 Grok 的两组成对回执最先影响路由决策。[操作证据](assets/contract/provider-conformance-evidence.json) · [条件能力](assets/contract/r7-conditional-research.json)

1. **Cursor OAuth。** 通过管理员 `POST /api/providers/:id/fetch-models` 主动读取绑定账号的目录，记录 HTTP 状态、媒体类型、脱敏的目录形状和完整模型 ID。签名 Share 的 `GET /v1/models` 标记 `cursor_local_selectors`，其结果可作本地选择器对照。OmniRoute 还发送桌面客户端元数据，当前最小 JSON 请求能否在各账号得到目录须以实号核对。分别取两个绑定的可见模型，再取同一绑定的撤权或空目录及对应模型的一次生成结果。只有对上游可见性、撤权和实际可调用性的关系取得证据后，才调整 OAuth 对外目录与推理选模。SDK 独立验收凭据轮换和精确 `-fast` ID。[管理入口](https://github.com/Xiechengqi/tokenswitch-client/blob/da751ef7033235ffe4e46277f0a5309f6ff685a0/src/api/cursor_models.rs) · [选择器](https://github.com/Xiechengqi/tokenswitch-client/blob/da751ef7033235ffe4e46277f0a5309f6ff685a0/src/proxy/cursor/model.rs) · [OmniRoute 的 JSON 请求与人工补项](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/src/lib/providerModels/cursorAvailableModels.ts#L96)
2. **Grok OAuth direct。** 本仓已把普通 502/503 与 429 分开。429 的冷却时长区分请求和 token 窗口，冷却作用于整个绑定账号。sub2api 有按模型处理容量压力的分支。先拿同账号、同窗、模型 A 被限与 B 仍可用的成对样本，并以账号全局耗尽作反例。有可信范围时再按模型记录，两个 Share 按相同的实际模型验证范围。现有 direct 超时与慢下游回归一起保留。[本仓冷却写入](src/proxy/forwarder.rs#L20675) · [429 回环](src/proxy/forwarder/grok_r6_tests.rs#L398) · [参考模型范围](https://github.com/Wei-Shaw/sub2api/blob/ab99d56e9626e6cd731592dae8553c9758a0efa2/backend/internal/service/openai_gateway_grok.go#L2002)
3. **Kimi Code 国内 OAuth。** 同一次主动拉取后，通过签名 Share 检查目录时间和别名，再对已适配模型做一次实际生成。优先收集高速档或 K3 从目录消失前后的成对回执，区分目录更新、套餐撤权与生成端暂时失败。OmniRoute 的目录测试使用 0.26.0 客户端元数据，本仓请求使用 `KimiCLI/1.37.0`。取证时记录实际版本，把目录声明的 effort 与出站字段、上游结果逐项核对。[Kimi 发现和生成](docs/provider/kimi-code.md)
4. **渠道扩展。** Trae SOLO 用同账号无图请求对照图片理解。Kimi 国际区成对验证授权、推理和额度域名。Ollama Cloud 原生 Responses 用 Cloud key 验证第二轮工具结果，Gemini 自动续段先核清两段 token 是增量还是累计。每份回执记录账号类型、区域、实际模型、协议、生成次数、终态和用量来源，再按对应 Profile 的操作证据评审实验标记。[Trae SOLO](docs/provider/trae-solo.md) · [Kimi](docs/provider/kimi-code.md) · [Ollama daemon 的 Responses 路由](https://github.com/ollama/ollama/blob/b68b112bd8868d6278250d7d4bdfafa5cbf035c8/server/routes.go#L1925) · [OpenCode 检查点续段](https://github.com/anomalyco/opencode/blob/cd0d037d68f389230c6452f846b3a43635cf2bf9/packages/ai/src/protocols/gemini.ts#L798)
5. **单独的工具操作。** Copilot Decisions 需同一席位的目录声明、实际调用方和非流式结束响应。Kiro ToolSearch 需包含第一次返回的工具引用和第二次模型选用该工具的回执，Amazon Q 的权益单独核对。[逐类验收](#各账号类型的后续验收)

## 上轮已实施的目录改进

以下记录进入本次分析时已经存在的目录与 Web 改动，以及当时的复现数据。

| 范围 | 实施前的差距 | 工作树的实现与验收 |
| --- | --- | --- |
| Kimi Code · Share 准入 | 目录撤空后，测试预期已登记的 `kimi-k3` 收到模拟上游 403，实际先收到 Share 本地 409。失败夹具的 SQLite 标记为 `shadow_verified`。同一二进制、同一用例仅在该进程启用已提交的 SQLite 后通过，包括两次目录请求、一次发往 `k3` 的生成和上游 403。 | 同一套签名请求分别验证两种 SQLite 状态。已提交时，已登记的 `kimi-k3` 只向模拟上游发一次 `k3` 请求并收到 403。shadow 时在本地返回 `409 CAPABILITY_UPGRADE_REQUIRED`，生成次数为零。未登记的模型在两种状态下均得到本地 400。 [Kimi 正反用例](src/api/mod.rs#L5609) · [Share 准入写入](src/state/share_value_quota.rs#L2273) · [SQLite 要求](src/repository/server_sqlite/capability_context.rs#L69) · [可复用的夹具](src/state/share_capability_tests.rs#L2) |
| 通用 Share · 路由策略与别名 | Antigravity IDE、Agy CLI 和 GitHub Copilot 的签名 `GET /v1/models?app=claude` 都列出了 `mode`，以及 `single` 或 `passthrough`。通用目录读取器把 `modelMapping` 同时当路由策略和旧式别名表，把控制字段的键和值加入结果。 | 目录读取器识别固定上游、旧式直接映射、嵌套 mappings 与启用规则中的具体模型名。控制字段、禁用规则和通配模式不生成模型。显式模型 ID 可继续使用与策略值相同的文字。 [模型收集器](src/api/models.rs#L418) · [现行路由策略](src/domain/providers/model_routing.rs#L34) · [参考按已注册模型列举](https://github.com/router-for-me/CLIProxyAPI/blob/1c0d1cd5fea1cb2aeda5a06358bf74ae9277a3cd/internal/registry/model_registry.go#L1579) |
| Antigravity IDE、Agy CLI · 模型撤权 | 两条通道均把 `disabled:true`、`available:false`、`authorized:false`、`isInternal:true` 和非对象行解析为模型。即使被禁用的一行还声明 `supportsWebSearch:true`，该能力也进入描述符。后续账号能力观察又按描述符是否存在判断目录和模型族。CLIProxyAPI 在加入可用目录前先收集明确拒绝的 ID。 | 明确拒绝优先于大小写或资源前缀不同的同一 ID。被拒绝的 ID 也不能通过弃用别名写入搜索能力。仅含拒绝项的完整回执发布空目录，非对象描述符返回发现错误。收到账号级 401/403 后，同凭据后续暂时失败不能恢复被拒绝前的缓存。 [本仓解析](src/clients/oauth/antigravity_models.rs#L644) · [账号能力写入](src/state.rs#L6966) · [参考状态字段](https://github.com/router-for-me/CLIProxyAPI/blob/1c0d1cd5fea1cb2aeda5a06358bf74ae9277a3cd/sdk/auth/antigravity_catalog_models.go#L22) · [参考处理顺序](https://github.com/router-for-me/CLIProxyAPI/blob/1c0d1cd5fea1cb2aeda5a06358bf74ae9277a3cd/sdk/auth/antigravity_models.go#L519) |
| Copilot、Antigravity IDE、Agy CLI · 绑定账号目录 | 管理端按绑定席位或 Google 账号查询。上述三个产品的 Claude 入口 Share 读取本地配置，样本中的 `configured-only` 均被列出，响应缺少目录来源。Copilot 已在生成前检查席位的套餐和端点，受影响的是客户端选模。Google 两条通道的 Gemini List/Get 又从同一选择结果生成。 | 签名目录复用绑定席位或项目的管理发现和来源时间。透传列出当前可见 ID，固定策略要求实际目标存在，并将明确定义的客户端别名映射到目标能力。空目录撤下配置项。Copilot 的短票、目录与套餐检查继续由推理路径执行。IDE 和 Agy 分别验签名 List/Get。 [管理端入口](src/api/providers.rs#L3578) · [签名目录](src/api/models.rs#L98) · [Gemini List/Get](src/api/models.rs#L21) · [Copilot 席位与发包回归](src/proxy/forwarder/copilot_native_tests.rs#L1330) · [参考席位样本](https://github.com/yetone/magpie/blob/caae3c14a286d6f325cfe424eabd6c85125d375b/internal/provider/copilot_plan_models_test.go#L15) |
| Google API Key、Custom Gemini Native · 分页发现 | 通用发现只发一次 GET。第一页带 `nextPageToken` 时第二页模型消失；HTTP 200 的错误对象、坏模型行及真实空数组都能成为成功空目录。OmniRoute 有实际发两次请求的回归。 | 沿用绑定鉴权读取所有页，在一次操作时限内最多读取 16 页、合计 8 MiB。完整空数组有效，重复 ID 去重。异常行、方法矛盾、重复 token、后页 HTTP 错误及任一预算耗尽均返回错误，半份目录不会被发布。 [分页实现与失败回归](src/api/providers/gemini_catalog.rs) [分页请求](src/api/providers/http_catalog.rs) · [逐行校验](src/api/providers/gemini_catalog.rs#L36) · [参考两页与重复 token](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/tests/unit/provider-models-route.test.ts#L1161) · [本仓不完整页回归](src/api/providers/gemini_catalog.rs#L119) |
| 四种 Gemini 入口 · 逐模型方法 | 同一个 Custom 原生绑定，管理 API 读到某模型仅声明 `embedContent`，Share 对这个模型却列出生成、流式生成和计数三项。List 和 Get 都将驱动级的固定数组写到每个模型。原生驱动本身可以接收嵌入动作。 | 原生 List/Get 取模型声明与驱动实际动作的交集。仅嵌入的模型可列出 embedContent，缺声明显示空方法表。原生固定路由只公开可用于实际 URL 的模型资源名。两条 OAuth 和 Custom 转换桥各沿用自己的动作合同。 [双 Profile 签名回归](src/api/gemini_bound_catalog_tests.rs) [Share 模型投影](src/api/models.rs#L64) · [驱动动作](src/domain/providers/gemini_ingress.rs#L51) · [参考按模型读取方法](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/src/lib/providerModels/geminiModelsParser.ts#L55) |
| Kiro、Amazon Q · 模型上限 | 管理端和首选参考 kiro.rs 均保留每个模型的输入、输出上限。Share 只遍历 ID，两个限制都置空，每行统一标成 text/image。参考夹具中一个模型为 200,000 输入、64,000 输出，另一行仅有 ID。 | Kiro Share 使用逐模型描述符。输入与输出上限可独立缺省。管理端分别保留模型声明与驱动支持的输入类型，Share 公布两者交集。Amazon Q 从自己的目录投影两个 token 上限。 [Kiro 描述符](src/clients/oauth/kiro_runtime.rs) [Kiro 管理输出](src/api/providers.rs#L5156) · [Share 投影](src/api/mod.rs#L1748) · [参考双模型夹具](https://github.com/ZyphrZero/kiro.rs/blob/9b56eba494ea6f082e5dcc20f24e4459a54c3289/src/kiro/model/available_models.rs#L65) |
| Cursor、Qoder、Kimi · 已保存供应商选模 | Cursor、Qoder、Kimi 的管理 API 已在工作树中支持发现。固定模型编辑器只为 Buddy 和 Zen 接入动态选项，其余走文本框。现有 `fetch_models_for_config` 只接收 URL 与 Key，无法表达这些绑定账号的站点、代次及专用驱动。 | Cursor OAuth、Cursor SDK Key、Qoder、Kimi 的固定模型编辑器通过已保存的 App、供应商修订和运行时指纹读取目录。切换未保存的绑定会停用旧结果，可继续手工编辑。Qoder 展示公开名及路由键，选中后只更新草稿。 [Web 命令](src/api/invoke/handlers.rs) · [编辑控件](web-src/src/server/providers/bundles/SavedModelSelector.tsx) [编辑器](web-src/src/server/providers/bundles/ProviderBundleEditor.tsx#L1600) · [普通文本回退](web-src/src/server/providers/bundles/BuddyModelSelector.tsx#L72) · [旧发现命令](src/api/invoke/handlers.rs#L360) · [Web API](web-src/src/lib/api/providers.ts#L499) |

### 实施前的本地复现

- **Share 目录。** 使用修复前工作树编出的库、正式签名路由、模拟账号和本机上游。三个产品各测旧记录、固定上游 `chosen-upstream` 和显式透传，共 9 次。旧记录返回 `configured-only, mode, single`，固定策略多返回 `chosen-upstream`，透传返回 `configured-only, mode, passthrough`。9 次均为 HTTP 200，每次读取期间模拟目录调用增量为 0。另以相同样本核对两条 Google 通道的正式目录客户端，两者各解析出全部 6 行；Copilot 目录客户端从模拟席位回执解析出 `returned-by-account`。这些样本分别检验目录展示和上游字段解析，生成授权由专用转发回归覆盖。[签名发现入口](src/api/mod.rs#L1501) · [本地模型来源](src/api/models.rs#L367) · [Copilot 目录解析](src/clients/oauth/copilot_models.rs#L276)
- **Gemini 管理 API。** 以隔离配置启动修复前的二进制，创建指向本机模拟上游的 Custom Gemini Native，通过 `POST /api/providers/:id/fetch-models` 给出 6 种回执。两页仅返回第一页的 `first`。显式空数组、`{}`、缺 ID 的单行和带 `error` 的对象均返回空列表。两个同 ID 行返回两个 `same`。6 次均为 HTTP 200、`outcome=success`、`source=upstream`、`stale=false`，各发一次目录 GET。Google 官方 Key 的影响按同一驱动和路径推导，线上分页次数待账号观测。[驱动与 Profile](assets/contract/provider-registry.json) · [目录 URL](src/proxy/adapters.rs#L591) · [成功响应](src/api/providers.rs#L1002)
- **Gemini Share。** 另建启用透传的 Custom Gemini Native，给 `embed-only`、`text-only` 两个模型分别返回 `["embedContent"]` 和 `["generateContent","countTokens"]`。管理 API 的原始行保留了两组区别。签名 `GET /v1beta/models` 和 `GET /v1beta/models/embed-only` 对嵌入模型均返回 `["generateContent","streamGenerateContent","countTokens"]`；List 还列出 `models/mode` 与 `models/passthrough`。两个 Share 请求期间模拟上游调用增量为 0。[Gemini List/Get 入口](src/api/mod.rs#L7106) · [响应构造](src/api/models.rs#L64)

Claude OAuth 的 requested/effective effort、Codex 的 WS 协商和重置券、Grok direct 超时、Qoder 三种凭据的续轮，以及 Buddy 两产品两站的终态和用量已有本地实现。下一批实号取证优先验证 Cursor/Kimi 同账号目录撤权与实际生成、Grok 同窗两模型的限流范围，以及 Buddy 同站点的额度跨周期扣减。Trae SOLO 图片、Ollama Cloud 原生 Responses、Kimi 国际域和 Copilot Decisions 分别按自己的操作门槛验收。242 条操作记录均为 `live_pending`，实验标签按对应 Profile 的真实操作回执评审。[逐类矩阵](#各账号类型的后续验收) · [账号取证顺序](#账号取证顺序) · [操作证据](assets/contract/provider-conformance-evidence.json)

## 分析开始时已有的后端与 Web 改动（2026-12-02）

开始本次对照时，以下改动已在工作树中。产品合同含 29 个 ProviderType、49 个 ProviderType/App 组合和 93 个 Profile。下表记录各改动的正式入口和已有回归。上轮目录与选模的改动另表记录。[已有目录改动](#上轮已实施的目录改进) · [产品覆盖](docs/provider/coverage.md)

| 供应商 | 触发条件与当前行为 | 实现与验收 |
| --- | --- | --- |
| DeepSeek Web 导入账号 | 已发出生成的流式、整包和工具请求共用一条请求记录。截断或终态后追加正文结算为 502，客户端取消结算为 499，已观察到的 token 标为估算。FINISHED 后最多等待 750 毫秒收齐引用，超时到达时跳过尚未收完的行。 | 12 组尾帧组合及 3 组取消用例各只生成一次。重读转发路径落盘的数据后，请求 ID、终态、token 总数和 Share 的一次扣量仍吻合。[转发](src/proxy/forwarder.rs) · [回归](src/proxy/forwarder/deepseek_settlement_tests.rs) |
| Claude OAuth | 主动查询的 1% 与生成响应头的 0.01 均表示已用 1%。按模型返回的 Fable、Opus、Sonnet 周窗独立展示。具备原始主动回执的旧快照可以重算。Share 的账号周期继续取账号级周窗。 | 核对主动、被动、模型专属周窗、旧数据恢复，以及请求和实际推理等级的 Share 导出。[额度](src/domain/accounts/claude_quota.rs) · [Share 周期](src/domain/sharing/quota_cycle_source.rs) · [推理等级](src/proxy/forwarder/claude_effort_tests.rs) |
| GitHub Copilot | 同一席位回执决定套餐标签、premium 精确余量及展示状态。缺消费读数、无限、组织池可用分别显示，已明确的组织池耗尽单独标记。只有当前账号、域名及短票代次的官方回执能提供 Share 月界，回执的有限额度和结束时间都要与缓存档位相符。 | 检查精度、过期和重复回执，并用“缓存有月界、原始回执缺月界”作为反例。旧快照只在原始凭据范围和取数时刻相符时重算。[回执解析](src/domain/accounts/copilot/quota.rs) · [Share 月界](src/domain/sharing/quota_cycle_source.rs) · [卡片](web-src/src/components/CopilotQuotaFooter.tsx) |
| Kimi Code OAuth、静态 Kimi Coding Plan | 新旧回执共用一个解析器。5 小时、1 天、7 天、月总及月代码各有独立窗口。相容的次数和比例可以并存，例如显示 40/100 次、40.12%。只有唯一、有效的账号级七天结束时间能同步 Share。重放和重启保留已扣用量。 | 两种凭据各自取数，OAuth 供应商卡按绑定账号与代次查询。旧 OAuth 快照可按原回执和原时间重算。只有月窗、模型周窗或互相矛盾的周界都有回归。[统一窗口](src/domain/providers/coding_plan/kimi.rs) · [Share 重放](src/domain/sharing/shares.rs) · [供应商卡](web-src/src/server/providers/bundles/ProviderBundleCard.tsx) |
| Kimi Code OAuth 模型发现 | 管理端原先将陌生上游 ID 列成可选项，某些缺少目录数组的响应也会显示为成功空目录。现主动查询绑定账号，返回已适配的上游 ID、显示名与原始描述。签名 Share 使用同一份目录展开别名，刷新得到空数组时立即撤下旧选项。 | 分别核对授权头、设备头、目录时间、上游请求数和账号观察。账号重建、换票或换设备时丢弃迟到的目录或旧缓存。排队的刷新在取得账号锁时复核原凭据。静态 Kimi Coding Plan 仍按套餐 Profile 发现。[管理入口](src/api/providers.rs#L4137) · [回环](src/api/mod.rs#L5552) · [推理选模](src/proxy/kimi.rs#L51) |
| OpenAI / Codex OAuth | 五小时已用 90% 在倒计时 15,300 和 15,301 秒下都显示 90%。读取主动与被动额度时沿用上游的已用百分比。仅有相对重置时间时按本次观测时间换算。旧主动快照按原始字段、当时会触发翻转的条件和取数时间校正。 | 限流标志、七天窗口与重置券确认各自取证。重复兑换回执只触发一次 Share 周期重置。[主动额度](src/clients/oauth/quota.rs) · [被动与旧快照](src/domain/accounts/codex_quota.rs) · [兑换对账](src/state/account_reset/reconciliation.rs) |
| Antigravity IDE | `retrieveUserQuota` 只有区间 [0, 1] 内的数值能成为已测余量。剩余 0、0.25、1 分别显示已用 100%、75%、0%。缺失、非数值、越界模型进入“待观测”，混合回执保留可测模型；所有具名桶缺少有效读数时清除旧汇总。 | 覆盖模型容量、旧快照、Web 与 Share。Agy 的 Summary 和 IDE 的模型目录各有独立解析与回归。[IDE](src/domain/accounts/antigravity_quota.rs) · [Web](src/api/subscription_quota.rs) · [Share](src/domain/sharing/router_contract.rs) · [Agy](src/clients/oauth/quota/agy.rs) |
| Kiro、Amazon Q | 实际匹配的停止序列可跨纯用量尾帧及重复的停止通知保留。上游明确拒答时，以拒答结束并清除匹配串。 | 两个独立 Provider 通过 Messages 正式入口接收 AWS EventStream。交换停止与用量顺序，覆盖缺串、重复和拒答，检查非流响应和 SSE 末帧的匹配串及生成次数。两条请求的最终日志各记 9 个输出 token。[终止状态](src/proxy/kiro/response.rs) · [转发回归](src/proxy/forwarder/kiro_feature_tests.rs) |
| Cursor OAuth、SDK Key | 原管理端对两个绑定的模型拉取都可能返回 501。OAuth 现在用绑定账号查询 `AvailableModels`，保留大小写、effort 和 `-fast` 后缀。上游空目录返回零项。SDK Key 主动刷新写入该凭据的目录缓存。 | OAuth Share 标注本地选择器来源，SDK Share 从同一份目录派生别名。账号重建、取数时换票、空目录和撤权有独立断言。[控制面](https://github.com/Xiechengqi/tokenswitch-client/blob/da751ef7033235ffe4e46277f0a5309f6ff685a0/src/api/cursor_models.rs) · [正式入口回归](https://github.com/Xiechengqi/tokenswitch-client/blob/da751ef7033235ffe4e46277f0a5309f6ff685a0/src/api/providers/cursor_catalog_tests.rs) |
| Qoder Global OAuth、Global PAT、CN OAuth | 管理员拉取原本也走到 501，签名 Share 和推理已有 COSY 账号目录。管理入口现复用绑定账号、站点及凭据代次相同的目录，给出公开名称和实际路由键。 | 同一份目录下 `glm-5.3` 的路由键为 `gmodel`。chat 屏蔽的模型及只出现在 app 场景的模型不会进入可选项，空目录保持为空。既有目录有效期内，管理和 Share 读取产生一次上游目录请求。[管理入口](src/api/providers.rs#L4207) · [目录投影](src/proxy/qoder_runtime.rs#L260) · [三通道回归](src/api/mod.rs#L6325) |

Buddy 国内与国际的 SSE 错误、Ollama/Kimi 的 Chat 尾帧、Google Key/Custom 的 Gemini 分段、Grok direct 的读取超时、Antigravity/Agy 的工具签名以及 MiniMax 双窗口已列入整体现有回归。Cursor 的 SDK 与 OAuth、Qoder 三种凭据、Trae IDE/SOLO 和其他静态绑定沿用各自的请求入口。[已有修复及样本](#工作树已有的修复) · [所有账号的逐项验收](#各账号类型的后续验收)

### 上轮验证记录

Kimi 的 69 项定向后端测试已通过。此前整套回归中唯一失败的 403 用例现按独立 SQLite 状态分别断言上游 403 和本地 409。目录专项回归覆盖带空格与加号的分页 token、仅嵌入方法的签名请求、撤权、账号隔离，以及按模型缺省的 Kiro 上下文上限。Web 选模按管理命令、TypeScript 类型检查和生产构建验收。实号状态以操作证据记录为准。[本地 Gemini 回环](src/api/gemini_bound_catalog_tests.rs) · [操作证据](assets/contract/provider-conformance-evidence.json)

### 专项复核

- **Cursor 的管理端 501。** 基线的管理入口已通过驱动能力检查，随后调用通用发现。该路径只能为常规上游协议拼出目录 URL，Cursor 的 `Special` 协议返回空值并触发 501。两个凭据现分别走账号 OAuth RPC 和 SDK 公共 API。只有 SDK 的新鲜目录会影响推理时传递完整 `-fast` ID 的决定。[原错误出口](src/proxy/provider_ops.rs#L1008) · [通用 URL](src/proxy/adapters.rs#L591) · [管理发现](https://github.com/Xiechengqi/tokenswitch-client/blob/da751ef7033235ffe4e46277f0a5309f6ff685a0/src/api/cursor_models.rs) · [推理使用目录的条件](https://github.com/Xiechengqi/tokenswitch-client/blob/da751ef7033235ffe4e46277f0a5309f6ff685a0/src/proxy/cursor/agent_driver.rs#L194)
- **Kimi 的发现与推理权限。** `codex.kimi_code` Profile 默认固定上游模型，显式选择 `passthrough` 后，未登记的 ID 在本地返回 400。没有 Profile 的旧记录可能从本地目录推导出固定模型，分析请求时需查看编译后的 `model_policy`。成功空目录会撤下 Share 的所有别名，并写入当前无可选模型的观测。能力面板记录该身份的取数时刻，有效期 24 小时。对已经登记的模型，生成入口仍然按别名构造出站请求。将目录缺项升级为发包前的拒绝条件，需要先查清同一账号的目录是否完整、撤权多久可见，以及当时生成端点的结果。临时失败返回的旧目录带取数时间；协议漂移和权威空数组可以在管理及 Share 输出中区分。[旧记录的固定模型](src/domain/providers/model_routing.rs#L85) · [本仓模型映射](src/proxy/kimi.rs#L51) · [账号目录](src/state.rs) · [管理与 Share 回归](src/api/mod.rs#L5609)
- **Codex 的过载与 WS。** 取两种正式 Responses 输入：HTTP 503 带 `Retry-After: 326`，以及成功建立 SSE 后的同一过载错误。等待超过本地重试预算时，两者都向调用方返回 326 秒且只发送一次。原生 WS 已测已发出的 `response.create` 遇过载不转 HTTP 重放。参考 CLIProxyAPI 在明确为终止性过载时发送错误负载和 1013 关闭帧。本仓若在已开始输出或可继续使用的会话上主动断开，会改变客户端的重连条件；是否需要新增 1013 仍需指定客户端版本的重连与生成次数样本。[本仓退避](src/proxy/forwarder/codex62_tests.rs) · [原生 WS](src/proxy/forwarder/codex_r4_tests.rs) · [参考关闭码回归](https://github.com/router-for-me/CLIProxyAPI/blob/1c0d1cd5fea1cb2aeda5a06358bf74ae9277a3cd/sdk/api/handlers/openai/openai_responses_websocket_overload_test.go#L179)
- **Kiro 图片。** 用现有离线测量连续五次处理同一张 768×768 合成 PNG。未优化测试构建的单次耗时中位数为 1.353 秒，范围 1.346–1.356 秒。输入、输出 base64 字段分别为 2,360,592 和 263,636 字节，请求预算记录的峰值为 26,523,451 字节，每次释放后归零。目前同一请求仅保留最后一次重复图片，跨请求会重新处理。在这五次刻意重复的输入上，若保存首次输出，后四次具备复用条件，每条缓存至少占用该输出字段的字节。是否值得启用进程级缓存，还需实际图片重复率与保留时长。[本仓测量](src/proxy/kiro/image.rs) · [参考缓存](https://github.com/ZyphrZero/kiro.rs/blob/9b56eba494ea6f082e5dcc20f24e4459a54c3289/src/image_resize.rs#L150)
- **其余请求入口。** Cursor 已有凭据轮换、热续接与并发冷重建的隔离回归。Qoder 的三种凭据分别验证可消费额度与 Share 准入。Trae raw 和 SOLO 分别验证多模态输入和权益。Bedrock 两种静态凭据、Zen 空闲取消及静态套餐按独立驱动走回环。所用输入和各通道的待验操作详列在矩阵中。[Cursor](https://github.com/Xiechengqi/tokenswitch-client/blob/da751ef7033235ffe4e46277f0a5309f6ff685a0/src/proxy/cursor/agent_driver.rs) · [Qoder](src/proxy/forwarder/qoder_http_tests.rs) · [Trae](src/proxy/forwarder/trae_r6_tests.rs) · [静态供应商](src/proxy/provider_ops/static_r5_tests.rs) · [逐类验收](#各账号类型的后续验收)

## 上轮实施前的对照（2026-12-02）

以下对照记录的是开始本批实施前的输入、输出和验收设计，以 `main@7149228` 及当时的未提交工作树为基线。20 个本地参考仓的提交、入口和取证范围见下表。[参考仓与提交](#参考快照与基线验证) · [逐类对照和验收](#各账号类型的后续验收)

Rust 账号清单有 23 类。16 类原生 OAuth 加上 DeepSeek 导入账号共 17 类，由 Account 持有推理凭据。Cursor SDK Key、Ollama Cloud、Bedrock、NVIDIA、DeepSeek API 的推理凭据由 Provider 持有。另有退役 Gemini CLI 的历史记录。再核对官方 API Key、Custom、OpenCode Zen、隐藏 Web 和静态 Coding Plan，产品要求覆盖 29 个 ProviderType、49 个 ProviderType/App 组合，Registry 有 40 个 family、93 个 Profile。49 个组合中有 3 个 Gemini 入口，分别为 Antigravity IDE、Agy CLI 和 Google Gemini API Key。显式 Custom 通过 Registry 的 Profile 提供第 4 个 Gemini 入口，其可用操作由绑定驱动决定。[账号清单](src/domain/accounts/managers.rs#L1037) · [产品覆盖](docs/provider/coverage.md) · [Registry](assets/contract/provider-registry.json) · [Gemini 入口](src/domain/providers/gemini_ingress.rs)

### 合入顺序

| 优先级 | 工作与范围 | 完成条件 |
| --- | --- | --- |
| P0 · 恢复构建 | 修复 DeepSeek 非流式响应的编译错误，在同一构建上验证普通流、带工具的流和非流式请求的结算。 | 原工作树通过编译。对截断、非法尾帧、正常收尾和取消，每次生成只留下一个符合实际结果的请求记录，Share 用量与记录一致。 |
| P1 · 验收已有 Claude / Copilot 改动 | 复测 Claude 主动与被动额度、模型周窗和旧快照，复测 Copilot 的 premium 余量、未知额度和组织池。 | 账号卡、Share 周期及导出使用对应身份和窗口。Claude 模型子额度单独展示。Copilot 只采纳当前凭据代次对应的月度重置时间。 |
| P1 · Kimi Code 与 Kimi Coding Plan | 先核准两种凭据下的窗口字段与单位，再统一筛选可供 Share 使用的账号级周窗。 | 两条凭据路径对同一份受支持回执显示相同窗口。只同步唯一有效的周界。重复刷新保留 Share 已用量，冲突时沿用上次可信周期及其到期时间。 |
| P1 · OpenAI / Codex OAuth | 核对主动查询的五小时已用百分比，消除单靠剩余时间翻转数值的歧义。 | 同一窗口的主动回执与被动事件可对账。限流、已确认兑换和重放兑换回执各有独立断言。 |
| P1 · Antigravity IDE | 缺失、越界、显式为零的模型桶分别处理，贯穿账号汇总、能力观测和 Web 展示。 | 缺少有效分数的桶显示未知，明确耗尽的桶显示已用 100%。IDE、Agy 和模型目录三种响应各有自己的夹具。 |
| P2 · Kiro 与共用解码器的 Amazon Q | 收到纯用量元数据时保留先前已收到的停止序列。 | 交换终止元数据与用量元数据的顺序，Messages 整包与 SSE 末帧均保留实际匹配串和用量。 |
| P2 · 需要账号回执的能力 | Cursor OAuth 的账号目录、Grok 429 的作用域先取证，再决定是否调整发现或准入。Trae SOLO 图片、Kimi 国际站、Ollama Cloud Responses 和 Gemini 自动续段按独立通道排在其后。 | 每项均能指出绑定账号、实际入口和模型，并有一次成功及相应的撤权、截断或取消对照。[各通道验收](#各账号类型的后续验收) |

### DeepSeek、Claude 和 Copilot 的工作树状态

- **DeepSeek Web。** 当前 `forward_claude_deepseek_metered` 已在发送生成请求时建立 `DeepSeekGenerationLog`，聚合失败调用 `fail`，下游取消由守卫结算。工具流和整包共用聚合，普通流与聚合共用解码器，在 FINISHED 或 DONE 后启动固定 750 毫秒的尾读。OmniRoute 的实现为搜索引用保留同样的等待窗口。原工作树运行库测试时，在整包分支 `axum::Json(message).into_response()` 因缺少作用域内的 `IntoResponse` 报 E0599，测试尚未执行。恢复编译后应核对生成计数、最终日志、已观察 token 的估算标志、取消后的 Share 计量，以及引用落在期限内外的结果。[上游发送与结算](src/proxy/forwarder.rs#L26336) · [整包返回](src/proxy/forwarder.rs#L26498) · [统一解码与尾读](src/proxy/deepseek.rs#L611) · [参考计时器](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/executors/deepseek-web-done-terminator.ts)
- **Claude OAuth。** 主动查询已按百分数除以 100，模型范围的周窗按 `limits[].scope` 提取，持久化兼容逻辑可用旧回执重算，生成响应头另走比例解析器。下一步验同账号主动 1% 与被动 0.01、模型专属周窗与账号级周窗的不同结束时间、旧快照重载，以及 Share 本周期累计值。请求/实际推理等级已在 `7149228` 单独实现。[主动窗口与旧数据](src/domain/accounts/claude_quota.rs#L80) · 桌面参考 `55f5db084:src-tauri/src/services/subscription.rs:551` [来源](SOURCE_PROVENANCE.json) · [生成响应头](src/proxy/claude_quota_headers.rs) · [Web 的 1% 回归](src/api/subscription_quota.rs#L596) · [推理等级及 Share 导出](src/proxy/forwarder/claude_effort_tests.rs)
- **GitHub Copilot。** 模型权益和额度标签已共用 `usage_tier`。premium 解析优先精确余量，按回执区分有限、缺消费数据、无配额、无限及组织池可用／耗尽。Share 月界另核对当前身份、短票代次、官方原始回执与有限窗口。用 magpie 的 Pro、Max 和企业样本回归。重点复测组织池未知数值的 Web 文案、付费超额许可与套餐内已用量的区别，以及旧月份或上一代短票的回执晚到。缺消费数字的窗口应投影为带来源的提示。[套餐判定](src/domain/accounts/copilot.rs#L104) · [premium 解析](src/clients/oauth/quota.rs#L5825) · [Share 条件](src/domain/sharing/quota_cycle_source.rs#L337) · [Web 展示](web-src/src/components/CopilotQuotaFooter.tsx#L182) · [参考席位回执](https://github.com/yetone/magpie/blob/caae3c14a286d6f325cfe424eabd6c85125d375b/internal/provider/copilot_usage_test.go#L48)

### Kimi 的同一份回执在三条路径上得到不同结果

OAuth 走带设备身份的 Bearer 请求，静态套餐走 Provider 的 `x-api-key`。二者都读取 `/coding/v1/usages`，返回值分别进入 `AccountQuota` 和 `CodingPlanQuotaView`。当前只有静态解析器读取 `usages.limit_*`。两条路径又共用只检查顶层 `usage` 和 `seven_day` 的 Share 周界提取器。cli2api 的账号执行器和 magpie 的套餐适配器都读取嵌套的比例窗口。magpie 的实际回执样本还同时含有按次数和按比例报告的五小时窗。[OAuth 入口](src/clients/oauth/quota.rs#L1884) · [静态凭据请求](src/clients/coding_plan_quota.rs#L668) · [静态解析器](src/domain/providers/coding_plan.rs#L691) · [Share 周界](src/domain/sharing/quota_cycle_source.rs#L451) · [cli2api 账号实现](https://github.com/caigee-cmd/cli2api/blob/b45063780d05e4bb9864f5005fe183385919f421/internal/providers/kimi/quota.go#L32) · [magpie 回执](https://github.com/yetone/magpie/blob/caae3c14a286d6f325cfe424eabd6c85125d375b/internal/provider/planquota_test.go#L462)

| 输入与作用域 | OAuth 账号 | 静态套餐 | 对 Share 的影响 |
| --- | --- | --- | --- |
| 只有 `usages`。5h、7d、月总、月代码的 `used_ratio` 依次为 0.125、0.75、0.90、0.10，7d 有合法的未来 `reset_time` | 解析出 0 个窗口。刷新记录未知观测，已有读数保留原时间 | 显示 12.5%、75%、90%、10%，保留两个不同的月范围 | 首次绑定无法从这份回执建立周界，已有周期仍取决于此前取得的证据 |
| 旧 `usage` 只有 `limit="100", used="12", resetTime` | 已用 12% | 缺 `remaining`，整份解析失败 | 独立的周界函数能识别该时间，但静态刷新先失败，无法发布这份新快照 |
| `limits[]` 声明 300 分钟已用 40%、1 天已用 99% | 两个按位置命名的桶，缺名称时显示 Rate limit 1 / 2 | 两项都当作 FiveHour 候选，显示最大值 99% 的“五小时” | 两个短窗都不构成账号周界 |
| 顶层次数周窗和 `usages.limit_7d` 给出不同结束时间 | 只取顶层 | 有顶层周窗即跳过嵌套周窗 | 当前只采纳顶层时间，漏掉来源冲突 |

**实施与验收。** 将字段单位、窗口时长、月总／月代码范围及样本时间解析为同一套领域数据，分别投影到账号卡、静态套餐和 Share。两种凭据各自鉴权和写入。合法次数能从 `used` 或 `remaining` 推导，已知比例保留精度。按窗口声明区分五小时与一天，无法表达的新时长先保留原始范围。对同一窗口补全相容的次数、比例和重置时刻，有歧义的字段保留来源。Share 只取唯一、未过期的账号级七天边界。增加旧格式、显式零、只有月窗、混合时长和相互矛盾的回执，以及正常刷新、重启和重复回执后 Share 的已用量对照。[现有静态单位回归](src/domain/providers/coding_plan.rs#L1626) · [缺窗口的账号回归](src/proxy/forwarder/kimi_r7_tests.rs#L328) · [参考窗口时长](https://github.com/yetone/magpie/blob/caae3c14a286d6f325cfe424eabd6c85125d375b/internal/provider/planquota.go#L617)

### Codex 的短窗已用百分比会随倒计时翻转

主动 `/wham/usage` 把 `allowed`、`limit_reached` 单独保存。计算五小时窗口时，只要剩余时间比例超过 85%、报告的已用比例超过 50%，且两者相差不足 25 个百分点，就把 `used_percent` 改为 `100 - used_percent`。被动 `rate_limits.updated` 按原百分比读取。以 18,000 秒的窗口为例，已用 90%，剩余 15,300 秒时主动读到 90%，多一秒则读到 10%。已用 100%、剩余 17,940 秒时主动读到 0%，被动仍是 100%。原单测特意覆盖了最后这种“刚重置”的解释。codex2api 将 `UsedPercent` 原值和重置时刻分别保存，magpie 也独立处理消费比例与准入标志。[本仓主动取值](src/clients/oauth/quota.rs#L5257) · [原有断言](src/clients/oauth/quota.rs#L9498) · [被动窗口](src/domain/accounts/codex_quota.rs#L281) · [codex2api 主动取值](https://github.com/james-6-23/codex2api/blob/1ba6a9ed2bd8f3fd7f39459ec2ef30eddd42013c/proxy/usage_wham.go#L703) · [magpie 窗口](https://github.com/yetone/magpie/blob/caae3c14a286d6f325cfe424eabd6c85125d375b/internal/provider/subscription_usage.go#L1554)

**实施与验收。** 保存上游已用值、窗口长度、重置时刻和取数时间。需要兼容旧上游报告剩余额度的情况，须能由独立字段或已确认回执识别该格式。两种状态可以有相同的倒计时。重放 0%、1%、90%、100%，覆盖 85% 阈值两侧、耗尽标志和主动/被动乱序。上述模拟输入均未兑换重置券。Share 周期沿用独立的七天窗口和已确认的兑换回执，验同一兑换只归零一次，并核对兑换后的第一笔请求。[Share 周窗提取](src/domain/sharing/quota_cycle_source.rs#L612) · [重置券对账](src/state/account_reset/reconciliation.rs#L364)

### Antigravity IDE 的未知模型桶会显示为零使用

IDE 的 `retrieveUserQuota` 返回一个具名模型桶、只给 `resetTime` 时，额度展示将缺失的 `remainingFraction` 填为 1，汇总得到已用 0%，同一响应生成的 `model_capacity` 为 `Unknown`。显式剩余 0 对应已用 100% 和 `Unsupported`。越界的 -0.25 也被判为已用 100% 和 `Unsupported`，而 1.25 被判为已用 0% 和 `Supported`。Agy 的 `retrieveUserQuotaSummary` 已要求比例在 0 到 1 之间。Antigravity-Manager 在 `fetchAvailableModels.quotaInfo` 目录接口上有 proto3 省略零值的样本，用非空重置时刻识别耗尽。该约定的证据限于这个目录接口。CLIProxyAPI 的 Summary 测试则能区分缺字段和显式 0。[IDE 与 Agy 分派](src/clients/oauth/quota.rs#L2755) · [IDE 展示](src/clients/oauth/quota.rs#L5584) · [能力判定](src/clients/oauth/quota.rs#L2855) · [Agy 的范围校验](src/clients/oauth/quota/agy.rs#L125) · [目录协议样本](https://github.com/lbjlaq/Antigravity-Manager/blob/148838519e12b2f27aec227a4e789e9bacde2f49/src-tauri/src/modules/quota.rs#L1730) · [Summary 对照](https://github.com/router-for-me/CLIProxyAPI/blob/1c0d1cd5fea1cb2aeda5a06358bf74ae9277a3cd/internal/api/handlers/management/plugin_quota_test.go#L1126)

**实施与验收。** IDE 的账号窗口和能力观测使用同一组有效分数。单桶缺失或越界时投影为未知，多桶保留各自的已知值与不完整状态。所有桶的耗尽均有证据时才报告全部耗尽。Web 数值层目前会把 `None` 也投影为零，要验实际订阅卡、Router 导出和能力详情。以缺字段、仅有 reset、显式 0、0.25、1、两侧越界为输入，再混入另一个已知桶。目录字段省略代表耗尽的规则，待该端点的账号回执确认后单独处理。[Web 数值投影](src/api/subscription_quota.rs#L508) · [目录描述符](src/clients/oauth/antigravity_models.rs#L614)

### Kiro 的用量尾帧会清空停止序列

`metadataEvent` 给出 `stopReason=STOP_SEQUENCE, stopSequence="END"`，随后一帧仅含 `tokenUsage.outputTokens=9`。本仓保留了原因 `stop_sequence`，却把匹配串覆盖成空。两帧换序则得到 `"END"`。整包和流式末帧都从同一个状态对象读出匹配串。kiro.rs 将元数据中的用量、截断原因和拒答分开处理，只在收到相关原因时更新状态。参考夹具验证了截断原因，匹配串的对照来自本仓。Amazon Q 共用解码器，真实 AWS 返回的具体顺序仍需按其账号验证。[本仓停止序列状态](src/proxy/kiro/response.rs#L10) · [SSE 末帧](src/proxy/kiro.rs#L2699) · [整包输出](src/proxy/kiro.rs#L3830) · [两产品分派](src/proxy/forwarder.rs#L2895) · [kiro.rs 元数据处理](https://github.com/ZyphrZero/kiro.rs/blob/9b56eba494ea6f082e5dcc20f24e4459a54c3289/src/anthropic/stream.rs#L2025)

**实施与验收。** 按事件实际携带的终止字段更新状态，沿用已有的拒答优先级。回归从 AWS EventStream 进入实际 Messages 转发，分别在停止帧前后追加纯用量、空元数据、相同的重复停止帧，另验与拒答冲突的输入。直接断言 JSON 的 `stop_sequence` 和 SSE 的 `message_delta.delta.stop_sequence`、输出 token 数及最终日志。[现有流式与整包回归](src/proxy/kiro/enhancement_tests.rs#L62)

### 实施前的验证范围

| 检查对象 | 结果 |
| --- | --- |
| 原工作树 `7149228` 加现有本地改动 | 产品覆盖和 Web 矩阵两项审计通过。离线库测试编译在 DeepSeek 整包出口报 E0599，退出码 101。可用 `cargo test --locked --offline --lib --no-run` 单独复验编译。下文较早的全量通过数对应当时的源码。 |
| 同一工作树的独立副本 | 只在副本给 `axum::response::IntoResponse` 增加导入，另加测试观察点及模拟上游。共运行 45 项定向 Rust 测试，其中 41 项为已有回归、4 项为临时诊断，全部通过。覆盖 Claude 的老快照与 Share 推理等级、Copilot 有限 premium 周期、Buddy 失败流、Codex、Gemini、Cursor SDK、Grok、Kiro、Amazon Q、Qoder、Trae、Ollama、Kimi、DeepSeek，以及 Bedrock、Zen 和 MiniMax 的代表路径。 |
| 额度对照 | 将相同 JSON 分别送入正式解析函数。Codex 6 组、Antigravity IDE 5 组、Kimi 5 组。Kimi 的旧格式对照包含 100 次限额、剩余 70 次及有效周界，两种凭据的解析均得 30%，周界一致。表中的冲突例只将第二个周界向后移 100 秒。 |
| DeepSeek 本机 HTTP 回环 | 从固定账号的 Messages 转发入口执行 3 种尾部 × 流/整包 × 有/无工具，共 12 组。截断或 FINISHED 后追加正文的 8 组都生成一次，最终各有一条 `502/upstream_error`。其中两组无工具普通流先返回 HTTP 200，再在读流时失败。FINISHED 后保持连接 4 秒的 4 组均在 3 秒观察上限内结束，各有一条 `200/completed`。12 条记录均标记为本地估算。这组验证读了请求日志，Share 账单、水位、取消及重启对账仍列在合入条件。 |
| Kiro 停止序列 | 单独编译工作树原有的 `StopReason` 实现。单帧停止、停止后跟用量、用量后跟停止三组匹配串依次为 `"END"`、空、`"END"`。追加拒答的第四组以 `refusal` 结束。流与整包消费该状态的位置已核对。 |

复核依据为本地源码、固定提交的参考实现、合成回执和本机转发。操作证据索引的 242 条均标为 `live_pending`，其中 233 条是夹具、9 条是历史证据。正式合入应在原工作树完成编译与全量回归，再按对应账号和操作补真实回执。[操作证据](assets/contract/provider-conformance-evidence.json) · [仓库验收约定](AGENTS.md)

## 上轮故障样本与原验收方案

以下两批记录的是 Claude、Copilot 和 DeepSeek 后续源码改动前的观察，供重放原样本。对应修复列于既有改动记录。[实施结果](#分析开始时已有的后端与-web-改动2026-12-02)

### 第一批 · 账号额度和失败请求记录

**P1 · Claude OAuth 主动查到的 1% 用量会显示为 100%。** `/api/oauth/usage` 的 `five_hour.utilization` 是百分数，生成响应上 `anthropic-ratelimit-unified-5h-utilization` 是比例。sub2api 将主动窗口写入比例缓存时除以 100，首选仓 CLIProxyAPI 对生成响应头直接判读 0.50 与 1.0。本仓的响应头走专用解析器，主动查询按数值是否大于 1 推测单位。用正式解析器设单个五小时窗口，输入 0、0.5、1、1.01、25、100，账号汇总依次得到 0%、50%、100%、1.01%、25%、100%。刚开始使用的窗口跨过 1 时，显示值会骤降。现有测试还把主动 JSON 的 0.5 固定为比例 0.5。[本仓主动查询](src/clients/oauth/quota.rs#L2374) · [窗口解析](src/clients/oauth/quota.rs#L5615) · [现有断言](src/clients/oauth/quota.rs#L10442) · [响应头解析](src/proxy/claude_quota_headers.rs#L118) · [sub2api 主动与被动窗口](https://github.com/Wei-Shaw/sub2api/blob/ab99d56e9626e6cd731592dae8553c9758a0efa2/backend/internal/service/account_usage_service.go#L674) · [CLIProxyAPI 头部边界](https://github.com/router-for-me/CLIProxyAPI/blob/1c0d1cd5fea1cb2aeda5a06358bf74ae9277a3cd/internal/runtime/executor/helps/claude_ratelimit_test.go#L343)

按字段来源转换一次。主动窗口检查百分数后除以 100，响应头继续使用比例，持久化的 `AccountQuotaTier.utilization` 继续按比例读取。旧快照可用带来源的原始用量重算，缺原值时等下一次刷新。验收对照上面六个边界、同一时刻主动 1% 与被动 0.01、账户汇总、Web 投影及重启后的旧记录。同一周窗内刷新不得改动 Share 周期或归零已用额。Claude 已在 `7149228` 记录请求和实际推理等级，该字段有独立 Share 导出回归。[账号汇总](src/clients/oauth/quota.rs#L5081) · [主动与被动投影](src/domain/accounts/claude_quota.rs) · [Share 周窗](src/domain/sharing/quota_cycle_source.rs#L246) · [推理等级回归](src/proxy/forwarder/claude_effort_tests.rs#L105)

**P1 · GitHub Copilot 的有限额度、套餐标签和重置时刻可能互相矛盾。** magpie 在同一官方用量接口上分别读取席位 SKU、有限额度、组织共享池和重置时刻。它接受数字或数字字符串，优先用精确的 `quota_remaining`，另有 Business、Enterprise 及 Max 的样本。本仓已按账号、GitHub 域和凭据代次核对模型权益。额度使用独立的数据结构和标签解析，错误时会保留原始用量作为部分更新。相同账号可以得到正确的模型筛选和错误的额度显示。[参考解析](https://github.com/yetone/magpie/blob/caae3c14a286d6f325cfe424eabd6c85125d375b/internal/provider/subscription_usage.go#L1603) · [参考席位样本](https://github.com/yetone/magpie/blob/caae3c14a286d6f325cfe424eabd6c85125d375b/internal/provider/copilot_usage_test.go#L48) · [本仓额度 DTO](src/clients/oauth/quota.rs#L7496) · [模型权益](src/domain/accounts/copilot.rs#L99)

| 单个 premium 窗口的输入 | 当前解析结果 | 修复后的验收值 |
| --- | --- | --- |
| `entitlement=100, remaining=99, percent_remaining=99` | 已用 1 次，汇总显示 100% | 已用 1 次，1% |
| Business 的 `entitlement="1000", percent_remaining=5.5, has_quota=false` | 整个 premium 对象反序列化失败，报告缺额度 | 容量 1000，已用 94.5%。取不到精确次数时可单列百分比 |
| Max 的 `entitlement=20000, remaining=19999, quota_remaining=19999.9, percent_remaining=99.9`，SKU 为 `free_github_star_quota` | 已用 1 次，汇总约 10%，标签为 Free | 已用约 0.1 次，汇总约 0.0005%，按已知 plan/SKU 显示 Max |
| 有限窗口使用 `quota_reset_date_utc`，其中一个样本还给出桶内 `quota_reset_at` | 窗口没有重置时间，不能从这份快照提取 Share 月周期 | 识别桶内合法时间和顶层 UTC 回退。单独验证过期、冲突与旧格式日期 |
| 只有有限总额，或组织 premium 同时报 `unlimited=true, has_quota=false` | 前者汇总为 0%。后者在数字形状下显示 Unlimited、已用 0% | 缺少消费证据时显示未知。组织池单独表达耗尽情况，有限余额与共享池各自验收 |

先修 Copilot 字段解析及来源优先级，再复用同一个套餐判定生成账号标签。显式零、未知、无限和组织池耗尽分别保留。旧 `remaining`、免费席位的 `monthly_quotas` 继续按原格式读取。免费席位仅有月总额、缺少剩余额时，单验当前 `unwrap_or(0)` 导致的满额推断。以数字与字符串、额度不足与允许超额、套餐升降级、短票轮换和短票过期后的官方刷新作为对照。只有可信的有限 premium 窗口和有效重置时间才能进入 Share 周期。同一回执重放后用量一致。[取数及部分更新](src/clients/oauth/quota.rs#L5814) · [百分比与标签](src/clients/oauth/quota.rs#L5984) · [Share 条件](src/domain/sharing/quota_cycle_source.rs#L337)

**P1 · DeepSeek Web 的工具流在交付前失败，原请求记录仍为 `200/pending`。** 在固定绑定的 Claude Messages 转发入口，模拟上游先返回正文。第一组随后关闭连接，缺少业务终态。第二组在 `FINISHED` 后又追加正文。两组带工具的流都生成一次、返回 502、未给客户端发送正文。读取请求日志时，两组各只有一条 `200/pending`。同样的截断发给无工具流，客户端先收到 200 和正文，再收到读取错误，日志更新为 `502/upstream_error`。无工具整包在这条转发路径返回 502，未写入请求记录。原因在于流式分支先登记 pending，再通过可提前返回的调用聚合工具输出，负责结算的守卫在聚合之后才建立。重启恢复对残留 pending 的归类是 interrupted，无法还原当时已知的 502。[共用驱动分派](src/proxy/forwarder.rs#L2917) · [登记、聚合与守卫的顺序](src/proxy/forwarder.rs#L26445) · [非流式聚合](src/proxy/forwarder.rs#L26604) · [重启恢复](src/domain/usage/store.rs#L818)

在上游开始生成后为这次尝试确定唯一请求记录，覆盖积攒工具片段、解析工具参数、写出响应以及取消各个出口。已知截断、非法尾帧、客户端取消分别结算，保留已观察用量及本地估算标志。使用流式和整包、带与不带工具、错误和取消作对照，每次均检查生成数、同一请求 ID 的终态、Share 记录和导出。正常工具调用应能继续第二轮。沿用原有记录更新与计量接口。[本仓使用记录](src/proxy/usage.rs) · [工具解析](src/proxy/deepseek.rs#L637) · [正常工具及会话夹具](src/proxy/forwarder.rs#L49567)

### 第二批 · 流收尾、模型窗口与发现

**P2 · DeepSeek Web 已给出 FINISHED，连接保持打开时仍等待 EOF。** 两个本仓读取循环都在上游流关闭后才结算。回环覆盖普通流、整包和带工具的流。上游给出正文、FINISHED，30 毫秒后给出搜索引用，随即关闭时三组全部返回了正文与引用。将关闭改成保持打开，三组均超过诊断设定的 1.5 秒。普通流交付过正文，但还没有发 `message_stop`。其余两组尚未返回响应。1.5 秒是本地观察上限，试验在该时刻取消请求。OmniRoute 在 FINISHED 后给引用留 750 毫秒，并有只执行一次的结束回调。[流式读取](src/proxy/deepseek.rs#L745) · [整包与工具聚合](src/proxy/deepseek.rs#L590) · [参考等待窗口](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/executors/deepseek-web-done-terminator.ts#L9) · [参考事件处理](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/executors/deepseek-web.ts#L338)

先统一 DeepSeek 的日志结算，再为两条读路径增加从业务终态起算的尾部等待上限。有效引用在窗口内并入回答，窗口中的重复终态或迟到正文继续报错。普通心跳不得无限延长等待。用可控制的时钟检验窗口内外引用、正常 EOF、持续心跳、用户取消、没有 FINISHED 或 DONE 的断流。三条路径都应只生成一次，并及时释放固定账号的请求名额。实际等待值用带搜索的账号样本决定。

**P2 · Claude OAuth 会漏掉按模型返回的周额度。** 桌面参考仓在 `55f5db084` 的 `src-tauri/src/services/subscription.rs` 第 551 行读取 `limits[]`，以 `kind=weekly_scoped`、`group=weekly`、空 surface 和模型显示名识别 Fable、Opus、Sonnet。本仓遍历顶层窗口，对数组取不到 `utilization`。在已识别的 Max 20x 样本中，五小时额度旁另附一个 Fable 37.5% 周窗，输出只有 `five_hour`。按模型展示时可能缺窗，账号周周期仍来自账号级 `seven_day`。[参考仓来源](SOURCE_PROVENANCE.json) · [本仓主动窗口](src/clients/oauth/quota.rs#L5528) · [Fable 权益](src/domain/accounts/claude_subscription.rs#L36) · [额度投影](src/domain/accounts/claude_quota.rs)

沿用第一批确定的单位处理，为范围明确的模型周窗补充解析。有效 scoped 行与同名旧窗口合并为一项。重复行相互冲突时记录歧义并保留可核对的旧值。逐项验证过期、明确 0%、空重置时刻、未知模型及不同 surface。已知 Max 与不具备 Fable 权益的账号分别验收。模型专属结束时间只更新对应模型窗口。

**P2 调研 · Cursor OAuth 的模型发现仍返回静态别名。** OmniRoute 的 Cursor 分支可用已登录账号调用 `AiService/AvailableModels`，会过滤禁用行。它还会自行追加 `auto` 等选择器。本仓在 SDK Key 下已有按凭据作用域缓存的 `/v1/models`、空目录撤权和精确模型 ID 校验，OAuth 的静态别名只能说明客户端可填写哪些名称。先在现有绑定账号上核对原始目录、可见模型及一次实际生成。确认接口后，在 OAuth 发现响应中区分上游返回的 ID 和本地别名，保留带 effort 后缀的精确名称，处理空目录、短票轮换、旧快照和仅返回 protobuf 的情况。验收要求两个账号的目录互相隔离、撤权模型不再由旧目录授权、SDK Key 仍走自己的查询入口。[OmniRoute 目录读取](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/src/lib/providerModels/cursorAvailableModels.ts#L144) · [参考目录补项测试](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/tests/unit/cursor-available-models.test.ts) · [本仓发现合同](docs/provider/cursor.md#evidence-and-public-discovery) · [SDK Key](https://github.com/Xiechengqi/tokenswitch-client/blob/da751ef7033235ffe4e46277f0a5309f6ff685a0/src/clients/oauth/cursor.rs#L335)

### 当时的实施依赖与上线验收

第一批的 Claude、Copilot 和 DeepSeek 各可单独合入。Claude 与 Copilot 在同一额度模块分别按自己的接口确定单位，Kimi 的字段按其来源另验。DeepSeek 的三条生成路径先统一失败记录，再合入尾部等待上限。每项以表中可重建的输入作改前、改后对照，同时核对客户端、账号视图、Share 请求 ID 和已知用量。涉及状态持久化时复用既有域方法和重启回归。[开发约定](AGENTS.md) · [协议证据](PROTOCOL_EVIDENCE.md)

实号取证优先安排会改变现有准入或额度决策的操作。先验 Claude 主动/被动窗口、Copilot 企业席位和 Cursor OAuth 目录，再验 Kiro ToolSearch 的第二轮实际选用、Grok 同窗口的限流范围。Kimi 国际区、Trae SOLO 图片、Ollama Cloud 原生 Responses 和 Gemini 自动续段按各自通道排期。每份回执注明账号类型、站点、模型、入口、操作、终态及用量来源，并覆盖一次拒绝、取消或恢复。当前操作证据索引的 242 条均为 `live_pending`，其中 233 条为夹具、9 条为历史证据。升级某个 Profile 的实验标签应使用该 Profile 对应操作的实号回执。[操作证据索引](assets/contract/provider-conformance-evidence.json)

### 工作树已有的修复

| 供应商 | 已落地的行为与本地验收 |
| --- | --- |
| CodeBuddy / WorkBuddy（1） | 两产品、两站点、Chat / Responses / Messages 各测流式与整包。24 组字符串错误码均按上游错误结束，另 24 组数值码 11102 均保留 403。每组只生成一次，失败日志保留 8 个非缓存输入、3 个缓存读、7 个输出 token。包含这些组合和目录撤权、刷新及用量夹具的 Buddy 后端测试 267 项通过。[解码器](src/proxy/codebuddy.rs) · [Share 矩阵](src/proxy/forwarder/codebuddy_http_tests.rs) |
| Ollama Cloud、Kimi Code（2） | Ollama 的 Chat、Responses、Messages 和 Kimi 的 Chat、Responses 均已走回环。客户端先读到正文，再放行迟到文本、工具参数、冲突 finish、缺 finish、缺 DONE 或独立 usage。每组只有一次生成，合法尾部用量为 7 / 3。Kimi 原生 Messages 仍以自身协议验收。[Chat 终态](src/proxy/openai_chat_compat.rs) · [Ollama](src/proxy/forwarder/ollama_r5_tests.rs) · [Kimi](src/proxy/forwarder/kimi_r7_tests.rs) |
| Antigravity IDE、Agy CLI（3、模型目录） | 两通道的工具续轮识别两个顶层及两个嵌套签名别名。冲突的候选不能提供签名，各轮仍按账号与凭据代次隔离。发现 API 同时给出规范等级、上游字段和冲突标记，保留未知标量；例如目录枚举 100 对应 xhigh。该值只用于发现。[续轮发包](src/proxy/forwarder/antigravity_r5_tests.rs) · [目录解析](src/clients/oauth/antigravity_models.rs) |
| Google Gemini API Key、Custom Gemini Native（4） | 同一候选以 CONTINUATION 交棒时，有可用检查点则传给客户端、日志记 incomplete。缺少本候选的有效检查点按协议错误结束。整包和逐帧路径均已覆盖，只有调用方明确续段才产生第二次生成。[候选状态](src/proxy/gemini_semantics.rs) · [两种绑定的续段回环](src/proxy/forwarder/r5_timing_tests.rs#L1511) |
| OpenAI / Codex WebSocket（5） | 原生 WS 和同账号 HTTP SSE 回退在缺少业务终态时，都用本次实际交付的响应 ID 构造失败帧。发送成功后才登记身份，同一 socket 开始新一轮即清除上一轮身份。33 项 WS 专项回归通过。[成功发送后记录 ID](src/proxy/forwarder.rs#L20240) · [同连接下一轮](src/proxy/forwarder/codex62_tests.rs#L255) |
| Kiro（6）、MiniMax 国内与国际静态套餐（7） | Kiro 在压缩、构造历史前对不兼容的调用 ID 和结果 ID 作成对映射，检测碰撞或无唯一配对的映射结果，Amazon Q 独立。MiniMax 在倒计时为零时接受合法的未来绝对结束时间，正倒计时优先，过期、负数、超界值仍按错误处理。两项均已进入全量回归。Kiro 上游对原始 ID 的实际接受范围仍需账号样本。[Kiro 适用产品](src/proxy/kiro.rs#L791) · [配对、压缩及碰撞](src/proxy/kiro/enhancement_tests.rs#L425) · [MiniMax 双窗口及缓存](src/domain/providers/coding_plan.rs#L1814) |
| Grok OAuth direct 的读取超时 | 回环设空闲上限 200 毫秒，下游收到正文后停读 400 毫秒，恢复读取能得到正常终态和 200 日志。只有心跳的首段前超时，以及首段后仅有心跳的 504，仍可识别。持续正文正常完成，每组只生成一次。范围是 direct 文本流。[读取计时](src/proxy/forwarder.rs#L6109) · [四种时序](src/proxy/forwarder/grok_timing_tests.rs#L1239) |

在 DeepSeek 整包出口等后续改动之前，这一版工作树的全量 Rust 结果为 5,031 项通过、8 项按仓库设置跳过。其中库测试 4,886 项，二进制和集成测试合计 145 项。完整 Node 审计 2,093 项通过。产品覆盖和 Web 矩阵检查通过。探针另取同一工作树的临时副本，执行 6 组 Claude 输入、7 组 Copilot 输入和 10 组 DeepSeek 回环。只使用模拟账号与本机上游。两类额度用例复用正式额度解析器及账号汇总函数，DeepSeek 通过 `forward_for_test_surface` 进入 `forward_with_attempt` 的专用驱动。从下述已有用例可重建输入和观察点。[Claude 回归入口](src/clients/oauth/quota.rs#L10504) · [Copilot 回归入口](src/clients/oauth/quota.rs#L10821) · [DeepSeek 固定账号入口](src/proxy/forwarder.rs#L1484)

## 基线 7149228 复现的七项问题与原验收方案

以下保留修复前的线格式、生成次数、参考提交及原验收设计，便于复现和查阅。本节的 3 项 P1 和 4 项 P2 均以基线提交为准，这七项当时的实现见工作树修复表，最新构建状态见文首。[基线提交](https://github.com/Xiechengqi/tokenswitch-client/commit/7149228e5efb3a4bec6441861b2b65947551c917) · [工作树已有的修复](#工作树已有的修复)

### 基线上的协议差距

#### 1 · P1 · CodeBuddy / WorkBuddy 会吞掉带非数值错误码的 SSE 错误

两个产品、国内和国际、Chat / Responses / Messages、流与整包共 24 种组合。回环上游依次发送正文、`finish_reason:"stop"`、带 `event: error` 的 `{"error":{"type":"upstream_error","code":"upstream_stream_error","message":"fixture"}}`、`[DONE]` 后正常关闭。24 次均返回 200，最终日志也都是 200，其中 12 次流式请求全部记为 `completed`。对照组在相同位置发送只有 `data:` 行的 `{"error":{"code":11102,"message":"missing model"}}`。这 24 次最终日志都是 403，整包返回 403，流式保留已交付的正文并报告错误。每组只有一次生成。Hub 向 Chat 客户端输出同名字符串错误码，随后关闭连接。此处借鉴的是错误对象形状。腾讯上游实际发送该形状的频率尚待实号验证。[本仓错误分类](https://github.com/Xiechengqi/tokenswitch-client/blob/7149228e5efb3a4bec6441861b2b65947551c917/src/proxy/codebuddy.rs#L92) · [SSE 字段解析及调用顺序](https://github.com/Xiechengqi/tokenswitch-client/blob/7149228e5efb3a4bec6441861b2b65947551c917/src/proxy/codebuddy.rs#L531) · [Hub 错误帧](https://github.com/niyouqianma/workbuddy2api-hub/blob/9990a7a98684cceb64daa40e90575a01b8317c31/wb_proxy.py#L17230)

解码器跳过 SSE 的 `event:` 字段，只从 JSON 中递归提取数值业务码。遇到仅含错误对象、且缺少可解析数值码的帧，后续清理会将其作为空 chunk 丢弃。实施时在清理空 choice 前识别明确的顶层错误信封和 SSE 错误事件。已知数字码沿用现有映射，未知错误按通用上游失败结束。用成功 choice 的业务正文含有 `error` 字样、`error:null`、中途与尾部错误、带 usage 的错误、同块和分块到达作正反对照。验收看一次生成、一次最终失败、已交付前缀、日志和已观测用量。验证两站的数值错误仍可区分鉴权、额度及模型问题。[数值码和数字字符串](https://github.com/Xiechengqi/tokenswitch-client/blob/7149228e5efb3a4bec6441861b2b65947551c917/src/proxy/codebuddy.rs#L1564) · [清理 choice](https://github.com/Xiechengqi/tokenswitch-client/blob/7149228e5efb3a4bec6441861b2b65947551c917/src/proxy/codebuddy.rs#L743) · [两产品的正式转发夹具](src/proxy/forwarder/codebuddy_http_tests.rs#L3689)

#### 2 · P1 · Kimi Code 与 Ollama Cloud 的原生 Chat 和协议桥对同一条流作出不同判定

25 次回环分别测试正常结束、缺 finish、结束后追加正文、`stop → length`、结束后只追加 usage，每次一次生成。下表列出客户端实际收到的内容和最终日志。HTTP 流头已提交的样本均为 200。CLIProxyAPI 在 Chat → Claude 的转换中等到 finish 才把 usage 当作尾部，在 Kimi 的原生 Responses 驱动也单独处理缺失业务终态。后者与本仓 Kimi 以 Chat 为上游的路径分别验证。[本仓直通检查的启用条件](https://github.com/Xiechengqi/tokenswitch-client/blob/7149228e5efb3a4bec6441861b2b65947551c917/src/proxy/stream_transforms.rs#L230) · [Ollama 终态记录](https://github.com/Xiechengqi/tokenswitch-client/blob/7149228e5efb3a4bec6441861b2b65947551c917/src/proxy/ollama.rs#L16) · [参考 Chat 转换](https://github.com/router-for-me/CLIProxyAPI/blob/1c0d1cd5fea1cb2aeda5a06358bf74ae9277a3cd/internal/translator/openai/claude/openai_claude_response.go#L402) · [参考 Kimi 断流测试](https://github.com/router-for-me/CLIProxyAPI/blob/1c0d1cd5fea1cb2aeda5a06358bf74ae9277a3cd/internal/runtime/executor/kimi_executor_stream_test.go#L757)

| 上游均为 Chat SSE | 正文后只有 DONE | stop 后又给正文 | stop 后改报 length |
| --- | --- | --- | --- |
| Kimi → Chat | DONE 交付，日志 `completed/200` | 迟到正文交付，`completed/200` | 最终按 length 记为 `incomplete/200` |
| Ollama → Chat | 报错，日志 502 | 迟到正文交付，`completed/200` | `incomplete/200` |
| Kimi → Responses、Ollama → Responses / Messages | 三个入口均报错，日志 502 | 三个入口均拦截迟到正文，日志 502 | 三个入口均报协议错误，日志 502 |

正常 stop 和仅有尾部 usage 的对照均成功，后者的日志均为输入 7、输出 3。Ollama 原生 Chat 已要求 finish 和 DONE，Kimi 原生 Chat 尚未启用这一校验。可复用现有协议桥对业务终态的检查，补入两家的原生 Chat。在允许的 choice 范围内跟踪结束原因，结束后允许独立计量，遇迟到正文、工具参数或冲突终态即结束并记错。客户端若已收到正文，后续只交付本协议的失败。验收要延迟放行尾帧，并分别覆盖合法 `length`、`tool_calls`、空 choice 的计量和缺 DONE。公共 Chat 正规化器也服务于任意 Custom 上游，扩大强校验范围前应按驱动单测其协议约定。[本仓 Chat 正规化器](https://github.com/Xiechengqi/tokenswitch-client/blob/7149228e5efb3a4bec6441861b2b65947551c917/src/proxy/openai_chat_compat.rs#L74) · [已有迟到帧校验](https://github.com/Xiechengqi/tokenswitch-client/blob/7149228e5efb3a4bec6441861b2b65947551c917/src/proxy/stream_transforms.rs#L3661) · [Responses 收尾](https://github.com/Xiechengqi/tokenswitch-client/blob/7149228e5efb3a4bec6441861b2b65947551c917/src/proxy/stream_transforms.rs#L5336) · [官方 Ollama 的结束原因投影](https://github.com/ollama/ollama/blob/b68b112bd8868d6278250d7d4bdfafa5cbf035c8/openai/openai.go#L380)

#### 3 · P1 · Antigravity IDE、Agy CLI 的工具续轮遗漏嵌套驼峰签名

两条 OAuth 通道各做三组双轮请求。第一个候选先返回 `functionCall(call-a, lookup)`，再在同候选独立 part 上携带签名及 STOP。第二轮提交对应工具结果，并检查上游实际收到的 `/request/contents/1/parts/0/thoughtSignature`。顶层 `thoughtSignature` 和嵌套 `extra_content.google.thought_signature` 均能补回。嵌套 `extra_content.google.thoughtSignature` 在两条通道都缺失。每组恰好两次生成。CLIProxyAPI 已读取四种位置。本仓读签名及计算历史指纹时都遗漏同一个别名。[本仓读取](https://github.com/Xiechengqi/tokenswitch-client/blob/7149228e5efb3a4bec6441861b2b65947551c917/src/proxy/antigravity_replay.rs#L689) · [历史归一化](https://github.com/Xiechengqi/tokenswitch-client/blob/7149228e5efb3a4bec6441861b2b65947551c917/src/proxy/antigravity_replay.rs#L644) · [参考别名读取](https://github.com/router-for-me/CLIProxyAPI/blob/1c0d1cd5fea1cb2aeda5a06358bf74ae9277a3cd/internal/translator/antigravity/interactions/interactions_antigravity_response.go#L955) · [已有两轮回归](src/proxy/forwarder/antigravity_r5_tests.rs#L383)

让签名读取、历史消息指纹和续轮请求体识别相同的四种字段写法。只有能唯一归属到候选和工具、通过既有校验的上游原值才可补回。空别名之后有有效值、两个有效值冲突、签名来自另一候选、凭据轮换、工具参数中恰有同名业务字段都应单验。验收以第二轮实际发包字段和用户原始业务参数为准。Manager 的单候选聚合可对照基本字段，跨候选归属已有本仓回归可直接复用。[原始业务字段回归](src/proxy/antigravity_replay.rs#L2505) · [Manager 聚合](https://github.com/lbjlaq/Antigravity-Manager/blob/148838519e12b2f27aec227a4e789e9bacde2f49/src-tauri/src/proxy/mappers/gemini/collector.rs#L114)

#### 4 · P2 · 公开 Google Key 与 Custom Gemini Native 把待续的一段记作整轮完成

两个绑定各测 JSON 与 SSE，每个入口各发 STOP、MAX_TOKENS、带检查点及不带检查点的 CONTINUATION，共 16 次。正文始终为同一段，输入 11、输出 3。八个 CONTINUATION 样本全部回传原始结束原因，带 token 时客户端也收到原 token，日志却一律为 `completed/200`。四个 STOP 的日志为 completed，四个 MAX_TOKENS 为 incomplete，每次上游只收到一条生成请求。上一轮修正了 v1internal 的分段判断，公开原生驱动使用默认的候选状态，在 `incomplete()` 中只将 MAX_TOKENS 算作不完整。[候选状态](https://github.com/Xiechengqi/tokenswitch-client/blob/7149228e5efb3a4bec6441861b2b65947551c917/src/proxy/gemini_semantics.rs#L235) · [JSON 判定](https://github.com/Xiechengqi/tokenswitch-client/blob/7149228e5efb3a4bec6441861b2b65947551c917/src/proxy/forwarder.rs#L7457) · [SSE 判定](https://github.com/Xiechengqi/tokenswitch-client/blob/7149228e5efb3a4bec6441861b2b65947551c917/src/proxy/terminal_detector.rs#L128)

OpenCode 的 Gemini 传输会在 CONTINUATION 携带检查点时以同一请求体续段，缺 token 报协议错误，MAX_TOKENS 即使有 token 也结束。先修正两条公开原生路径的交付和日志语义。有可用检查点时，将其交给原生客户端，日志记为 `incomplete`。缺有效检查点时，整包返回 502，已提交的流使用 Google RPC 错误收尾，最终日志记失败。检查点按候选隔离，保留已经交付的正文和可归属用量。新增夹具覆盖检查点早于终态、并行候选、取消，以及调用方自行续段。代理自动追加生成需要相应通道的实号续接及用量证据，另行排期。[OpenCode 分段与续接](https://github.com/anomalyco/opencode/blob/cd0d037d68f389230c6452f846b3a43635cf2bf9/packages/ai/src/protocols/gemini.ts#L798) · [缺检查点与长度对照](https://github.com/anomalyco/opencode/blob/cd0d037d68f389230c6452f846b3a43635cf2bf9/packages/ai/test/provider/gemini.test.ts#L2261) · [现有 IDE/Agy 回归](src/proxy/forwarder/antigravity_r5_tests.rs#L446)

#### 5 · P2 · Codex 下游 WebSocket 中，合成的失败帧缺少已交付的响应 ID

一次请求经原生上游 WS，客户端先看到 `response.created(response.id="resp-committed")` 和正文，随后上游正常关连接但没有业务终态。另一次下游仍为 WS，上游握手不可用而回到同一账号的 HTTP SSE，已交付的 ID 为 `resp-interrupted`，正文后正常 EOF。两次均收到 `response.failed`，错误码 `upstream_closed_before_terminal`，其 `response.id` 字段均缺失。前者产生 1 次 WS 生成、0 次 HTTP 生成，后者为 0 和 1。两者都正确报告了失败，受影响的是客户端将失败关联到哪一次响应。直接 HTTP 面向客户端的路径已有身份观察器及已通过的同类测试。[本仓 WS 失败帧](https://github.com/Xiechengqi/tokenswitch-client/blob/7149228e5efb3a4bec6441861b2b65947551c917/src/proxy/forwarder.rs#L20557) · [回退错误出口](https://github.com/Xiechengqi/tokenswitch-client/blob/7149228e5efb3a4bec6441861b2b65947551c917/src/proxy/forwarder.rs#L18100) · [HTTP 对照](src/proxy/forwarder.rs#L55767) · [codex2api 已交付身份](https://github.com/james-6-23/codex2api/blob/1ba6a9ed2bd8f3fd7f39459ec2ef30eddd42013c/proxy/handler.go#L3653)

在两条 WS 出口按**每轮、每次尝试**记录经最终转换并成功写给下游的生命周期 ID 和已知模型。复用 HTTP 的字段约束，合成本地失败时只填已观察值。测试续轮在同一 socket 上开始、客户端写失败、重试丢弃的前缀、已带 ID 的上游失败和 interrupt 确认，避免把工具 ID 或前一轮 ID 带入本轮。CLIProxyAPI 对已确认的过载还单测了 Retry-After 和 1013 关闭码，可作为独立的 WS 兼容测试。本轮这两例都是缺业务终态，1013 的适用范围需另外核实。源码中的 `ResponsesWebSocketPool` 复用符合会话和握手条件的上游 Responses WebSocket。此次丢失 ID 的位置是下游失败帧构造器。[已有身份约束](https://github.com/Xiechengqi/tokenswitch-client/blob/7149228e5efb3a4bec6441861b2b65947551c917/src/proxy/response_semantics.rs#L115) · [WS 写出](https://github.com/Xiechengqi/tokenswitch-client/blob/7149228e5efb3a4bec6441861b2b65947551c917/src/proxy/forwarder.rs#L19938) · [上游 WS 复用](src/proxy/forwarder.rs#L685) · [参考过载与关闭码测试](https://github.com/router-for-me/CLIProxyAPI/blob/1c0d1cd5fea1cb2aeda5a06358bf74ae9277a3cd/sdk/api/handlers/openai/openai_responses_websocket_overload_test.go#L173)

#### 6 · P2 · Kiro 历史工具调用 ID 缺少出站兼容处理

在正式请求构造器中放入一对 `tool_use` / `tool_result`，分别使用普通 ID、64 字节、65 字节和 `call:relay.1`。四组的历史 `toolUseId` 与当前回执的 `toolUseId` 均逐字保留。本仓已有工具**名称**映射和结果配对。kiro.rs 对超出 64 字节或含 `[A-Za-z0-9_-]` 以外字符的非空 ID 作确定性映射，调用与回执共用结果。codex2api 移植了这一处理，两者属于同一证据来源。本轮确认了请求构造差异。真实 Kiro 端点对这些 ID 的接受情况仍待验证。[工具调用出站](https://github.com/Xiechengqi/tokenswitch-client/blob/7149228e5efb3a4bec6441861b2b65947551c917/src/proxy/kiro.rs#L1910) · [结果 ID 出站](https://github.com/Xiechengqi/tokenswitch-client/blob/7149228e5efb3a4bec6441861b2b65947551c917/src/proxy/kiro.rs#L1849) · [kiro.rs 映射及边界](https://github.com/ZyphrZero/kiro.rs/blob/9b56eba494ea6f082e5dcc20f24e4459a54c3289/src/anthropic/converter.rs#L1908) · [codex2api 的移植来源](https://github.com/james-6-23/codex2api/blob/1ba6a9ed2bd8f3fd7f39459ec2ef30eddd42013c/docs/KIRO.md#L5)

先以同一 Kiro 端点对照原始与成对映射的 ID，验证工具结果被模型消费。确认约束后，在出站前统一映射，合法 ID 和客户端持有的 ID 均原样保留。单独处理映射后与已有合法 ID 的碰撞、空 ID 和未配对回执。覆盖两个并行工具、长 ID 的相同前缀、压缩历史、当前结果及历史结果。Amazon Q 虽共用构造器，应先用自己的端点验证 ID 约束。**ToolSearch 需要模型行为证据。** kiro.rs 保留结构化 `tool_reference`，codex2api 记录其在一次真实上游验证中被静默丢弃，改用含工具名的文本。本仓在 Kiro 出站保留结构化引用，在 Amazon Q 出站前返回 400。用同账号、区域、模型分别发两种表示，观察模型下一轮是否能调用刚发现的工具。仅看到请求体中有字段或 HTTP 200 都不足以选择表示。[kiro.rs 引用处理](https://github.com/ZyphrZero/kiro.rs/blob/9b56eba494ea6f082e5dcc20f24e4459a54c3289/src/anthropic/converter.rs#L1477) · [codex2api 记录](https://github.com/james-6-23/codex2api/blob/1ba6a9ed2bd8f3fd7f39459ec2ef30eddd42013c/docs/KIRO.md#L67) · [本仓 Kiro 与 Amazon Q 回归](src/proxy/forwarder/kiro_feature_tests.rs#L441)

#### 7 · P2 · MiniMax 静态 Coding Plan 会因零倒计时丢失一份可解析的额度快照

在 `general` 桶固定剩余 75%、合法的 `end_time = observed_at + 60_000`。省略 `remains_time` 或填 60,000 时解析出已用 25% 和同一重置时刻。填 0 或负值时整份报错。CN 与国际两个静态套餐共用解析器。OmniRoute 对正倒计时使用观测时间加时长，其余情形检查绝对结束时间。本仓控制面把解析失败归为 `invalid_response`。已有缓存是否还能展示取决于其时效。[本仓窗口解析](https://github.com/Xiechengqi/tokenswitch-client/blob/7149228e5efb3a4bec6441861b2b65947551c917/src/domain/providers/coding_plan.rs#L1198) · [控制面](https://github.com/Xiechengqi/tokenswitch-client/blob/7149228e5efb3a4bec6441861b2b65947551c917/src/clients/coding_plan_quota.rs#L164) · [参考绝对时间回退](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/services/usage/minimax.ts#L64)

先只兼容零倒计时与合法、仍有效的绝对结束时间同时出现的形状。沿用有效时间范围检查。负倒计时含义待确认，先按异常输入处理。分别覆盖超界、过期、缺绝对值、周窗口和旧缓存。金额、重置时刻以及模型级用量有不同来源。参考仓也处理具名模型桶。多模型桶合并到账户总额前要有同站点套餐的对账证据。cli2api 的 MiniMax Code 积分包及逐包到期来自另一种凭据与接口，应单列。[本仓额度回归](src/domain/providers/coding_plan.rs#L1779) · [参考具名桶](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/services/usage/minimax.ts#L80) · [MiniMax Code 积分包](https://github.com/caigee-cmd/cli2api/blob/b45063780d05e4bb9864f5005fe183385919f421/internal/providers/minimaxcode/quota.go#L111)

### 基线的实施次序与退出条件

| 顺序 | 工作范围与依赖 | 完成交付的判据 |
| --- | --- | --- |
| 第一批 · 失败误报和迟到正文 | 第 1 项修改 Buddy 共用解码器，第 2 项限定 Kimi/Ollama 的原生 Chat 驱动。两项可独立交付。 | 重放两产品两站三入口、两类 Chat 和原有协议桥。已提交的正文只交付一次，错误事件有唯一归属，日志与客户端的终态一致。正常工具、稀疏 usage 及明确零值继续通过。 |
| 第二批 · 多轮正确性 | 第 3 项统一工具签名别名，第 4 项统一 Gemini 原生分段的结果分类，第 5 项补齐 Codex WS 单轮失败身份。签名按候选归属，WS 身份按已交付尝试归属。 | 观察第二次生成的真实请求体、四类 Gemini 的分段日志，以及两条 WS 路径的失败 ID。每项包含用户取消、轮换或重连的负例，核对账号、Share 和生成次数。 |
| 第三批 · 出站兼容和额度可读性 | 第 6 项先验证 Kiro 端点的 ID 约束，再决定成对映射的适用范围。第 7 项补 MiniMax 绝对重置时间回退。二者可独立实施。 | 合法 ID 原样通过，映射后的调用与回执一一配对。两站额度沿用固定端点，零时长与有效绝对时刻并存时，重置时间和 25% 已用额都能读取，非法时刻仍显式报错。 |
| 另行取证 · 用量、权益和新端点 | 优先核实 Kiro ToolSearch 的真实工具第二轮，再核实 Kimi 国际区、Ollama Cloud 原生 Responses、Trae SOLO 图片及 Grok 的限流范围。Gemini 自动续段须按绑定通道核对每段用量。当时建议先补 Antigravity 的目录思考档位，字段限于发现用途。 | 每项注明账号来源／区域、准确模型、调用入口及操作，保留一次成功、一次拒绝或恢复及可核对的用量。操作证据索引目前 242 项均为 `live_pending`（233 项夹具、9 项历史）。评估移除实验标签时，按对应 Profile 和操作核对真实回执。[证据索引](assets/contract/provider-conformance-evidence.json) |

实施时沿用 Rust Registry 的 Profile/Driver 边界，优先扩展上表链接的转发测试。涉及持久化时通过既有状态域方法提交，追加相应协议证据并复核产品覆盖。上线后可按供应商和入口对照截断／协议错误、已交付的正文、重试次数和已知用量。[开发约定](AGENTS.md) · [协议证据](PROTOCOL_EVIDENCE.md) · [覆盖要求](docs/provider/coverage.md)

### 参考快照与基线验证

按 `/data/projects/proxy` 中各供应商目录的 `AGENTS.md` 选取首选仓。同一仓在多个目录下的符号链接只计一次。Gemini、GitHub Copilot、Kimi 和静态套餐在此工作区没有独立同名导航目录，按上游协议选取多供应商仓的对应执行器、官方实现及夹具。以下为实际读取的本地提交。相对首轮，CLIProxyAPI、codex2api、kiro.rs、workbuddy2api-hub、cli2api、magpie 和桌面参考仓的本地版本前移。OmniRoute、sub2api、9router 有未提交的跟踪文件，引用核对到所列 Git 对象。CodeBuddy 导航中提及的 workbuddy-cliproxy 在本地该目录缺席。

| 供应商目录 | 本轮参考仓与本地提交 |
| --- | --- |
| Antigravity、Claude、Codex | CLIProxyAPI `1c0d1cd5f`、Antigravity-Manager `148838519`、codex2api `1ba6a9ed2` |
| Cursor、Grok、Kiro、Qoder | OmniRoute `443d66996`、Grok/grok2api `8535932b0`、sub2api `ab99d56e9`、kiro.rs `9b56eba49`、qoder2api-hub `2b0981c99` |
| CodeBuddy（按站点与功能分工） | workbuddy2api-hub `9990a7a98`、cli2api `b45063780`、workbuddy-switch `22b318c1f`、codebuddy2openai `8804ad6a7`、WorkBuddy-Daily `71bc8fe42` |
| Trae、Ollama、OpenCode | trae2api-hub `f7b757876`、ollama `b68b112bd`、zen-gate `58fa1b7bd`、opencode `cd0d037d6` |
| Copilot、Kimi、静态套餐补充 | magpie `caae3c14a`、桌面参考仓 `55f5db084`、9router `eb712ca82`。[桌面仓来源](SOURCE_PROVENANCE.json) |

此前在基线提交 `7149228` 的独立临时副本中，仅在测试模块加入模拟上游和观察点，走现有构造器或正式转发入口。7 个诊断用例覆盖 **105 组输入**。其中 97 组使用本机 HTTP/WS 回环，8 组直接调用正式请求构造器或额度解析器。下表的生成数只计模拟推理端点。39 项已有 Rust 回归通过，两项产品／UI 覆盖审计通过。运行结果说明给定输入下的行为。线上出现频率、模型接受性和实际扣费仍需相应账号验证。

| 可按正文重建的样本 | 组数 | 实际观察点 |
| --- | ---: | --- |
| Buddy 字符串错误与数值错误对照 | 48 | 2 产品 × 2 站 × 3 入口 × 2 模式 × 2 种错误，每组生成 1 次。检查客户端及最终日志。 |
| Kimi / Ollama Chat 终态 | 25 | Kimi 两入口、Ollama 三入口，各五种尾部，每组生成 1 次。检查迟到正文、失败、usage 与日志。 |
| Antigravity IDE / Agy 工具签名 | 6 | 两通道各三种字段形状，每组 2 次生成，读取第二次真实发包的工具 part。 |
| Google Key / Custom Gemini Native 分段 | 16 | 两绑定 × JSON/SSE × 四种终态，每组生成 1 次。检查原始字段、计量和日志。 |
| Codex WS 缺终态 | 2 | 上游原生 WS、同账号 HTTP 回退，各有一次生成。读取客户端已经看到的 created、正文以及本地合成的 failed。 |
| Kiro 成对 ID、MiniMax 倒计时 | 8 | 各四种输入，检查出站 JSON 及解析后的利用率、重置时间或错误。另直接运行了所列 OmniRoute 提交的时间函数，同四种输入均取到 `1800000060000` 毫秒。 |

复核时先运行以下已提交的对照，再按每项中的输入替换本仓对应模拟上游帧。公开协议的输出、上游生成次数和最终请求日志应分别断言。上文 105 组来自基线临时诊断。其后纳入工作树的常规回归见文首修复表。

```bash
node scripts/audit/audit-provider-coverage.mjs --check
node scripts/audit/audit-ui-provider-matrix.mjs --check
RUST_MIN_STACK=67108864 cargo test --locked --offline --lib buddy_share_preserves_sparse_usage_and_rejects_unfinished_choices_on_all_surfaces
RUST_MIN_STACK=67108864 cargo test --locked --offline --lib gemini_finished_candidate_rejects_late_content_on_four_ingresses
RUST_MIN_STACK=67108864 cargo test --locked --offline --lib codex_failed_stream_keeps_only_the_delivered_attempt_response_identity
```

## 首轮分析与已交付工作

以下保留首轮的历史基线、修复前实测、实施结果及原验收记录。后续工作按绑定凭据逐项验收。[逐类验收](#各账号类型的后续验收)

2026-12-02 将 `tokenswitch-client` 与 `/data/projects/proxy` 下的 20 个本地参考仓逐项对照。分析起点为 `8335f2be4276`，当时工作区已有部分供应商修复。分析沿着固定账号的实际请求路径，核对登录与刷新、模型准入、发包、流结束、工具续轮、错误恢复及用量。11 月已经修复的 Qoder 流终态、公共 SSE 行尾、Copilot 输出上限和 Grok 429 窗口作为回归对照。[基线提交](https://github.com/Xiechengqi/tokenswitch-client/commit/8335f2be4276acfe3ca4a63ca217e14f13f49eb6) · [前轮实施记录](tokenswitch-client-enhance.md#enhance-subscriptions-20261130) · [产品覆盖](docs/provider/coverage.md)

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
| 后端静态审计 | `node --test scripts/audit/*.test.mjs` 通过 2,093 项。Provider Phase 0 的 6 项包含在此总数内，另将 `TOKENSWITCH_ROUTER_ROOT` 指向本地 `tokenswitch-router` 仓库，校验了 19 个写入点及 Router 兼容清单。 |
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
| Cursor OAuth（`cursor_oauth`）、Cursor SDK Key（`cursor_apikey`） | OmniRoute 合并同一 key 的并发换票，活跃 h2 流承接工具结果，冷启动由完整历史重建。本仓的 SDK Key 归 Provider，OAuth 属绑定账号。凭据缓存和挂起工具分别有作用域，重名或过期的工具 ID 有专门处理。[参考换票](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/services/cursorApiKeyAuth.ts#L147) · [参考 h2 续接](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/executors/cursor.ts#L1335) · [本仓凭据范围](https://github.com/Xiechengqi/tokenswitch-client/blob/da751ef7033235ffe4e46277f0a5309f6ff685a0/src/proxy/cursor/credential_cache.rs#L36) · [本仓工具会话](https://github.com/Xiechengqi/tokenswitch-client/blob/da751ef7033235ffe4e46277f0a5309f6ff685a0/src/proxy/cursor/session.rs#L1324) | 既有回归覆盖取消时关闭 h2 两端、相同会话 ID 按作用域并存、挂起工具会话自然过期。后续在 OAuth 与 SDK Key 上分别验证热续接、冷重建、并发工具和换票后的用量归属。[取消回归](https://github.com/Xiechengqi/tokenswitch-client/blob/da751ef7033235ffe4e46277f0a5309f6ff685a0/src/proxy/cursor/lifecycle_tests.rs#L162) · [挂起与过期](https://github.com/Xiechengqi/tokenswitch-client/blob/da751ef7033235ffe4e46277f0a5309f6ff685a0/src/proxy/cursor/session.rs#L1156) |
| Grok OAuth（`grok_oauth`） | sub2api 按 requests、tokens 解析 reset，grok2api 的 Build 流按真实生成进展计空闲时间，慢读期间停止该时钟。本仓 direct 的多维 429、无效提示回落、代次隔离已有回归。实测普通 502/503 会写两分钟账号冷却，下一次独立请求在发包前收到 429。[参考窗口](https://github.com/Wei-Shaw/sub2api/blob/ab99d56e9626e6cd731592dae8553c9758a0efa2/backend/internal/pkg/xai/quota.go#L165) · [Build 计时](https://github.com/chenyme/grok2api/blob/8535932b0783db2033657f36e2e1a84196c4e151/backend/internal/infra/provider/cli/semantic_streamidle.go#L39) · [本仓错误分类](src/proxy/grok.rs#L1439) · [本仓 429 验证](src/proxy/forwarder/grok_r6_tests.rs#L520) | 将基础设施短暂故障与账号额度的作用域分开验证。team/model 窗口要取得同账号 A 限流、B 成功的对照，Build 和 Web 的观察分别留存。[参考作用域](https://github.com/Wei-Shaw/sub2api/blob/ab99d56e9626e6cd731592dae8553c9758a0efa2/backend/internal/service/grok_team_rate_limit.go#L58) |
| Kiro（`kiro_oauth`） | kiro.rs 保留 ToolSearch 的结构化引用，区分当前轮和历史轮，还能成对映射非兼容工具 ID。本仓按 CLI/IDE origin 生成请求，EventStream/CRC、推理、工具、缓存用量已有处理。工具结果数组在请求构造时被压成文本。[参考引用转换](https://github.com/ZyphrZero/kiro.rs/blob/9e7718383f0c2c5c2cc4649d885f20873dcaa8a2/src/anthropic/converter.rs#L1476) · [参考 ID 映射](https://github.com/ZyphrZero/kiro.rs/blob/9e7718383f0c2c5c2cc4649d885f20873dcaa8a2/src/anthropic/converter.rs#L1922) · [本仓请求](src/proxy/kiro.rs#L1736) · [本仓响应](src/proxy/kiro/response.rs) | 优先消除静默丢失。ID 长度/字符边界另做请求与结果成对回放，确认实际端点的要求后再改 ID 映射。 |
| Amazon Q（`amazon_q_oauth`） | 与 Kiro 共用部分消息构造和事件解码。Q 有自己的 `ListAvailableModels`、usage、CLI origin 和区域清单。kiro.rs 的 tokenUsage 是一次调用的快照，可供解码对照。[参考 metadata](https://github.com/ZyphrZero/kiro.rs/blob/9e7718383f0c2c5c2cc4649d885f20873dcaa8a2/src/kiro/model/events/metadata.rs) · [Q 合同](src/domain/providers/amazon_q.rs) · [本仓发现](src/clients/oauth/amazon_q_runtime.rs#L540) | Q 另验 ToolSearch 是否接受相同结构。对缺证据的形状在发送前返回明确错误。保留区域隔离、权威空目录和分页总时限的对照。 |
| Qoder（`qoder_cosy`） | qoder2api-hub 分别把 length 和 content_filter 投影成 Responses 的不完整原因。本仓已有 Global OAuth、Global PAT、CN OAuth 三种通道，目录约束、用量逐字段合并、成功终态后发布续接及取消不发布均已有实现。[参考映射](https://github.com/shuishuipingan/qoder2api-hub/blob/2b0981c99166d681cdc8c9b38629c8c1b7306634/qoder_proxy.py#L10886) · [参考 Messages 拒答](https://github.com/shuishuipingan/qoder2api-hub/blob/2b0981c99166d681cdc8c9b38629c8c1b7306634/qoder_anthropic_web.py#L444) · [本仓 COSY 解码](src/proxy/qoder.rs#L550) · [本仓取消回归](src/proxy/forwarder/qoder_http_tests.rs#L1884) · [终态后立即续接](src/proxy/forwarder/qoder_http_tests.rs#L1960) | 保留三种凭据独立的拒答、长度截断、取消、并发领取续接与稀疏用量对照。额度控制面补上禁用组织包、附加包的可支配余额判定（10），并在 Share 准入处验证。 |
| CodeBuddy（`codebuddy_oauth`）、WorkBuddy（`workbuddy_oauth`） | Hub 分桌面、CLI 和 VSCode 出站身份。cli2api 的推理以 CLI 通道为主，目录含模型级 reasoning。codebuddy2openai 提供国内 Chat 最小对照。workbuddy-switch 的用量扫描处理截断的 total 和边界重复。本仓已区分产品和站点，按账号保存刷新状态，用量历史扫描也处理截断。[参考身份](https://github.com/niyouqianma/workbuddy2api-hub/blob/b14108926feb5bf8b00755692d59944a38faff37/wb_identity.py#L472) · [CLI 目录](https://github.com/caigee-cmd/cli2api/blob/845a4953814d497f13825255e2d8b52c4a84e98d/internal/providers/workbuddy/catalog.go#L16) · [最小 Chat](https://github.com/HanHan666666/codebuddy2openai/blob/8804ad6a774be236c32647a08980866557d9b3dd/converter.py#L357) · [官方用量扫描](https://github.com/changexbc/workbuddy-switch/blob/22b318c1f44b335c2222e444abcc2d0f74e160f7/crates/wb-switch-core/src/modules/official_usage.rs#L403) · [本仓控制面](src/clients/oauth/codebuddy.rs#L1329) | 现有工作区已通过两种产品 × 两站的终态和稀疏用量样本（2、3）。将这些发包、日志和错误投影断言固化。相同 UID、共享模型名及同一份模拟回包均不能推定两种产品权益互通。 |
| Trae 国内 SOLO（`trae_solo`）、国内 raw（`trae_raw_chat`）、国际 raw（`trae_raw_chat_intl`） | trae2api-hub 将两站 raw_chat 与国内 SOLO 的 llm_utils_chat 分开。本仓 SOLO 验证结构化工具，raw 的工具模拟须显式开启。国内动态目录、国际显式模型各有准入规则。[参考 SOLO](https://github.com/shuishuipingan/trae2api-hub/blob/f7b75787680c7aded6b277aee05ddfc7fbac4ba8/trae_proxy.py#L6325) · [参考 raw](https://github.com/shuishuipingan/trae2api-hub/blob/f7b75787680c7aded6b277aee05ddfc7fbac4ba8/trae_client.py#L669) · [本仓 raw](src/proxy/trae/raw.rs#L25) · [本仓目录](src/proxy/trae_runtime.rs#L418) | raw 图片、SOLO 拒绝图片、目录撤权与国际显式模型作为三路对照。评估 SOLO 图片要用同一 `function`、账号和模型验证图片理解。参考仓本地图片桩仅能验证编解码。[参考图片测试](https://github.com/shuishuipingan/trae2api-hub/blob/f7b75787680c7aded6b277aee05ddfc7fbac4ba8/test_issue_solo_images.py) · [本仓四桥接图片测试](src/api/providers/trae_enhancement_tests.rs#L435) |
| Ollama Cloud（`ollama_cloud`） | 官方 daemon 的 `/v1/responses` 注册在自己的中间件和 ChatHandler 上。9router 的 Ollama 转换输入是本地 NDJSON。本仓两种入口以 Provider 持有的 Cloud key 走 Chat 桥，要求 finish_reason 后才接受 DONE，另有稀疏 usage 与并行工具回归。[官方路由](https://github.com/ollama/ollama/blob/b68b112bd8868d6278250d7d4bdfafa5cbf035c8/server/routes.go#L1925) · [NDJSON 转换](https://github.com/decolua/9router/blob/eb712ca821f0ba6bc41043fbd14494c5af5daba5/open-sse/translator/response/ollama-to-openai.js#L20) · [本仓终态](src/proxy/ollama.rs#L11) · [本仓 Cloud 回归](src/proxy/forwarder/ollama_r5_tests.rs) | 如引入 Cloud 原生 Responses，固定直连 Cloud origin、key 和模型，验工具的第二轮、长度终态及实际用量。可复用现有 Ollama 终态约束完善 Buddy。 |
| GitHub Copilot（`github_copilot`） | CLIProxyAPI 以绑定账号的目录选择 Messages、Chat 或 Responses，Decisions 单独确认。magpie 用模型的 `billing.restricted_to` 和权益 SKU 解释可用性。本仓已按短期凭据、GitHub 域名、origin 和模型能力限制发包，目录描述符缺套餐限制。[参考端点](https://github.com/router-for-me/CLIProxyAPI/blob/52532d8f3d082d21360a192c6d76c8783847de97/internal/auth/copilot/catalog.go#L292) · [套餐样本](https://github.com/yetone/magpie/blob/156725f8a20d3e22ba1d36a4f2cb5e932c26d965/internal/provider/copilot_plan_models_test.go#L8) · [本仓目录](src/clients/oauth/copilot_models.rs#L314) · [发送前校验](src/state.rs#L17557) | 优先处理当前支持端点的模型准入。Decisions 另作为非流式操作研究，先确定产品是否有调用方、账号是否明确声明，以及请求/结果的独立契约。 |
| Kimi Code（`kimi_code`） | 桌面参考项目按地区配对授权域名与推理域名。本仓设备授权固定在 `auth.kimi.com`，生成、发现、用量固定在 `api.kimi.com`。Claude 用 Messages，Codex 经 Chat 投影。K3 稀疏根 usage、显式零与未知已有测试。参考位置为桌面仓 `9efcac594` 的 `src-tauri/src/services/kimi_oauth/mod.rs:31`。[桌面仓来源](SOURCE_PROVENANCE.json) · [本仓域名](src/domain/kimi_cli.rs#L11) · [本仓推理](src/proxy/kimi.rs#L234) | 国际 `.ai` 与原生 Responses 各需要同账号的授权、刷新、发现、生成资料。分别核对 K3 与其他模型。静态 Kimi Coding Plan 的 key 另见下表。[K3 用量对照](src/proxy/forwarder/kimi_r7_tests.rs#L460) |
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
| `magpie/`、`9router/`、桌面参考仓 | magpie `156725f8a`、9router `eb712ca8`、桌面参考仓 `9efcac594`。[桌面仓来源](SOURCE_PROVENANCE.json) | Copilot 套餐与 SKU、Ollama NDJSON 和小米套餐、Kimi 地区及域名 |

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
