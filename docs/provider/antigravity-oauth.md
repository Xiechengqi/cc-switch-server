# Antigravity / Agy OAuth

状态：权威。两条 rail 分别使用 `antigravity_oauth` / `special.antigravity` 和 `agy_oauth` / `special.agy`，每个 Provider 固定绑定一个 Account；账号、凭据和目录缓存互不借用。Claude 与 Gemini 为已登记入口，真实接受性继续按各 rail 的私有回执独立验收。

## 浏览器授权

添加供应商时，第一步选择 Antigravity，第二步「配置」在「上游连接」中选择授权类型。默认的「Agy 浏览器授权（粘贴一次性码）」适用于 Server 本地页和 Router 的 Client 管理页。

使用内含 Agy 应用凭据的发行版时，自部署用户只需操作浏览器。点击「生成 Google 授权链接」，页面会显示完整 URL，可点击或复制。完成 Google 授权后，从 `https://antigravity.google/oauth-callback` 复制一次性码，在原页面粘贴并点击「添加账号」。编辑器会选中返回的账号。家中电脑和 Server 都无需安装 agy，各 Client 域名共用该回调。

Server 为每次登录生成 state 和 PKCE verifier，在授权链接中使用 S256，并用相同的回调地址换码。会话有效期为五分钟，提交、取消和写入均校验管理身份。过期或换码失败后重新发起授权。成功后用同一会话重提会返回已导入账号。Google 身份在 Agy 和 IDE / Hub 分别绑定，已有账号记录保留原 ID。

同一选择框也列出「Agy 授权（本机回调）」和「IDE / Hub 授权（本机回调）」。这两种方式在 Server 本地管理页可新增账号，远程管理页可选择已有账号。认证中心使用相同的授权选项。待真实账号在远程管理页完成授权、通过绑定的 Gemini Share 调用 `generateContent`、实际刷新 OAuth token 后再次生成成功，再单独清理旧登录方式。本轮真实验收状态为 `live_pending`。

### 发布与部署

发布方需取得可随产品分发、且与官方 Agy Client ID 匹配的应用密钥。该 ID 来自 Agy 1.5.23 的 Google 授权页。GitHub 发布时，在仓库 Settings → Secrets and variables → Actions 中设置一次 Repository secret `TOKENSWITCH_BUNDLED_AGY_CLIENT_SECRET`。下次构建的 `latest` 和指定提交版本均从 Rust 编译步骤取得该值。本地 Cargo 构建可向 `cargo build --release --locked` 传入同名环境变量。轮换密钥后需重新构建和分发。任何取得二进制或镜像的人都能恢复内含的值。[Docker 构建方式](../guide/deployment.md#docker)

使用自行配置的注册时，在 Server 设置 `TOKENSWITCH_CLIENT_AGY_CLIENT_ID` 和对应的 `TOKENSWITCH_CLIENT_AGY_CLIENT_SECRET`。该注册须已支持官方回调。只设置运行时密钥会沿用官方 ID。Server 优先使用匹配的 Agy 部署密钥，其次是显式配置为同一官方 ID 的 IDE / Hub 密钥，最后才使用发行版内含的密钥。缺少官方注册的凭据时，管理页会在展示链接前提示管理员。刷新时依据账号签发时保存的 Client ID 选择凭据，通过旧版页面导入的账号优先使用其已加密保存的配套密钥。

## 当前增强合同（2026-11-16）

优先保证 Gemini 格式 API 的生成、流、模型目录和独立 `countTokens`；已有 Claude 兼容保留，本轮不新增 OpenAI API Surface。Gemini 格式也能承载上游目录授权的 Claude 模型，但不代表 Agy CLI 客户端菜单允许选择它；模型权限仍以精确绑定账号的目录为准。

Agy 刷新使用账号签发时的 Client ID，显式导入的账号可携带配套密钥。授权使用 PKCE，scope 为 openid、cloud-platform、userinfo.email、userinfo.profile、cclog、experimentsandconfigs、aicode。Server 独立生成 Agy 请求。`TOKENSWITCH_AGY_CLIENT_VERSION` 默认 `1.4.6`，User-Agent 为 `tokenswitch-client/<server-version> (antigravity/cli/<cli-version>)`，metadata 为 `{"ideType":"ANTIGRAVITY"}`。Hub 保持独立的账号绑定、刷新 scope 与版本更新机制。

Agy 的项目和额度控制面使用 `daily-cloudcode-pa.googleapis.com`：先只读 `loadCodeAssist` 取得已有项目/资格，再读取 `retrieveUserQuotaSummary.groups[].buckets[]`。按 bucketId 保留独立额度窗口、剩余比例和重置时间；未知或坏窗口不猜成模型权限，冲突重复窗口或超过 256 个 bucket 失败关闭。Summary 不替代 `fetchAvailableModels` 模型目录。结构化不合资格直接失败，不因 paidTier、allowedTiers 或文本提示自动开通、切站或接受条款。Hub 仍读取原 `retrieveUserQuota`；两者不混用响应形状。

IDE 的 `retrieveUserQuota` 只采纳具名模型中有效的数值 `remainingFraction`。显式为零表示已耗尽。缺失或超出 [0, 1] 的模型在 Web 和 Share 的 `unobservedTiers` 中显示为待观测，其余已测桶仍参与汇总。同一模型组取已测桶中的最小余量。账号级 `model_capacity` 仅在所有具名桶均明确耗尽时标为不可用。[IDE 额度](../../src/domain/accounts/antigravity_quota.rs)

对象 `anyOf` / `oneOf` 投影保留字段并集和 required 交集，父层约束保留，嵌套对象递归合并，冲突字段不采用第一个分支。该投影是上游 Schema 子集的有界放宽，不宣称完整等价于 JSON Schema；未知类型组合的厂商接受性仍须真实验证。

生成流在真实文本、思考、工具、媒体、grounding 或明确安全拒绝出现前不提交下游成功；usage、role-only、空文本和孤立签名不算生成。首语义阶段受绝对 deadline、1 MiB 原始字节上限和现有请求内存预算约束。流/非流共用终态校验：空 STOP、缺终态以及 `MALFORMED_FUNCTION_CALL`、`UNEXPECTED_TOOL_CALL`、`MALFORMED_RESPONSE` 失败；已经输出后也只报告错误，不重放、续写或拼接。

TOS 仅识别完整的 Google RPC 结构：code=403、status=PERMISSION_DENIED、ErrorInfo reason=TOS_VIOLATION。按精确账号身份和服务（`inference` / `count_tokens`）持久化阻断，不删除 token、不标成 OAuth 失效、不扩散到另一条 rail。普通 token/额度刷新、版本更新或重启不解除。错误不返回上游 appeal URL 等 metadata。

管理员解决资格问题后，可用当前管理员会话调用 `POST /api/accounts/:id/antigravity/access/reset`，正文 `{"authIdentityGeneration":<当前代次>,"service":"inference"}`（或 `count_tokens`），显式允许再次尝试。恢复不等于上游已解封；旧在途请求不能覆盖恢复动作。没有 UI 自动重试或换号行为。

本轮参考 tokenswitch `4f92be18`、CLIProxyAPI `14144df5`、Manager `9b82fb7e`，只借协议行为、独立实现；不改变下方 R4/R5 冻结来源与回执。离线测试不代表真实 OAuth、模型或套餐接受性，两 rail 仍为 `live_pending`。

## 目录与客户端版本

`fetchAvailableModels` 在请求开始时捕获客户端版本、完整 User-Agent 和不透明 generation。缓存键和实际 HTTP 头使用这一份快照，并保留账号 incarnation、auth/token generation、Bearer 指纹、project 和 endpoint 隔离。运行时版本更新失败保持原快照；有效版本发生变化时更换 generation，A→B→A 也不复活 A 的旧观察。`TOKENSWITCH_ANTIGRAVITY_CLIENT_VERSION` 仍可固定有效客户端版本。

成功空目录是权威结果。只有网络、408、429、5xx 可以使用同一完整身份的旧目录；新版本失败不能继承上一版本目录。缓存仍有 24 小时 stale 上限和 128 项容量限制，401/403、坏成功响应与身份漂移失败关闭。

目录产生的能力观察持久化 `antigravityClientIdentity`，发布时检查当前客户端身份，旧请求晚到不能发布到新 generation。旧数据缺少该字段、版本变更或进程重启后，目录观察显示 `stale/superseded`，须重新探测才恢复 fresh。stale 回退不延长能力观察有效期。项目、隐私与独立 quota 探测继续遵守各自的凭据及有效期合同。

搜索模型选择与实际出站 UA 共用 ProviderExecution 捕获的身份。请求已捕获 A、等待期间更新到 B 时，它仍按 A 的证据与 UA 执行；其返回的容量错误不能写成 B 的新观察。Server 不把缺少目录解释为所有模型都获授权。

## 多轮签名与工具

回放仍要求相同 Provider、账号 incarnation/凭据、caller、会话、模型、endpoint 和语义历史；TTL、容量、终态与拒绝后的 CAS 清理继续有效。前置 signed thought 或纯签名 carrier 在客户端省略思考、保留 unsigned function call 时，只回填到同轮首个匹配调用；并行调用不复制签名，调用名称、参数、ID 或上下文变化不能借用旧签名。已有对应思考段时按原段回填。

流式工具身份优先使用上游显式 ID。不同 chunk 复用同一个 part 位置但携带不同 ID 时，分别保留调用，并分配连续的下游工具索引；同一显式 ID 的参数分片继续合并。无 ID 调用仍遵守已有分片合同，完整调用与参数分片之间的歧义须取得独立 wire 证据后再调整。

工具声明和历史不授予本轮执行权限。`tool_choice=none` 仍发送 Gemini `NONE`，历史调用与其签名可保留。Claude 模型委托到 Antigravity 时遵守 Gemini wire 合同；原生 Claude OAuth 的 Opus 5.5 强制工具拒绝规则不据模型名称直接套用到委托链路。委托的模型/thinking/工具组合尚需真实目录和厂商接受回执，离线合同测试不提升模型能力。

## 本地转发时间观察（2026-10-27）

两条 rail 分别使用固定的 `antigravity_oauth` / `agy_oauth` 指标标签，覆盖已登记的 Claude、Gemini App 流/非流和独立 Gemini `countTokens` operation。request 从本地转发入口开始，各 attempt 独立计时；API 收包/鉴权不在此时段。准入、发出、headers、首语义内容、body handoff、终态、最后已核算 request owner 释放分别记录，原 `first_token_ms`、用量、deadline 和恢复判定保持。

非流式的首内容在上游 SSE 聚合期间观察，终态等待原有聚合验证；流式沿既有解码与最终结算。空签名 carrier、空文本、usage、停止原因和心跳不算首语义内容；有效零计数也算结果。`MAX_TOKENS` 只影响当前 attempt 的 incomplete 观察，blocked prompt 可没有首内容。Google RPC 短延迟恢复的原有两处等待分别计时，未扩大重试范围。HTTP body handoff 不代表 socket 写入成功或远端消费；指标不携带账号、会话、模型字符串、正文或签名。此项不证明厂商接受性、部署资源上限或性能收益。

## 证据与门禁

本轮来源为 CLIProxyAPI `1f917e77c4562623aa49e9804d999524151a2f96` 和 Antigravity-Manager `b601f5e7375343343922ccab5e50653bc3450c3b` 的只读提交对象。取舍与本仓 fixture 记录在 [reference delta](../../assets/contract/antigravity-reference-delta.json) 的独立 `r4Reviews`；旧 observation 和 receipt schema 不改写。可选 `--check-sources` 审核外仓对象，默认构建、测试及运行时不读取外仓。

R4 首轮 wire 增强的离线执行范围是包含 Claude/Qoder/Antigravity 改动的隔离工作树，排除了当时并行写入的 Share Market 修改。该范围已写入 R4 review 的 `validationScope`；该次完整后端回归不代表并行 Market 改动或真实接受性已通过。后续 CORE-03 使用当前主仓冻结快照，其独立验证与同步状态见增强计划 §20.10.2，不改写早期成绩的范围。

Manager 的模块职责可作设计参考；不迁入其追加“继续”再生成并拼接输出的 auto-heal，也不整体替换本仓 IR。Compact、未验证模型、两条 rail 的真实接受性继续保持原门禁。验收入口：`RUN_REAL=0 node scripts/smoke/antigravity-real.mjs --rail antigravity_oauth`（另一条 rail 为 `agy_oauth`）。输入不足只记录 `blocked_inputs/live_pending`。

## R5 逐 rail 合同

R5 推荐来源固定为 CLIProxyAPI `681ce41b6e44c45b15b79378b003909d6ba29e68` 与 Manager `b601f5e7375343343922ccab5e50653bc3450c3b`，不改写上方 R4 的历史来源。`assets/contract/r5-antigravity.json` 保存已登记的 Claude/Gemini 四个 Profile、完整身份边界、脱敏输入/终态和逐文件摘要；默认测试独立于外仓。两 rail 的 grounding、签名工具、cache/usage 和 generation 变化逐绑定验证，结果见增强计划 §22.9，合成结果不能提升真实权限。

原生 prompt、固定模型和历史保持原合同；不因普通 model-not-found/signature 字符串清洗 prompt、删历史、追加继续生成、拼接输出或换号。未知余额不自动启用 paid credits，付费能力继续要求单独显式选择及官方接受回执。连接池仍默认关闭、idle 30 秒、每 host 2 个空闲连接；无真实隔离压测不修改默认或报告延迟收益。真实状态仍为 live_pending。

## 2026-11-27 R6 响应与工具身份

Claude 桥接保留上游合法 responseId/response_id 原字节；缺失、空白或非字符串时，为当前响应生成128位随机本地 msg_ 关联ID，流内仅生成一次，已发送后不受迟到ID影响。合成搜索 use/result 每响应共用一个新的 srvtoolu_ ID。这些ID不代表上游持久资源、续接许可或签名归属；原函数ID和历史隔离继续使用原合同。

缺名参数不能制造默认可执行工具。只有已知且未输出的显式函数ID能继承已确定名称；未知无名、非法类型、同ID改名和终态后的调用数据均失败，错误后 finish 不补出缓存工具。合法名称 tool、零参数、显式ID分片、签名和普通内容中的 functionCall:null 保留。未取得独立同rail线格式证据前，不猜最近工具或按slot拼接。

冻结来源、九组本仓adapter/codec回归与本类验证见 assets/contract/r6-antigravity.json 和增强总账§24.4。测试不提升两条rail的真实接受性，仍live_pending。
