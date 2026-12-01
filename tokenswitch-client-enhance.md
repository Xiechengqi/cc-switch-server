# tokenswitch-client 反代增强增量分析与实施计划

> **Gemini 客户端 API（2026-12-01）**　Antigravity IDE OAuth、Agy CLI OAuth、Google Gemini API Key 和 Custom 开放 Gemini 入口。Custom 可选 Gemini Native、Anthropic Messages、OpenAI Chat Completions 或 OpenAI Responses 上游。Server 和 Router 通过 `geminiIngressV1` 协商签名绑定。下文历次审查中的三端矩阵保留当时的覆盖记录，当前供应商验收范围见[协议证据](PROTOCOL_EVIDENCE.md)和[供应商覆盖表](docs/provider/coverage.md)。

> **§36 实施与整体复核（2026-11-30）**　Qoder、公共 SSE、GitHub Copilot、Grok direct 的七项增强已实施。隔离副本 4,983 项 Rust 测试通过。实际工作树另有 5 项 Share 金额与 SQLite 失败，移除本轮改动后逐项复现。[七项落地](#enhance-subscriptions-20261130) · [继续取证的操作](#enhance-subscriptions-20261130-evidence) · [整体验证](#enhance-subscriptions-20261130-checks)

> **§35 修复前对照与增强计划（2026-11-29，Server `4d8e53c`）**　19 个参考仓、23 类账号、304 组本地回环。优先处理 Qoder 的终态、续接与计量，以及多个入口的 SSE 行尾兼容。[七项计划与验收](#enhance-all-accounts-order-4d8e53c) · [全部账号与 Profile 对照](#enhance-all-accounts-matrix-4d8e53c) · [输入与实测结果](#enhance-all-accounts-probes-4d8e53c)

> **§33 修复前源码对照（2026-11-29）**　19 个本地参考仓，覆盖 23 类账号、29 个 ProviderType 和 61 个 App 组合。[逐类对照](#enhance-subscriptions-20261129-coverage) · [209 组修复前诊断](#enhance-subscriptions-20261129-findings) · [优先级与验收条件](#enhance-subscriptions-20261129-order)

> **§34 实施与验证**　修复 Gemini 过滤终态、Codex 账号冷却和 Copilot 目录约束。CodeBuddy 国际站官方 CLI 与历史用量回执支持继续按输入详情记缓存。[转发回归](#enhance-subscriptions-implementation) · [Buddy 四入口账本回放](#enhance-subscriptions-buddy-usage) · [最终验收](#enhance-subscriptions-final-review)

> **R9 逐类实施与复核**　[逐类改动、验收入口及剩余条件](#enhance-r9-implementation)

> **R9 研究基线（2026-11-29）**　[七项增强的顺序与验收](#enhance-r9-order) · [301 组本地回环与新增差距](#enhance-r9-recheck) · [23 类账号及额外 Profile 对照](#enhance-r9-inventory) · [18 个参考仓的版本与源码](#enhance-r8-reference-set)

> **上轮实施记录（2026-11-29）**　[逐类修复、条件研究及整体验证](#enhance-r8-final-review) · [23 类账号与额外 Profile 的比较](#enhance-current-inventory) · [上轮验收条件](#enhance-current-order)

> **R8 早期工作树记录**　[提交态矩阵](#enhance-r8-provider-matrix-20261129) · [早期工作树复核](#enhance-r8-current-plan) · [交接时的局部实施记录](#enhance-r8-implementation)

> **R8 提交态研究基线（2026-11-29）**　以 Server `d8224a4` 和 18 个本地参考仓为基线，覆盖 23 类账号、29 个 ProviderType 和 61 个 App 组合。4 项 P1 优先处理工具调用身份、截断终态、Buddy 刷新和 Antigravity 签名回放，另有 3 项 P2。[§27 总览](#enhance-r8-20261129) · [逐类对比](#enhance-r8-provider-matrix-20261129) · [七项增强与验收](#enhance-r8-acceptance-20261129)

> **历史 R7 实施入口（2026-11-27）：[§25 全类型源码分析与计划](#enhance-r7-all-20261127)，[§26 逐类实施与最终 review](#enhance-r7-implementation-20261127)。** 本轮已完成 5 项确认缺口修复、全部类别 review、DOC/EVID 对账；6 个独立条件研究依证据无 wire delta 退出。最终 Rust 4918 通过 / 7 默认忽略、后端 Node 2217、后端 smoke 夹具 13、本地 API smoke 10/10 通过，严格 Clippy/格式/静态审计通过。真实订阅仍 live_pending；离线 readiness 实际为 blocked_inputs。无 UI 自动化、部署测试、真实账号调用或自行 commit/push；历史“仅规划”与旧成绩只代表当时快照。

> **历史 R6 实施入口（2026-11-27）：[§24：R6 / R6F 逐类实施](#enhance-r6-implementation-20261127)。** 用户已授权逐类落地全部规划并在最后整体 review；自动采用推荐方案，禁止 UI 自动化与部署测试。实施从 `f1e3e0dbb77fbe3d21c4ce52d12da05771db179f` 开始，保留既有研究文档；下方“仅规划”表述记录原研究交付时点，不代表本轮授权或实施状态。

> **历史 R6 研究入口（2026-11-27）：[§23：成熟反代对比与增强计划 R6](#enhance-r6-20261127)，[§23.1：五类供应商专项 R6F](#enhance-r6f-20261127)。** 以当前 Server `11bfa2f` 和 15 个参考仓的提交态重新分析；总体计划见 [R6 源码对比文档](docs/provider/proxy-comparison-plan-2026-11-27.md)，Claude/OpenAI/Grok/Antigravity/Buddy 的深入补充见 [R6F 专项](docs/provider/proxy-provider-focus-plan-2026-11-27.md)。本轮只研究和规划，R6 十项及 R6F 十一项均未实施，不修改产品代码、契约或生成资产。

> **历史实施快照（R5，2026-11-10）：[§22.20：R5 主仓集成与最终 review](#enhance-r5-final-review)。** 当时全部逐类离线实施、公共 CORE、主仓集成及整体 review 已完成：Rust 4509 通过／3 忽略、后端 Node 2158 通过、本地 smoke 10/10，check/build/严格 Clippy 与静态审计通过。当时真实上游仍 `live_pending`，离线 readiness 实际为 `blocked`；未做 UI 自动化或部署测试，后续提交冻结见§22.21。这些结果不代表 11 月 27 日当前实现或本轮验证成绩。

> **历史全类型分析（2026-11-09）：[§21：全账号类型源码对比与增强计划 R5](#enhance-r5-20261109)。** 以目标 `77d065c3e7713b2ed3345b51c00c11478e0077d8` 复核 23 种账号及静态/实验 Profile；以下旧日期横幅与第 0～20 节均为历史。第 21 节记录研究交付时点，当时未实施产品改动；后续 R5 实施见第 22 节。当前协议能力与操作级真实回执应另查 Provider 合同及 `PROTOCOL_EVIDENCE.md`。


> 本文记录订阅反代的逐轮源码对比与增强计划。第 0～20 节保留早期八类反代的研究。架构以 docs/architecture/overview.md 为准，Provider 身份与能力以 assets/contract/provider-registry.json 为准，wire 证据以 PROTOCOL_EVIDENCE.md、厂商材料和本仓库冻结 fixture 为准。
>
> **当前实施结论（2026-10-27）：[§20.11：当前主仓完整集成与最终 R4 review](#enhance-r4-final-review)。** 八类离线增强、CORE-03 跨类统一计时及当前主仓完整后端集成已完成：Rust 4028 通过／2 忽略、后端 Node 1921 通过、本地 smoke 10/10。真实回执仍 `live_pending`，离线 readiness 实际为 `not-ready`；工作树未提交。逐类实施与真实边界见第 20 节，不做 UI 自动化或部署测试。
>
> **当前分析入口（2026-10-27）：[第 19 节：八类推荐反代的源码复核与 R4 增强计划](#enhance-r4-20261027)。** 本轮以目标 `e5b9e83ad488448473ad604fb855fbe28dd5f456` 和各参考仓本地可达 HEAD 为准，已逐类按目录 `AGENTS.md` 研究。R4 项目的当前实施状态见第 20 节；第 19 节的待实施判定属于研究交付时点，第 0～18 节保留为历史记录，其中的旧待办、测试成绩和门禁判定不能直接当作当前状态。TokenRouter 根指令现已恢复可读，其 `project-doc` 技能已读取并遵循，本轮 Qoder 分析未被技能门禁阻断。
>
> 分析日期：2026-09-18，实施状态更新至 2026-09-28。分析起点：`origin/main@7c9ef35`；Provider 生产差分起点为 `4712ca063930fea507910c37749595c8d6acc073`。首轮生产行为与协议证据冻结到 `db65188`，验证门禁收口到 `248e7c2`。后续已按 Provider 完成 Antigravity（`e5bfc34`）、Claude（`6b0a0fe`）、Codex（`069f3ef`）、Cursor（`8f72bb9`）、Grok（`269850a`）、Kiro（`1124082`）、Qoder（`2cc8a01`）与 CodeBuddy（`d81056c`）的首批 CORE-N1/LIVE-N1 切片，并完成八类 EVID-N1 迁移；CORE-N2 最后由 Qoder（`3485571`）和 CodeBuddy（`573dc47`）收口。Phase 3 的本地结构项由 SQLite 关注点拆分（`7f2c531`）、state 并发准入拆分（`4237756`）和后台调度拆分（`a0ec1ea`）收口。第二轮已完成 Antigravity AG-N7～N11（`aeeaf1a`）、Claude CL-N5～N6（`7794033`）、Codex CX-N5～N12（`f890774`）、Grok GR-N3（`a0f567a`）和 CodeBuddy CB-N6（最终复核 `4f8c937`）；整体 review 又以 `05d498c` 收紧 Claude alias 回映的 payload opacity，以 `26eb389` 收紧 Codex 匿名 SSE 和组合引用边界。Cursor 与 Kiro 第二轮均冻结为 `reviewed_no_wire_delta`，GR-N4 因缺固定账号证据保持 `live_pending` 且不改 wire。Qoder 最新 HEAD 仍按第 17 节的 `unreviewed_skill_gate` 等待合规补审。
>
> Provider 协议差异定位从 ae7fc88 开始；提交前 main 新增 6799870（备份保留策略）和 4712ca0（tunnel rotation），已复核其提交态差异，不涉及本文八类 Provider 的协议锚点。本文只分析已提交状态；有本地修改的参考仓库只读取 HEAD 提交态。

> 当前状态索引（2026-10-15）：上方 9 月快照及第 0～17 节是各自日期的历史判定，不代表当前待办。八类 Provider 的本轮离线实施与整体 review 见 §18.322～18.334，随后提交态冻结见 §18.335；TokenRouter 当前工作树删除根 `AGENTS.md` 后，Qoder 最新可达源码已补审，旧 `project-doc` 门禁不再限制当前只读研究，但恢复该文件时须重新核对。真实账号验收已明确排除在本 goal 外，各 rail/operation 仍保持 `live_pending`。§18.331～18.334 所记未提交状态是当时的历史判定，不代表 §18.335 的当前提交态。

## 0. 执行结论

2026-09-11 版计划已经由 9c128d2、e3a9ed2、da2ae48 和 ae7fc88 大体实施完毕，但旧文档仍把 reasoning replay、统一恢复边界、Kiro Prompt Cache、SQLite authority、迁移、备份和回滚写成未来工作。继续照旧计划执行会重复建设并破坏已经验证的边界，因此本文整体替换旧计划，只保留已完成基线，并为本次参考仓库增量建立新的 N 系列编号。

分析起点最值得优先补强的不是增加 Provider，而是五组窄而深的问题；它们已在 0.1 所列提交中完成本地实现或保守门禁：

1. Antigravity 的 Gemini grounding/citation 当时尚未形成三 Surface、流式与非流式一致的完整映射；搜索模型选择、billing metadata 和少数会话边缘形状也缺少请求级证据。
2. Claude 429 分类当时会把 overage-only、模型级或含糊的限流信号扩大为 Account cooldown，影响固定账号的可用性。
3. Codex Responses 当时把语义为空的启动 announcement 当成业务提交，可能提前关闭 pre-commit 恢复；内部 metadata 也没有按精确层级清理。
4. Kiro 当时对裸 namespaced tool 名、profileArn fallback 和 Responses Compact 缺少保守合同。
5. CodeBuddy 当时对中断工具轮次、reasoning-only assistant 和新 CN 原生模型的处理落后于参考实现。

Cursor 与 Qoder 本轮没有发现新的可静态确认生产缺口；Grok 的新增质量重试属于启发式策略，误伤风险高，不直接采纳。它们的工作重点是保持证据新鲜度和关闭真实账号验收，而不是重写已有 executor。

### 0.1 实施结果快照

本轮已完成全部 P0 的本地实现/门禁与可离线判定的 P1/P3 差分；没有真实凭据的项目未被提升为 live verified。落地提交如下：

| 提交 | 结果 |
| --- | --- |
| `407a5e3` | Antigravity grounding/citation、模型搜索 capability snapshot、精确 metadata 与 conversation edge |
| `38af767` | Claude 429 作用域、CAQS opaque replay、初始 turn fingerprint、tool/terminal 边界 |
| `cc4e263` | Codex bootstrap/metadata、WebSocket 公平性与 request-lifecycle memory budget |
| `d80662b` | Kiro namespaced tool、profileArn fallback 与 Compact 零发网门禁 |
| `466291c` | Grok 只读质量观察；不重试、不轮换、不改写响应 |
| `56447b1` | Cursor/Qoder 提交态证据刷新；均无新生产 wire |
| `db65188` | CodeBuddy 11148 历史修复、reasoning/namespace 与取消生命周期 |
| `248e7c2` | 收口 Clippy、Phase-0 源码证据哈希与跨仓审计语法兼容；无 wire 行为变化 |
| `e5bfc34` | Antigravity Provider lifecycle 拆分与两条 OAuth rail 的私有 receipt 验收链；无真实输入时保持 `live_pending` |
| `6b0a0fe` | Claude Provider lifecycle 拆分与四个 operation 的私有 receipt 验收链；无真实输入时保持 `live_pending` |
| `069f3ef` | Codex Provider lifecycle 拆分、三个 GPT Image 2.5 variant 与 WS prewarm 的四个私有 receipt gate；付费探针降级为 `probe_only` |
| `8f72bb9` | Cursor Provider lifecycle facade 与 OAuth/API-key 双 rail schema-v2 私有 receipt gate；无真实输入时保持 `live_pending` |
| `269850a` | Grok Provider lifecycle 拆分与 inference/media/remote_compaction 三个 operation 的私有 receipt gate；无真实输入时保持 `live_pending` |
| `1124082` | Kiro Provider lifecycle facade 与四种 auth kind × 两个 region 的八路私有 receipt gate；无真实输入时保持 `live_pending` |
| `2cc8a01` | Qoder Provider lifecycle facade 与 Global OAuth/Global PAT/CN OAuth 三条 schema-v2 私有 receipt gate；未观察项继续阻止 live 提升 |
| `d81056c` | CodeBuddy Provider lifecycle facade 与 Intl/CN 两站 schema-v2 私有 receipt gate；fixture 不提升真实状态 |
| `4ad2293` | Antigravity CORE-N2：两条 Provider rail 的 sticky request-memory budget 覆盖 body、reasoning replay 与 grounding/citation retained state |
| `87fc0b0` | Claude CORE-N2：精确 Claude OAuth sticky budget 覆盖 body、压缩 SSE 和跨 chunk retained state |
| `3e0f5ff` | Cursor CORE-N2：OAuth/API-key 双 rail、三 Surface 的 sticky budget 覆盖 Agent plan、protobuf/gzip、h2、响应聚合、重试与 parked session |
| `2eca08a` | Grok CORE-N2：精确 OAuth binding 的 sticky budget 覆盖 HTTP/SSE/WS reasoning replay、retained state、媒体解码/规范化与图片流；容量耗尽不重试或记为网络故障 |
| `7526159` | Kiro CORE-N2：精确 Kiro/Amazon Q binding 的 sticky request-memory budget 覆盖 canonical/wire、图片工作集、EventStream 与下游 transform；容量耗尽稳定终止且不重放或记为网络故障 |
| `3485571` | Qoder CORE-N2：三条 credential rail、三 Surface 的 sticky request-memory budget 覆盖 canonical/runtime/catalog/payload、COSY 编码签名、响应/decoder/aggregator 与下游 transform；容量耗尽不重放且按 capacity shed 分类 |
| `573dc47` | CodeBuddy CORE-N2：Intl/CN、三 Surface 的 sticky request-memory budget 覆盖 canonical/runtime/catalog/payload、JSON wire/headers、响应/decoder/aggregator 与下游 transform；容量耗尽不重放、不刷新且按 capacity shed 分类 |
| `7f2c531` | SQLite repository 纯结构拆分：schema、加密 payload 投影/秘密校验和 WAL envelope/checksum 下沉到私有模块；authority、SQL、错误文本和外部 API 不变 |
| `4237756` | state 并发准入纯结构拆分：Share/Account in-flight tracker、RAII guard、快照和容量错误下沉，原 `crate::state` 公共路径不变 |
| `a0ec1ea` | state 后台调度纯结构拆分：备份、升级、审计上传、Router 心跳、公网 IP、Share 重试和 Account refresh 循环下沉；锁、持久化与 wire 不变 |

| 类别 | 本轮已关闭 | 仍保持门禁/后续计划 |
| --- | --- | --- |
| Antigravity | AG-N1～N5、CORE-N2 `fixture_verified`；CORE-N1 Provider 切片与 reference-delta v2 已完成 | AG-N6 与两条 OAuth rail `live_pending`；compaction 继续关闭 |
| Claude | CL-N1～N4 与 CORE-N2 `fixture_verified`；CORE-N1 Provider 切片与 reference-delta v2 已完成 | OAuth inference、Max 5x/20x plan、Fable 5.1 四个 operation 独立 `live_pending` |
| Codex | CX-N1～N4 `fixture_verified`；CORE-N1 Provider 切片、CORE-N2 首个 request-memory 切片与 reference-delta v2 已完成 | GPT Image 2.5 三个 exact-model operation 与 WS prewarm 独立 `live_pending` |
| Cursor | CUR-N2 `reviewed_no_wire_delta`、CORE-N2 `fixture_verified`；CORE-N1 Provider facade 与 reference-delta v2 已完成 | CUR-N1 OAuth/API-key 两 rail 独立 `live_pending` |
| Grok | GR-N1 `fixture_verified`（观察-only）、CORE-N2 `fixture_verified`；CORE-N1 Provider lifecycle 与 reference-delta v2 已完成 | GR-N2 inference/media/remote_compaction 三个 operation 独立 `live_pending` |
| Kiro | KI-N1/N2 `fixture_verified`；KI-N3 fail-closed fixture；CORE-N1 Provider facade、CORE-N2 与 reference-delta v2 已完成 | KI-N3 启用与 auth kind × region receipt `live_pending`；KI-05 shared cache 继续关闭 |
| Qoder | QD-N2 `reviewed_no_wire_delta`、CORE-N2 `fixture_verified`；CORE-N1 Provider facade 与 reference-delta v2 已完成 | QD-N1 三 rail 独立 `live_pending` |
| CodeBuddy | CB-N1/N2/N6 `fixture_verified`；CB-N3/N5 与第二轮 incomplete/namespace/custom-tool 由共享实现覆盖；CORE-N1 Provider facade、CORE-N2、Intl/CN schema-v2 私有 receipt gate 与 reference-delta v2 已完成 | CB-N4 与两站真实 receipt `live_pending`，v4.1 runtime disabled；malformed arguments 宽松丢弃明确不采纳 |

CORE-N2、CORE-N1 与 EVID-N1 均已完成八个 Provider 切片，Phase 3 的 `state.rs` / `server_sqlite.rs` 本地纯结构拆分也已完成。所有缺真实凭据的 LIVE-N1 operation/rail/site 继续保持门禁；本地容量合同或结构验收完成不等于任何真实订阅状态提升。

本 goal 的完成范围是计划内可在本仓库落地的实现、离线验证与最终整体 review；真实账号 receipt 的采集及厂商接受性验证属于独立的后续验收，不作为本 goal 完成条件。`live_pending` 与 runtime disabled 必须如实保留，不能因此放宽能力门禁或宣称真实通过。

### 0.2 原始优先级摘要

| 优先级 | 必做项 | 目标 |
| --- | --- | --- |
| P0 | AG-N1、AG-N3、CL-N1、CX-N1、CX-N2、KI-N1、KI-N3 的 fail-closed 部分、CB-N1、CB-N2 | 修复可证明的数据丢失、错误作用域、过早提交或错误路由 |
| P1 | AG-N2、AG-N4～N6、CL-N2～N4、CX-N3、KI-N2、KI-N3 的启用阶段、CB-N3～N5、各 rail live receipt | 先差分或真实验收，再修改/开放能力 |
| P2 | CORE-N1、CORE-N2、EVID-N1 | 降低巨型热路径风险，统一生命周期内存预算和增量证据 |
| P3 | GR-N1 及低收益优化 | 只做诊断，不引入不可靠自动重试 |

## 1. 范围、方法和状态词

### 1.1 推荐参考仓库冻结点

| 类别 | 各目录 AGENTS.md 推荐参考 | 本次读取基线 | 工作树处理 |
| --- | --- | --- | --- |
| Antigravity | CLIProxyAPI、Antigravity-Manager | b773607e3e775、08402030c81d1 | 均干净 |
| Claude | CLIProxyAPI | b773607e3e775 | 干净 |
| Codex | CLIProxyAPI、codex2api | b773607e3e775、de41a5e3dfe9f | 均干净 |
| Cursor | OmniRoute | 02c663cdd0e85 | 22 项本地修改；仅用 HEAD |
| Grok | grok2api、sub2api | 906b9493b099d、ab99d56e9626e | grok2api 干净；sub2api 6 项本地修改，仅用 HEAD |
| Kiro | kiro.rs | be0c04219d9d1 | 干净 |
| Qoder | TokenRouter | 7faf9469bc695 | 干净；本地领先 origin/main，固定当前 HEAD |
| CodeBuddy | cli2api | 624874a0331f5 | 2 个未跟踪文件；仅用 HEAD |

外部仓库只是一轮明确协议研究的只读证据。它们不得成为 Cargo/npm 依赖、测试输入目录、CI checkout、运行时同步源或发布前置条件。需要吸收的最小 wire 事实必须冻结为本仓库自包含 fixture，并记录来源 commit、路径、提取时间和本仓库判定。

### 1.2 分析方法

本轮按以下顺序逐类核对：

1. 读取 Antigravity、Claude、Codex、Cursor、Grok、Kiro、Qoder、CodeBuddy 目录内 AGENTS.md，确认推荐项目和产品边界。
2. 固定参考 HEAD；参考工作树不干净时只用 git show、git log 和提交对象，不读取未提交内容作为证据。
3. 从旧分析冻结点向当前参考 HEAD 检查增量提交，再回到目标基线定位生产路径、合同、fixture 和测试。
4. 同时满足“参考行为明确、目标静态缺少等价处理、符合本产品不变量”才标记 confirmed_gap。
5. 目标可能已有等价通用处理、参考行为存在争议或只能靠真实服务判定时，先标记 differential_first 或 live_only，不以对齐为理由直接改生产代码。

### 1.3 状态词

| 状态 | 含义 | 实施规则 |
| --- | --- | --- |
| confirmed_gap | 已从目标生产路径确认不存在或作用域错误 | 先冻结失败 fixture，再实现最小修复 |
| differential_first | 静态证据不足，或目标已有相邻通用能力 | 先跑目标/冻结参考差分；只有红灯才改生产代码 |
| live_only | 离线无法证明厂商接受性、entitlement 或真实 wire | 缺真实凭据时保持 live_pending，不得用 mock 升级 |
| not_adopted | 与固定绑定、Server 产品边界或证据标准冲突 | 不进入实现 backlog，保留拒绝理由防止回流 |
| fixture_verified | 本仓库自包含 fixture 已验证实现或保守门禁 | 只代表离线合同，不得外推真实厂商接受性 |
| fixture_verified_existing_shared_* | 专项差分证明共享 bridge/guard 已等价覆盖 | 补专项测试与证据，不复制 Provider 私有分支 |
| reviewed_no_wire_delta | 推荐参考的提交态复核没有协议增量 | 只刷新 evidence，不修改生产 executor |
| live_pending / runtime disabled | 缺独立真实 receipt，或能力在运行时关闭 | 保持关闭/待验收；一条 rail 成功不提升其他 rail |

优先级与状态相互独立。P0 表示一旦差距成立会造成高风险，不表示可以跳过证据门禁；live_only 即使排在 P1，也不能在没有真实 receipt 时启用。

### 1.4 不可破坏的不变量

- Share、Provider Surface 和明确 Account 固定绑定。恢复只能发生在同 Provider、同 Account、同 rail、同 auth identity generation 内。
- 禁止账号池选择、跨账号轮换、跨 Provider fallback、跨站点 fallback，以及以“可用性”为理由静默改变身份。
- 首个下游业务输出提交后禁止透明 replay；所有恢复受统一 attempt 次数、分类预算和总耗时预算约束。
- 新状态写入继续通过 ServerStateInner 域方法，遵守 config → providers → accounts → usage → shares → ui_settings → sessions → oauth_logins 锁顺序。
- 不迁入桌面/Tauri、商业计费、Key 分销、签到、运营自动化、账号调度和外部项目 UI。
- token、Cookie、opaque reasoning、tool 参数、prompt、原始错误体和真实用户标识均按秘密处理，不进入日志、指标或 receipt。
- docs/provider/coverage.md 是生成文件，任何能力变化都修改合同源和生成器，不手工编辑该文件。

## 2. 已完成基线：禁止重复实施

### 2.1 落地提交

| 提交 | 已完成内容 |
| --- | --- |
| 9c128d2 feat(proxy): strengthen provider recovery and storage | 八类 reference delta 与 audit、统一 execution 原语、Antigravity/Grok replay、Kiro Prompt Cache、Provider fixture、SQLite shadow/authority、迁移/备份/回滚主体 |
| e3a9ed2 feat: safely recover provider account rate limits | Account 限流恢复控制面、当前代际校验和安全恢复入口 |
| da2ae48 chore: refresh provider contract evidence | compatibility window 与 writer inventory 证据刷新 |
| ae7fc88 fix(share): normalize permanent owner expiry | Share 永久 owner 到期语义收口 |

旧编号用于描述这批历史结果，现已冻结；本文新工作只使用 AG-N、CL-N、CX-N、CUR-N、GR-N、KI-N、QD-N、CB-N、CORE-N、EVID-N 和 LIVE-N，避免把旧项目重新实现一遍。

### 2.2 八类历史状态

| 类别 | 已离线验证 | 尚需真实证据但不应重写实现 |
| --- | --- | --- |
| Antigravity | AG-01～AG-03 为 fixture_verified | AG-04 compaction 为 live_pending，runtimeEnabled=false；两种 OAuth rail 分开验收 |
| Claude | 旧 CL-01～CL-06 本地合同为 fixture_verified | 厂商真实接受性仍按 operation/rail 保持 live_pending |
| Codex | CX-01、CX-02、CX-04 为 fixture_verified | CX-03、CX-05、CX-06 为 live_pending |
| Cursor | CUR-01、CUR-03 为 fixture_verified | CUR-02 的 OAuth/API-key rail 需各自 receipt |
| Grok | GR-01～GR-03 为 fixture_verified | GR-04、GR-05 为 live_pending，remote compaction 不开放 |
| Kiro | KI-01～KI-03 为 fixture_verified | KI-04、KI-05 为 live_pending，多副本 cache 不开放 |
| Qoder | QD-01、QD-03 为 fixture_verified | QD-02 的 Global OAuth、Global PAT、CN OAuth 三 rail 分开 pending |
| CodeBuddy | CB-01～CB-03 为 fixture_verified | CB-04 的 Intl/CN 双站保持 live_pending |

fixture_verified 只说明本仓库自包含合同已通过，不等价于真实订阅已验收。上述 live_pending 项由 LIVE-N1 统一追踪，不通过复制旧实现来“完成”。

### 2.3 横切安全与存储现状

以下能力已经存在，后续计划只允许补测试、修窄边界或渐进拆分：

- src/proxy/execution/context.rs、recovery.rs、terminal.rs、transport.rs 已承载固定绑定、AttemptBudget、CommitGuard、恢复和 transport 原语。
- 生产中的跨 Provider failover 和 excluded provider 选择入口已经删除，并有静态门禁。
- Antigravity/Grok replay 已具备 Provider 专属 scope、TTL/容量、snapshot CAS、代际漂移和敏感值保护。
- Kiro Prompt Cache 已从请求路径同步整份 JSON 写入迁为 bounded async writer、dirty generation、退避、shutdown flush 和 SQLite CAS。
- Provider、Account、Share、Usage 的 SQLite schema、引用图事务、generation/revision CAS、usage UPSERT 和 shadow_verified → prepared → committed authority 状态机已完成。
- config migrate-server-store、显式 apply、rollback export、committed backup 校验、WAL/损坏/磁盘满故障路径已完成。
- conformance、reference delta、registry/coverage/UI 一致性和 receipt 敏感字段已有 audit。

因此，本计划不再安排“引入统一恢复状态机”“把核心存储迁到 SQLite”“建立备份回滚”或“新增 replay 基础件”。这些描述在旧文档中已经过期。

## 3. 目标基线的结构风险

以下为最终集成基线 HEAD 的提交态行数：

| 文件 | 行数 | 当前风险 |
| --- | ---: | --- |
| src/proxy/forwarder.rs | 47,334 | 八类 Provider 编排、HTTP/SSE/WS、错误作用域和恢复分支仍高度集中 |
| src/state.rs | 34,495 | 域门面、后台任务和持久化编排过大；并非 SQLite 未完成，而是实现边界仍难审查 |
| src/proxy/transforms.rs | 11,168 | 多 Surface、多 Provider 转换共享文件，边缘语义容易横向回归 |
| src/proxy/stream_transforms.rs | 9,880 | 多种流事件和终态交织，提交时机改动影响面大 |
| src/repository/server_sqlite.rs | 3,107 | authority 已完成，但 schema、校验和迁移逻辑应继续按关注点拆分 |

结构优化必须与协议行为修复分离。先用 fixture 锁定 wire，再移动代码；不以文件行数下降作为单独成功指标。

## 4. Antigravity

### 4.1 已有能力

目标在分析起点已实现 managed OAuth、项目/tier/quota、模型目录、Claude/Gemini/OpenAI 三 Surface 桥接、function tools 与 web search 共存、reasoning replay、session scope/rollover、schema/transport/Retry-After 合同和同账号 pre-commit 恢复。起点的 src/proxy/adapters.rs 会对搜索请求无条件切换固定 Gemini fallback；AG-N2 已把它收敛为请求级能力快照与受证 fallback。普通请求的 requestType=agent 因 AG-N6 缺真实证据而保持不变。

### 4.2 参考增量

| 参考提交 | 新信号 |
| --- | --- |
| CLIProxyAPI ef63d2e7、7fcbdf88 | Gemini web search、groundingMetadata、citation、Unicode offset 和流事件顺序 |
| CLIProxyAPI a9e92b81 | 请求级 model metadata/capability 保留 |
| CLIProxyAPI b681a1e0 | 中途 system/developer 保持时序并降级为 system-reminder |
| CLIProxyAPI 8c984672 | 孤立 function output 转为普通 user text，避免静默丢数据 |
| CLIProxyAPI fd3e6623 | 空 text part 不关闭仍活动的 Claude content block |
| Antigravity-Manager 734e2bde | requestType 根据 tools/tool history 动态设置 |
| Antigravity-Manager 9fd77989 | 发往 Gemini 前过滤 Claude billing metadata |

### 4.3 新增项

| ID | 状态 | 优先级 | 差距与目标 |
| --- | --- | --- | --- |
| AG-N1 | fixture_verified | P0 | 已建立 Gemini grounding 到 Responses、Chat、Claude 的 citation 映射，覆盖流/非流、Unicode、重复 chunk 与事件顺序 |
| AG-N2 | fixture_verified | P1 | 已按请求冻结 per-model capability 与 Account generation；未知能力使用受证 fallback，漂移发网前冲突 |
| AG-N3 | fixture_verified | P0 | 仅过滤 Gemini 目标的独立单行 billing metadata；多行正文、消息与参数保持 |
| AG-N4 | fixture_verified | P1 | 中途 system/developer 保序包装；孤立/错配 output 可逆降级，不伪造 pairing |
| AG-N5 | fixture_verified | P1 | 空 text part 与活动 block 生命周期已由 fixture 冻结 |
| AG-N6 | live_pending_no_change | P1 | 两个参考结论冲突且无真实 receipt；保持现有 requestType 行为 |

AG-N1 的验收矩阵必须至少包含：

- groundingChunks 中 web URI/title、支持索引缺失、重复来源、无效索引和多候选；
- ASCII、中文、emoji、组合字符的 offset；明确目标 Surface 使用 byte、Unicode scalar 还是 UTF-16 单位，不能靠 Rust 字节下标猜测；
- Responses annotation、Chat citation/annotation 和 Claude web search result 的语义等价，而非强行产出同一 JSON；
- 搜索 item、文本 delta、citation 和 terminal 的稳定顺序；citation 不得晚于 terminal；
- URL/title 只出现在下游协议，不写原文日志或 metrics label。

AG-N2 不允许继续以“看到 google_search 就固定改为 gemini-2.5-flash”作为长期策略。请求开始时解析 model capability，保存 capability revision、provider revision、runtime fingerprint 和账号身份代际；若请求期间 catalog 更新，只影响下一请求。能力未知时 fail closed 或保留明确的已验证 fallback，不能猜测新模型支持搜索。

AG-N3 采用最窄规则：只处理 system 区域中内容恰好为一个已知 metadata 行的独立文本块。多行 block、普通正文中的同名前缀、messages 内文本和 tool 参数必须原样保留。Anthropic → OpenAI instructions 与 Anthropic → Gemini 共用 matcher，但各自显式调用；禁止做全局字符串 replace。

AG-N4 的差分 fixture 至少包括首段 system、用户轮次后的 developer、连续多个 system、孤立 tool result、错配 ID 和正常成对工具轮次。只有目标当前输出确实丢时序/数据时才改转换；包装文本必须是稳定、可逆识别的本仓库格式，不能伪造 tool pairing。

AG-N6 必须分别验证纯文本、只带 tools、带历史 tool call/result、web search 和混合工具。CLIProxyAPI 与 Antigravity-Manager 结论冲突时，以本仓库真实账号 receipt 为准；没有 receipt 就保持当前行为和 live_pending。

### 4.4 不采纳

不采纳账号池 balance failover、跨项目选账号、模糊文本 429 分类、把上游错误改写成“友好回答”、固定常量派生 capsule 密钥，以及未经真实证据开放 compaction。

### 4.5 后续实施状态

`e5bfc34` 已把 reasoning/session replay lifecycle、结构化 limit/cooldown、Retry-After 和 credential-scoped transport orchestration 实际迁入 `src/proxy/providers/antigravity/`；`forwarder.rs` 只保留共享 attempt budget 与通用 dispatch，wire、terminal、usage、metrics key 和同绑定恢复边界不变。两条 rail 由 `scripts/smoke/antigravity-real.mjs` 分别核对 Account、Claude/Gemini Provider、Share、fresh catalog、generation scope 和当前 target commit；fixture 只能得到 `contract_verified/live_pending`，不能生成 `live_verified`。

`4ad2293` 完成 CORE-N2 的 Antigravity 切片：只对精确的 `antigravity_oauth` / `agy_oauth` binding 启用 sticky request budget，统一核算 raw/decoded/normalized body、reasoning replay cache/snapshot/stream accumulator 与 grounding/citation/web-search retained state。Share 和 pinned Provider test 均在发网前建立预算；重试共享同一预算，耗尽时稳定 503、取消上游且禁止 replay，reservation 跟随最终 `Bytes` owner 在最后一个 view drop 后释放。该切片本身不因 App 相同而启用 Claude OAuth 或 Gemini CLI；Claude OAuth 后续由自己的精确 CORE-N2 切片独立启用。

Antigravity reference delta 已保留原 schema v1 sources/capabilities，并追加 17 条不可变 v2 observation；`AG-OBS-0017` 将外部 replay 局部边界明确标为 differential，而非统一生命周期预算的直接证明。audit 会离线验证 observation ID、source digest、target contract/fixture 和 implementation commit 格式；`--check-sources` 仅可选复核冻结 Git object，不进入构建或运行时。当前没有真实凭据，`antigravity_oauth`、`agy_oauth`、AG-N6 和 compaction 继续保持 `live_pending`/runtime disabled。

## 5. Claude

### 5.1 已有能力

目标已有 Claude OAuth wire、direct beta passthrough、cache TTL、trailing usage、structured output、interleaved tools、helper request id、语义终态、取消传播和额度窗口持久化。通用 terminal guard 已能避免许多 post-commit replay；CL-N 系列重点不是重做 Claude executor，而是收窄 429 作用域。随后完成的 CORE-N2 切片已把精确 Claude OAuth 的 body、压缩 SSE 与 retained stream state 纳入统一 sticky budget。

### 5.2 参考增量

| 参考提交 | 新信号 |
| --- | --- |
| CLIProxyAPI 44eaef00 | overage-only 与 model-scope 限流，不应一律冷却整个账号 |
| CLIProxyAPI 7c32971b | 成功终态之后的下游断连不应反记为上游 stream failure |
| CLIProxyAPI 2bcebaa8 | tool pairing 修复和 standalone output |
| CLIProxyAPI 377c315f | billing fingerprint 锚定初始 turn，避免多轮漂移 |
| CLIProxyAPI 75ce6352 | CAQS v4 reasoning signature |
| CLIProxyAPI fc96a87f | organization-hashed credential identity |
| CLIProxyAPI 2e6b1d83 | thinking replay 的每 session/turn/block、进程总量、TTL 与 CAS 边界；只作为 retained state 应有界的差分信号 |

### 5.3 新增项

| ID | 状态 | 优先级 | 差距与目标 |
| --- | --- | --- | --- |
| CL-N1 | fixture_verified | P0 | 仅共享 5h/7d 窗口明确耗尽且 reset 合法时写 Account cooldown；其余保持 model/Fable/request scope |
| CL-N2 | fixture_verified | P1 | CAQS v4 作为 opaque signature 原样往返，不解析、不生成、不记录 |
| CL-N3 | fixture_verified | P1 | 初始 turn fingerprint 在 system migration、cache 与 retry rewrite 前冻结；未迁入 cloaking |
| CL-N4 | fixture_verified | P1 | standalone/错配 tool output 可逆降级；合法 message_stop 后立即完成并释放上游 body |

实施前，claude_fable_only_rejected 只把 5h/7d 明确 allowed 或 allowed_warning 视为共享窗口健康；classify_claude_rate_limit 会把 unified rejected、7d_oi rejected 的含糊组合提升到 Account。CL-N1 已按如下决策表收窄并冻结：

| 证据形状 | 允许的作用域 |
| --- | --- |
| 5h 或 7d 明确 rejected，且 reset 合法 | Account shared-window cooldown |
| overage/7d_oi rejected，5h/7d 明确健康 | Fable/overage 或精确 model scope |
| status 缺失但 utilization 明确小于 1.0 | 不得据此冷却 Account |
| unified rejected，但子窗口显示共享额度健康 | 不得覆盖更具体证据 |
| org_spend_cap_reached、disabled reason、representative claim | entitlement/organization 诊断或精确模型拒绝，不得默认 Account cooldown |
| header 缺失、冲突或无法解析 | 最窄的 exact-model/unknown-429 cooldown，不能扩大 |

reset、Retry-After 和 utilization 仍需保留上限与时间解析保护。解析器输出应包含 scope、reason、evidence completeness 和 until；日志只记低基数 reason，不记 header 原值。Account 状态只在当前 auth identity generation 仍匹配时写入。

CL-N2 只验证签名 wire 和跨 Surface 保真，不自造签名，不记录 opaque signature。CL-N3 不采纳参考项目的浏览器伪装或 credential cloaking；只研究初始 turn 作为 cache/fingerprint 输入是否能避免同一会话漂移。CL-N4 的“终态后断连”以已经观测到成功 terminal 为界，不得掩盖 terminal 前断连。

### 5.4 不采纳

不迁入 organization-hash 账号迁移、credential cloaking、浏览器指纹模拟或参考项目的多账号管理。除非厂商 wire 和本仓库身份模型共同要求，否则 Account ID 继续由本仓库明确绑定控制。

### 5.5 后续实施状态

`6b0a0fe` 已把 Claude quota header 观测、429 scope 应用、Fable/Account/model cooldown 和 transport replay-safe 决策迁入 `src/proxy/providers/claude/`；`forwarder.rs` 保留共享 attempt budget、dispatch、terminal 与 usage 编排。该切片只移动 Provider lifecycle 边界，不改变 wire、错误分类、固定 Provider/Account 绑定或 pre-commit 恢复预算。

`scripts/smoke/claude-real-receipt.mjs` 为 `oauth_inference`、`max_5x_plan`、`max_20x_plan`、`fable_5_1` 建立四个相互独立的私有 receipt gate，分别固定当前 target commit、Account generation、Provider binding、Share revision、模型与 plan evidence。fixture 最多产生 `contract_verified/live_pending`；真实 receipt 必须写在仓库外、权限为 `0600`，任一 operation 成功不能提升其他 operation。当前没有真实凭据，四项 receipt 均为 `null`，不得标记 `live_verified`。

`87fc0b0` 完成 CORE-N2 的 Claude 切片：只为精确的 `claude_oauth` Provider 启用 sticky request budget，普通 `claude`、`claude_auth` 与其他 Claude App Provider 不受影响。Share 与 pinned Provider test 在发网前核算 raw body；压缩请求继续合计 raw/decoded/normalized body。压缩 SSE 在聚合 wire body 时动态 reserve，解压上限取配置值与预算剩余值的较小者，decoded `Bytes` 由 owner reservation 保持到最后一个 view drop。流式路径在增长前预留并在处理后收缩，覆盖 Anthropic pending/open block/tool partial JSON、terminal detector、usage/error decoder、工具名 alias/buffer 与 stream transformer；耗尽后不进行 transport/body replay，HTTP 未提交时返回稳定 503，已 200 时发送同一错误码的终止帧。

Claude reference delta 已提升为 append-only schema v2：原 schema v1 `sources`、`localContracts`、`realAcceptance` 由 digest 固定，两个只读 source snapshot 保持不变，当前共有 13 个 source delta 和 15 条不可变 observation。`CL-OBS-0012` 明确拒绝 organization-hash credential identity；`CL-OBS-0015` 将参考 replay 的局部容量边界标为 differential，而不是统一 Claude OAuth 生命周期预算的直接证明。audit 始终从本仓库已提交 Git object 校验 target baseline/implementation tree 与 anchors，只有显式 `--check-sources` 才读取外部已提交对象。四个真实 operation 仍全部 `live_pending`。

## 6. Codex

### 6.1 已有能力

目标已有 Responses/Responses Lite、HTTP/SSE/WS、多轮 Turn-State 转发、绝对 first-event deadline、body/event 上限、WS pool 独占、WS→HTTP pre-commit fallback、语义终态和 unified attempt budget。参考的新能力不能被误写成“目标完全没有”。

### 6.2 参考增量

| 参考提交 | 新信号 |
| --- | --- |
| CLIProxyAPI e696ea47、f702bc1a | Turn-State 与 Responses Lite 保真 |
| CLIProxyAPI cb73cd99、6e307553 | 启动期 keepalive/空 announcement 缓冲与绝对时间上限 |
| CLIProxyAPI b5ba02c2 | 大 payload 写入期间避免 pong starvation |
| CLIProxyAPI 4311ae87 | search capability 必须是 per-model 显式能力 |
| codex2api dc47d131 | 只删除 input item 顶层 internal_chat_message_metadata_passthrough |
| codex2api 19ee8db4 | request-lifecycle memory budget |

### 6.3 新增项

| ID | 状态 | 优先级 | 差距与目标 |
| --- | --- | --- | --- |
| CX-N1 | fixture_verified | P0 | 空 startup announcement 仅在闭集且语义为空时为 Lifecycle；HTTP JSON/SSE/WS/Lite 共用分类器 |
| CX-N2 | fixture_verified | P0 | 只删 `input[*]` 顶层内部 metadata；content、arguments、嵌套同名字段与顺序保持 |
| CX-N3 | fixture_verified | P1 | 已拆单 reader/writer actor、有界队列与 32 KiB continuation；双向 ping/pong 和取消不被大上传饿死 |
| CX-N4 | fixture_verified | P2 | request-scoped sticky memory budget 已覆盖 HTTP/WS 全生命周期，耗尽稳定 503/error+close 且禁止 replay |

实施前，src/proxy/response_semantics.rs 的 classify_value 只把 response.created、response.in_progress 和 response.queued 判为 Lifecycle，其余非终态默认 Business，因此空 response.output_item.added、response.content_part.added 和 response.reasoning_summary_part.added 会过早提交。CX-N1 已用下述闭集语义替换该行为。

CX-N1 必须采用闭集且检查载荷是否语义为空：

- 已知 added announcement 只有在 item/part 不含文本、工具参数、server operation、错误或其他下游可见数据时才是 Lifecycle；
- 空 role/index/id/status 等启动外壳可缓存或透传，但不能触发 CommitGuard；
- 未知 item type、未知 part type、web/file/computer 等 server operation 一律视为 Business，不能为了恢复而延迟真实输出；
- 绝对 first-event deadline 继续从首次等待开始计算，keepalive/空 announcement 不重置；
- overload/error 若出现在首个真实业务输出前，仍可在同账号预算内恢复；之后必须原样终止。

CX-N2 的 mutation tests 应同时证明：

- input[0].internal_chat_message_metadata_passthrough 被删除；
- input[0].content 内同名字段保留；
- function arguments 字符串或对象内同名字段保留；
- input 之外的用户扩展字段不被递归清理；
- 重复执行幂等，且不改变 item 顺序、类型和 hash 之外的字段。

CX-N3 先测单个大 outbound frame、持续上传 tool arguments、服务端 ping、客户端 ping、取消和背压。只有看到 pong 超时或 control frame 延迟超过冻结阈值时，才实施单 writer ownership 与高优先 control queue；不得因参考项目有修复就重写当前 WS pool。

CX-N4 统一核算压缩前/解压后 body、transport pending、semantic bootstrap buffer、tool argument 累积、normalized event 和待发送队列。预算耗尽要产生稳定的 capacity/protocol 错误，释放内存并取消上游；不得 fallback 到另一个账号。预算值进入配置合同和审计，但 secrets 与内容不能进入指标。

### 6.4 不采纳

不采纳账号级静态 Turn-State 注入、跨请求共享未知状态、background preemption lane、跨账号 capacity routing，以及为了缓存而延迟未知业务事件。

CX-R1 明确拒绝从参考图片实现迁入商业计价、自动 driver-model fallback、账号池选号、轮换或跨账号恢复。`069f3ef` 把 Codex 429 scope、reset 解析和 capacity retry 决策收敛到 `src/proxy/providers/codex/`，保持原 wire、固定 Provider/Account 和共享总 attempt budget。私有 receipt harness 将 `gpt_image_2_5`、`gpt_image_2_5_flare`、`gpt_image_2_5_sunburst`、`ws_prewarm` 固定为四个独立 operation；前三项同时要求 generation/edit/Responses、usage/error/cooldown、capability、多副本、Cloudflare 与零 fallback/replay，WS 项要求 upstream acceptance、至少五个样本的 TTFB 收益、连接复用和严格 pre-commit WS→HTTP。当前无真实凭据，四份 receipt 均为 `null`，状态保持 `live_pending`。

## 7. Cursor

### 7.1 对比结论

OmniRoute 从旧冻结点到 `02c663cdd0e85`，以及第二轮从该点到 `443d66996d69`，均没有新的 Cursor wire、protobuf、auth 或 session 专项提交。目标已经具备 OAuth/API-key 双 rail、protobuf/open-sse、session/continuation、模型目录和自包含 fixtures，因此 CUR-N2 没有发现需要新增生产 wire 的 confirmed_gap；后续实施的 CORE-N2 是独立横切容量治理，不改变该结论。

OmniRoute 工作树有 22 项本地修改，全部排除在证据之外。后续只能把新的已提交 Cursor 变更纳入 reference delta；不能引用工作树文件、截图或本地运行结果。

### 7.2 新增项

| ID | 状态 | 优先级 | 工作与退出条件 |
| --- | --- | --- | --- |
| CUR-N1 | live_pending | P1 | OAuth 与 API-key rail 仍需分别产生本仓库 receipt；一条成功不得外推另一条 |
| CUR-N2 | reviewed_no_wire_delta | P2 | 已复核 OmniRoute@443d6699；14 个 committed changed path 均非 Cursor wire，六个 wire 对象无变化，22 项工作树修改排除，生产代码不变 |

CUR-N1 继续保持 Account 固定绑定。credential kind、endpoint、session identity 和 model catalog 必须写入脱敏 receipt 的结构字段；token、machine identity 原值和 prompt 不得落盘。

`8f72bb9` 已以 `src/proxy/providers/cursor/` 建立共享 forwarder 与既有 Cursor 协议实现之间的生命周期 facade，收敛 adapter、模型选择、native dispatch 和 h2 timeout mapping；binding、lease、Share、attempt、terminal、usage、protobuf 与 session 所有权不变。OAuth/API-key receipt 升为 schema v2/harness revision 2，分别绑定当前 target commit、Provider/runtime、Share、credential generation、精确 `*-fast` model、22 项检查、10 份 body hash、5 项测量、固定恢复决策与 decoy/secret scan；仓库外真实文件要求 `0600`。没有真实输入时两条 rail 仍为 `live_pending`。

`3e0f5ff` 完成 CORE-N2 的 Cursor 切片：只对精确 `cursor_oauth` / `cursor_apikey` binding 启用 sticky budget，并同时覆盖 Claude、Codex、Gemini Surface。最终 normalized body 在发网前计入；Agent plan/JSON、工具 schema、图片、protobuf、h2 write queue/parser、gzip expansion、decoded/pending frame、错误 body、SSE/JSON 聚合、semantic retry 与 completed-response replay clone 均共享同一请求预算。OAuth 401 和 semantic recovery 在耗尽后返回 `DeniedBudget`，不发起 replay。

parked session 会保留 request reservation；continuation 先向新请求预算预留 session、parser 与 pending frame，再释放旧预算，close、expiry 与失败 guard 均清理 retained state。四种已提交 SSE Surface 使用稳定 `tokenswitch_request_memory_exhausted` 终止码，usage 归类 `memory_capacity`，Provider outcome 归类 capacity shed。专项验证为 Cursor 304/304、request-memory 16/16、Clippy `-D warnings` 通过。

Cursor reference delta 已迁为 append-only schema v2：原 schema v1 的十个历史字段逐项由 digest 固定；两个明确排除 22 项工作树改动的 OmniRoute committed-object snapshot 分别冻结 `02c663cd` 与 `443d6699`，`CUR-N2-2026-09-28` review extension 固定其 14 个 committed changed path 和六个零变化 Cursor wire path。当前共有 8 条不可变 observation，完整映射 CUR-01～03、CUR-N1/N2、CORE-N1、CORE-N2、LIVE-N1。`CUR-OBS-0008` 只把参考的 16 MiB frame ceiling、rolling-buffer splice、5 分钟/100 session 与 close cleanup 作为“retained state 应有界”的差分信号；`evidenceExtensions` 记录 `CORE-N2-CURSOR=fixture_verified`。每条记录绑定 source commit/tree/path/symbol/digest 与本仓库 committed target baseline/implementation object；默认审计不读取外部仓库，只有显式 `--check-sources` 才复核冻结对象。

### 7.3 不采纳

不迁入 OmniRoute 的 Next.js/Electron/桌面数据库、运营 UI、多账号路由或未提交工作树能力。

## 8. Grok

### 8.1 对比结论

目标已有 reasoning replay、上游明确拒绝 opaque reasoning 后的同账号 pre-commit 恢复、root union adapter、Responses/Chat/Claude 三 Surface、usage 与 terminal 合同。grok2api@7f3f3d3c 新增低 visible token 和低 plaintext-ratio 时的质量重试，但该策略根据输出外观猜测失败，会把合法短答、纯工具调用、结构化输出和低文本推理误判为坏结果。

### 8.2 新增项

| ID | 状态 | 优先级 | 工作与退出条件 |
| --- | --- | --- | --- |
| GR-N1 | fixture_verified_observation_only | P3 | JSON/SSE/WS 已增加低基数质量形状指标；逐字节透传，不自动重试、轮换或改写 |
| GR-N2 | live_pending | P1 | 推理/媒体矩阵和 remote compaction 仍缺真实 receipt；无证据能力继续关闭 |
| CORE-N2 | fixture_verified | P2 | 精确 Grok OAuth 的 HTTP/SSE/WS/media 已纳入 sticky request-memory budget；耗尽稳定终止且不 replay、换号或记为普通网络故障 |

GR-N1 指标只能记录低基数 outcome kind、是否有 terminal/tool/visible text 和有界长度桶，不能记录 plaintext、reasoning 或比例对应的原文。如果未来厂商提供明确错误码或 receipt 证明某形状必然失败，也只能在同账号、pre-commit、总预算内 fail closed 或重试一次；不能换账号。

### 8.3 不采纳

明确不采纳 visible token 阈值、plaintext-ratio 阈值、内容关键词或“看起来不像回答”驱动的生产重试，也不采纳账号池和跨账号 balance failover。

`269850a` 已把 Grok replay scope 派生、snapshot ownership、CAS 清理/提交与 Provider/Account/Share generation fence 收敛到 `src/proxy/providers/grok/`；HTTP/WS wire、固定绑定、共享 attempt/10 秒预算、一次 pre-commit 明确拒绝恢复和零 post-commit replay 均未改变。LIVE-N1 同时新增 inference、media、remote_compaction 三个独立私有 receipt gate，绑定当前 target commit、Provider/runtime、Account auth/token generation、Share revision、签名用户、精确 model/session/turn、fresh catalog、checks/body hashes/measurements、恢复决策、decoy counters 与 secret scan；真实文件必须位于仓库外且为 `0600`。`grok-oauth-real.mjs` 仍是 `probe_only/live_pending`，当前三份 receipt 均为 `null`。

Grok reference delta 已迁为 append-only schema v2：`269850a` 中原 schema-v1 文件 SHA-256、target commit/tree、全部十个历史字段的 canonical/逐字段 digest 均被冻结；新增 grok2api 干净 snapshot、明确排除 6 项工作树修改的 sub2api snapshot，当前共有 11 条不可变 observation，完整映射 GR-01～05、GR-N1、CORE-N1、CORE-N2、LIVE-N1、GR-R1。每条记录绑定 source commit/tree/path/symbol/digest 与本仓库 committed target object；GR-R1 将启发式自动重试、账号池/轮换、商业复合路由/计价和 soft quota gate 固定为 reject，默认审计不读取外部仓库。

`2eca08a` 完成 CORE-N2 的 Grok 切片。grok2api 的 committed reasoning cache 只提供 4096 entry、30 分钟 TTL、scope key 与 LRU 淘汰信号，没有单 proof 字节上限或统一请求预算；本仓库因此独立把精确 `grok_oauth` binding 的 HTTP JSON/SSE、Responses WebSocket turn 与 media 全部接入 sticky budget。replay cache 在 proof clone 前 reserve，request parse/apply、capture、stream accumulator、retry payload 与 binding drift 重新准备共享同一预算；SSE completed-search state 固定容量并摘要超长 ID。

媒体路径在解压前建立预算，合计 raw/decoded/normalized body、multipart/base64 扩张、响应 wire/解压 body 和图片 JSON/SSE stream buffer。HTTP 未提交时返回稳定 503，已提交 SSE 发送同码 terminal，WS 发送 error 后 Close；容量耗尽取消当前上游，不再 reasoning recovery、WS→HTTP fallback、换 Account/Provider/rail，也不记为 `NetworkFailure`。完整 lib 在默认测试线程栈上 3153 passed/1 ignored；Grok 关键词 184/184、Clippy `-D warnings`、rustfmt 与 diff 检查通过。该结果仅支持 `CORE-N2-GROK=fixture_verified`，不改变 GR-N2 三个 operation 的 `receipt=null/live_pending`，remote compaction 仍为 runtime disabled。

## 9. Kiro

### 9.1 已有能力

目标已有 credential/profileArn region 推导、runtime/api region 规范化、模型目录 context window、Prompt Cache、usage 守恒、异步 SQLite 持久化、Claude Code builtin tool bridge 和同账号 401 恢复。kiro.rs@3219d1c 的 region 修复与目标现有实现等价；db3e912 的 context_window 也已由 catalog token limit → audited static → 200k default 的优先级覆盖，不重复实施。

### 9.2 参考增量

| 参考提交 | 新信号 |
| --- | --- |
| kiro.rs f413e7d | 上游返回裸 child name 时恢复 namespaced tool |
| kiro.rs 3194bb2 | 带 profileArn 的 usage 请求在特定拒绝后回退无 ARN |
| kiro.rs 0b8c7de、d62054f、13763b6 | Kiro-backed Responses Compact 的结构、缓存 usage 和测试修复 |

### 9.3 新增项

| ID | 状态 | 优先级 | 差距与目标 |
| --- | --- | --- | --- |
| KI-N1 | fixture_verified | P0 | 当前请求注册表按精确映射→完整名→唯一 child→普通名解析；歧义稳定失败关闭 |
| KI-N2 | fixture_verified | P1 | 仅带 ARN 的 403 或两个明确 400 形状允许同 host 去 ARN；其他错误不 fallback |
| KI-N3 | fixture_verified_fail_closed / live_pending | P0/P1 | Kiro/Amazon Q Compact 发网前稳定拒绝且 decoy 为零；启用仍需差分与真实 receipt |
| CORE-N2 | fixture_verified | P2 | 精确 Kiro/Amazon Q binding 的 canonical/wire、图片工作集、EventStream retained state 与下游 transform 纳入 sticky request-memory budget |

实施前 map_tool_name 只为 builtin rename 和超长名称保存 tool_name_map；若声明 mcp__repo__search 而 Kiro 回裸 search，original_tool_name 精确查找会丢 namespace。KI-N1 已把解析顺序固定为：

1. 精确匹配实际发给上游的名称映射；
2. 精确匹配原始完整声明名；
3. 从本请求声明集合计算 child name；只有候选恰好一个时恢复完整名；
4. 零候选保留经过验证的普通名，多个候选返回协议错误，不猜 namespace。

候选索引是 request-scoped，只含当前请求的工具声明，不跨 Account、Share、session 或请求缓存。覆盖 mcp__a__read 与 mcp__b__read 歧义、builtin 映射、超长 hash、同名普通工具、流式分块参数和三 Surface 输出。

实施前 fetch_usage_limits 除 401 外几乎任何错误都会从带 ARN 回退到无 ARN，再尝试 CodeWhisperer host，可能把 429、5xx、body decode 和网络故障伪装成成功。KI-N2 已冻结并实现以下精确 status/body 边界：

- 401/403 的身份语义分别处理，401 不重放到其他 host；
- 只有参考证据明确允许的 403 或特定 400 才去掉 profileArn；
- 429 保留 Retry-After/限流作用域，不 fallback；
- 5xx、超时、TLS、decode 和结构不合法直接返回原始分类；
- 是否允许 q host → CodeWhisperer host 必须单独有 auth kind/region 证据，且仍使用同一个 Account credential。

实施前 forward_claude_kiro 会接收 CodexResponsesCompact 并误走普通 Kiro inference。KI-N3 的 P0 已完成，P1 仍保持真实门禁：

- P0：在发网前识别 Kiro/Amazon Q + CodexResponsesCompact，返回稳定 unsupported/fail-closed 错误；增加 decoy upstream，证明零请求。
- P1：冻结请求 capsule、cache usage、terminal、错误、stream/non-stream 和 context limit 的差分 fixture；再用绑定账号取得真实 receipt。全部通过后才加入独立 compact executor，不能复用普通生成响应“看起来能用”就开放。

### 9.4 不采纳

不因参考项目支持就直接启用 remote compaction，不迁入 Redis/多副本 cache、账号 affinity 或调度；不扩大 profileArn fallback 来提高表面成功率。

`1124082` 已把 Kiro/Amazon Q 产品边界、canonical request/model/session、Account-bound catalog/region/request preparation、本地 CountTokens、keepalive、stream error 与 subscription throttle 收敛到 `src/proxy/providers/kiro/`；AWS EventStream/wire 转换仍由 `src/proxy/kiro.rs` 持有，Share/Account lease、usage、terminal、共享 attempt budget 与同账号 401 replay 仍由 forwarder 持有。LIVE-N1 同时新增 Builder ID、IdC、Social、API Key × `us-east-1`、`eu-central-1` 八个独立私有 receipt gate，分别绑定当前 target commit、Account auth/token generation、Claude/Codex Provider revision/runtime、Share revision、签名用户/session、exact model、两份 fresh catalog、checks/body hashes/measurements、恢复决策、decoy counters 与 secret scan；真实文件必须位于仓库外且为 `0600`。当前八份 receipt 均为 `null/live_pending`，receipt 不会自动开启 KI-N3 Compact 或 KI-05 shared cache。

`7526159` 完成 CORE-N2 的 Kiro 切片。精确 `kiro_oauth` / `amazon_q_oauth` binding 在 Claude Messages、Codex Chat Completions/Responses 的非流与流式路径共享一个 sticky request budget；raw/decoded body、canonical JSON、prepared request、序列化 wire、目标 headers、prompt-cache 临时状态、非流响应读取/解压/EventStream 聚合/转换，以及 decoder/frame、tool JSON、tool leak filter、SSE builder、usage parser 与 downstream transform 全部纳入核算。图片在 base64 decode 前预留 upper bound，并核算像素 decode、resize、RGB、JPEG 与重新 base64 的工作集。

同账号 401 replay 前后预算不重置；耗尽后未提交请求稳定返回 `503 / tokenswitch_request_memory_exhausted`，已提交 stream 发同码 terminal，usage 标为 `memory_capacity`，Provider outcome 为 capacity shed 而不是 `NetworkFailure`。专项验证为 Kiro 102/102、request-memory 21/21、Amazon Q 14/14，Clippy `--all-targets -D warnings` 通过。该结果不提升八路真实 receipt，也不启用 remote compaction 或 shared cache。

Kiro reference delta 已迁为 append-only schema v2：`1124082` 中原 schema-v1 文件 SHA-256、target commit/tree、全部十个历史字段的 canonical/逐字段 digest 均被冻结；新增干净的 `kiro.rs@be0c042` / tree `5e656c1` committed-object snapshot，以及 14 条不可变 observation，完整映射 KI-01～05、KI-N1～N3、CORE-N1/N2、LIVE-N1、KI-R1～R3。`KI-OBS-0014` 只把参考的 16 MiB frame/buffer ceiling 作为“retained state 应有界”的差分信号，不把它误写为统一生命周期预算、图片膨胀或下游 transform 的证明；`CORE-N2-KIRO=fixture_verified` 绑定本仓库 committed implementation object。每条记录绑定 source commit/tree/path/symbol/digest 与本仓库 committed target object；三条 reject 明确排除跨 Account/auth-kind/region/Provider 或宽 profile/host fallback、Redis/session-affinity/cache 路由，以及无独立执行器与真实证据的 remote-compaction 自动启用。默认审计不读取外部仓库，只有显式 `--check-sources` 才复核冻结对象。

## 10. Qoder

### 10.1 对比结论

TokenRouter 从 3488b4a9 到 7faf9469 的 Qoder/COSY 路径净变化仅是 qoder_gateway_handler.go 对全局错误 helper 签名的适配，没有新增 Qoder wire、auth、signing、model、quota 或 session 行为。目标继续以官方 Qoder CLI 自包含 oracle 为第一来源、TokenRouter 已提交状态为第二来源。

目标已有 Global OAuth、Global PAT、CN OAuth 三 rail、Device/refresh、站点化 machine identity、COSY signing/session、目录/effort/context capability、三 Surface、tools/reasoning/usage、严格 terminal+EOF、quota 和同账号 pre-commit 401。本轮没有新的生产 confirmed_gap。

### 10.2 新增项

| ID | 状态 | 优先级 | 工作与退出条件 |
| --- | --- | --- | --- |
| QD-N1 | live_pending | P1 | Global OAuth、Global PAT、CN OAuth 仍需分别产生 receipt；三条 rail 状态互不继承 |
| QD-N2 | reviewed_no_wire_delta | P2 | TokenRouter@7faf946 仅共享 error helper 签名适配；官方 CLI oracle 仍为第一来源，生产代码不变 |

三条 rail 的成功状态互不继承。升级 oracle 时必须用 mutation 证明 endpoint、header、body、signature、machine identity 任一单边漂移会红灯；禁止 fixture 与 Rust 同时“顺手修改”造成假绿。

CORE-N1 已将 exact Account binding、Share/用户/session conversation scope、live catalog model/payload preparation、generation fence 与 Qoder throttle 收敛到 `src/proxy/providers/qoder/`；codec/runtime primitive 仍分别位于 `proxy::qoder` / `proxy::qoder_runtime`，Share/Account lease、usage、terminal、共享 attempt budget 与同账号 pre-commit 401 replay 决策继续由 forwarder 持有。LIVE-N1 的三条 rail receipt 已升级为 schema v2，分别绑定 target commit/harness、Account auth/token generation、三个 Surface Provider revision/runtime digest、Share revision、site/rail、exact model、三份 fresh catalog snapshot 和六个 body hash。当前 harness 未观察 login/rotation、权威空目录与受控两段 401，所以真实 happy-path 仍只可标记 `partial_live_verified/live_pending`，fixture 仍为 `contract_verified/live_pending`。

`3485571` 完成 CORE-N2 的 Qoder 切片。精确 `qoder_cosy` binding 在 Global OAuth、Global PAT、CN OAuth 三条 rail 与 Claude、Codex、Gemini 三个 Surface 上共享同一 sticky request budget；同账号 pre-commit 401 recovery 前后不重置。预算覆盖 canonical JSON、runtime/catalog clone、prepared payload、COSY plain JSON 与三份编码工作副本、签名 preimage/headers、错误响应、SSE chunk、decoder buffer/canonical event、非流 text/reasoning/tool arguments 聚合，以及三个下游 bridge 的 retained state。最终响应和流 chunk 的 reservation 跟随 owner 生命周期释放。

容量耗尽统一返回 `503 / tokenswitch_request_memory_exhausted`，usage 标为 `memory_capacity`，Provider outcome 为 `CapacityShed`；不 replay、不 refresh、不记为 `NetworkFailure`，已提交流只输出一次脱敏 terminal。专项验证为 Qoder 74/74、request-memory 24/24，Clippy `--all-targets -D warnings` 通过。该切片不提升三条真实 rail receipt。

Qoder reference delta 已迁为 append-only schema v2：`2cc8a01` 中原 schema-v1 文件 SHA-256、target commit/tree、全部 11 个历史字段的 canonical/逐字段 digest 均被冻结；新增干净的 `TokenRouter@7faf946` / tree `b205061c` committed-object snapshot，以及 11 条不可变 observation，完整映射 QD-01～03、QD-N1/N2、CORE-N1/N2、LIVE-N1、QD-R1～R3。`QD-OBS-0011` 只把参考的 4 MiB 控制面读取上限、显式 SSE line ceiling 与非流事件 retained array 作为“retained state 应有界”的差分信号；参考默认 line ceiling 为 500 MiB，并不证明统一 sticky request budget、COSY 编码膨胀、下游 transform 或容量分类。`CORE-N2-QODER=fixture_verified` 绑定本仓库 committed implementation object。每条记录绑定 source commit/tree/path/symbol/digest 与本仓库 committed target object；三条 reject 明确排除账号池/轮换/affinity 与跨 Account/rail/site/Provider fallback、商业计费/Key/渠道/维护调度/多租户后台，以及外仓运行时依赖、fixture/参考成功冒充 live 和缺唯一 terminal + EOF 仍成功。默认审计不读取外部仓库，只有显式 `--check-sources` 才复核冻结对象。

### 10.3 不采纳

不纳入 TokenRouter 的商业计费、Key 管理、渠道配置、账号维护调度和多租户管理后台。

## 11. CodeBuddy

### 11.1 已有能力

目标已实现 Intl/CN 固定站点、cookie-bound OAuth、flow jar/lease/TTL、site + uid + enterpriseId 身份闭合、rotation-safe refresh、约 24h session refresh、12153 needs-relogin、配置目录、三 Surface、tools/usage、严格 terminal+EOF、quota 白名单和同账号 pre-commit 401。旧 CB-01～CB-03 的空 message、空 delta、tools/tool_choice 归一已经 fixture_verified，本轮不重复实现。

### 11.2 参考增量

| 参考提交 | 新信号 |
| --- | --- |
| cli2api cdc80d6 | 中断工具轮次修复，关联业务码 11148 |
| cli2api a9ae393 | namespace tools、reasoning-only 与 Responses reasoning 合并 |
| cli2api 6ac6f83 | deepseek-v4.1-flash 顶层 reasoning 字段 |
| cli2api d361559、eef5b2c | 精确 native model ID，停止错误 alias rewrite |
| cli2api 76c4dab | stream cancellation 专项覆盖 |

### 11.3 新增项

| ID | 状态 | 优先级 | 差距与目标 |
| --- | --- | --- | --- |
| CB-N1 | fixture_verified | P0 | 完整轮次原样保留；中断/孤立/重复/错配/截断历史修复 11148，不伪造 result |
| CB-N2 | fixture_verified | P0 | reasoning 先规范化后过滤；Responses reasoning/message/function call 合并为同一 turn |
| CB-N3 | fixture_verified_existing_shared_bridge | P1 | Claude、Chat、Responses 声明/call/result 闭环通过；不采用裸 child fallback |
| CB-N4 | live_pending_runtime_disabled | P1 | 缺 CN 目录/receipt；`deepseek-v4.1-flash` 不进入 reviewed allowlist，不泛化专属字段 |
| CB-N5 | fixture_verified_existing_shared_guard | P1 | 截断、重复/后置 terminal、marker 前后取消通过；未增加 Provider 私有 guard |

实施前 build_codebuddy_payload 在把 reasoning_content 改名为 reasoning 之前先执行 messages.retain(codebuddy_message_is_semantic)，而 predicate 不识别 reasoning 字段，因此 content 为空但含 reasoning_content 的 assistant 会被删除。CB-N2 已改为先 canonicalize reasoning，再做语义判断；reasoning-only、tool-call-only 和 tool-result 视为有效，真正全空 message 仍按旧 CB-01 规则清理。

CB-N1 已按以下边界冻结“完整工具轮次”：

- 保留 ID 唯一、assistant call 与后续 result 完整配对的轮次；
- 对历史中断 call、缺 result、孤立 result、重复 ID、截断 arguments 和跨 turn 错配分别冻结 11148 fixture；
- repair 只能丢弃或降级不可发送的历史片段，不能编造成功 result、修改用户 tool output，或把当前正在生成的 partial call 当历史清理；
- repair 后重新验证 tool name、ID 和顺序，并保持普通消息不变；
- Chat、Responses 和 Claude 输入先归一为逻辑 turn，再执行一次 repair，避免三个适配器各有不同规则。

CB-N3 对 namespace 的验收与 KI-N1 不同：它验证 CodeBuddy 自身是否保留完整声明名以及返回形状，不自动套用 Kiro 的裸 child fallback。共享 transform 已覆盖 namespace 往返、超长稳定 hash、built-in 冲突和用户普通双下划线名称；CodeBuddy 专项 fixture 再覆盖三 Surface 进入上游前的声明/call/result 闭环。

CB-N4 在没有 CN 绑定账号 receipt 或冻结 vendor catalog 前，不把 deepseek-v4.1-flash 加入公开 capability。证据成立后也只对精确 native ID 设置模型专属字段；reasoning_summary=auto、verbosity=high 和 context window 不得泛化到所有 CodeBuddy 模型，且不得把 deepseek-v4.1-flash 重写为 deep-model 或其他 alias。

CB-N5 继续使用统一取消 token、CommitGuard 和 terminal 逻辑。专项测试已覆盖终态前截断、`[DONE]` 后无 EOF 和 marker 前后取消，结论为“通用实现已覆盖”，未复制 cli2api 的语言/框架特定代码。

CORE-N1 已新增 `src/proxy/providers/codebuddy/` facade，收拢精确 Account binding、canonical/model、站点目录 capability、payload preparation 与 generation fence；共享 forwarder 的 lease、usage、terminal、attempt budget 和一次 401 replay 决策保持不变。LIVE-N1 将 Intl/CN 拆为两份独立 schema-v2 私有 receipt：每份绑定 target commit/harness、Account 两代际、三 Surface Provider revision/runtime digest、Share revision/binding digest、exact model、三份 fresh `codebuddy_live_model_catalog` snapshot 与六个 body hash。fixture 只允许 `contract_verified/live_pending`；当前无真实 receipt，两站仍为 `null/live_pending`，也不自动开放 CB-N4、企业或多模态。

`573dc47` 完成 CORE-N2 的 CodeBuddy 切片。精确 `codebuddy_oauth` binding 在 Intl/CN 两站与 Claude、Codex、Gemini 三个 Surface 上共享一个 sticky request budget，同账号 pre-commit 401 refresh/replay 前后不重置。预算覆盖 canonical JSON、runtime/catalog、prepared payload、JSON wire、请求 ID、目标 headers、错误 body/解析工作集、SSE transport chunk/rolling buffer/event parse/canonical `Bytes` owner、非流 content/reasoning/tool-call 聚合与最终 `Value`，以及三个下游 bridge 的 retained state；reservation 跟随最终响应/chunk owner 生命周期释放。

容量耗尽统一返回 `503 / tokenswitch_request_memory_exhausted`，usage 标为 `memory_capacity`，Provider outcome 为 `CapacityShed`；不 replay、不 refresh、不记为 `NetworkFailure`，已提交流只输出一次脱敏 terminal。分发边界堆化 `forward_codebuddy` future，使默认 Tokio 测试线程栈无需额外 `RUST_MIN_STACK`。专项验证为 CodeBuddy 66/66、request-memory 26/26、memory-exhaustion 15/15，Clippy `--all-targets -D warnings` 通过；该切片不提升 Intl/CN 两站真实 receipt。

CodeBuddy reference delta 已迁为 append-only schema v2：`d81056c` 中原 schema-v1 文件 SHA-256、target commit/tree、全部 11 个历史字段的 canonical/逐字段 digest 均被冻结；新增 `cli2api@624874a` / tree `c2f02a3` committed-object snapshot，明确排除参考工作树的 `proxy.html`、`proxy.md`，以及 15 条不可变 observation，完整映射 CB-01～04、CB-N1～N5、CORE-N1/N2、LIVE-N1、CB-R1～R3。`CB-OBS-0015` 只把参考的 1/16 MiB body 读取上限、16 MiB SSE 单行 ceiling 与非流 retained aggregation 作为“读取、单行和聚合状态应有界”的差分信号；它不证明统一 sticky lifecycle budget、payload/header 副本、下游 transform、容量分类或恢复语义。`CORE-N2-CODEBUDDY=fixture_verified` 绑定本仓库 committed implementation object。每条记录绑定 source path/symbol/digest 与本仓库 committed target object；三条 reject 明确排除账号调度和跨边界 fallback、运营/商业控制面，以及未验证能力、外仓运行时依赖、伪 live 和缺唯一 terminal + EOF 仍成功。默认 audit 不读取外部仓库，只有显式 `--check-sources` 才复核冻结对象。

### 11.4 不采纳

不迁入每日签到、企业运营、domain fallback、账号池、prompt rewrite、未验证的企业/图像/视频能力，亦不通过隐藏 11148 原因来制造成功。

## 12. 横切增强

### 12.1 CORE-N1：渐进拆分巨型热路径

状态：completed；优先级：P2。Antigravity、Claude、Codex、Cursor、Grok、Kiro、Qoder、CodeBuddy 八个 Provider 切片均已完成，并分别在独立提交中先锁 golden、再迁移 orchestration、最后切调用点。CodeBuddy facade 持有精确 Account binding、canonical/model、站点目录 capability、payload preparation 与 generation fence；共享 forwarder 继续持有 lease、usage、terminal、attempt budget 和 401 replay 决策。这里关闭的是可维护性和审查边界，不改变 execution wire。

建议目标结构：

~~~text
src/proxy/providers/
  antigravity/
  claude/
  codex/
  cursor/
  grok/
  kiro/
  qoder/
  codebuddy/

src/proxy/execution/
  context.rs
  recovery.rs
  terminal.rs
  transport.rs
  memory.rs
  usage.rs
~~~

拆分采用“锁 golden → 纯移动 → 切一个调用点 → 删除旧分支”的顺序。每个 PR 只移动一个 Provider 或一个通用关注点，wire、错误类别、attempt 数、usage 和 metrics key 必须不变。Provider 方言、endpoint、特有 retry classifier 留在 Provider 模块；共享层不能再造一个巨型 enum switch。

state.rs 保留 ServerStateInner 作为跨域门面，逐步把 Account lifecycle、Provider runtime snapshot、Share mutation、Usage、cache/session 和 background scheduler 实现下沉。不得暴露内部锁或数据库连接给 proxy，也不得绕过现有域方法。

`4237756` 已把 Share/Account 请求并发准入、RAII guard、负载快照和容量错误下沉到 `src/state/in_flight.rs`，保持 `crate::state` 的公共类型路径不变；`a0ec1ea` 随后把周期备份、升级状态、审计上传、Router 心跳、公网 IP、Share 重试、quota/native token refresh 等循环下沉到 `src/state/background.rs`。`ServerStateInner` 仍是跨域门面，子模块没有直接持有数据库连接，也没有新增对存储锁的 `.write().await`，原锁顺序、持久化方法、调度间隔、重试和 wire 均未改变。

### 12.2 CORE-N2：统一请求生命周期内存预算

状态：completed；优先级：P2。CX-N4 已以 `src/proxy/request_memory.rs` 落地 Codex HTTP/WS 请求生命周期预算，Antigravity 随后完成两条精确 Provider rail 的 HTTP 切片，Claude 完成精确 `claude_oauth` 的 body/压缩 SSE/retained stream-state 切片，Cursor 再完成双 rail、三 Surface 及 parked-session transfer 切片，Grok 完成精确 `grok_oauth` 的 HTTP/SSE/WS/media 切片，Kiro 完成精确 `kiro_oauth` / `amazon_q_oauth` 的 canonical/wire、图片与 EventStream retained-state 切片，Qoder 完成三 rail、三 Surface 的 canonical/COSY/decoder/transform 切片，CodeBuddy 最后完成 Intl/CN、三 Surface 的 canonical/wire/header/decoder/aggregator/transform 切片。八类 Provider 的 CORE-N2 均已完成本地 `fixture_verified`，真实 receipt 状态不随之提升。

预算对象绑定 request，不绑定 Account 全局静态值；至少核算：

- inbound raw/compressed 与解压后的 body；
- schema 和 canonical request 的有界膨胀；
- SSE/WS transport pending 与单 event；
- semantic bootstrap、replay snapshot 和 tool argument accumulator；
- normalized output 与 downstream backpressure queue；
- compaction/citation 等 Provider 专属临时结构。

每次 reserve/release 必须可审计，错误路径、取消和 fallback 后归零。超限错误是稳定、脱敏的本请求失败；不能通过切账号、切 Provider 或无限落盘绕过。指标只记录 budget class、阶段和大小桶。

### 12.3 EVID-N1：reference delta v2

状态：completed；优先级：P2。Antigravity 已用不可变 observation digest 固定 13 个 source delta、17 条处置记录及其本地测试映射；Claude 已固定 legacy v1 字段、13 个 source delta、两个 source snapshot、15 条处置记录；Codex 已固定六个 legacy v1 字段摘要、9 个 source delta、两个干净 source snapshot、13 条处置记录与 committed target object 映射；Cursor 已固定全部十个 legacy v1 字段摘要、一个明确排除 22 项工作树改动的 source snapshot、8 条处置记录及 committed target object 映射；Grok 已固定原 schema-v1 文件及十字段摘要、两个 source snapshot、11 条处置记录与 GR-R1 reject 边界；Kiro 已固定原 schema-v1 文件及十字段摘要、一个干净 source snapshot、14 条处置记录与 KI-R1～R3 reject 边界；Qoder 已固定原 schema-v1 文件及 11 字段摘要、一个干净 source snapshot、11 条处置记录与 QD-R1～R3 reject 边界；CodeBuddy 已固定原 schema-v1 文件及 11 字段摘要、一个明确排除两个未跟踪文件的 source snapshot、15 条处置记录与 CB-R1～R3 reject 边界。八类资产均为 append-only schema v2。

现有八个 assets/contract/*-reference-delta.json 已冻结上一轮证据。新一轮不得覆盖旧 source commit 后假装历史从未存在；应扩展为 append-only observation 或新 revision，至少记录：

- provider family、reference repo、commit、提交态 tree/hash；
- target baseline、观察日期、相关路径/符号；
- disposition：adopt、differential、live gate、reject；
- 对应 N 系列 ID、fixture ID、实现 commit 或拒绝理由；
- 外部工作树是否干净，以及只读 HEAD 的声明；
- 不含秘密的 source digest。

audit 必须验证 commit 格式、ID 唯一、目标文件存在、历史 observation 不被静默改写、每个 adopted gap 有测试映射。外部仓库不可成为 audit 运行时依赖；对象可选复核失败不能让本仓库离线构建失效。

### 12.4 LIVE-N1：统一真实验收队列

状态：live_pending；优先级：P1。本轮没有真实凭据输入，以下 rail 均未被 fixture 或参考项目结果错误提升。

待关闭的 rail：

- Antigravity：antigravity_oauth、agy_oauth、requestType 差分、可选 compaction；
- Claude：`oauth_inference`、`max_5x_plan`、`max_20x_plan`、`fable_5_1` 四个独立 operation；
- Codex：`gpt_image_2_5`、`gpt_image_2_5_flare`、`gpt_image_2_5_sunburst`、`ws_prewarm` 四个独立 operation；
- Cursor：OAuth、API-key；
- Grok：推理/媒体矩阵、remote compaction；
- Kiro：auth kind × region、可选 compact、多副本能力；
- Qoder：Global OAuth、Global PAT、CN OAuth；
- CodeBuddy：Intl、CN；企业和多模态仍不外推。

receipt 最少包含 provider/rail/site、目标 commit、harness revision、UTC 时间、model、Surface、stream 标记、请求形状标签、HTTP/协议终态、usage presence、refresh/retry/cooldown 决策、Provider/Account generation 和脱敏 body hash。禁止保存 Authorization、Cookie、token、opaque reasoning、prompt、图片、完整错误体、邮箱/uid 原值。

每条 rail 独立从 live_pending 升级；一条成功不能提升同 Provider 的另一站点、credential kind、模型或 operation。真实输入缺失时 readiness 应明确 blocked_inputs，而不是改写为成功。

### 12.5 已完成存储能力的维护边界

SQLite authority、迁移、备份和回滚不再列为新阶段。后续协议增强若增加持久状态，必须：

- 使用现有 repository transaction/generation CAS；
- 更新 schema/migration/backup manifest/rollback export 和故障注入；
- 默认 shadow 安全策略不回退；
- 不恢复 JSON 双写或请求路径同步整表写；
- 不手改 docs/provider/coverage.md。

`7f2c531` 已将固定 schema、加密 legacy payload 投影/秘密校验和 WAL envelope/checksum 校验分别下沉到 `src/repository/server_sqlite/{schema,payload,wal}.rs`。主 repository 继续独占 authority 状态机、transactional writer、backup/restore 和连接策略；SQLite contract audit 会分别验证主模块声明及三个权威子模块的锚点，避免拆分后靠文本拼接形成假绿。

## 13. 分阶段路线图

### Phase 0：冻结增量证据和失败形状

状态：本轮完成。八类推荐参考均固定提交态来源；有修改的工作树只读取 Git object；adopt/differential/live gate/reject 已映射到本地合同与测试。

| 顺序 | 工作 | 退出条件 |
| --- | --- | --- |
| 0.1 | 为全部 N 项建立 source commit/path/target symbol 映射 | 每项可追溯，not_adopted 也记录理由 |
| 0.2 | 新增最小自包含 fixture 与 differential harness case | 不在测试时读取外部仓库；预期缺口在当前 HEAD 确实红灯 |
| 0.3 | 冻结现有 wire/terminal/attempt/usage golden | 后续能区分有意修复与横向回归 |
| 0.4 | 建立 secret scanner 和 decoy upstream | fixture/差分产物无秘密；fail-closed case 证明零发网 |

若 fixture 在当前 HEAD 已经通过，应把项目从 confirmed_gap 降为“已有覆盖/仅补测试”，不得为了匹配参考代码形状修改实现。

### Phase 1：P0 协议与作用域修复

状态：本轮完成。下列顺序保留为实现审计记录；每项均有自包含 fixture，未引入跨账号/Provider/rail/site 恢复。

推荐切片顺序：

1. KI-N3 P0：Kiro Compact 明确发网前拒绝。
2. CX-N2：精确 metadata 清理。
3. CL-N1：Claude rate-limit scope 决策表。
4. CX-N1：Codex 启动 announcement 与 CommitGuard。
5. AG-N3：Gemini 目标 billing metadata 精确过滤。
6. CB-N2：reasoning-only 与逻辑 turn。
7. CB-N1：工具轮次 repair/11148。
8. KI-N1：唯一裸 namespaced tool 恢复。
9. AG-N1：grounding/citation 三 Surface 映射。

每个切片采用“失败 fixture → 最小生产修复 → mutation/property/stream 测试 → reference delta observation”的独立提交。不得把 CORE-N1 重构混入这些行为修复。

Phase 1 总退出条件：

- 所有 P0 fixture 由红转绿；
- 固定 Provider/Account/rail/generation 不变量无回归；
- 首个真实业务输出前后恢复边界可证明；
- tool、citation、reasoning、usage 无静默丢失或伪造；
- Kiro Compact 未获证据前零发网；
- 现有八类 golden 除批准差异外字节级或语义级稳定。

### Phase 2：P1 差分、能力与真实验收

状态：离线可判定项已完成；所有需要真实凭据的条目仍为 `live_pending`，没有用 mock 或参考项目结果替代本仓库 receipt。

| 组 | 工作 |
| --- | --- |
| Antigravity | AG-N2、AG-N4、AG-N5、AG-N6 |
| Claude | CL-N2、CL-N3、CL-N4 |
| Codex | CX-N3 |
| Cursor | CUR-N1 |
| Grok | GR-N2 |
| Kiro | KI-N2、KI-N3 P1 |
| Qoder | QD-N1 |
| CodeBuddy | CB-N3、CB-N4、CB-N5 |
| 横切 | LIVE-N1 |

Phase 2 只对差分红灯或真实 receipt 已证明的能力修改生产代码。没有凭据的项目继续保留 live_pending/runtime disabled；不得用参考仓库 live log 或 mock 代替本仓库 receipt。

### Phase 3：P2 架构、内存和证据

状态：本地可实施项完成。CX-N4/CORE-N2、CORE-N1 与 EVID-N1 的八类 Provider 切片、Qoder 与 CodeBuddy LIVE-N1 gate、CUR-N2、QD-N2，以及独立的 `state.rs` / `server_sqlite.rs` 纯结构拆分均已完成；只剩不能靠离线输入关闭的 LIVE-N1 真实验收。

1. 先完成 CX-N4 的 request memory budget 并抽取 CORE-N2；Codex、Antigravity、Claude、Cursor、Grok、Kiro、Qoder、CodeBuddy 八个切片均已完成。
2. 按 Provider 分批实施 CORE-N1；八类 Provider 已全部完成。
3. 实施 EVID-N1 append-only reference delta v2。
4. 执行 CUR-N2、QD-N2 的周期复核。
5. 对 state.rs 和 server_sqlite.rs 做纯结构拆分，不重新设计 authority；已由 `7f2c531`、`4237756`、`a0ec1ea` 完成。

Phase 3 的本地退出条件已满足：依赖方向、锁顺序、wire golden、故障测试和存储 audit 全部通过；结论来自行为与审计门禁，而不是文件行数下降。LIVE-N1 仍按独立真实输入继续排队，不因 Phase 3 本地关闭而提升。

### Phase 4：P3 观察项

状态：GR-N1 已按 observation-only 完成；没有增加自动质量重试。

只实施 GR-N1 的脱敏诊断与经数据证明的低收益优化。任何自动质量重试都需要厂商明确错误信号、真实 receipt、同账号 pre-commit 约束和误报评估，否则保持 not_adopted。

## 14. 测试与发布门禁

### 14.1 通用命令

实现 PR 按风险至少执行：

~~~bash
cargo fmt --check
cargo check
cargo test
node scripts/audit/audit-server-provider-contract.mjs
node scripts/audit/audit-provider-coverage.mjs --check
node scripts/audit/audit-ui-provider-matrix.mjs --check
node scripts/audit/audit-docs-index.mjs
scripts/static-checks.sh
scripts/smoke/smoke-local.sh
RUN_TESTS=0 RUN_REAL=0 scripts/release-readiness.sh
~~~

本轮包含生产代码、合同与审计修改，已运行完整门禁；以后只改本文档时才可缩减为 Markdown/diff 与 docs index，后续代码实施仍必须运行与风险相称的完整门禁。

### 14.2 本轮最终验证快照

| 门禁 | 2026-09-19 结果 | 判定 |
| --- | --- | --- |
| `RUST_MIN_STACK=67108864 cargo test --no-fail-fast` | lib 3181 passed/1 ignored；API contract 124 passed；两个独立 integration 各 1 passed；0 failed | 通过 |
| Phase 3 结构专项 | 默认线程栈 `state::tests` 179 passed；SQLite 19 passed；in-flight 关键词 7 passed；Router selection 22 passed | 通过；authority、锁、后台恢复与固定绑定无回归 |
| `scripts/static-checks.sh` | rustfmt、Clippy、JSON/Node/Shell、Provider/产品边界/依赖方向/文档审计全部通过；Provider audit 142 tests、smoke 13 tests、Web 41 files/213 tests 通过 | 通过 |
| 八类 reference delta `--check-sources` | Antigravity、Claude、Codex、Cursor、Grok、Kiro、Qoder、CodeBuddy 均按冻结 Git object 通过 | 通过；不构成 live receipt |
| `scripts/smoke/smoke-local.sh` | health、Web fallback、setup、密码/API Token 登录、Provider/Share 创建通过 | 通过 |
| `RUN_TESTS=0 RUN_REAL=0 scripts/release-readiness.sh` | `failures=0`，但因主动跳过内置测试产生 1 个 internal blocker；缺 8 个真实环境输入且 deployment 未测，共 9 个 blocker | `decision=blocked` / `blocked_inputs`，符合预期 |
| `git diff --check`、docs index | 无 whitespace 错误；文档索引完整 | 通过 |
| Antigravity 后续专项 | 67 个 Rust 关键词测试通过；13 个 Node 验收/环境门禁测试通过；13 个 source delta、17 条 v2 observation audit 通过 | CORE-N2 `fixture_verified`；两条 rail 仍为 `live_pending` |
| Claude 后续专项 | 249 个 Rust Claude 关键词测试通过；12 个 Node receipt gate 测试通过；13 个 source delta、15 条 v2 observation 默认及 `--check-sources` audit 通过 | CORE-N2 `fixture_verified`；四个 operation 仍为 `live_pending` |
| Codex 后续专项 | 399 个 Rust Codex 关键词测试及新增 steering/reported-model 专项通过；12 个 Node receipt gate 与 7 个付费探针安全测试通过；18 个 source delta、22 条 v2 observation 默认及 `--check-sources` audit 通过 | CX-N5～CX-N12 为 `fixture_verified`；五个真实 operation 仍为 `live_pending` |
| Cursor 后续专项 | 304 个 Rust Cursor 关键词测试、16 个 request-memory 关键词测试通过；Clippy `-D warnings` 通过；7 个顶层 Node receipt gate/21 个断言保持通过；10 个 legacy 字段摘要、1 个 dirty-worktree-excluded snapshot、8 条 v2 observation 默认及 `--check-sources` audit 通过 | CORE-N2 `fixture_verified`；OAuth/API-key 两条 rail 仍为 `live_pending` |
| Grok 后续专项 | 184 个 Rust Grok 关键词测试通过；6 个顶层 Node receipt gate/11 个断言通过；10 个 legacy 字段摘要、2 个 committed-object snapshot、11 条 v2 observation 的默认与 `--check-sources` audit 均通过 | CORE-N2 `fixture_verified`；inference/media/remote_compaction 三个 operation 仍为 `live_pending` |
| Kiro 后续专项 | 102 个 Rust Kiro 关键词测试、21 个 request-memory 测试、14 个 Amazon Q 测试通过；5 个顶层 Node receipt gate 覆盖八个 scope；10 个 legacy 字段摘要、1 个干净 committed-object snapshot、14 条 v2 observation、`CORE-N2-KIRO` 与 3 条 reject 边界的默认及 `--check-sources` audit 均通过 | CORE-N2 `fixture_verified`；八个 auth-kind × region receipt、remote compaction 与 shared cache 仍为 `live_pending`/disabled |
| Qoder 后续专项 | 74 个 Rust Qoder 关键词测试、24 个 request-memory 关键词测试通过；9 个 Node oracle mutation 与 7 个三 rail loopback harness fixture 通过；11 条 v2 observation、`CORE-N2-QODER`、默认审计及 TokenRouter committed-object `--check-sources` 通过 | CORE-N2 `fixture_verified`；Global OAuth、Global PAT、CN OAuth 仍各自为 `live_pending` |
| CodeBuddy 后续专项 | 66 个 Rust CodeBuddy 关键词测试、26 个 request-memory 与 15 个 memory-exhaustion 关键词测试通过；6 个双站 receipt fixture 与 11 个环境门禁测试保持通过；11 个 legacy 字段摘要、1 个 dirty-worktree-excluded snapshot、15 条 v2 observation、`CORE-N2-CODEBUDDY` 与 3 条 reject 边界的默认及 `--check-sources` audit 均通过 | CORE-N2 `fixture_verified`；Intl/CN 两站 receipt 与 CB-N4 仍为 `live_pending`/disabled |

正式全套测试使用仓库 release gate 规定的 64 MiB `RUST_MIN_STACK`；Phase 3 结构专项另在默认测试线程栈运行。离线 readiness 中的 `local-contracts-unverified` 仅表示该命令显式设置了 `RUN_TESTS=0`，不能覆盖上表已独立完成的全量测试；同样也不能消除真实凭据与部署 blocker。本轮按约束没有运行 UI 自动化或部署测试，也没有任何 rail 因 fixture、参考项目结果或本地 smoke 被提升为 `live_verified`。

### 14.3 专项测试矩阵

| 范围 | 必测内容 |
| --- | --- |
| Grounding/citation | Unicode offset、重复/缺失 chunk、三 Surface、流/非流、事件顺序、terminal |
| Rate-limit scope | header 缺失/冲突、utilization、overage、model、org reason、reset/Retry-After、generation CAS |
| Responses semantics | 空 announcement、未知 item/part、server operation、overload 前后、HTTP/SSE/WS/Lite |
| Metadata sanitizer | 顶层命中、嵌套同名字段、arguments、幂等、mutation |
| Tool repair/namespace | 完整/中断/孤立/重复/歧义、超长名、分块参数、三 Surface |
| Kiro fallback | 精确 400/401/403/429/5xx、timeout/TLS/decode、host、region、auth kind |
| Cancellation | terminal 前后断连、下游取消、上游取消、资源释放、无错误 outcome 反记 |
| Memory budget | 每阶段 reserve/release、压缩膨胀、fallback、取消、背压、并发隔离 |
| Live receipt | rail/site/model/operation 独立，secret scan，通过与 blocked_inputs 都可审计 |

### 14.4 差分判定纪律

- 比较协议语义，不要求不同 Surface 产生相同 JSON。
- 参考实现与厂商证据冲突时，以厂商证据和本仓库真实 receipt 为高优先级。
- 两个成熟参考互相冲突时保持当前安全行为，直到 live receipt 判定。
- 差分绿灯只补测试和 evidence，不做无意义代码同构。
- 差分红灯后只修该失败形状，并用 decoy/mutation 防止规则扩大。

### 14.5 发布阻断条件

出现以下任一情况不得提升 capability 或 live 状态：

- 需要真实凭据却只有 fixture/mock；
- retry 能越过 Account、Provider、rail 或身份代际；
- post-commit 仍可能透明 replay；
- 新 sanitizer 递归删除用户内容；
- tool/citation/reasoning 被静默丢弃或伪造；
- compact/新模型在无专属合同下走普通生成；
- receipt 或日志含秘密；
- registry、生成 coverage、UI matrix 和生产入口不一致。

## 15. 证据索引

### 15.1 目标代码锚点

| 主题 | 目标路径/符号 |
| --- | --- |
| Antigravity requestType/search model | src/proxy/adapters.rs 的 Antigravity request builder |
| billing metadata 与 Gemini system | src/proxy/transforms.rs 的 strip_leading_anthropic_billing_header、anthropic_system_to_gemini |
| tool turn 清理 | src/proxy/transforms.rs 的 drop_incomplete_anthropic_tool_turns |
| Claude quota/429 | src/proxy/claude_quota_headers.rs、src/proxy/forwarder.rs 的 classify_claude_rate_limit |
| Codex 提交语义 | src/proxy/response_semantics.rs 的 classify_value |
| WS/transport 恢复 | src/proxy/execution、src/proxy/forwarder.rs |
| Kiro namespaced tool | src/proxy/kiro.rs 的 map_tool_name/original_tool_name、src/proxy/kiro/tool_bridge.rs |
| Kiro usage fallback | src/clients/oauth/kiro_device.rs 的 fetch_usage_limits |
| Kiro Compact 路由 | src/proxy/forwarder.rs 的 forward_claude_kiro |
| CodeBuddy payload | src/proxy/codebuddy_runtime.rs 的 build_codebuddy_payload、codebuddy_message_is_semantic |
| SQLite authority | src/repository/server_sqlite.rs、docs/architecture/storage.md |

### 15.2 外部增量提交

Antigravity：

- CLIProxyAPI ef63d2e7、7fcbdf88：web search、grounding 与 citation。
- CLIProxyAPI a9e92b81：request model metadata。
- CLIProxyAPI b681a1e0、8c984672、fd3e6623：中途 system、孤立 output、空 text block。
- Antigravity-Manager 734e2bde、9fd77989：动态 requestType 与 billing metadata。

Claude：

- CLIProxyAPI 44eaef00：model/overage scope。
- CLIProxyAPI 7c32971b、2bcebaa8：terminal-after-disconnect 与 tool pairing。
- CLIProxyAPI 377c315f、75ce6352、fc96a87f：fingerprint、CAQS v4、organization identity。
- CLIProxyAPI 2e6b1d83：Claude-compatible thinking replay 的 session/turn/block/进程容量、TTL 与 CAS 边界；只作为 CORE-N2 差分信号。

Codex：

- CLIProxyAPI e696ea47、f702bc1a：Turn-State、Responses Lite。
- CLIProxyAPI cb73cd99、6e307553、b5ba02c2：bootstrap buffering 与 WS pong starvation。
- CLIProxyAPI 4311ae87：per-model search capability。
- codex2api dc47d131、19ee8db4：精确 metadata stripping 与 request memory budget。

Cursor：

- OmniRoute@02c663cdd0e85 提交态；CUR-N2 复核无新增 wire，工作树修改不作证据。既有 16 MiB frame ceiling、rolling-buffer splice、parked session TTL/数量/close cleanup 只作为 CORE-N2 retained-state 差分信号，不证明统一 budget 或 gzip expansion。

Grok：

- grok2api@906b9493b099d：reasoning cache 的 4096 entry、30 分钟 TTL、scope key 与 LRU 淘汰只作为 CORE-N2 retained-state 差分信号；它不证明单 proof 字节上限或统一 request budget。
- grok2api@7f3f3d3c：visible/plaintext-ratio 质量重试，仅作不采纳评估。
- sub2api@ab99d56e9626e 提交态；工作树修改不作证据。

Kiro：

- kiro.rs 3219d1c、db3e912：region 与 context_window，目标已有等价实现。
- kiro.rs f413e7d、3194bb2：裸 namespaced tool 与 profileArn fallback。
- kiro.rs 0b8c7de、d62054f、13763b6：remote compaction。
- kiro.rs@be0c042：16 MiB EventStream frame 与 rolling-buffer ceiling 只作为 CORE-N2 retained-state 差分信号；不证明统一 request budget、图片膨胀或下游 transform。

Qoder：

- TokenRouter@7faf9469bc695 的 qoder_gateway_handler.go 增量；无专项 wire 变化。
- 同一 committed object 的 qoder/client.go、qoder_gateway_service.go 与 gateway_service.go：4 MiB 控制面响应读取、500 MiB 默认 SSE line ceiling 和非流事件数组只作为 CORE-N2 retained-state 差分信号，不证明统一预算。
- 本仓库 assets/contract/qoder-cli-oracle.json 继续是高于兼容参考的第一来源。

CodeBuddy：

- cli2api cdc80d6：中断工具轮次/11148。
- cli2api a9ae393：namespace/reasoning。
- cli2api 6ac6f83、d361559、eef5b2c：deepseek-v4.1-flash。
- cli2api 76c4dab：stream cancellation。
- cli2api@624874a 的 workbuddy/client.go 与 sse.go：1/16 MiB body 读取上限、16 MiB SSE 单行 ceiling 和非流 content/reasoning/tool-call retained aggregation 只作为 CORE-N2 差分信号，不证明统一 sticky 生命周期预算、payload/header 副本、下游 transform、容量分类或 401 恢复语义。

## 16. 完成定义

本增强计划完成需要同时满足：

1. 所有 P0 confirmed_gap 都有来源、当前失败 fixture、最小修复和回归测试；若初始 fixture 已绿，记录降级结论而不强改。
2. CL-N1 不再把 overage/model/含糊 429 污染为 Account cooldown，且 generation fence、reset 上限和同账号边界不退化。
3. CX-N1 只有已知且语义为空的 announcement 不提交；未知业务事件仍立即提交，四种 transport 行为一致。
4. AG-N1 在三 Surface、流/非流和 Unicode 上守恒 grounding/citation；AG-N3 不误删普通 system 文本。
5. KI-N1 对唯一裸 child 可恢复、歧义 fail closed；KI-N3 在未获真实证据前对 Compact 零发网。
6. CB-N1/CB-N2 不再因中断轮次或 reasoning-only 丢失触发已冻结失败，同时不伪造工具结果。
7. differential_first 项都有“已有覆盖、实施修复或继续 live gate”的明确结论，不无限悬置。
8. 每条 live rail 独立验收；无真实输入的能力继续诚实标记 live_pending/runtime disabled。
9. Provider/Share/Account 固定绑定、pre-commit 恢复、总预算和秘密保护均无回归。
10. SQLite authority、迁移、备份与回滚保持既有实现，不被重复建设或退回 JSON 双写。
11. registry、合同源、生成 coverage、UI matrix、PROTOCOL_EVIDENCE 和 reference delta 一致；docs/provider/coverage.md 未被手改。
12. 外部仓库没有进入构建、测试、CI、发布或运行时依赖。

当前判定：第 1～7、9～12 项已在本地范围内满足；第 8 项仍按 LIVE-N1 保持 `live_pending`，因为没有提供真实凭据、Router/Share 环境和部署输入。八类 Provider 已全部完成 CORE-N1、CORE-N2 与 EVID-N1，Phase 3 的 state/SQLite 纯结构拆分也已通过完整本地门禁。因此可以关闭首轮静态差分、P0/P1 离线实施、八类 Provider lifecycle/request-memory 拆分、证据迁移及本地架构切片；完整计划仍不能标记为全部完成，唯一剩余类别是必须由真实环境输入逐 rail 关闭的 LIVE-N1。

## 17. 第二轮增量审计（2026-09-28）

本节是对第 0～16 节的追加审计，不回写、覆盖或重新解释首轮已经冻结的实现状态。第二轮目标基线为 `tokenswitch-client@6b9b838`；外部参考只读取 Git 提交对象，不把外部工作树、测试目录或运行时代码引入本仓库。首轮的 `fixture_verified`、`live_pending` 和 reject 结论全部继续有效。除明确带“实施更新”的项目外，下文新增 N 编号仍处于计划阶段，不能倒推为已经实现。

### 17.1 参考冻结点与审计完整性

| 类别 | 推荐参考 | 第二轮冻结 HEAD | 工作树与读取方式 | 相对首轮结论 |
| --- | --- | --- | --- | --- |
| Antigravity | CLIProxyAPI、Antigravity-Manager | `acdace936fa7d`、`0269f045f4e35` | 均按 committed object 读取 | CLIProxyAPI 有新的请求转换缺陷修复；Manager 的签名位置和 daily endpoint 差异仍需真实差分 |
| Claude | CLIProxyAPI | `acdace936fa7d` | committed object | 新增相邻文本/citation 与非法工具名处理证据 |
| Codex | CLIProxyAPI、codex2api | `acdace936fa7d`、`9368ed82e039` | committed object | 新增 schema、nested cache hint、私有事件、reasoning、metadata、model 观测和 WS 证据 |
| Cursor | OmniRoute | `443d66996d69` | 工作树有本地修改；全部排除，只读取 HEAD | 提交态只有依赖/流时序工具变化，没有 Cursor Provider wire 增量 |
| Grok | grok2api、sub2api | `5e5ad75556b6`、`ab99d56e9626` | grok2api committed object；sub2api 工作树修改全部排除 | grok2api 新增 Build 1.0.40 与 catalog-driven capability；sub2api 无新提交 |
| Kiro | kiro.rs | `be0c04219d9d` | committed object | 与首轮冻结点相同，无新增提交 |
| Qoder | TokenRouter | `6d676f1d100e` | 当前 HEAD 的 AGENTS 要求使用 `project-doc` skill；本环境不可用，且工作树非净，因此未读取该 HEAD 的业务文件 | 保留首轮 `7faf9469bc695` 冻结证据；第二轮最新 HEAD 明确标记 `unreviewed_skill_gate`，不能写成 no-wire |
| CodeBuddy | cli2api | `34c91b899aa2` | 两个未跟踪文件 `proxy.html`、`proxy.md` 排除；只读取 committed object | 新增 cache usage、incomplete terminal、malformed arguments、namespace/custom-tool 证据 |

这里的“无新增 wire”只表示两个冻结点之间没有发现 Provider 请求/响应协议行为变化，不表示真实账号已验收。Qoder 的限制也不是推测性“无变化”：最新 HEAD 尚未完成合规读取，必须在 `project-doc` 可用后单独补审。

### 17.2 第二轮执行结论

第二轮共确认 15 个静态缺口；另有 3 个正式编号的先差分或真实验收项（CX-N11、CX-N12、GR-N4），以及 1 组未编号的 Antigravity Manager 差异对比。最紧急的不是增加新 Provider，而是防止 reasoning/citation/tool 语义丢失、未知 tool choice 权限放宽、Codex 私有事件泄漏以及 CodeBuddy cache usage 丢账。

| 优先级 | 新项目 | 当前状态 | 主要风险 |
| --- | --- | --- | --- |
| P0 | AG-N7～N11 | `fixture_verified`（`aeeaf1a`） | reasoning 可见性、工具结果邻接/`$ref`、tool choice 与 ID 映射已在本地闭环；两条 live rail 未提升 |
| P0/P1 | CL-N5、CL-N6 | `fixture_verified`（`7794033`） | 相邻 text/citation 与非法工具名可逆 alias 已闭环；真实 Claude OAuth operation 未提升 |
| P0 | CX-N5～N7、CX-N9 | `fixture_verified`（`f890774`） | schema/item 精确清理与私有事件闭集已闭环；真实 rail 未提升 |
| P0 | CB-N6 | `fixture_verified`（`4f8c937`） | cache usage 已在双站、三 Surface、流/非流闭环；真实站点状态未提升 |
| P1 | CX-N8、CX-N10 | `fixture_verified`（`f890774`） | 真实 reasoning 复用与本地 reported-model 诊断已闭环；不改变路由/计费 |
| P1 | GR-N3 | `fixture_verified`（`a0f567a`） | exact-scope 目录能力与 HTTP/WS 运行时闭环已完成；真实 entitlement 未提升 |
| P1 | CX-N11、CX-N12 | `fixture_verified_after_red_differential`（`f890774`） | 红灯后完成有界 steering writer 与 strict response schema 窄修复 |
| P1 | GR-N4 | `live_pending_no_wire_change` | Grok 客户身份/header 缺固定账号真实证据 |
| 复核 | Cursor、Kiro、sub2api | `reviewed_no_wire_delta` | 不制造无意义生产改动，只刷新冻结证据 |
| 受阻 | Qoder 最新 HEAD | `unreviewed_skill_gate` | 缺参考仓库要求的 skill；不得用猜测补结论 |

音频、视频、文件输入、Gemini Interactions、客户端指纹/attestation、商业定价、账号池和跨身份 fallback 均不因参考项目出现而进入本轮实现范围。

### 17.3 Antigravity 增量差异

目标已有 grounding/citation、模型能力快照、固定 Account/rail、reasoning replay 和完整的请求内存边界，但第二轮参考修复暴露了五个更窄的转换问题。

| ID | 参考证据 | 目标差异 | 计划与验收 |
| --- | --- | --- | --- |
| AG-N7 | CLIProxyAPI `6dea3dfa` 的 `enableAntigravityResponsesThinkingSummary` | Responses 的 `reasoning.summary` / `generate_summary` 没有穿过 Responses→Anthropic→Gemini 链；只要 effort 开启，目标可能仍发 `includeThoughts=true`，显式 `summary:none/null` 也无法关闭可见 thought | 冻结 effort-only、auto/detailed、none、null、无 reasoning 五组 fixture；把“是否推理”和“是否展示 summary”分开解析。显式关闭必须得到 `includeThoughts=false`，未指定且 effort 开启时才采用受证默认；不得把 summary 文本写日志 |
| AG-N8 | CLIProxyAPI `3de5709d` 的 `SplitGeminiFunctionResponseTurns` | 混合 `tool_result + text/reminder/media` 当前会落在同一个 Gemini user content 中，不能保证 functionResponse 紧邻产生它的 model functionCall | 只在紧随含 functionCall 的 model turn 的连续 user run 内拆分和重排：先合并匹配的 functionResponse，再保留原 text/reminder 顺序；覆盖并行结果、跨多条 user message、thinking signature、错配/孤立结果，绝不伪造 pairing |
| AG-N9 | CLIProxyAPI `5af6cd75` 的 `ContainsJSONRef` / `SetGeminiFunctionResponseResult` | function response 内递归出现字符串 `$ref` 时仍作为结构化对象发送，Gemini/Vertex 可能把它解释为媒体引用并以 400 拒绝 | 仅在 Gemini functionResponse 的 result/response 边界递归检测 `$ref`，命中后把完整结果作为 opaque JSON 字符串置于 `response.result`；普通用户 JSON、tool arguments、schema declaration 不受影响，并受既有深度/字节预算约束 |
| AG-N10 | CLIProxyAPI `49eec664` 的 fail-closed tool-choice mapping | 未知字符串/对象类型或缺失名称会被省略，等价于把调用方限制静默放宽为 auto | 未知类型、空 named choice、清洗后冲突必须稳定 400；若兼容路径不能返回错误，最宽也只能显式 `none`，不得变成 auto。`none/auto/required/named` 与 parallel 标志分别做 mutation fixture |
| AG-N11 | CLIProxyAPI `580df95a` 的请求级 ID 清洗和 collision map | Antigravity 的 call/result ID 没有完整的请求级 raw↔wire canonical map；非法字符清洗后可能碰撞，`call573` 与 `call_573` 兼容形态也缺少受控 lookup | 建立仅存活于单请求的映射：合法 ID 原样保留，非法 ID 稳定清洗，碰撞加确定性后缀，response 始终按 raw ID 取回结果；兼容 lookup 只在唯一候选时生效，歧义 fail closed。禁止全局缓存或跨请求复用 |

AG-N7～N11 都先以目标当前输出生成红灯 fixture，再做最小 Provider/转换层修复。Antigravity-Manager 的签名字段位置、daily quota endpoint 和请求身份差异仍列为 differential/live gate；没有两条 OAuth rail 各自的新鲜 receipt 时，不改变现有 rail 或 capability 状态。参考中的音频、视频、文件和 Interactions 支持也不直接采纳，因为本产品尚无对应的 Provider 合同和真实验收范围。

实施更新（2026-09-28）：AG-N7～N11 已在 `aeeaf1a61e20d8e55c0569c67894fb31dfd54feb` 完成。新增 Provider-local 最终 wire 归一化，覆盖 Responses summary 可见性、混合 tool result 邻接、递归 `$ref` opaque 编码、source/native Gemini tool choice 拒绝、工具名碰撞以及请求级 raw↔wire tool-call ID 映射；reasoning replay 补回签名调用后会再次执行同一归一化。Antigravity 关键词测试 69/69、全量 Rust（64 MiB 正式测试栈）、Clippy、reference-delta 默认/`--check-sources` 与静态 Provider/coverage/docs 审计均通过。证据追加为 `AG-OBS-0018`～`AG-OBS-0022`，五项状态均为 `fixture_verified`；两条 OAuth rail、AG-N6 与 compaction 继续 `live_pending`/disabled。

### 17.4 Claude 增量差异

| ID | 参考证据 | 目标差异 | 计划与验收 |
| --- | --- | --- | --- |
| CL-N5 | CLIProxyAPI `781a203b` | Anthropic→Responses 的流式与非流式转换会把相邻 text block 当成独立 content part；每个 block 调用 citation 映射时 base 都从 0 开始，合并后的文本与 annotation offset 不一致 | 相邻 text block 共用一个 assistant message/output item，并以累计 Unicode scalar 长度推进 citation base；thinking、tool、server tool 或 refusal 才切断合并。覆盖跨 chunk、重复 cited text、组合字符、emoji、无 citation 和中途 tool block |
| CL-N6 | CLIProxyAPI `75b854eb`；目标 `normalize_claude_oauth_tool_names` | 目标已具备稳定 alias 和响应恢复，但只有 `TOKENSWITCH_CLAUDE_CUSTOM_TOOL_ALIAS=1` 才为普通自定义工具启用；默认路径仍可能把不符合 `^[A-Za-z0-9_-]{1,64}$` 的名称发往 Claude OAuth | 对“确实非法”的自定义工具名默认自动 alias；已经合法的名称逐字节保留，内建/server tool 不改。声明、tool_choice、历史 tool_use/tool_reference、流式和非流式响应共用请求级 map；case-insensitive/截断碰撞 fail closed。保留 incident rollback，但不再要求正常用户主动开 flag |

CL-N5 只修改 Responses 输出组织与 offset，不把不同语义 block 粘在一起。CL-N6 不迁入参考项目的 credential cloaking、浏览器伪装或指纹逻辑；Opus 5.5 / Claude Code 2.1.280 已由既有提交覆盖，本轮不得重复实施。

实施更新（2026-09-28）：CL-N5～CL-N6 已在 `77940334fda6291706d3807d0d3cdcb49c767d65` 完成。流式和非流式 Anthropic→Responses 现在按语义边界聚合相邻 text block，citation 以 Unicode scalar 累计且每个新 block 从其自身文本起点搜索；重复 cited text、组合字符、emoji、无 citation 与中途 tool/reasoning 边界均有 fixture。Claude OAuth 默认只 alias 真正非法的普通 custom/MCP 名称，合法名称逐字节保留，server tool 不改；declaration、choice、history、JSON/SSE 回映共享请求级 map，大小写和 wire alias 碰撞 fail closed，并保留 `disabled` 事故回滚。Claude 关键词测试 270/270、Anthropic 关键词测试 131/131、Clippy、wire profile、reference-delta 默认/`--check-sources` 审计均通过；证据追加为 `CL-OBS-0016`～`CL-OBS-0017`，两项均为 `fixture_verified`，五个真实 operation 与非法 MCP live acceptance 仍为 `live_pending`。

整体 review 追加修复（2026-09-28）：`05d498cf7bbcf1d4e1e67fd1f422c09bf9e8a456` 修复了 response alias 回映递归进入工具参数的问题。`input`、`arguments`、`args` 与 Gemini `functionResponse/function_response` 以下现在保持 opaque；只有协议定义的 call-name 位置可以回映，参数里伪装成 `function.name`、`functionCall.name` 或嵌套 call 的 decoy 保持原值，JSON 与分片 SSE 均有回归。该结论冻结为 `CLAUDE-R2-FINAL-2026-09-28`，不新增能力、不改变固定绑定，也不提升任何真实 operation。

### 17.5 Codex 增量差异

| ID | 参考证据 | 目标差异 | 计划与验收 |
| --- | --- | --- | --- |
| CX-N5 | CLIProxyAPI `320100ec` | `has_incompatible_codex_unicode_escape` 只识别活动 `\p{}` / `\P{}`，不识别严格校验器拒绝的 octal NUL `\0` | 在 schema-aware 节点内识别活动 `\0`（含奇偶反斜线和 JSON 解码后的形态）并只删除该 `pattern`；合法 `\x00`、普通 regex 及 default/enum/description 内同名字段保持，归一化须幂等 |
| CX-N6 | CLIProxyAPI `3662d153` | Codex OAuth sanitizer 没有移除 `prompt_cache_breakpoint`；item 顶层、message `content[]` 和 function output `output[]` 都会原样发网 | 只在 `input[*]` 顶层及其协议 content/output part 删除精确字段；字符串 output、文本、顺序、arguments 内同名 JSON 和其他嵌套用户数据原样保留 |
| CX-N7 | CLIProxyAPI `dd013f9e` | Responses 同格式流存在原样/数据帧透传分支，未知 `responsesapi.*`、`codex.rate_limits` 或私有 `codex.*` 事件可能下泄 | 在统一 SSE framing 边界同时检查 declared event 与 payload `type`：总是过滤 `responsesapi.*` 和 `codex.rate_limits`；普通客户端只允许公开 Responses 闭集，明确识别的原生 Codex 客户端也只放行必要 metadata allowlist；error/terminal 不得误吞 |
| CX-N8 | CLIProxyAPI `40cc6489` | Responses→Chat 只把真实 reasoning 附到第一个工具轮；同一逻辑 turn 的后续连续 tool call 没有新 reasoning 时不会复用最近一次真实 reasoning | 请求内维护“最近真实 reasoning”，连续工具轮复用，遇到新 reasoning 更新，遇到 user/system 边界清空；无历史 reasoning 时保持缺省，明确禁止参考实现中的 `[reasoning unavailable]` 伪造文本 |
| CX-N9 | CLIProxyAPI `3b2882b7` | `sanitize_codex_oauth_request_body` 目前只删 item 顶层 `internal_chat_message_metadata_passthrough`，未删同层 `author`、`recipient` | 扩展为精确 item-level 三字段清理；content 内普通同名键、arguments 字符串/对象和顶层非 input 数据不删。覆盖 Responses、Compact、WS→HTTP fallback，并保持幂等 |
| CX-N10 | CLIProxyAPI `25f40d8c`、codex2api `dbfd3f89` | usage 记录的是选择后/实际发送的 `actual_model`，没有从 JSON 响应或 stream terminal 观察上游真实 model，静默换模不可见 | 增加有界 response-model observer，分别记录 requested/sent/reported model 与来源；仅告警和审计，不改变响应、计费或路由，不触发 retry/fallback；缺字段保持 unknown，不猜测 |
| CX-N11 | CLIProxyAPI `42c9680e` | 目标 WS 已能转发 steering，但当前一次 upstream write 未完成时会拒绝新的 downstream data；是否在真实 Codex 并发上传中造成拒绝尚无本地证据 | `differential_first`：用受控 WS fixture 并发发送碎片化 tool input、steering、ping/pong 与 cancel，量化当前拒绝/延迟；只有红灯才拆成全双工 reader/writer actor，队列继续有界且 control frame 优先 |
| CX-N12 | codex2api `288a28cb` | 工具 schema 有保守归一化，但 `/text/format/schema` 未走等价处理；strict response schema 中“有 required、无本层 properties”的节点可能带 orphan key | `differential_first`：冻结 composition branch、纯 object、`$ref/$dynamicRef` 三形状。只在真实差分红灯后复用 schema-aware 算法：组合分支按可见字段裁剪、无字段来源的 object 删除 required、外部引用保持；禁止递归删除未知用户字段 |

以下 Codex 变化不形成新实现项：service tier/routing hint 已由现有 policy 覆盖；WebSocket upstream relay 和 SSE event boundary 已有等价保护。WS prewarm 仍是独立 `live_pending`，第二轮静态审计不能把它提升为已支持。codex2api `e15cd28d` 删除 client harness scaffolding 会重写用户文本，标记 `not_adopted`；Windows attestation、浏览器/客户端指纹和未获真实证据的身份模拟也不复制。

实施更新（2026-09-28）：CX-N5～CX-N12 已在 `f8907742b163b239a981cddcc3962410f0712677` 完成。schema sanitizer 识别活动 octal NUL 并保持非 schema decoy；Responses、Compact、WS 与 WS→HTTP fallback 共用精确 item/part metadata 清理。SSE 以 declared event + payload type 双重闭集过滤，连续工具轮只复用真实 reasoning。JSON/SSE/WS 的上游自报 model 以有界、终态优先方式写入本地 UsageLog/Web API，不覆盖 `actual_model`，不参与路由、计费、retry/fallback，也不进入 Router Share usage payload。

CX-N11 与 CX-N12 的差分 fixture 均先复现红灯后再窄修复：WS writer 使用容量 8 的有界队列，大写入期间只接收精确顶层 `response.steer`，queue full 与伪装/第二 create/坏帧 fail closed，Ping/Pong 和取消保持响应；两个 text-format schema 入口会裁剪 composition orphan required，纯 object 无字段来源时删除 required，`$ref/$dynamicRef` 保持 opaque。Codex 关键词测试 399 项及新增 steering/reported-model 专项、Clippy、API contract、reference-delta 默认与 `--check-sources` 审计均通过；证据追加为 `CX-OBS-0014`～`CX-OBS-0022`，八项均为 `fixture_verified`。GPT Image 2.5、WS prewarm、Astra entitlement 等五个真实 operation 继续 `receipt=null/live_pending`。

整体 review 追加修复（2026-09-28）：`26eb389e5b0c8457f64bb70f60614ff5b1c1a140` 关闭两处保守性缺口。CX-N7 对同时缺少 SSE `event:` 和 payload `type` 的 JSON 数据帧默认过滤，`[DONE]` 与 keepalive 仍由 transport 层处理；CX-N12 在 `allOf/anyOf/oneOf/then/else` 的任意嵌套分支含 `$ref/$dynamicRef` 时保留当前节点 `required`，避免把引用提供的字段误判成 orphan。两项均有聚焦 fixture，冻结为 `CODEX-R2-FINAL-2026-09-28`；五个真实 operation 状态不变。

### 17.6 Cursor 增量复核

OmniRoute 从首轮 `02c663cdd0e85` 到 `443d66996d69` 的 committed delta 只涉及依赖和共享 stream-timing 工具，没有发现 Cursor OAuth/API-key 请求头、protobuf/gzip、Agent plan、模型目录、工具桥或 terminal wire 的变化。其工作树内 Codex 相关修改全部排除，不可作为 Cursor 证据。

第二轮状态为 `reviewed_no_wire_delta`：不新增 CUR-N 实现项，不重写现有 executor。CUR-N1 的 OAuth/API-key 两条真实 rail、既有 request-memory 和 parked-session 合同继续按首轮状态验收。

证据更新（2026-09-28）：`assets/contract/cursor-reference-delta.json` 已追加 `omniroute-2026-09-28` snapshot 与 `CUR-N2-2026-09-28` immutable review extension。默认 audit 与 `--check-sources` 均确认 14 个 committed path inventory 精确、六个 Cursor wire path 零变化；22 项工作树内容全部排除。该更新只冻结 `reviewed_no_wire_delta`，没有生产代码提交，也没有提升 OAuth/API-key 两条 `live_pending` rail。

### 17.7 Grok 增量差异

| ID | 参考证据 | 目标差异 | 计划与验收 |
| --- | --- | --- | --- |
| GR-N3 | grok2api `9dda42ae` | `GrokModelCatalog` 只保存 model ID；目录里的 reasoning menu/default、`supports_reasoning_effort`、context window、max completion 和 backend search 被丢弃。运行时 `grok_model_supports_reasoning_effort` 仍是静态前缀表，不含 Grok 4.7、minimal/max 的目录约束 | 新增 `GrokModelCapability`，与现有 `GrokModelCatalogScope` 一起按 App+Provider revision/runtime+Account+auth/token generation 原子替换；reasoning 只接受当前精确 snapshot 公布的有序菜单，explicit zero/empty/unknown 分开处理。stale catalog 可展示但不得扩大运行时权限；成功空目录权威替换。不要复制参考的 process-global profile map |
| GR-N4 | grok2api `9dda42ae` | 参考使用 Build `1.0.40` 并派生 `x-grok-conv-group-id`；目标默认身份仍为 `grok-shell/0.2.111`，只发 `x-grok-conv-id`，但两个版本谱系是否可直接替换没有真实证据 | `differential_first/live_only`：先用同一固定 Account 分别验证 catalog 与 inference 的 accepted identity/header。只有明确 version-rejected signal 或 fresh receipt 才更新 reviewed 常量；group id 若启用，按已 namespace 的 root session 做稳定 UUIDv5，不能暴露原始用户/session，也不能跨 Share/Account 合并 |

GR-N3 的 capability 只影响模型展示、请求校验和受证 upstream control，不把 catalog context window 当成本地内存预算，也不自动开启搜索/compaction。参考项目把 Grok 4.7 暂按 4.6 定价是作者推断，缺 xAI 权威价格，因此明确 `not_adopted`。sub2api 在首轮冻结点之后无提交，工作树内容继续排除。

实施更新（2026-09-28）：GR-N3 已在 `a0f567a60d6285cbd9d1e6b4b8396ee95582be3c` 完成。model ID 与 `GrokModelCapability` 在同一个 exact-scope snapshot 中原子替换；parser 保留已知 effort 的上游顺序并去重，default 必须属于菜单，显式 false/zero 与缺失值分开。成功空目录权威清除旧能力，stale 只可展示；HTTP、WebSocket 和 WS→HTTP fallback 只读取当前 App、Provider ID/revision/runtime、Account、auth/token generation 的 fresh capability。API manifest v2 展示 reasoning/context/max/search，但不自动开启搜索、compaction 或改变本地内存预算，也未复制 process-global profile map。

证据更新追加 `grok2api-2026-09-28` snapshot、两个 committed source delta、`GR-OBS-0012`～`GR-OBS-0013` 和 `GR-N3/GR-N4` evidence extension。Grok 关键词回归 224 项、Clippy、默认 audit 与 `--check-sources` 均通过。GR-N3 达到 `fixture_verified`；GR-N4 明确保持 `live_pending`，继续使用 `0.2.111` 且不发送 `x-grok-conv-group-id`，直到同一固定 Account 的 catalog/inference fresh receipt 或明确 version-rejected signal 齐备。

### 17.8 Kiro 增量复核

kiro.rs 的第二轮 HEAD 仍是 `be0c04219d9d`，与首轮冻结点一致。没有新的 committed wire 可比较，因此状态为 `reviewed_no_wire_delta`。KI-N3 的 remote compaction、auth-kind × region receipt 和 KI-05 shared cache 继续保持 `live_pending`/disabled；“参考仓库没变化”不能替代这些真实验收。

证据更新（2026-09-28）：`assets/contract/kiro-reference-delta.json` 已追加同 commit/tree 的 `kiro-rs-2026-09-28` snapshot 与 `KIRO-NO-WIRE-2026-09-28` immutable review extension。15 个已冻结的 Kiro wire/evidence path 全部重新核对，提交区间、`changedCommittedPaths` 与 `changedKiroWirePaths` 均为空；默认 audit 与 `--check-sources` 均通过。该复核没有生产代码改动，也没有提升八个 auth-kind × region receipt、remote compaction 或 shared cache。

### 17.9 Qoder 审计边界

TokenRouter 最新 HEAD `6d676f1d100e` 的仓库指令要求 `project-doc` skill。本环境没有该 skill，本轮也不能绕过指令直接读取业务代码；其非净工作树更不能充当证据。因此：

- 首轮基于 `TokenRouter@7faf9469bc695` 的 QD-N1/QD-N2、CORE-N1/N2 和三 rail live gate 保持有效；
- 最新 HEAD 只记录 commit identity，不给出“已复核无 wire 变化”的结论；
- 后续在 skill 可用时，从 `7faf9469bc695..6d676f1d100e` 做独立 committed-object 增量审计，再决定是否新增 QD-N 项；
- 在此之前不改变 Global OAuth、Global PAT、CN OAuth 的任何 capability 或 `live_pending` 状态。

证据更新（2026-09-28）：`assets/contract/qoder-reference-delta.json` 已追加不可变 `QODER-SKILL-GATE-2026-09-28` reference review extension，冻结最新 HEAD/tree、detached/非净工作树状态、被排除的 `UD AGENTS.md` 与缺失的 `project-doc` skill。该记录明确固定 `businessFilesRead=false`、`businessAnalysisPerformed=false` 和 `productionCodeChanged=false`，最近可信 snapshot 仍是 `tokenrouter-2026-09-19`；默认自包含 audit 通过后也只能证明门禁未被篡改，不能得出 no-wire 结论或提升三条真实 rail。本轮依仓库指令不运行会重新访问 TokenRouter 的 `--check-sources`。

### 17.10 CodeBuddy 增量差异

cli2api 的新增提交大部分已被目标共享 bridge 覆盖，但 cache usage 存在一个可复现的端到端缺口。

| ID/结论 | 参考证据 | 目标判定 | 计划与验收 |
| --- | --- | --- | --- |
| CB-N6 | cli2api `a9da609`、`fff3419` | `CodeBuddyChatSseAggregator` 会保存完整 usage，`usage_from_json_with_semantics` 也能给内部日志识别 `cache_read_tokens/cache_write_tokens`；但 `openai_responses_usage_from_chat_usage` 和 `anthropic_usage_from_openai_usage` 不读取这两个顶层字段，因此 Chat→Responses/Messages 的下游 usage 丢失 cache read/write | 在 CodeBuddy canonical SSE/aggregate 边界规范化 usage，同时保留原始字段：read 优先级为显式 `cache_read_tokens` → nested cached → vendor legacy，write 同理；显式 0 不得变 unknown。覆盖 stream/non-stream、Chat/Responses/Messages、top-level-vs-nested 冲突和 total token 不重复相加 |
| 已覆盖 | cli2api `f44e887` | 非流 `openai_chat_response_to_responses` 与流式 `ChatResponsesState::finish_stream` 已把 `finish_reason=length` 转为 `response.incomplete` + `max_output_tokens` | 补 CodeBuddy 专项差分 fixture 即可，不复制 Provider 私有 terminal 状态机 |
| 已覆盖 | cli2api `b415dd0`、`9f9b66e` | 共享 `ResponsesToolContext` 已覆盖 namespace identity、custom tool 声明/history/choice、流与非流响应恢复，并有 collision/长名称测试 | 状态保持 `fixture_verified_existing_shared_bridge`；只补一条 CodeBuddy 端到端 fixture，避免重复分支 |
| 不采纳 | cli2api `aeaa4ac` | 参考对请求历史中的 malformed function call/result 可整对跳过，非流响应还会静默丢弃坏 call；目标对已完成的 malformed arguments 稳定 fail closed | 保持目标更严格策略；stream 必须在任何 done/completed 前失败，非流返回稳定协议错误，不隐藏损坏数据，也不伪造 `{}` |

cli2api 的统一 check-in、套餐到期展示和账号路由属于运营/控制面，不是本仓库固定 Provider/Account 的反代 wire，不进入本轮计划。Intl/CN 两站 receipt 与 CB-N4 仍各自 `live_pending`/disabled；cache fixture 通过不能提升任何站点的 live 状态。

实施更新（2026-09-28）：CB-N6 的最终复核实现在 `4f8c937a7ad19366d01f36bb994cb84959f129c4` 完成。CodeBuddy decoder 与非流 aggregator 在 canonical 边界归一 cache read/write，顶层显式字段优先于 nested 与 vendor legacy，显式零保持权威，非法负数、小数与越界整数不参与计量；Claude、Codex、Gemini 输出和内部 UsageLog 使用同一优先级，inclusive total 不重复计 cache。Chat→Claude stream 保持工具参数增量输出，捕获 finish_reason 后的独立 usage 尾帧，并仅在唯一 `[DONE]` 与 EOF 均验证后提交成功 terminal。Intl/CN × 三 Surface × stream/non-stream 的 loopback fixture 同时覆盖非零冲突与显式零，usage-tail 截断不会先成功后报错；CodeBuddy 聚焦回归 70/70、Clippy 通过。

证据更新追加 `cli2api-2026-09-28` snapshot、五个 committed source delta、`CB-N6` enhancement、`CB-OBS-0016` 与独立 second-round review。后者冻结 incomplete terminal、namespace identity、custom tool 已由共享 bridge 覆盖且没有 Provider 私有分支，并明确拒绝 malformed arguments 的静默整对丢弃。默认 audit 与 `--check-sources` 均通过；Intl/CN 仍分别为 `receipt=null/live_pending`，CB-N4 继续 runtime disabled。

### 17.11 实施批次与依赖

| 批次 | 范围 | 进入条件 | 退出条件 |
| --- | --- | --- | --- |
| R2-0 证据冻结 | 为新 ID 增加 append-only observation、最小脱敏 fixture 和 target/source digest | 本文合入后 | 所有 confirmed gap 在未修前稳定红灯；外部仓库不成为测试依赖 |
| R2-1 安全与拒绝面 | AG-N10、CX-N7、CX-N9、CX-N5、CX-N6 | R2-0 完成 | 未知权限不放宽、私有事件不泄漏、精确 sanitizer mutation tests 全绿 |
| R2-2 语义守恒 | AG-N7～N9、AG-N11、CL-N5、CB-N6 | R2-0 完成，可与 R2-1 分 Provider 并行 | reasoning、citation、tool ID/result、cache usage 在流/非流和三 Surface 守恒 |
| R2-3 兼容与观测 | CL-N6、CX-N8、CX-N10、GR-N3 | 对应失败 fixture 已冻结 | 合法输入不改写；新增 alias/reasoning/model/catalog 行为均有作用域、代际和内存边界 |
| R2-4 差分/真实验收 | CX-N11、CX-N12、GR-N4、Antigravity Manager 差异、既有 LIVE-N1 | 有目标 fixture 或真实凭据 | 差分绿则只记证据；差分红才做窄修复；live receipt 按 rail/site/operation 独立判定 |
| R2-Q Qoder 补审 | TokenRouter 最新增量 | `project-doc` skill 可用且仅读 committed object | 形成明确 `reviewed_no_wire_delta` 或新增 QD-N，不允许长期用“未知”冒充完成 |

每个批次按 Provider 小提交落地，不能顺便重构 4 万行 forwarder。共享 helper 只有在至少两个 Provider 的合同完全相同且 mutation fixture 能证明边界时才抽取；否则保留 Provider-local policy。

### 17.12 新增验收矩阵

| 范围 | 离线必须证明 | 仍需真实输入的部分 |
| --- | --- | --- |
| AG-N7 | summary none/null 不展示 thought；auto/default 映射稳定；effort 不被误关 | 不提升 Antigravity 两条 rail |
| AG-N8/N9/N11 | 混合 turn 邻接、并行/冲突 ID、`$ref` opaque result、无跨请求状态 | 厂商接受性异常才补 receipt，不以 fixture 宣称 live |
| AG-N10 | unknown/empty/collision 不会变 auto；合法 choice 不回归 | 无 |
| CL-N5 | Unicode scalar citation offset、相邻 block 合并、流/非流事件顺序一致 | Claude OAuth operation 仍按既有 receipt gate |
| CL-N6 | 只有非法名称 alias；声明/history/choice/response 可逆；碰撞 fail closed | 至少一个真实非法 MCP 名称 receipt 才能移除 incident gate |
| CX-N5/N6/N9 | schema 与 item-level 精确 mutation；arguments/用户内容 decoy 不变 | 无 |
| CX-N7 | declared event 与 payload type 双重过滤；error/terminal/公开事件保留 | 原生 Codex metadata allowlist 如有变化需真实客户端 receipt |
| CX-N8 | 连续 tool turn 复用真实 reasoning，用户边界清空，不伪造 placeholder | compat model 的真实接受性按现有 operation gate |
| CX-N10 | JSON/SSE/WS reported model 只做审计；缺失/冲突/超长输入有界 | 告警阈值可用线上脱敏样本调优，但不阻塞离线正确性 |
| CX-N11/N12 | 差分红灯已冻结；容量 8 steering 队列、control/cancel 公平性、composition/object/reference 三类 schema 窄修复全绿 | 生产 WS 高并发与厂商 strict schema 接受性仍需真实输入，不因 fixture 提升 |
| GR-N3 | exact-scope catalog replace、generation drift、菜单/default/minimal/max、stale 不扩权 | 搜索、4.7 和 context/max 接受性分别验收 |
| GR-N4 | UUID derivation 和 header 隔离可离线验证 | client version 与 group header 必须有 fixed-account fresh receipt |
| CB-N6 | explicit zero、字段优先级、total 不双计、三 Surface 流/非流一致 | Intl/CN live 状态不变 |

所有 fixture 成功只允许状态到 `fixture_verified`。任何 rail/site/operation 没有 fresh、脱敏、scope 完整的 receipt 时，仍为 `live_pending`；一个站点或 rail 的成功不能外推到另一个。

### 17.13 第二轮不可破坏边界

- Provider、Account、rail、site、Share 和 auth identity generation 继续固定；本轮任何 retry、catalog、alias 或 WS 改动都不得引入池、轮换或跨身份 fallback。
- Sanitizer 必须按协议位置和字段名精确命中，不能递归清理整棵用户 JSON；arguments、prompt、tool output 原文不得进入日志和指标。
- Catalog capability 是精确 scope 的快照，不是进程全局 truth；成功空结果权威，stale 只在既有合同允许的展示场景使用。
- 外部代码只作为研究证据。实现、fixture、CI、构建、发布和运行时都必须自包含于本仓库。
- 能力变化需同步合同源、`PROTOCOL_EVIDENCE.md` 和 reference-delta；`docs/provider/coverage.md` 仍是生成文件，禁止手工编辑。
- 本轮文档/静态审计不运行 UI 自动化或部署测试；将来生产代码实现按第 14 节运行风险相称的 Rust、Node、smoke 和 readiness 门禁。

### 17.14 第二轮证据索引

外部提交：

- Antigravity：CLIProxyAPI `6dea3dfa`（reasoning summary）、`3de5709d`（tool-result adjacency）、`5af6cd75`（function response `$ref`）、`49eec664`（tool choice fail closed）、`580df95a`（tool ID collision）。
- Claude：CLIProxyAPI `781a203b`（相邻 text/citation）、`75b854eb`（Claude tool name sanitizer）。
- Codex：CLIProxyAPI `320100ec`（octal NUL）、`3662d153`（nested cache breakpoint）、`dd013f9e`（private SSE event）、`40cc6489`（reasoning across tool turns）、`3b2882b7`（author/recipient metadata）、`25f40d8c`（reported model）、`42c9680e`（full duplex WS）、`7b6fafce`（mid-connection prewarm）；codex2api `dbfd3f89`（reported-model cross-check）、`288a28cb`（orphan required）。
- Grok：grok2api `9dda42ae`（Build 1.0.40、conversation group 和 catalog capability）。
- CodeBuddy：cli2api `a9da609`、`fff3419`（cache usage）、`f44e887`（incomplete terminal）、`aeaa4ac`（malformed arguments）、`b415dd0`（namespace identity）、`9f9b66e`（custom tools）。
- Cursor：OmniRoute `443d66996d69`；Kiro：kiro.rs `be0c04219d9d`；sub2api：`ab99d56e9626`，均按上述 no-wire 边界解释。
- Qoder：最新 TokenRouter `6d676f1d100e` 仅记录身份，业务内容未审；可依赖的最近冻结对象仍是 `7faf9469bc695`。

目标代码锚点：

| 主题 | 目标路径/符号 |
| --- | --- |
| Antigravity reasoning/tool turn/function response | `src/proxy/transforms.rs` 的 reasoning→Gemini、`anthropic_message_to_gemini_content`、Gemini history ID helpers |
| Claude text/citation | `anthropic_response_to_openai_responses_with_tool_context`、`anthropic_citations_to_responses_annotations`、stream `AnthropicResponsesState` |
| Claude tool alias | `src/proxy/claude_oauth.rs` 的 `normalize_claude_oauth_tool_names` / response restore patcher |
| Codex schema/sanitizer | `src/proxy/tool_schema.rs`、`src/proxy/forwarder.rs` 的 `sanitize_codex_oauth_request_body` |
| Codex stream/WS/model observation | `src/proxy/responses_transport.rs`、`stream_transforms.rs`、`forwarder.rs` 的 Codex HTTP/WS lifecycle |
| Grok catalog/runtime | `src/clients/oauth/grok_models.rs`、`src/proxy/grok.rs`、`src/domain/grok_cli.rs` |
| CodeBuddy usage | `src/proxy/codebuddy.rs`、`openai_responses_usage_from_chat_usage`、`anthropic_usage_from_openai_usage`、`usage_from_json_with_semantics` |

### 17.15 第二轮完成定义

1. AG-N7～N11、CL-N5、CX-N5～N7、CX-N9、CB-N6 均先有失败 fixture，再有最小修复和 decoy/mutation 回归；不能只按参考代码形状重写。
2. CL-N6、CX-N8、CX-N10、GR-N3 的作用域、碰撞、代际、内存和取消边界均有专项测试；合法既有请求逐字节或语义等价。
3. CX-N11、CX-N12、GR-N4 必须留下明确的绿灯/红灯/`live_pending` 判定；静态证据不足时保持不变。
4. Cursor、Kiro、sub2api 保持 `reviewed_no_wire_delta`，不产生伪工作；Qoder 最新 HEAD 在 skill 可用前保持 `unreviewed_skill_gate`，不得假装完成。
5. 新增 usage/model/catalog 观测不得记录 secret、prompt、tool arguments、reasoning 或原始身份，也不得改变固定路由和计费权威。
6. 所有实现仍遵守 pre-commit 恢复、同 Provider/Account/rail/site、总 attempt/time/memory budget 和 post-commit 禁止透明 replay。
7. reference-delta、合同源、`PROTOCOL_EVIDENCE.md`、registry/UI matrix 与生成 coverage 一致，外部仓库未进入依赖或日常 CI。
8. 缺真实凭据的 LIVE-N1、AG-N6、WS prewarm、Grok GR-N4、Kiro compaction/cache、Qoder 三 rail、CodeBuddy 双站继续诚实保持 pending/disabled。

第二轮当前判定：除 Qoder 最新 HEAD 因仓库要求的 skill 不可用而明确受阻外，七类参考和 Qoder 既有冻结证据的 committed-object 增量分析已完成；Antigravity AG-N7～N11、Claude CL-N5～N6、Codex CX-N5～N12、Grok GR-N3 与 CodeBuddy CB-N6 已实施并达到 `fixture_verified`，整体 review 发现的 Claude payload opacity、Codex 匿名 SSE 与组合引用保守性缺口也已窄修复并冻结。Cursor/Kiro 已完成 no-wire 复核，Grok GR-N4 保持 `live_pending_no_wire_change`。CodeBuddy 的 incomplete/namespace/custom-tool 复核为共享 bridge 已覆盖，malformed arguments 宽松丢弃明确不采纳；Intl/CN 仍为 `live_pending`。任何 fixture 或参考项目行为都不能解释为真实账号验收。

## 18. 第三轮差分审计与增强计划（2026-10-08）

### 18.1 范围、冻结点与判定口径

本节只规划下一轮增强，不追认生产实现、真实账号通过或部署通过；第 17 节保留为 2026-09-28 的历史结论。本轮目标基线是 `tokenswitch-client@ba85f5fe611de0b8c8d3e9b2c320402cac47f071`，tree `583a799ab04fe133a74451e9c9fbfa0f9df82453`，审计开始时工作树干净。只比较参考项目的 Git 已提交对象；OmniRoute、sub2api、cli2api 的未提交内容全部排除。下表区间左端均为第 17 节的参考冻结点，右端为本轮 HEAD；多类别复用同一参考项目，不重复计数。

| 参考项目 / 覆盖类别 | 冻结区间与本轮 tree | 新提交 | 本轮边界 |
| --- | --- | ---: | --- |
| CLIProxyAPI / Antigravity、Claude、Codex | `acdace936fa7df2905500c7f5e0a97d683138dea..0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`；tree `f43e8e15ea31e3d1dd1cf83250d9fdb627c06525` | 148 | 只采协议、目录和终态差异；其调度、跨账号重选不迁移 |
| Antigravity-Manager / Antigravity | `0269f045f4e35..b601f5e7375343343922ccab5e50653bc3450c3b`；tree `9211a067165c376775c98ecf3d522b5562380ffa` | 174 | 研究单请求 wire；账号池、轮换、故障转移排除 |
| codex2api / Codex、Antigravity、Grok | `9368ed82e039ac8458f9c264b2298b47d0cbf833..b1bfe1b4ae591e19c4028f943b784ca65981e192`；tree `ac06270d0a34c656ba7d7f142ff3c9b13dfa2dbb` | 105 | 身份版本、流错误和新模型只作差分信号，不直接改计费或伪装身份 |
| OmniRoute / Cursor | `443d66996d69d7ecf887fd61158404a3cca1b192..443d66996d69d7ecf887fd61158404a3cca1b192`；tree `8d1c312f61d115767c9478416cb039750eaf113a` | 0 | 22 项未提交改动排除；提交态无新增 Cursor wire |
| Grok/grok2api / Grok | `5e5ad75556b61a2c4a8fcf344d83bfe7760f2b42..7c889a960e2638341b4dae9a5c81af0e0f38c87f`；tree `eec71f0920553af1a1cc67daec838399d364ea92` | 1 | 仅 README/图片，无 Grok wire 变化；不误用同名顶层目录 |
| sub2api / Grok | `ab99d56e9626e6cd731592dae8553c9758a0efa2..ab99d56e9626e6cd731592dae8553c9758a0efa2`；tree `eb5691dbf93e303b3fddcf16370c7ae0bbb7190a` | 0 | 六项未提交改动排除；提交态无新增 Grok wire |
| kiro.rs / Kiro | `be0c04219d9d1b93b7fe5c3d7b9e7c9cf0d05863..9066e9c4fe90c7e97d241900a6ce8eb52cc46903`；tree `5d22f040f0e4b0aa775e61547540b3c040293cd8` | 26 | Region、无参工具、usage、Compact 等按目标现有开关分别判定 |
| cli2api / CodeBuddy | `34c91b899aa2289f5ee49618d2d300f3eeaffedb..a6502521e1e509a4257153025c642240c39cd54b`；tree `876656d0780afde26af9b1ab0a87e0ea58d8c752` | 48 | 仅共享 gateway/executor 中实际适用于 CodeBuddy 的变化；未跟踪 `proxy.html`、`proxy.md` 排除 |
| TokenRouter / Qoder | 最近可信已审对象 `7faf9469bc695`；最新 HEAD 身份 `6d676f1d100e` | 未审 | 当前会话缺仓库 `AGENTS.md` 要求的 `project-doc` skill；未读取最新业务文件，不能写“无 wire 变化” |

`confirmed_static_gap` 表示从两侧函数和可构造反例确认的静态差异，**不是**已运行失败 fixture；`differential_first` 表示先用最小 fixture 比较行为，红灯才实施；`already_covered` 不新增生产代码；`live_pending` 不因参考提交或本地 mock 提升。下述所有改动都须保持固定 App/Provider/Account/rail/site/Share、两代身份绑定、统一 attempt/time/memory budget 与 post-commit 禁止透明 replay。

### 18.2 八类逐项对照

| 类别 | 新参考证据与目标代码锚点 | 本轮判定 | 下一步 |
| --- | --- | --- | --- |
| Antigravity | CLIProxyAPI `7e857c37` 的 per-account catalog fencing/singleflight 对 `src/clients/oauth/antigravity_models.rs::model_catalog`、`src/api/providers.rs` 和 `src/state.rs::record_antigravity_model_catalog_observations_for_generation` | **AG-N12 `confirmed_static_gap`**：目标目录键只有 ProviderType、Account ID、auth identity generation；并发旧 token/旧调用晚返回可清掉新 generation 缓存，且能力证据写入只复核 auth generation，未复核 token refresh generation 或同 scope 最新发布序号 | 先冻结 A/B 响应倒序与 token 更新反例，再做 exact-scope 的请求代际/发布 CAS；成功空目录仍权威，stale 不扩权，不引入账号池 |
| Antigravity | CLIProxyAPI `9b9c2bdf`、`17dc1b81`、`40f4df07`、`a4acc9f7`、`4e4dede4`；Antigravity-Manager `f3d74cf2`、`58a4e1a8`、`04198598`、`c5ad0622`、`a690dfaa`；codex2api `6c5092dc`、`74ede1ee`；目标 `src/proxy/antigravity_replay.rs`、`providers/antigravity/{mod,wire}.rs`、`streaming.rs` | CAQS v4 已作 opaque round-trip、签名 replay 有精确 scope/历史 hash/CAS、Gemini SSE 已按字节缓冲多行和 UTF-8，backend error/terminal 与强制工具选择也有局部合同；参考的双 base64 检查、context-hash batch replay、思考预算优先级与多图顺序尚无逐项差分结论 | **AG-D3 `differential_first`**：用双层 CAQS、错 context hash、思考预算/模型后缀、多图、并行 tool/result、terminal 后断连的脱敏 fixture；绿灯只加证据。不得猜造签名、跨身份复用或在已提交响应后重放。Manager 的池/轮换明确 `not_adopted` |
| Claude | CLIProxyAPI `e6f6f26a` 的 `pause_turn`→Responses incomplete；目标 `src/proxy/transforms.rs::anthropic_responses_incomplete_reason` 和 `src/proxy/stream_transforms.rs::AnthropicResponsesState` | **CL-N8 `confirmed_static_gap`**：两条路径只认 refusal/max_tokens/context_window；收到 `pause_turn` 会输出 `response.completed`，把仍需服务端工具迭代的回合误报完成 | 非流与 SSE 都映射到 `status=incomplete` / `response.incomplete`，`incomplete_details=null`（不是 max_output_tokens）；三 Surface 原生 stop reason 不得误改，terminal/usage 仅一次 |
| Claude | CLIProxyAPI `678a9257`、`a2976eb8`、`e7b22260` 的续线程 alias store 与 missing-thread 错误；目标 `src/proxy/claude_oauth.rs::normalize_claude_oauth_tool_names` | **CL-N7 `differential_first`**：目标别名仅来自当次 `tools`；`thread.type=continue` 且不重发工具声明时 alias map 为空，历史非法名称/响应名称可能无法还原。目标当前没有参考的 thread-state store | 先验证上游是否允许目标当前直通 thread 形状与缺 tools 续接；若红灯，做有界、可取消、按 Account/身份代际/Share/session/previous_message_id 作用域的状态，并在状态缺失时明确失败关闭；不以首条用户文本 hash 代替线程凭证 |
| Claude | CLIProxyAPI `14dc4e05`、`39632e52`、`eca1d113`、`26e5efbb`、`cb9a0b5c`、`958eeca7`；目标 `claude_oauth.rs` 的 caller system 迁移、cache normalization、`output_config.effort`、mid-conversation beta | **`already_covered`/协议差分**：第三方 caller system 已迁入消息，原生 leading system hoist、effort 与缓存断点有专项代码/测试；参考的 cloaking 文字、显式 cache 策略和 tool add/remove beta 不能按代码形状照搬 | 仅补 leading-user run、single terminal user、cache-control 四断点和 add/remove 的跨流/非流 fixture；发现真实接受性红灯才窄修 |
| Codex | CLIProxyAPI `5d8bb3d9` 的 native Responses 历史 `function_call.arguments` 空串归一化；目标 `src/proxy/forwarder.rs::sanitize_codex_oauth_request_body`，对照 `transforms.rs::response_function_arguments_object` | **CX-N13 `confirmed_static_gap`**：Responses→Claude 已把空白参数解释为 `{}`，但 Codex OAuth 原生 Responses/Compact/WS body sanitizer 没做此精确修复；空串可直接到严格 upstream | 只对 `input[*].type=function_call` 的 `arguments` 空/全空白字符串写入字符串 `"{}"`；非空非法 JSON、custom tool、arguments 内嵌同名字段保持原样，HTTP/Compact/WS/WS→HTTP fallback 同测 |
| Codex | CLIProxyAPI `71a5f1f6`、`67cb32b6` 的 Codex 客户端→非 Codex executor 已知整数参数字段归一化；目标 `src/proxy/tool_schema.rs`、`forwarder.rs` | **CX-D3 `differential_first`**：目标 Codex schema 修复偏向严格上游 JSON Schema，未见按目标 executor 和官方客户端识别来限定的 `number`→`integer` 修复；不能把全部 number 改窄 | 固定 `exec_command.yield_time_ms`、`write_stdin.session_id`、普通数值字段、namespace/`additional_tools` 及 Codex→Codex 对照；只有非 Codex 目标红灯才做精确字段、身份和 executor 条件修复 |
| Codex | CLIProxyAPI `91c934f6`、`3ebee065`、`16d98881`、`68afd0d1`、`97dd9eec`、`9e71c20d`；codex2api `34d5022b`、`269400d6` | local shell/apply_patch、citation/search、Responses 终态与 Model 身份已有共享处理或现有门禁；通用 OpenAI Chat 缺 finish_reason 的新修复要按入口验证，不能据标题宣称 Codex OAuth 缺口 | **CX-D4 `differential_first`**：构造首帧前断连、Chat EOF 无 finish_reason、空 function args、citation 与 tool round-trip 的同账号 loopback；只在明确失败入口改动，不动态下载/自动模拟客户端版本，也不改已有 reported-model 审计 |
| Cursor | OmniRoute 提交态 `443d66996d69` 未变化；目标 `src/proxy/cursor/` 和第 17.6 节 CUR-N1/N2 | **`reviewed_no_new_committed_wire_delta`**；未提交 Codex 文件不作 Cursor 证据 | 不新增 CUR-N 代码；OAuth/API Key 两 rail、request-memory/parked-session 和真实 receipt 保持原门禁 |
| Grok | Grok/grok2api 仅 README/图片、sub2api 无提交；CLIProxyAPI `b467a83c`、`90654da5`、`34e73c75` 和 codex2api `7d717d7f` 分别采用不同版本更新策略；目标 `src/domain/grok_cli.rs`、`src/proxy/grok.rs` | **GR-N4 继续 `live_pending_no_wire_change`**：目标版本 `0.2.111`、可配置受审 override 和版本门禁诊断已在；参考 1.0.41/1.0.44/动态 npm 查询相互不能替代固定账号接受性 | 同一固定 Account 的 catalog/inference HTTP/WS 记录 fresh、脱敏的 accepted/rejected version/header receipt，覆盖 `x-grok-conv-id` 与候选 group header；无 receipt 不更新默认版本、不自动联网拉最新版、不提升 search/compaction |
| Kiro | kiro.rs `734bd8a` region、`b870d62` compact prefix；目标 `src/proxy/kiro.rs`、`src/proxy/kiro/endpoint.rs`、`src/clients/oauth/kiro_runtime.rs` | profile ARN region 已驱动 inference/discovery，并有跨 IdC region 测试；Kiro/Amazon Q Compact 已发网前 disabled，故参考 compact cache 改动不构成现在的线上缺口 | Region 保持；KI-N3/共享 cache 必须先独立协议差分和真实 receipt，不能因参考项目可用就开启 |
| Kiro | kiro.rs `93459b5` 无参工具、`700fbdb`/`baacf84`/`dbb8d9c` usage；目标 `src/proxy/kiro.rs::{ToolJsonAccumulator,KiroUsageAccumulator}` | **KI-N4/KI-N5 `confirmed_static_gap`**：`finish()` 将无 stop、零字节工具也判为 incomplete；若已有文本，`finish_events()` 仍可能写正常 `message_stop` 而漏工具。`contextUsage` 百分比回退直接作为输入，未扣本轮输出；有 `metricsEvent`/明确 tokenUsage 时则由现有优先级覆盖 | KI-N4 恢复零字节无参工具为 `{}`、多工具稳定顺序，非空半截优先失败且不可先成功终态。KI-N5 只在经证据确认的 context fallback 分支扣本轮输出，先 shadow 对照再改变 usage authority；明确 metrics/缓存零值和负值 clamp 不回归 |
| Qoder | `Qoder/AGENTS.md` 推荐 TokenRouter；其 `AGENTS.md` 要求本会话加载 `project-doc`，本会话技能列表无该项 | **`unreviewed_skill_gate`**：最新业务提交没有访问；不能以 cli2api `353cb00` 的 Qoder COSY 实现冒充 TokenRouter 最新审计 | 等 skill 可用后另开 committed-object 增量审计，按 Global OAuth/PAT/CN OAuth 三 rail 分开判定；此前沿用第 17.9 节的可信冻结证据和三个 `live_pending` |
| CodeBuddy | cli2api `ead3202` 共享 gateway 在终态后断连计成功；其他新提交集中 Qoder/控制面；目标 `src/proxy/codebuddy.rs`、`src/proxy/forwarder.rs` 与 `forwarder/codebuddy_http_tests.rs` | **`differential_first`**：目标共享 lifecycle 有 terminal 后完成与 usage 日志，但 CodeBuddy SSE 要求唯一 `[DONE]` 且 EOF；客户端在 `[DONE]` 后、上游 EOF 前断连的具体日志归类尚无专项对照，不能直接宣称等价 | **CB-D3 证据补强**：Intl/CN × Chat/Responses/Messages 用 loopback 比较 terminal 前后断连；达到目标完整终态才记成功，提前断连记 cancelled，不能误记 Provider 成功。绿灯不改生产逻辑；CB-N4 和双站 live 仍 disabled/pending |

以下是先写失败 fixture 的最小反例，便于将“静态判断”与“实际修复通过”分开。参考路径均来自上表已提交对象，目标路径均来自本轮目标基线；任何真实请求内容只能脱敏后入库。

| ID | 参考实现/测试锚点 | 目标反例与通过条件 |
| --- | --- | --- |
| AG-N12 | CLIProxyAPI `sdk/cliproxy/antigravity_models.go`、`antigravity_models_fencing_test.go::TestAntigravityProbeFencesOlderTokenResult` | 同账号旧 token 请求 A 挂起，新 token 请求 B 先返回；A 后完成不得覆盖 B 或其能力证据。另测 auth generation 改变后的旧调用不得删除新 key，成功空目录必须清旧 entitlement |
| CL-N8 | CLIProxyAPI `internal/translator/claude/openai/responses/claude_openai-responses_response.go::claudeResponsesIncompleteDetails` | `stop_reason=pause_turn` 的 Claude JSON 与 SSE 分别进入 Responses：目标目前给 completed；修后均为 incomplete、nullable details，输出/usage 不丢且无双 terminal |
| CX-N13 | CLIProxyAPI `internal/translator/codex/openai/responses/codex_openai-responses_request.go::normalizeEmptyFunctionCallArguments` | native Codex OAuth `input` 中历史 `function_call.arguments=""` 或空白字符串应变 `"{}"`；非空坏 JSON 原样给上游判错，用户数据和 custom tool 完全不变 |
| KI-N4 | kiro.rs `src/anthropic/stream.rs::ToolJsonAccumulator::finish`、`src/anthropic/handlers.rs` | EventStream 仅发 `toolUseEvent(id,name,input="",stop=false)` 后 `endEvent`：目标 `finish()` 报 `Incomplete`；已有文本时还会漏工具却发正常终态。修后仅零字节恢复 `{}`，混入非空半截优先失败 |
| KI-N5 | kiro.rs `src/anthropic/stream.rs::resolved_usage`、`src/anthropic/handlers.rs::resolve_non_stream_usage` | 例如 context=80、本轮 output=9 且无明确 input usage，目标以 80 作输入再报 9 输出；经 receipt 证实 context 包含本轮输出后应分摊输入 71、输出仍为 9。明确 metrics/tokenUsage 存在时不可扣第二次 |

### 18.3 最小实施批次

| 顺序 | 范围 / 优先级 | 进入条件与明确验收 |
| --- | --- | --- |
| R3-0 证据冻结 | AG-N12、CL-N8、CX-N13、KI-N4/KI-N5 | 先在本仓库加入脱敏的 red fixture、源/目标 commit/tree/path/symbol 与预期失败结果；现有 v2 reference-delta 只 append observation，不改写旧记录。Qoder 不运行 `--check-sources` |
| R3-1 终态与工具正确性 | CL-N8、CX-N13、KI-N4，P0 | stream/non-stream、三 Surface 和 HTTP/WS 相关路径的局部测试全绿；`pause_turn` 不冒充完成、无参工具不丢、半截工具不能先提交成功、空参数只在精确协议位置归一 |
| R3-2 目录与计量 | AG-N12、KI-N5，P1 | 并发倒序、token refresh generation、账号删除/重绑、成功空目录、stale、不同时代 CAS 全测；usage 明确上游值优先，context fallback 的 shadow/receipt 证明后才切权威，不双计输出/缓存 |
| R3-3 差分后决策 | AG-D3、CL-N7、CX-D3/D4、CB-D3，P1/P2 | 每项单独冻结绿/红；绿灯只补 fixture/evidence，红灯只改失败形状并加 decoy/mutation；不得据外部实现重构共享 4 万行 forwarder |
| R3-live | GR-N4、KI-N3/共享 cache、既有 AG/Claude/Codex/Cursor/Grok/Kiro/Qoder/CodeBuddy operation gates | fresh、脱敏、精确 Account/Provider/rail/site/model/operation receipt；一个 rail/站点/模型的通过不可外推，缺凭据仍 `live_pending` |
| R3-Q | TokenRouter 最新增量 | `project-doc` skill 真正可用且仓库指令完整遵守后，仅读已提交业务对象并独立写 QD 增量结论；目前没有完成时限或“无变化”的替代结论 |

本轮只改计划。将来动生产协议/能力时，需同时核对或追加 `PROTOCOL_EVIDENCE.md`、合同源、reference-delta 和 Provider Registry/UI matrix；`docs/provider/coverage.md` 是从 `assets/contract/provider-coverage.json` 生成的文件，禁止手改。正常实现验收按第 14 节运行相称的 Rust/Node/静态检查和本地 smoke；本轮及后续均不做 UI 自动化和部署测试。外部项目始终只是一次性只读研究证据，绝不进入构建、运行、CI 或同步依赖。

### 18.4 第三轮完成定义与未解决门禁

1. 静态缺口须先有会失败的精确 fixture，实施后再有成功/错误、stream/non-stream、decoy、bounded-memory、取消和身份漂移回归；当前均只是**计划项**，不能标记 `fixture_verified`。
2. `differential_first` 须留可审计的绿/红记录；没有红灯不改生产；明确不采纳账号池、动态未验证客户端指纹、伪造签名、静默丢坏工具、无 receipt 开 Compact/cache。
3. 任何能力、目录或 usage 变化不得把 stale 当实时 entitlement，不能越过 Provider/Account/Share/身份代际，也不能把参考项目的估算写成收费权威。
4. Cursor、grok2api、sub2api 的本次 no-new-wire 是**提交态差分结论**，不是两条 Cursor rail 或 Grok operation 的真实验收；CodeBuddy 共享流修复同理。
5. Qoder 最新 TokenRouter 仍为 `unreviewed_skill_gate`。只有获取并遵守必需的 `project-doc` skill 后才能完成八类最新源码的全部审计；该门禁不得靠本节其余七类完成来抹平。

### 18.5 实施流水账（追加，不改基线判定）

2026-10-08，Claude 单类别开始。CL-N8 的 JSON 和 SSE fixture 均先在目标基线复现 `completed` 红灯；当前工作树以一个共享 terminal-details helper 修复为 `response.incomplete` / `status=incomplete` / `incomplete_details=null`，并保持原生 Claude/Chat 语义。`anthropic_pause_turn` 2/2、`anthropic_` 128/128、`claude` 270/270、`cargo check`、rustfmt 通过；`PROTOCOL_EVIDENCE.md` 已记录来源和本地证据。尚未有提交态 implementation tree 或真实 receipt，故只标记 `local_fixture_verified_uncommitted`。Claude 类别未结束：CL-N7 续线程 alias、leading-user/cache/tool-change 差分和相关参考证据仍待完成，下一轮继续 Claude，不转入其他 Provider。

同日继续 CL-N7：按 `CLIProxyAPI@678a9257` 的成功响应 message ID→alias 差分，在 Server 内独立落地精确 Claude OAuth thread 状态。其作用域额外限定 Share、用户、显式 session、Provider revision/runtime 和 Account auth identity generation，容量/TTL 有界；缺声明续接无状态时发网前 404，不用首条用户文本 hash 代替线程身份。JSON 成功语义和 SSE `message_stop` 才提交下一 message ID，失败/终态前取消不提交；历史 tool use/reference 与响应名恢复共用映射。非流 loopback 及流式成功续接、错误 session、过期/淘汰/代际 decoy 已有本地 fixture；真实 Claude OAuth thread shape/beta 与跨进程连续性仍待私有 receipt，当前只标 `local_fixture_verified_uncommitted`。Claude 类别尚余 leading-user/cache/tool-change 差分，不转入 Codex。

Claude leading-user/cache/tool-change 差分继续：目标当前第三方 caller system 始终插在首个 user turn 前，leading-user run 与 single terminal user 由本地 fixture 锁定；参考 cloaking 的位置规则不直接迁入。对 `CLIProxyAPI@26e5efbb` 和 `@958eeca7` 两项静态红灯则窄修：存在非 null `thread` 时把显式 cache-control 断点上限从四降为三，给线程续接保留一个；`tool_addition`/`tool_removal` 的已声明 reference 与非 server inline definition 共用 alias 映射，文本、未声明及 server tool 不改。流/非流均经同一请求准备路径。此处仅为离线合同，缺真实账号 receipt 时不声称 Claude 类别完成。

局部验证已达到 Claude 关键词 279/279、Anthropic 关键词 129/129，`cargo check`、Clippy、rustfmt、Provider coverage/UI matrix 和 Claude wire/reference-delta 审计通过。后续在提交态还需冻结实现 tree，并以真实 Claude OAuth account 对 thread shape/beta 与 cache/tool-change 接受性留存私有 receipt；没有凭据时继续 `live_pending`。

共享路径全量 Rust 单测另以 64 MiB 测试栈完成：3256 passed、1 ignored、0 failed。Claude 本地实施差分到此闭环，下一类按顺序进入 Codex；“本地闭环”不等于 Claude 真实 operation 验收，所有缺失 receipt 仍按原 gate 保留。

2026-10-08，Codex 单类别继续。CX-N13 的空/空白历史 `function_call.arguments` 精确 fixture 先红后绿；HTTP、Compact、WebSocket `response.create` 与 WS→HTTP fallback 共用准备逻辑，非空坏 JSON、custom tool 和普通用户字段不动。CX-D3 的已知整数工具字段差分也先红后绿：只在官方形态 Codex CLI/TUI 请求进入非 Codex Provider 目标时，将固定工具直接属性的 schema `number` 收窄为 `integer`；普通 number、嵌套字段、namespace/`additional_tools` 之外的输入、Codex→Codex 和假客户端均有 decoy。两项均在工作树，尚未冻结 implementation commit/tree。

CX-D4 对首帧前 EOF 的 loopback 新增 502 断言；首事件超时、Chat EOF 缺 `finish_reason`、citation/search 与 tool round-trip 由目标现有共享合同对照，未发现需要放宽终态或新增 Codex 私有桥接的红灯。Codex 关键词本地回归 406/406，全量 Rust library 3261 passed / 1 ignored；`cargo fmt --check`、`cargo check`、Clippy `--all-targets -D warnings`、Provider contract/coverage/UI matrix、Codex reference-delta 默认与 committed-source 审计均通过。真实 Codex OAuth operation 的精确 Account receipt 仍缺失，保持 `live_pending`，不以 loopback 冒充 live。下一类别按顺序为 Cursor；本轮不做 UI 自动化或部署测试。

同日 Cursor 单类别复核：推荐的 OmniRoute 已提交 HEAD/tree 仍为 `443d66996d69` / `8d1c312f61d1`，没有新的 committed delta；其 22 项未提交 Codex 文件继续全部排除。目标 Cursor 专用代码无本轮差分，`CUR-N2=reviewed_no_wire_delta` 保持，不制造生产修复。当前工作树的 Cursor Rust 关键词 304/304、双 rail receipt Node 门禁 21/21、reference-delta `--check-sources`、Provider coverage/UI matrix 均通过。`RUN_REAL=0` 的 OAuth 与 API-key harness 分别返回 `blocked_inputs/live_pending`，不触发网络；两条真实 rail 都缺必需私有输入与 receipt，继续独立 `live_pending`。这不是部署验收，下一类别按顺序为 Grok。

同日 Grok 单类别继续：grok2api 的已提交增量仍只有 README/图片，sub2api 无新提交且六项工作树改动排除。GR-N4 的 live-only 版本决策不变；但在目标静态对照中发现账号 `extra_headers` 可手工注入尚未获准的 `x-grok-conv-group-id`。先用受控头 fixture 复现红灯，再把它加入仅 Grok OAuth 的账号头拒绝名单，并验证绑定账号实际合并在发网前 400、默认 CLI profile 仍不发送 group header；`0.2.111` 常量与 override 均不改。Grok 关键词 226/226、三项 operation receipt Node 门禁 11/11、reference-delta `--check-sources`、Provider coverage/UI matrix 通过。`RUN_REAL=0` 的 inference/media/remote_compaction 全是 `blocked_inputs/live_pending`；泛化 `version_gate=pass` 标志不构成 GR-N4 所需的同账号 catalog/HTTP/WS 版本及 header receipt。此局部边界修复仍未提交，真实 GR-N4 和三项 operation 保持独立 pending，下一类别为 Kiro。

验证补记：并行产生的 Codex-only 提交 `ac69ecb` 与本轮 Grok 工作树改动分开保留；在该最新 HEAD 上重跑全量 Rust library 3263 passed / 1 ignored，`cargo fmt --check`、`cargo check`、Clippy `--all-targets -D warnings` 和 Grok 已提交源码审计均通过。这些仍是本地离线证据，不构成部署或真实账号验收。

2026-10-08，Kiro 单类别继续。只读参考 `kiro.rs@9066e9c4`（tree `5d22f040`）的 `93459b5` 无参工具恢复和 `700fbdb`/`baacf84`/`dbb8d9c` context usage 扣减，源路径、提交态 SHA-256 和目标起点见 `PROTOCOL_EVIDENCE.md`。KI-N4 先用 stream/non-stream fixture 复现红灯，再在 EventStream `endEvent` 后只恢复零字节、未 stop 的工具为 `{}`；按 ID 稳定排序，保持请求内名称回映和桥接；任一非空半截参数在成功终态前失败。既有 `stop=true` 合法工具和已停止坏 JSON 的局部宽容策略不扩张。KI-N5 仅用 `context=80/output=9` 得到候选 `71` 的 shadow 对照，明确 metrics/tokenUsage 及缓存零值优先；因八个 auth-kind × region scope 缺真实 receipt，生产 usage 仍报告原值，保持 `live_pending`，绝不以参考计算取代收费权威。

本地 Kiro 关键词回归 187/187、Amazon Q 14/14、Kiro receipt 门禁 5/5 通过；`cargo fmt --check`、`cargo check --lib`、Clippy `--all-targets -D warnings`、Provider contract/coverage/UI matrix 和既有 Kiro reference-delta `--check-sources` 均通过。本轮工作树尚未冻结实现 commit/tree，故 reference-delta v2 的新 committed-target observation 仍待提交态收口；当前审计通过仅复核既有冻结记录。Kiro/Amazon Q Compact 和共享 cache 继续 disabled，不做 UI 自动化或部署测试。下一类别为 Qoder；其最新参考仍受 `project-doc` skill gate 约束，不能把未审核增量误记为完成。

同日 Qoder 单类别继续：`TokenRouter@6d676f1d` 的 `project-doc` 门禁仍未满足，不读取其业务对象，也不运行外部源码 `--check-sources`；最新增量保持 `unreviewed_skill_gate`。只检查本仓库三 rail receipt harness，发现 `message_stop` / `response.completed` / Gemini finishReason 后仍可接收 error/failed 帧并写通过 receipt，以及 Codex 过早 `[DONE]` 仍可通过。先用四个 loopback fixture 复现红灯，再让共享 SSE 收集器读至 EOF 后拒绝任何 error/failed/incomplete 及过早/重复 `[DONE]`，同时保留完成后单个最终 `[DONE]` 的正常路径。`scripts/smoke/qoder-real.mjs` 与测试工作树改动只提高证据门禁，不改变生产 COSY wire、receipt schema v2/revision 2 或三条 rail 的 `live_pending`。Qoder receipt Node 13/13、CLI oracle、默认 reference-delta、Provider coverage/UI matrix 和 `git diff --check` 均通过；真实凭据仍缺，禁止将 fixture 解释为 live。下一类别为 CodeBuddy。

同日 CodeBuddy 单类别 CB-D3 差分：`cli2api@ead3202` 的流完成后断连计成功修复在当前已提交 HEAD 的核心收尾文件仍有效，外部未跟踪文档不作证据。目标原有 `CodeBuddySseDecoder` 只有唯一 `[DONE]` 且 EOF 才置 terminal；Intl/CN × Claude/Codex/Gemini 的提前断连矩阵验证 `client_cancelled`、`Interrupted` 及 body/租约释放，正常全量消费记录 `completed`。但新增“下游刚取走最终 terminal chunk 就停止 poll”的精确 fixture 红灯：CodeBuddy EOF 分支把成功账务放在 `yield` 后，guard 会误记取消。只在 CodeBuddy 的该 EOF 分支把 `finish_qoder_stream_success` 提前到交付最终 chunk 前；所有 EOF、唯一 `[DONE]`、runtime generation、transform 检查仍先完成。Claude/Codex × Intl/CN 的最终 chunk 断连转绿；Gemini `finishReason` 可早于 EOF，继续只能在真正 EOF 后成功。CodeBuddy 关键词 71/71（64 MiB 测试栈）、双站 receipt Node 6/6、committed-source audit、`cargo fmt --check`、`cargo check --lib`、Clippy `--all-targets -D warnings`、Provider coverage/UI matrix 均通过。改动尚未提交，Intl/CN 真实 receipt 与 CB-N4 均保持 pending/disabled。此后进入整体 review，不做 UI 自动化或部署测试。

同日第三轮整体 review：全量 Rust library 3269 passed / 1 ignored，audit/smoke Node 单测 163/163；七类允许的 reference-delta `--check-sources`、Qoder 默认自包含 audit、Provider coverage/UI matrix 和文档索引通过，Qoder 最新业务源码依旧未审。发现 Claude thread alias 缓存只按 alias 文本计字节，未把两份作用域键和消息 ID 纳入 64 KiB/8 MiB 约束；超长 session fixture 先红后绿，现按真实 retained key/entry/alias 容量拒绝过大写入。`state.rs` 增加 Claude 状态域方法使 Phase 0 Provider writer 清单哈希过期，已只更新其完整源码 SHA-256；相关 Node 测试 6/6 恢复通过。以上是工作树级本地证据，不等于新 implementation commit/tree 或真实账号验收。

完成审计判定为**未完成**：AG-N12 的倒序目录、token generation 与成功空目录 CAS 未实施；AG-D3 的双层 CAQS、context hash、多图/并行工具和断连差分尚无结果；KI-N5 仍是 shadow/live receipt 前不改计量；Qoder 最新 HEAD 仍受 `project-doc` skill 门禁；各 Provider 的真实 Account/rail/site/operation receipt 仍独立缺失。下一轮应只处理 Antigravity 的 AG-N12/AG-D3，随后按单类别循环收口其他剩余项；等提交态 observation 和必需真实门禁齐备再做最终整体 review。继续禁止 UI 自动化和部署测试。

同日 Antigravity 单类别接续（不追改上条历史审计快照）：AG-N12 的 A/B 倒序 loopback 现覆盖旧 token 挂起、新 token 成功空目录先发布、旧调用晚返回 409，旧逐模型 search entitlement 清除；额外缓存 fixture 覆盖旧 auth generation 的失败清理不能删除新 key，以及新 token 代际优先于旧调用较大请求序号。缓存键加入 token refresh generation、项目和 URL，请求发布 revision 防旧成功结果覆盖新成功；API/状态证据写入再核对账号两代 generation、项目和最新持久化 revision，项目漂移的旧结果不得写证据。相关工作树尚无 implementation commit/tree 或真实账号 receipt，状态暂记 `local_fixture_verified_uncommitted`，不能提升 live。

AG-D3 本轮只补部分绿灯：双层 CAQS opaque round-trip、多图顺序变动导致 context hash 拒绝、并行 tool/result 完整性、terminal 前断连不缓存已有或新增 fixture；参考 Manager 的双层 base64 判别不等于目标必须改写 Google/Claude 签名。思考预算与模型后缀优先级、terminal 后下游断连仍待单独差分及必要的 live receipt，故 AG-D3 维持 `partial_fixture_verified_uncommitted`，不称完成。`PROTOCOL_EVIDENCE.md` 记录参考 HEAD/tree、目标基线与边界；不引入账号池、不做 UI 自动化或部署测试。下一轮先收 AG-D3 未结项，再继续其他独立门禁；八类总体目标仍未完成。

本轮验证补记：Antigravity 关键词 74/74、全量 Rust library 3274 passed / 1 ignored；Provider contract/coverage/UI matrix、Phase 0 清单 6/6 和已有 Antigravity reference-delta committed-source 审计通过。`src/api/providers.rs` 与 `src/state.rs` 的 Phase 0 源码摘要已同步；新增实现尚未提交，不能伪造 v2 的 committed-target observation。AG-N12 仍需精确删除后复用同 ID/同代际账号的生命周期反例，AG-D3 仍有上述未结差分，当前目标不宣称最终完成。

同日 Antigravity 再接续（前述待办按此最新记录更新）：AG-N12 的同 ID 删除重建边界已用进程内 account incarnation 精确覆盖。即使新账号复用相同 ID、token、auth/token generation，旧请求的缓存发布与能力证据都被拒绝；正常刷新不换 incarnation，进程重启不保留在途请求，故该字段不进入持久化/API。AG-N12 本地设计与回归现收口为 `local_fixture_verified_uncommitted`，真实账号删除/重绑及 `antigravity_oauth`/`agy_oauth` receipt 仍 `live_pending`。

AG-D3 的固定预算大于输出上限先红后绿：仅在 Antigravity 最终 wire 边界对显式固定整数 `thinkingBudget >= maxOutputTokens` 返回 400，保持调用者输出上限不被自动抬高；自适应 `-1`、`thinkingLevel` 和缺上限输入不猜默认值。已有 `antigravity_stream_commits_replay_at_terminal_before_upstream_eof` 是 terminal 后下游断连的精确绿灯。Registry 的显式 `single/passthrough` 模型绑定优先，CLIProxyAPI 的 `model(high)` 通用后缀覆盖 body 不在缺真实目录/receipt 时迁入，记 `not_adopted_pending_live`；双层 CAQS 不猜签名编码。AG-D3 计划的离线差分形状已逐项有绿/红/不采纳结论，状态 `local_differential_complete_uncommitted`，不等于厂商 live 验收；两条 rail 的真实 receipt、提交态 v2 observation 仍独立待办。八类总体实施与最终整体 review 仍未完成。

Antigravity 单类别本地收尾复核：`cargo test` 完整执行通过，library 3276 passed / 1 ignored，另有 124 + 1 + 1 项非 library 测试通过；`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`git diff --check`、Provider Phase 0 / Server Provider contract / coverage / UI matrix、文档索引及 Antigravity reference-delta `--check-sources` 均通过。上述审计只核对既有 committed-source observation，当前工作树的 AG-N12/AG-D3 实现仍未提交，因此不能补写假的 committed-target v2 observation。Antigravity 的离线实施本轮收口；真实 `antigravity_oauth`、`agy_oauth` 的精确 Account/模型/operation receipt 仍 `live_pending`，八类总体目标与最终整体 review 仍未完成。下一单类别应继续核对 Claude 的剩余提交态/真实门禁，不把离线绿灯当作 live 通过；不做 UI 自动化或部署测试。

同日 Claude 单类别增量复核：CL-N7 在“续接时添加新工具，但历史仍引用旧非法名称”形状下有额外红灯。原逻辑只在 `tools` 为空时加载上一 message ID 的别名，因此三段 create→带新声明的 continue→无声明 continue 会丢旧映射；第二段上游返回旧 alias 时下游还原失败。新增本地 loopback 先复现，再在既有精确 Share/用户/session/Provider/runtime/Account 身份作用域内可选合并旧、新映射；wire/原名碰撞和超过 128 条在发网前拒绝，成功终态才把并集传给下一 ID。无状态且有完整声明的续接兼容行为不变；无声明且缺状态仍 404。thread-alias 10/10、Claude 关键词 282/282、Claude wire/profile/reference-delta 及 Provider Phase 0 / contract / coverage / UI matrix 审计通过。此增量仍为 `local_fixture_verified_uncommitted`，五个真实 Claude operation 与 thread/tool-change 接受性继续 `live_pending`；整体目标尚未完成，不做 UI 自动化或部署测试。

Claude 单类别本地收尾复核：完整 `cargo test` 为 library 3278 passed / 1 ignored、非 library 124 + 1 + 1 passed；Clippy `--all-targets -D warnings`、rustfmt 和私有 receipt harness 离线 Node 13/13 通过。`RUN_REAL=0` 检查五个 operation 均返回 `blocked_inputs/live_pending`，未联网、未产生真实 receipt。当前工作树未提交，新增 CL-N7 差分不能伪写为 committed-target v2 observation；离线实施可转下一类别，但五个真实 operation 和 thread/tool-change 厂商接受性仍需独立验收，最终整体 review 不得据此标完成。

同日 Codex 单类别复核：推荐的 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 与 `codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192` 仍为第 18 节已审提交态，无新 committed delta。重新核对 CX-N13 在 Responses HTTP/Compact、WebSocket `response.create` 及 HTTP fallback 共用的最终清理入口，以及 CX-D3 只对官方形态客户端→非 Codex executor 的已知整数参数字段生效；CX-D4 的首帧前 EOF、fallback 与终态用例仍在目标。没有新红灯，不制造额外 wire 改写。当前工作树 Codex 关键词 Rust 407/407、私有 receipt 门禁离线 Node 13/13、Codex reference-delta `--check-sources`、Server Provider contract/coverage/UI matrix 均通过。`RUN_REAL=0` 对 `gpt_6_astra`、三个 `gpt_image_2_5` exact-model operation 与 `ws_prewarm` 分别返回 `blocked_inputs/live_pending`，没有请求真实服务；账号、Provider/Share/模型和仓库外私有 receipt 均未提供。CX-N13/CX-D3 仍是未提交工作树实现，不能伪造 committed-target v2 observation；五个真实 operation 独立 pending。下一单类别转 Cursor；不做 UI 自动化或部署测试。

同日 Cursor 单类别增量：OmniRoute 推荐参考的已提交 HEAD/tree 不变，22 项未提交 Codex 工作树内容继续排除，CUR-N2 的 no-new-wire 结论保持。独立检查本仓库发现 API Key 动态目录的发布栅栏缺口：`append_cursor_api_key_models` 用旧 Provider 快照，等待期间同一 Provider 凭据轮换后仍可把旧作用域的缓存目录写入响应。旧快照 + 旧目录 + 新凭据的确定性 fixture 先红后绿；现在进入响应前复核 Provider 类型/revision、credential generation、driver/runtime fingerprint 与静态凭据代际，漂移则跳过该目录，不引入账号池或更改 OAuth/protobuf/session wire。Cursor 关键词 305/305、完整 Rust library 3279 passed / 1 ignored、非 library 124 + 1 + 1 passed；Clippy、rustfmt、Cursor receipt Node 21/21、reference-delta `--check-sources`、Provider Phase 0 / contract / coverage / UI matrix 通过。`src/api/mod.rs` 的 Phase 0 compatibility 源码摘要已由生成脚本同步；工作树尚无提交态 implementation tree，不能伪造 v2 observation。OAuth/API Key 两条 `RUN_REAL=0` 门禁分别返回 `blocked_inputs/live_pending`，真实 receipt 独立缺失。Cursor 离线增量到此收口；下一类别为 Grok，最终整体 review 仍未完成，不做 UI 自动化或部署测试。

同日 Grok 单类别接续：推荐的 `grok2api@7c889a96` 只有已审提交态增量，`sub2api@ab99d56e` 无新提交且六项未提交 Codex 文件继续排除。目标自身的旧 token 目录请求晚返回会删除新 token 已发布的模型/能力缓存；同 ID 删除重建也不能单靠 ID 和 auth/token generation 区分账号实例。两个精确回环反例先红后绿：目录 scope 新增进程内 account incarnation，发布时比较账号实例、Provider revision、auth/token generation 与请求序号；API 返回前再核对账号实例和缓存 revision，旧结果 409 拒绝。`0.2.111`、group header、账号选择和推理 wire 均不变。

Grok 关键词 230/230，完整 `cargo test --quiet` 为 library 3282 passed / 1 ignored、非 library 124 + 1 + 1 passed；Grok receipt Node 11/11、reference-delta `--check-sources`、Provider Phase 0 / contract / coverage / UI matrix、rustfmt、Clippy `--all-targets -D warnings` 和差分空白检查通过。`RUN_REAL=0` 的 inference、media、remote_compaction 仍分别为 `blocked_inputs/live_pending`。当前新增实现尚在工作树，缺 implementation commit/tree，不能追加假的 v2 committed-target observation；GR-N4 的同账号版本/header 接受性和三项 operation 的真实 receipt 仍独立缺失。本类别离线增量到此收口；下一类别为 Kiro，八类总体目标与最终整体 review 尚未完成，继续禁止 UI 自动化和部署测试。

同日 Kiro 单类别接续：推荐的 `kiro.rs@9066e9c4` 没有新提交。复核 KI-N4 时发现目标对未显式 stop 的纯空白工具参数，收尾分支与已支持纯空白的 `stop=true` 分支不一致。双 Surface fixture 先红后绿；当前工作树在 `endEvent` 收尾把纯空白恢复为 `{}`，仍以 `TOOL_JSON_INCOMPLETE` 拒绝含非空白的半截 JSON，不改变工具名作用域、容量上限、终态或路由。Kiro 关键词 188/188；全量 Rust 在 64 MiB 测试栈为 library 3283 passed / 1 ignored、非 library 124 + 1 + 1 passed。默认栈下既有 CodeBuddy 测试发生 stack overflow，不能将首次全量运行写成绿灯；Kiro receipt Node 5/5、reference-delta `--check-sources`、Provider contract/coverage/UI matrix、Clippy `--all-targets -D warnings` 和 rustfmt 通过。

KI-N5 仍只保留 context usage 扣除输出的 shadow 对照，缺八个 auth-kind × region 的绑定账号 receipt，不改生产计量；Compact 和 shared cache 继续 disabled。Builder ID / `us-east-1` 的 `RUN_REAL=0` 门禁为 `blocked_inputs/live_pending`，其余七份 receipt 也仍缺失。本轮 KI-N4 增量未提交，不能新增假的 committed-target v2 observation；Kiro 离线修复收口后下一类别为 Qoder，最终整体 review 尚未达到完成条件，禁止 UI 自动化和部署测试。

同日 Qoder 单类别接续：最新 TokenRouter 的 `project-doc` 技能门禁仍未满足，业务增量保持 `unreviewed_skill_gate`，不读取外仓业务源码或运行其 source audit。本仓库三 rail 私有 receipt harness 的 Claude/Codex/Gemini × 流/非流工具检查却有独立红灯：六种返回 `wrong-key` 的 mock 都能凭工具名 `lookup` 写出 `tool=pass`。现只收紧 `scripts/smoke/qoder-real.mjs` 的证据门槛：验证工具 ID/完整参数和唯一预期 key，Claude SSE 合并分片并等待 block stop，Codex 使用完成态函数参数，Gemini 核对 `functionCall.args`；六个负例转绿，合法 Claude 分片正例与三 rail 正常 fixture 保持通过。既有 receipt schema v2/revision 2、生产 COSY wire、账号/站点/rail 选择和能力开关均未改。

Qoder receipt Node 21/21、CLI oracle、默认 reference-delta、Provider contract/coverage/UI matrix、脚本语法与差分空白检查通过。Global OAuth、Global PAT、CN OAuth 的 `RUN_REAL=0` 均各自为 `blocked_inputs/live_pending`，真实 receipt 缺失；默认审计不能代替受门禁的最新 TokenRouter 源码审计。新增证据门槛尚未提交，不追加假的 committed-target v2 observation。Qoder 本轮离线增量收口后下一类别为 CodeBuddy；整体目标与最终 review 仍未完成，禁止 UI 自动化和部署测试。

同日 CodeBuddy 单类别接续：推荐 `cli2api@a6502521` 未带来新 CodeBuddy wire 结论，两个未跟踪文档仍排除。独立审查发现私有 receipt 校验器只在开始读取一次 Account、三 Surface Provider 和 Share；其后目录请求期间若 token generation、Provider revision 或 Share revision 漂移，旧 scope receipt 仍会被接受。Intl/CN × 三类漂移的六个 mock 先红后绿；现在在 receipt 内容验证后再取一次完整绑定快照，重算 generation/binding digest 并与起点比较，漂移即失败关闭。正常两站 fixture 各控制面资源读取两次仍通过。这不是跨 API 的原子事务，也不改变生产转发、站点绑定、receipt schema v2/revision 2 或 CB-N4 的禁用决策。

CodeBuddy receipt Node 13/13、reference-delta `--check-sources`、Provider contract/coverage/UI matrix、脚本语法和差分空白检查通过；Intl/CN 的 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，真实私有 receipt 仍缺。本轮新增验收逻辑未提交，不能追加假的 committed-target v2 observation。CodeBuddy 离线增量暂收口后应进入跨类别整体 review，逐项核对仍缺的真实门禁与提交态证据；总体目标未完成，禁止 UI 自动化和部署测试。

### 18.6 第三轮跨类别整体复核（中期，非最终完成）

2026-10-08 当前 HEAD 为 `ac69ecb1c652c0ac924394203617df3b57fa2498`，工作树有 29 个已跟踪文件改动和 1 个未跟踪实现文件。第 18.5 节中的新修复、receipt gate 与文档尚未形成新的 implementation commit/tree，因此现有 append-only v2 audit 通过只证明**既有已提交 observation**和冻结外部 Git object 未漂移，不能证明这 30 个工作树路径已有 committed-target observation，也不能把 fixture 升级为 live。

| 类别 | 本轮可证明的本地进展 | 仍未关闭的独立条件 |
| --- | --- | --- |
| Antigravity | AG-N12 目录发布/同 ID 重建栅栏、AG-D3 列举差分已有先红后绿或明确不采纳记录 | 两条 OAuth rail、AG-N6/requestType 与 compaction 的真实接受性；新增实现的提交态证据 |
| Claude | CL-N7 续线程 alias、CL-N8 `pause_turn`、cache/tool-change 差分已离线验证 | 五个 operation 的真实 receipt，thread/beta 厂商接受性；新增实现的提交态证据 |
| Codex | CX-N13 空函数参数、CX-D3 精确整数 schema、CX-D4 终态差分已离线验证 | `gpt_6_astra`、三个 Image 2.5 模型和 WS prewarm 各自真实 receipt；新增实现的提交态证据 |
| Cursor | 推荐参考无新 committed wire；目标 API Key 动态目录旧 Provider 栅栏先红后绿 | OAuth/API Key 两 rail 真实 receipt；新增实现的提交态证据 |
| Grok | group-header 注入防护、目录旧 token/同 ID 重建发布栅栏先红后绿 | GR-N4 同账号版本/header 证据及 inference/media/remote_compaction 三项 receipt；新增实现的提交态证据 |
| Kiro | KI-N4 无参/纯空白工具终态恢复先红后绿 | KI-N5 context usage 仍仅 shadow；八个 auth-kind × region receipt、Compact/shared cache 独立启用证据及提交态证据 |
| Qoder | 三 rail receipt 的错误终态和工具参数假阳性已先红后绿 | TokenRouter 最新业务增量受 `project-doc` 技能门禁，三 rail 真实 receipt 和新增验收逻辑提交态证据 |
| CodeBuddy | CB-D3 最终 chunk 断连账务、Intl/CN receipt 末次绑定复核已先红后绿 | Intl/CN 真实 receipt、CB-N4 厂商目录/接受性，以及新增实现/验收逻辑提交态证据 |

合同现态逐份核对：八类 reference-delta 的 `realAcceptance` 主体共有 28 个 `receipt=null/live_pending`；Claude `opus_5_5` 与 Codex `gpt_6_astra` 分别在追加的 `realAcceptanceExtensions` 中各占 1 项，总计 **30 个互不继承的真实验收项**。此外 AG-N6、GR-N4、KI-N5、KI-N3/共享 cache、CB-N4 等决策仍需其专项证据或继续保持 disabled，不能把 30 个 receipt 简化为一个总开关。

本轮验证范围是当前工作树的离线回归：`RUST_MIN_STACK=67108864 cargo test --quiet` 为 library 3283 passed / 1 ignored，非 library 124 + 1 + 1 passed；`node --test scripts/audit/*.test.mjs` 为 165/165，`node --test scripts/smoke/*.test.mjs` 为 13/13。`cargo fmt --check`、Clippy `--all-targets -D warnings`、Provider Phase 0/Server contract/coverage/UI matrix、文档索引、`git diff --check` 均通过。Antigravity、Claude、Codex、Cursor、Grok、Kiro、CodeBuddy 七类 reference-delta 的 `--check-sources` 通过；Qoder 只运行不访问最新外仓的自包含默认 audit，不能把该绿灯写作最新 TokenRouter 已审。上述检查不覆盖真实厂商接受性、部署行为或 UI 自动化；后两种测试明确未执行。

因此本次是**中期 review，完成判定仍为未完成**。下一步按单类别继续处理还能离线复现的缺口；提交态 evidence 应在明确提交形成真实 Git object 后逐类追加，禁止伪造；真实账号/Router/Share/站点/operation 输入到位时逐份执行私有 receipt，不得外推。Qoder 最新源码必须等 `project-doc` 真正可用再合规补审。全部规划项与真实门禁均有权威证据后，重新做一次最终整体 review，才可考虑标记目标完成。

### 18.6 Antigravity 私有真实验收门槛 v2 接续

2026-10-08，按单类别继续 Antigravity。目标旧 `scripts/smoke/antigravity-real.mjs` 允许任意久远或超前的正数目录时间戳及任意可解析 receipt 日期；首次读取的 Account、两个 Provider 和 Share 在 receipt 接受前也不复核。两条 OAuth rail 的目录/receipt 时间异常 8 个、Account token generation / Provider revision / Share revision 漂移 6 个离线反例先红后绿。验收现要求目录不超过 2 小时、receipt 不超过 24 小时，最多容忍未来 5 分钟时钟偏差，并在接受前重读精确绑定。这是控制面末次快照栅栏，不是跨 API 原子事务，亦未改生产 Antigravity wire。

旧冻结 `realAcceptance` 的 schema/revision 1 保持不变；追加 `AG-LIVE-V2-2026-10-08` 扩展，当前 harness 只接受 schema 2 / revision 2。v2 scope digest 与 receipt 快照同时绑定两份目录的获取时间和完整目录内容 SHA-256。即使所选模型 ID 不变，目录多出一项，或 receipt 自身目录 digest 被篡改，两条 rail 共 4 个新增负例也会拒绝，不再把旧目录摘要当作当前目录。正常 fixture、时间/漂移及内容篡改测试合计 28/28；参考源对象、Provider Phase 0/coverage/UI matrix、文档索引、脚本语法与 `git diff --check` 通过。此为离线验收合同，不是 Google live 接受性；`RUN_REAL=0` 的两条 rail 均仍 `blocked_inputs/live_pending`，真实 receipt 均缺失。AG-N6/requestType、compaction 和新增逻辑的 committed-target observation 仍各待独立证据，不能沿用中期 review 的 30 项总表将其判完成。本次未提交工作树，未做 UI 自动化或部署测试。Antigravity 此项离线门槛收口；下一类仍按单类别推进，最终整体 review 尚未完成。

### 18.7 Claude 私有 receipt 末次绑定复核

2026-10-08，Claude 单类别接续。推荐 `CLIProxyAPI@0f96f568` 的已提交 HEAD 不变；这次发现的是目标自身五个 operation 验收器的时间窗口，而非新的上游 wire。原流程开始读取 Account/Provider/Share，查模型和可选套餐后直接接受 receipt。五个 operation × Account token generation、Provider revision、Share revision 共 15 个回环反例先红灯：绑定已漂移，旧 scope receipt 仍被接受。现在 receipt 内容校验后再读取精确绑定，比较 Account ID/两代 generation、Provider revision/runtime fingerprint、Share revision；任何漂移均失败关闭。五个正常 fixture 仍通过，控制面资源各读取两次，Claude receipt Node 29/29。

该末次快照不是跨 API 原子事务；既有 receipt schema v1/revision 1、套餐 projection、生产 Claude wire、账号选择与恢复预算均未改变。Claude reference-delta `--check-sources`、wire profile、Server Provider contract/coverage/UI matrix、文档索引、脚本语法和差分空白检查通过；全量 Node audit 202/202。五个 `RUN_REAL=0` 入口分别为 `blocked_inputs/live_pending`，真实 operation receipt 仍 `null/live_pending`；当前新增验收逻辑在未提交工作树，不能伪造 committed-target observation。Claude 此项离线门槛收口，下一类别继续按单类别处理；整体目标和最终 review 尚未完成，不做 UI 自动化或部署测试。

### 18.8 Codex 私有 receipt 末次绑定复核

2026-10-08，Codex 单类别接续。推荐的 `CLIProxyAPI@0f96f568` 和 `codex2api@b1bfe1b4` 提交态不变；这次是目标自身证据验收器缺口，不是新的 OpenAI wire。五个 operation 在首次读取 Account/Provider/Share 后查可选模型目录并解析 receipt，旧逻辑不再确认绑定。五类 operation × Account token generation、Provider revision、Share revision 共 15 个回环反例先复现错误接受。receipt 校验后增加同一精确绑定的末次快照，比较 Account ID/两代 generation、Provider revision/runtime fingerprint 与 Share revision；漂移即失败关闭，五个正常 fixture 保持通过且各控制面资源读取两次。Codex 私有 receipt Node 29/29。

此栅栏不保证跨 API 原子性；receipt schema v1/revision 1、生产 HTTP/WS/image wire、模型 entitlement、账号选择与恢复预算均未改。Codex reference-delta `--check-sources`、Server Provider contract/coverage/UI matrix、文档索引、脚本语法和差分空白检查通过，全量 Node audit 218/218；官方 OpenAI Responses 流式文档不能替代固定账号真实验收。五个 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`；`gpt_6_astra`、三个 Image 2.5 exact-model operation 和 `ws_prewarm` 五份真实 receipt 仍 `null/live_pending`。新增验收逻辑还在未提交工作树，不能伪造 committed-target observation。Codex 此项离线收口，下一类别仍按单类别推进，最终整体 review 未完成；禁止 UI 自动化和部署测试。

### 18.9 Cursor 双 rail receipt 与 API Key 目录门槛

2026-10-08，Cursor 单类别接续。推荐 OmniRoute 的已提交 HEAD 仍为 `443d66996d69`，22 项未提交 Codex 工作树修改不作 Cursor 证据，CUR-N2 的 no-new-wire 结论保持。本仓库双 rail receipt 验收器只在开始读取 OAuth Account、Provider、Share；随后目录与 receipt 处理期间若 OAuth token generation、API Key credential generation、Provider revision 或 Share revision 漂移，旧 scope 仍会被接受。六个精确反例先红后绿；现在 receipt 校验后末次重读同一绑定并比较账号、代际、Provider revision/runtime 与 Share revision，漂移即失败关闭。这不是跨控制面 API 的原子事务。

API Key rail 的另一组四个先红后绿反例表明，旧验收器仅凭 `*-fast` ID 出现在公共目录，就会接受 `stale=true`、超过 5 分钟、超前 10 分钟或非 `cursor_public_api` 来源的结果。现在要求精确动态目录来源、非 stale、5 分钟时限和 1 分钟未来偏差；OAuth 静态目录不套该条件。公共列表 metadata 只强化证据门槛，不能独自证明该 ID 的动态来源或厂商 entitlement，仍需两条 rail 各自真实 receipt。专项 Cursor Node 33/33，全量 Node audit 230/230；reference-delta `--check-sources`、Server Provider contract/coverage/UI matrix、文档索引、脚本语法与差分空白检查通过。OAuth/API Key 的 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`；receipt schema v2/revision 2 和生产 protobuf/session/目录发布 wire 均不变。当前新增验收逻辑未提交，不能补假的 committed-target observation。两 rail 继续 `null/live_pending`，最终整体 review 未完成，不做 UI 自动化或部署测试。

### 18.10 Grok 三项 receipt 目录与身份门槛

2026-10-08，Grok 单类别接续。推荐的 `grok2api@7c889a96`、`sub2api@ab99d56e` 提交态未变，后者六个未提交 Codex 文件排除；GR-N4 的版本/header 决策仍不得无固定账号证据就改 wire。目标三 operation 私有 receipt 原来把任何正数 `fetchedAtMs`、任意格式合法的 `source` 当作 fresh 目录，且开始读一次 Account/Provider/Share 后不做接受前复核。三项 operation × 过旧/超前/伪来源目录 9 个，加三项 × Account token generation/Provider revision/Share revision 9 个，共 18 个离线反例先红后绿。

当前门槛只接受生产目录确实返回的 `upstream`、`upstream_not_modified`、`cache_fresh`；目录非 stale、最多 2 小时、未来偏差最多 5 分钟。2 小时是私有验收门槛，不改生产缓存 TTL；超过窗口须重新取得目录证据。receipt 校验后再读同一精确绑定，比对 Account ID/两代 generation、Provider revision/runtime fingerprint 和 Share revision。正常 cache/304 来源正例与三项 operation fixture 均通过，Grok 专项 Node 34/34、全量 Node audit 253/253。末次读取不是跨 API 原子事务。生产 `0.2.111`、group header、推理/media、目录发布与 receipt schema v1/revision 1 均未动；remote compaction 仍 disabled。reference-delta `--check-sources`、Server Provider contract/coverage/UI matrix、文档索引、脚本语法和差分空白检查通过。三项 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`；三份真实 receipt 与 GR-N4 专项同账号 header/version 证据仍缺，新增验收逻辑未提交，不能伪造 committed-target observation；最终整体 review 仍未完成，禁止 UI 自动化和部署测试。

### 18.11 Kiro 八路 receipt 目录与身份门槛

2026-10-08，Kiro 单类别接续。推荐 `kiro.rs@9066e9c4` 提交态未变。目标旧八路私有 receipt 验收器把任意正数 `fetchedAtMs` 与格式合法的任意 `source` 当 fresh，fixture 所写来源也与生产 `kiro_runtime.rs` 不符；读取两份目录和 receipt 后不重读 Account、Claude/Codex Provider、Share。四 auth kind × 两 region × 四类绑定漂移共 32 个反例，八 scope × 过旧/超前/伪来源目录共 24 个反例，合计 56 个先红后绿。

当前仅接受 `kiro_list_available_models` 或 `kiro_account_cache`、`stale=false`、两份目录均在生产 5 分钟 fresh TTL 内且未来偏差不超过 1 分钟；24 小时 stale 展示缓存不得通过。receipt 校验后重读精确 Account、两 Provider 和 Share，重算并比较包含两代账号 generation、双 Provider revision/runtime fingerprint、Share revision 的绑定摘要。八路正常 fixture 与 fresh cache 正例仍通过，Kiro 专项 Node 64/64、全量 Node audit 312/312。该末次快照不保证跨 API 原子性，生产 EventStream、KI-N5 计量权威、账号/region 路由与 receipt schema v1/revision 1 不变；Compact/shared cache 仍 disabled。Kiro reference-delta `--check-sources`、Server Provider contract/coverage/UI matrix、文档索引、脚本语法和差分空白检查通过。八个 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`；八份真实 receipt 仍 `null/live_pending`，新增验收逻辑未提交，不能伪造 committed-target observation；整体目标及最终 review 未完成，不做 UI 自动化或部署测试。

### 18.12 Qoder 三 rail receipt 末次绑定复核

2026-10-08，Qoder 单类别接续。最新 TokenRouter 业务源码仍受仓库 `project-doc` 技能门禁约束，本轮没有读取，也没有运行访问该仓的 `--check-sources`；状态继续为 `unreviewed_skill_gate`，只处理本仓库验收器。旧 harness 在开始读取 Account、三份 Provider 和 Share，三 Surface 请求后只重读 Account，且允许 token refresh generation 上升；于是 Global OAuth、Global PAT、CN OAuth 各自发生 Account token 代次、Codex Provider revision 或 Share revision 漂移时，九个回环反例均错误写出混合时点 receipt。三条正常 fixture 也证实 Provider/Share 原本各只读一次。

现在写 receipt 前重读同一精确 Account、三个 Provider 和 Share，要求 Account ID、auth identity generation、token refresh generation 完全不变，并比较 Provider binding digest、各 Surface revision/runtime fingerprint digest、Share revision/identity/binding digest；漂移即拒绝落盘。九个反例先红后绿，三条正常 rail 的三类控制面资源各读两次；Qoder 专项 Node 31/31。末次快照仍不是跨 API 原子事务，不保证复核之后的外部状态不再改变。receipt schema v2/revision 2、生产 COSY wire 与 `partial_live_verified/live_pending` 决策不变。

CLI oracle、默认自包含 Qoder reference-delta、Server Provider contract/coverage/UI matrix、文档索引、脚本语法与 `git diff --check` 均通过；全量 audit Node 322/322、smoke Node 13/13。三条 `RUN_REAL=0` 入口分别仍为 `blocked_inputs/live_pending`，真实 receipt 尚缺；本轮改动未提交，不能新增假的 committed-target observation。Qoder 离线门槛此轮收口，下一类别为 CodeBuddy；八类总体目标与最终整体 review 仍未完成，禁止 UI 自动化和部署测试。

### 18.13 CodeBuddy 双站目录 fresh 证据门槛

2026-10-08，CodeBuddy 单类别接续。推荐 `cli2api@a6502521` 的已提交 HEAD/tree 未变，未跟踪 `proxy.html`、`proxy.md` 仍排除；本次不声称新的外仓 wire 差异。目标生产 `src/proxy/codebuddy_runtime.rs::CODEBUDDY_MODEL_CATALOG_TTL_MS` 规定非 stale 目录仅在 8 分钟缓存期内 fresh，超过后须重新查询或明确标为 stale；但私有 `codebuddy-real-receipt.mjs` 原允许两小时旧目录及未来五分钟时间戳。Intl/CN 两站各自的 9 分钟旧目录和超前 2 分钟目录共四个回环反例先证明旧验收器错误接受，7 分钟缓存正例保持通过。

当前验收门槛与生产 fresh TTL 对齐为 8 分钟，未来时钟偏差最多 1 分钟；接受前再次检查已绑定的三份目录仍在窗口内。四个负例转绿，双站正例保持通过，CodeBuddy 专项 Node 20/20。该改动只收紧私有 receipt 对 `fresh_catalog` 的证据，不更改生产目录 TTL、模型 allowlist、转发 wire、账号/站点路由或 receipt schema v2/revision 2；末次读取仍非跨 API 原子事务。

CodeBuddy reference-delta `--check-sources`、Server Provider contract/coverage/UI matrix、文档索引、脚本语法与 `git diff --check` 通过；全量 audit Node 329/329、smoke Node 13/13。Intl/CN 的 `RUN_REAL=0` 仍分别为 `blocked_inputs/live_pending`，两站真实 receipt 与 CB-N4 厂商目录/接受性仍缺。此轮逻辑未提交，不能伪造 committed-target observation；八类目标和最终整体 review 仍未完成，不做 UI 自动化或部署测试。

### 18.14 八类接续后的跨类别复核（中期，非最终完成）

2026-10-08，在第 18.6～18.13 节八类逐项接续后重新核对当前状态。目标 HEAD 仍为 `ac69ecb1c652c0ac924394203617df3b57fa2498`，工作树有 43 个已跟踪路径改动和 1 个未跟踪实现文件；没有新的 implementation commit/tree，故七类 `--check-sources` 通过只证明先前冻结的提交对象，不能为这些工作树改动生成 committed-target observation。七类推荐参考 checkout 的 HEAD/tree 与第 18.1 节一致；Qoder 最新 TokenRouter 仍因缺 `project-doc` 技能未审业务对象，只执行默认自包含 audit，不运行其 `--check-sources`。

本轮全量 `RUST_MIN_STACK=67108864 cargo test --quiet` 为 library 3283 passed / 1 ignored，另 124 + 1 + 1 passed；`cargo fmt --check`、`cargo check`、Clippy `--all-targets -D warnings` 均通过。Node audit 329/329、smoke 13/13；Provider contract/Phase 0/coverage/UI matrix、文档索引、七类 committed-source reference-delta、Qoder CLI oracle/自包含 delta 和 `git diff --check` 均通过。这些是当前工作树的离线回归，不是厂商真实接受性。

合同逐份计数：Antigravity 2、Claude 4、Codex 4、Cursor 2、Grok 3、Kiro 8、Qoder 3、CodeBuddy 2，主体共 28 个 `receipt=null/live_pending`；Claude Opus 5.5 与 Codex Astra 扩展各 1 个，总计 30 个独立真实项仍缺。Antigravity v2 扩展重述原两条 rail，不额外计数。AG-N6、GR-N4、KI-N5/Compact/shared cache、CB-N4 还各有专项决策证据要求，不能被 30 个 receipt 汇总值替代。

`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0 scripts/release-readiness.sh` 返回 `verificationState=blocked_inputs`、`failures=0`：八项真实连接/凭据输入缺失、部署按禁令未测；`local-contracts-unverified` 仅因该 readiness 命令显式跳过内置测试，不能抹去上段独立完成的测试。下一步仍需在明确形成真实提交对象后追加各类 committed-target 证据、在安全提供的真实账号/Router/Share 输入下逐项留存脱敏 receipt，并待 `project-doc` 可用后合规补审 Qoder；全部证据齐备才重做最终整体 review。当前完成判定为**未完成**，没有执行 UI 自动化或部署测试。

### 18.15 Antigravity 私有 receipt 路径真实位置栅栏

2026-10-08，重新按单类别处理 Antigravity。私有验收脚本原只检查 `ANTIGRAVITY_REAL_RECEIPT_FILE` 字面路径在仓库外；一个仓库外符号链接指向仓库内、内容和 scope 均合法的 receipt，仍会被接受，违反私有证据不得放在工作树的约束。单 rail 回环 fixture 先复现错误接受，再对存在的文件解析真实路径并重复仓库边界校验，后续读取也固定使用该真实路径；现在在任何控制面或目录请求前失败关闭。两条 OAuth rail 的正常 fixture 不变，Antigravity 专项 Node 29/29。

本轮没有改生产 Antigravity wire、AG-N6 requestType、compaction、receipt schema v2/revision 2 或两条 rail 的 `live_pending`。全量 audit Node 330/330、smoke Node 13/13；Antigravity reference-delta `--check-sources`、Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法及差分空白检查通过。`RUN_REAL=0` 两条 rail 均仍为 `blocked_inputs/live_pending`；没有真实 receipt。本次 JS 验收器改动未提交，不能新增假的 committed-target observation；整体目标及最终 review 未完成，未运行 UI 自动化或部署测试。

### 18.16 Claude 私有 receipt 路径真实位置栅栏

2026-10-08，Claude 单类别接续。`scripts/smoke/claude-real-receipt.mjs` 原只按字面路径要求 receipt 位于仓库外；外部符号链接指向仓库内、内容合法的 `oauth_inference` fixture 时仍错误接受。一个独立回环反例先红后绿；现在对存在的 receipt 解析真实路径，再次执行仓库边界校验，并从该真实路径读取，在任何控制面或模型请求前拒绝绕过。五个 operation 的正常 fixture 与既有 15 个绑定漂移反例保持通过，Claude 专项 Node 30/30。

这只强化私有证据存放约束，不改变 CL-N7/CL-N8 生产实现、Claude OAuth wire、receipt schema v1/revision 1 或五个 operation 的 `live_pending`。Claude reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法和差分空白检查通过；全量 audit Node 331/331、smoke Node 13/13。五个 `RUN_REAL=0` 入口均仍 `blocked_inputs/live_pending`，真实 receipt 缺失。新增 JS 逻辑尚未提交，不能追加假的 committed-target observation；整体目标及最终 review 未完成，未做 UI 自动化或部署测试。

### 18.17 Codex 私有 receipt 控制面响应大小栅栏

2026-10-08，Codex 单类别接续。`scripts/smoke/codex-real-receipt.mjs` 原先以 `response.arrayBuffer()` 等待整个控制面响应后才检查 4 MiB 上限：服务端声明超限长度或无长度地分块发送超限内容、随后保持连接不结束时，验收器会等到超时，且上限检查前已持有超额响应。两个本地 loopback 反例先复现约 5 秒等待的红灯；现在读取前拒绝已声明超限的 `Content-Length`，读取中逐块累计实际字节数并在超过 4 MiB 时中止。两例均快速、脱敏地失败关闭，正常 Codex fixture 和既有末次绑定漂移检查不变；Codex 专项 Node 32/32。

本项只约束私有 receipt 验收器的 Account/Provider/Share 等控制面响应，不改生产 Codex HTTP/WS/image wire、模型 entitlement、receipt schema v1/revision 1 或控制面 API 的跨请求原子性。全量 audit Node 334/334、smoke Node 13/13；Codex reference-delta `--check-sources`、Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法和 `git diff --check` 均通过。`gpt_6_astra`、`gpt_image_2_5`、`gpt_image_2_5_flare`、`gpt_image_2_5_sunburst`、`ws_prewarm` 五个入口分别以 `RUN_REAL=0` 返回 `blocked_inputs/live_pending`；没有发送真实请求，也没有任何真实 receipt。新增 JS 逻辑仍在未提交工作树，既有参考提交态审计不等于新实现的 committed-target observation。Codex 此轮离线收口，下一类别为 Cursor；30 个独立真实验收项及最终整体 review 仍未完成，未执行 UI 自动化或部署测试。

### 18.18 Cursor 双 rail 私有 receipt 控制面响应大小栅栏

2026-10-08，Cursor 单类别接续。推荐 OmniRoute 的已提交 HEAD/tree 仍为 `443d66996d69` / `8d1c312f61d1`；22 项未提交 Codex 工作树改动继续排除，CUR-N2 的 no-new-wire 结论不变。目标自身 `scripts/smoke/cursor-real.mjs` 在共用 `requestJson` 中先用 `response.arrayBuffer()` 读完整个 Account/Provider/Share/目录响应，随后才检查 4 MiB。OAuth 的 `/api/accounts` 声明超限长度但不结束、API Key 的 `/api/providers` 无长度分块发送超限内容后不结束，两条本地回环反例都先等待约 5 秒超时。现在已声明超限的 `Content-Length` 在读取前拒绝，实际分块字节累计一旦超过 4 MiB 即中止；两例都约 0.2 秒脱敏失败，原有两 rail 正例、绑定漂移和 API Key 目录新鲜度用例保持通过。Cursor 专项 Node 36/36。

这是私有证据验收器的资源边界，不改生产 Cursor protobuf/session/目录发布 wire、OAuth/API Key 路由、receipt schema v2/revision 2 或跨控制面 API 原子性。全量 audit Node 337/337、smoke Node 13/13；Cursor reference-delta `--check-sources`、Server Provider contract/coverage/UI matrix 通过。两条 rail 各自以 `RUN_REAL=0` 返回 `blocked_inputs/live_pending`，没有发真实请求，真实 receipt 仍各为 `null/live_pending`。此 JS 加固还在未提交工作树，既有参考提交态审计不能充作它的 committed-target observation。下一类别为 Grok；30 个独立真实验收项与最终整体 review 仍未完成，未执行 UI 自动化或部署测试。

### 18.19 Grok 三项私有 receipt 控制面响应大小栅栏

2026-10-08，Grok 单类别接续。推荐 `grok2api@7c889a96`、`sub2api@ab99d56e` 的已提交 HEAD 不变；后者六项未提交 Codex 文件排除，GR-N4 的版本/header 决策仍保持 `live_pending_no_wire_change`。目标自身 `scripts/smoke/grok-real-receipt.mjs` 的共用 `requestJson` 原先等待整份响应后才检查 4 MiB。inference 的 `/api/accounts` 声明超限长度但不结束、media 的 `/api/providers` 无长度分块发送超限内容后不结束，两条本地回环反例先各自等待约 5 秒超时。现在读取前拒绝已声明超限的 `Content-Length`，读取中逐块累计实际字节，超过 4 MiB 立即中止；两例均约 0.2 秒脱敏失败。三个 operation 的正常 fixture、目录新鲜度及末次身份漂移用例保持通过，Grok 专项 Node 37/37。

本项只修私有证据验收器的资源边界，不改生产 Grok `0.2.111` 身份、group header、推理/media/WS wire、目录发布、receipt schema v1/revision 1 或 remote compaction 的 disabled 状态。全量 audit Node 340/340、smoke Node 13/13；Grok reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix 通过。inference、media、remote_compaction 分别以 `RUN_REAL=0` 返回 `blocked_inputs/live_pending`，没有发送真实请求；三份真实 receipt 和 GR-N4 同账号版本/header 证据仍缺。新增 JS 逻辑在未提交工作树，不能以旧提交态审计充作 committed-target observation。下一类别为 Kiro；30 个独立真实验收项及最终整体 review 仍未完成，未执行 UI 自动化或部署测试。

### 18.20 Kiro 八路私有 receipt 控制面响应大小栅栏

2026-10-08，Kiro 单类别接续。推荐 `kiro.rs@9066e9c4` / tree `5d22f040` 的已提交状态不变。目标自身 `scripts/smoke/kiro-real-receipt.mjs` 在共用 `requestJson` 中先等待完整 Account/Provider/Share/两份目录响应，再检查 4 MiB。Builder ID / `us-east-1` 的 `/api/accounts` 声明超限长度但不结束、API Key / `eu-central-1` 的 `/api/providers` 无长度分块发送超限内容后不结束，两条本地回环反例先各等待约 5 秒超时。现在读取前拒绝已声明超限的 `Content-Length`，读取中逐块累计实际字节，超过 4 MiB 即中止；两例均约 0.2 秒脱敏失败。八路正常 fixture、目录时效与绑定漂移用例不变，Kiro 专项 Node 67/67。

本项只修私有证据验收器的资源边界，不改生产 Kiro/Amazon Q EventStream、KI-N5 usage authority、auth kind/region 路由、receipt schema v1/revision 1；Compact 与 shared cache 仍 disabled。全量 audit Node 343/343、smoke Node 13/13；Kiro reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix 通过。四种 auth kind × 两 region 的八个入口逐一以 `RUN_REAL=0` 返回 `blocked_inputs/live_pending`；没有真实请求，八份 receipt 仍各为 `null/live_pending`。此 JS 加固未提交，既有参考提交态审计不能代替当前实现的 committed-target observation。下一类别为 Qoder；30 个独立真实验收项及最终整体 review 仍未完成，未执行 UI 自动化或部署测试。

### 18.21 Qoder 三 rail 私有 receipt 声明长度栅栏

2026-10-08，Qoder 单类别接续。`TokenRouter@6d676f1d` 仍要求本会话不可用的 `project-doc` 技能；未读取其业务源码，也未运行访问外仓的 `--check-sources`。本项只针对本仓库 `scripts/smoke/qoder-real.mjs`：原 `readLimited` 已逐块限制 8 MiB，但若控制面声明超限 `Content-Length`、只发送少量内容且不结束，三条 rail 都会等约 5 秒超时，不能在头部已知超限时及时失败。Global OAuth、Global PAT、CN OAuth 三个 loopback 反例先红后绿；现在读取前检查声明长度并取消响应 body，三例均约 0.2 秒失败。另有 Global OAuth 的无长度分块实际超限回归，确认逐块达到上限后取消 reader；正常三 rail、多 Surface 工具/终态和末次身份绑定 fixture 保持通过。Qoder 专项 Node 36/36。

本项只提高私有验收器的资源边界，不改变生产 COSY wire、Account/Provider/Share 选择、receipt schema v2/revision 2 或三 rail 状态。全量 audit Node 348/348、smoke Node 13/13；Qoder CLI oracle、自包含 reference-delta、Server Provider contract/Phase 0/coverage/UI matrix 通过。三个 `RUN_REAL=0` 入口分别为 `blocked_inputs/live_pending`，没有真实请求或 receipt。默认 delta 审计不能证明最新 TokenRouter 业务增量已审，仍为 `unreviewed_skill_gate`；本工作树 JS 改动也尚未形成 committed-target observation。下一类别为 CodeBuddy；30 个独立真实验收项及最终整体 review 仍未完成，未执行 UI 自动化或部署测试。

### 18.22 CodeBuddy 双站私有 receipt 控制面响应大小栅栏

2026-10-08，CodeBuddy 单类别接续。推荐 `cli2api@a6502521` / tree `876656d0` 的已提交状态不变，两个未跟踪 `proxy.html`、`proxy.md` 继续排除。目标自身 `scripts/smoke/codebuddy-real-receipt.mjs` 在共用 `requestJson` 中先完整读取 Account/Provider/Share/三份目录响应，再检查 4 MiB。Intl 的 `/api/accounts` 声明超限长度但不结束、CN 的 `/api/providers` 无长度分块发送超限内容后不结束，两条本地回环反例先各等待约 5 秒超时。现在读取前拒绝已声明超限的 `Content-Length`，读取中逐块累计实际字节，超过 4 MiB 即中止；两例均约 0.2 秒脱敏失败。双站正常 fixture、末次绑定与目录 fresh TTL 用例保持通过，CodeBuddy 专项 Node 23/23。

本项只修私有证据验收器的资源边界，不改生产 CodeBuddy 转发、缓存 TTL、Intl/CN 站点绑定、receipt schema v2/revision 2；CB-N4 `deepseek-v4.1-flash` 仍 disabled。全量 audit Node 351/351、smoke Node 13/13；CodeBuddy reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix 通过。Intl/CN 各自以 `RUN_REAL=0` 返回 `blocked_inputs/live_pending`，两站真实 receipt 与 CB-N4 厂商目录/接受性证据仍缺。此 JS 加固未提交，旧参考提交态审计不能代替新的 committed-target observation。八类本轮接续均有离线进展，但 30 个独立真实验收项及最终整体 review 仍未完成；未执行 UI 自动化或部署测试。

### 18.23 Antigravity 双 rail 私有 receipt 控制面响应大小栅栏

2026-10-08，新一轮从 Antigravity 单类别开始。推荐 `CLIProxyAPI@0f96f568`、`Antigravity-Manager@b601f5e7` 的已提交状态不变；AG-N12 并发目录代际/CAS 和 AG-D3 枚举差分已有本地先红后绿或明确不采纳记录，但仍缺真实 rail 与提交态证据。本项独立修目标 `scripts/smoke/antigravity-real.mjs`：其共用 `requestJson` 原先先完整读取 Account/Provider/Share/目录响应，随后才检查 4 MiB。`antigravity_oauth` 的 `/api/accounts` 声明超限长度但不结束、`agy_oauth` 的 `/api/providers` 无长度分块发送超限内容后不结束，两条本地 loopback 反例先各等待约 5 秒超时。现在读取前拒绝已声明超限的 `Content-Length`，读取中逐块累计实际字节，超过 4 MiB 即中止；两例均约 0.2 秒脱敏失败，原有私有路径、目录内容和末次绑定 fixture 保持通过。Antigravity 专项 Node 32/32。

本项只强化私有证据验收器的资源边界，不改生产 Antigravity/AGY wire、AG-N6 requestType、AG-D3/compaction 决策或 receipt schema v2/revision 2。全量 audit Node 354/354、smoke Node 13/13；Antigravity reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix 通过。两条 rail 分别以 `RUN_REAL=0` 返回 `blocked_inputs/live_pending`，没有真实请求或 receipt。新增 JS 逻辑仍未提交，旧提交态审计不能充作它的 committed-target observation；30 个独立真实验收项和最终整体 review 仍未完成，未执行 UI 自动化或部署测试。

### 18.24 Claude 五项私有 receipt 控制面响应大小栅栏

2026-10-08，Claude 单类别接续。推荐 `CLIProxyAPI@0f96f568` 的已提交 HEAD/tree 不变；CL-N7 续线程 alias 与 CL-N8 `pause_turn` 已有本地离线实现，但真实 thread/beta 接受性及五个 operation receipt 仍缺。本项独立修 `scripts/smoke/claude-real-receipt.mjs`：旧共用 `requestJson` 在完整读取 Account/Provider/Share/目录及 plan projection 后才检查 4 MiB。`oauth_inference` 的 `/api/accounts` 声明超限长度但不结束、`opus_5_5` 的 `/api/providers` 无长度分块发送超限内容后不结束，两条 loopback 反例先各等约 5 秒超时。现读取前拒绝已声明超限的 `Content-Length`，读取中逐块累计实际字节，超过 4 MiB 即中止；两例均约 0.2 秒脱敏失败。五项 operation 的正常、私有路径与末次绑定 fixture 保持通过，Claude 专项 Node 33/33。

本项只修私有验收器的资源边界，不改生产 Claude OAuth wire、CL-N7/CL-N8 语义、plan projection 或 receipt schema v1/revision 1。全量 audit Node 357/357、smoke Node 13/13；Claude reference-delta `--check-sources`、离线 wire profile、Server Provider contract/Phase 0/coverage/UI matrix 通过。五个 operation 分别以 `RUN_REAL=0` 返回 `blocked_inputs/live_pending`，没有真实请求或 receipt。新增 JS 逻辑未提交，不能以旧参考审计充作 committed-target observation；30 个独立真实验收项及最终整体 review 仍未完成，未执行 UI 自动化或部署测试。

### 18.25 Codex 私有 receipt 静态硬链接边界

2026-10-08，Codex 单类别接续。推荐 `CLIProxyAPI@0f96f568`、`codex2api@b1bfe1b4` 的已提交状态不变。本仓库 Codex 私有 receipt 已用真实路径拒绝仓库外符号链接指向仓库内；但同一文件在仓库内外建立硬链接时，外部路径的 `realpath` 仍在仓库外，旧验收器会接受它。`gpt_6_astra` 的合法 fixture 从仓库内文件硬链接到仓库外，先错误写出 `contract_verified/live_pending`；现在对已解析文件要求 `nlink=1`，在任何控制面请求前拒绝多硬链接文件。五个 operation 正常 fixture、控制面响应上限与末次绑定用例保持通过，Codex 专项 Node 33/33。

这只加固静态私有证据文件边界，不改变生产 Codex HTTP/WS/image wire、receipt schema v1/revision 1 或五个 operation 的真实状态。它不声称解决本地文件被并发替换的竞争，也不证明部署服务的 commit 与本地 HEAD 一致。全量 audit Node 358/358、smoke Node 13/13；Codex reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix 通过。五个 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`，没有真实请求或 receipt。当前 JS 加固未提交，旧参考审计不能充作新实现的 committed-target observation；30 个独立真实验收项及最终整体 review 仍未完成，未执行 UI 自动化或部署测试。

### 18.26 Cursor 双 rail 私有 receipt 静态硬链接边界

2026-10-08，Cursor 单类别接续。推荐 OmniRoute 已提交 HEAD/tree 仍为 `443d66996d69` / `8d1c312f61d1`，22 项未提交 Codex 文件继续排除；CUR-N2 的 no-new-wire 结论不变。目标双 rail 私有 receipt 已检查仓库外路径和 `realpath`，但外部路径若与仓库内文件为硬链接，旧验收器仍把同一 inode 当作仓库外证据接受。OAuth/API Key 两个合法 fixture 各自从仓库内硬链接到仓库外，先错误写出 `contract_verified/live_pending`；现在要求已解析文件 `nlink=1`，两例均在任何控制面请求前脱敏拒绝。双 rail 正常 fixture、响应上限、绑定漂移和 API Key 目录新鲜度检查保持通过，Cursor 专项 Node 39/39。

本项仅收紧静态私有文件边界，不改生产 Cursor protobuf/session/目录发布 wire、OAuth/API Key 身份或 receipt schema v2/revision 2。它不证明并发替换文件的原子防护，也不证明部署 commit 与本地 HEAD 相同。全量 audit Node 361/361、smoke Node 13/13；Cursor reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix 通过。两条 rail 分别以 `RUN_REAL=0` 返回 `blocked_inputs/live_pending`，真实 receipt 仍各自缺失。新增 JS 逻辑未提交，不能用旧参考审计充作 committed-target observation；30 个独立真实验收项和最终整体 review 仍未完成，未执行 UI 自动化或部署测试。

### 18.27 Grok 三项私有 receipt 静态硬链接边界

2026-10-08，Grok 单类别接续。推荐 `grok2api@7c889a96`、`sub2api@ab99d56e` 的已提交状态不变，后者六项未提交 Codex 文件仍排除；GR-N4 同账号版本/header 决策仍缺真实证据。目标三项私有 receipt 已检查仓库外路径及符号链接的真实位置，但仓库内合法 fixture 与仓库外路径若是同一 inode 的硬链接，旧验收器仍会接受外部路径。inference、media、remote_compaction 三项分别用仓库内文件到仓库外的硬链接先复现错误写出 `contract_verified/live_pending`；现在对已解析文件要求 `nlink=1`，三例均在任何控制面请求前脱敏拒绝。正常 fixture、目录时效、末次身份绑定及响应大小检查保持通过，Grok 专项 Node 41/41。

本项只收紧静态私有证据文件边界，不改生产 Grok `0.2.111` 身份、group header、推理/media/WS wire、目录发布、receipt schema v1/revision 1 或 remote compaction disabled 状态。文件检查不提供并发替换的原子防护，也不证明部署 commit 与本地 HEAD 一致。全量 audit Node 365/365、smoke Node 13/13；Grok reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix 通过。三项分别以 `RUN_REAL=0` 返回 `blocked_inputs/live_pending`，没有真实请求或 receipt；GR-N4 同账号版本/header 证据仍缺。本工作树的 JS 加固未提交，不能把旧提交态审计当作新实现的 committed-target observation。下一类别为 Kiro；30 个独立真实验收项与最终整体 review 仍未完成，未做 UI 自动化或部署测试。

### 18.28 Kiro 八路私有 receipt 静态硬链接边界

2026-10-08，Kiro 单类别接续。推荐 `kiro.rs@9066e9c4` / tree `5d22f040` 的已提交状态不变，KI-N5 context usage 仍只保留 shadow 对照。目标八路私有 receipt 已检查外部路径和符号链接的真实位置，但仓库内文件与仓库外 receipt 路径共用 inode 时，旧验收器仍会接受。Builder ID、IdC、Social、API Key × `us-east-1`、`eu-central-1` 八个合法 fixture 各自从仓库内硬链接到仓库外，先全部错误写出 `contract_verified/live_pending`；现在要求已解析文件 `nlink=1`，八例均在任何控制面请求前以固定脱敏错误拒绝。八路正常 fixture、目录时效、末次绑定及响应大小用例保持通过，Kiro 专项 Node 76/76。

这只收紧静态私有文件边界，不改变生产 Kiro/Amazon Q EventStream、auth kind/region 路由、KI-N5 usage authority 或 receipt schema v1/revision 1；不能防止文件并发替换，也不能证明部署 commit 与本地 HEAD 一致。全量 audit Node 374/374、smoke Node 13/13；Kiro reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法和差分检查通过。八个入口逐一以 `RUN_REAL=0` 返回 `blocked_inputs/live_pending`，没有真实请求或 receipt；KI-N3 Compact、shared cache 继续 disabled。当前 JS 加固未提交，不能以旧提交态审计充作新实现的 committed-target observation；30 个独立真实验收项和最终整体 review 仍未完成，未做 UI 自动化或部署测试。下一类别为 Qoder。

### 18.29 Qoder 三 rail 私有 receipt 输出目录真实位置栅栏

2026-10-08，Qoder 单类别接续。推荐 TokenRouter 最新业务源码仍受本会话缺失的 `project-doc` 技能门禁约束；本轮未读取该仓业务对象，也未运行访问外仓的 `--check-sources`，最新增量保持 `unreviewed_skill_gate`。目标自身 `scripts/smoke/qoder-real.mjs` 负责**写出** receipt，原先仅按字面路径要求输出位于仓库外；仓库外目录若是指向仓库内的符号链接，Global OAuth、Global PAT、CN OAuth 三个合法 fixture 均先错误写入仓库内并报告 `contract_verified/live_pending`。现在在任何控制面请求前解析输出父目录真实位置并拒绝仓库内目标，写入前再复核一次；三例均不发请求、不产生文件。正常三 rail fixture、末次绑定、工具参数、终态和响应上限检查保持通过，Qoder 专项 Node 40/40。

这是私有证据输出位置的静态防护，不是对并发目录替换的原子保证；也不改变生产 COSY wire、三 rail 的 Account/Provider/Share 选择或 receipt schema v2/revision 2。全量 audit Node 378/378、smoke Node 13/13；Qoder CLI oracle、默认自包含 reference-delta、Server Provider contract/Phase 0/coverage/UI matrix 通过。三个 `RUN_REAL=0` 入口分别仍为 `blocked_inputs/live_pending`，没有真实请求或 receipt。默认 delta 审计不能代替最新 TokenRouter 源码补审；本工作树 JS 加固未提交，也不能用旧提交态证据冒充新实现的 committed-target observation。30 个独立真实验收项与最终整体 review 仍未完成，未做 UI 自动化或部署测试；下一类别为 CodeBuddy。

### 18.30 CodeBuddy 双站私有 receipt 静态硬链接边界

2026-10-08，CodeBuddy 单类别接续。推荐 `cli2api@a6502521` / tree `876656d0` 的已提交状态不变，未跟踪 `proxy.html`、`proxy.md` 继续排除；CB-N4 仍缺 CN 厂商目录/接受性证据。目标双站私有 receipt 已检查仓库外路径和符号链接的真实位置，但仓库内文件与仓库外路径是硬链接时，旧验收器仍会接受。Intl/CN 两个合法 fixture 各自从仓库内硬链接到仓库外，先错误写出 `contract_verified/live_pending`；现要求已解析 receipt 文件 `nlink=1`，两例均在任何控制面请求前以固定脱敏错误拒绝。双站正常 fixture、目录 fresh TTL、末次绑定和响应大小检查保持通过，CodeBuddy 专项 Node 26/26。

本项仅收紧静态私有证据文件边界，不改变生产 CodeBuddy 转发、缓存 TTL、Intl/CN 站点绑定或 receipt schema v2/revision 2；静态检查不防止并发文件替换，也不证明部署 commit 与本地 HEAD 一致。全量 audit Node 381/381、smoke Node 13/13；CodeBuddy reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix 通过。Intl/CN 各自以 `RUN_REAL=0` 返回 `blocked_inputs/live_pending`，没有真实请求或 receipt；CB-N4 `deepseek-v4.1-flash` 仍 disabled。当前 JS 加固未提交，不能把旧提交态审计当成新实现的 committed-target observation；30 个独立真实验收项及最终整体 review 仍未完成，未做 UI 自动化或部署测试。下一轮从 Antigravity 单类别继续。

### 18.31 Antigravity 双 rail 私有 receipt 静态硬链接边界

2026-10-08，Antigravity 单类别接续。推荐 `CLIProxyAPI@0f96f568`、`Antigravity-Manager@b601f5e7` 的已提交状态不变。目标私有 receipt 已按真实路径拒绝仓库外符号链接指向仓库内，但仓库内合法文件与仓库外路径共用 inode 时，旧验收器仍会接受。`antigravity_oauth`、`agy_oauth` 两条 rail 分别将仓库内 fixture 硬链接到仓库外，先错误写出 `contract_verified/live_pending`；现要求 receipt 文件 `nlink=1`，两例都在任何控制面请求前以固定脱敏错误拒绝。双 rail 正常 fixture、目录内容和时间窗口、末次绑定、响应大小用例保持通过，Antigravity 专项 Node 35/35。

本项只加固静态私有证据文件边界，不改生产 Antigravity/AGY wire、AG-N6 requestType、AG-D3/compaction 决策或 receipt schema v2/revision 2；它不防止文件并发替换，也不证明部署 commit 与本地 HEAD 一致。全量 audit Node 384/384、smoke Node 13/13；Antigravity reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix 通过。两条 rail 分别以 `RUN_REAL=0` 返回 `blocked_inputs/live_pending`，没有真实请求或 receipt；AG-N6 和 compaction 仍缺独立真实证据。当前 JS 加固未提交，不能把旧提交态审计当作新实现的 committed-target observation；30 个独立真实验收项及最终整体 review 仍未完成，未做 UI 自动化或部署测试。下一类别为 Claude。

### 18.32 Claude 五项私有 receipt 静态硬链接边界

2026-10-08，Claude 单类别接续。推荐 `CLIProxyAPI@0f96f568` / tree `f43e8e15` 的已提交状态不变；CL-N7 续线程别名和 CL-N8 `pause_turn` 已有本地离线实现，但真实 thread/beta 接受性仍缺。目标五项私有 receipt 已按真实路径拒绝仓库外符号链接指向仓库内；若仓库内文件和仓库外路径是硬链接，旧验收器仍会接受。`oauth_inference`、`max_5x_plan`、`max_20x_plan`、`fable_5_1`、`opus_5_5` 五个合法 fixture 各自从仓库内硬链接到仓库外，先全部错误写出 `contract_verified/live_pending`；现要求 receipt 文件 `nlink=1`，五例均在控制面请求前以固定脱敏错误拒绝。正常 fixture、套餐投影、绑定漂移和响应大小用例保持通过，Claude 专项 Node 39/39。

本项仅加固静态私有文件边界，不改生产 Claude OAuth wire、CL-N7/CL-N8 语义、plan projection 或 receipt schema v1/revision 1；不防止并发文件替换，也不证明部署 commit 与本地 HEAD 一致。全量 audit Node 390/390、smoke Node 13/13；Claude reference-delta `--check-sources`、离线 wire profile、Server Provider contract/Phase 0/coverage/UI matrix 通过。五项分别以 `RUN_REAL=0` 返回 `blocked_inputs/live_pending`，没有真实请求或 receipt。当前 JS 加固未提交，不能以旧提交态审计充作新实现的 committed-target observation；30 个独立真实验收项及最终整体 review 仍未完成，未做 UI 自动化或部署测试。下一类别为 Codex。

### 18.33 Codex 私有 receipt 请求期间替换栅栏

2026-10-08，Codex 单类别接续。推荐 `CLIProxyAPI@0f96f568`、`codex2api@b1bfe1b4` 的提交态不变；五个真实 operation 仍缺独立 receipt。本仓库验收器原先在请求 Account/Provider/Share 和可选模型目录之后才按路径读取 receipt；即使启动时通过路径、权限和硬链接检查，期间将无效 receipt 原子替换为同路径有效文件，旧流程也会接受后者。`gpt_6_astra`、三个 Image 2.5 exact model、`ws_prewarm` 五项各自用首个控制面请求触发替换，先全部错误写出 `contract_verified/live_pending`。现在请求前以只读文件描述符取得最多 1 MiB 的快照，并复核文件类型、dev/inode、链接数、大小和权限；后续只解析此快照。五例均拒绝请求期间出现的替代文件，正常 operation、静态硬链接、绑定漂移及响应大小用例保持通过，Codex 专项 Node 39/39。

这收紧的是私有证据读取窗口，不改生产 Codex HTTP/WS/image wire、模型 entitlement、receipt schema v1/revision 1 或跨控制面 API 原子性。它不证明文件在快照读取瞬间遭并发原位改写时也能获得原子视图，更不证明部署 commit 与本地 HEAD 一致。全量 audit Node 396/396、smoke Node 13/13；Codex reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix 通过。五个 `RUN_REAL=0` 入口仍各为 `blocked_inputs/live_pending`，没有真实请求或 receipt。新增 JS 逻辑未提交，旧参考审计不能充作新实现的 committed-target observation；30 个独立真实验收项及最终整体 review 仍未完成，未做 UI 自动化或部署测试。下一类别为 Cursor。

### 18.34 Cursor 双 rail 私有 receipt 请求期间替换栅栏

2026-10-08，Cursor 单类别接续。推荐 OmniRoute 已提交 HEAD/tree 仍为 `443d66996d69` / `8d1c312f61d1`，22 项未提交 Codex 工作树改动继续排除，CUR-N2 的 no-new-wire 结论不变。目标 OAuth/API Key 私有验收器原先启动时检查 receipt 路径、权限和硬链接，完成 Account/Provider/Share 与目录请求后才按路径读取；期间将无效 receipt 原子替换为有效文件，旧流程仍会接受。OAuth 首个 Account 请求、API Key 首个 Provider 请求分别触发替换，两条合法 fixture 均先错误写出 `contract_verified/live_pending`。现在请求前从只读文件描述符限量获取最多 1 MiB 的快照，复核文件类型、dev/inode、链接数、大小和权限；后续只解析该快照。两例均拒绝替代文件，正常双 rail、API Key 目录时效、绑定漂移和响应大小检查保持通过，Cursor 专项 Node 42/42。

本项只收紧私有证据的读取窗口，不改生产 Cursor protobuf/session/目录发布 wire、两 rail 身份或 receipt schema v2/revision 2；不承诺快照读取瞬间的并发原位改写具有原子视图，也不证明部署 commit 与本地 HEAD 一致。全量 audit Node 399/399、smoke Node 13/13；Cursor reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix 通过。两条 rail 分别以 `RUN_REAL=0` 返回 `blocked_inputs/live_pending`，没有真实请求或 receipt。新增 JS 逻辑未提交，不能把旧参考审计当作新实现的 committed-target observation；30 个独立真实验收项及最终整体 review 仍未完成，未做 UI 自动化或部署测试。下一类别为 Grok。

### 18.35 Grok 三项私有 receipt 请求期间替换栅栏

2026-10-08，Grok 单类别接续。推荐 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f`、`sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 的已提交状态不变，后者六项未提交 Codex 文件继续排除。目标验收器启动时已检查 receipt 的仓库外路径、权限和链接数，却在控制面请求和目录获取后按路径重读；inference、media、remote_compaction 分别在首个 Account 请求将无效文件原子替换为有效文件，三项旧流程均错误写出 `contract_verified/live_pending`。现在请求前用只读描述符限量读取最多 1 MiB，复核文件类型、dev/inode、链接数、大小和权限；后续仅解析这个快照。三个替换反例均失败关闭，正常 operation、静态硬链接、目录时效、末次绑定和响应大小用例保持通过，Grok 专项 Node 45/45。

本项只收紧私有证据读取窗口，不改生产 Grok `0.2.111` 身份、group header、推理/media/WS wire、目录发布、receipt schema v1/revision 1 或 remote compaction disabled 状态；快照不保证读取瞬间并发原位改写的原子视图，也不证明部署 commit 与本地 HEAD 一致。全量 audit Node 403/403、smoke Node 13/13；Grok reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法及差分空白检查通过。三个 `RUN_REAL=0` 入口仍各为 `blocked_inputs/live_pending`，没有真实请求或 receipt；GR-N4 同账号版本/header 真实证据仍缺。新增 JS 未提交，不能以旧提交态审计冒充新实现的 committed-target observation。30 个独立真实验收项及最终整体 review 仍未完成，未做 UI 自动化或部署测试；下一类别为 Kiro。

### 18.36 Kiro 八路私有 receipt 请求期间替换栅栏

2026-10-08，Kiro 单类别接续。推荐 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` / tree `5d22f040f0e4b0aa775e61547540b3c040293cd8` 的已提交状态不变。目标八路私有验收器启动时已检查 receipt 的仓库外路径、权限和硬链接，却在 Account/Provider/Share 及双目录请求之后按路径重读；Builder ID、IdC、Social、API Key × `us-east-1`、`eu-central-1` 分别在首个 Account 请求将无效文件原子替换为有效文件，旧流程八例均错误写出 `contract_verified/live_pending`。现在请求前用只读描述符限量取得最多 1 MiB 的快照，复核文件类型、dev/inode、链接数、大小和权限；后续只解析固定快照。八条替换反例均失败关闭，正常八路、静态硬链接、目录时效、末次绑定和响应大小用例保持通过，Kiro 专项 Node 85/85。

本项只收紧私有证据读取窗口，不改生产 Kiro/Amazon Q EventStream、auth kind/region 路由、KI-N5 usage authority 或 receipt schema v1/revision 1；Compact 与 shared cache 仍 disabled。快照不保证读取瞬间并发原位改写的原子视图，也不证明部署 commit 与本地 HEAD 一致。全量 audit Node 412/412、smoke Node 13/13；Kiro reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法及差分空白检查通过。八个 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`，无真实请求或 receipt。新增 JS 未提交，不以旧 committed-target observation 冒充当前实现证据；30 个独立真实验收项、KI-N5 计量权威证据及最终整体 review 仍未完成，未做 UI 自动化或部署测试。下一类别为 Qoder，但其最新 TokenRouter 业务源码仍受 `project-doc` 技能门禁约束。

### 18.37 Qoder 三 rail 私有 receipt 排他发布栅栏

2026-10-08，Qoder 单类别接续。TokenRouter 的 `project-doc` 技能在当前会话仍不可调用；未读取其业务源码或运行访问该仓的命令，最新增量保持 `unreviewed_skill_gate`。只检查目标自身 `scripts/smoke/qoder-real.mjs`：旧验收器先确认输出路径不存在，再写临时文件并用 `renameSync` 发布；若另一文件在检查后出现，重命名仍会覆盖。Global OAuth、Global PAT、CN OAuth 三条 rail 的本地预加载反例各自在临时文件写完后创建目标哨兵文件，旧流程均覆盖它并错误报告 `contract_verified/live_pending`。现以同目录硬链接排他发布，目标已存在时失败而不覆盖；仅清理本次实际创建的临时文件。三条正常 rail 的 receipt 仍为 `0600`，成功或冲突后均无残留临时文件；Qoder 专项 Node 44/44。

本项只收紧私有证据写出边界，不改生产 COSY wire、Account/Provider/Share 绑定、receipt schema v2/revision 2 或 rail/site 选择；父目录在真实路径检查与写入之间被并发替换的风险、跨 API 非原子性和部署 commit 一致性均不由此证明。全量 audit Node 416/416、smoke Node 13/13；Qoder CLI oracle、默认自包含 reference-delta、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法及差分空白检查通过。三条 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，无真实请求或 receipt；默认审计不能替代受门禁的最新 TokenRouter 源码补审。新增 JS 未提交，不能以旧 committed-target observation 冒充当前实现证据；30 个独立真实验收项及最终整体 review 仍未完成，未做 UI 自动化或部署测试。下一类别为 CodeBuddy。

### 18.38 CodeBuddy 双站私有 receipt 请求期间替换栅栏

2026-10-08，CodeBuddy 单类别接续。推荐 `cli2api@a6502521e1e509a4257153025c642240c39cd54b` / tree `876656d0780afde26af9b1ab0a87e0ea58d8c752` 的提交态未变，未跟踪 `proxy.html`、`proxy.md` 继续排除。目标 Intl/CN 验收器启动时已检查 receipt 的仓库外路径、权限和硬链接，却在 Account/Provider/Share 与三份目录请求后按路径重读；两站各自于首个 Account 请求将无效文件原子替换为有效文件，旧流程均错误写出 `contract_verified/live_pending`。现在请求前用只读描述符限量获取最多 1 MiB 快照，复核文件类型、dev/inode、链接数、大小和权限；后续只解析固定快照。两条替换反例均失败关闭，正常双站、静态硬链接、目录新鲜度、末次绑定和响应大小用例保持通过，CodeBuddy 专项 Node 29/29。

本项只收紧私有证据读取窗口，不改生产 CodeBuddy 转发、Intl/CN 站点绑定、目录 TTL、receipt schema v2/revision 2 或 CB-N4 disabled 决策；快照不保证读取瞬间并发原位改写的原子视图，也不证明部署 commit 与本地 HEAD 一致。全量 audit Node 419/419、smoke Node 13/13；CodeBuddy reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法及差分空白检查通过。Intl/CN `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，无真实请求或 receipt；CB-N4 仍缺 CN 厂商目录/接受性证据。新增 JS 未提交，不能以旧 committed-target observation 冒充当前实现证据。30 个独立真实验收项及最终整体 review 仍未完成，未做 UI 自动化或部署测试；下一步按计划进行跨类别核查，不将这轮 fixture 当成总体完成。

### 18.39 Antigravity 双 rail 私有 receipt 请求前限量快照

2026-10-08，按单类别循环回到 Antigravity。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` 的提交态未变。目标双 rail 私有验收器虽检查 receipt 仓库外真实路径、权限及单链接，却在 Account/Provider/Share 和目录请求后才按路径读取，且没有 receipt 大小上限。`antigravity_oauth`、`agy_oauth` 各自在首个 Account 请求将无效文件原子替换为有效文件，旧流程均错误写出 `contract_verified/live_pending`；两份超过 1 MiB 的文件也先触发控制面请求。现在请求前从只读文件描述符限量获取最多 1 MiB 快照，复核文件类型、dev/inode、链接数、大小和权限；后续只解析固定快照。四条反例均失败关闭，正常双 rail、静态硬链接、目录内容/时效、末次绑定和响应大小用例保持通过，Antigravity 专项 Node 41/41。

本项只收紧私有证据读取边界，不改生产 Antigravity/AGY wire、AG-N6 requestType、AG-D3/compaction 决策或 receipt schema v2/revision 2；快照不保证读取瞬间并发原位改写的原子视图，也不证明部署 commit 与本地 HEAD 一致。全量 audit Node 425/425、smoke Node 13/13；Antigravity reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法及差分空白检查通过。两条 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`，无真实请求或 receipt；AG-N6 和 compaction 仍缺独立真实证据。新增 JS 未提交，不能以旧 committed-target observation 冒充当前实现证据。30 个独立真实验收项及最终整体 review 仍未完成，未做 UI 自动化或部署测试；下一类别为 Claude。

### 18.40 Claude 五项私有 receipt 请求前限量快照

2026-10-08，Claude 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` / tree `f43e8e15ea31e3d1dd1cf83250d9fdb627c06525` 的提交态未变。目标五项私有验收器虽检查 receipt 仓库外真实路径、权限与单链接，却在 Account/Provider/Share、模型及 plan 请求后才按路径读取，且没有 receipt 大小上限。`oauth_inference`、`max_5x_plan`、`max_20x_plan`、`fable_5_1`、`opus_5_5` 各自在首个 Account 请求将无效文件原子替换为有效文件，旧流程全部错误写出 `contract_verified/live_pending`；五份超过 1 MiB 的文件也先触发控制面请求。现在请求前用只读描述符限量取得最多 1 MiB 快照，复核文件类型、dev/inode、链接数、大小和权限；后续只解析固定快照。十条反例均失败关闭，正常五项、静态硬链接、plan projection、末次绑定和响应大小用例保持通过，Claude 专项 Node 51/51。

本项只收紧私有证据读取边界，不改生产 Claude OAuth wire、CL-N7/CL-N8 语义、plan projection 或 receipt schema v1/revision 1；快照不保证读取瞬间并发原位改写的原子视图，也不证明部署 commit 与本地 HEAD 一致。全量 audit Node 437/437、smoke Node 13/13；Claude reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法及差分空白检查通过。五项 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，无真实请求或 receipt；续线程及 `pause_turn` 的厂商接受性仍缺独立证据。新增 JS 未提交，不能以旧 committed-target observation 冒充当前实现证据。30 个独立真实验收项及最终整体 review 仍未完成，未做 UI 自动化或部署测试；下一类别为 Codex。

### 18.41 Codex Astra 与 WS prewarm 账号 manifest 验收栅栏

2026-10-08，Codex 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192` 的提交态未变。复核发现目标普通 `/v1/models` 列表可包含 `gpt-6-astra` 内置冷启动兼容项，不能独自证明绑定账号 manifest 的授权；旧 `gpt_6_astra` 与 `ws_prewarm` 私有验收器却仅核对普通列表模型 ID。两项“普通列表有、账号 manifest 无”的回环 fixture 均先错误写出 `contract_verified/live_pending`。现额外经同一 Share 的允许路径 `/v1/models?client_version=0.144.1` 读取 Server 转发的账号 manifest，要求 `models[*].slug` 有且仅有一个精确模型。缺失/重复四个反例均失败关闭，普通目录、完整 receipt 和末次绑定检查仍保留；三个 Image 2.5 操作不增加 manifest 请求。

固定查询版本与当前 `src/codex_identity.rs::DEFAULT_CODEX_VERSION` 一致并有测试锚定，不证明运行中动态同步版本或真实 entitlement；Router Share 不放行 `/backend-api/codex/models`，故只使用既有 `/v1/models` 查询分派，不改 Router、生产 Codex HTTP/WS/image wire、模型 entitlement 规则或 receipt schema v1/revision 1。Codex 专项 Node 45/45、全量 audit Node 443/443、smoke Node 13/13；Codex reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法及差分空白检查通过。五项 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，无真实请求或 receipt；新增 JS 未提交，不能以旧 committed-target observation 冒充当前实现证据。30 个独立真实验收项及最终整体 review 仍未完成，未做 UI 自动化或部署测试；下一类别为 Cursor。

### 18.42 Cursor OAuth 目录权威边界复核

2026-10-08，Cursor 单类别接续。推荐的 `OmniRoute@443d66996d69` / tree `8d1c312f61d1` 已提交对象未变；其 22 项工作树内容继续排除。对目标 `src/api/models.rs::openai_model_list`、`src/proxy/cursor/model.rs::resolve_cursor_model_with_catalog`、`src/api/mod.rs::proxy_models_for_selection` 与双 rail 私有验收器逐项核对：OAuth 的 `/v1/models` 来自 Provider 配置及内置 Cursor 别名，未带账号动态目录来源/时间戳；`*-fast` 可作为请求 selector，但列表命中本身不证明该 OAuth 账号具备厂商 entitlement。API Key 则通过精确凭据作用域的 `cursor_public_api` 动态目录发布，并已有 source、stale 与 5 分钟新鲜度验收。两 rail 的目录权威不同，不能把 API Key 的 metadata 规则直接套到 OAuth，也不能把 OAuth 静态目录升级为真实授权证据。

现有 OAuth 验收仍要求精确 Account/Provider/Share 代际、请求前私有 receipt 快照、22 项检查、10 份 body hash、5 项测量和末次绑定复核；这些都是离线验收结构门槛，最终账号接受性仍须仓库外真实 receipt。未发现新的 committed Cursor wire 或可复现生产缺口，故不制造代码改动。Cursor 专项 Node 42/42，reference-delta `--check-sources` 通过；两条 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`，且当前环境没有真实验收输入。CUR-N1 OAuth/API Key 继续分别 `receipt=null/live_pending`，最终整体 review 仍待 30 项真实证据和专项门槛；未做 UI 自动化或部署测试。下一单类别为 Grok。

### 18.43 Grok 账号自定义头的身份命名空间栅栏

2026-10-08，Grok 单类别接续。推荐 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f` 的已提交实现仍以 `x-grok-client-mode`、`x-grok-session-id`、`x-grok-req-id`、`x-grok-agent-id` 等 `x-grok-*` 头参与自身请求身份；`sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 无新提交，其六项未提交 Codex 文件排除。目标此前只逐个拒绝少量 Grok 账号 `extraHeaders`，虽然已封锁 `x-grok-conv-group-id`，仍允许账号手工注入 `X-Grok-Client-Mode: headless` 等未审查身份头。实际账号头合并的定点测试先复现错误接受，再将精确 `grok_oauth` 的整个 `x-grok-*` 命名空间交给代理控制；原有 `x-xai-token-auth`、`x-authenticateresponse` 禁止项不变，非 Grok Provider 不受此分支影响。正常的 `x-enterprise-sso` 仍允许，默认生产请求不新增任何 Grok 头。

修复只阻断账号配置绕过 GR-N4 header 门槛，不证明厂商接受 `1.0.40`/其他版本或 group header，也不改 `0.2.111`、请求体、目录、HTTP/WS/media wire、receipt schema 与 remote compaction disabled 决策。Grok Rust 231/231、全量 Rust library 3284 passed / 1 ignored，其他目标 124 + 1 + 1 passed；Grok receipt Node 45/45、Clippy `--all-targets -D warnings`、rustfmt、Grok reference-delta `--check-sources`、Provider Phase 0/contract/coverage/UI matrix 均通过。三项 `RUN_REAL=0` 仍分别为 `blocked_inputs/live_pending`；GR-N4 同账号 catalog/HTTP/WS 版本及 header 接受性与三项 operation 私有 receipt 继续缺失。当前实现未提交，不能伪造 committed-target observation；最终整体 review 仍未完成，未做 UI 自动化或部署测试。下一单类别为 Kiro。

### 18.44 Kiro 八路真实 receipt 的认证方式与运行区域绑定

2026-10-08，Kiro 单类别接续。推荐 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` / tree `5d22f040f0e4b0aa775e61547540b3c040293cd8` 的已提交状态未变。目标八份 receipt 虽在文件及 scope digest 中写入所选 `authKind`/`region`，公开 Account 视图却只给 token 存在性和 `tokenType`；旧验收器无法验证 Builder ID/IdC/Social 真实分流，也不能确认账号实际运行区域。两条回环反例把同一 Account 投影改为别的 auth kind 或 region，旧流程均错误接受。现由 Server 控制面只公开 Kiro 专属 `kiroCredentialScope.authKind/runtimeRegion`：认证方式复用 Kiro refresh dispatch 的解析，区域复用生产出站的 operational runtime identity；不暴露 profile ARN、raw profile、token 或机器身份。八路验收要求两个字段与选定 scope 严格相等，缺字段、无效运行身份及任何不匹配均失败关闭；文件 receipt schema v1/revision 1 不变。

KI-N5 的 context usage 扣减仍只做 shadow，不因该作用域投影改变生产计量；Kiro/Amazon Q Compact 与 shared cache 仍 disabled。两条反例先红后绿，另有旧服务缺字段的 fail-closed 用例；八路正常 fixture、目录时效及代际漂移保持通过。Kiro receipt Node 89/89、全量 Node audit 447/447、Kiro Rust 190/190、Account 投影与 auth-kind 定点 Rust 2/2；全量 Rust library 3286 passed / 1 ignored，其他目标 124 + 1 + 1 passed。Clippy `--all-targets -D warnings`、rustfmt、Kiro reference-delta `--check-sources`、Provider Phase 0/Server contract/coverage/UI matrix、文档索引及差分空白检查均通过。八个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，真实 Account/region receipt 仍分别缺失，不能以 fixture、控制面投影或参考源码冒充厂商接受性。当前增量未提交，不写假的 committed-target observation；未做 UI 自动化或部署测试。下一单类别为 Qoder，其最新 TokenRouter 源码仍受 `project-doc` 技能门槛约束。

### 18.45 Qoder 三 rail 真实 receipt 的站点与凭据类型绑定

2026-10-08，Qoder 单类别接续。推荐 TokenRouter 最新业务源码仍因当前会话无法调用其要求的 `project-doc` 技能而未读；没有运行访问该仓的 `--check-sources`，最新增量保持 `unreviewed_skill_gate`。目标三 rail 验收器原先仅凭 `qoder-{site}-` Account ID 前缀和 token 存在性判断站点/凭据类型，不能证明生产 profile 的 `site`、`credentialRail`。Global OAuth、Global PAT、CN OAuth 的回环 fixture 分别构造错 rail、缺投影、错站点，旧验收器都错误写出 `contract_verified/live_pending` receipt。现由 Server 仅对通过 `QoderAccountProfile::parse` 验证的 Qoder Account 发布脱敏 `qoderCredentialScope.site/credentialRail`；验收器要求与所选 rail/site 精确相等，旧服务缺字段也失败关闭，且在数据面请求前拒绝。投影测试确认不泄露 UID、machine ID 或 PAT；三条反例先红后绿。

本项不改变 COSY wire、账号路由/凭据恢复、receipt schema v2/revision 2 或任何真实 rail 状态。Qoder receipt Node 48/48、Qoder Rust 76/76、全量 audit Node 451/451、smoke Node 13/13；全量 Rust 在默认测试线程栈下于一条 CodeBuddy 测试发生 stack overflow，以 `RUST_MIN_STACK=16777216` 重跑为 library 3287 passed / 1 ignored，其他目标 124 + 1 + 1 passed。Clippy `--all-targets -D warnings`、rustfmt、Qoder CLI oracle、默认自包含 reference-delta、Provider Phase 0/Server contract/coverage/UI matrix、文档索引、脚本语法及差分空白检查均通过。三个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，无真实请求或 receipt。控制面投影加 loopback fixture 不能证明登录、PAT exchange 或厂商接受性；Global OAuth、Global PAT、CN OAuth 的独立真实 receipt 仍缺。当前工作树未提交，不伪造 committed-target observation；未做 UI 自动化或部署测试。下一单类别为 CodeBuddy。

### 18.46 CodeBuddy 双站真实 receipt 的 Account profile 站点绑定

2026-10-08，CodeBuddy 单类别接续。推荐 `cli2api@a6502521e1e509a4257153025c642240c39cd54b` / tree `876656d0780afde26af9b1ab0a87e0ea58d8c752` 的提交态不变；未跟踪 `proxy.html`、`proxy.md` 排除。参考凭据以 domain 区分 CN/Global ChatBase，而目标生产 profile 把 site 与受控 domain 共同用于身份/端点选择。目标双站私有验收器此前只把脚本所选 `intl/cn` 写入 scope digest 和 receipt，却没有核对选定 Account 的 profile site。Intl/CN 各自的错站点、缺投影和验收末次读取站点漂移共六条回环反例先错误写出 `contract_verified/live_pending`；现由 Server 仅对通过 `CodeBuddyAccountProfile::parse` 验证的 Account 发布脱敏 `codebuddyCredentialScope.site`，validator 在首末两次 Account 读取都要求与所选站点精确相等，旧服务缺字段失败关闭。投影定点测试确认不泄露 domain、UID 或 token。

这是控制面证据门槛，不改变 CodeBuddy 生产请求、Intl/CN 站点路由、目录 TTL、receipt schema v2/revision 2 或 CB-N4 disabled 决策。CodeBuddy receipt Node 36/36、关键词 Rust 72/72、全量 audit Node 458/458、smoke Node 13/13；`RUST_MIN_STACK=16777216 cargo test --all-targets --quiet` 为 library 3288 passed / 1 ignored，其他目标 124 + 1 + 1 passed。Clippy `--all-targets -D warnings`、rustfmt、CodeBuddy reference-delta `--check-sources`、Server Provider contract/coverage/UI matrix、文档索引、脚本语法及差分空白检查均通过。Intl/CN 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，无真实请求或 receipt。两站仍须各自提供完整真实 receipt，fixture 不证明厂商接受性；当前工作树未提交，不能用旧 committed-target observation 充作新增实现证据。未做 UI 自动化或部署测试。下一单类别按循环回到 Antigravity。

### 18.47 Antigravity 双 rail 真实 receipt 的 OAuth refresh 凭据门槛

2026-10-08，按单类别循环回到 Antigravity。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 的 Antigravity OAuth token response 明确区分 access/refresh token；`Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` 的既有提交态审计不变。目标真实验收含 `same_account_first_401_recovery`，旧 `scripts/smoke/antigravity-real.mjs::validateAccount` 却只要求 access token，缺 refresh token 的 Account 也能通过并宣称该恢复检查完成。`antigravity_oauth`、`agy_oauth` 各自初始缺 refresh token 或末次读取时丢失该凭据，共四个回环反例先错误接受 `contract_verified/live_pending`。现首末两次 Account 快照都要求 `hasRefreshToken===true`；初始缺失在目录请求前失败，末次丢失在 receipt 接受前失败。正常双 rail fixture、目录快照、Provider/Share/代际漂移检查均保持通过。

此项只收紧私有验收器的凭据存在性证据，不证明 refresh token 有效、401 重放得到厂商接受，也不改变生产 Antigravity/AGY wire、AG-N6 requestType、AG-D3/compaction 决策或 receipt schema v2/revision 2。Antigravity receipt Node 46/46、全量 audit Node 463/463、smoke Node 13/13；参考 delta `--check-sources`、Server Provider contract/coverage/UI matrix、文档索引、脚本语法及差分空白检查通过。两条 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`，没有真实请求或 receipt。当前 JS 增量未提交，不能用旧 committed-target observation 冒充新验收逻辑；30 个独立真实项和最终整体 review 仍未完成，未做 UI 自动化或部署测试。下一单类别为 Claude。

### 18.48 Claude 四项恢复/套餐 receipt 的凭据能力门槛

2026-10-08，Claude 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 的 Claude OAuth refresh 路径以独立 refresh token 发起交换；目标自身又明确区分 `refreshable_oauth` 与 `access_only_setup_token`，后者能做部分推理但不进行 token refresh，quota/profile 403 只降级 enrichment。旧五项私有验收器仅检查 access token：`oauth_inference` 即使要求 `same_account_first_401_recovery`，Max 5x/20x 与 Fable 5.1 即使要求 fresh plan，仍会接受 access-only、缺能力投影或缺 refresh token 的 Account。四项 × 初始 access-only、缺能力、缺 refresh、验收后能力漂移、验收后 refresh 凭据消失共 20 个回环反例先全部错误接受。现这四项在首末两次 Account 快照都要求 `credentialCapability=refreshable_oauth` 与 `hasRefreshToken=true`；Opus 5.5 没有这组恢复/套餐检查，access-only 正例仍通过，不误封其合法推理路径。

这只提高私有 receipt 的账号凭据拓扑门槛，不证明 token 实际可刷新、套餐真实权益或厂商接受 CL-N7/CL-N8，也不改变生产 Claude OAuth wire、plan projection、receipt schema v1/revision 1 和五项独立 live 状态。Claude receipt Node 73/73、全量 audit Node 485/485、smoke Node 13/13；Claude reference-delta `--check-sources`、离线 wire profile、Server Provider contract/coverage/UI matrix、文档索引、脚本语法、rustfmt、`cargo check --lib` 与差分空白检查均通过。五项 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，没有真实请求或 receipt。当前 JS 改动未提交，不能将旧 committed-target observation 记为新逻辑证据；真实 operation receipt 继续各自 `live_pending`。未做 UI 自动化或部署测试。下一单类别为 Codex。

### 18.49 Codex 真实 manifest 的签名 Share / Provider 作用域核对

2026-10-08，Codex 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192` 的提交态未变。核查确认生产 `forward_codex_models_manifest` 已从 Router 签名 Share 解析固定 Provider/Account；此前疑点不是随机选号。真正的薄弱点在私有验收器：Astra 与 WS prewarm 的普通模型目录请求虽带 `providerId`，manifest 请求却只有 `client_version`。如果提供了另一 Share 的 Router token 且其账号也有同名模型，脚本不能证明 manifest 来自声明的 Share/Provider。两项“请求必须声明所选 Share/Provider”回环用例先红（旧请求缺参数）；现验收器在 manifest 查询中发送 `expectedShareId/expectedProviderId`，Server 选出签名 Share 的实际 Provider 后、上游请求前核对，不匹配即返回冲突。可选参数不转发上游，普通客户端保持原行为；receipt schema v1/revision 1 不变。

Codex receipt Node 48/48、全量 Node audit 488/488、smoke Node 13/13；Rust 全量 `RUST_MIN_STACK=16777216 cargo test --all-targets --quiet` 为 library 3289 passed / 1 ignored，其余目标 124 + 1 + 1 passed；`cargo check --lib`、Clippy `--all-targets -D warnings`、rustfmt、Codex reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引及差分空白检查通过。此检查只证明测试样本中请求携带预期 ID，Server 对不匹配会拒绝；不证明 Router token 实际指向哪份真实 Share、部署 commit 或厂商 entitlement。五项真实 operation receipt 仍缺，不可由 fixture 冒充。当前工作树未提交，不能将旧 committed-target observation 当成本轮实现证据；30 个独立真实项和最终整体 review 仍未完成，未做 UI 自动化或部署测试。下一单类别为 Cursor。

### 18.50 Cursor 双 rail 模型目录的签名 Share / Provider 作用域核对

2026-10-08，Cursor 单类别接续。推荐 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` / tree `8d1c312f61d115767c9478416cb039750eaf113a` 的已提交 Cursor wire 路径无新差异，22 项未提交 Codex 文件继续排除，CUR-N2 保持 `reviewed_no_wire_delta`。目标 `/v1/models` 已按 Router 签名 Share 选择 Provider，而旧双 rail 验收请求仅带 `app/providerId`，后者只是脚本声明，不参与服务端选择；若 Router token 指向另一 Share 且其目录有同名 `*-fast` ID，验收器无法证明所选绑定。OAuth、API Key 两条正常回环 fixture 加入预期 Share/Provider 参数断言后先红。现脚本发送 `expectedShareId/expectedProviderId`；服务端在校验签名 Share 并解析实际 Provider 后、执行目录工作前逐项比对，错误作用域返回冲突。签名 Router ingress 的端到端测试覆盖匹配返回与错 Share/错 Provider 两种拒绝；普通客户端不带参数时行为不变。

此门槛不会把 OAuth 的静态别名当作真实 entitlement；API Key 仍要求精确凭据作用域、`cursor_public_api` 来源和新鲜时限。它不更改 Cursor protobuf/session/目录发布 wire、两 rail 身份或 receipt schema v2/revision 2，也不证明 Router token、部署 commit 或厂商接受性。Cursor receipt Node 42/42、全量 Node audit 488/488、smoke Node 13/13；Rust 全量 `RUST_MIN_STACK=16777216 cargo test --all-targets --quiet` 为 library 3291 passed / 1 ignored，其余目标 124 + 1 + 1 passed；`cargo check --lib`、Clippy `--all-targets -D warnings`、rustfmt、Cursor reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引与差分空白检查通过。OAuth/API Key 的 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，两份真实 receipt 仍各自缺失。当前工作树未提交，不能将旧 committed-target observation 冒充本轮实现证据；30 个独立真实项和最终整体 review 仍未完成，未做 UI 自动化或部署测试。下一单类别为 Grok。

### 18.51 Grok 三项真实目录验收的签名绑定核对

2026-10-08，Grok 单类别接续。推荐 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f`、`sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 的已提交状态不变；后者六项未提交 Codex 文件排除。参考 sub2api 的 Grok model sync 显式按 Account 构造访问凭据；目标 Server 的 `/v1/models` 则按 Router 签名 Share 选择 Grok Provider/Account，不使用普通 `providerId` 查询来选择。旧 inference、media、remote_compaction 私有验收器只带 `app/providerId`，Router token 若属于另一 Share 且目录有同名模型，不能证明所选绑定。三项正常回环 fixture 加入预期 Share/Provider 参数断言后均先红；现脚本发送 `expectedShareId/expectedProviderId`，复用上一轮已通过签名 ingress 端到端测试的 Server 目录栅栏，在目录处理前拒绝错误 Share/Provider。receipt schema v1/revision 1 不变。

本项只加强三份私有目录证据，不将目录命中当作真实厂商 entitlement，也不更改 Grok 生产 HTTP/WS/media wire、默认 `0.2.111`、group header 或 remote compaction disabled 决策。GR-N4 仍须同一固定 Account 的 catalog/HTTP/WS 版本与 header 接受/拒绝记录，不能由此查询代替。Grok receipt Node 45/45、全量 Node audit 488/488、smoke Node 13/13；Grok reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、Rust 签名目录路由定点测试、rustfmt 与差分空白检查通过。三项 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，无真实请求或 receipt。当前工作树未提交，不能补写虚构的 committed-target observation；30 个独立真实项和最终整体 review 仍未完成，未做 UI 自动化或部署测试。下一单类别为 Kiro。

### 18.52 Kiro 八路双目录的签名 Share / App Provider 验收绑定

2026-10-08，Kiro 单类别接续。推荐 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 的提交态未变，原有 KI-N4/KI-N5 差异结论也不变。目标的八份 auth-kind×region 私有 receipt 各自要求同一 Share 下 Claude、Codex 两份 fresh catalog；服务端目录按 Router 签名 Share 与 App 选 Provider，旧验收器只在查询中写普通 `app/providerId`，并不能证明 token 指向 receipt 所选 Share。八路各自的 Claude/Codex 请求缺少预期绑定参数，独立回环子测试先全部红。现每条目录请求带 `expectedShareId` 与该 App 的 `expectedProviderId`，复用已由签名 Router ingress 端到端测试证明的 Server 目录栅栏；测试另外要求同一 scope 确实各请求一次 Claude 和 Codex，不允许同一 App 双次冒充双目录。普通客户端无需这些参数，receipt schema v1/revision 1 不变。

本项只是私有目录证据门槛，不把 `kiroCredentialScope` 投影、目录模型存在或参考源码当作真实厂商接受性；KI-N5 context usage 继续 shadow，Kiro/Amazon Q Compact 与 shared cache 继续 disabled。Kiro receipt Node 97/97、全量 Node audit 496/496、smoke Node 13/13；Kiro reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、签名目录路由 Rust 定点测试、rustfmt 与差分空白检查均通过。本轮只改 JS 与文档，未重跑无变化的全量 Rust 套件。八个 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，八份真实 receipt 仍独立缺失。当前工作树未提交，不补伪 committed-target observation；30 个独立真实项和最终整体 review 仍未完成，未做 UI 自动化或部署测试。下一单类别为 Qoder，其最新 TokenRouter 业务源码仍受 `project-doc` 技能门槛约束。

### 18.53 Qoder 三 rail 三 Surface 目录的签名绑定核对

2026-10-08，Qoder 单类别接续。推荐 TokenRouter 最新业务源码依旧要求本会话不可用的 `project-doc` 技能；没有读取该仓业务对象，也没有运行访问外仓的 `--check-sources`，最新增量仍为 `unreviewed_skill_gate`。只检查目标自身：Global OAuth、Global PAT、CN OAuth 私有 receipt 各请求 Claude/Codex/Gemini 三份新鲜目录，但旧验收器只送 `app/providerId`；生产 `/v1/models` 实际先从 Router 签名 Share 和 App 选择 Provider，普通 `providerId` 不参与该选择。若 token 指向其他 Share 且目录有同名模型，旧请求不能证明 receipt 所声明的绑定。三个 rail 的正常回环 fixture 逐 App 增加预期 Share/Provider 查询断言后均先红；现在验收器发送 `expectedShareId` 与对应 App 的 `expectedProviderId`，借用已有签名 ingress 端到端测试覆盖的服务端匹配/冲突栅栏。每条 rail 还断言三 App 各请求一次，避免重复请求一类目录冒充三份。

本项只收紧私有目录证据，不改变生产 COSY wire、账号/站点/rail 选择或 receipt schema v2/revision 2；目录绑定也不是厂商 entitlement 或跨 API 原子快照。Qoder 专项 Node 48/48、全量 audit Node 496/496、smoke Node 13/13、签名目录路由 Rust 定点测试、rustfmt、Qoder CLI oracle 与默认自包含 reference-delta、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法及差分空白检查均通过；未运行受技能门禁限制的外仓 `--check-sources`。三个 `RUN_REAL=0` 入口各自仍为 `blocked_inputs/live_pending`，三条真实 receipt 分别缺失。当前 JS/文档增量未提交，不能用旧 committed-target observation 代表当前工作树；最终整体 review 仍未完成，未做 UI 自动化或部署测试。下一单类别为 CodeBuddy。

### 18.54 CodeBuddy 双站三 Surface 目录的签名 Share / Provider 验收绑定

2026-10-08，CodeBuddy 单类别接续。推荐 `cli2api@a6502521e1e509a4257153025c642240c39cd54b` / tree `876656d0780afde26af9b1ab0a87e0ea58d8c752` 的提交态未变，未跟踪 `proxy.html`、`proxy.md` 继续排除。参考 Gateway 的公开 `/v1/models` 是展示目录聚合，不是目标 Server 的签名 Share 绑定证明。目标 Intl/CN 私有 receipt validator 虽分别检查三个 Provider 与 Share 的控制面绑定，三份目录请求却仅传 `app/providerId`；生产 `/v1/models` 实际从 Router 签名 Share 和 App 选 Provider，不由普通 `providerId` 查询决定。若 Router token 指向另一 Share 且有同名模型，旧脚本不能证明目录属于 receipt 声称的绑定。Intl/CN 正常 fixture 增加逐 App 预期 Share/Provider 请求断言后双站均先红；现在请求带 `expectedShareId/expectedProviderId`，复用服务端已有的签名 ingress 匹配/冲突栅栏。每站另要求 Claude/Codex/Gemini 各请求一次，不能重复一类目录冒充三份。

这只增强私有目录证据，不改变生产 CodeBuddy wire、站点/账号选择、目录 TTL 或 receipt schema v2/revision 2；也不证明厂商 entitlement 或跨 API 原子快照。CodeBuddy 专项 Node 38/38、全量 audit Node 498/498、smoke Node 13/13、签名目录路由 Rust 定点测试、rustfmt、CodeBuddy reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法及差分空白检查均通过。Intl/CN 的 `RUN_REAL=0` 各自仍为 `blocked_inputs/live_pending`，真实 receipt 及 CB-N4 厂商目录/接受性仍缺，`deepseek-v4.1-flash` 继续 disabled。当前工作树未提交，不能用既有 committed-target observation 冒充本轮实现证据；最终整体 review 仍未完成，未做 UI 自动化或部署测试。下一单类别按循环回到 Antigravity。

### 18.55 Antigravity 双 rail 双目录的签名 Share / Provider 验收绑定

2026-10-08，按循环回到 Antigravity。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` 的提交态未变；既有 AG-N12/AG-D3 离线结论仍有效。本项核查目标自身私有 receipt：`antigravity_oauth`、`agy_oauth` 各要求 Claude/Gemini 两份新鲜目录，但旧请求只带 `app/providerId`。Server `/v1/models` 先按 Router 签名 Share 与 App 选 Provider，普通 `providerId` 查询不决定选择；如果 token 指向另一 Share 且目录有同名模型，旧验收无法证明所选 Share/Provider。双 rail 正常回环 fixture 对每 App 增加预期 Share/Provider 查询断言后均先红；现在请求带 `expectedShareId/expectedProviderId`，使用已有签名 ingress 匹配/冲突栅栏，且每条 rail 要求 Claude/Gemini 各请求一次。

本项只增强私有目录证据，不改变生产 Antigravity/AGY wire、AG-N6 requestType、AG-D3/compaction 决策或 receipt schema v2/revision 2；目录绑定也不证明 Google 厂商 entitlement 或跨 API 原子快照。Antigravity 专项 Node 46/46、全量 audit Node 498/498、smoke Node 13/13、签名目录路由 Rust 定点测试、rustfmt、Antigravity reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法和差分空白检查均通过。`antigravity_oauth`、`agy_oauth` 的 `RUN_REAL=0` 分别为 `blocked_inputs/live_pending`；两条真实 receipt 与 AG-N6/compaction 专项接受性仍缺。当前 JS/文档增量未提交，不能用旧 committed-target observation 冒充本轮实现证据；最终整体 review 仍未完成，未做 UI 自动化或部署测试。下一单类别为 Claude。

### 18.56 Claude 五 operation 模型目录的签名 Share / Provider 验收绑定

2026-10-08，Claude 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` / tree `f43e8e15ea31e3d1dd1cf83250d9fdb627c06525` 的提交态未变，CL-N7/CL-N8 离线结论不变。目标五项私有 receipt validator 都请求一次 `/v1/models`，旧查询只有 `app=claude` 和普通 `providerId`；生产 Server 却先按 Router 签名 Share/App 选 Provider，不使用普通 `providerId` 选择。若 token 属于另一 Share 而静态目录同名，旧验收无法证明所选 operation 的目录作用域。`oauth_inference`、Max 5x、Max 20x、Fable 5.1、Opus 5.5 五个独立正常 fixture 增加“请求包含所选 Share/Provider”断言后均先红；现在请求带 `expectedShareId/expectedProviderId`，使用已有签名 ingress 匹配/冲突栅栏，每项也要求恰好一次目录请求。

本项只增强私有目录路由证据，不改变 Claude OAuth 生产 wire、续线程、`pause_turn`、plan projection 或 receipt schema v1/revision 1；静态目录命中不证明真实订阅 entitlement，也不证明跨 API 原子快照。Claude 专项 Node 73/73、全量 audit Node 498/498、smoke Node 13/13、签名目录路由 Rust 定点测试、rustfmt、Claude reference-delta `--check-sources`、离线 wire profile、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法和差分空白检查均通过。五项 `RUN_REAL=0` 入口各自仍为 `blocked_inputs/live_pending`；真实 receipt 与 thread/beta 厂商接受性分别缺失。当前 JS/文档增量未提交，不能用旧 committed-target observation 代表本轮实现；最终整体 review 仍未完成，未做 UI 自动化或部署测试。下一单类别为 Codex。

### 18.57 Codex Astra/WS 前置普通目录的签名 Share / Provider 验收绑定

2026-10-08，Codex 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192` 的已提交状态不变。目标 `gpt_6_astra` 与 `ws_prewarm` 私有验收已有签名绑定账号 manifest 查询及其 `expectedShareId/expectedProviderId` 栅栏，但两项在 manifest 前的普通 `/v1/models?app=codex` 仍只写普通 `providerId`；Server 实际按 Router 签名 Share 选 Provider，不由该查询参数决定。若 token 指向另一 Share 且目录有同名模型，旧前置目录不证明所选作用域。两项“普通目录也须声明所选 Share/Provider”的独立回环测试先红；现在两条普通目录请求补上预期 ID，并要求各恰好一次，复用服务端已有签名 ingress 匹配/冲突测试。

本项只补齐普通目录与账号 manifest 的一致验收作用域，不改生产 Codex HTTP/WS/Image wire、manifest 上游参数、receipt schema v1/revision 1 或三项 Images disabled 决策。官方 [OpenAI Docs 的 List models](https://developers.openai.com/api/reference/resources/models/methods/list) 仅描述平台模型列表，不是 ChatGPT 订阅 entitlement 或 Router token 的证明。Codex 专项 Node 51/51、全量 audit Node 501/501、smoke Node 13/13、签名目录路由 Rust 定点测试、rustfmt、Codex reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法和差分空白检查均通过。五项 `RUN_REAL=0` 各自仍为 `blocked_inputs/live_pending`，真实 receipt 均缺；当前 JS/文档未提交，不能用旧 committed-target observation 冒充本轮实现。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Cursor。

### 18.58 Cursor API Key 动态目录的接受前 TTL 复核

2026-10-08，Cursor 单类别接续。推荐 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 的提交态未变，22 项未提交 Codex 文件继续排除，CUR-N2 `reviewed_no_wire_delta` 不变。目标 OAuth/API Key 两 rail 私有验收已核对 Router 签名 Share/Provider；API Key 目录也要求 `cursor_public_api`、非 stale 和五分钟 TTL，但旧脚本只在取到目录时检查一次，之后解析 receipt 并末次读取 Provider/Share。一个目录获取时距过期还差一秒、末次 Share 响应延迟 1.5 秒的本地 fixture 先错误输出 `contract_verified/live_pending`。现在把 API Key 时间戳判定收敛为同一谓词，获取时和末次绑定复核后各检查一次，过期即拒绝；OAuth 的静态别名目录不套动态 TTL。Cursor 专项 Node 43/43。

这仅收紧私有验收时效，不修改生产 Cursor protobuf/session/目录发布 wire、两 rail 身份或 receipt schema v2/revision 2；末次快照仍不是跨 API 原子事务。Cursor 专项 Node 43/43、全量 audit Node 502/502、smoke Node 13/13、Cursor reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法和差分空白检查均通过；本轮只有 JS/文档改动，未重跑无变化的全量 Rust。OAuth/API Key 的 `RUN_REAL=0` 各自仍为 `blocked_inputs/live_pending`，真实 receipt 分别缺失。当前 JS/文档未提交，不能用旧 committed-target observation 冒充本轮实现；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Grok。

### 18.59 Grok 三项私有目录的接受前时效复核

2026-10-08，Grok 单类别接续。推荐 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f`、`sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 的已提交状态不变；后者未提交 Codex 文件继续排除。目标 inference、media、remote_compaction 私有验收原先只在取得目录时检查两小时新鲜窗口，之后解析 receipt 并末次复核 Account/Provider/Share。如果目录在此期间过期，旧流程仍会接受。三项各以距过期一秒的目录、延迟 1.5 秒的末次 Share 响应构造独立回环反例，先复现错误接受；现复用同一时间谓词，在末次绑定复核之后再检查目录时间，三项均失败关闭，Grok 专项 Node 49/49。

这仅收紧私有证据的接受时效，不改变生产 Grok 目录 TTL、HTTP/WS/media wire、默认 `0.2.111`、group header、receipt schema v1/revision 1 或 remote compaction disabled。末次控制面读取并非跨 API 原子事务，离线 fixture 不证明真实 xAI entitlement。Grok 专项 Node 49/49、全量 audit Node 506/506、smoke Node 13/13；Grok reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 和差分空白检查均通过。本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。inference、media、remote_compaction 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，三份真实 receipt 与 GR-N4 同账号版本/header 接受性仍缺。当前工作树未提交，不能把旧 committed-target observation 当作本轮实现证据；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Kiro。

### 18.60 Kiro 八路双目录的接受前时效复核

2026-10-08，Kiro 单类别接续。推荐 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 的提交态不变，KI-N5 context usage 仍仅作 shadow。目标八个 auth-kind×region 私有 receipt 各用 Claude/Codex 两份五分钟新鲜目录，但旧验收器只在取得目录时核对时间，之后解析 receipt 并末次复核 Account、双 Provider、Share。每个 scope 分别让 Claude 或 Codex 目录在取得时距过期一秒，延迟末次 Share 响应 1.5 秒；16 个本地回环反例先全部错误接受。现在初次与末次复核共用五分钟/未来一分钟时间谓词，末次绑定读取后分别复核两份目录，16 例均失败关闭，Kiro 专项 Node 114/114。

本项只收紧私有验收时效，不改变生产 Kiro/Amazon Q EventStream、目录 TTL、auth kind/region 路由、KI-N5 计量权威或 receipt schema v1/revision 1；Compact 与 shared cache 仍 disabled。末次控制面读取不构成跨 API 原子事务，也不证明真实厂商接受性。Kiro 专项 Node 114/114、全量 audit Node 523/523、smoke Node 13/13；Kiro reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 和差分空白检查均通过。本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。八个 `RUN_REAL=0` 入口逐一为 `blocked_inputs/live_pending`，八份真实 receipt 和 KI-N5 专项证据仍缺。当前工作树未提交，不能用旧 committed-target observation 代表新逻辑；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Qoder，其最新 TokenRouter 业务源码仍受缺失的 `project-doc` 技能门禁。

### 18.61 Qoder 三 rail 三 Surface 目录的 receipt 发布前时效复核

2026-10-08，Qoder 单类别接续。推荐 TokenRouter 最新业务源码仍要求本会话不可用的 `project-doc` 技能；本项没有读取其业务对象，也没有运行访问外仓的 `--check-sources`，最新增量仍为 `unreviewed_skill_gate`。只检查目标自己的 Global OAuth、Global PAT、CN OAuth happy-path receipt 发布器：三 Surface 目录在取得时已要求两小时内新鲜，但随后还执行 quota、六个数据面请求及末次 Account/三 Provider/Share 复核，旧流程不再检查目录时间。每条 rail 让 Claude、Codex、Gemini 之一在取得时距过期 1.2 秒、末次 Share 响应延迟 2 秒；九个独立回环反例先全部错误写出 receipt。现在获取与发布前共用时间谓词，写文件前重查三份目录；任一过期便拒绝落盘，Qoder 专项 Node 58/58。

这只收紧私有 happy-path 证据时效，不改变生产 COSY wire、目录 TTL、rail/site/Account 选择或 receipt schema v2/revision 2；末次读取不是跨 API 原子事务，也不证明上游厂商接受性。Global OAuth、Global PAT、CN OAuth 的真实 receipt 及登录/轮换、权威空目录和受控 401 等独立门槛仍缺，happy-path 即使真实成功也只能 `partial_live_verified/live_pending`。Qoder 专项 Node 58/58、全量 audit Node 533/533、smoke Node 13/13；CLI oracle、自包含默认 reference-delta、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过。没有运行受技能门禁约束的外仓 `--check-sources`；本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。三条 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，无真实请求或 receipt。当前工作树未提交，不能用旧 committed-target observation 代表新逻辑；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 CodeBuddy。

### 18.62 CodeBuddy Intl/CN 私有 receipt 的最终接受时效复核

2026-10-08，CodeBuddy 单类别接续。推荐 `cli2api@a6502521e1e509a4257153025c642240c39cd54b` 的已提交状态未变，未跟踪 `proxy.html`、`proxy.md` 继续排除；本项没有新的厂商 wire 推断。目标三份目录已在末次绑定复核后重查八分钟 TTL，但私有 receipt 的 `recordedAt` 只在内容校验时检查 24 小时窗口，之后还重读 Account/Provider/Share。Intl、CN 各以距过期 1.2 秒的 receipt 与延迟 2 秒的末次 Share 响应构造本地回环反例，先均错误输出 `contract_verified/live_pending`。现在内容校验和末次绑定复核后共用同一 receipt 时间谓词，过期即脱敏拒绝；CodeBuddy 专项 Node 41/41。

这只收紧私有证据时效，不更改生产 CodeBuddy wire、目录 TTL、Intl/CN 身份、receipt schema v2/revision 2 或 CB-N4 `deepseek-v4.1-flash` disabled 决策。末次快照不是跨 API 原子事务，也不证明厂商接受性。CodeBuddy 专项 Node 41/41、全量 audit Node 536/536、smoke Node 13/13；CodeBuddy reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过。本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。Intl/CN 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，两站真实 receipt 和 CB-N4 CN 目录/接受性证据仍缺。当前工作树未提交，不能用旧 committed-target observation 冒充本轮实现；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别按循环回到 Antigravity。

### 18.63 Antigravity/AGY 双目录与 receipt 的最终接受时效复核

2026-10-08，按循环回到 Antigravity。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` 的已提交状态不变；本项不从外仓推断新 Google wire。目标 `antigravity_oauth`、`agy_oauth` 的 v2 私有 receipt 已在取得 Claude/Gemini 目录时检查两小时窗口、内容校验时检查 receipt 24 小时窗口，但之后还进行末次 Account/Provider/Share 复核，不再查证据时效。两条 rail 分别使 Claude/Gemini 某一目录或 receipt 在开始时距过期 1.2 秒，延迟末次 Share 响应 2 秒；六个独立回环反例先全部错误接受。现在复用同一目录与 receipt 时间谓词，在最终绑定读取后以共同接受时刻核对三份证据，六例均失败关闭，Antigravity 专项 Node 53/53。

本项只提高私有验收时效，不改变生产 Antigravity/AGY wire、AG-N6 requestType、AG-D3/compaction、目录发布或 receipt schema v2/revision 2；末次读取不是跨 API 原子事务，离线 fixture 不能证明 Google 接受性。Antigravity 专项 Node 53/53、全量 audit Node 543/543、smoke Node 13/13；Antigravity reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过。本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。两条 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`；两份真实 receipt、AG-N6 和 compaction 专项接受性及新实现提交态证据仍缺。当前工作树未提交，不能把旧 committed-target observation 当作本轮实现；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Claude。

### 18.64 Claude 五 operation receipt 与套餐证据的最终接受时效复核

2026-10-08，Claude 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 的已提交状态未变，CL-N7/CL-N8 的离线差异结论不变。本仓库五项私有 receipt 已在内容校验时要求 `recordedAt` 处于 24 小时窗口，Max 5x/20x 与 Fable 5.1 还在强制 quota refresh 后要求 canonical plan `observedAt` 处于 15 分钟窗口，但最后会重读 Account/Provider/Share，旧流程在这段时间内不再检查证据时效。五份 receipt、三份 plan 各设为距过期 1.2 秒，并延迟末次 Share 响应 2 秒；八个独立本地反例先全部错误接受。现在初次与末次接受共用时间谓词，在最终绑定读取后以同一时刻核对 receipt 以及适用 operation 的 plan；八例均失败关闭，Claude 专项 Node 82/82。Opus 5.5 的 access-only 路径不被错误套用套餐门槛。

这只收紧私有证据时效，不改变生产 Claude OAuth wire、续线程/`pause_turn`、计划投影或 receipt schema v1/revision 1；末次读取不是跨 API 原子事务，也不证明厂商接受性。Claude 专项 Node 82/82、全量 audit Node 552/552、smoke Node 13/13；Claude reference-delta `--check-sources`、离线 wire profile、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过。本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。五项 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，五份真实 receipt 和 CL-N7/CL-N8 接受性仍独立缺失。当前工作树未提交，不能用旧 committed-target observation 代表本轮实现；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Codex。

### 18.65 Codex 五 operation 私有 receipt 的最终接受时效复核

2026-10-08，Codex 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192` 的已提交状态不变，本项不推导新的 OpenAI wire。目标 Astra、三个 Image 2.5 变体、WS prewarm 的私有 receipt 原先只在内容校验时检查 `recordedAt` 的 24 小时窗口，随后还会末次重读 Account/Provider/Share。五项各以距过期 1.2 秒的 receipt、延迟 2 秒的末次 Share 响应构造回环反例，旧流程五例全部错误接受。现在复用同一时间谓词，在末次绑定读取后再次核对 receipt，五例均脱敏失败关闭，Codex 专项 Node 57/57。

这只收紧私有证据接受时效，不改变生产 Codex HTTP/WS/Image wire、receipt schema v1/revision 1 或 Images/WS prewarm 的 disabled/未启用决策；末次读取不是跨 API 原子事务，离线 fixture 不证明真实账号 entitlement 或性能收益。Codex 专项 Node 57/57、全量 audit Node 558/558、smoke Node 13/13；Codex reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过。本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。五项 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，五份独立真实 receipt 仍缺。当前工作树未提交，不能以旧 committed-target observation 冒充新逻辑；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Cursor。

### 18.66 Cursor OAuth/API Key receipt 的最终接受时效复核

2026-10-08，Cursor 单类别接续。推荐 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 的已提交状态不变，22 项未提交 Codex 文件继续排除，CUR-N2 `reviewed_no_wire_delta` 不变。目标 API Key 动态目录已在末次绑定复核后重查五分钟 TTL，但 OAuth/API Key 私有 receipt 的 `recordedAt` 仍只在内容校验时检查 24 小时窗口。两 rail 各以距过期 1.2 秒的 receipt、延迟 2 秒的末次 Share 响应构造回环反例，旧流程均错误接受。现在两 rail 的 receipt 在末次绑定读取后再检查，API Key 目录与 receipt 使用同一接受时刻；两例脱敏失败关闭，Cursor 专项 Node 46/46。

这只收紧私有证据时效，不改变生产 Cursor protobuf/session、两 rail 身份、目录发布或 receipt schema v2/revision 2；OAuth 静态目录不套用 API Key 动态 TTL。末次读取不是跨 API 原子事务，fixture 不证明真实厂商 entitlement。Cursor 专项 Node 46/46、全量 audit Node 561/561、smoke Node 13/13；Cursor reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过。本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。两 rail `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，两份真实 receipt 仍缺。当前工作树未提交，不能用旧 committed-target observation 代表新逻辑；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Grok。

### 18.67 Grok 三 operation 私有 receipt 的最终接受时效复核

2026-10-08，Grok 单类别接续。推荐 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f`、`sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 的已提交状态未变；后者未提交 Codex 文件仍排除。目标 inference、media、remote_compaction 的目录证据已在末次绑定读取后重查两小时窗口，但 receipt 的 `recordedAt` 仍只在内容校验时检查 24 小时窗口。三项分别设为距过期 1.2 秒的 receipt，末次 Share 响应延迟 2 秒；旧流程三例全部错误接受。现在初次与末次复核共用 receipt 时间谓词，并以同一接受时刻核对目录和 receipt；三例均脱敏失败关闭，Grok 专项 Node 53/53。

这仅收紧私有证据时效，不改变生产 Grok CLI 默认 `0.2.111`、group header、HTTP/WS/media wire、目录 TTL、receipt schema v1/revision 1 或 remote compaction disabled。末次快照不是跨 API 原子事务，离线 fixture 不证明真实 xAI entitlement。Grok 专项 Node 53/53、全量 audit Node 565/565、smoke Node 13/13；Grok reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过。本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。三项 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，GR-N4 同账号版本/header 接受性和三份真实 receipt 仍缺。当前工作树未提交，不能以旧 committed-target observation 冒充新逻辑；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Kiro。

### 18.68 Kiro 八路私有 receipt 的最终接受时效复核

2026-10-08，Kiro 单类别接续。推荐 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 的已提交状态未变，KI-N5 context usage 仍仅 shadow。目标八个 auth-kind×region scope 的 Claude/Codex 目录已在末次绑定读取后重查五分钟窗口，但 receipt `recordedAt` 只在内容校验时检查 24 小时窗口。Builder ID、IdC、Social、API Key × `us-east-1`、`eu-central-1` 各把 receipt 设为距过期 1.2 秒，并延迟末次 Share 响应 2 秒；旧流程八例均错误接受。现在初次与末次复核共用 receipt 时间谓词，在最终绑定读取后以同一接受时刻核对两份目录与 receipt；八例均脱敏失败关闭，Kiro 专项 Node 123/123。

本项只收紧私有证据时效，不改变生产 Kiro/Amazon Q EventStream、auth kind/region 路由、KI-N5 计量权威或 receipt schema v1/revision 1；Compact/shared cache 继续 disabled。末次读取不是跨 API 原子事务，离线 fixture 不证明厂商接受性。Kiro 专项 Node 123/123、全量 audit Node 574/574、smoke Node 13/13；Kiro reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过。本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。八个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，八份真实 receipt 与 KI-N5 专项证据仍缺。当前工作树未提交，不能以旧 committed-target observation 代表新逻辑；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Qoder，其最新 TokenRouter 源码仍受 `project-doc` 技能门禁。

### 18.69 Qoder 三 rail 私有 receipt 临时写入后的目录时效复核

2026-10-08，Qoder 单类别接续。推荐 TokenRouter 最新业务源码仍要求本会话不可用的 `project-doc` 技能；没有读取该仓业务对象或运行访问外仓的 `--check-sources`，最新增量保持 `unreviewed_skill_gate`。目标 Global OAuth、Global PAT、CN OAuth 的 receipt 原已在末次绑定后重查三份目录时效，但随后仍需写临时文件、设权限和排他发布。三条 rail 各把 Claude 目录设为距两小时上限 1.2 秒，并让临时文件写入耗时 2 秒；旧流程三例均错误写出 `contract_verified/live_pending` receipt。现在保留写入前检查，并在临时文件写完、设好 `0600` 权限之后、硬链接排他发布之前用同一时间谓词再检查；三例都拒绝发布并清理临时文件，正常三 rail 和已有排他发布 fixture 保持通过，Qoder 专项 Node 62/62。

本项仅收紧私有 happy-path 证据发布门槛，不改变生产 COSY wire、目录 TTL、Account/Provider/Share 选择或 receipt schema v2/revision 2；检查与硬链接之间不是跨 API/文件系统原子快照，也不证明真实厂商接受性。Qoder 专项 Node 62/62、全量 audit Node 578/578、smoke Node 13/13；Qoder CLI oracle、默认自包含 reference-delta、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过。未运行受技能门禁限制的外仓 `--check-sources`；本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。三个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，Global OAuth、Global PAT、CN OAuth 的三份真实 receipt 与登录/轮换、权威空目录、受控两段 401 等独立门槛仍缺。当前工作树未提交，不能以旧 committed-target observation 代表新逻辑；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 CodeBuddy。

### 18.70 CodeBuddy Intl/CN 私有 receipt 读取期间原位改写栅栏

2026-10-08，CodeBuddy 单类别接续。推荐 `cli2api@a6502521e1e509a4257153025c642240c39cd54b` 的已提交状态未变，两个未跟踪 `proxy.html`、`proxy.md` 继续排除；本项不推导新的厂商 wire。目标私有 receipt 已在控制面请求前通过只读描述符限量读取，但只检查初始文件身份、读满与 EOF。Intl/CN 各在首次读取有效字节后、EOF 检查前把同 inode 文件等长原位覆盖并改变 mtime；旧流程均继续使用旧字节，错误输出 `contract_verified/live_pending`。现在同一描述符在读取前后比较 dev/inode、链接数、大小、权限及纳秒级 mtime/ctime；两例在任何控制面请求前脱敏失败，正常双站与已有文件替换/硬链接、目录时效、末次绑定 fixture 均通过，CodeBuddy 专项 Node 44/44。

本项只收紧私有证据文件的快照稳定性，不改变生产 CodeBuddy wire、Intl/CN 站点身份、Account/Provider/Share 选择、目录 TTL、receipt schema v2/revision 2 或 CB-N4 `deepseek-v4.1-flash` disabled 决策；元数据复原与并发精确竞态不由此证明，也不是厂商接受性。CodeBuddy 专项 Node 44/44、全量 audit Node 581/581、smoke Node 13/13；CodeBuddy reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过。本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。Intl/CN 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，两站真实 receipt 与 CB-N4 CN 目录/接受性证据仍缺。当前工作树未提交，不能用旧 committed-target observation 代表新逻辑；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别按循环回到 Antigravity。

### 18.71 Antigravity/AGY 双 rail 私有 receipt 读取期间原位改写栅栏

2026-10-08，按循环回到 Antigravity。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` 的已提交状态未变；本项没有新的 Google wire 推断。目标双 rail 私有 receipt 已在控制面请求前限量快照，但只核对初始文件身份、读满与 EOF。`antigravity_oauth`、`agy_oauth` 各在首次读取有效字节后、EOF 检查前把同 inode 文件等长原位覆盖并改变 mtime；旧流程两例均继续使用旧字节，错误输出 `contract_verified/live_pending`。现在同一只读描述符在读取前后比较 dev/inode、链接数、大小、权限及纳秒级 mtime/ctime；两例在任何控制面请求前脱敏失败，正常双 rail 和已有文件替换/硬链接、目录时效、末次绑定 fixture 保持通过，Antigravity 专项 Node 56/56。

本项只收紧私有证据文件快照稳定性，不改变生产 Antigravity/AGY wire、AG-N6 requestType、AG-D3/compaction、目录发布或 receipt schema v2/revision 2；元数据复原与并发精确竞态不由此证明，也不构成真实 Google 接受性。Antigravity 专项 Node 56/56、全量 audit Node 584/584、smoke Node 13/13；Antigravity reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过。本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。两条 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，两份真实 receipt、AG-N6 和 compaction 专项证据仍缺。当前工作树未提交，不能以旧 committed-target observation 代表新逻辑；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Claude。

### 18.72 Claude 五 operation 私有 receipt 读取期间原位改写栅栏

2026-10-08，Claude 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 的已提交状态未变，CL-N7/CL-N8 的离线结论不变。目标五项 receipt 已在控制面请求前限量快照，但只检查初始文件身份、读满与 EOF。`oauth_inference`、Max 5x、Max 20x、Fable 5.1、Opus 5.5 各在首次读取有效字节后、EOF 检查前把同 inode 文件等长覆盖并改变 mtime；旧流程五例均继续使用旧字节，错误输出 `contract_verified/live_pending`。现在同一只读描述符在读取前后比较 dev/inode、链接数、大小、权限及纳秒级 mtime/ctime；五例均在任何控制面请求前脱敏失败，正常五项与已有文件替换/硬链接、plan projection、末次绑定 fixture 保持通过，Claude 专项 Node 88/88。

本项只收紧私有证据文件快照稳定性，不改变生产 Claude OAuth wire、CL-N7/CL-N8、plan projection 或 receipt schema v1/revision 1；元数据复原与并发精确竞态不由此证明，也不构成 Anthropic 接受性。Claude 专项 Node 88/88、全量 audit Node 590/590、smoke Node 13/13；Claude reference-delta `--check-sources`、离线 wire profile、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过。本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。五项 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，五份真实 receipt 及续线程/`pause_turn` 的厂商接受性仍缺。当前工作树未提交，不能以旧 committed-target observation 代表新逻辑；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Codex。

### 18.73 Codex 五 operation 私有 receipt 读取期间原位改写栅栏

2026-10-08，Codex 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192` 的已提交状态不变，本项不推导新 OpenAI wire。目标五项 receipt 已在控制面请求前限量快照，但旧逻辑只检查初始文件身份、读满和 EOF。`gpt_6_astra`、三个 Image 2.5 变体、`ws_prewarm` 各在首次读取有效字节后、EOF 前把同 inode 文件等长原位覆盖并改变 mtime；旧流程五例均继续用旧字节错误输出 `contract_verified/live_pending`。现在同一只读描述符在读取前后比较 dev/inode、链接数、大小、权限与纳秒级 mtime/ctime；五例在任何控制面请求前脱敏失败，正常五项与既有文件替换/硬链接、时效、末次绑定 fixture 保持通过。

本项仅收紧私有证据文件快照稳定性，不改变生产 Codex HTTP/WS/Image wire、receipt schema v1/revision 1 或 Images/WS prewarm disabled 决策；元数据复原与精确并发竞态下的原子快照不由此证明，也不是实际账号 entitlement。Codex 专项 Node 63/63、全量 audit Node 596/596、smoke Node 13/13；Codex reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过。本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。五项 `RUN_REAL=0` 入口各自仍为 `blocked_inputs/live_pending`，五份独立真实 receipt 仍缺。当前工作树未提交，不能以旧 committed-target observation 冒充本轮实现；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Cursor。

### 18.74 Cursor OAuth/API Key 私有 receipt 读取期间原位改写栅栏

2026-10-08，Cursor 单类别接续。推荐 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 的已提交 HEAD 未变，22 项未提交 Codex 文件继续排除，CUR-N2 `reviewed_no_wire_delta` 结论不变。本项只检查目标自身私有 validator：OAuth/API Key receipt 原已在控制面请求前限量快照，但仅核对初始身份、读满和 EOF。两 rail 各在首次读取有效字节后、EOF 前把同 inode 文件等长原位覆盖并改变 mtime；旧流程均继续使用旧字节错误输出 `contract_verified/live_pending`。现在同一只读描述符在读取前后比较 dev/inode、链接数、大小、权限及纳秒级 mtime/ctime；两例在任何控制面请求前脱敏失败，正常双 rail 与已有路径替换/硬链接、目录时效、末次绑定 fixture 保持通过。

本项只收紧私有证据快照稳定性，不改变生产 Cursor protobuf/session/目录发布 wire、OAuth/API Key 身份或 receipt schema v2/revision 2；元数据复原和精确并发竞态下的原子快照不由此证明，也不是厂商 entitlement。Cursor 专项 Node 49/49、全量 audit Node 599/599、smoke Node 13/13；Cursor reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过。本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。OAuth、API Key 的 `RUN_REAL=0` 入口各自仍为 `blocked_inputs/live_pending`，两份真实 receipt 分别缺失。当前工作树未提交，不能用旧 committed-target observation 代表本轮实现；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Grok。

### 18.75 Grok 三 operation 私有 receipt 读取期间原位改写栅栏

2026-10-08，Grok 单类别接续。推荐 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f`、`sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 的已提交 HEAD 不变，本项不从外仓推断新的 xAI wire。目标 inference、media、remote_compaction 私有 receipt 原已在控制面请求前限量快照，但仅检查初始身份、读满与 EOF。三项各在首次读取有效字节后、EOF 前把同 inode 文件等长原位覆盖并改变 mtime；旧流程均继续使用旧字节错误输出 `contract_verified/live_pending`。现在同一只读描述符在读取前后比较 dev/inode、链接数、大小、权限及纳秒级 mtime/ctime；三例均在任何控制面请求前脱敏失败，正常三项与既有路径替换/硬链接、目录时效、末次绑定 fixture 保持通过。

本项只收紧私有证据快照稳定性，不改变生产 Grok CLI 默认 `0.2.111`、group header、HTTP/WS/media wire、receipt schema v1/revision 1 或 remote compaction disabled 决策；元数据复原与精确并发竞态下的原子快照不由此证明，也不构成真实 xAI entitlement。Grok 专项 Node 57/57、全量 audit Node 603/603、smoke Node 13/13；Grok reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过。本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。三项 `RUN_REAL=0` 入口各自仍为 `blocked_inputs/live_pending`；三份真实 receipt 与 GR-N4 同账号版本/header 接受性证据仍缺。当前工作树未提交，不能用旧 committed-target observation 代表本轮实现；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Kiro。

### 18.76 Kiro 八路私有 receipt 读取期间原位改写栅栏

2026-10-08，Kiro 单类别接续。推荐 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 的已提交 HEAD 不变，本项不从外仓推断新的 EventStream wire。目标 Builder ID、IdC、Social、API Key × `us-east-1`、`eu-central-1` 八个私有 receipt 原已在控制面请求前限量快照，但只核对初始身份、读满及 EOF。每个 scope 在首次读取有效字节后、EOF 前把同 inode 文件等长原位覆盖并改变 mtime；旧流程八例均继续使用旧字节错误输出 `contract_verified/live_pending`。现在同一只读描述符在读取前后比较 dev/inode、链接数、大小、权限和纳秒级 mtime/ctime；八例在控制面请求前脱敏失败，正常八路与既有路径替换/硬链接、双目录时效、末次绑定 fixture 保持通过。

本项只收紧私有证据快照稳定性，不改变生产 Kiro/Amazon Q EventStream、auth kind/region 路由、KI-N5 usage authority、receipt schema v1/revision 1 或 Compact/shared cache disabled 决策；元数据复原及精确并发竞态下的原子快照不由此证明，也不构成厂商接受性。Kiro 专项 Node 132/132、全量 audit Node 612/612、smoke Node 13/13；Kiro reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过。本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。八个 `RUN_REAL=0` 入口各自仍为 `blocked_inputs/live_pending`；八份真实 receipt 和 KI-N5 专项证据仍缺。当前工作树未提交，不能用旧 committed-target observation 代表本轮实现；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Qoder，其最新 TokenRouter 业务源码仍受 `project-doc` 技能门禁。

### 18.77 Qoder 三 rail 私有 receipt 父目录交换栅栏

2026-10-08，Qoder 单类别接续。推荐 TokenRouter 仓库的 `AGENTS.md` 要求当前会话先调用不可用的 `project-doc` 技能；本项没有读取其业务源码、执行仓库命令或运行外仓 `--check-sources`，最新增量继续 `unreviewed_skill_gate`。只检查本仓库自己的 Global OAuth、Global PAT、CN OAuth receipt 发布器：旧逻辑在真实路径检查后仍用字面父目录写临时文件、做排他硬链接。三条 rail 各让仓库外符号链接父目录在首次临时文件写入前改指仓库内；旧流程均把 receipt 写进仓库并错误报告 `contract_verified/live_pending`。现在打开解析后的仓库外目录，通过 Linux `/proc/self/fd` 将临时文件与最终硬链接锚定于同一目录描述符；写入前、链接前及链接后复核配置路径与目录 inode、仓库外真实位置。三例写入期交换、三例链接后交换均失败且清除本次文件，正常三 rail、排他发布与目录时效 fixture 保持通过；缺少 Linux 描述符锚定时在控制面请求前失败关闭。

本项只收紧私有证据输出位置，不改变生产 COSY wire、Account/Provider/Share、site/rail 选择或 receipt schema v2/revision 2。目录 inode 本身被并发移动、恶意元数据复原或末次检查之后再次漂移仍不由此获得原子保证；fixture 不证明真实厂商接受性。Qoder 专项 Node 70/70、全量 audit Node 620/620、smoke Node 13/13；CLI oracle、默认自包含 reference-delta、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过。没有运行受 `project-doc` 技能门禁约束的外仓 `--check-sources`；本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。三个 `RUN_REAL=0` 入口各自仍为 `blocked_inputs/live_pending`，Global OAuth、Global PAT、CN OAuth 三份真实 receipt 与登录/轮换、权威空目录、受控 401 等独立门槛仍缺。当前工作树未提交，不能用旧 committed-target observation 代表本轮实现；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 CodeBuddy。

### 18.78 CodeBuddy Intl/CN 私有 receipt 最终文件身份复核

2026-10-08，CodeBuddy 单类别接续。推荐 `cli2api@a6502521e1e509a4257153025c642240c39cd54b` 的已提交 HEAD 不变，两个未跟踪 `proxy.html`、`proxy.md` 继续排除；本项不推导新的厂商 wire。目标双站 receipt 已在控制面请求前读取稳定文件快照，但旧流程随后只校验内存内容和 Account/Provider/Share/目录时效，最终不确认配置路径仍指向所验收的文件。Intl/CN 各在首个 Account 读取时把原有效文件替换为另一个 inode 的无效文件，或将原 inode 等长覆盖并改变 mtime；旧流程四例均继续接受旧内存内容，错误输出 `contract_verified/live_pending`。现在保存快照后的文件指纹，并在最终绑定及证据时效复核后重新解析配置路径，比较 dev/inode、链接数、大小、权限及纳秒级 mtime/ctime；四例均脱敏失败，正常双站和既有文件/绑定/目录 fixture 保持通过。

本项只收紧私有证据文件在验收结束时的稳定性，不改变生产 CodeBuddy wire、Intl/CN 站点身份、目录 TTL、receipt schema v2/revision 2 或 CB-N4 disabled 决策；末次文件检查不是跨 API/文件系统原子事务，恶意元数据复原与检查之后的变化不由此证明，离线 fixture 亦非厂商接受性。CodeBuddy 专项 Node 49/49、全量 audit Node 625/625、smoke Node 13/13；CodeBuddy reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过。本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。Intl/CN 的 `RUN_REAL=0` 入口各自仍为 `blocked_inputs/live_pending`，两份真实 receipt 与 CB-N4 CN 目录/接受性证据仍缺。当前工作树未提交，不能以旧 committed-target observation 冒充本轮实现；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别按循环回到 Antigravity。

### 18.79 Antigravity/AGY 双 rail 私有 receipt 最终文件身份复核

2026-10-08，按循环回到 Antigravity。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` 的已提交 HEAD 不变；AG-N12/AG-D3 已有本地离线设计和差分结论，本项不新增 Google wire。目标 `antigravity_oauth`、`agy_oauth` 私有 receipt 已在控制面请求前读取稳定快照，但旧流程随后只核对内存内容、Account/Provider/Share 及证据时效，最终不确认配置路径仍指向所验收的文件。双 rail 各在首个 Account 读取时把原有效文件替换为另一个 inode 的无效文件，或将原 inode 等长覆盖并改变 mtime；旧流程四例均继续接受旧内存内容，错误输出 `contract_verified/live_pending`。现在保存快照后的文件指纹，并在最终绑定和证据时效复核后重新解析配置路径，比较 dev/inode、链接数、大小、权限及纳秒级 mtime/ctime；四例均脱敏失败，正常双 rail 与既有文件/绑定/目录 fixture 保持通过。

本项只收紧私有证据文件在验收结束时的稳定性，不改变生产 Antigravity/AGY wire、AG-N6 requestType、AG-D3/compaction 或 receipt schema v2/revision 2；末次文件检查不是跨 API/文件系统原子事务，恶意元数据复原及检查后的变化不由此证明，fixture 亦非真实 Google 接受性。Antigravity 专项 Node 61/61、全量 audit Node 630/630、smoke Node 13/13；Antigravity reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过。本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。两条 `RUN_REAL=0` 入口各自仍为 `blocked_inputs/live_pending`；两份真实 receipt、AG-N6/compaction 专项证据及当前工作树的提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Claude。

### 18.80 Claude 五 operation 私有 receipt 最终文件身份复核

2026-10-08，Claude 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 的已提交状态未变；CL-N7/CL-N8 的离线结论不变，本项不推导新的 Anthropic wire。五项私有 receipt 已在控制面请求前读取稳定快照，但旧流程随后只校验内存内容、Account/Provider/Share 和证据时效，不确认配置路径最终仍指向所验收的文件。`oauth_inference`、Max 5x、Max 20x、Fable 5.1、Opus 5.5 各在首次 Account 读取时把原有效文件替换为另一个 inode 的无效文件，或将原 inode 等长覆盖并改变 mtime；旧流程十例全部错误输出 `contract_verified/live_pending`。现在保存快照后的文件指纹，并在最终绑定与证据时效复核后重新解析配置路径，比较 dev/inode、链接数、大小、权限及纳秒级 mtime/ctime；十例均脱敏失败，正常五项与既有文件、绑定、套餐和时效 fixture 保持通过。

本项只收紧私有证据文件在验收结束时的稳定性，不改变生产 Claude OAuth wire、CL-N7/CL-N8、plan projection 或 receipt schema v1/revision 1。末次文件检查不是跨 API/文件系统原子事务，恶意元数据复原及检查后的变化不由此证明，离线 fixture 亦非 Anthropic 接受性。Claude 专项 Node 99/99、全量 audit Node 641/641、smoke Node 13/13；Claude reference-delta `--check-sources`、离线 wire profile、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过。本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。五项 `RUN_REAL=0` 入口仍分别为 `blocked_inputs/live_pending`；五份真实 receipt、CL-N7/CL-N8 厂商接受性及当前工作树的提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Codex。

### 18.81 Codex 五 operation 私有 receipt 最终文件身份复核

2026-10-08，Codex 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192` 的已提交状态未变，本项不推导新的 OpenAI wire。Astra、三个 Image 2.5 变体与 WS prewarm 的私有 receipt 已在控制面请求前读取稳定快照，但旧流程随后只校验内存内容、Account/Provider/Share 和时效，不确认配置路径最终仍指向所验收的文件。五项各在首次 Account 读取时把原有效文件替换为另一个 inode 的无效文件，或将原 inode 等长覆盖并改变 mtime；旧流程十例全部错误输出 `contract_verified/live_pending`。现在保存快照后的文件指纹，最终绑定与时效复核后重新解析配置路径，比较 dev/inode、链接数、大小、权限及纳秒级 mtime/ctime；十例均脱敏失败，正常五项与既有文件、模型 manifest、绑定和时效 fixture 保持通过。

本项只收紧私有证据文件在验收结束时的稳定性，不改变生产 Codex HTTP/WS/Image wire、receipt schema v1/revision 1、Images disabled 或 WS prewarm 未启用决策。末次文件检查不是跨 API/文件系统原子事务，恶意元数据复原及检查后的变化不由此证明，离线 fixture 亦非真实账号 entitlement。Codex 专项 Node 74/74、全量 audit Node 652/652、smoke Node 13/13；Codex reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过。本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。五项 `RUN_REAL=0` 入口仍分别为 `blocked_inputs/live_pending`；五份真实 receipt 及当前工作树的提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Cursor。

### 18.82 Cursor OAuth/API Key 私有 receipt 最终文件身份复核

2026-10-08，Cursor 单类别接续。推荐 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 的已提交状态未变，22 项未提交 Codex 工作树内容继续排除，CUR-N2 `reviewed_no_wire_delta` 结论不变。双 rail 的私有 receipt 已在控制面请求前读取稳定快照，但旧流程随后只校验内存内容、Account/Provider/Share 与证据时效，不确认配置路径最终仍指向所验收的文件。OAuth/API Key 各在首次控制面读取时把原有效文件替换为另一 inode 的无效文件，或将原 inode 等长覆盖并改变 mtime；旧流程四例全部错误输出 `contract_verified/live_pending`。现在保存快照后的文件指纹，在最终绑定、API Key 目录与 receipt 时效复核后重新解析配置路径，比较 dev/inode、链接数、大小、权限及纳秒级 mtime/ctime；四例均脱敏失败，正常双 rail 与既有文件、目录、绑定和时效 fixture 保持通过。

本项只收紧私有证据文件在验收结束时的稳定性，不改变生产 Cursor protobuf/session、目录发布、OAuth/API Key 身份或 receipt schema v2/revision 2。末次文件检查不是跨 API/文件系统原子事务，恶意元数据复原及检查后的变化不由此证明；OAuth 静态别名仍不是账号 entitlement，离线 fixture 也不是厂商接受性。Cursor 专项 Node 54/54、全量 audit Node 657/657、smoke Node 13/13；Cursor reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过。本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。两 rail `RUN_REAL=0` 仍分别为 `blocked_inputs/live_pending`；两份真实 receipt 及当前工作树的提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Grok。

### 18.83 Grok 三 operation 私有 receipt 最终文件身份复核

2026-10-08，Grok 单类别接续。推荐 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f`、`sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 的已提交状态未变，后者六项未提交 Codex 工作树内容继续排除；本项不推导新的 xAI wire。inference、media、remote_compaction 的私有 receipt 已在控制面请求前读取稳定快照，但旧流程随后只校验内存内容、Account/Provider/Share、目录与证据时效，不确认配置路径最终仍指向所验收的文件。三项各在首次 Account 读取时把原有效文件替换为另一 inode 的无效文件，或将原 inode 等长覆盖并改变 mtime；旧流程六例全部错误输出 `contract_verified/live_pending`。现在保存快照后的文件指纹，最终绑定、目录与 receipt 时效复核后重新解析配置路径，比较 dev/inode、链接数、大小、权限及纳秒级 mtime/ctime；六例均脱敏失败，正常三项与既有文件、目录、绑定和时效 fixture 保持通过。

本项只收紧私有证据文件在验收结束时的稳定性，不改变生产 Grok CLI 默认 `0.2.111`、group header、HTTP/WS/media wire、receipt schema v1/revision 1 或 remote compaction disabled 决策。末次文件检查不是跨 API/文件系统原子事务，恶意元数据复原及检查后的变化不由此证明，离线 fixture 亦非真实 xAI entitlement。Grok 专项 Node 64/64、全量 audit Node 664/664、smoke Node 13/13；Grok reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过。本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。三项 `RUN_REAL=0` 仍分别为 `blocked_inputs/live_pending`；三份真实 receipt、GR-N4 同账号版本/header 接受性及当前工作树的提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Kiro。

### 18.84 Kiro 八路私有 receipt 最终文件身份复核

2026-10-08，Kiro 单类别接续。推荐 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 的已提交状态未变；本项不推导新的 Kiro/Amazon Q wire。Builder ID、IdC、Social、API Key × `us-east-1`、`eu-central-1` 八路私有 receipt 已在控制面请求前读取稳定快照，但旧流程随后只校验内存内容、Account/双 Provider/Share、双目录及证据时效，不确认配置路径最终仍指向所验收的文件。八个 scope 各在首次 Account 读取时把原有效文件替换为另一 inode 的无效文件，或将原 inode 等长覆盖并改变 mtime；旧流程十六例全部错误输出 `contract_verified/live_pending`。现在保存快照后的文件指纹，最终绑定、双目录与 receipt 时效复核后重新解析配置路径，比较 dev/inode、链接数、大小、权限及纳秒级 mtime/ctime；十六例均脱敏失败，正常八路与既有文件、目录、绑定和时效 fixture 保持通过。

本项只收紧私有证据文件在验收结束时的稳定性，不改变生产 Kiro/Amazon Q EventStream、auth kind/region 路由、KI-N5 usage authority、receipt schema v1/revision 1 或 Compact/shared cache disabled 决策。末次文件检查不是跨 API/文件系统原子事务，恶意元数据复原及检查后的变化不由此证明，离线 fixture 亦非厂商接受性。Kiro 专项 Node 149/149、全量 audit Node 681/681、smoke Node 13/13；Kiro reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过。本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。八个 `RUN_REAL=0` 仍分别为 `blocked_inputs/live_pending`；八份真实 receipt、KI-N5 专项证据及当前工作树的提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Qoder，其最新 TokenRouter 业务源码仍受 `project-doc` 技能门禁。

### 18.85 Qoder 三 rail 私有 receipt 发布内容复核

2026-10-08，Qoder 单类别接续。推荐 TokenRouter 当前 `AGENTS.md` 仍要求本会话不可用的 `project-doc` 技能；没有读取其业务源码、运行仓库业务命令或读取外仓源码的 `--check-sources`，最新增量继续 `unreviewed_skill_gate`。只检查本仓库 Global OAuth、Global PAT、CN OAuth 三条 rail 的私有 receipt 发布器：原流程在描述符锚定的仓库外父目录写临时文件、设权限并排他硬链接，但未核对发布字节仍是预期 receipt。三条 rail 各在临时写入后等长原位改写、替换临时路径，或在硬链接后原位改写，旧流程九例都错误输出 `contract_verified/live_pending`。新增的三条链接后路径替换反例还证明，仅加内容校验但沿用旧清理方式会误删后来占据目标路径的文件。

现在发布器将预期完整 receipt 字节保留在内存，在临时文件与最终硬链接上分别通过 `O_NOFOLLOW` 描述符核对普通文件、链接数、大小、`0600` 权限、dev/inode、纳秒级 mtime/ctime 和完整字节；发布后发现漂移时，只撤销仍属于本次文件 inode 的最终链接。十二例都拒绝成功报告，路径替换后的其他文件不被删除；正常三 rail 与排他发布、父目录交换、目录时效 fixture 保持通过。本项只提高私有证据发布门槛，不改变生产 COSY wire、site/rail/Account 选择、目录 TTL 或 receipt schema v2/revision 2。检查与硬链接不是原子事务，元数据复原、目录 inode 并发移动及末次检查后的变化仍不由此证明，fixture 也不是厂商接受性。Qoder 专项 Node 83/83、全量 audit Node 694/694、smoke Node 13/13；CLI oracle、默认自包含 reference-delta、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、脚本语法、rustfmt 与差分空白检查均通过；外仓 `--check-sources` 因技能门禁未运行。本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。三条 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；三份真实 receipt 与登录/轮换、权威空目录、受控两段 401 等门槛及当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 CodeBuddy。

### 18.86 CodeBuddy Intl/CN 私有 receipt 最终内容复核

2026-10-08，CodeBuddy 单类别接续。推荐 `cli2api@a6502521e1e509a4257153025c642240c39cd54b` 的已提交 HEAD 不变，两个未跟踪文件 `proxy.html`、`proxy.md` 继续排除；只读核对其 WorkBuddy adapter/SSE 后，本项没有新的厂商 wire 推断。目标双站 receipt 已在控制面请求前保存原始字节与文件指纹，并在末次验收复核路径和元数据，但旧流程不重读内容。Intl/CN 各在首个 Account 请求时把 receipt 等长改写，并用测试预加载钩子让末次路径及描述符元数据读取返回原指纹；旧流程两例都错误输出 `contract_verified/live_pending`。元数据伪装只是验证“仅凭元数据不能证明内容”的对抗 fixture，不代表普通用户能够恢复真实 `ctime`。

现在末次检查以 `O_NOFOLLOW` 只读描述符重新读取完整、至多 1 MiB 的 receipt 字节及 EOF，与最初验收的原始字节比较，并在读取前后和路径处复核身份与元数据。两例均脱敏拒绝，正常 Intl/CN、旧有文件替换/原位改写、绑定、目录及时效 fixture 保持通过；CodeBuddy 专项 Node 52/52、全量 audit Node 697/697、smoke Node 13/13。CodeBuddy reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 和差分空白检查通过；本轮只改 JS/文档，未重跑无变化的全量 Rust 套件。本项只提高私有验收证据门槛，不改变生产 CodeBuddy wire、site/Account/Share 选择、receipt schema v2/revision 2 或 CB-N4 disabled 决策；末次文件检查之后的并发变化及跨 API 原子性仍不保证，fixture 不是厂商接受性。Intl/CN 的 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，两份真实 receipt 与 CB-N4 CN 厂商目录/接受性证据仍缺；当前工作树未提交，不能用旧 committed-target observation 冒充本轮实现。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别按循环回到 Antigravity。

### 18.87 Antigravity/AGY 双 rail 私有 receipt 内容复核与目录合同纠偏

2026-10-08，按循环回到 Antigravity。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` 的已提交 HEAD 未变；本项没有新的 Google wire 推断。目标 `antigravity_oauth`、`agy_oauth` 私有 receipt 已先取稳定快照、末次复核路径和文件指纹，但旧流程不重读内容。两条 rail 各在首个 Account 请求时把文件等长改写，并用测试预加载钩子让末次路径及描述符元数据读数保持原指纹；旧流程两例均错误输出 `contract_verified/live_pending`。钩子的元数据伪装仅验证不能把元数据当成内容证明，不表示普通用户能恢复真实 `ctime`。

现在末次通过 `O_NOFOLLOW` 只读描述符重新读取最多 1 MiB 的完整原始字节及 EOF，核对读前读后指纹与配置路径，内容改变即脱敏拒绝。Antigravity 专项 Node 64/64、全量 audit Node 700/700、smoke Node 13/13；reference-delta `--check-sources`、Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查通过。另核对生产 `src/clients/oauth/antigravity_models.rs`：AG-N12 已把目录缓存键扩为 Provider type、Account id/incarnation、auth/token 两代际、project id、source URL，并用 request revision 栅栏拒绝晚返回旧结果；生成的 coverage 叙述及真实验收 runbook 仍写成只隔离 Provider/Account/auth 代际。已修改生成脚本并重新生成 coverage 文档，runbook 同步要求精确 scope、删除重建及 A/B 倒序验收；生成资产检查和文档索引复核通过。

本轮只改私有 JS 验收器、测试与文档/生成器，不改生产 Antigravity/AGY wire、AG-N6 requestType、AG-D3/compaction 或 receipt schema v2/revision 2；末次文件检查后竞态与跨 API 原子性仍不保证，fixture 不能证明 Google 厂商接受性。两条 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，真实 receipt 与 AG-N6/compaction 专项证据仍缺；当前工作树未提交，不把旧 committed-target observation 当作本轮实现证据。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Claude。

### 18.88 Claude 五 operation 私有 receipt 最终内容复核

2026-10-08，Claude 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 的已提交 HEAD 未变；CL-N7 续线程 alias、CL-N8 `pause_turn` 已有离线实现，但本项没有新的 Anthropic wire 推断。目标 `oauth_inference`、Max 5x、Max 20x、Fable 5.1、Opus 5.5 五项 receipt 已在控制面请求前保存稳定字节和指纹，并在最终接受前检查路径与元数据，却没有重读内容。五项各在首个 Account 请求时等长改写 receipt，再以测试预加载钩子让末次路径及描述符元数据读取返回原指纹；旧流程五例全部错误输出 `contract_verified/live_pending`。钩子只是对抗 fixture，不代表普通用户能够恢复真实 `ctime`。

现在最终检查通过 `O_NOFOLLOW` 只读描述符重读完整、至多 1 MiB 的原始 receipt 字节和 EOF，并复核读前读后指纹及配置路径；五例均脱敏失败，正常五项、旧有替换/原位改写、计划投影、绑定及证据时效 fixture 保持通过。Claude 专项 Node 105/105、全量 audit Node 706/706、smoke Node 13/13；Claude reference-delta `--check-sources`、离线 wire profile、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 和差分空白检查通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件；生产 Claude OAuth wire、CL-N7/CL-N8、套餐投影及 receipt schema v1/revision 1 不变。末次检查之后的并发变化、跨 API 原子性和厂商接受性仍不由此证明。五项 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，五份真实 operation receipt 与 thread/beta 接受性证据仍缺；当前工作树未提交，不用旧 committed-target observation 冒充本轮实现。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Codex。

### 18.89 Codex 五 operation 私有 receipt 最终内容复核

2026-10-08，Codex 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192` 的提交态未变；另按 openai-docs 技能核对官方 [Responses WebSocket mode](https://developers.openai.com/api/docs/guides/websocket-mode)，本项不由此推断私有 OAuth 账号接受性或改动生产 wire。目标 `gpt_6_astra`、三个 GPT Image 2.5 exact-model operation 与 `ws_prewarm` 已在控制面请求前保存 receipt 原始字节和文件指纹，末次却只比较路径与元数据。五项各在首个 Account 请求时等长改写 receipt，并用测试预加载钩子让末次路径及描述符元数据读数保持原指纹；旧流程五例全部错误输出 `contract_verified/live_pending`。钩子仅验证“元数据不能代替内容”，不代表普通用户能恢复真实 `ctime`。

现在末次以 `O_NOFOLLOW` 只读描述符重新读取完整、至多 1 MiB 的原始 receipt 字节及 EOF，复核读前读后指纹与配置路径；五例均脱敏拒绝，正常五项、既有替换/原位改写、模型 manifest、绑定和时效 fixture 保持通过。Codex 专项 Node 80/80、全量 audit Node 712/712、smoke Node 13/13；Codex reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件；生产 HTTP/WS/Image wire、receipt schema v1/revision 1、Images disabled 与 WS prewarm 未启用决策不变。末次检查后的并发变化、跨 API 原子性及厂商接受性仍不能由 fixture 证明。五项 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，五份真实 receipt 和当前工作树提交态 observation 仍缺；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Cursor。

### 18.90 Cursor OAuth/API Key 双 rail 私有 receipt 最终内容复核

2026-10-08，Cursor 单类别接续。推荐 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 的提交态未变；参考工作树中的未提交 Codex 文件继续排除，CUR-N2 仍为 `reviewed_no_wire_delta`。目标 OAuth、API Key 两条 rail 已在控制面请求前保存稳定 receipt 字节和指纹，末次只比路径和元数据。两条 rail 各在首个控制面请求时等长改写文件，用测试预加载钩子让末次路径及描述符元数据读数保持原指纹；旧流程两例均错误输出 `contract_verified/live_pending`。钩子的元数据伪装只证明指纹不能代替内容，不代表普通用户能够恢复真实 `ctime`。

现在最终验收以 `O_NOFOLLOW` 只读描述符重读完整、至多 1 MiB 的原始 receipt 字节和 EOF，并复核读前读后指纹及配置路径。两例均脱敏拒绝，正常双 rail、既有路径替换/原位改写、签名目录绑定、API Key 动态目录时效和末次绑定 fixture 保持通过。Cursor 专项 Node 57/57、全量 audit Node 715/715、smoke Node 13/13；Cursor reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件；生产 Cursor protobuf/session/目录 wire、OAuth/API Key 身份与 receipt schema v2/revision 2 不变。末次检查后的并发变化、跨 API 原子性以及真实厂商接受性仍不由 fixture 保证。两条 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，两份真实 receipt 与当前工作树提交态 observation 仍缺；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Grok。

### 18.91 Grok 三 operation 私有 receipt 最终内容复核

2026-10-08，Grok 单类别接续。推荐 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f`、`sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 的已提交 HEAD 未变；后者未提交的 Codex 文件继续排除，GR-N4 版本接受性仍需固定账号真实证据，本项不推断新 xAI wire。目标 inference、media、remote_compaction 三项私有 receipt 已在控制面请求前保存原始字节和文件指纹，但末次只比较路径与元数据。三项各在首个 Account 请求时等长改写文件，再用测试预加载钩子让末次路径及描述符元数据读取返回原指纹；旧流程三例均错误输出 `contract_verified/live_pending`。元数据伪装仅为对抗 fixture，不代表普通用户能恢复真实 `ctime`。

现在最终检查经 `O_NOFOLLOW` 只读描述符重读完整、至多 1 MiB 的原始 receipt 字节和 EOF，并复核读前读后指纹及配置路径；三例均脱敏拒绝，正常三项、既有文件替换/原位改写、目录/绑定/时效 fixture 保持通过。Grok 专项 Node 68/68、全量 audit Node 719/719、smoke Node 13/13；Grok reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件；生产 Grok HTTP/WS/media/compaction wire、receipt schema v1/revision 1 和 GR-N4 决策不变。末次检查后的并发变化、跨 API 原子性与真实厂商接受性仍待证。三项 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，三份真实 receipt、GR-N4 固定账号版本证据及当前工作树提交态 observation 仍缺；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Kiro。

### 18.92 Kiro 八路私有 receipt 最终内容复核

2026-10-08，Kiro 单类别接续。推荐 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 的提交态未变；本项不推导新的 Kiro/Amazon Q wire。Builder ID、IdC、Social、API Key × `us-east-1`、`eu-central-1` 八路私有 receipt 已在控制面请求前保存原始字节和文件指纹，末次却只比较路径与元数据。八个 scope 各在首个 Account 请求期间等长改写 receipt，并用测试预加载钩子让末次路径及描述符元数据读取返回原指纹；旧流程八例均错误输出 `contract_verified/live_pending`。钩子只验证元数据不能代替内容，不代表普通用户能够恢复真实 `ctime`。

现在最终检查经 `O_NOFOLLOW` 只读描述符重读完整、至多 1 MiB 的原始 receipt 字节及 EOF，复核读前读后指纹与配置路径；八例均脱敏拒绝，正常八路、既有文件替换/原位改写、双目录、绑定和时效 fixture 保持通过。Kiro 专项 Node 158/158、全量 audit Node 728/728、smoke Node 13/13；Kiro reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件；生产 Kiro/Amazon Q EventStream、auth kind/region 路由、KI-N5 usage authority、receipt schema v1/revision 1、Compact/shared cache disabled 决策不变。末次检查后的竞态、跨 API 原子性与厂商真实接受性仍待证。八个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，八份真实 receipt、KI-N5 专项证据及当前工作树提交态 observation 仍缺；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Qoder，其最新 TokenRouter 业务源码仍受 `project-doc` 技能门禁。

### 18.93 Qoder 三 rail 私有 receipt 临时文件所有权复核

2026-10-09，Qoder 单类别接续。目标 Global OAuth、Global PAT、CN OAuth 的私有 receipt 发布器已核对最终硬链接内容和所属 inode，但临时文件仍是先用路径写入、失败时再无条件按路径删除。三条 rail 各在临时文件写完后以另一 inode 的哨兵文件替换该路径；旧流程虽拒绝发布，却均误删占位文件。现用 `O_CREAT|O_EXCL|O_NOFOLLOW` 排他创建临时文件，保留同一读写描述符完成写入和完整字节复核；失败清理仅在临时路径的 dev/inode 仍属于本次创建文件时 unlink。三例先红后绿，替换者文件及内容保持原样；正常三 rail、父目录交换、目录时效、目标排他发布和最终链接替换 fixture 保持通过。

本项只收紧私有证据清理边界，不改变生产 Qoder COSY wire、site/rail/Account/Provider/Share 选择、receipt schema v2/revision 2 或 `partial_live_verified/live_pending` 决策。`lstat` 与 unlink 仍有竞态，描述符锚定不构成跨 API/文件系统原子事务，fixture 不是厂商接受性。Qoder 专项 Node 83/83、全量 audit Node 728/728、smoke Node 13/13；CLI oracle、默认自包含 reference-delta、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。三个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，三份真实 receipt 与登录/轮换、权威空目录、受控两段 401 证据仍缺；当前工作树未提交，不能用旧 committed-target observation 证明新逻辑。推荐 TokenRouter 要求本会话不可用的 `project-doc` 技能；读取其门禁文档的同一次命令误附带只读 `git status`、`rev-parse` 元数据检查，此后未读取业务文件或运行外仓 `--check-sources`，最新增量保持 `unreviewed_skill_gate`。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 CodeBuddy。

### 18.94 CodeBuddy 双站 Share 唯一绑定复核

2026-10-09，CodeBuddy 单类别接续。推荐 `cli2api@a6502521e1e509a4257153025c642240c39cd54b` 的提交态未变，两个未跟踪 `proxy.html`、`proxy.md` 继续排除；本项不引入新 CodeBuddy wire 推断。目标私有 receipt validator 原先把 Share 主字段拼进 `share.bindings`，再用 `some` 寻找每 App 正确条目；但生产 API 的 `bindings` 已包含主 App 条目，且 Share 导入不变量要求每 App 至多一条、主字段与对应条目一致。Intl/CN × Claude/Codex/Gemini 各添加一条冲突绑定，六个旧流程反例均错误输出 `contract_verified/live_pending`。初版校验会把真实主绑定误算成重复，已按实际 API 形状修正 fixture 与实现：直接要求原始 `bindings` 对三个 App 各有且仅有一条精确匹配，主字段也须与其唯一条目一致；额外两个主字段冲突反例拒绝。六个重复绑定反例先红后绿，正常双站与既有 receipt/目录/时效 fixture 保持通过，歧义 Share 在目录发网前即被拒绝。

本项只收紧私有验收证据，不改生产 CodeBuddy 转发、Share 路由、站点身份、receipt schema v2/revision 2 或 CB-N4 disabled 决策；控制面复核仍非跨 API 原子快照，fixture 不证明厂商接受性。CodeBuddy 专项 Node 62/62、全量 audit Node 738/738、smoke Node 13/13；CodeBuddy reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。Intl/CN 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；两份真实 receipt、CB-N4 CN 厂商目录/接受性及当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别按循环回到 Antigravity。

### 18.95 Antigravity/AGY 双 rail Share 唯一绑定与启用状态复核

2026-10-09，按循环回到 Antigravity。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` 的提交态未变；本项不引入新 Google wire。目标双 rail 私有验收器原先把 Share 主字段拼进 `bindings`，再用 `some` 寻找 Claude/Gemini 正确条目，也未检查 enabled/status；然而生产 Share 投影的 `bindings` 已包含主 App，导入不变量要求每 App 至多一条且主字段一致。两条 rail 各构造 Claude/Gemini 重复冲突绑定、主字段冲突、disabled 与 paused 五种反例，旧流程十例全部错误输出 `contract_verified/live_pending`。现在按真实投影要求原始 `bindings` 对两 App 各有且仅有一条精确匹配，主字段与其唯一条目一致，并要求 `enabled=true/status=active`；十例先红后绿，正常双 rail 与既有 receipt、目录、漂移和时效 fixture 保持通过，歧义或停用 Share 在目录发网前拒绝。runbook 同步纠正了旧的“先查控制面再读 receipt”顺序描述。

本项只收紧私有验收证据，不改变生产 Antigravity/AGY wire、Share 路由、AG-N6 requestType、AG-D3/compaction、receipt schema v2/revision 2 或 compaction disabled 决策；控制面复核仍非跨 API 原子快照，fixture 不证明真实 Google 接受性。Antigravity 专项 Node 75/75、全量 audit Node 749/749、smoke Node 13/13；Antigravity reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。两条 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；两份真实 receipt、AG-N6/AG-D3 专项接受性与当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Claude。

### 18.96 Claude 五 operation Share 唯一绑定与启用状态复核

2026-10-09，Claude 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 的提交态未变；本项不推导新的 Anthropic wire。目标五项私有 receipt validator 原先把 Share 主字段拼进 `bindings`，再用 `some` 寻找正确 Claude Provider，且未检查 enabled/status；实际 Server Share 投影的 `bindings` 已包含主条目，导入不变量要求每 App 至多一条并与主字段一致。`oauth_inference`、Max 5x、Max 20x、Fable 5.1、Opus 5.5 各添加重复冲突绑定、主字段冲突、disabled 与 paused 四种反例，旧流程二十例均错误输出 `contract_verified/live_pending`。现在要求原始 `bindings` 中恰好一条精确 Claude 绑定、主字段与对应唯一条目一致，且 `enabled=true/status=active`；二十例先红后绿，正常五项与既有凭据、计划、目录、文件和时效 fixture 保持通过，错误在目录发网前拒绝。

本项只收紧私有验收证据，不改变生产 Claude OAuth wire、Share 路由、CL-N7/CL-N8、plan projection 或 receipt schema v1/revision 1；控制面复核不是跨 API 原子快照，fixture 不证明 Anthropic 接受性。Claude 专项 Node 126/126、全量 audit Node 770/770、smoke Node 13/13；Claude reference-delta `--check-sources`、离线 wire profile、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。五个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`；五份真实 receipt、续线程/beta 厂商接受性和当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Codex。

### 18.97 Codex 五 operation Share 唯一绑定与启用状态复核

2026-10-09，Codex 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192` 的提交态未变；依 `openai-docs` 技能读取过官方 [Responses WebSocket mode](https://developers.openai.com/api/docs/guides/websocket-mode)，本项不据此推断私有 OAuth entitlement 或修改 OpenAI wire。目标五项私有 receipt validator 原先把 Share 主字段拼进 `bindings`，再用 `some` 找正确 Codex Provider，且未检查 enabled/status；实际 Server Share 投影的 `bindings` 已包含主条目，导入不变量要求每 App 至多一条并与主字段一致。Astra、三个 GPT Image 2.5 变体和 WS prewarm 各构造重复冲突绑定、主字段冲突、disabled 和 paused 四种反例，旧流程二十例均错误输出 `contract_verified/live_pending`。现在要求原始 `bindings` 中恰好一条精确 Codex 绑定、主字段与对应唯一条目一致，且 `enabled=true/status=active`；二十例先红后绿，正常五项与既有 manifest、目录、文件、绑定和时效 fixture 保持通过，错误在模型目录或 manifest 发网前拒绝。

本项只收紧私有验收证据，不改变生产 Codex HTTP/WS/Image wire、Share 路由、receipt schema v1/revision 1、Images disabled 或 WS prewarm 未启用决策；控制面复核不是跨 API 原子快照，fixture 不证明真实 ChatGPT 账号权益。Codex 专项 Node 101/101、全量 audit Node 791/791、smoke Node 13/13；Codex reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。五个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`；五份真实 receipt 和当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Cursor。

### 18.98 Cursor OAuth/API Key Share 唯一绑定与启用状态复核

2026-10-09，Cursor 单类别接续。推荐 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 的提交态参考保持冻结；其未提交 Codex 内容不作 Cursor 证据。本项不推导新的 Cursor wire。目标双 rail 私有 receipt validator 原先将 Share 主字段拼入 `bindings` 再用 `some` 找所选 Provider，也不检查 enabled/status；实际 Server Share 投影的 `bindings` 已包含主 App，导入不变量要求每 App 至多一条且主字段一致。OAuth/API Key 各构造重复冲突绑定、主字段冲突、disabled 与 paused 四种反例，旧流程八例全部错误输出 `contract_verified/live_pending`。现在直接要求原始 `bindings` 中所选 App 恰好一条精确绑定、主字段与其对应唯一条目一致，且 `enabled=true/status=active`；八例先红后绿，正常双 rail 及已有 receipt、漂移、时效和 API Key 动态目录 fixture 通过，错误均在目录发网前拒绝。

本项只收紧私有验收证据，不改变生产 Cursor protobuf/session/目录 wire、Share 路由、OAuth/API Key 身份或 receipt schema v2/revision 2；控制面复核不是跨 API 原子快照，fixture 不证明真实账号接受性。Cursor 专项 Node 66/66、全量 audit Node 800/800、smoke Node 13/13；Cursor reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。OAuth/API Key 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；两份真实 receipt 和当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Grok。

### 18.99 Grok 三 operation Share 唯一绑定与启用状态复核

2026-10-09，Grok 单类别接续。推荐 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f`、`sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 的已提交 HEAD 未变；后者未提交工作树内容继续排除。本项不推导新的 xAI wire。目标 inference、media、remote_compaction 三项私有 receipt validator 原先把 Share 主字段拼入 `bindings` 后用 `some` 找 Codex Provider，也不检查 enabled/status；实际 Server Share 投影的 `bindings` 已包含主条目，导入不变量要求每 App 至多一条并与主字段一致。三项各构造重复冲突绑定、主字段冲突、disabled 和 paused 四种反例，旧流程十二例全部错误输出 `contract_verified/live_pending`。现在直接要求原始 `bindings` 中 Codex 恰好一条精确 Grok 绑定、主字段与其对应唯一条目一致，且 `enabled=true/status=active`；十二例先红后绿，正常三项与已有 receipt、目录、漂移及时效 fixture 保持通过，错误均在目录发网前拒绝。

本项只收紧私有验收证据，不改变生产 Grok HTTP/WS/media/compaction wire、Share 路由、receipt schema v1/revision 1、GR-N4 版本决策或 remote compaction disabled 状态；控制面复核不是跨 API 原子快照，fixture 不证明厂商接受性。Grok 专项 Node 81/81、全量 audit Node 813/813、smoke Node 13/13；Grok reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。inference、media、remote_compaction 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；三份真实 receipt、GR-N4 同账号版本/header 接受性和当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Kiro。

### 18.100 Kiro 八路 Share 唯一绑定与启用状态复核

2026-10-09，Kiro 单类别接续。推荐 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 的已提交 HEAD 未变，参考工作树干净；本项不推导新的 Kiro/Amazon Q wire。目标八路私有 receipt validator 原先把 Share 主字段拼进 `bindings` 再用 `some` 找 Claude/Codex Provider，且未检查 enabled/status；旧 mock 还未模拟生产 Share 主字段与启用状态。Server Share 投影的 `bindings` 已包含主 App，导入不变量要求每 App 至多一条并与主字段一致。Builder ID、IdC、Social、API Key × `us-east-1`、`eu-central-1` 各构造 Claude 重复冲突绑定、Codex 重复冲突绑定、主字段冲突、disabled 和 paused 五种反例，旧流程四十例全部错误输出 `contract_verified/live_pending`。现在按真实投影要求原始 `bindings` 对两 App 各恰好一条精确 Kiro 绑定、主字段与其对应唯一条目一致，且 `enabled=true/status=active`；四十例先红后绿，正常八路及已有 receipt、双目录、漂移和时效 fixture 保持通过，错误在目录发网前拒绝。

本项只收紧私有验收证据，不改变生产 Kiro/Amazon Q EventStream、Share 路由、auth kind/region 选择、KI-N5 usage authority、receipt schema v1/revision 1 或 Compact/shared cache disabled 决策；控制面复核不是跨 API 原子快照，fixture 不证明厂商接受性。Kiro 专项 Node 199/199、全量 audit Node 854/854、smoke Node 13/13；Kiro reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。八个 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`；八份真实 receipt、KI-N5 专项证据和当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Qoder，其最新 TokenRouter 业务源码仍受缺失的 `project-doc` 技能门禁。

### 18.101 Qoder 三 rail Share 唯一绑定与显式启用状态复核

2026-10-09，Qoder 单类别接续。推荐 TokenRouter 的 `AGENTS.md` 要求使用当前会话不可调用的 `project-doc` 技能，因此本轮停止于门禁说明，未读取业务源码、未运行外仓 `--check-sources`，最新业务增量继续 `unreviewed_skill_gate`。本项仅依据目标 Server 自身 Share 投影与导入不变量，不推导新 COSY wire。目标三 rail 私有 receipt 发布器原先将 Share 主字段拼入 `bindings` 再用 `some` 找 Claude/Codex/Gemini Provider；虽然能拒绝显式 disabled/paused，却把缺失 enabled/status 视为有效。生产 `bindings` 已包含主 App，且每 App 至多一条、主字段须与其唯一条目一致。Global OAuth、Global PAT、CN OAuth 各构造三 App 重复冲突绑定、主字段冲突、disabled、paused、缺 enabled、缺 status 八种反例：旧流程误接受其中十八例，已拒绝的六例保持拒绝。现在直接要求原始 `bindings` 对三 App 各恰好一条精确绑定、主字段一致，且 `enabled=true/status=active`；二十四例全部失败关闭且目录零请求、receipt 不发布，正常三 rail 及旧有目录、时效、排他发布、文件所有权和末次绑定 fixture 保持通过。

本项只收紧私有验收证据，不改变生产 Qoder COSY wire、Share 路由、site/rail 选择或 receipt schema v2/revision 2；控制面复核不是跨 API 原子快照，fixture 不证明厂商接受性。Qoder 专项 Node 108/108、全量 audit Node 879/879、smoke Node 13/13；CLI oracle、默认自包含 reference-delta、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。三条 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；三份真实 receipt、登录/轮换、权威空目录、受控两段 401 和当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 CodeBuddy。

### 18.102 CodeBuddy 双站显式启用状态复核

2026-10-09，CodeBuddy 单类别接续。推荐 `cli2api@a6502521e1e509a4257153025c642240c39cd54b` 的已提交 HEAD 未变，两个未跟踪 `proxy.html`、`proxy.md` 继续排除；本项不引入新 CodeBuddy wire。目标 Intl/CN 私有 receipt validator 已要求原始 Share `bindings` 对 Claude/Codex/Gemini 各唯一且精确、主字段一致，但启用状态只在 `enabled=false` 或存在且非 active 的 `status` 时拒绝，缺字段会被误当作有效。两站各构造缺 enabled、缺 status、disabled、paused 四种反例；缺字段四例旧流程错误输出 `contract_verified/live_pending`，显式 disabled/paused 四例原本就拒绝。现要求 `enabled=true/status=active`；八例均在目录发网前失败，正常双站以及既有 Share 绑定、目录、receipt 文件/时效和末次漂移 fixture 保持通过。

本项只收紧私有验收证据，不改变生产 CodeBuddy wire、Share 路由、Intl/CN 站点身份、receipt schema v2/revision 2 或 CB-N4 disabled 决策；控制面复核不是跨 API 原子快照，fixture 不证明厂商接受性。CodeBuddy 专项 Node 71/71、全量 audit Node 888/888、smoke Node 13/13；CodeBuddy reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。Intl/CN 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；两份真实 receipt、CB-N4 CN 目录/接受性和当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别按循环回到 Antigravity。

### 18.103 Antigravity/AGY 双 rail 控制面 revision 作用域完整性复核

2026-10-09，按循环回到 Antigravity。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` 的已提交 HEAD 未变；本项不引入新 Google wire。目标双 rail 私有 receipt validator 的 Share 唯一性/启用状态已有门槛，但 Provider revision、runtime fingerprint 与 Share revision 作用域仍不完整：缺失 revision 会回退为 `0`，空 fingerprint 可以进入 binding digest。两条 rail 各构造缺 Claude revision、负 Gemini revision、空 Claude/Gemini fingerprint、缺 Share revision、负 Share revision 六类反例，receipt 也按该不完整作用域自洽生成；旧流程十二例全部错误输出 `contract_verified/live_pending`。现在要求控制面明确提供两个 Provider 的非负安全整数 `providerRevision`、非空字符串 `runtimeFingerprint` 与 Share 的非负安全整数 `configRevision`，不再用 fallback 补齐证据作用域；十二例先红后绿，正常双 rail 与已有 receipt 文件、Share、目录、时效和末次漂移 fixture 保持通过，错误在目录发网前拒绝。

本项只收紧私有验收证据，不改变生产 Antigravity/AGY wire、Share 路由、AG-N6 requestType、AG-D3/compaction、receipt schema v2/revision 2 或 compaction disabled 决策；控制面复核不是跨 API 原子快照，fixture 不证明 Google 接受性。Antigravity 专项 Node 88/88、全量 audit Node 901/901、smoke Node 13/13；Antigravity reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。两条 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；两份真实 receipt、AG-N6/AG-D3 专项接受性与当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Claude。

### 18.104 Claude 五 operation 控制面 revision/fingerprint 作用域完整性复核

2026-10-09，Claude 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 的已提交 HEAD 未变；本项不推导新的 Anthropic wire。目标五项私有 receipt validator 的 Share 唯一性/启用状态已有门槛，但 Provider/Share revision 缺字段时会回退为 `0`，只含空格的 runtime fingerprint 也会进入 scope/binding digest。`oauth_inference`、Max 5x、Max 20x、Fable 5.1、Opus 5.5 各构造缺 Provider revision、缺 Share revision、空白 fingerprint 三种自洽 receipt 反例，旧流程十五例全部错误输出 `contract_verified/live_pending`。现在直接要求控制面明确提供非负安全整数 `providerRevision`、`configRevision` 与非空白字符串 `runtimeFingerprint`，不再用 fallback 补齐证据作用域；十五例先红后绿，正常五项与既有 plan、Share、receipt 文件/时效和末次绑定 fixture 保持通过，错误在模型目录发网前拒绝。

本项只收紧私有验收证据，不改变生产 Claude OAuth wire、Share 路由、CL-N7/CL-N8、plan projection 或 receipt schema v1/revision 1；控制面复核不是跨 API 原子快照，fixture 不证明 Anthropic 接受性。Claude 专项 Node 142/142、全量 audit Node 917/917、smoke Node 13/13；Claude reference-delta `--check-sources`、离线 wire profile、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。五个 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；五份真实 receipt、续线程/beta 厂商接受性和当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Codex。

### 18.105 Codex 五 operation 控制面 revision/fingerprint 作用域完整性复核

2026-10-09，Codex 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192` 的已提交状态未变；官方 Responses WebSocket 文档不证明私有 OAuth 权益，本项不推导新的 OpenAI wire。五项私有 receipt validator 虽已校验 Share 唯一性与启用状态，但缺失 Provider/Share revision 会回退为 `0`，空白 runtime fingerprint 也会进入 scope/binding digest。`gpt_6_astra`、三个 GPT Image 2.5 exact-model operation 与 `ws_prewarm` 各构造缺 Provider revision、缺 Share revision、空白 fingerprint 三种自洽 receipt 反例，旧流程十五例全部错误输出 `contract_verified/live_pending`。现在要求控制面明确提供非负安全整数 `providerRevision`、`configRevision` 与非空白字符串 `runtimeFingerprint`，不再用 fallback 补齐证据作用域；十五例先红后绿，正常五项及既有 manifest、Share、receipt 文件/时效和末次漂移 fixture 保持通过，错误在模型目录或 manifest 发网前拒绝。

本项只收紧私有验收证据，不改变生产 Codex HTTP/WS/Image wire、Share 路由、receipt schema v1/revision 1、Images disabled 或 WS prewarm 未启用决策；控制面复核不是跨 API 原子快照，fixture 不证明真实 ChatGPT 账号权益。Codex 专项 Node 117/117、全量 audit Node 933/933、smoke Node 13/13；Codex reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。五个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`；五份真实 receipt 和当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Cursor。

### 18.106 Cursor OAuth/API Key 双 rail 控制面 revision/fingerprint 作用域完整性复核

2026-10-09，Cursor 单类别接续。推荐 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` / tree `8d1c312f61d115767c9478416cb039750eaf113a` 的已提交状态不变；参考工作树 22 项未提交 Codex 内容继续排除，CUR-N2 保持 `reviewed_no_wire_delta`，本项不引入新的 Cursor wire。目标双 rail 私有 receipt validator 的 Share 唯一绑定与启用状态已有门槛，但 Provider 投影同时拥有顶层 `revision` 和 runtime `providerRevision`，旧流程在任一缺失时取另一份、两份冲突时优先 runtime；双缺失或 Share revision 缺失回退为 `0`，空白 fingerprint 也进入 scope/binding digest。OAuth/API Key 各构造缺 runtime revision、缺顶层 revision、两份不一致、两份均缺、缺 Share revision、空白 fingerprint 六种自洽反例，旧流程十二例全部错误输出 `contract_verified/live_pending`。现要求两份 Provider revision 均为非负安全整数且相等、Share `configRevision` 明确为非负安全整数、`runtimeFingerprint` 是非空白字符串；十二例先红后绿，正常双 rail 及既有 Share、目录时效、receipt 文件和末次绑定 fixture 通过，错误在目录发网前拒绝。

本项只收紧私有验收证据，不改变生产 Cursor protobuf/session/目录 wire、OAuth/API Key 身份、Share 路由或 receipt schema v2/revision 2；多次控制面读取不是原子快照，fixture 不证明真实厂商接受性。Cursor 专项 Node 79/79、全量 audit Node 946/946、smoke Node 13/13；Cursor reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。OAuth/API Key 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；两份真实 receipt 和当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Grok。

### 18.107 Grok 三 operation 控制面真实投影与 revision/fingerprint 作用域完整性复核

2026-10-09，Grok 单类别接续。推荐 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f`、`sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 的已提交状态未变；后者六项未提交 Codex 内容继续排除，本项不引入新的 xAI wire。目标 Server `ProviderView` 实际输出顶层 `revision` 与 runtime `providerRevision`，但旧 Grok mock 给了不存在的顶层 `providerRevision`，掩盖了真实控制面正常路径：mock 改为真实形状后，inference、media、remote_compaction 三个正常 fixture 先全部失败。旧 validator 在读不到虚构字段时回退为 `0`，即使真实 Provider revision 已存在，receipt scope 也可能错误绑定为零。三项各构造缺 runtime revision、缺顶层 revision、两份不一致、两份均缺、仅有旧式虚构顶层字段、缺 Share revision 与空白 fingerprint 七种自洽反例，旧流程二十一例全部错误输出 `contract_verified/live_pending`。现直接要求两份真实 Provider revision 均为非负安全整数且一致、Share `configRevision` 明确为非负安全整数、runtime fingerprint 为非空白字符串；正常三项恢复通过，二十一例先红后绿，既有 Share、目录、receipt 文件与末次漂移 fixture 保持通过，错误均在目录发网前拒绝。

本项只收紧私有验收证据，不改变生产 Grok HTTP/WS/media/compaction wire、Share 路由、receipt schema v1/revision 1、GR-N4 版本决策或 remote compaction disabled 状态；控制面复核不是跨 API 原子快照，fixture 不证明厂商接受性。Grok 专项 Node 103/103、全量 audit Node 968/968、smoke Node 13/13；Grok reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。本轮只改私有 JS 验收器、测试与文档，未重跑无变化的全量 Rust 套件。三个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`；三份真实 receipt、GR-N4 同账号版本/header 接受性和当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Kiro。

### 18.108 Kiro 八路控制面真实投影与双 Provider revision/fingerprint 完整性复核

2026-10-09，Kiro 单类别接续。推荐 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 的已提交 HEAD/tree 未变，参考工作树干净；本项不推导新的 Kiro/Amazon Q wire。目标 Server `ProviderView` 实际输出顶层 `revision` 与 runtime `providerRevision`，旧 Kiro mock 却给了不存在的顶层 `providerRevision`，掩盖真实控制面正常路径：mock 改成真实形状后，八个 auth-kind×region 正常 fixture 先全部失败。旧 validator 在找不到虚构字段时回退为 `0`，即使真实 Provider revision 存在，receipt scope 也可能错误绑定为零。Builder ID、IdC、Social、API Key × 两区域各构造 Claude/Codex 两个 Provider 分别缺顶层 revision、缺 runtime revision、两份不一致、仅有旧式虚构顶层字段、空白 fingerprint，另构造缺 Share revision，共十一种自洽反例；旧流程八十八例全部错误输出 `contract_verified/live_pending`。现在要求两个 Provider 各自的顶层/runtime revision 都是非负安全整数且相等、两个 runtime fingerprint 均为非空白字符串、Share `configRevision` 明确为非负安全整数；八路正常 fixture 恢复通过，八十八例先红后绿，已有 Share、双目录、receipt 文件/时效和末次绑定 fixture 保持通过，错误在目录发网前拒绝。

本项只收紧私有验收证据，不改变生产 Kiro/Amazon Q EventStream、auth kind/region 选择、Share 路由、KI-N5 usage authority、receipt schema v1/revision 1 或 Compact/shared cache disabled 决策；控制面复核不是跨 API 原子快照，fixture 不证明厂商接受性。Kiro 专项 Node 288/288、全量 audit Node 1057/1057、smoke Node 13/13；Kiro reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。八个 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`；八份真实 receipt、KI-N5 专项证据和当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Qoder，其最新 TokenRouter 业务源码仍受缺失的 `project-doc` 技能门禁。

### 18.109 Qoder 三 rail 控制面真实投影与三 Surface revision/fingerprint 完整性复核

2026-10-09，Qoder 单类别接续。推荐 TokenRouter 的 `AGENTS.md` 要求当前会话不可调用的 `project-doc` 技能，因此未读取业务源码或运行外仓 `--check-sources`，最新业务增量继续 `unreviewed_skill_gate`；本项只依据目标 Server 自身控制面合同，不引入新 COSY wire。实际 `ProviderView` 同时输出顶层 `revision` 与 runtime `providerRevision`，旧 Qoder mock 却给了不存在的顶层 `providerRevision`，掩盖真实控制面正常路径：mock 改成真实形状后，Global OAuth、Global PAT、CN OAuth 三条正常 fixture 先全部失败。旧发布器读不到虚构字段时回退为 `0`，可将三个 Surface 的真实 Provider revision 错误写入 receipt。三 rail 各构造 Claude/Codex/Gemini 的缺顶层 revision、缺 runtime revision、两份不一致、仅有旧式虚构字段、空白 fingerprint，另构造缺 Share revision，共十六类反例；旧流程四十八例全部未能按预期拒绝。现要求三个 Provider 各自顶层/runtime revision 是非负安全整数且相等、三个 runtime fingerprint 为非空白字符串、Share `configRevision` 明确为非负安全整数；正常三 rail 恢复通过，四十八例先红后绿，已有 Share、目录、receipt 排他发布、文件所有权与末次绑定 fixture 保持通过，错误在三份目录发网前拒绝且不落盘。

本项只收紧私有验收证据，不改变生产 COSY wire、site/rail、Share 路由或 receipt schema v2/revision 2；控制面复核不是跨 API 原子快照，fixture 不证明厂商接受性。Qoder 专项 Node 157/157、全量 audit Node 1106/1106、smoke Node 13/13；CLI oracle、默认自包含 reference-delta、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过；受门禁约束的外仓 `--check-sources` 未运行。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。三条 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；三份真实 receipt、登录/轮换、权威空目录、受控两段 401 与当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 CodeBuddy。

### 18.110 CodeBuddy Intl/CN 双站控制面真实投影与三 Surface revision/fingerprint 完整性复核

2026-10-09，CodeBuddy 单类别接续。推荐 `cli2api@a6502521e1e509a4257153025c642240c39cd54b` 的已提交 HEAD/tree 未变，未跟踪 `proxy.html`、`proxy.md` 继续排除；本项不推导新的 CodeBuddy wire。目标 Server `ProviderView` 实际输出顶层 `revision` 与 runtime `providerRevision`，旧 CodeBuddy mock 却给不存在的顶层 `providerRevision`，掩盖真实控制面正常路径：mock 改成真实形状后，Intl/CN 两个正常 fixture 先失败。旧 validator 读不到虚构字段时回退为 `0`，可将三个 Surface 的真实 Provider revision 错误绑定进 receipt。两站各构造 Claude/Codex/Gemini 的缺顶层 revision、缺 runtime revision、两份不一致、仅有旧式虚构顶层字段、空白 fingerprint，另构造缺 Share revision，共十六类自洽反例；旧流程三十二例全部未按预期拒绝。现在要求三个 Provider 各自顶层/runtime revision 是非负安全整数且相等、三个 runtime fingerprint 为非空白字符串、Share `configRevision` 明确为非负安全整数；正常双站恢复通过，三十二例先红后绿，已有 Share、三目录、receipt 文件/时效和末次绑定 fixture 保持通过，错误均在目录发网前拒绝。

本项只收紧私有验收证据，不改变生产 CodeBuddy wire、Intl/CN 身份、Share 路由、receipt schema v2/revision 2 或 CB-N4 disabled 决策；控制面复核不是跨 API 原子快照，fixture 不证明厂商接受性。CodeBuddy 专项 Node 104/104、全量 audit Node 1139/1139、smoke Node 13/13；CodeBuddy reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。Intl/CN 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；两份真实 receipt、CB-N4 CN 目录/接受性和当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别按循环回到 Antigravity。

### 18.111 Antigravity/AGY 双 rail 控制面真实投影与双 Provider revision 一致性复核

2026-10-09，按循环回到 Antigravity。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` 的已提交 HEAD 未变；本项不引入新 Google wire。目标 Server `ProviderView` 实际为顶层 `revision` 与 runtime `providerRevision`，旧 Antigravity mock 却只给不存在的顶层 `providerRevision`；将 mock 改成真实形状后，`antigravity_oauth`、`agy_oauth` 两条正常 fixture 先全部失败。旧 validator 虽已拒绝缺失 revision、负 revision 与空白 fingerprint，却仍读取虚构字段。双 rail × Claude/Gemini 各构造仅有旧式顶层字段、缺真实顶层 revision、缺 runtime revision、两份不一致四种自洽反例，且非目标 App 也保留旧字段以排除旁路失败；旧流程十六例均错误输出 `contract_verified/live_pending`。现在要求两个 Provider 各自的真实顶层/runtime revision 明确为非负安全整数且相等；正常双 rail 按真实投影恢复通过，十六例先红后绿，既有 Share、目录、receipt 文件/时效、revision 缺失/负数与末次绑定 fixture 保持通过，错误在目录发网前拒绝。

本项只收紧私有验收证据，不改变生产 Antigravity/AGY wire、Share 路由、AG-N6 requestType、AG-D3/compaction、receipt schema v2/revision 2 或 compaction disabled 决策；控制面复核不是跨 API 原子快照，fixture 不证明 Google 接受性。Antigravity 专项 Node 105/105、全量 audit Node 1156/1156、smoke Node 13/13；Antigravity reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。两条 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`；两份真实 receipt、AG-N6/AG-D3 专项证据和当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Claude。

### 18.112 Claude 五 operation 控制面真实投影与 Provider revision 一致性复核

2026-10-09，Claude 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 的已提交 HEAD 未变；本项不推导新的 Anthropic wire。目标 Server `ProviderView` 实际输出顶层 `revision` 与 runtime `providerRevision`，旧 Claude mock 却给不存在的顶层 `providerRevision`；mock 改为真实形状后，`oauth_inference`、Max 5x、Max 20x、Fable 5.1、Opus 5.5 五项正常 fixture 先全部失败。旧 validator 虽已拒绝缺 Provider/Share revision 与空白 fingerprint，却仍只读虚构字段。五项各构造仅有旧式顶层字段、缺真实顶层 revision、缺 runtime revision、两份不一致四种自洽反例，旧流程二十例全部错误输出 `contract_verified/live_pending`。现在要求真实顶层/runtime Provider revision 均为非负安全整数且相等；五项正常 fixture 恢复通过，二十例先红后绿，已有 plan、Share、receipt 文件/时效和末次漂移 fixture 保持通过，错误在模型目录发网前拒绝。

本项只收紧私有验收证据，不改变生产 Claude OAuth wire、Share 路由、CL-N7/CL-N8、plan projection 或 receipt schema v1/revision 1；控制面复核不是跨 API 原子快照，fixture 不证明 Anthropic 接受性。Claude 专项 Node 163/163、全量 audit Node 1177/1177、smoke Node 13/13；Claude reference-delta `--check-sources`、离线 wire profile、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。五个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`；五份真实 receipt、续线程/beta 厂商接受性和当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Codex。

### 18.113 Codex 五 operation 控制面真实投影与 Provider revision 一致性复核

2026-10-09，Codex 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192` 的已提交 HEAD 未变；本项只根据目标 Server 自身控制面合同修正私有验收，不推导新 OpenAI wire 或账号权益。真实 `ProviderView` 为顶层 `revision` 与 runtime `providerRevision`，旧 Codex mock 却给不存在的顶层 `providerRevision`；mock 改成真实形状后，Astra、三个 Image 2.5 变体与 WS prewarm 五项正常 fixture 先全部失败。旧 validator 虽已拒绝缺 Provider/Share revision 与空白 fingerprint，却仍只读取虚构字段。五项各构造仅有旧式顶层字段、缺真实顶层 revision、缺 runtime revision、两份不一致四种自洽反例，旧流程二十例全部错误输出 `contract_verified/live_pending`。现在要求真实顶层/runtime Provider revision 明确为非负安全整数且相等；正常五项恢复通过，二十例先红后绿，既有 Share、manifest、receipt 文件/时效和末次漂移 fixture 保持通过，错误在模型目录或 manifest 发网前拒绝。

本项只收紧私有验收证据，不改变生产 Codex HTTP/WS/Image wire、Share 路由、receipt schema v1/revision 1、Images disabled 或 WS prewarm 未启用决策；控制面复核不是跨 API 原子快照，fixture 不证明真实 ChatGPT 账号权益。Codex 专项 Node 138/138、全量 audit Node 1198/1198、smoke Node 13/13；Codex reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。五个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`；五份真实 receipt 和当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Cursor。

### 18.114 Cursor OAuth Account 布尔投影完整性复核

2026-10-09，Cursor 单类别接续。推荐 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` / tree `8d1c312f61d115767c9478416cb039750eaf113a` 的已提交状态未变；当前未提交的 Codex 工作树内容继续排除，CUR-N2 仍为 `reviewed_no_wire_delta`。本项根据目标 Server 自身 `AccountPublicView` 合同审计私有验收器，不引入新 Cursor wire。真实 OAuth Account 投影必带 `hasApiKey` 和 `needsRelogin` 布尔字段，旧 validator 只在它们为 `true` 时拒绝；两个字段各自缺失的反例先错误输出 `contract_verified/live_pending`。现在要求两者都明确为 `false`，两例先红后绿，均在 Provider 和模型目录请求前脱敏失败，正常 OAuth 与 API Key fixture 保持通过。

本项只收紧 OAuth Account 证据完整性，不改变生产 Cursor protobuf/session/目录 wire、OAuth/API Key 身份、Share 路由或 receipt schema v2/revision 2；控制面复核不是跨 API 原子快照，fixture 不证明真实账号接受性。Cursor 专项 Node 82/82、全量 audit Node 1201/1201、smoke Node 13/13；Cursor reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。OAuth/API Key 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；两份真实 receipt 与当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Grok。

### 18.115 Grok 三 operation OAuth Account 布尔投影完整性复核

2026-10-09，Grok 单类别接续。推荐 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f`、`sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 的已提交 HEAD 未变；后者六项未提交 Codex 文件继续排除。本项只根据目标 Server 自身 `AccountPublicView` 合同审计私有 receipt validator，不推导新 xAI wire。真实 OAuth Account 投影必带布尔 `hasApiKey` 和 `needsRelogin`，旧 validator 只在它们为 `true` 时拒绝；inference、media、remote_compaction 各自构造两个字段分别缺失、为 `null`、为字符串 `"false"` 的六种反例，旧流程十八例全部错误输出 `contract_verified/live_pending`。现在要求两字段明确为布尔 `false`，十八例先红后绿，均在 Provider 和目录请求前脱敏失败，正常三项 fixture 保持通过。

本项只收紧私有验收证据，不改变生产 Grok HTTP/WS/media/compaction wire、账号与 Share 路由、receipt schema v1/revision 1、GR-N4 版本决策或 remote compaction disabled 状态；控制面复核不是跨 API 原子快照，fixture 不证明真实 xAI 账号接受性。Grok 专项 Node 122/122、全量 audit Node 1220/1220、smoke Node 13/13；Grok reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。三个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`；三份真实 receipt、GR-N4 同账号版本/header 证据与当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Kiro。

### 18.116 Kiro 八路 Account relogin 布尔投影完整性复核

2026-10-09，Kiro 单类别接续。推荐 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 的已提交 HEAD/tree 未变、参考工作树干净；本项只根据目标 Server 自身 `AccountPublicView` 合同审计私有 receipt validator，不推导新 Kiro/Amazon Q wire。真实 Account 投影必带布尔 `needsRelogin`，旧 Builder ID、IdC、Social、API Key × `us-east-1`、`eu-central-1` 八路 validator 只在值为 `true` 时拒绝；各路分别构造字段缺失、`null`、字符串 `"false"` 三种反例，旧流程二十四例全部错误输出 `contract_verified/live_pending`。现在要求明确的布尔 `false`，二十四例先红后绿，均在 Provider 和双目录请求前脱敏失败，正常八路 fixture 保持通过。

本项只收紧私有验收证据，不改变生产 Kiro/Amazon Q EventStream、auth kind/region 与 Share 路由、KI-N5 usage authority、receipt schema v1/revision 1 或 Compact/shared cache disabled 决策；控制面复核不是跨 API 原子快照，fixture 不证明真实厂商接受性。Kiro 专项 Node 313/313、全量 audit Node 1245/1245、smoke Node 13/13；Kiro reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。八个 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；八份真实 receipt、KI-N5 专项证据与当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Qoder，其最新 TokenRouter 业务源码仍受当前会话缺失的 `project-doc` 技能门禁。

### 18.117 Qoder 三 rail Account 凭据布尔投影完整性复核

2026-10-09，Qoder 单类别接续。推荐 TokenRouter 的 `AGENTS.md` 要求当前会话不可调用的 `project-doc` 技能；本项只读取其门禁说明，未读取业务源码或运行外仓 `--check-sources`，最新业务增量继续 `unreviewed_skill_gate`。本项依据目标 Server 自身必填 `AccountPublicView` 字段，不推导新 COSY wire。旧私有 receipt 发布器对 Global PAT 的 `hasAccessToken/hasRefreshToken`、Global/CN OAuth 的 `hasApiKey` 用真假值判断，且三 rail 的 `needsRelogin` 只在 `true` 时拒绝；三 rail 共二十一种缺字段、`null`、字符串 `"false"` 反例中，十七例错误进入后续验收，四例字符串凭据反例原已拒绝。现在要求 PAT 的 `hasApiKey=true/hasAccessToken=false/hasRefreshToken=false`、OAuth 的 `hasApiKey=false/hasAccessToken=true/hasRefreshToken=true`，以及三 rail 的 `needsRelogin=false` 均为明确布尔值；二十一例全部在 Provider 与目录请求前失败且不落盘，正常三 rail fixture 保持通过。

本项只收紧私有验收证据，不改变生产 COSY wire、site/rail、Account/Provider/Share 路由或 receipt schema v2/revision 2；控制面复核不是跨 API 原子快照，fixture 不证明厂商接受性。Qoder 专项 Node 179/179、全量 audit Node 1267/1267、smoke Node 13/13；Qoder CLI oracle、默认自包含 reference-delta、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过；受门禁约束的外仓 `--check-sources` 未运行。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。三个 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；三份真实 receipt、登录/轮换、权威空目录、受控两段 401 与当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 CodeBuddy。

### 18.118 CodeBuddy Intl/CN Account 布尔投影完整性复核

2026-10-09，CodeBuddy 单类别接续。推荐 `cli2api@a6502521e1e509a4257153025c642240c39cd54b` 的已提交 HEAD/tree 未变，未跟踪的 `proxy.html`、`proxy.md` 继续排除；本项只依据目标 Server 自身 `AccountPublicView` 合同，不推导新 CodeBuddy wire。真实 Account 投影必带布尔 `hasApiKey` 与 `needsRelogin`，旧 Intl/CN 私有 receipt validator 只在值为 `true` 时拒绝；两站各构造两字段分别缺失、为 `null`、为字符串 `"false"` 的六种反例，共十二例均错误输出 `contract_verified/live_pending`。现在要求两字段明确为布尔 `false`，十二例先红后绿，均在 Provider 与三份目录请求前脱敏失败，正常双站 fixture 保持通过。

本项只收紧私有验收证据，不改变生产 CodeBuddy wire、Intl/CN 站点身份、Share 路由、receipt schema v2/revision 2 或 CB-N4 disabled 决策；控制面复核不是跨 API 原子快照，fixture 不证明真实账号接受性。CodeBuddy 专项 Node 117/117、全量 audit Node 1280/1280、smoke Node 13/13；CodeBuddy reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。Intl/CN 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；两份真实 receipt、CB-N4 国内站目录/接受性和当前工作树提交态 observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别按循环回到 Antigravity。

### 18.119 Antigravity/AGY OAuth Account 布尔投影完整性复核

2026-10-09，按循环回到 Antigravity。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` 的已提交 HEAD 未变。本项只依据目标 Server 自身 `AccountPublicView` 合同修正私有 receipt validator，不推导新 Google wire。真实 OAuth Account 投影必带布尔 `hasApiKey` 和 `needsRelogin`，旧 Antigravity/AGY 双 rail validator 却只在值为 `true` 时拒绝。两 rail 各构造两个字段分别缺失、为 `null`、为字符串 `"false"` 的六种反例，共十二例旧流程全部错误输出 `contract_verified/live_pending`。现在要求两个字段明确为布尔 `false`；十二例先红后绿，在 Provider 与双目录请求前脱敏拒绝，正常双 rail fixture 保持通过。

本项只收紧私有验收证据，不改变生产 Antigravity/AGY wire、Share 路由、AG-N6 requestType、AG-D3/compaction、目录缓存或 receipt schema v2/revision 2；控制面复核不是跨 API 原子快照，fixture 不证明真实 Google 接受性。Antigravity 专项 Node 118/118、全量 audit Node 1293/1293、smoke Node 13/13；Antigravity reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。`antigravity_oauth`、`agy_oauth` 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；两份真实 receipt、AG-N6/AG-D3 专项接受性与当前未提交工作树的 committed-target observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Claude。

### 18.120 Claude 五 operation OAuth Account 布尔投影完整性复核

2026-10-09，Claude 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 的已提交 HEAD 未变；本项只根据目标 Server 自身 `AccountPublicView` 合同修正私有 receipt validator，不推导新 Anthropic wire。真实 OAuth Account 投影必带布尔 `hasApiKey` 和 `needsRelogin`，旧五项 validator 却只在它们为 `true` 时拒绝。`oauth_inference`、Max 5x、Max 20x、Fable 5.1、Opus 5.5 各构造两个字段分别缺失、为 `null`、为字符串 `"false"` 的六种反例，共三十例旧流程均错误输出 `contract_verified/live_pending`。现在要求两字段明确为布尔 `false`，三十例先红后绿，在 Provider 与模型目录请求前脱敏拒绝，正常五项及 Opus 5.5 access-only 正例保持通过。

本项只收紧私有验收证据，不改变生产 Claude OAuth wire、Share 路由、CL-N7/CL-N8、canonical plan 或 receipt schema v1/revision 1；控制面复核不是跨 API 原子快照，fixture 不证明真实 Anthropic 接受性。Claude 专项 Node 194/194、全量 audit Node 1324/1324、smoke Node 13/13；Claude reference-delta `--check-sources`、离线 wire profile、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。五个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`；五份真实 receipt、续线程/beta 厂商接受性和当前未提交工作树的 committed-target observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Codex。

### 18.121 Codex 五 operation OAuth Account 布尔投影完整性复核

2026-10-09，Codex 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192` 的已提交 HEAD 未变。依 `openai-docs` 技能核对官方 [Create a model response](https://developers.openai.com/api/reference/resources/responses/methods/create)，但公开 Responses API 不证明私有 OAuth 权益；本项仅依据目标 Server 自身 `AccountPublicView` 合同修正私有 receipt validator，不推导新的 OpenAI wire。真实 OAuth Account 投影必带布尔 `hasApiKey` 和 `needsRelogin`，旧 Astra、三个 GPT Image 2.5 变体及 WS prewarm 五项 validator 却只在它们为 `true` 时拒绝。五项各构造两字段分别缺失、为 `null`、为字符串 `"false"` 的六种反例，共三十例旧流程错误输出 `contract_verified/live_pending`。现在要求两个字段明确为布尔 `false`，三十例先红后绿，在 Provider 和模型目录/manifest 请求前脱敏拒绝，正常五项 fixture 保持通过。

本项只收紧私有验收证据，不改变生产 Codex HTTP/WS/Image wire、Share 路由、receipt schema v1/revision 1、Images disabled 或 WS prewarm 未启用决策；控制面复核不是跨 API 原子快照，fixture 不证明真实 ChatGPT 账号权益。Codex 专项 Node 169/169、全量 audit Node 1355/1355、smoke Node 13/13；Codex reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。五个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`；五份真实 receipt 与当前未提交工作树的 committed-target observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Cursor。

### 18.122 Cursor API Key 动态目录接受前再验证

2026-10-09，Cursor 单类别接续。推荐 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` / tree `8d1c312f61d115767c9478416cb039750eaf113a` 的已提交状态未变；22 项未提交 Codex 内容继续排除，CUR-N2 保持 `reviewed_no_wire_delta`。目标 API Key rail 的模型目录是当前 Provider 静态凭据作用域下的动态 `cursor_public_api` 结果，旧私有 receipt validator 却只在初次读取时检查精确 `*-fast` 模型、来源、stale 与新鲜度。随后 receipt 和末次 Provider/Share 复核期间模型被撤下或目录权威改变，仍可能接受旧证据。回环服务让第一次目录有效，第二次分别撤下模型、标记 stale、把来源改为静态 registry；旧流程三例只查一次并错误输出 `contract_verified/live_pending`。现在仅 API Key rail 在末次绑定后经同一签名 Share/Provider 重新读目录，要求所选模型仍唯一且来源、stale、新鲜度合格，并在共同接受时刻复核两次目录时间。三例先红后绿；正常 API Key fixture 两次请求、OAuth 静态别名 fixture 一次请求均通过。

本项只收紧私有动态目录证据，不改变生产 Cursor protobuf/session/目录发布 wire、OAuth/API Key 身份、Share 路由或 receipt schema v2/revision 2；分次读取不是跨控制面/上游原子快照，也不证明真实厂商 entitlement。Cursor 专项 Node 86/86、全量 audit Node 1359/1359、smoke Node 13/13；Cursor reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。`docs/provider/cursor.md` 已同步接受门槛。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。OAuth/API Key 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；两份真实 receipt 和当前工作树的 committed-target observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Grok。

### 18.123 Grok 三 operation 动态目录接受前内容复核

2026-10-09，Grok 单类别接续。推荐 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f`、`sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 的已提交状态未变；后者六项未提交 Codex 内容排除。GR-N4 的同账号版本/header 接受性继续 `live_pending_no_wire_change`，本项不引入新 xAI wire。目标 inference、media、remote_compaction 的 receipt 已绑定初次完整目录摘要，但旧私有 validator 在 receipt 和末次 Account/Provider/Share 复核后只查旧时间戳，目录若撤下模型、增加模型或变成 stale/伪来源仍可接受。三项各构造第二次目录的模型撤下、添加、stale、伪来源、超前时间五类反例；旧流程十五例各只读一次并错误输出 `contract_verified/live_pending`。现在末次绑定后经同一签名 Share/Provider 再读目录，要求当前模型唯一、来源合法、非 stale、时间新鲜且完整 `data` 摘要与 receipt 绑定的初次摘要相同；两次时间戳在共同接受时刻复核。十五例先红后绿，三项 `upstream`→`cache_fresh` 合法来源切换的正例也通过，不要求来源字面不变。

本项只收紧私有目录证据，不改变生产 Grok HTTP/WS/media/compaction wire、目录缓存、默认 CLI 版本、group header、receipt schema v1/revision 1 或 remote compaction disabled 决策；分次读取不是跨控制面/上游原子快照，fixture 不证明真实 xAI entitlement。Grok 专项 Node 141/141、全量 audit Node 1378/1378、smoke Node 13/13；Grok reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。`docs/provider/grok-oauth.md` 已同步验收门槛。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。三个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`；三份真实 receipt、GR-N4 同账号版本/header 接受性和当前工作树 committed-target observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Kiro。

### 18.124 Kiro 八路 Claude/Codex 双目录接受前内容复核

2026-10-09，Kiro 单类别接续。推荐 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 的已提交 HEAD/tree 未变、参考工作树干净；KI-N5 context usage 继续只作 shadow，本项不推导新 EventStream wire。八个 auth-kind×region 私有 receipt 已分别绑定 Claude、Codex 的初次完整目录摘要，旧 validator 在 receipt 与末次 Account/双 Provider/Share 复核后却只重查旧时间戳。八路 × 两 App 各构造末次目录撤下模型、添加模型、标记 stale、改为伪来源或时间超前五类反例，共八十例旧流程只读首轮双目录并错误输出 `contract_verified/live_pending`。现在末次绑定后通过同一签名 Share/对应 Provider 再读双目录，要求两 App 各自模型唯一、来源受限、非 stale、四份时间戳在共同接受时刻新鲜，且当前完整 `data` 摘要等于 receipt 绑定的初次摘要。八十例先红后绿；八路 × 两 App 共十六个合法来源切换正例也通过。Claude 末次目录已失败时立即拒绝，不强求再请求 Codex。

本项只收紧私有目录证据，不改变生产 Kiro/Amazon Q EventStream、目录 TTL、auth kind/region 路由、KI-N5 计量权威、receipt schema v1/revision 1 或 Compact/shared cache disabled 决策；分次读取不是跨控制面/上游原子快照，fixture 不证明厂商接受性。Kiro 专项 Node 410/410、全量 audit Node 1475/1475、smoke Node 13/13；Kiro reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。`docs/provider/kiro-prompt-cache.md` 已同步双目录门槛。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。八个 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；八份真实 receipt、KI-N5 专项证据及当前未提交工作树的 committed-target observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Qoder，其最新 TokenRouter 业务源码仍受当前会话缺失的 `project-doc` 技能门禁。

### 18.125 Qoder 三 rail 三目录接受前内容复核

2026-10-09，Qoder 单类别接续。推荐 TokenRouter 的 `AGENTS.md` 仍要求本会话不可用的 `project-doc` 技能；没有读取其业务源码或运行外仓 `--check-sources`，最新参考增量继续 `unreviewed_skill_gate`。本项仅核对目标 Server 的私有 receipt 验收：Global OAuth、Global PAT、CN OAuth 的 Claude/Codex/Gemini 三份目录已经绑定初次完整 `data` 摘要，但旧 validator 在末次 Account/三 Provider/Share 复核后只查旧时间戳。三 rail × 三 App 各构造第二次目录撤下模型、添加模型、stale、伪来源、超前时间五类反例，共四十五例旧流程都只请求首轮目录并错误发布 `contract_verified/live_pending`。现在末次绑定后经同一签名 Share 与对应 Provider 栅栏重读三份目录，要求选定模型仍存在、来源合法、非 stale、当前完整 `data` 摘要与 receipt 初次摘要各自相同；初次和末次共六份时间戳在同一接受时刻复核。四十五例先红后绿，正常三 rail fixture 保持通过。

本项只提高私有目录证据门槛，不改变生产 COSY wire、site/rail/Account 路由、目录 TTL、receipt schema v2/revision 2 或 `live_pending` 决策；分次读取不是跨控制面/上游原子快照，fixture 不能证明真实厂商 entitlement。Qoder 专项 Node 225/225；自包含 Qoder reference-delta、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。`docs/provider/qoder-cosy.md` 已同步双轮三目录门槛。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。三份真实 receipt、登录/轮换、权威空目录、受控两段 401 与当前未提交工作树的 committed-target observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 CodeBuddy。

收尾复核：全量 Node audit 1521/1521、smoke Node 13/13，本地 server smoke 通过；三条 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`。外仓 `--check-sources` 仍因技能门禁未运行，不能把本轮自包含核验当作最新 TokenRouter 源码对比。

### 18.126 CodeBuddy Intl/CN 三目录接受前内容复核

2026-10-09，CodeBuddy 单类别接续。推荐 `cli2api@a6502521e1e509a4257153025c642240c39cd54b` 的已提交 HEAD/tree 未变，未跟踪的 `proxy.html`、`proxy.md` 继续排除。只读核对其 WorkBuddy `/v3/config` 产品目录：上游失败不使用静态回退，disabled 与 CLI agent allowlist 参与可用模型筛选；本项不推导新 CodeBuddy wire。目标 Intl/CN 私有 receipt 已绑定 Claude/Codex/Gemini 三份初次完整目录摘要，但旧 validator 在末次 Account/三 Provider/Share 复核后只查初次时间戳。两站 × 三 App 分别构造第二次目录撤下选定模型、添加模型、stale、伪来源、超前时间五类反例，共三十例旧流程均只读首轮目录并错误输出 `contract_verified/live_pending`。现在末次绑定后通过同一签名 Share 与各 App Provider 栅栏重读三份目录，要求合法来源、非 stale、选定模型恰好一次，且当前完整 `data` 摘要与 receipt 绑定的初次摘要分别相同；初次和末次共六份时间戳在共同接受时刻新鲜。三十例先红后绿，正常双站 fixture 保持通过。

本项只提高私有目录证据门槛，不改变生产 CodeBuddy wire、Intl/CN 身份、目录 TTL、receipt schema v2/revision 2 或 CB-N4 disabled 决策；分次读取不是跨控制面/厂商原子快照，fixture 不证明真实权益。CodeBuddy 专项 Node 148/148、smoke Node 13/13；CodeBuddy reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。`docs/provider/codebuddy-oauth.md` 已同步双轮三目录门槛。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。Intl/CN 两份真实 receipt、CB-N4 CN 厂商目录/接受性及当前未提交工作树的 committed-target observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别按循环回到 Antigravity。

收尾复核：全量 Node audit 1552/1552；Intl/CN 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`。本项并未生成或验收真实厂商 receipt。

### 18.127 Antigravity/AGY 双 rail Claude/Gemini 目录接受前内容复核

2026-10-09，按循环回到 Antigravity。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` 的已提交 HEAD/tree 未变，本项不推导新 Google wire。目标 `antigravity_oauth`、`agy_oauth` 的私有 receipt 已分别绑定 Claude/Gemini 两份初次完整目录摘要，但旧 validator 在末次 Account/双 Provider/Share 复核后只查旧时间戳。双 rail × 两 App 各构造第二次目录撤下所选模型、添加模型、stale、伪来源、超前时间五类反例，共二十例旧流程只读首轮双目录并错误输出 `contract_verified/live_pending`。现在末次绑定后通过同一签名 Share 与对应 Provider 栅栏重读双目录，要求权威来源、非 stale、选定模型恰好一次，当前完整 `data` 摘要各自等于 receipt 的初次摘要；初次与末次共四份时间戳在共同接受时刻新鲜。二十例先红后绿，正常双 rail fixture 保持通过。

本项只收紧私有目录证据，不改变生产 Antigravity/AGY wire、Share 路由、AG-N6 requestType、AG-D3/compaction、目录 TTL、receipt schema v2/revision 2 或 compaction disabled 决策；分次读取不是跨控制面/上游原子快照，fixture 不证明 Google 账号接受性。Antigravity 专项 Node 139/139、smoke Node 13/13；Antigravity reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。`docs/acceptance/real-acceptance-runbook.md` 已同步双轮双目录门槛。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。两条 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；真实 receipt、AG-N6/AG-D3 专项证据及当前未提交工作树的 committed-target observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Claude。

收尾复核：全量 Node audit 1573/1573；本项并未生成或验收真实 Google receipt。

### 18.128 Claude 五 operation 静态模型目录接受前一致性复核

2026-10-09，Claude 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 的已提交 HEAD/tree 未变且工作树干净；本项依据目标 Server 自身 `claude_code_wire_profile` 静态目录合同，不推导新 Anthropic wire。五项私有 receipt validator 原来只确认初次签名 Share 目录中所选模型恰好一次，不检查公开的来源、stale 与 capture 时间，也不在末次 Account/Provider/Share 复核后重读目录。五 operation 各构造第二次目录撤下模型、添加模型、stale、伪来源、capture 时间漂移五类反例，共二十五例旧流程均只请求首轮目录并错误输出 `contract_verified/live_pending`。现在初次目录须显式 `source=claude_code_wire_profile`、`stale=false`、capture 时间为正的安全整数；末次绑定后经同一签名 Share/Provider 栅栏重读，选定模型仍恰好一次，两次完整 `data` 摘要及元数据必须相同。二十五例先红后绿，正常五项 fixture 保持通过。

本项只收紧私有静态目录证据，不改变生产 Claude OAuth wire、CL-N7/CL-N8、canonical plan、receipt schema v1/revision 1 或模型目录内容；静态 capture 时间不套动态 TTL。完整目录摘要没有绑定进现有 receipt，只保证单次验收期间未漂移；分次读取不是跨控制面原子快照，fixture 不证明 Anthropic entitlement。Claude 专项 Node 220/220、smoke Node 13/13；Claude reference-delta `--check-sources`、离线 wire profile、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。`docs/provider/claude-oauth.md` 已同步双轮静态目录门槛。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。五项 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`；五份真实 receipt、续线程/beta 厂商接受性和当前未提交工作树的 committed-target observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Codex。

收尾复核：全量 Node audit 1599/1599；本项并未生成或验收真实 Anthropic receipt。

### 18.129 Codex Astra/WS 绑定目录与 Account manifest 接受前复核

2026-10-09，Codex 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192` 的已提交 HEAD/tree 未变、参考工作树干净；本项不推导新 OpenAI wire。目标 `gpt_6_astra` 和 `ws_prewarm` 私有 receipt validator 原先只在开始时从签名 Share/预期 Provider 栅栏读取公开 Codex 目录和绑定账号 `client_version` manifest，确认两者各包含一次选定模型；末次 Account/Provider/Share 复核后不再检查。两 operation 各构造第二次目录撤下或添加模型、manifest 撤下或添加模型、所选模型 `use_responses_lite` 能力变化五类反例，共十例旧流程均只读首轮目录/manifest 并错误输出 `contract_verified/live_pending`。现在末次绑定后重读两份证据，各自选定模型仍须恰好一次；完整目录 `data` 和 manifest `models` 分别按模型 id/slug 规范化顺序再比较摘要。十例先红后绿，manifest 仅行顺序变化的两项正例通过；三个 Image 2.5 operation 不套用此目录/WS 门槛。

本项只收紧私有模型证据，不改变生产 Codex HTTP/WS/Image wire、Share 路由、receipt schema v1/revision 1、Images disabled 或 WS prewarm 未启用决策。两份摘要没有写进既有 receipt，仅保证单次验收期间未漂移；分次读取不是跨 API 原子快照，fixture 不证明真实 ChatGPT 账号权益。Codex reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。`docs/provider/codex-oauth.md` 已同步双轮门槛。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。五项 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；五份真实 receipt 和当前未提交工作树的 committed-target observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Cursor。

收尾复核：Codex 专项 Node 183/183、全量 Node audit 1613/1613、smoke Node 13/13；本项并未生成或验收真实 ChatGPT receipt。

### 18.130 Cursor API Key 完整目录接受前内容复核

2026-10-09，Cursor 单类别接续。推荐 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 的已提交 Cursor 参考对象经 `--check-sources` 复核，参考工作树中未提交的 Codex 内容继续排除。本项不推导新 Cursor protobuf/session wire。目标 API Key 私有 receipt validator 已在末次 Provider/Share 绑定后重读签名目录，核对所选模型唯一、`source=cursor_public_api`、非 stale 及首末两份时间戳新鲜，却不比较完整 `data`。两个 loopback 反例分别在第二次目录增加模型、改变所选模型 `capabilities.tools`；旧流程均错误输出 `contract_verified/live_pending`。现在首末目录各将完整 `data` 按模型 id 排序后计算摘要并比较，两例先红后绿；仅目录行顺序变化的正例也通过。OAuth 的静态 alias 目录不是账号 entitlement，不加同类门槛。

本项只收紧私有 API Key 目录证据，不改变生产 Cursor protobuf/session/目录 wire、OAuth/API Key 身份、Share 路由、目录 TTL 或 receipt schema v2/revision 2。摘要没有绑定进既有 receipt，只证明一次验收期间未漂移；分次读取不是跨控制面/上游原子快照，fixture 不证明厂商权益。Cursor 专项 Node 90/90、smoke Node 13/13；Cursor reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。`docs/provider/cursor.md` 已同步完整目录门槛。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。OAuth/API Key 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；两份真实 receipt 与当前未提交工作树的 committed-target observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Grok。

收尾复核：全量 Node audit 1617/1617；本项并未生成或验收真实 Cursor receipt。

### 18.131 Grok 三 operation 目录 ID 完整性与顺序无关摘要

2026-10-09，Grok 单类别接续。推荐 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f`、`sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 的已提交参考对象经 `--check-sources` 复核；后者六项未提交 Codex 内容继续排除。GR-N4 同账号版本/header 接受性仍为 `live_pending_no_wire_change`，不推导新 xAI wire。目标 inference、media、remote_compaction 私有 receipt 已绑定初次完整目录摘要、末次绑定后再读目录，但旧 validator 仅要求所选模型 ID 唯一，允许其他条目缺 ID 或重复 ID；相同条目仅顺序变化时完整数组摘要不同，也会误拒绝。三项各构造其他 ID 重复、缺失两类反例，共六例旧流程错误输出 `contract_verified/live_pending`；三项各构造首末目录纯行顺序对调的正例，旧流程三例错误拒绝。现在要求每份目录全部 ID 非空、无首尾空白且唯一，并按 ID 排序再计算完整 `data` 摘要。六个负例与三个正例先红后绿；三项能力字段改变负例和既有模型增删、stale、伪来源、超前时间反例仍拒绝，合法来源切换仍可通过。

本项只调整私有证据规范化和失败关闭，不改变生产 Grok HTTP/WS/media/compaction wire、目录顺序/缓存、默认 CLI 版本、group header、receipt schema v1/revision 1 或 remote compaction disabled 决策；分次读取不是跨控制面/上游原子快照，fixture 不证明真实 xAI entitlement。Grok 专项 Node 155/155、smoke Node 13/13；Grok reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。`docs/provider/grok-oauth.md` 已同步摘要语义。本轮只改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件。三个 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；三份真实 receipt、GR-N4 同账号版本/header 接受性和当前未提交工作树的 committed-target observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Kiro。

收尾复核：全量 Node audit 1631/1631；本项并未生成或验收真实 xAI receipt。

### 18.132 Kiro 八路 Claude/Codex 目录 ID 完整性与顺序无关摘要

2026-10-09，Kiro 单类别接续。推荐 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 的已提交 HEAD/tree 未变且参考工作树干净；本项不推导新的 Kiro/Amazon Q EventStream wire。目标八个 auth-kind×region 私有 receipt 已绑定 Claude/Codex 两份完整目录摘要，并在末次绑定后重读；旧 validator 却只要求所选模型 ID 唯一，允许其他条目缺失、空白或重复 ID，且纯行重排会改变摘要。八路 × 两 App × 三种无效 ID 共四十八个反例在旧流程错误输出 `contract_verified/live_pending`；八路 × 两 App 的十六个纯重排正例在旧流程被错误拒绝。现在每份目录所有模型 ID 均须为非空、无首尾空白且唯一，并按 ID 排序后计算完整 `data` 摘要。上述反例先红后绿；十六个末次模型能力字段变化负例仍拒绝，原有模型增删、stale、伪来源、超前时间和合法来源切换回归保持通过。

本项只收紧私有证据规范化，不改变生产目录顺序/TTL、EventStream、auth kind/region 路由、KI-N5 计量权威、receipt schema v1/revision 1 或 Compact/shared cache disabled 决策。分次读取不是跨控制面/上游原子快照，fixture 不证明真实厂商接受性。Kiro 专项 Node 492/492、全量 audit Node 1713/1713、smoke Node 13/13；Kiro reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。八个 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`。八份真实 receipt、KI-N5 专项证据和当前未提交工作树的 committed-target observation 仍缺。最终整体 review 尚未完成，未做 UI 自动化或部署测试。下一单类别为 Qoder，其推荐 TokenRouter 业务源码仍受当前会话缺失的 `project-doc` 技能门禁。

### 18.133 Qoder 三 rail 三 App 目录 ID 完整性与顺序无关摘要

2026-10-09，Qoder 单类别接续。推荐 TokenRouter 的 `AGENTS.md` 要求当前会话可调用 `project-doc`，而本会话未加载该技能；因此没有读取或运行其业务源码，也不据此外推新的 COSY wire。本项只核对目标 Server 自身私有 receipt 验收：旧 validator 将目录 ID 强制转字符串、去空白并过滤空值后用集合找三 App 公共模型，其他条目缺失、空白、重复或非字符串 ID 仍可通过；完整数组直接计算摘要又会误拒绝纯行重排。Global OAuth、Global PAT、CN OAuth × Claude/Codex/Gemini × 四种无效 ID 共三十六个反例在旧流程错误发布 `contract_verified/live_pending`；三 rail × 三 App 的九个纯重排正例在旧流程错误拒绝。现在每份初次和末次目录均要求所有 ID 为非空字符串、无首尾空白且唯一，并按 ID 确定性排序后计算完整 `data` 摘要。上述反例先红后绿；九个末次能力字段变化反例仍拒绝，原有模型增删、stale、伪来源、超前时钟回归不变。

本项只调整私有目录证据，不改变生产 COSY wire、site/rail/Account 路由、目录 TTL、receipt schema v2/revision 2 或既有 `live_pending` 决策。分次读取不是跨控制面/上游原子快照，fixture 不能证明真实厂商 entitlement。Qoder 专项 Node 281/281、全量 audit Node 1769/1769、smoke Node 13/13；自包含 Qoder reference-delta、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。三条 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`。三份真实 receipt、登录/轮换、权威空目录、受控两段 401 和当前未提交工作树的 committed-target observation 仍缺；最终整体 review 尚未完成，未做 UI 自动化或部署测试。下一单类别为 CodeBuddy。

### 18.134 CodeBuddy 双站三 App 目录 ID 完整性与顺序无关摘要

2026-10-09，CodeBuddy 单类别接续。推荐 `cli2api@a6502521e1e509a4257153025c642240c39cd54b` 的已提交 WorkBuddy `/v3/config` 实现仍作只读参考；参考工作树未跟踪的 `proxy.html`、`proxy.md` 排除。本项不推导新 CodeBuddy wire。目标 Intl/CN 私有 receipt 已分别绑定 Claude/Codex/Gemini 初次完整目录并在末次绑定后重读；旧 validator 只要求所选模型唯一，允许其他条目缺失、空白、重复或非字符串 ID，纯行重排又会改变摘要。双站 × 三 App × 四种无效 ID 共二十四个反例在旧流程错误输出 `contract_verified/live_pending`；双站 × 三 App 的六个纯重排正例在旧流程错误拒绝。现在每份目录的所有模型 ID 均须为非空字符串、无首尾空白且唯一，按 ID 确定性排序后计算完整 `data` 摘要。上述反例先红后绿；六个末次能力字段变化反例仍拒绝，原有模型增删、stale、伪来源和超前时间回归不变。

本项只收紧私有证据，不改变生产 CodeBuddy wire、站点身份、目录 TTL、receipt schema v2/revision 2 或 CB-N4 disabled 决策。分次读取不是跨控制面/厂商原子快照，fixture 不证明真实账号接受性。CodeBuddy 专项 Node 186/186、全量 audit Node 1807/1807、smoke Node 13/13；CodeBuddy reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。Intl/CN 两个 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`。两份真实 receipt、CB-N4 CN 厂商目录/接受性和当前未提交工作树的 committed-target observation 仍缺；最终整体 review 尚未完成，未做 UI 自动化或部署测试。下一单类别按循环回到 Antigravity。

### 18.135 Antigravity/AGY 双 rail Claude/Gemini 目录 ID 完整性与顺序无关摘要

2026-10-09，按循环回到 Antigravity。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` 的已提交 HEAD/tree 未变且参考工作树干净；本项不推导新 Google wire。目标 `antigravity_oauth`、`agy_oauth` 私有 receipt 已绑定 Claude/Gemini 初次完整目录并在末次绑定后重读；旧 validator 只要求所选模型 ID 唯一，允许其他条目缺失、空白、重复或非字符串 ID，且纯行重排会改变摘要。双 rail × 两 App × 四种无效 ID 共十六个反例在旧流程错误输出 `contract_verified/live_pending`；四个纯重排正例在旧流程错误拒绝。现在每份目录所有模型 ID 均须为非空字符串、无首尾空白且唯一，按 ID 确定性排序后计算完整 `data` 摘要。上述反例先红后绿；四个末次能力字段变化负例仍拒绝，原有模型增删、stale、伪来源与超前时间回归不变。

本项只调整私有目录证据，不改变生产 Antigravity/AGY wire、AG-N6 requestType、AG-D3/compaction、目录 TTL、receipt schema v2/revision 2 或 compaction disabled 决策。分次读取不是跨控制面/上游原子快照，fixture 不证明真实 Google 账号接受性。Antigravity 专项 Node 165/165、全量 audit Node 1833/1833、smoke Node 13/13；Antigravity reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。两条 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`。两份真实 receipt、AG-N6/AG-D3 专项证据和当前未提交工作树的 committed-target observation 仍缺；最终整体 review 尚未完成，未做 UI 自动化或部署测试。下一单类别为 Claude。

### 18.136 Claude 五 operation 静态目录 ID 完整性与顺序无关摘要

2026-10-09，Claude 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 的已提交 HEAD/tree 未变且参考工作树干净；本项依据目标 Server 自身版本化 `claude_code_wire_profile` 静态目录，不推导新 Anthropic wire。目标五项私有 receipt validator 已在末次绑定后重读目录，却只要求所选模型 ID 唯一，允许其他条目缺失、空白、重复或非字符串 ID，且纯行重排会改变摘要。五项 × 四种无效 ID 共二十个反例在旧流程错误输出 `contract_verified/live_pending`；五个纯重排正例在旧流程错误拒绝。现在初次和末次目录所有 ID 均须为非空字符串、无首尾空白且唯一，按 ID 确定性排序后计算完整 `data` 摘要。上述反例先红后绿；五个末次能力字段变化负例仍拒绝，既有模型增删、stale、伪来源与 capture 时间漂移回归不变。

本项只收紧私有目录稳定性证据，不改变生产 Claude OAuth wire、静态目录内容、CL-N7/CL-N8、canonical plan 或 receipt schema v1/revision 1。摘要没有写入现有 receipt，分次读取不是跨 API 原子快照，fixture 不证明真实 Anthropic entitlement。Claude 专项 Node 252/252、全量 audit Node 1865/1865、smoke Node 13/13；Claude reference-delta `--check-sources`、离线 wire profile、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。五项 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`。五份真实 receipt、续线程/beta 厂商接受性和当前未提交工作树的 committed-target observation 仍缺；最终整体 review 尚未完成，未做 UI 自动化或部署测试。下一单类别为 Codex。

### 18.137 Codex Astra/WS 完整目录与 Account manifest 标识完整性

2026-10-09，Codex 单类别接续。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192` 的已提交 HEAD/tree 未变，参考工作树干净；本项不推导新 OpenAI wire。目标 `gpt_6_astra` 与 `ws_prewarm` 私有验收已重读公开 Codex 目录和绑定账号 manifest，并比较完整列表摘要，但只确认所选模型唯一，其他条目缺失、空白、重复或非字符串的 id/slug 均可能通过。两 operation × 目录/manifest × 四种无效标识共十六个反例在旧流程错误输出 `contract_verified/live_pending`。现在初次和末次完整目录的所有 id、manifest 的所有 slug 均须为非空字符串、无首尾空白且各自唯一，按确定性字符串顺序比较完整摘要。十六个反例先红后绿；纯目录/manifest 行重排保持通过，末次目录能力字段变化及原有模型增删、manifest `use_responses_lite` 变化仍拒绝。三个 Image 2.5 operation 不套此 Astra/WS 门槛。

本项只收紧私有模型证据，不改变生产 Codex HTTP/WS/Image wire、Share 路由、receipt schema v1/revision 1、Images disabled 或 WS prewarm 未启用决策。摘要未写入现有 receipt，分次读取不是跨 API 原子快照，fixture 不证明真实 ChatGPT 权益。Codex 专项 Node 205/205、全量 audit Node 1887/1887、smoke Node 13/13；Codex reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。五个 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`。五份真实 receipt 与当前未提交工作树的 committed-target observation 仍缺；最终整体 review 尚未完成，未做 UI 自动化或部署测试。下一单类别为 Cursor。

### 18.138 Cursor API Key 完整动态目录 ID 门槛

2026-10-09，Cursor 单类别接续。推荐 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 的已提交 Cursor 参考对象继续作只读证据，参考工作树未提交的 Codex 内容排除；本项不推导新 Cursor protobuf/session wire。目标 API Key 私有 receipt 已在末次绑定后重读动态目录、按 ID 比较完整 `data` 摘要，但只要求所选 `*-fast` 模型唯一，其他条目缺失、空白、重复或非字符串 ID 仍可通过，坏 ID 排序时还被转成空串。四个 loopback 反例在旧流程错误输出 `contract_verified/live_pending`。现在初次和末次 API Key 完整目录所有 ID 均须为非空字符串、无首尾空白且唯一，再按确定性 ID 顺序计算摘要；四例先红后绿。纯行重排仍通过，原有模型增加、能力变化、stale、伪来源和时效反例保持拒绝。OAuth 静态 alias 目录不是账号 entitlement，不套此动态目录门槛。

本项只收紧私有 API Key 目录证据，不改变生产 Cursor protobuf/session/目录 wire、OAuth/API Key 身份、Share 路由、目录 TTL 或 receipt schema v2/revision 2。摘要未写入现有 receipt，分次读取不是跨控制面/上游原子快照，fixture 不证明真实 Cursor 权益。Cursor 专项 Node 95/95、全量 audit Node 1892/1892、smoke Node 13/13；Cursor reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。OAuth/API Key 两条 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`。两份真实 receipt 与当前未提交工作树的 committed-target observation 仍缺；最终整体 review 尚未完成，未做 UI 自动化或部署测试。下一单类别为 Grok。

### 18.139 Grok 三 operation 目录摘要精确 ID 全序

2026-10-09，Grok 单类别接续。推荐 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f` 的提交态与前轮相同；`sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 也无新提交，六处未提交 Codex 改动继续排除。参考对象 `--check-sources` 复核通过，本项只修目标私有 receipt 目录比较语义，不推断新的 xAI wire，也不改变 GR-N4 的 `live_pending_no_wire_change` 决策。现有目录 ID 已要求非空、无首尾空白且唯一，但摘要排序使用 `localeCompare`；字节不同的 `café` 与 `cafe\u0301` 会比较为相等，稳定排序因而保留原行序。三个 operation 各以只交换这两个条目的首末目录构造回环正例，旧流程三例全部错误拒绝。现按精确 JS 字符串全序比较 ID，三个正例转绿，其他能力字段仍由完整 `data` 摘要绑定；对象字段的既有 canonical 及 receipt schema v1/revision 1 不变。

Grok 专项 Node 159/159、全量 audit Node 1896/1896、smoke Node 13/13；Grok reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix、文档索引、JS 语法、rustfmt 与差分空白检查均通过。三个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`；三份真实 receipt、GR-N4 同账号版本/header 接受性及当前未提交工作树的 committed-target observation 仍缺。本项仅改私有 JS 验收器、测试和文档，未重跑无变化的全量 Rust 套件；离线 fixture 不证明真实 xAI 权益，未做 UI 自动化或部署测试。下一单类别为 Kiro，最终整体 review 仍未完成。

### 18.140 Kiro 模型目录缓存的凭据、账号实例与机器身份隔离

2026-10-09，Kiro 单类别接续。推荐 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` / tree `5d22f040f0e4b0aa775e61547540b3c040293cd8` 的提交态未变、参考工作树干净；本项依据目标自身动态目录缓存和 Account 生命周期修复，不从参考推导新 EventStream wire。原 `ModelCacheKey` 已含 App、Provider revision/runtime、Account ID、auth/token generation、profile ARN 和运行区域，却不含实际 access token、进程内账号 incarnation，也未覆盖 ListAvailableModels 所发的机器身份。三个 loopback 反例分别保持同账号 ID/代际/profile 而替换 token、以同 ID/同 token/同代际重建账号实例、保持 token/profile 而更换机器 ID；旧流程三例均直接返回旧目录，未向新身份发网。

现在缓存键加入 AccountStore 的非持久 incarnation，以及 access token、认证方式、token 类型和机器 ID 的域分离 SHA-256 请求身份摘要；原文不进入新缓存键。`state.rs` 从同一次 AccountStore 读取得到账号和 incarnation，强制 refresh 后仍要求相同实例，返回目录前再核对实例、代际、请求身份、有效 profile/区域与 Provider 绑定。三例先红后绿；测试作用域以外的生产 Kiro/Amazon Q wire、模型目录 TTL、缓存来源、KI-N5 计量权威、receipt schema v1/revision 1 及 Compact/shared cache disabled 决策不变。此处的账号实例只在进程内有意义，跨控制面读取并非原子事务。

完整 Rust library 3294 passed / 1 ignored，其他目标 124 + 1 + 1 passed；`cargo check`、Clippy `--all-targets -D warnings`、rustfmt、Kiro 私有 receipt Node 492/492、全量 audit Node 1896/1896、smoke Node 13/13、Kiro reference-delta `--check-sources`、Server Provider contract/Phase 0/coverage/UI matrix 与文档索引通过。`src/state.rs` 的 Phase 0 writer 源码摘要由生成脚本同步。本轮八个 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，八份真实 receipt、KI-N5 专项证据、Compact/shared cache 的独立验收及当前工作树 committed-target observation 仍缺；不把回环 fixture 当作真实厂商接受性。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Qoder。

### 18.141 Qoder 生产 session/目录缓存的请求身份与账号实例隔离

2026-10-09，Qoder 单类别接续。推荐 TokenRouter 的 `AGENTS.md` 要求当前会话可调用 `project-doc`，但当前技能列表没有该项；依仓库门禁未读取其业务源码，也未运行外仓 `--check-sources`，最新参考增量继续为 `unreviewed_skill_gate`。本项只依据目标 Server 自身缓存、Account 生命周期和请求身份实现，不推导新 COSY wire。原 `QoderRuntimeScope` 包含 App、Provider revision/runtime、Account ID、站点/rail 与 auth/token generation，却不含进程内账号实例、实际凭据、profile/机器 token 或有效期。同 ID 同代次重建或直接变更凭据/机器身份可能复用旧 session 与权威模型目录；`runtime_is_current` 也只复核两种 generation。

现在将 AccountStore 的非持久 incarnation 与域分离 SHA-256 请求身份摘要加入 session/catalog 作用域；摘要覆盖实际 access/refresh/PAT 凭据、profile、机器 token、有效期、重新登录状态及测试端点覆盖，明文不进入缓存键。强制刷新后、缓存返回前、网络目录写入前与 generation 前均复核当前 Provider/Account 绑定、实例、代次和请求身份。缓存隔离单测覆盖同代次不同凭据与同 ID 重建；生产回环覆盖同代次 token/机器 ID 改变后第二次请求重新拉目录并生成新请求，既有三 rail/三 Surface 回归仍通过。复核不构成跨存储原子事务，进程内 incarnation 不承诺跨重启持久稳定；本项不改变 COSY wire、目录 TTL、rail/site 选择或 receipt schema。

Qoder 关键词 79/79、完整 Rust library 3297 passed / 1 ignored，其他目标 124 + 1 + 1 passed；全量 audit 与 smoke Node 测试、Clippy `--all-targets -D warnings`、rustfmt、Qoder CLI oracle、自包含 reference-delta、Server Provider/Phase 0/coverage/UI matrix 与文档索引通过。三个 `RUN_REAL=0` 分别返回 `blocked_inputs/live_pending`，三份真实 receipt、登录/轮换、权威空目录、受控两段 401、最新 TokenRouter 合规补审与当前工作树 committed-target observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 CodeBuddy。

### 18.142 CodeBuddy 双站生产目录缓存的同代次请求身份隔离

2026-10-09，CodeBuddy 单类别接续。推荐 `cli2api@a6502521e1e509a4257153025c642240c39cd54b` 的已提交 HEAD 中，自上次已审 `ead3202` 后没有新的 `internal/providers/workbuddy/` 专属提交；参考工作树两个未跟踪文档继续排除。本项依据目标 Server 自身 Account 生命周期与动态目录缓存复核，不从其他 Provider/共享改动推导新的 CodeBuddy wire。旧 `CodeBuddyRuntimeScope` 包含 App、Provider revision/runtime、Account ID、site/domain 与 auth/token generation，但同代次直接更换 access token 或 UID、同 ID 同代次重建账号仍可命中旧目录，且发起 generation 前只复核两种 generation。Intl/CN 两站的旧回环先在 access token 变化后各错误复用旧目录。

现在目录 scope 加入 AccountStore 非持久 incarnation 和域分离 SHA-256 请求身份摘要，覆盖 access/refresh 凭据、profile、有效期、重新登录状态与测试端点覆盖；缓存键不保留明文。目录 fetch 前后、缓存返回时和 generation 前均复核 Provider/Account 绑定、实例、代次及请求身份；同代次凭据/UID 变化会重新取目录，旧 stale fallback 也只能在完全相同的新作用域使用。Intl/CN × 凭据/UID 四个生产回环转绿；缓存单测验证同代次凭据变化与同 ID 账号重建不能命中旧目录。复核不是跨存储原子快照，incarnation 仅在进程内有效；本项不改上游 URL/header/payload、目录 TTL、Share 选择、Intl/CN 站点、receipt schema v2/revision 2 或 CB-N4 disabled 决策。

完整 Rust library 3300 passed / 1 ignored，其他目标 124 + 1 + 1 passed；全量 Node audit 1896/1896、smoke 13/13，Clippy `--all-targets -D warnings`、rustfmt、CodeBuddy reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、文档索引与差分空白检查通过。Intl/CN 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，没有发起真实请求。两站真实 receipt、CB-N4 国内厂商目录/接受性以及当前未提交工作树的 committed-target observation 仍缺；离线回环不能提升 `live_pending`。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别按循环回到 Antigravity。

### 18.143 Antigravity/AGY 同代次 Bearer 目录回退隔离

2026-10-09，按循环回到 Antigravity。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 与 `Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` 的已提交 HEAD、只读参考边界与前次一致；本项只修目标自身 AG-N12 缓存身份缺口，不从参考推导新 Google wire。原 `fetchAvailableModels` 缓存键含 Provider type、Account ID/incarnation、auth/token generation、project 与 URL，却不含实际请求 Bearer。即使代际不变，先用 A 成功取得目录，再将账号 token 改为 B 并令上游返回 503，旧流程仍以同键返回 A 的 stale entitlement；反例先红。能力证据写入与 API 返回前也只复核代际、实例和项目，不能识别同代次 token 变化。

现用域分离 SHA-256 摘要绑定实际 Bearer 与重新登录状态，明文不进入缓存键。A/B 的 stale fallback 不能互通；同一精确键的发布序号仍防较早请求覆盖较新请求，不同 Bearer 的并行键互不删除，避免旧 A 晚返回清掉 B 的可用目录。为防同代次异常频繁换凭据扩大 retained state，目录总条目限为 128，按获取时间/请求序号淘汰最旧项；淘汰只会使 stale 回退不可用，不会跨凭据补齐。API 返回及 Account 能力证据写入前再复核当前请求身份；同代次 token 改变时旧 stale 与 fresh 证据均拒绝。回环 stale 反例、同代次双凭据倒序发布、容量上限和既有成功空目录/账号重建/能力证据 fixture 转绿。此处同代次直接改变 token 是防御性边界；正常 refresh 仍应提升 token generation。成功空目录、24 小时 stale 上限、AG-D3、AG-N6/requestType、compaction disabled 和两条 rail 的真实验收决策均不改变。

完整 Rust library 3303 passed / 1 ignored，其他目标 124 + 1 + 1 passed；Antigravity/Phase 0 专项 Node 171/171，全量 audit Node 1896/1896、smoke Node 13/13；Clippy `--all-targets -D warnings`、rustfmt、Antigravity reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、文档索引和差分空白检查通过。两条 `RUN_REAL=0` 分别为 `blocked_inputs/live_pending`，没有发起真实请求。两份真实 receipt、AG-N6/AG-D3 专项接受性及当前未提交工作树的 committed-target observation 仍缺，不能将回环 fixture 解释为 Google live。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Claude。

### 18.144 Claude 续线程别名的账号实例与凭据隔离

2026-10-09，Claude 单类别接续。只读核对推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 的 `claude_executor_tool_state.go`；其 message ID 别名存储没有本 Server 多用户 Share/Account 的身份边界，因此本项按目标自身 CL-N7 缓存和 Account 生命周期设计，不推导新的 Anthropic wire。旧作用域已有 Share、用户、显式 session、Provider revision/runtime、Account ID 和身份代次，却没有进程内账号实例、token refresh 代次或实际出站凭据。相同 ID/代次重建账号，或直接改 access token 而代次不变，可能错误复用旧工具别名。

现以 Account incarnation、token refresh generation 和域分离 SHA-256 摘要隔离别名；摘要包含最终 Authorization Bearer 与当前账号 refresh token、profile、有效期、重新登录状态，缓存键不保留明文。若当前账号 access token 与最终出站 Authorization 不一致，当前请求不读写续线程别名，避免并发变化导致旧 wire 被记在新身份下。同代次改 token 的回环在发网前拒绝无声明续接，恢复原 token 后仍能命中原状态；单元 fixture 覆盖账号重建和摘要变化。缓存仍只有进程内 10 分钟/1024 条/8 MiB 上限，不提供跨重启恢复，也不改变 Claude OAuth wire、Share 路由、CL-N8、模型目录或 receipt schema。

完整 Rust 3303 passed / 1 ignored，其他目标 124 + 1 + 1 passed；Node audit/smoke 1909/1909，Clippy `--all-targets -D warnings`、rustfmt、Claude reference-delta `--check-sources`、离线 wire profile、Server Provider/Phase 0/coverage/UI matrix、文档索引与差分空白检查均通过。五项 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，没有发起真实请求。五份真实 receipt、thread/beta 厂商接受性和当前未提交工作树的 committed-target observation 仍缺；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Codex。

### 18.145 Codex previous-response 工具上下文的账号实例与凭据隔离

2026-10-09，Codex 单类别接续。只读核对推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 的 Codex 续传实现和 `codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192` 按下游 API Key ID 分 owner 的本地 response cache；后者的匿名空间不适合移入本 Server 的签名 Share。目标旧 `PreviousResponseCacheScope` 只有 Share、principal、runtime fingerprint 与 workspace；同一账号同代次直接换 token 后，新请求仍会命中旧 `response_id` 的工具上下文。精确作用域回归先在旧实现复现相等的缓存键。

现新增 Provider ID/revision、Account ID/incarnation、auth/token generation 与域分离 SHA-256 凭据摘要，覆盖 access/refresh/ID token、token type、extra headers、verified subject、有效期与 relogin 状态；缓存键不保留明文。HTTP 和 WebSocket 共用作用域，缓存实体与 tombstone 都按新键隔离。换 token 后旧工具上下文未命中，恢复原 token 后可命中原键；缓存层 fixture 验证同 ID 账号实例变化。HTTP 在最终 OAuth Authorization 形成后再次核对：已注入历史上下文时若身份漂移，发网前 409；无需旧上下文的请求改在最终凭据作用域写入新成功状态。WebSocket 每个新 `response.create` 都比对当前账号与连接 Authorization，凭据变化要求重连。绑定 Share 的账号禁止直接删除，测试不绕过这项订阅身份保护。此改动不改变 OpenAI/Codex wire、模型目录、WS/HTTP fallback、普通 continuation 与缺历史上下文的 409 判定、TTL/容量、receipt schema 或真实验收状态。

Codex 关键词 Rust 409/409、完整 library 3305 passed / 1 ignored、其他目标 124 + 1 + 1 passed；Node audit/smoke 1909/1909，Clippy `--all-targets -D warnings`、rustfmt、Codex reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、文档索引与差分空白检查通过。五项 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，没有发起真实请求。五份真实 receipt、当前未提交工作树的 committed-target observation 仍缺；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Cursor。

### 18.146 Cursor parked h2 与 Responses 续传的精确凭据隔离

2026-10-09，Cursor 单类别接续。只读核对推荐 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 的已提交 `open-sse/services/cursorSessionManager.ts`：其 parked h2 stream 按 conversation ID 保留并由同一流接收工具结果，适合单层代理的续传，但不能直接用作本 Server 的多租户 Share/账号身份边界；参考工作树未提交 Codex 内容继续排除，不推导新 Cursor protobuf 或厂商 wire。目标 OAuth session 原来只含账号 ID、auth/token generation，同代次直接换 access token、机器 ID 或同 ID 重建可找到旧 h2 stream；completed Responses scope 甚至没有 token generation。OAuth 旧作用域在换 token 的定向回归中先证明相等。API Key 在已验证账号 ID 不变时，同代次更换 key 也可能复用旧 session。

现在 OAuth session 与 completed Responses 共用 AccountStore 同一快照中的进程内 incarnation 和域分离 SHA-256 请求身份摘要，绑定规范化 access token、Cursor 机器/配置身份、refresh/ID token、token type、extra headers、有效期和重新登录状态；API Key session 即使验证账号 ID 相同也绑定实际 key 摘要。作用域不存明文。取用 parked stream、解析凭据、开启 h2 后及会话就绪时复核当前作用域；漂移时关闭已取得的 stream 并返回冲突。正常同绑定 401 refresh 仍可重建 session key，成功 Responses 状态改按刷新后的最终作用域写入。conversation affinity 故意可跨 refresh 保持稳定，但实际 session/response 查找必须有精确作用域。单测覆盖 OAuth 同代次 token/机器变化、同 ID 账号重建和已验证 API Key 同代次轮换；既有 401 恢复回归保持通过。这些分次读写不构成跨存储原子事务，incarnation 只在进程内有效；生产 wire、目录、receipt schema 均不改变。

完整 Rust library 串行 3307 passed / 1 ignored，其他目标 124 + 1 + 1 passed；首次并行全量仅账号额度等待的既有时序测试预期 400、实际 502，单独复跑与串行全量均通过。Cursor 私有 receipt Node 95/95、全量 Node audit 1896/1896、smoke 13/13，Clippy `--all-targets -D warnings`、reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、文档索引、rustfmt 和差分空白检查通过。OAuth/API Key 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，两份真实 receipt 与当前未提交工作树 committed-target observation 仍缺；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Grok。

### 18.147 Grok 模型目录与 reasoning 能力的同代次 Bearer 隔离

2026-10-09，Grok 单类别接续。只读核对推荐 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f` 的已提交 CLI 模型请求与 `sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 的 observed-model 请求：两者都用当前账号 Bearer 请求 `/v1/models`，但不直接提供本 Server 多租户 Share 的目录授权模型；后者六项未提交 Codex 文件继续排除。GR-N4 同账号版本/header 接受性仍为 `live_pending_no_wire_change`，本项不推断新 xAI wire。目标旧 `GrokModelCatalogScope` 已含 Account incarnation 与两种 generation，却不含实际 Bearer。同 ID、同代次直接将 access token 从 A 改为 B 后，旧生产回环仍向 B 暴露 A 的 fresh reasoning capability；反例先红。

现为目录 scope 增加规范化实际 Bearer 与 relogin 状态的域分离 SHA-256 摘要，不在缓存键保留明文。Provider/Account 绑定和请求身份在发网前、401 强刷前、结果接受前复核；A 的迟到 401 不得强刷当前 B。缓存发布仍按账号实例、Provider revision、auth/token generation 拒绝旧代际，但同代次不同摘要各留精确条目，避免 A 的迟到请求驱逐 B；全局最多保留 128 条，按抓取时间与请求序号淘汰。`ServerState` 的 fresh capability lookup 从同一账号快照派生摘要，B 无法读取 A 的 reasoning 菜单。测试覆盖同代次换 token 后重新发目录请求、旧能力失效、双 Bearer 发布和容量边界；正常单账号 401 恢复仍保持同绑定。分次复核不是跨存储原子事务，未改变模型 URL/header、TTL、ETag/304、stale 展示、HTTP/WS wire 或真实 receipt schema。

完整 Rust library 串行 3310 passed / 1 ignored，其他目标 124 + 1 + 1 passed；Grok 私有 receipt Node 159/159、全量 audit Node 1896/1896、smoke Node 13/13。Clippy `--all-targets -D warnings`、rustfmt、Grok reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、文档索引和差分空白检查通过；Phase 0 的 writer/compatibility 生成摘要已随源码更新。inference、media、remote_compaction 的 `RUN_REAL=0` 分别返回 `blocked_inputs/live_pending`，三份真实 receipt 和 GR-N4 同账号版本/header 厂商证据仍缺。当前工作树未提交，不能生成本轮 committed-target observation；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Kiro。

### 18.148 Kiro SQLite 本地 prompt-cache 估算的同代次凭据隔离

2026-10-09，Kiro 单类别接续。只读核对推荐 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 的提交态及既有 KI-N5 shadow 门槛；本项只修目标 Server 自身的本地估算身份边界，不从参考推导新 EventStream wire。生产模型目录缓存先前已用实际请求身份隔离，但 SQLite prompt-cache namespace 只有 Account ID、auth/token generation、Provider、Share、用户、session 和 region。固定 session、账号与代际后只换 access token，旧 namespace 完全相同的红灯回归已复现。

现将独立域的 SHA-256 请求身份摘要加入 prompt-cache namespace，覆盖规范化出站 Bearer、refresh token、实际机器 ID、profile ARN、区域、endpoint、认证方式、token type 和 relogin 状态；原文不写入 namespace。直接调用 fallback 与绑定 Provider 两条入口均使用同一函数；401 刷新后的转发循环重新准备请求，因此重建 namespace。摘要由持久化 Account 字段稳定导出，**不加入非持久 Account incarnation**，保留 KI-03 相同身份在进程重启后 TTL 内命中 SQLite 的合同。换 Bearer/机器身份不复用旧估算，同凭据恢复原键；新增 SQLite 重启命中与换凭据 miss 回归。相同 ID、代际及全部有效身份字段的删除重建仍不能由此区分，若要完全解决须另行引入持久账号实例标识；该剩余边界只影响本地估算，不改变上游 wire/账单。

KI-N5 context usage 仍只作 shadow，缺八个 auth-kind×region 真实 receipt 前不切换生产计量权威；Compact/shared cache 保持 disabled。此轮不做 UI 自动化或部署测试，不把离线 fixture 当作厂商接受性。完成 Kiro 离线验证后下一单类别为 Qoder，其推荐 TokenRouter 最新业务源码仍需重新核对 `project-doc` 技能门禁；全部项目的最终整体 review 尚未完成。

Kiro 定向 Rust 195/195，完整 Rust library 3312 passed / 1 ignored，集成目标 124 + 1 + 1 passed；默认测试线程栈下既有 CodeBuddy provider-test 单独复现栈溢出，设置 `RUST_MIN_STACK=16777216` 后单测及完整串行套件均通过，未将此跨类别现象归因于 Kiro。`cargo check`、Clippy `--all-targets -D warnings`、rustfmt、Kiro receipt Node 492/492、全量 audit Node 1896/1896、smoke Node 13/13、Kiro reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、文档索引及差分空白检查通过。八个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，八份真实 receipt、KI-N5 专项证据和当前未提交工作树的 committed-target observation 仍缺；本轮不生成伪提交态记录。下一单类别为 Qoder。

### 18.149 Qoder 公开目录、alias 路由和精确模型键一致性

2026-10-09，Qoder 单类别接续。推荐 TokenRouter 的 `AGENTS.md` 仍要求本会话不可用的 `project-doc` 技能；只读取门禁说明，没有读取其业务源码或运行访问外仓的 `--check-sources`，最新源码增量继续为 `unreviewed_skill_gate`。本项只修目标 Server 自身的目录/请求语义，不推导新的 COSY wire。旧实现对 live catalog 的每个启用原始 key 都先投影公开模型，再按 ID 排序去重；但请求解析会优先将公开 alias 改写到固定 route。若上游同时启用 `claude-opus-4-6` 原始 key 而未启用 `ultimate`，目录会发布一个实际请求必然 403 的 ID；两者都启用时还可能用原始 key 的 capability 冒充 `ultimate`。未知厂商 key 一律被转小写，带首尾空白的目录 key 被裁剪，又让公开 ID、请求 route 和上游原始 `model_config` 不一致。三组定向测试在旧实现先红。

现在目录 parser 要求上游 key 非空、无首尾空白并原样存储；请求解析只对已审 Global/CN alias 做 ASCII 大小写不敏感匹配，未知 key 保持精确大小写。公开模型必须满足“以该 ID 请求时仍解析到同一个启用的原始 key”，否则跳过被 alias 遮蔽的原始条目；只有真实启用的 alias route 才发布 alias ID 与其 capability。两站 alias 列表逐项反例、同名原始 key 与真实 route 双启用、未知大小写和空白 key 回归转绿。成功空目录、独立账号/site/rail 绑定、模型目录 TTL、请求体 wire、receipt schema v2/revision 2 均不变；这不证明 TokenRouter 最新实现或真实 Qoder entitlement。

Global OAuth、Global PAT、CN OAuth 的登录/轮换、权威空目录、受控两段 401 及三个真实 rail receipt 仍分别待证，当前工作树也没有可追加的 committed-target observation；不要将离线 fixture 升为 live。Qoder 离线验证收口后下一单类别为 CodeBuddy。最终整体 review 尚未完成，不做 UI 自动化或部署测试。

Qoder 定向 Rust 81/81，完整 Rust library 3314 passed / 1 ignored，其他目标 124 + 1 + 1 passed（以 `RUST_MIN_STACK=16777216` 串行运行，绕开前轮确认的既有 CodeBuddy 默认栈溢出）；`cargo check`、Clippy `--all-targets -D warnings`、rustfmt、Qoder receipt Node 281/281、全量 audit Node 1896/1896、smoke Node 13/13、自包含 Qoder reference-delta、CLI oracle、Server Provider/Phase 0/coverage/UI matrix、文档索引与差分空白检查通过。三条 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`；未读取受门禁的 TokenRouter 业务文件，未做 UI 自动化或部署测试，未提交本轮工作树。下一单类别为 CodeBuddy。

### 18.150 CodeBuddy `/v3/config` 业务码与原始模型 ID 的精确门槛

2026-10-09，CodeBuddy 单类别接续。推荐 `cli2api@a6502521e1e509a4257153025c642240c39cd54b` 的已提交 WorkBuddy `client.go::Models` 从 `/v3/config` 读取权威目录、失败不以静态目录补齐；`catalog.go::catalogModel` 原样使用上游 `model.ID`，CLI allowlist 也按精确 ID 匹配。参考工作树未跟踪的 `proxy.html`、`proxy.md` 继续排除。本项不推导新的聊天 wire，而是按目标 Server reviewed allowlist 的更严格身份边界复核目录。旧 parser 把每个上游 ID 裁剪并转小写；`FAST-MODEL` 因而可被错误提升为 Intl 已审核 `fast-model`，带首尾空白的 ID 也被悄悄改写。若顶层业务 `code` 存在但不能解析，旧逻辑会将其视作缺字段，继续接受看似有效的 `data.models`。两组定向回归在旧实现先红。

现在要求每个目录 ID 非空且无首尾空白，按上游原文做精确重复检查和站点 reviewed allowlist 交集；大小写不同的启用项只作为未审核漂移计数，不改写成审核模型。顶层业务 `code` 若存在则必须可解析且等于 0，非数字字符串、`null`、布尔或对象失败关闭；缺 `code` 的既有兼容响应和可解析字符串 `"0"` 保持可用。成功空目录、同站同账号的 stale 策略、目录 TTL、Provider/Share/Account 绑定、非流/流 wire 与 receipt schema v2/revision 2 不变；CB-N4 `deepseek-v4.1-flash` 仍 disabled。CodeBuddy parser 定向回归转绿，真实 Intl/CN 厂商目录及两站 receipt 仍需独立验收。当前未提交工作树不能伪造 committed-target observation，最终整体 review 尚未完成；不做 UI 自动化或部署测试。离线验证收口后按循环回到 Antigravity。

CodeBuddy 定向 Rust 77/77（含 parser 13/13），完整 Rust library 3316 passed / 1 ignored，其他目标 124 + 1 + 1 passed；`cargo check`、Clippy `--all-targets -D warnings`、rustfmt、CodeBuddy receipt Node 186/186、全量 audit Node 1896/1896、smoke Node 13/13、CodeBuddy reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、文档索引与差分空白检查通过。Rust 完整与 CodeBuddy 定向套件以 `RUST_MIN_STACK=16777216` 运行；默认线程栈下既有 CodeBuddy Provider test 仍会栈溢出，单纯将外层测试 future 装箱无效且该尝试已撤回，不能声称问题解决。Intl/CN 的 `RUN_REAL=0` 分别为 `blocked_inputs/live_pending`，无真实请求；本轮未做 UI 自动化或部署测试。下一单类别按循环回到 Antigravity。

### 18.151 Antigravity 模型目录迟到成功响应的发布一致性

2026-10-09，按循环只处理 Antigravity。只读核对推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 和 `Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` 的冻结提交态；Manager 的 `fetchAvailableModels` 以原始模型 key 保留目录，但本项不推断新的 Google wire。目标自身 AG-N12 的目录缓存已按账号实例、身份代际与请求 Bearer 隔离，`publish_catalog` 也会拒绝旧请求覆盖新目录；然而调用方忽略发布结果，旧请求若晚于同一精确键的新请求成功返回，仍把旧目录当 `stale=false` 返回。倒序回环在旧实现先得到 `gemini-old`，而已发布缓存是 `gemini-new`。

现在成功响应发布遭拒时，在同一缓存锁下查找精确键：若较新的同身份目录存在，返回其完整 descriptors、revision 与抓取时间，仍作为该次已有权威目录的非 stale 展示；若新账号代际已经取代旧键，返回不可重试的 409，不把已失效身份的晚到成功响应当作 entitlement。控制层保留 409，不再统一改为 502。两种倒序回归和既有晚到旧 Bearer/成功空目录/缓存容量 fixture 覆盖此边界。成功空目录、同代次不同 Bearer 并行键、24 小时 stale fallback、AG-N6/requestType、AG-D3、compaction disabled、双 rail receipt schema 和真实验收门槛不变；缓存锁只保证本进程发布一致性，不构成跨存储原子快照。

两条真实 `antigravity_oauth` / `agy_oauth` receipt、AG-N6 与 AG-D3/compaction 专项厂商证据以及当前未提交工作树的 committed-target observation 仍缺，保持 `blocked_inputs/live_pending`；不得把回环 fixture 升级为真实 Google 接受性。下一单类别为 Claude，最终整体 review 尚未完成；本轮不做 UI 自动化或部署测试。

验证收口：最终代码的完整 Rust library 3319 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216` 串行运行，继续绕开既有 CodeBuddy 默认线程栈溢出）；`cargo check`、Clippy `--all-targets -D warnings`、rustfmt、Antigravity 私有 Node 165/165、全量 audit Node 1896/1896、本地 smoke Node 13/13 与服务回环均通过。Antigravity reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、文档索引、差分空白检查也通过。因控制层源码变化，按 Phase 0 生成器更新 Provider writer 的当前源码摘要；全量 Node 首次 4 项失败均由旧摘要触发，重新生成后全绿。服务 smoke 首次与 Rust 编译锁争用，预构建后重跑通过。离线 readiness 按 `RUN_TESTS=0 RUN_REAL=0` 返回预期 `blocked_inputs`：明确跳过测试并缺真实凭据/部署验收，不把它计为通过。两条 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，没有发起真实请求。

### 18.152 Claude 续线程 message ID 重用时的别名冲突隔离

2026-10-09，按循环只处理 Claude。只读复核推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 的 `claude_executor_tool_state.go`：参考以 message ID 保存、后写覆盖工具别名，未提供本 Server 的 Share/用户/Account 身份边界。目标已有更精确的作用域、容量和 TTL，但同一精确作用域的两个成功响应若异常复用同一上游 message ID、却携带不同别名映射，旧缓存仍后写覆盖。后续 continuation 会任选最后一份映射，可能错误改写历史工具名。缓存单测先复现覆盖反例。

现在同一精确 key 的异映射重复发布会将该 key 标记为冲突，保留原 TTL/容量记账；之后的发布不能解除冲突。lookup 区分缺失与冲突：缺必需历史状态仍为原有 404；已知冲突则即使客户端重新携带工具声明，也在发网前返回 409，要求通过 thread create 重放完整会话。同映射重复发布仍可正常刷新；其他 Share、用户、session、Provider/runtime、Account 实例和凭据作用域不受影响。这是目标 Server 的本地状态安全边界，不推断新的 Anthropic thread wire；TTL 到期、进程重启或容量淘汰后不承诺识别曾经冲突的 ID。五项真实 operation receipt 与续线程/beta 厂商接受性仍独立 `live_pending`，不能用回环 fixture 提升。

本轮不做 UI 自动化或部署测试；当前未提交工作树不能补写 committed-target observation。离线验证收口后下一类别为 Codex，最终整体 review 尚未完成。

验证收口：缓存层异映射 message ID 回归先红后绿，真实转发回环证明带新工具声明的续接在冲突时仍不发第三次上游请求。最终完整 Rust library 3321 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216` 串行运行，沿用既有 CodeBuddy 默认栈溢出的规避条件）；`cargo check`、Clippy `--all-targets -D warnings`、rustfmt、Claude 私有 Node 252/252、全量 Node audit 1896/1896、Node smoke 13/13 与本地服务 smoke 均通过。Claude reference-delta `--check-sources`、离线 wire profile、Server Provider/Phase 0/coverage/UI matrix、文档索引及差分空白检查通过；因 `state.rs` 源码变化，Phase 0 Provider writer 摘要由生成器刷新。五项 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，未发起真实请求。

### 18.153 Codex previous-response 不透明 ID 的精确身份边界

2026-10-09，按循环只处理 Codex。只读核对推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 与 `codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192` 的冻结提交态；参考项目中的 ID 裁剪不能作为本 Server 签名 Share/用户/账号工具上下文的授权规则。目标原有 `previous_response_id_from_value` 和 `PreviousResponseCache::cache_key` 均对响应 ID 调用 `trim()`。同一精确 scope 内预存 `resp-a` 的历史 tool call 后，以 `" resp-a"` 或 `"resp-a "` 请求，旧代码会错误复用 `resp-a` 的工具历史并注入当前请求。缓存命中与请求提取两条反例先红。

现在请求提取保留原始字符串；缓存键仅接受非空、至多 512 字节、无首尾空白的精确 ID，写入完成响应时也不再裁剪上游 ID。HTTP 与 WebSocket `response.create` 共用这两个边界；带未配对 tool output 的无效/未命中 ID 因找不到历史按现有 `response_context_unavailable` 409 在发网前失败关闭，普通无依赖 continuation 仍沿用既有清洗/转发行为。合法 ID、同账号精确作用域、TTL/容量、tombstone、Share 策略、成功 terminal 写入、实际 Codex wire 与五份 receipt schema 均不变。这是目标本地身份一致性修复，不从参考推断新的 OpenAI 协议，也不能把回环当真实厂商接受性。

五个真实 operation receipt、Astra/Image 2.5/WS prewarm 厂商接受性及当前未提交工作树的 committed-target observation 仍缺，继续 `live_pending`；最终整体 review 尚未完成。本轮不做 UI 自动化或部署测试，离线验证收口后下一类别为 Cursor。

验证收口：缓存键与请求提取两条红灯先复现错误裁剪，修复后连同无历史工具输出的精确注入回归均通过。最终完整 Rust library 3324 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216` 串行运行，沿用既有 CodeBuddy 默认栈溢出的规避条件）；`cargo check`、Clippy `--all-targets -D warnings`、rustfmt、Codex 私有 Node 205/205、全量 Node audit 1896/1896、Node smoke 13/13、本地服务 smoke 均通过。Codex reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、文档索引及差分空白检查通过。`RUN_TESTS=0 RUN_REAL=0` 离线 readiness 因明确跳过测试、缺真实凭据和部署验收返回预期 `blocked_inputs`，不能计为发布通过；五项 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，无真实请求。

### 18.154 Cursor 续传 ID 的精确身份边界

2026-10-09，按循环只处理 Cursor。推荐 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 的已提交 Cursor session/executor 路径仍只作 parked-stream 机制参考；22 项未提交 Codex 工作树内容继续排除，CUR-N2 保持 `reviewed_no_wire_delta`。目标 Server 自身的已完成 Responses 缓存键、parked response/tool 索引与消费 claim、工具结果配对和 Responses 历史去重原先会裁剪不透明 ID。`" resp-a"` 因而可能命中 `"resp-a"` 的已有状态，`" call-a "` 可能被视为另一工具调用的结果。缓存、session、请求构造三组反例在旧实现先红；历史去重新增同类回归。

现在缓存与 parked 索引只接受非空、无首尾空白的原始 ID；工具结果校验按原始 `call_id` 去重并拒绝空白边界，cold-resume 只按精确结果 ID 判定，Responses 历史合并对调用和结果 ID 均拒绝首尾空白，错误不回显客户端 ID。复核发现 Gemini 显式 function-response ID 在提取阶段也被裁剪，现保留原值交由统一校验拒绝；省略 ID 时既有 name fallback 不变，新增 Gemini 反例。这样带空白的续接不能借用另一条已完成响应、parked stream 或已消费 claim；合法 ID、原有精确 Share/用户/Provider/凭据作用域、TTL/容量、OAuth/API Key 双 rail、protobuf wire 与 receipt schema 均不变。这是本地状态身份安全修复，不推导新厂商 wire，也不把离线 fixture 当成真实 Cursor entitlement。

两份 OAuth/API Key 真实 receipt 和当前未提交工作树的 committed-target observation 仍缺，保持独立 `live_pending`；最终整体 review 尚未完成。不做 UI 自动化或部署测试。下一单类别为 Grok。

验证收口：缓存、session、结果匹配三处反例在旧实现先红；修复后连同 Responses 历史合并和 Gemini 显式 ID 回归均通过。最终代码完整 Rust library 3329 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216` 串行运行，沿用既有 CodeBuddy 默认栈溢出的规避条件）；`cargo check`、Clippy `--all-targets -D warnings`、rustfmt、Cursor 私有 Node 95/95、全量 Node audit/smoke 1909/1909、本地服务 smoke 均通过。Cursor reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、文档索引及差分空白检查通过。OAuth/API Key 的 `RUN_REAL=0` 分别为 `blocked_inputs/live_pending`，无真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因显式跳过本地测试、缺真实凭据和未做部署验收返回预期 `blocked_inputs`，不能计为发布通过。

### 18.155 Grok reasoning replay 的同代次账号请求身份隔离

2026-10-09，按循环只处理 Grok。只读核对推荐 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f` 的已提交 CLI adapter 使用当前账号 Bearer；`sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 的六项未提交 Codex 文件继续排除。参考不定义本 Server 多租户 reasoning proof 的授权作用域，GR-N4 同账号版本/header 门槛仍不借此改 wire。目标目录缓存已经按实际 Bearer 隔离，但本地 reasoning replay scope 只有 Account ID 和 auth/token generation。固定 Share、用户、session、模型、turn、Provider 与同一账号代际，仅把 access token 从 A 改成 B，旧 HTTP 回环错误地为 B 注入 A 的 opaque reasoning proof；定向反例先红。

现在状态层在单个账号读锁下取得进程内 Account incarnation、token generation 与已有的规范化 Bearer/relogin 域分离 SHA-256 指纹；replay scope v2 将实例和指纹纳入哈希，HTTP/WS 共用。成功终态提交前再精确复核，旧身份迟到响应不能写入当前身份的 proof；同身份正常 replay、既有 CAS、30 分钟 TTL、容量、一次 pre-commit 明确拒绝恢复与跨 Share/用户/rail 隔离保持不变。凭据原文不存进 scope。固定代际 Bearer 切换的真实转发回环、迟到提交拒绝及 scope 每维区分单测已转绿。这是目标 Server 本地状态隔离，不推断新的 xAI wire；分次复核不是跨存储原子事务，离线测试不证明厂商接受性。

inference、media、remote_compaction 三项真实 receipt、GR-N4 同账号版本/header 接受性及当前未提交工作树的 committed-target observation 仍缺，继续独立 `live_pending`。最终整体 review 尚未完成，本轮不做 UI 自动化或部署测试；离线验证收口后下一类别为 Kiro。

验证收口：旧 HTTP 回环先复现同代次 Bearer 换用后错误注入 1 项 reasoning proof，修复后为 0；旧身份迟到提交在新身份下拒绝，scope 单测覆盖 Account incarnation 与请求身份摘要，摘要的调试输出脱敏。Grok 关键词 Rust library 199/199、相关集成 2/2；最终代码完整 Rust library 3331 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216` 串行运行，沿用既有 CodeBuddy 默认栈溢出的规避条件）。`cargo check`、Clippy `--all-targets -D warnings`、rustfmt、Grok 私有 Node 159/159、全量 Node audit/smoke 1909/1909、本地服务 smoke 均通过；首次本地 smoke 因并行编译锁争用未启动，编译后单独重跑成功。Grok reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、文档索引与差分空白检查通过；Phase 0 源码摘要由生成器刷新。三个 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，无真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因明确跳过测试、缺凭据与未做部署验收返回预期 `blocked_inputs`，不能算发布通过。

### 18.156 Kiro SQLite 本地估算的持久账号实例隔离

2026-10-09，按循环只处理 Kiro。只读复核推荐 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 的已提交 prompt-cache 实现；目标自身的本地 SQLite 估算已有请求凭据摘要，但同 ID、同 generation、同凭据删除重建后仍复用旧 namespace。定向测试在旧实现先红，证实旧估算可命中。现为 Kiro/Amazon Q AccountStore 账号持久化随机 128-bit owner ID：首次创建生成、普通 upsert/刷新/重启保留，在线删除重建和 ProviderType 切换轮换；生产 `prepare_bound_request` 把 owner ID 纳入缓存 namespace。旧账号文件无字段时按 ProviderType 与 ID 派生稳定迁移 ID，下次保存持久化。SQLite 重启保持合法 TTL 命中，账号重建后相同请求不读旧估算；生产绑定测试验证同一 Provider、session、凭据与两种代际下仅 owner ID 发生变化。owner ID 只用于本地计量隔离，不是出站凭据或上游 cache hit 证明；缓存失败仍不换号或改变请求成功条件。

无法从内容完全相同的离线手工重建旧 `accounts.json` 追溯删除事件；直接未绑定 AccountStore 的调用也只使用独立占位作用域。未推断新 EventStream wire，KI-N5 仍仅 shadow，Compact/shared cache 仍 disabled。八份真实 auth-kind×region receipt 各自 `live_pending`，当前未提交实现不产生 committed-target observation；最终整体 review 尚未完成，未做 UI 自动化或部署测试。离线验证收口后下一类别为 Qoder。

验证收口：账号 owner、旧存储迁移、SQLite 估算隔离与生产 `prepare_bound_request` 定向测试通过；完整 Rust 串行回归最终为 library 3335 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216`）。首次与全量 Node 审计并跑时，既有 `accepted_provider_commit_survives_caller_cancellation` 时序测试失败；Node 完成后单测和完整 Rust 独立重跑均通过，本轮未改该测试。全量 Node audit 1896/1896、smoke Node 13/13、`scripts/static-checks.sh`、`cargo check`、Clippy `--all-targets -D warnings`、rustfmt、本地服务 smoke、Kiro reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、文档索引与差分空白检查通过；Phase 0 源码摘要已由生成器刷新。八个 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`，没有厂商真实请求或 receipt。

### 18.157 Qoder 显式无效 usage 不得被本地补零伪装

2026-10-09，按循环只处理 Qoder。推荐 TokenRouter 当前 `AGENTS.md` 要求当前会话已加载 `project-doc`，但技能列表没有该项；不读取其业务源码，也不运行访问业务对象的 `--check-sources`，最新增量继续 `unreviewed_skill_gate`。读取门禁的同一次本地检查误附带只读 Git 状态/HEAD 命令，已停止后续外仓访问；不把这些元数据当作业务审计。本项依据目标 Server 自身计量正确性，不推断新 COSY wire。

旧 Qoder 响应兼容层把显式负数、对象或超范围 token 值当作缺失，再填 `0`；同组的优先别名有效时，备用别名无效也被跳过。固定上游 Chat chunk 的反例在旧实现先红。现在所有出现的 token 别名字段都须为可表示的非负计数，存在但无效即在 decoder 阶段按协议错误失败；直接进入非流聚合器的 Chat chunk 共用校验。既有数字字符串和有限小数截断兼容保持，缺失字段仍按原规则补零，合法 usage、唯一终态+EOF、请求 wire、站点/rail/Account/Share 绑定与 receipt schema v2/revision 2 不变。本地收紧只阻止伪计量，不证明厂商真实 usage 合同。Global OAuth、Global PAT、CN OAuth 的真实 receipt、登录/轮换、权威空目录、受控两段 401 和最新 TokenRouter 合规补审仍待完成；当前未提交工作树不能追加 committed-target observation。最终整体 review 未完成，未做 UI 自动化或部署测试。离线验证收口后下一类别为 CodeBuddy。

验证收口：无效 usage 定向反例先红后绿，Qoder 关键词 Rust 82/82；完整 Rust library 3336 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216` 串行运行）。`cargo check`、Clippy `--all-targets -D warnings`、rustfmt、综合 `scripts/static-checks.sh`、Qoder receipt Node 281/281、本地服务 smoke、Qoder CLI oracle、自包含 reference-delta、Server Phase 0/coverage/UI matrix、文档索引及差分空白检查通过。三个 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；离线 readiness 因显式跳过其内置测试、缺真实输入与未做部署验收而返回预期 `blocked_inputs`，不代表发布通过。

### 18.158 CodeBuddy finish_reason 与 DONE 之间的业务帧终态栅栏

2026-10-09，按循环只处理 CodeBuddy。只读核对推荐 `cli2api@a6502521e1e509a4257153025c642240c39cd54b` 的已提交 WorkBuddy SSE 样本：`finish_reason` 后是可选独立 usage 尾帧和 `[DONE]`，但其复制器本身不具备目标 Server 的严格终态合同；两个未跟踪文档排除。目标旧实现只禁止 `[DONE]` 后的业务数据，若上游先给 `finish_reason=stop`，随后再给新 content，最后补 `[DONE]` 与 EOF，仍可能把迟到内容纳入成功输出。decoder 与直接非流聚合的固定反例先红。

现在 CodeBuddy decoder 记住已出现的 finish-reason，在此前窗口继续允许 `choices:[]` usage 尾帧、无语义心跳和最终唯一 `[DONE]`；后续有语义 choice 立即按协议错误终止。非流聚合器共用同一边界。Intl/CN × Codex 流式回环确认晚到业务只产生失败终态、不产生 completed、不刷新账号，非流回环在响应提交前拒绝；usage 尾帧后再给业务同样拒绝。该改动不要求所有合法流都必须出现 finish-reason，保留既有 liveness 兼容样本；请求 URL/header/payload、单账号站点绑定、Share、缓存、唯一 `[DONE]`+EOF、receipt schema v2/revision 2 均不变。本地回环不能证明真实 Intl/CN 接受性，两站 receipt 和 CB-N4 `deepseek-v4.1-flash` 继续 `live_pending`/disabled；当前工作树未提交，不制造 committed-target observation。最终整体 review 尚未完成，未做 UI 自动化或部署测试。离线验证收口后下一类别回到 Antigravity。

验证收口：CodeBuddy 关键词 Rust 79/79；完整 Rust library 独立重跑为 3338 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216` 串行运行）。首次完整回归中与本轮 CodeBuddy 路径无关的 `api::accounts::tests::quota_waiter_reuses_quota_failure_instead_of_returning_stale_snapshot` 得到 502 而非预期 400；单独复测与完整重跑均通过，本轮未改该测试。`cargo check`、Clippy `--all-targets -D warnings`、rustfmt、`scripts/static-checks.sh`、CodeBuddy receipt Node 186/186、本地服务 smoke、CodeBuddy reference-delta `--check-sources`、Server Phase 0/coverage/UI matrix、文档索引与差分空白检查通过。Intl/CN 的 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`；离线 readiness 因显式跳过其内置测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不能计为发布通过。

### 18.159 Antigravity 混合 SSE 换行时的 replay 事件切分

2026-10-09，按循环只处理 Antigravity。只读核对推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 与 `Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` 的冻结提交态；CLIProxyAPI 的 replay accumulator 按 SSE 行载荷观察响应，目标 Server 的事件切分属于自己的实现边界。旧 `next_sse_event` 在同一缓冲中优先搜索任意 `\r\n\r\n`，只有不存在时才搜索 `\n\n`。当签名内容以 LF 分隔、终态以 CRLF 分隔且同批到达时，旧代码错误地把两个 `data:` 事件并作一条，丢失签名和终态；固定回归先红。现按字节位置选择最早的完整分隔符，混合样本转绿，既有碎片 SSE 和 Antigravity replay 测试保持通过。这是本地捕获正确性修复，不变更下游响应、上游请求、Account/Share 绑定、AG-N6 requestType 或 compaction disabled 决策，也不把离线回归视作真实 Google 验收。

完整 Rust 独立串行回归为 library 3339 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216`）；Antigravity replay 定向 15/15。`cargo check`、综合 `scripts/static-checks.sh`（含 Clippy、rustfmt、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引及 Web 检查）、本地服务 smoke、Antigravity reference-delta `--check-sources` 与差分空白检查通过。`docs/provider/coverage.md` 是生成文档，本轮覆盖矩阵无变化，只做 `--check`。两条 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，未发送真实请求；离线 readiness 因显式跳过其内置测试、缺真实输入和未做部署验收而返回预期 `blocked_inputs`，不能计为发布通过。两条真实 `antigravity_oauth` / `agy_oauth` receipt、AG-N6/AG-D3/compaction 专项证据及当前未提交工作树的 committed-target observation 仍缺；最终整体 review 未完成。未做 UI 自动化或部署测试。下一单类别为 Claude。

### 18.160 Claude SSE CR 与混合行结束符的双层解析一致性

2026-10-09，按循环只处理 Claude。只读核对推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 的 Claude translator/response 事件处理；它不定义本 Server 字节级 SSE 边界，也不作为新 Anthropic wire 接受性证据。目标 `AnthropicSseInspector` 原可认出 `\r\r` 边界，却只按 LF 拆字段；Claude OAuth 的工具名响应恢复器只识别 LF/CRLF 空行，CR-only 或混合换行时可能把事件留到 EOF 并将原 alias 返给下游。固定 CR-only 的 message lifecycle 与工具名事件、混合 LF/CRLF/CR 空行的两层反例先红。现由两层共用最早完整双行结束符的事件切分，检查器按 CR/LF 拆字段，恢复器按 CR/LF 定位单条 `data:` 并保留原始分隔字节。所有 chunk split、既有 LF/CRLF、多行 `data` 与原有事件生命周期测试保持通过。只修流解析和响应名恢复，不改变 Claude OAuth 请求/header、Share/Account 绑定、thread alias 状态、canonical plan 或 receipt schema。

完整 Rust 独立串行回归为 library 3343 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216`）；Anthropic 语义定向 11/11、Claude OAuth 定向 73/73。首次综合静态检查只因新增测试的一行 rustfmt 排版失败，格式化后完整重跑通过；`cargo check`、Clippy、全量 Node audit/smoke、Server Provider/Phase 0/coverage/UI matrix、文档索引、Web 检查、本地服务 smoke、Claude reference-delta `--check-sources`、离线 wire profile 与差分空白检查均通过。`docs/provider/coverage.md` 是生成文档，覆盖矩阵未变化，仅运行其 `--check`。五项 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`；离线 readiness 因显式跳过内部测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不能计为发布通过。五份真实 operation receipt、thread/beta 厂商接受性及当前未提交工作树的 committed-target observation 仍缺；最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Codex。

### 18.161 Codex Responses 同批重复 `[DONE]` 的唯一性栅栏

2026-10-09，按循环只处理 Codex。官方 OpenAI Docs Responses streaming 指南以 `response.completed` 为成功事件；只读复核推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 和 `codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192`，两者不提供本 Server 的多租户终态记账与可选 `[DONE]` 唯一性规则。目标 Responses inspector 原先会在 `response.completed` 后重复重编码 `[DONE]`，使同批上游双尾标记可能被重复转发；固定 SSE/行分隔 JSON 单元反例先红。现第二次 `[DONE]` 立即协议失败；Codex HTTP stream 与非流聚合同批回环覆盖失败关闭和不写 completed。流式路径见终态便取消上游 body，不声称能观察取消后另批发来的重复标记。单个可选尾标记、仅有合法 `response.completed` 的成功流、请求/账号/Share 绑定与 receipt schema 不变；这是目标本地检查器的正确性修复，不是新厂商 wire 推断。五项真实 operation receipt、Astra/Image 2.5/WS prewarm 厂商接受性及未提交工作树的 committed-target observation 仍缺，保持独立 `live_pending`。最终整体 review 未完成，未做 UI 自动化或部署测试；本轮验证收口后下一类别为 Cursor。

验证收口：Codex 关键词 Rust library 413/413；完整 Rust 独立串行回归为 library 3346 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216`）。`cargo fmt --check`、`cargo check`、综合 `scripts/static-checks.sh`（含 Clippy、Provider/Phase 0/coverage/UI matrix、文档索引、全量 Node audit 与 Web 源码测试）、本地服务 smoke、Codex reference-delta `--check-sources`、Provider profile/Phase 0/coverage 离线检查及差分空白检查均通过；生成的 `docs/provider/coverage.md` 未手工编辑。五项 `RUN_REAL=0` 各返回 `blocked_inputs/live_pending`，无真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因明确跳过内置测试、缺真实凭据及未做部署验收而预期返回 `blocked_inputs`，不能算发布通过。下一单类别为 Cursor。

### 18.162 Cursor 续传缓存身份容量与工具 ID 唯一性

2026-10-09，按循环只处理 Cursor。只读复核推荐 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 提交态的 parked h2 session/pending tool-call 映射；其 22 项未提交 Codex 内容排除，CUR-N2 `reviewed_no_wire_delta` 保持。目标自身 completed-response 缓存原只限制 response ID 为 512 字节，未限制保存的 conversation ID，也未将身份字符串计入单条/总容量；513 字节 conversation ID 在旧实现先红。现限制本地 conversation ID 至 512 字节，预算计入 response/conversation ID、scope 摘要和固定条目开销。目标 `surface_mcp_tool_call` 对已占用的上游 tool-call ID 原会覆盖 pending 映射，带首尾空白的 ID 则会被后续精确续接校验拒绝。现正常唯一 ID 原样保留，空白、超 512 字节或已占用的 ID 改为唯一的客户端 ID，同时保留各自 `exec_msg_id`/`exec_id`；定向回归覆盖实际工具映射，不改变 Cursor protobuf 或账号/Share/rail 绑定。这是本地状态和续接正确性修复，不推断新厂商 wire，也不把离线回环当真实 entitlement。OAuth/API Key 两份真实 receipt 与当前未提交工作树的 committed-target observation 仍缺，保持独立 `live_pending`。最终整体 review 未完成，未做 UI 自动化或部署测试；验证收口后下一类别为 Grok。

验证收口：Cursor 关键词 Rust library 316/316；完整 Rust 独立串行回归为 library 3349 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216`）。`cargo check`、rustfmt、综合 `scripts/static-checks.sh`（含 Clippy、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引和 Web 源码测试）、Cursor 私有 receipt Node 测试、本地服务 smoke、Cursor reference-delta `--check-sources`、Provider coverage/Phase 0 与差分空白检查均通过。文档中 SDK differential 脚本要求真实 `TOKENSWITCH_SHARE_URL`，本轮尝试即在缺该输入处停止，未发请求，不能列为离线通过。OAuth/API Key 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因跳过内置测试、缺真实输入与未做部署验收返回预期 `blocked_inputs`，不代表发布通过。下一单类别为 Grok。

### 18.163 Grok SSE 搜索能力旁路证据的严格终态边界

2026-10-09，按循环只处理 Grok。只读核对推荐 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f` 的已提交 Responses completed 样本及 `sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 的终态处理；后者六项未提交 Codex 文件继续排除。目标主语义检查器早已拒绝冲突 SSE 声明，并不把 `response.done` 作为成功；Grok 搜索/质量旁路检查器却只读 `data` JSON，可能提前把冲突、伪 ping、未知字段、非终态 `response.done` 或失败状态 completed 记作成功证据，失败后迟到 completed 也能覆盖。三组定向反例在旧代码先红。现旁路对 SSE 字段、声明和 payload 类型做一致性检查；完成判断沿用主语义分类且 status 如存在须为 `completed`，首次终态后冻结旁路状态。Grok SSE 实际转发回环验证仅有 `response.done` 时主路径失败，搜索能力不持久化；正常 completed 与合法 `output_item.done` 的既有证据规则保留。不改变 xAI HTTP/WS/media 请求 wire、Grok OAuth Account/Share 绑定、GR-N4 版本/header 门槛或 receipt schema；离线反例不是厂商真实接受性。inference、media、remote_compaction 三份真实 receipt、GR-N4 同账号实测及当前未提交工作树的 committed-target observation 仍缺，保持独立 `live_pending`。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一类别为 Kiro。

验证收口：Grok 关键词 Rust library 241/241；完整 Rust 独立串行回归为 library 3353 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216`）。`cargo check`、rustfmt、综合 `scripts/static-checks.sh`（含 Clippy、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引及 Web 源码测试）、Grok 私有 receipt Node 测试、本地服务 smoke、Grok reference-delta `--check-sources`、Provider coverage/Phase 0 和差分空白检查均通过。综合静态检查第一次仅因新增测试使用单字符串 `concat!` 被 Clippy 拒绝，修正后完整重跑通过；未修改生产逻辑。inference、media、remote_compaction 三项 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，无真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因明确跳过内置测试、缺真实输入与未做部署验收返回预期 `blocked_inputs`，不能计为发布通过。下一单类别为 Kiro。

### 18.164 Kiro 本地 prompt-cache 签名的嵌套字段边界

2026-10-09，按循环只处理 Kiro。只读核对 `Kiro/AGENTS.md` 推荐的干净 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903`（tree `5d22f040f0e4b0aa775e61547540b3c040293cd8`）：参考 `src/anthropic/cache_metering.rs::without_cache_control` 只排除 block 顶层的断点声明。目标 `src/proxy/kiro_prompt_cache.rs` 原递归排除所有同名字段，使同一绑定下两份工具 schema 的 `input_schema/properties/cache_control` 内容虽不同，却错误命中同一 SQLite 本地估算前缀；固定反例先以非零 `cache_read_estimate` 红灯复现。现仅排除 block 顶层声明，嵌套字段保留并维持对象键稳定排序；缓存签名域从 v3 升至 v4，隔绝旧条目与新签名的潜在碰撞。不同 schema 首次 miss、同 schema 再次 hit 的反例已转绿。

本项只修本地 prompt-cache 计量估算，不改变实际发往 Kiro/Amazon Q 的请求、EventStream、Account/Share 绑定、KI-N5 usage authority 或真实上游计费；签名版本升级会让旧本地条目自然冷启动。完整 Rust 独立串行回归为 library 3354 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216`）。`cargo check`、综合 `scripts/static-checks.sh`（含 Clippy、rustfmt、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引与 Web 源码检查）、Kiro reference-delta `--check-sources`、本地服务 smoke 和差分空白检查通过；综合静态检查首次只报新增代码格式，格式化后重跑通过。八个 auth-kind×region `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，无真实请求或 receipt；离线 readiness 因明确跳过内部测试、缺真实输入与未做部署验收返回预期 `blocked_inputs`，不是发布通过。Compact/shared cache 继续 disabled，八份真实 receipt、KI-N5 专项证据、当前未提交工作树的 committed-target observation 与最终整体 review 仍缺。未做 UI 自动化或部署测试。下一单类别为 Qoder；其最新 TokenRouter 业务源码仍受当前会话缺失的 `project-doc` 技能门禁。

### 18.165 Qoder SSE 混合行结束符与唯一 `[DONE]` 边界

2026-10-09，按循环只处理 Qoder。`Qoder/AGENTS.md` 推荐 TokenRouter；其 `AGENTS.md` 要求先调用当前会话不可用的 `project-doc` 技能，因此读取门禁后停止，没有读取业务源码或运行外仓 `--check-sources`。最新参考业务增量仍为 `unreviewed_skill_gate`。本项只依据目标 Server 的 `QoderSseDecoder`、`QoderChatSseAggregator` 与已冻结 CLI oracle，不推导新 COSY wire。旧两层解析器在一个缓冲里先找任意 CRLF 空行，再找 LF 空行；较早 LF 事件与较晚 CRLF 事件同批到达时会并成一条，报多 `data:` 错误。两层固定反例均先红；现按字节位置取最早完整空行，以 CR/LF 拆字段，LF、CRLF、CR-only 和逐字节分块回归转绿。非流聚合器原还重复接受 `[DONE]`，与原生 decoder 的唯一终态不一致；反例先红后绿，第二个标记即失败。

本项不改变 Qoder 请求 endpoint/header/payload、站点/rail、Account/Provider/Share 绑定、已有唯一终态+EOF 权威、receipt schema v2/revision 2 或三 rail 的真实状态。完整 Rust 独立串行回归为 library 3357 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216`）；`cargo check`、综合 `scripts/static-checks.sh`（含 Clippy、rustfmt、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引及 Web 检查）、本地服务 smoke、自包含 Qoder reference-delta、CLI oracle 和差分空白检查通过。Global OAuth、Global PAT、CN OAuth 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；离线 readiness 因跳过内部测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不能算发布通过。三份真实 receipt、登录/轮换、权威空目录、受控两段 401、最新 TokenRouter 合规补审以及当前未提交工作树的 committed-target observation 仍缺；最终整体 review 未完成。未做 UI 自动化或部署测试。下一单类别为 CodeBuddy。

### 18.166 CodeBuddy 混合 SSE 空行的最早事件边界

2026-10-09，按循环只处理 CodeBuddy。`CodeBuddy/AGENTS.md` 推荐 `cli2api`；只读核对其 `a6502521e1e509a4257153025c642240c39cd54b` 已提交 WorkBuddy `sse.go` 逐行扫描逻辑，排除两个未跟踪文档。参考不定义本 Server 的跨网络块字节级空行判定。目标 `CodeBuddySseDecoder::next_event_boundary` 原只识别 LF+LF、CRLF+CRLF、CR+CR；一条业务事件以 `LF+CRLF` 结束、同批后面跟 `[DONE]` 时，旧实现将两条 `data:` 拼成一个 JSON payload 并报尾随内容。固定反例先红。现在顺序扫描最早的连续两个 CR/LF/CRLF 行结束符，任意字节分块下恢复原有 business 与唯一终态；双站 × Claude/Codex/Gemini × stream/non-stream 的十二路回环保留工具内容与 cache usage，均成功且未触发额外刷新。

这只修目标本地 SSE 事件切分，不推断厂商真实发送混合行结束符，也不改变 WorkBuddy 请求 endpoint/header/payload、Account/Provider/Share 绑定、finish-reason 后业务帧栅栏、唯一 `[DONE]`+EOF 或 receipt schema v2/revision 2。完整 Rust 独立串行回归为 library 3359 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216`）。`cargo check`、综合 `scripts/static-checks.sh`（含 Clippy、rustfmt、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引与 Web 检查）、CodeBuddy reference-delta `--check-sources`、本地服务 smoke 和差分空白检查通过。Intl/CN 两个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`；离线 readiness 因跳过内置测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不是发布通过。两站真实 receipt、CB-N4 `deepseek-v4.1-flash` 厂商证据及当前未提交工作树的 committed-target observation 仍缺；最终整体 review 尚未完成，未做 UI 自动化或部署测试。下一单类别回到 Antigravity。

### 18.167 Antigravity replay 捕获器的 CR 与混合 SSE 空行

2026-10-09，按循环只处理 Antigravity。只读核对 `Antigravity/AGENTS.md` 推荐的干净 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 与 `Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b`：前者按已切出的 SSE 行观察 reasoning signature，后者的 pipeline/session 不定义目标 Server 的字节分帧；未从参考推断新 Google wire。目标 `AntigravityReplayStreamAccumulator` 原只认 LF+LF、CRLF+CRLF 空行，`observe_event` 只按 LF 拆字段。签名事件以 CR+CR、终态以 LF+CRLF 结束时，旧捕获器在同批输入下未能形成 replay 链，固定反例先红。现按最早连续的两个 CR/LF/CRLF 行结束符切事件，再按 CR/LF 拆字段；每个字节分块位置都能保留签名和终态，反例转绿。已有“终态帧到达即可提交 replay”的生命周期合同和测试保持不变，本轮不更改其时机。

本项只修本地 replay 捕获解析，不更改 Antigravity/AGY 出站请求、Account/Provider/Share 绑定、AG-N6 requestType、AG-D3/compaction、receipt schema v2/revision 2 或 compaction disabled 决策。完整 Rust 独立串行回归为 library 3360 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216`）；`cargo check`、综合 `scripts/static-checks.sh`（含 Clippy、rustfmt、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引与 Web 检查）、Antigravity reference-delta `--check-sources`、本地服务 smoke 和差分空白检查通过。`antigravity_oauth` 与 `agy_oauth` 两条 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`；离线 readiness 因跳过内部测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不是发布通过。两份真实 receipt、AG-N6/AG-D3/compaction 专项证据和当前未提交工作树的 committed-target observation 仍缺，不能把混合换行 fixture 当作厂商接受性。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Claude。

### 18.168 Claude 成功响应的上游 model 字段栅栏

2026-10-09，按循环只处理 Claude。推荐 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 工作树干净，其 `claude_executor_stream.go::validateClaudeStreamingResponse` 明确拒绝缺 `id` 或 `model` 的 `message_start`。目标 `AnthropicSseInspector` 和非流式检查共用的 `validate_message` 原只检查 `id/role/content/usage`，上游缺失、空串或全空白 `model` 仍被视为成功。三种输入 × JSON/SSE 六个定向反例先红；现补齐非空 `model` 校验，HTTP 回环再验证 JSON/SSE 缺字段均在成功提交前返回 `502`。原有测试中省略字段的 Claude/Kimi 模拟响应补上模型，不更改真实出站请求、成功响应正文、Account/Provider/Share 绑定、CL-N7/CL-N8、receipt schema 或厂商权益判断。

本项只收紧 Anthropic-compatible 成功响应语义，不推导新 Anthropic wire，也不把本地 fixture 当作真实账号验收。五份 Claude operation receipt、续线程/beta 厂商接受性和当前未提交工作树的 committed-target observation 继续缺失；最终整体 review 未完成，未做 UI 自动化或部署测试。验证收口后下一单类别为 Codex。

验证收口：完整 Rust 独立串行回归为 library 3361 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216`）；`cargo check`、综合 `scripts/static-checks.sh`（含 Clippy、rustfmt、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引及 Web 源码测试）、本地服务 smoke、Claude reference-delta `--check-sources`、离线 wire profile 与差分空白检查通过。完整回归首次仅有六个 library mock 和两个 API mock 因省略模型字段失败，补齐模拟上游响应后全绿；API 反例同时确认缺字段 JSON/SSE 均为 `502`。五个 `RUN_REAL=0` 入口分别为 `blocked_inputs/live_pending`，没有发起真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 返回预期 `blocked_inputs`（缺真实输入、明确跳过其内置测试及部署验收），不是发布通过。下一单类别为 Codex。

### 18.169 Codex completed 事件与显式状态的矛盾拒绝

2026-10-09，按循环只处理 Codex。`Codex/AGENTS.md` 推荐的 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 与 `codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192` 当前工作树干净。后者的 Codex 测连诊断单测保留 `type=response.completed` 却带 `response.status=incomplete` 的矛盾样本；参考只作为风险线索，不作为官方协议认可。目标 `classify_value` 原仅凭事件名将其记为成功，`incomplete/in_progress/queued` 三种状态的 JSON/SSE 反例先红。现直接分类器不再将矛盾输入判为成功，普通 Responses JSON 与 SSE 守卫在成功提交前拒绝显式非 completed 状态；`null`、数字两种非字符串回归也失败关闭，缺 status 与合法 completed 的兼容正例保持通过。仅修本地终态语义，不改变 Codex 出站请求、Provider/Account/Share 绑定、Images 权限门槛、CX-N13/CX-D3 或 receipt schema。

本轮尝试按 OpenAI Docs 技能检索官方页面，但 `developers.openai.com` 与 `platform.openai.com` 均在 TLS 握手阶段失败；因此未据此新增官方 wire 结论。五项真实 Codex operation receipt、Astra/Image 2.5/WS prewarm 厂商接受性和当前未提交工作树的 committed-target observation 继续缺失；本地 fixture 不证明真实 entitlement。最终整体 review 未完成，未做 UI 自动化或部署测试。验证收口后下一单类别为 Cursor。

验证收口：完整 Rust 独立串行回归为 library 3362 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216`）；`cargo fmt --check`、`cargo check`、综合 `scripts/static-checks.sh`（含 Clippy、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引与 Web 源码测试）、本地服务 smoke、Codex reference-delta `--check-sources` 和差分空白检查通过。五个 `RUN_REAL=0` 入口分别为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因明确跳过内置测试、缺真实输入及未做部署验收而返回预期 `blocked_inputs`，不能计为发布通过。下一单类别为 Cursor。

### 18.170 Cursor 同身份作用域重复 ID 的 parked 会话歧义拒绝

2026-10-09，按循环只处理 Cursor。只读复核 `Cursor/AGENTS.md` 推荐的 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 已提交 `cursorSessionManager.ts`：参考以 conversation ID 保存 parked h2 stream，并以待处理 tool-call ID 搜索；其 22 项未提交 Codex 内容排除。参考本身没有本 Server 的 Share/账号作用域，也不定义多会话重复 ID 的安全仲裁，本项不推断新 Cursor protobuf。目标 `CursorSessionManager` 的 scoped response/tool-call 索引原为单 binding；相同 scope 下两个不同会话绑定同一 ID 时后写覆盖，可能把旧续接路由到另一条 h2 stream。双索引固定反例先红。

现二级索引保留各个活跃候选，只有当前主 registry 中唯一有效会话时才返回 owner；歧义 ID 不再选后写者。重复绑定同一会话幂等，关闭碰撞会话后剩余唯一 owner 可恢复解析。Cursor session 定向 21/21 已通过；不改变出站请求、客户端 ID 生成、Account/Provider/Share/rail 绑定、同代次凭据隔离、completed Responses cache 或 receipt schema。离线反例不证明厂商真实会复用 ID，OAuth/API Key 两条真实 receipt 和未提交工作树的 committed-target observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试；验证收口后下一类别为 Grok。

验证收口：完整 Rust 独立串行回归为 library 3363 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216`）；`cargo fmt --check`、`cargo check -q`、综合 `scripts/static-checks.sh`（含 Clippy、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引及 Web 源码测试）、本地服务 smoke、Cursor reference-delta `--check-sources` 和差分空白检查通过。OAuth/API Key 两个 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`，没有发起真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 返回预期 `blocked_inputs`（缺真实输入、明确跳过其内置测试及部署验收），不能计为发布通过。下一单类别为 Grok。

### 18.171 Grok Responses ping 帧的 SSE 重连元数据保留

2026-10-09，按循环只处理 Grok。只读对照 `Grok/AGENTS.md` 推荐的 `sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 已提交 ping 过滤器：它仅缓存单一 `event: ping` 后的 `data`/comment，遇到 `id`、`retry`、重复 `event` 或其他字段即原样回放；六项未提交 Codex 文件排除。`grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f` 提交态未变。目标原过滤器把 `event: ping` 加 `id` 的帧改成注释，丢失 SSE 重连 ID；`retry`、重复事件和未知字段同理。四类反例先红，现仅把单一、无有状态字段、无冲突业务类型的 ping 帧改注释，其余逐字节保留；所有二段切分、正常 ping/CRLF/上限回归覆盖。

本项只修下游 Grok Responses SSE 元数据保真，不改 xAI 出站 wire、Account/Provider/Share 绑定、搜索能力旁路、GR-N4 默认版本/group header、remote compaction disabled 或三项 receipt schema。参考项目的过滤规则不是厂商接受性的证明；inference/media/remote_compaction 真实 receipt、GR-N4 同账号版本/header 证据和当前未提交工作树的 committed-target observation 均缺。最终整体 review 未完成，未做 UI 自动化或部署测试；验证收口后下一类别为 Kiro。

验证收口：定向 Grok ping 过滤器 4/4，完整 Rust 独立串行回归为 library 3364 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216`）；综合 `scripts/static-checks.sh`（含 rustfmt、Clippy、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引及 Web 源码测试）、Grok 私有 receipt Node 159/159、本地服务 smoke、Grok reference-delta `--check-sources` 和差分空白检查通过。三项 `RUN_REAL=0` 各返回 `blocked_inputs/live_pending`，没有发起真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因明确跳过内置测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不能计为发布通过。下一单类别为 Kiro。

### 18.172 Kiro 本地 prompt-cache 全局选项键顺序规范化

2026-10-09，按循环只处理 Kiro。只读核对 `Kiro/AGENTS.md` 推荐、工作树干净的 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 的本地 prompt-cache 前缀签名/断点语义，不据此推断新的 Kiro EventStream wire。目标使用 `serde_json/preserve_order`，`global_cache_context` 原直接序列化 `thinking`、`output_config` 等嵌套 JSON 对象；同一 Share/账号/会话、完全相同的系统断点和选项值，仅对调嵌套字段顺序，第二次调用错误地 miss。定向反例先红。现只在全局上下文哈希前递归排序对象键；真实值改变仍 miss，数组顺序和值不变。此变更只影响本地估算签名，不改变出站 body、EventStream、Provider/Account/Share 绑定、权威 usage 或 v4 域；旧条目若非规范顺序会自然冷启动。

KI-N5 context usage 继续仅作 shadow，八份 auth-kind×region 真实 receipt 与独立厂商计量证据未齐前不切生产 usage authority；Kiro/Amazon Q Compact、shared cache 保持 disabled。当前未提交工作树不产生 committed-target observation。最终整体 review 未完成，未做 UI 自动化或部署测试；验证收口后下一类别为 Qoder。

验证收口：Kiro prompt-cache 定向 15/15；完整 Rust 独立串行回归为 library 3365 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216`）。综合 `scripts/static-checks.sh`（含 rustfmt、Clippy、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引及 Web 源码测试）、Kiro 私有 receipt Node 套件、本地服务 smoke、Kiro reference-delta `--check-sources` 和差分空白检查通过。八个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，无真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因跳过其内置测试、缺真实输入与未做部署验收返回预期 `blocked_inputs`，不能计为发布通过。下一单类别为 Qoder。

### 18.173 Qoder 上游错误码的安全回显边界

2026-10-09，按循环只处理 Qoder。`Qoder/AGENTS.md` 推荐 TokenRouter；其 `AGENTS.md` 要求本会话不可用的 `project-doc` 技能，因此没有读取 TokenRouter 业务源码或运行其 `--check-sources`，最新参考增量仍为 `unreviewed_skill_gate`。只审目标 Server 与已冻结 CLI oracle：`QoderUpstreamError` 原把任意上游字符串 `code` 拼入 `ProxyError.message` 和下游 JSON，携带 Bearer 文本的定向反例先红。初版将代码缩至最多六位数字后再次复核发现，六位验证码形状仍可能泄露；最终仅保留本地用于权限/限额分类的 `112`/`115`，未知文本、数字、负数、小数及超长值不回显。上游 HTTP 状态与独立脱敏的 message 不变；未知代码失去诊断透出是刻意的安全兼容取舍。终态后空 JSON wrapper 的新增回归在旧实现已通过，不宣称该点先红后绿。

本项不改变 COSY 出站请求、三 rail 绑定、401 恢复次数、唯一终态+EOF 或 receipt schema v2/revision 2。本地 fixture 不能证明真实厂商错误码集合；Global OAuth、Global PAT、CN OAuth 三份真实 receipt、TokenRouter 最新业务源码合规补审与当前未提交工作树的 committed-target observation 继续缺失。最终整体 review 未完成，未做 UI 自动化或部署测试。验证收口后下一类别为 CodeBuddy。

验证收口：Qoder CLI oracle 与私有 receipt 离线 Node 套件 290/290；完整 Rust 独立串行回归为 library 3367 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216`）。`cargo check -q`、`cargo fmt --check`、综合 `scripts/static-checks.sh`（含 Clippy、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引及 Web 源码测试）、本地服务 smoke、自包含 Qoder reference-delta、CLI oracle 和差分空白检查通过；生成的 `docs/provider/coverage.md` 只核对未手改。三条 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因跳过其内置测试、缺真实输入与未做部署验收返回预期 `blocked_inputs`，不是发布通过。

### 18.174 CodeBuddy 错误消息脱敏与未知业务码隔离

2026-10-09，按循环只处理 CodeBuddy。只读核对 `CodeBuddy/AGENTS.md` 推荐的干净提交态 `cli2api@a6502521e1e509a4257153025c642240c39cd54b`：其 WorkBuddy `client.go::Classify` 为部分失败保留原始 body/`env.Msg`，不提供本 Server 的多租户错误展示安全合同；两个未跟踪文档排除，不运行或迁入参考代码。目标 `CodeBuddyUpstreamError` 原只截断上游 `msg/message`，含 Bearer 的 HTTP 错误会原样进入下游，定向反例先红。现复用本仓库敏感文本脱敏并过滤控制字符；递归业务码继续用于 HTTP/SSE 内部分类，仅本地已映射的认证、权限、限额或请求错误码可进入展示文本，未知数字不回显。已知 `11102/14003` 分类、HTTP 状态与一次同账号 pre-commit 401 恢复不变。未知码失去对外诊断数字是刻意安全取舍；无字段线索的任意秘密并不在通用脱敏保证内。

本项不改 WorkBuddy 请求 endpoint/header/body、Intl/CN 站点及 Account/Share 绑定、唯一 `[DONE]`+EOF、receipt schema v2/revision 2 或 CB-N4 disabled 决策。本地反例不证明真实厂商错误消息集合；两站真实 receipt、CB-N4 CN 厂商目录/接受性及未提交工作树的 committed-target observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。验证收口后下一类别回到 Antigravity。

验证收口：CodeBuddy decoder 定向 14/14；完整 Rust 独立串行回归为 library 3368 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216`）。`cargo check -q`、`cargo fmt --check`、综合 `scripts/static-checks.sh`（含 Clippy、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引及 Web 源码测试）、本地服务 smoke、CodeBuddy reference-delta `--check-sources`、Provider coverage 与差分空白检查通过。综合检查首轮仅因新增表达式未按 rustfmt 排版而停止；修正格式后完整重跑通过。Intl/CN 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，无真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因跳过内部测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。

### 18.175 Antigravity/AGY 迟到容量响应的同代次 Bearer 隔离

2026-10-09，按循环只处理 Antigravity。只读核对 `Antigravity/AGENTS.md` 推荐的 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 与 `Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b`；CLIProxyAPI 的旧 token 目录探测 fencing 测试提供身份隔离风险线索，但不定义目标 Server 的 Google RPC 容量证据写入合同。本项不推断新 Google wire。目标 `record_limit_evidence` 原只用 `authIdentityGeneration` 栅栏：同 ID、同代际把 Bearer A 改成 B，A 的迟到 `MODEL_CAPACITY_EXHAUSTED` 仍可写进 B 的 `model_capacity`。状态层固定反例先红。

现在把本次请求 Account 快照和进程内 incarnation 传入状态域写入，在账号写锁内核对 Provider、auth/token generation、规范化 Bearer/relogin 身份摘要、project ID 与 incarnation。当前身份正常写入，旧身份、同 ID 重建、token generation 和项目漂移均拒绝。真实转发回环在 A 的 503 上游响应挂起时换为 B，确认不写入 B 的能力证据。本项只修本地观察隔离，不改变 Antigravity/AGY 出站 wire、Share/Account 路由、同账号重试、AG-N6 requestType、AG-D3/compaction、receipt schema v2/revision 2 或 disabled 决策。离线 fixture 不证明 Google 接受性；两条真实 rail receipt、AG-N6/AG-D3 专项证据与当前未提交工作树的 committed-target observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Claude。

验证收口：状态定向与真实转发回环均通过；完整 Rust 独立串行回归为 library 3370 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216`）。Antigravity 私有 receipt Node 165/165；`cargo check -q`、`cargo fmt --check`、综合 `scripts/static-checks.sh`（含 Clippy、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引和 Web 检查）、本地服务 smoke、Antigravity reference-delta `--check-sources`、Provider coverage 与差分空白检查通过。Phase 0 生成器已刷新状态 writer 源码摘要，生成的 `docs/provider/coverage.md` 仅核对未手改。`antigravity_oauth`、`agy_oauth` 两条 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，未发起真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因跳过自身内置测试、缺真实输入且未做部署验收返回预期 `blocked_inputs`，不是发布通过。

### 18.176 Claude SSE 缺失 message_delta 的假成功拒绝

2026-10-09，按循环只处理 Claude。只读复核 `Claude/AGENTS.md` 推荐的干净 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`：其 `validateClaudeStreamingResponse` 与 `TestClaudeExecutor_ExecuteOpenAINonStreamRejectsIncompleteClaudeStream` 明确将只有 `message_start`、`message_stop` 而没有 `message_delta` 的流视为未完成。目标 Server 的 `AnthropicSseInspector` 原只要 start/stop 就标成功；定向反例先红。现成功 `message_stop` 之前必须有至少一条经 usage 校验的 `message_delta`，否则失败关闭。Claude OAuth HTTP 回环验证同批不完整流在提交成功前返回 502、不产生 completed usage；正常含 delta 的结束仍及时取消上游 body。已有错误事件、内容块、混合 SSE 换行合同不变。

本项只修 Claude 响应终态，不改变出站 Messages/count_tokens、单账号 Provider/Share 绑定、401 恢复、静态模型目录、receipt schema 或模型 entitlement。参考及本地回环不能代替真实 Anthropic 接受性；五项 operation receipt、续线程/beta 厂商证据和当前未提交工作树的 committed-target observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试。下一单类别为 Codex。

验证收口：新反例先红后绿，Anthropic inspector 定向 13/13，Claude HTTP 回环确认缺 delta 的同批响应在成功提交前返回 502。完整 Rust 独立串行回归为 library 3372 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216`）。Claude 私有 receipt Node 252/252；`cargo check -q`、`cargo fmt --check`、综合 `scripts/static-checks.sh`（含 Clippy、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引和 Web 检查）、本地服务 smoke、Claude reference-delta `--check-sources`、Provider coverage 与差分空白检查通过。五项 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因跳过自身内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。

### 18.177 Codex Responses 完成项 ID 与非空终态 output 保真

2026-10-10，按循环只处理 Codex。官方 OpenAI Docs 的 Responses streaming 指南确认 `response.completed` 是成功完成事件，不承诺订阅账号权限。只读核对 `Codex/AGENTS.md` 推荐的干净 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 与 `codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192`；前者的 `codex_executor_terminal.go` 在非空终态 output 中按已完成项索引补缺失 ID，并将无索引项分开收集。目标 HTTP SSE/WebSocket patcher 原只修空 output，非空 output 缺 ID 的双路径反例先红；目标非流聚合还会用完成项整体覆盖非空终态 output，且有索引项之后的无索引项错误复用索引 0，两条反例也先红。

现把只补缺失、`null` 或空白 ID 的规则收敛为共用辅助函数，按对应 `output_index` 取先前完成项；已有 ID、终态 output 的工具参数和其他字段不覆盖。非流聚合只在终态 output 为空时重建，显式索引项排序后再追加无索引项，避免碰撞；Codex OAuth 非流 HTTP 回环验证完整返回。HTTP SSE、WebSocket 与非流聚合均有定向回归。本项不变更出站 Responses/Images wire、Account/Provider/Share 单绑定、WS→HTTP 恢复、receipt schema 或 CX-N13/CX-D3 决策。离线回环不能证明 ChatGPT 实际模型/图片权限；五项真实 operation receipt、最新厂商接受性与当前未提交工作树的 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试。下一单类别为 Cursor。

验证收口：四组定向反例先红后绿；HTTP SSE 与 WebSocket 补 ID、非流保留非空终态 output、索引/无索引拼接均通过，Codex OAuth 非流 HTTP 回环也通过。完整 Rust 独立串行回归为 library 3377 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Codex 私有 receipt Node 205/205；`cargo check -q`、`cargo fmt --check`、综合 `scripts/static-checks.sh`（含 Clippy、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引及 Web 检查）、本地服务 smoke、Codex reference-delta `--check-sources`、Provider coverage 与差分空白检查通过。首次本地 smoke 因 Cargo 编译/锁等待超过脚本的 30 秒启动窗口未连上服务；预构建后原样重跑通过。中断的增量编译曾留下全零测试二进制并触发 rustc 1.94.1 增量缓存内部错误，后续以 `CARGO_INCREMENTAL=0` 完成回归，损坏的生成产物已移除。五项 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，无真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因跳过自身内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。

### 18.178 Cursor 冷续接快照失败不得占用消费 ID

2026-10-10，按循环只处理 Cursor。只读复核 `Cursor/AGENTS.md` 推荐的 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 已提交 Cursor 会话管理与 executor：参考在同一 h2 流成功发送工具结果后删除 pending 映射；其 22 项未提交 Codex 工作树内容排除。参考不定义本 Server 的冷续接内存预算与多租户 claim，因此本项是目标自身的失败边界修复，不推断新的 Cursor protobuf 或厂商 wire。

目标 Responses 冷续接原在取得 parked 会话后立即 claim 工具/响应 ID，再复制早前语义上下文并预留请求内存。固定 1 字节预算反例先红：快照失败时原会话由 guard 关闭，但 ID 仍被标记已消费，下一请求被错误判为重复续接。现仅在快照与内存预留全部成功后、关闭原 parked 会话前写 claim；成功路径的并发重复开流栅栏保留，失败路径不再污染 scope 隔离的 claim 集。既有 OAuth/API Key 身份、Share 作用域、TTL/容量、出站 AgentService 请求与 receipt schema 不变。离线测试不证明真实 Cursor 接受性，两条 rail 的真实 receipt 及当前未提交工作树的 committed-target observation 继续 `live_pending`；最终整体 review 未完成，不做 UI 自动化或部署测试。验证收口后下一单类别为 Grok。

验证收口：新反例先红后绿；完整 Rust 独立串行回归为 library 3378 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Cursor 私有 receipt Node 95/95；`cargo check -q`、`cargo fmt --check`、综合 `scripts/static-checks.sh`（含 Clippy、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引及 Web 源码检查）、本地服务 smoke、Cursor reference-delta `--check-sources`、生成 coverage 核对和差分空白检查通过。两条 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因明确跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。

### 18.179 Grok Responses SSE 混合空行与超大帧直通恢复

2026-10-10，按循环只处理 Grok。`Grok/AGENTS.md` 推荐的 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f` 工作树干净；`sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 六项未提交 Codex 文件继续排除。只读核对后者已提交 Grok ping 过滤器的逐行扫描：CR、LF、CRLF 均为行结束，块末尾 CR 暂缓到下一块判定。参考没有定义本 Server 的搜索/质量旁路、Share 身份或 receipt，不据此推断新 xAI wire。

目标 `GrokResponsesSseInspector` 原只识别 LF+LF 与 CRLF+CRLF 空行。混合 LF+CRLF、CRLF+LF 及 CR-only ping 在所有字节切分下不能及时规范化，完成搜索的混合帧也不会及时产生旁路观察；固定反例先红。现按最早的两次逻辑行结束分帧，并在第二个 CR 恰处于块末时等待下一块，避免将跨块 CRLF 的 LF 留给下一帧。字段解析兼容 CR-only；超大帧直通结束也按相同边界恢复后续 ping/搜索帧。合法完整事件的原始字节继续保留，只有原本允许的无状态 ping 转成注释。主 Responses 成功终态、搜索证据持久化门槛、Grok OAuth Account/Share 绑定、上游请求、GR-N4 默认版本/group header、媒体与 remote compaction disabled 决策和 receipt schema 均不变。离线换行反例不能证明真实 xAI 发送该格式；inference、media、remote_compaction 三份真实 receipt、同账号版本/header 证据与未提交工作树 committed-target observation 仍各自 `live_pending`。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 Kiro。

验证收口：混合/CR-only 分帧反例先红后绿，相关 Grok SSE 定向 7/7；完整 Rust 独立串行回归为 library 3380 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Grok 私有 receipt Node 159/159；`cargo check -q`、rustfmt、综合 `scripts/static-checks.sh`（含 Clippy、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引及 Web 源码检查）、预构建后的本地服务 smoke、Grok reference-delta `--check-sources`、生成 coverage 核对与差分空白检查通过。三项 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因明确跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。

### 18.180 Kiro EventStream 上游错误诊断隔离

2026-10-10，按循环只处理 Kiro。只读复核 `Kiro/AGENTS.md` 推荐、工作树干净的 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 已提交 EventStream `error`/`exception` 解析：参考保存 header 错误码和 payload 诊断供内部处理，不定义本 Server 多租户客户端的展示边界。本轮不推断新 EventStream wire 或厂商计量权威。

目标 `wire::parse_event` 能正确识别上游错误帧，但 `KiroToolJsonError::from` 原把不可信 code/message 通过 `WireError::to_string()` 放入下游非流及流式错误。两种帧各以 header、payload Bearer 文本构造反例，旧实现原样回显，先红。现仅对上游 error/exception 转换为稳定的本地 `KIRO_UPSTREAM_STREAM_ERROR` 与通用消息；本地 EventStream 结构、容量和超时错误仍沿用既有说明。保留上游状态失败分类，不改 Kiro/Amazon Q 出站请求、解码/终态、Account/Provider/Share 和 auth-kind×region 绑定、KI-N5 usage shadow、Compact/shared cache disabled 或 receipt schema。离线注入不代表真实厂商接受性，八份真实 receipt、KI-N5 专项证据和当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 Qoder，其推荐 TokenRouter 业务源码继续受 `project-doc` 技能门禁。

验证收口：两类反例先红后绿；完整 Rust 独立串行回归为 library 3381 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Kiro 私有 receipt Node 492/492；`cargo check -q`、rustfmt、综合 `scripts/static-checks.sh`（含 Clippy、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引与 Web 源码检查）、预构建后的本地服务 smoke、Kiro reference-delta `--check-sources`、生成 coverage 核对与差分空白检查通过。八个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，无真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因明确跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。

### 18.181 Qoder SSE 显式状态的失败关闭

2026-10-10，按循环只处理 Qoder。`Qoder/AGENTS.md` 推荐 TokenRouter；该仓 `AGENTS.md` 要求当前会话先调用不可用的 `project-doc` 技能。读取门禁后不读其业务源码、不运行外仓源码审计，最新参考增量继续 `unreviewed_skill_gate`。本轮只对照目标 `QoderSseDecoder`、本地 fixture 和已冻结 Qoder CLI oracle，不推导新 COSY wire。

目标 SSE wrapper 原把显式无效 `statusCodeValue`/`statusCode` 当作缺失并默认 200；若两字段矛盾也直接采用前者。负数、空值、未知名称、错误类型、越界状态与 200/403 冲突的固定反例先红。现每个出现的状态字段都须解析为 100～599 的 HTTP 状态，两字段同时出现须一致；数字字符串和 `OK` 等成功兼容形式以及完全缺失状态时的默认 200 保持可用。无效状态在 decoder 阶段以固定本地协议错误失败，不回显原始值。此项不改 COSY 出站 endpoint/header/body、Global/CN 站点与 OAuth/PAT rail、Account/Provider/Share 绑定、唯一终态+EOF、receipt schema v2/revision 2 或 401 预算。离线反例不证明厂商真实状态集合；Global OAuth、Global PAT、CN OAuth 三份真实 receipt、登录/轮换、权威空目录、受控两段 401、TokenRouter 合规补审和当前未提交工作树 committed-target observation 均待完成。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 CodeBuddy。

验证收口：显式无效状态反例先红后绿，字符串 `401` 被归类为上游 401，冲突状态为本地协议错误。完整 Rust 独立串行回归为 library 3382 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）；Qoder 私有 receipt Node 281/281、冻结 CLI oracle、自包含 reference-delta、生成 coverage 核对、文档索引与差分空白检查通过。`cargo check -q`、rustfmt、综合 `scripts/static-checks.sh`（含 Clippy、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引和 Web 源码检查）通过。预构建后的本地服务 smoke 首次因运行时未继承 `CARGO_INCREMENTAL=0` 而在 30 秒窗口内重新编译、健康连接失败；以相同构建环境重跑后通过健康、登录、Provider 与 Share 创建，未将首次失败隐藏。三个 `RUN_REAL=0` 入口分别仍为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入与未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.182 CodeBuddy SSE 终止原因类型一致性

2026-10-10，按循环只处理 CodeBuddy。`CodeBuddy/AGENTS.md` 推荐的 `cli2api@a6502521e1e509a4257153025c642240c39cd54b` 已提交 WorkBuddy `sse.go::Aggregate` 将 `finish_reason` 解作字符串；参考的宽松流复制器不定义目标 Server 的严格多租户终态合同。参考工作树两个未跟踪文档继续排除。本轮不推断新的厂商 wire。

目标非流聚合器原已要求 `finish_reason` 为非空字符串或 `null`，但流式 decoder 接受数字、布尔值或对象并转发，下游可在这些伪终止值后继续收业务帧，再以 `[DONE]`+EOF 写成功。固定反例在旧实现先红。现于流式规范化前拒绝显式非字符串且非 `null` 的值；保留 `null`、空白字符串作为原有可丢弃心跳形式，以及合法非空字符串后的独立 usage 尾帧。原有 finish 后业务帧栅栏、唯一 `[DONE]`+EOF 和非流严格解析保持。此项不改 WorkBuddy 请求 endpoint/header/body、Intl/CN 站点、Account/Provider/Share 绑定、receipt schema v2/revision 2 或 CB-N4 disabled 决策。离线反例不是两站真实验收；Intl/CN receipt、CN `deepseek-v4.1-flash` 厂商目录/接受性与当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一类别回到 Antigravity。

验证收口：异常终止原因反例先红后绿，CodeBuddy 定向 Rust 83/83；完整 Rust 独立串行回归为 library 3383 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。CodeBuddy 私有 receipt Node 186/186、全量 audit Node 1896/1896 与 smoke Node 13/13、冻结 reference-delta `--check-sources`、生成 coverage 核对、文档索引及差分空白检查通过。`cargo check -q`、rustfmt、综合 `scripts/static-checks.sh`（含 Clippy、Provider/Phase 0/coverage/UI matrix 与 Web 源码检查）及预构建后的本地服务 smoke 通过。Intl/CN 两个 `RUN_REAL=0` 入口分别仍为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.183 Antigravity replay 终态后的签名捕获栅栏

2026-10-10，按循环只处理 Antigravity。推荐的干净 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 与 `Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` 仍只作只读参考。CLIProxyAPI 的 replay accumulator 允许捕获携带 `finishReason` 的同一终态帧签名，但不提供本 Server 所需的同块后置事件隔离；Manager 也不定义这项 replay 字节边界。本轮不推导新的 Google wire。

目标本地 `AntigravityReplayStreamAccumulator` 原在 `finishReason` 后仍把同网络块后续带签名业务帧并入重放链，`SIG_A` 正常终态后附 `SIG_B` 的固定反例先红。现终态帧自身内容照常进入 replay；后续 SSE 事件与网络块不再改写已完成轮次，避免终态后的未授权签名进入下次请求。主数据面终态判定、下游输出与错误语义不在此项改动范围，不能把旁路栅栏当作主流严格验证。此项不改变 Antigravity/AGY 出站请求、Account/Provider/Share 绑定、AG-N6 requestType、AG-D3/compaction、receipt schema v2/revision 2 或 disabled 决策。两条真实 OAuth rail receipt、AG-N6/AG-D3 专项接受性及当前未提交工作树 committed-target observation 仍缺；最终整体 review 未完成，不做 UI 自动化或部署测试。验证收口后下一类别为 Claude。

验证收口：终态后签名注入的同块/分块反例先红后绿，Antigravity 定向 Rust 93/93；完整 Rust 独立串行回归为 library 3384 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Antigravity 私有 receipt Node 165/165、全量 audit Node 1896/1896 与 smoke Node 13/13、冻结 reference-delta `--check-sources`、生成 coverage 核对、文档索引及差分空白检查通过。`cargo check -q`、rustfmt、综合 `scripts/static-checks.sh`（含 Clippy、Provider/Phase 0/coverage/UI matrix 和 Web 源码检查）及预构建后的本地服务 smoke 通过。两条 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.184 Claude message_delta 的结构性成功门槛

2026-10-10，按循环只处理 Claude。推荐的干净 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 的 `validateClaudeStreamingResponse` 已要求存在 `message_delta`，已提交样本含对象 `delta`，但其校验器不定义目标 Server 的完整结构合同。本轮只修目标自身已落地的响应语义检查，不推断新 Anthropic wire。

目标 `AnthropicSseInspector` 原只要 `message_delta.usage.output_tokens` 合法，就把缺 `delta` 或 `delta` 为 `null`、字符串、数组的伪事件算作完成进度；随后 `message_stop` 可得到成功终态。固定反例先红。现 `message_delta` 必须显式携带对象 `delta`；空对象 `{}` 继续可用，原有 usage 校验、内容块、错误帧和 start/delta/stop 时序保持。此项不改 Claude OAuth 出站 Messages/count_tokens、续线程 CL-N7、`pause_turn` CL-N8、Account/Provider/Share 绑定、静态目录、receipt schema 或 entitlement 决策。离线结构反例不能证明真实账号接受性；五份 operation receipt、thread/beta 厂商证据及当前未提交工作树 committed-target observation 均缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一类别为 Codex。

验证收口：缺失/错误类型的 `delta` 反例先红后绿，Anthropic 语义定向 Rust 14/14、Claude 相关库测试 288/288；完整 Rust 独立串行回归为 library 3385 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Claude 私有 receipt Node 252/252、全量 audit Node 1896/1896 与 smoke Node 13/13、冻结 reference-delta `--check-sources`、离线 wire profile、生成 coverage 核对、文档索引及差分空白检查通过。`cargo check -q`、rustfmt、综合 `scripts/static-checks.sh`（含 Clippy、Provider/Phase 0/coverage/UI matrix 和 Web 源码检查）及预构建后的本地服务 smoke 通过。五项 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入与未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.185 Codex Responses 同批冲突终态失败关闭

2026-10-10，按循环只处理 Codex。只读对照 `Codex/AGENTS.md` 推荐、工作树干净的 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 与 `codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192`。官方 OpenAI Docs 的 Responses streaming 指南和事件参考确认 `response.completed` 表示模型响应完成，但不证明私有 ChatGPT 订阅账号权限；本项仅修目标 Server 的本地成功判定边界，不推断新上游 wire。

目标流式 `ResponsesSseInspector` 和非流 `ResponsesSseAggregator` 原在识别首个终态后忽略同批后续 JSON。成功 `response.completed` 后附失败、不完整、重复完成或 `error` 的四类固定反例先红。现两处共用终态识别规则：后续声明事件名或 payload 指示任何终态/错误帧，都以固定本地协议错误失败；普通后置 JSON 和唯一可选 `[DONE]` 仍沿用原有处理，不泄露上游错误正文。流式转发在首批确认终态后可主动取消 body，因此仅保证已解码批次内的冲突检测，不声称能观察后续网络批次。本项不变更出站 Responses/Images wire、WebSocket、Account/Provider/Share、Images/预热启用状态或 receipt schema。五项真实 Codex operation receipt、厂商接受性以及当前未提交工作树的 committed-target observation 均缺；最终整体 review 未完成，不做 UI 自动化或部署测试。验证收口后下一单类别为 Cursor。

验证收口：四类冲突终态在流式检查与非流聚合两处定向反例先红后绿；全量 Rust 首轮发现一条仍断言“完成后忽略失败”的旧 line-delimited JSON 测试，与新边界矛盾，已改为拒绝断言后重跑通过。完整 Rust 独立串行回归为 library 3387 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Codex 私有 receipt Node 205/205、综合 `scripts/static-checks.sh`（含 Clippy、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引和 Web 检查）、Codex reference-delta `--check-sources`、`cargo fmt --check`、`cargo check -q`、预构建后的本地服务 smoke 与差分空白检查通过。五项 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入与未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.186 Cursor 活跃 h2 会话硬容量门槛

2026-10-10，按循环只处理 Cursor。只读复核 `Cursor/AGENTS.md` 推荐的 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 已提交 session manager：默认限制 100 个会话，超限时驱逐最早活动者；22 项未提交 Codex 内容排除。参考会驱逐运行中会话，但目标需要保护已开 AgentService 流，只采用容量边界信号，不照搬该驱逐策略或推断新 Cursor wire。`CUR-N2` 的 no-new-wire 结论保持。

目标 `CursorSessionManager::reserve` 原在插入后只驱逐非运行中会话，全部为 `Running` 时无候选，新请求仍成功返回，默认 100 会话上限可无限突破。上限 1、两个不同运行会话的反例先红。现停放会话仍可按既有最早活动策略让位；若新入口插入和驱逐后仍超限，在入口逃逸给调用者或打开上游 h2 前关闭并删除新入口，返回固定、可重试的本地 `503 cursor_session_capacity_exhausted`，不打断已有运行流。此项只修本地 admission；不改变 OAuth/API Key、Account/Provider/Share 身份绑定、请求/响应 protobuf、续接索引与 claim、receipt schema v2/revision 2。离线容量反例不证明真实 Cursor 接受性；OAuth/API Key 两条真实 receipt 与当前未提交工作树的 committed-target observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试；验证收口后下一单类别为 Grok。

验证收口：运行中会话硬上限反例先红后绿，停放会话可驱逐正例与 503 稳定错误码/一秒重试提示回归通过。完整 Rust 独立串行回归为 library 3389 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Cursor 私有 receipt Node 95/95；综合 `scripts/static-checks.sh`（含 Clippy、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引和 Web 检查）、Cursor reference-delta `--check-sources`、生成 coverage 核对、`cargo fmt --check`、`cargo check -q`、预构建后的本地服务 smoke 与差分空白检查通过。OAuth/API Key 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.187 Grok 推理证明流式捕获的终态后栅栏

2026-10-10，按循环只处理 Grok。只读复核 `Grok/AGENTS.md` 推荐的干净 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f` 和 `sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 已提交状态；后者六项未提交 Codex 内容排除。前者质量扫描器将 completed/incomplete/failed 设为终态，后者 SSE 过滤器只处理 ping 兼容；参考没有本 Server 的多租户 reasoning proof 缓存提交合同。本轮不推断新的 xAI wire，GR-N4 同账号版本/header 接受性继续 `live_pending_no_wire_change`。

目标 `GrokReplayStreamAccumulator` 原在 completed 后仍接收额外 output item，并忽略前后出现的 `error` 帧；异常流可产生下一轮复用的 opaque proof。完成后迟到 output/error、先 error 后 completed 的固定反例先红。现错误、失败、不完整或取消终态一律废弃候选，成功终态后任何额外 JSON 也废弃；单个可选 `[DONE]` 只能在完成后出现，过早或重复均拒绝。正常分片 SSE、WebSocket JSON 和唯一结束标记保持可用。此项仅修旁路缓存，主数据面的成功/失败仍由主语义检查器判定；不改 Grok HTTP/WS/media 出站、Account/Provider/Share 绑定、默认 CLI 版本、group header、remote compaction disabled 或三项 receipt schema。离线反例不能证明真实 xAI 行为；inference/media/remote_compaction receipt、GR-N4 同账号实测和当前未提交工作树的 committed-target observation 继续缺失。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 Kiro。

验证收口：完成后迟到 output/error、错误后补完成两组反例先红后绿；扩展覆盖声明式 error、cancelled/incomplete、唯一/过早/重复 `[DONE]`，正常 SSE/WebSocket 捕获仍通过。完整 Rust 独立串行回归为 library 3392 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Grok 私有 receipt Node 159/159；综合 `scripts/static-checks.sh`（含 Clippy、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引和 Web 检查）、Grok reference-delta `--check-sources`、生成 coverage 核对、rustfmt、`cargo check -q`、预构建后的本地服务 smoke 和差分空白检查通过。三项 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，没有发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入与未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.188 Kiro EventStream 终态 payload 与解码失败状态一致性

2026-10-10，按循环只处理 Kiro。只读复核 `Kiro/AGENTS.md` 推荐、工作树干净的 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 已提交帧解码器和事件解析：参考逐帧处理、限制缓冲并维护解码状态，不定义目标 Server 的 `endEvent` 成功证据。本轮只收紧目标自身已声明的严格终态合同，不推断新的 Kiro/Amazon Q wire。

目标 `wire::parse_event` 原无条件把 `endEvent` 当成功，即使完整 CRC 帧的非空 payload 是畸形 JSON；`EventStreamDecoder::finish` 原未先检查 `feed` 已记录的失败，在容量错误未追加字节时可返回成功。两条反例先红。现空 payload 和合法 JSON payload 的 `endEvent` 保持可用；非空畸形 payload 按本地 `KIRO_EVENT_STREAM_INVALID` 失败，`finish` 返回先前的结构或容量错误。流式和非流式转换复用同一解析器；不改出站请求、Account/Provider/Share 与 auth-kind×region 绑定、KI-N5 context usage shadow、Compact/shared cache disabled 或 receipt schema v1/revision 1。离线反例不能证明真实上游发送畸形帧；八份真实 receipt、KI-N5 专项厂商证据和当前未提交工作树的 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 Qoder，其推荐 TokenRouter 业务源码仍需遵守 `project-doc` 技能门禁。

验证收口：畸形非空 `endEvent` payload 与容量错误后 `finish` 洗白两条反例先红后绿，合法 `{}`/空 payload 回归通过，EventStream wire 定向 10/10。完整 Rust 独立串行回归为 library 3394 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Kiro 私有 receipt Node 492/492；综合 `scripts/static-checks.sh`（含 Clippy、全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引和 Web 检查）、Kiro reference-delta `--check-sources`、生成 coverage 核对、rustfmt、`cargo check -q`、预构建后的本地服务 smoke 与差分空白检查通过。八个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，无真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.189 Qoder Chat choice 与终止原因的流式失败关闭

2026-10-10，按循环只处理 Qoder。`Qoder/AGENTS.md` 推荐 TokenRouter；该仓 `AGENTS.md` 要求先调用当前会话不可用的 `project-doc` 技能。本轮没有读取其业务源码或运行外仓源码审计，最新参考增量继续 `unreviewed_skill_gate`。只核对目标 `QoderSseDecoder`、`QoderChatSseAggregator` 与已冻结的 Qoder CLI oracle，不推断新 COSY wire。

旧流式 decoder 会把不可解析的 `choices[].index` 默认为 0，并在转发前放过布尔或空白 `finish_reason`；非流聚合器虽拒绝布尔终止原因和非零 index，却同样默许不可解析 index 回退为 0。布尔/空白终止原因与非零/不可解析 index 的固定反例先红。现 decoder 转发前验证每个 choice 的 index 和显式终止原因，两层共用 index 0 校验；缺失 index 仍默认 0，合法同帧业务+终态与唯一终态+EOF 保持。这是目标本地协议完整性修复，不改变 COSY 出站请求、Global/CN 站点、OAuth/PAT rail、Account/Provider/Share 绑定、receipt schema v2/revision 2 或一次同账号 401 预算。离线反例不证明真实厂商选择项格式；Global OAuth、Global PAT、CN OAuth 三份真实 receipt、登录/轮换、权威空目录、受控两段 401、TokenRouter 合规补审与当前未提交工作树的 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 CodeBuddy。

验证收口：上述定向反例先红后绿，最终 Qoder 定向 Rust 88/88。完整 Rust 独立串行回归在最后一处等价 Clippy 写法调整前为 library 3394 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）；等价调整后的定向测试、`cargo check -q`、rustfmt 与综合 `scripts/static-checks.sh` 均通过。静态检查首轮只因新增布尔表达式的 Clippy `nonminimal_bool` 提示失败，改写后全套重跑通过，含全量 Node audit、Provider/Phase 0/coverage/UI matrix、文档索引和 Web 源码检查。Qoder 私有 receipt Node 281/281、冻结 CLI oracle、自包含 reference-delta、生成 coverage 核对、预构建后的本地服务 smoke 与差分空白检查通过。三个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过其内置测试、缺真实输入与未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.190 CodeBuddy 混合业务错误帧优先于 Chat choice

2026-10-10，按循环只处理 CodeBuddy。只读复核 `CodeBuddy/AGENTS.md` 推荐、工作树仅有两个无关未跟踪文档的 `cli2api@a6502521e1e509a4257153025c642240c39cd54b` 已提交 WorkBuddy 实现：`client.go::Classify` 识别非零业务码，`sse.go` 是宽松流复制/聚合，不定义本 Server 的严格多租户终态。本轮只修目标自己的错误优先级，不推断新的上游 SSE wire。

目标 `CodeBuddyUpstreamError::from_event` 原只要帧带 `choices` 字段就跳过已识别的业务错误码。固定 `14003` 与空 choices 混合，首个 Intl 非流回环误返回普通 502；改用完整 content/finish choice 并随后发送 `[DONE]`，旧非流路径错误返回 200。两个反例先红。现非零业务码在 decoder 转发前优先于 choices，直接非流聚合器共用该分类；保留 `14003` 的 429 限流语义，不误刷新账号。`code=0` 正常帧、Intl/CN 出站 endpoint/header/body、Account/Provider/Share 绑定、独立 usage 尾帧、唯一 `[DONE]`+EOF、receipt schema v2/revision 2 与 CB-N4 disabled 决策不变。离线混合帧不能证明厂商真实发送该形状；Intl/CN 两份真实 receipt、CN `deepseek-v4.1-flash` 厂商证据及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别回到 Antigravity。

验证收口：混合错误帧单元与 Intl/CN × 流/非流回环先红后绿，相关 `business_error` 定向 Rust 4/4；完整 Rust 独立串行回归为 library 3396 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。`cargo check -q`、rustfmt、Clippy `--all-targets -D warnings`、CodeBuddy 私有 receipt Node 186/186、全量 Provider/Smoke Node 1909/1909、CodeBuddy reference-delta `--check-sources`、生成 coverage、Server Provider/Phase 0/UI matrix 静态审计、文档索引、本地服务 smoke 与差分空白检查通过。完整 `scripts/static-checks.sh` 会运行 Web UI 测试；本轮遵守禁止 UI 自动化测试的要求，改为逐项运行所需后端/合同检查，未做该脚本中的 Web 测试。Intl/CN 的 `RUN_REAL=0` 分别仍为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.191 Antigravity replay 按未完成事件限制缓冲

2026-10-10，按循环只处理 Antigravity。只读复核推荐的干净 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`：其 replay accumulator 以 `ObserveSSELine` 逐行观察输出，不将一次网络 read 的总量等同于单条事件；另一推荐 `Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` 仍作为已有差分参考，但本项不从它推导目标 Server 的 SSE retained-buffer 容量。只借鉴事件粒度，不推断新 Google wire。

目标 replay 旁路旧实现在拆分事件之前先检查整个网络块是否超过 16 MiB。两条各约 8 MiB 的完整注释事件和一个签名终态同批到达时，旧实现错误丢弃 replay；固定反例先红。现按未完成事件分段缓存，及时消费完整事件，超限的单个未完成事件仍丢弃候选，终态后的事件仍不可改写已完成轮次。大突发排空后释放闲置容量，避免后续请求内存长期被无效占用。这只修 replay 捕获，不改变主数据面成功判定、Antigravity/AGY 出站 wire、Account/Provider/Share 绑定、AG-N6 requestType、AG-D3/compaction、receipt schema v2/revision 2 或 disabled 决策。离线大块 fixture 不证明真实 Google 上游如何分块；两条真实 OAuth receipt、AG-N6/AG-D3 专项厂商接受性及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 Claude。

验证收口：大块多事件反例先红后绿，replay stream-accumulator 定向 4/4，原有超限清空和碎片终态测试保持通过。完整 Rust 首轮 library 3396 passed / 1 failed / 1 ignored，唯一失败是既有 Account quota waiter 时序测试（期望 400、得到 502），与 replay 路径无关；该测试独立复测通过，随后完整 Rust 独立重跑为 library 3397 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。`cargo check -q`、rustfmt、Clippy `--all-targets -D warnings`、Antigravity 私有 receipt Node 165/165、冻结 reference-delta `--check-sources`、生成 coverage、Server Provider/Phase 0/UI matrix 静态审计、文档索引、本地服务 smoke 与差分空白检查通过。完整 `scripts/static-checks.sh` 会触发 Web UI 测试，本轮按禁止 UI 自动化测试要求只运行相关后端和合同检查。`antigravity_oauth` / `agy_oauth` 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.192 Claude 已知内容块增量载荷的结构性成功门槛

2026-10-10，按循环只处理 Claude。只读复核 `Claude/AGENTS.md` 推荐、工作树干净的 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`：其 Anthropic→OpenAI Responses/Chat 转换器按类型读取 `text_delta.text`、`thinking_delta.thinking`、`signature_delta.signature` 和 `citations_delta.citation`，字段缺失会跳过对应输出；已提交引用测试提供对象形状样本。参考是字段消费证据，不能推断它会严格拒绝畸形增量，也不代表真实 Anthropic 会发这类帧。

目标 `AnthropicSseInspector` 旧实现只核对 delta 名称与已知内容块类别，文本、引用、思考、签名增量缺必需字段或类型错误仍能跟随 `message_delta/message_stop` 被记作成功。八例组成的定向测试在旧实现上先红（首例缺 `text`），修复后八例均通过。现已知文本/思考/签名字段必须是字符串，引用必须是对象；空字符串和未知未来内容块类型沿用原有兼容，工具 `partial_json` 校验不变。Claude OAuth HTTP 回环确认同批完整终态中的缺 `text` 增量在成功提交前返回 502，且不记 completed usage。本项不改出站 Messages/count_tokens、Account/Provider/Share 绑定、CL-N7/CL-N8、静态模型目录、receipt schema 或 entitlement 判断。离线反例不能替代真实厂商验收；五份 operation receipt、续线程/beta 接受性及当前未提交工作树的 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 Codex。

验证收口：八例畸形字段测试集合先红（首例缺 `text`）后绿，Anthropic inspector 定向 29/29，Claude OAuth HTTP 回环 1/1。完整 Rust 独立串行回归为 library 3400 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。`cargo fmt --check`（格式化后）、`cargo check -q`、`cargo clippy --all-targets -- -D warnings`、Claude 私有 receipt Node 252/252、冻结 reference-delta `--check-sources`、离线 wire profile、Provider coverage/Phase 0/UI matrix 合同审计、文档索引和差分空白检查通过。本地服务 smoke 首次因 `cargo run` 编译超过脚本 30 秒启动窗口而未连接，预构建后重跑通过；没有做部署测试。五项 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，无真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过其内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。完整 `scripts/static-checks.sh` 会运行 Web UI 测试，本轮遵守禁止 UI 自动化测试要求未运行。未提交，不追加 committed-target observation。

### 18.193 Codex 空文本启动公告的隐藏业务字段提交门槛

2026-10-10，按循环只处理 Codex。`Codex/AGENTS.md` 推荐的 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192` 已提交 HEAD 与工作树均干净。官方 OpenAI Docs 的 Responses 类型参考确认 `output_text.annotations` 字段；CLIProxyAPI 的闭集启动缓冲只检查空文本，其转换器产出空 `annotations`/`logprobs` 数组。这些资料不证明私有订阅账号返回非空引用或 logprobs，也不授权改变出站 wire。

目标 CX-N1 已要求公告必须语义为空，但 `is_empty_startup_part` 旧实现只看空 `text`。非空引用、logprobs 或未知内容字段仍可伪装成 Lifecycle，在客户端已有可见业务数据时保持透明恢复窗口。顶层 part 和 message content 的固定反例在旧实现上先红（首例非空引用）。现已知文本 part 仅在 `text` 为空、`annotations`/`logprobs` 缺失或为空数组且无其他未知字段时算 Lifecycle；refusal part 仅允许空拒绝文本和类型字段。其余 fail closed 为 Business，空数组正例保留。JSON/SSE、WebSocket 与 WS→HTTP fallback 共用分类器，事件正文不改写。只修本地 pre-commit 判定，不改 Codex OAuth/Images 出站、Account/Provider/Share、同账号预算、Images/WS prewarm 开关或 receipt schema。五份真实 operation receipt、厂商接受性及当前未提交工作树 committed-target observation 仍缺；最终整体 review 未完成，不做 UI 自动化或部署测试。验证收口后下一单类别为 Cursor。

验证收口：非空引用反例在旧实现上先红，修复后引用、logprobs、未知字段 × 顶层/nested 两路均提交为 Business；空数组与空 summary 保持 Lifecycle。Responses 语义定向 29/29，WebSocket 分类定向 1/1。完整 Rust 独立串行回归为 library 3401 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。`cargo fmt --check`、`cargo check -q`、`cargo clippy --all-targets -- -D warnings`、Codex 私有 receipt Node 205/205、冻结 reference-delta `--check-sources`、Provider coverage/Phase 0/UI matrix 合同审计、文档索引、预构建后的本地服务 smoke 与差分空白检查通过。五项 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。完整 `scripts/static-checks.sh` 会运行 Web UI 测试，本轮按禁令未运行。未提交，不追加 committed-target observation。

### 18.194 Cursor 冷续接去重栅栏在容量满时原子拒绝

2026-10-10，按循环只处理 Cursor。只读复核 `Cursor/AGENTS.md` 推荐的 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 已提交 session manager：参考提供 5 分钟 TTL、100 会话容量和 close cleanup，但不定义目标 Server 的跨请求冷续接 claim 语义。其 22 项未提交 Codex 改动排除，`CUR-N2` 的 no-new-wire 结论不变。

目标 `claim_continuation_ids` 旧实现容量满时驱逐未过期的最老已消费 ID；上限 64 下“先消费一个 ID，再提交 64 个竞争 ID”的固定反例先红，原 ID 的重复续接栅栏消失。现整批 ID 在同一写锁内去重并预检，容量不足则完全不插入、不驱逐未过期 claim；调用方在打开新 AgentService run 前显式关闭已获取 parked owner，返回可重试 `503 cursor_continuation_claim_capacity_exhausted`。这只修本地 replay-fence 容量，不改 OAuth/API-key 认证、Account/Provider/Share 固定绑定、正常 h2 续接、protobuf、模型目录、receipt schema v2/revision 2 或 `CUR-N2` 无新 wire 决策。离线压力 fixture 不证明 Cursor 真实接受性；OAuth/API-key 两份真实 receipt 与当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 Grok。

验证收口：容量 64 的反例先红后绿，Cursor session 定向 24/24；完整 Rust 独立串行回归为 library 3402 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Clippy 首轮只提示新增测试可用 `std::slice::from_ref` 替代单项 clone，等价调整后定向测试 1/1 与 `cargo clippy --all-targets -- -D warnings` 通过；全量 Rust 回归在该测试写法调整前完成，生产代码未再变化。Cursor 私有 receipt Node 95/95、全量后端 Node audit、`cargo check -q`、`cargo fmt --check`、Cursor reference-delta `--check-sources`、Provider/Phase 0/coverage/UI matrix 合同审计、文档索引、生成 coverage 核对、预构建后的本地服务 smoke 与差分空白检查通过。OAuth/API-key 两条 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。完整 `scripts/static-checks.sh` 会运行 Web UI 测试，本轮按禁令未运行。未提交，不追加 committed-target observation。

### 18.195 Grok SSE 搜索能力证据等待完整成功流

2026-10-10，按循环只处理 Grok。只读复核 `Grok/AGENTS.md` 推荐的干净 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f` 已提交 Responses 终态扫描器，以及 `sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 已提交 ping 过滤器；后者六项未提交 Codex 内容排除。参考区分成功/失败终态但没有本 Server 多租户搜索 capability evidence 的持久化合同。本项不推断新的 xAI wire，GR-N4 同账号版本/header 接受性仍独立 `live_pending`。

目标 Grok Responses SSE 旁路原在看见 completed `response.output_item.done` 的当个 chunk 就把搜索能力写入 Account；若稍后 `response.failed`，主流失败却已留下搜索能力证据。固定 HTTP 回环反例在旧实现先红。现只累积布尔候选，直到上游 EOF、主 Responses 语义成功终态及本地转换/容量检查全部通过后，再通过既有 Account generation 门禁持久化；失败、缺终态、中断和本地错误不提交。成功终态回环正例通过。此项只修证据提交时机，不改变推理/媒体/WS 出站、Account/Provider/Share 路由、默认 CLI 版本与 group header、remote compaction disabled、receipt schema 或 GR-N4 决策。离线反例不能证明真实 xAI 搜索权益；inference/media/remote_compaction 三份真实 receipt、GR-N4 同账号实测和当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 Kiro。

验证收口：搜索完成后失败的 HTTP SSE 回环先红后绿，完整成功流正例通过，新增定向 2/2；完整 Rust 独立串行回归为 library 3404 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。`cargo check -q`、`cargo fmt --check`、Clippy `--all-targets -D warnings`、Grok 私有 receipt Node 159/159、全量后端 Node audit、冻结 Grok reference-delta `--check-sources`、Provider/Phase 0/coverage/UI matrix 合同审计、文档索引、预构建后的本地服务 smoke 与差分空白检查通过。三项 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不是发布通过。完整 `scripts/static-checks.sh` 会运行 Web UI 测试，本轮按禁令未运行。未提交，不追加 committed-target observation。

### 18.196 Kiro EventStream 同块多帧不误触待解码容量上限

2026-10-10，按循环只处理 Kiro。只读复核 `Kiro/AGENTS.md` 推荐、工作树干净的 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 已提交 decoder：参考也在逐帧解码前用整块 `feed` 输入检查 buffer 上限，故只借鉴其帧/缓冲有界信号，不照搬整块 admission。目标自身已经有严格 CRC、16 MiB 单帧/待解码上限与 `endEvent` 成功合同，本项不推断新的 Kiro/Amazon Q wire。

目标 `EventStreamDecoder::feed` 原把上次剩余字节与本次整块网络输入一次相加比较上限；即使本块是多个合法小帧，也会先报 `BufferOverflow`。32 字节缩小容量下单块三个 16 字节有效帧的固定反例先红，旧实现误报 size 48。现按待解码空间分段接收并随时排出完整帧；同块三帧与不同长度的跨块前缀均通过，真正超限或损坏的未完成帧仍走原失败关闭路径。这只修本地传输分帧，不改变出站请求、EventStream 单帧上限/CRC/终态、请求生命周期预算、Account/Provider/Share 的 auth-kind×region 绑定、KI-N5 usage shadow、Compact/shared cache disabled 或 receipt schema。离线网络块反例不能证明厂商真实发送方式；八份真实 receipt、KI-N5 专项证据及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 Qoder。

验证收口：同块三帧反例在旧实现先红、修复后含 0/8/15 字节跨块前缀均通过；Kiro EventStream wire 定向 11/11。完整 Rust 独立串行回归为 library 3405 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。`cargo check -q`、`cargo fmt --check`、Clippy `--all-targets -D warnings`、Kiro 私有 receipt Node 492/492、全量后端 Node audit、冻结 Kiro reference-delta `--check-sources`、Provider/Phase 0/coverage/UI matrix 合同审计、文档索引、预构建后的本地服务 smoke 与差分空白检查通过。八个 `RUN_REAL=0` auth-kind×region 入口均为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不是发布通过。完整 `scripts/static-checks.sh` 会运行 Web UI 测试，本轮按禁令未运行。未提交，不追加 committed-target observation。

### 18.197 Qoder SSE 错误状态不得在 finish 时洗白

2026-10-10，按循环只处理 Qoder。`Qoder/AGENTS.md` 推荐 TokenRouter；该仓 `AGENTS.md` 要求先调用当前会话不可用的 `project-doc` 技能。读取门禁后未读取其业务源码，也未运行访问外仓源码的差分审计，最新参考增量继续 `unreviewed_skill_gate`。本轮只对照目标 Server 的 Qoder 状态机、既有本地 fixture 与冻结 CLI oracle，不推断新 COSY wire。

目标 `QoderSseDecoder` 和 `QoderChatSseAggregator` 原在接收 `[DONE]` 后遇到后续业务帧时，`push` 虽报错却未记住失败，随后 `finish` 可能错误返回成功。两条固定反例在旧实现先红。现两处 `push` 错误均锁存；decoder 的 `finish` 错误也锁存。第一次错误仍按原上游/本地协议或容量分类返回，之后的 `push`/`finish` 固定失败且不回显上游内容，decoder 已失败时不再报告完成。正常唯一终态与 EOF、COSY endpoint/header/body、Global/CN 站点及 OAuth/PAT rail、Account/Provider/Share 绑定、receipt schema v2/revision 2 与 401 预算均不变。离线反例不能证明真实厂商发送序列；Global OAuth、Global PAT、CN OAuth 三份真实 receipt、登录/轮换、权威空目录、受控两段 401、TokenRouter 合规补审及当前未提交工作树的 committed-target observation 均待完成。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 CodeBuddy。

验证收口：两条反例旧实现先红、新实现 2/2 通过；完整 Rust 独立串行回归为 library 3407 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Qoder 私有 receipt Node 281/281、冻结 CLI oracle 9/9、自包含 reference-delta、全量后端 Node audit 1909/1909、Provider/Phase 0/coverage/UI matrix、文档索引、transform coverage、`cargo check -q`、`cargo fmt --check`、Clippy `--all-targets -D warnings`、预构建后的本地服务 smoke 与差分空白检查通过。未运行会访问 TokenRouter 业务源码的 `--check-sources`；完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行。Global OAuth、Global PAT、CN OAuth 的三个 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.198 CodeBuddy SSE 错误状态不得在 finish 时洗白

2026-10-10，按循环只处理 CodeBuddy。只读复核 `CodeBuddy/AGENTS.md` 推荐的 `cli2api@a6502521e1e509a4257153025c642240c39cd54b` 已提交 WorkBuddy SSE 实现：`sse.go::Aggregate` 在首个 `[DONE]` 即停止扫描，不能代替目标 Server 的唯一终态加 EOF 合同；两个未跟踪文档继续排除。冻结 CodeBuddy reference-delta 的 committed-object 审计通过，本轮不推断新厂商 wire。

目标 `CodeBuddySseDecoder` 与 `CodeBuddyChatSseAggregator` 原在 `[DONE]` 后的业务帧被 `push` 拒绝后未记住错误，随后 `finish` 可错误返回成功；两条固定反例在旧实现先红。现两处 `push` 错误均锁存，decoder 的 `finish` 错误也锁存。第一次错误仍保留原上游/本地协议或容量分类，后续 `push`/`finish` 固定失败、不回显上游内容；decoder 失败后不再报告完成。正常唯一 `[DONE]` 加 EOF、Intl/CN 站点、WorkBuddy endpoint/header/body、Account/Provider/Share 绑定、同账号 401 预算、receipt schema v2/revision 2 与 CB-N4 disabled 决策均不变。离线反例不证明真实上游发送该序列；Intl/CN 两份真实 receipt、CB-N4 CN 模型目录/接受性及当前未提交工作树 committed-target observation 均缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别回到 Antigravity。

验证收口：两条 `[DONE]` 后错误反例旧实现先红，新实现通过；另补 decoder 的 `finish` 失败不可由后续数据修复，三条新测试均通过。完整 Rust 独立串行回归为 library 3410 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。CodeBuddy 私有 receipt Node 186/186、全量后端 Node audit 1909/1909、CodeBuddy reference-delta `--check-sources`（仅冻结已提交对象）、Provider/Phase 0/coverage/UI matrix、文档索引、transform coverage、`cargo check -q`、`cargo fmt --check`、Clippy `--all-targets -D warnings`、预构建后的本地服务 smoke 与差分空白检查通过。完整 `scripts/static-checks.sh` 包含 Web UI 测试，本轮按禁令未运行。Intl/CN 两个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.199 Antigravity replay 保留有签名文本段边界

2026-10-10，按循环只处理 Antigravity。只读复核 `Antigravity/AGENTS.md` 推荐的干净 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 和 `Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b`；前者的已提交 replay 测试明确要求有签名文本后接无签名文本时不串签名，也分别匹配多个有签名文本段。后者仅提供 Gemini part 签名保真的差分参考，其 turn-anchor 策略不移植。冻结 reference-delta `--check-sources` 已通过；不推断新 Google wire。

目标 `merge_stream_content` 原把同类相邻文本无条件拼接，已签名文本后的无签名文本会被合并成新的 fingerprint，第二个签名也可能覆盖第一个；客户端分段续接历史遂无法精确回填。目标闭环反例在旧实现先红。现只允许未签名的文本前缀继续吸收后续碎片；非空且已有有效签名的文本段立即关闭，后续文本另起一段。签名+无签名、两个不同签名段以及未签名前缀+末段签名的正例均通过。只修 replay 捕获，不改变主数据面成功判定、终态前 replay 提交策略、Antigravity/AGY 出站 wire、Account/Provider/Share 绑定、AG-N6 requestType、AG-D3/compaction disabled 或 receipt schema v2/revision 2。离线分段反例不证明真实上游发送方式；两条真实 OAuth receipt、AG-N6/AG-D3 专项厂商接受性及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 Claude。

验证收口：有签名段后接无签名段的目标 replay 闭环先红后绿；不同签名段和未签名前缀+末段签名正例通过，相关 stream replay 定向 4/4。完整 Rust 独立串行回归为 library 3412 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Antigravity 私有 receipt Node 165/165、全量后端 Node audit 1909/1909、冻结 reference-delta `--check-sources`、Provider/Phase 0/coverage/UI matrix、文档索引、transform coverage、`cargo check -q`、`cargo fmt --check`、Clippy `--all-targets -D warnings`、预构建后的本地服务 smoke 与差分空白检查通过。完整 `scripts/static-checks.sh` 包含 Web UI 测试，本轮按禁令未运行。`antigravity_oauth` 与 `agy_oauth` 两个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.200 Claude SSE 协议错误不得回显不可信事件名

2026-10-10，按循环只处理 Claude。只读复核 `Claude/AGENTS.md` 推荐、工作树干净的 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 已提交 `claude_executor_stream.go::validateClaudeStreamingResponse`：其畸形流使用固定本地错误文字，普通上游 `error` 事件则另行处理。参考不定义目标 Server 的精确 SSE 状态机；本轮只补强目标本地诊断的保密边界，不推断新 Anthropic wire。

目标 `AnthropicSseInspector` 原把不匹配的 SSE `event` 名、未知 payload `type` 及未知 `delta.type` 插入协议错误；`forwarder` 将错误作为 502 返回，下游可见上游恶意帧中的 `Bearer` 文本。检查器单测与 HTTP 回环在旧实现先红。现不匹配事件返回固定说明，未知 payload 事件在 `message_start` 前与未知 delta 类型使用固定名称；已知 `text_delta` 等诊断保留。正常上游错误事件、成功流和出站请求不变；Account/Provider/Share 绑定、CL-N7/CL-N8、receipt schema 与已冻结参考差分均不动。离线恶意帧不证明真实 Anthropic 会发送该内容；五份真实 operation receipt、续线程/beta 厂商接受性及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 Codex。

验证收口：两条新反例先红后绿；完整 Rust 独立串行回归为 library 3414 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Claude 私有 receipt Node 252/252、全量后端 Node audit 1896/1896、smoke Node 13/13、冻结 Claude reference-delta `--check-sources`、离线 wire profile、Provider/Phase 0/coverage/UI matrix、文档索引、transform coverage、`cargo fmt --check`、`cargo check -q`、Clippy `--all-targets -D warnings`、预构建后的本地服务 smoke 与差分空白检查通过。完整 `scripts/static-checks.sh` 会运行 Web UI 测试，按禁令未运行。五项 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不是发布通过。首次本地服务 smoke 因尚未预构建、30 秒启动窗口内仍在编译而超时；预构建后重跑通过。未提交，不追加 committed-target observation。

### 18.201 Codex Responses 检查器失败状态不可洗白

2026-10-10，按循环只处理 Codex。`openai-docs` 技能引导查阅官方 [Streaming API responses](https://developers.openai.com/api/docs/guides/streaming-responses)：Responses 流以带类型的 SSE 语义事件表达，`response.completed` 与 `error` 不可混淆；官方文档不规定本 Server 的检查器复用状态。只读核对 `Codex/AGENTS.md` 推荐且工作树干净的 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 和 `codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192` 已提交 Codex WS 读取器：两者都以明确终态/错误结束当前流读取，但不定义目标检查器的失败锁存。本项只加固目标本地状态，不推断私有 Codex wire。

目标 `ResponsesSseInspector` 原在已有成功终态后，下一次 `push` 即使因冲突终态或畸形 JSON 报错，`terminal()` 仍报告成功，随后 `finish` 也可能成功；`finish` 因缺终态报错后，迟到完成事件同样可能修复同一检查器。两组固定反例先红。现首次 `push`/`finish` 错误仍保留原协议、容量或缺终态分类；后续 `push`/`finish` 固定失败，且不再暴露成功终态。正常成功/失败/不完整流和唯一可选 `[DONE]` 不变；HTTP 转发器此前已在首次错误时中断，本项不声称改变已提交的下游响应。Codex OAuth/Images/WS 出站、Account/Provider/Share 绑定、同账号预算、预热开关和 receipt schema 不变。离线状态机反例不证明真实厂商行为；Astra、三个 Image 2.5 变体、WS prewarm 五份真实 receipt、厂商接受性与当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 Cursor。

验证收口：两组新反例先红后绿；首次完整 Rust 串行回归仅账号 Cursor Dashboard quota 并发测试因外部响应状态从预期 400 变成 502 而失败，该测试单独重跑通过，后续无并行 Node 审计的完整重跑为 library 3416 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Codex 私有 receipt Node 205/205、全量后端 Node audit 1896/1896、smoke Node 13/13、冻结 Codex reference-delta `--check-sources`、Provider/Phase 0/coverage/UI matrix、文档索引、transform coverage、`cargo fmt --check`、`cargo check -q`、Clippy `--all-targets -D warnings`、预构建后的本地服务 smoke 和差分空白检查通过。完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行。五项 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不是发布通过。未提交，不追加 committed-target observation。

### 18.202 Cursor 冷续接已消费 ID 不得重复 claim

2026-10-10，按循环只处理 Cursor。只读复核 `Cursor/AGENTS.md` 推荐的 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 已提交 session manager：参考保留同一 h2 流、5 分钟 TTL、100 会话容量及 close cleanup，但没有目标 Server 的跨请求冷续接 claim；其未提交 Codex 文件继续排除。`CUR-N2` 仍为 `reviewed_no_wire_delta`，本项不推断新的 Cursor wire。

目标 `claim_continuation_ids` 旧实现只计数未占用 ID，不拒绝同作用域已消费 ID；重用旧 ID 会刷新其短期栅栏并写入同批新 ID。另一条 parked 会话复用旧 tool-call ID 时，agent driver 因而能返回可用冷续接快照。session manager 的“旧 ID + 新 ID”整批原子反例和第二 parked owner 的闭环反例均先红。现持有同一写锁时先检查全部精确作用域 ID，任一未过期旧 claim 即拒绝且不写新 ID；调用方关闭已获取的 parked owner，并用现有 `409 cursor_continuation_in_progress` 回报。不同 scope 的同字面 ID、正常新续接、容量耗尽时独立可重试的 503 保持。OAuth/API-key 认证、Account/Provider/Share 固定绑定、正常 h2 续接、protobuf、模型目录和 receipt schema v2/revision 2 不变。离线重复 ID 不能证明厂商实际发送此形状；OAuth/API-key 两份真实 receipt 与当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 Grok。

验证收口：两条新反例先红后绿。完整 Rust 独立串行回归在一处新增测试的等价 Clippy 写法调整前为 library 3418 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）；调整后两条定向测试均通过。Clippy 首轮仅提示测试单项 clone 应改为 `std::slice::from_ref`，等价修改后 `cargo check -q`、rustfmt 与严格 Clippy 均通过。Cursor 私有 receipt Node 95/95、全量后端 Node audit 1896/1896、smoke Node 13/13、冻结 Cursor reference-delta `--check-sources`、Provider/Phase 0/coverage/UI matrix、文档索引、transform coverage、预构建后的本地服务 smoke 和差分空白检查通过。完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行。OAuth/API-key 两条 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。未提交，不追加 committed-target observation。

### 18.203 Grok SSE 成功终态之后继续读到 EOF，延迟提交质量证据

2026-10-10，按循环只处理 Grok。只读复核 `Grok/AGENTS.md` 推荐的干净 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f` 已提交 `quality_retry_scan.go` 和 `sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 已提交 ping 过滤器；后者六项未提交 Codex 文件继续排除。参考只提供终态分类和兼容信号，不定义本 Server 的 EOF 与质量指标提交合同，本项不推断新 xAI wire。

目标流转发器原在主 Responses 语义或终态检测器看到 `response.completed` 后就停止读取上游，把语义完成误当作传输 EOF；后续跨块 `response.failed` 根本进不了严格检查器，§18.195 搜索证据虽推迟到所谓 EOF，仍可能提前持久化。Grok 质量指标更早，在完成帧所在 chunk 便立即入账。跨块“先完成搜索与响应、再给冲突失败终态”的 HTTP 回环在旧实现先红：下游只看到完成帧。现仅 Grok Responses SSE 在成功终态后继续读到真实 EOF，尾随冲突由主语义检查器拒绝；搜索能力与脱敏质量样本都等 EOF、语义成功及尾部转换/容量检查通过后再提交。失败流两者均不提交，完整成功流两者均提交。HTTP JSON/原生 WS 的质量路径、其他 Provider 的终态读取策略、Grok 出站 wire、Account/Provider/Share 绑定、GR-N4、remote compaction disabled 与 receipt schema 均不变。离线尾随帧不是厂商真实发送证据；inference/media/remote_compaction 三份真实 receipt、GR-N4 同账号版本/header 接受性及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；下一单类别为 Kiro。

验证收口：跨块失败和完整成功的 HTTP 回环先红后绿，新增定向 1/1；完整 Rust 独立串行回归为 library 3419 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。`cargo check -q`、`cargo fmt --check`、Clippy `--all-targets -D warnings`、Grok 私有 receipt Node 159/159、全量后端 Node audit 1896/1896、smoke Node 13/13、冻结 Grok reference-delta `--check-sources`、Provider/Phase 0/coverage/UI matrix 合同审计、文档索引、transform coverage、预构建后的本地服务 smoke 与差分空白检查通过。三个 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不是发布通过。完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行。本轮未提交，不追加 committed-target observation。

### 18.204 Kiro EventStream 流式成功终态必须等待真实 EOF

2026-10-10，按循环只处理 Kiro。只读复核 `Kiro/AGENTS.md` 推荐、工作树干净的 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 已提交 `src/anthropic/handlers.rs::create_sse_stream`：参考持续读取上游 body，并把读取错误与 EOF 分开；它不定义本 Server 的 `endEvent` 成功合同。本项仍以目标冻结的 `endEvent_required`、`framesAfterTerminal=error` 合同为准，不推断新 Kiro/Amazon Q wire。

目标非流式转换已扫描整份 EventStream body，能拒绝 `endEvent` 后的帧；流式转换却在当前 chunk 看到 `endEvent` 就调用 decoder `finish` 并停止读取，上游下一块的完整业务帧或半截帧被忽略，错误输出正常 Anthropic `message_stop`。两种跨块反例在旧实现先红。现流式桥接器在成功终态后继续读到真正 EOF：后续完整帧由终态栅栏拒绝，半截帧由 EOF 检查拒绝；只有 `endEvent` 后正常 EOF 的正例输出 `message_stop`。尾随传输/idle 错误也不再被提前成功掩盖。请求构造、EventStream CRC/容量、Account/Provider/Share 与 auth-kind×region 绑定、KI-N5 usage shadow、Compact/shared cache disabled 和 receipt schema v1/revision 1 不变。离线尾随帧不是厂商真实发送证据；八份真实 receipt、KI-N5 独立计量证据及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；下一单类别为 Qoder，其推荐 TokenRouter 业务源码仍需遵守 `project-doc` 技能门禁。

验证收口：同一新增测试覆盖跨块完整帧、截断帧和正常 EOF，先红后绿，定向 1/1；完整 Rust 独立串行回归为 library 3420 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。`cargo check -q`、`cargo fmt --check`、Clippy `--all-targets -D warnings`、Kiro 私有 receipt Node 492/492、全量后端 Node audit、smoke Node 13/13、冻结 Kiro reference-delta `--check-sources`、Provider/Phase 0/coverage/UI matrix 合同审计、文档索引、transform coverage、预构建后的本地服务 smoke 和差分空白检查通过。八个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不是发布通过。完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行。本轮未提交，不追加 committed-target observation。

### 18.205 Qoder SSE wrapper 显式形状不得降级为空心跳

2026-10-10，按循环只处理 Qoder。`Qoder/AGENTS.md` 推荐 TokenRouter；其 `AGENTS.md` 要求先调用当前会话未加载的 `project-doc` 技能，故读取门禁后即停止，没有读取业务源码，也未运行访问外仓的 `--check-sources`。最新参考业务增量继续为 `unreviewed_skill_gate`。本项只依据目标 Qoder decoder、已有空心跳兼容规则和冻结 CLI oracle，不推断新 COSY wire。

目标 `QoderSseDecoder::decode_event` 原把 `null`、数组和标量 wrapper，以及显式非字符串 `body`，都通过 `get(...).and_then(...).unwrap_or("")` 降级为空心跳。随后 `[DONE]` 可以令整条流假成功。六种畸形形状的单元反例在旧实现先红；现要求 wrapper 为 JSON 对象、显式 `body` 必须为字符串，缺失 `body` 的 `{}` 空心跳仍兼容，畸形形状返回固定本地协议错误并锁存失败。Global OAuth、CN OAuth、Global PAT × Claude/Codex/Gemini 九组 HTTP 回环均返回 502、只向绑定账号发一次生成请求且不触发 refresh。正常 wrapper、唯一终态+EOF、COSY endpoint/header/body、Share/Account/Provider 绑定、共享 attempt budget 与 receipt schema v2/revision 2 不变。离线形状反例不证明厂商真实发送；三条 rail 真实 receipt、登录/轮换、权威空目录、受控两段 401、TokenRouter 合规补审及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；下一单类别为 CodeBuddy。

验证收口：两条新增定向测试各 1/1，完整 Rust 独立串行回归为 library 3422 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。`cargo check -q`、`cargo fmt --check`、Clippy `--all-targets -D warnings`、Qoder 私有 receipt Node 281/281、冻结 CLI oracle 9/9、自包含 reference-delta、全量后端 Node audit、smoke Node 13/13、Provider/Phase 0/coverage/UI matrix 合同审计、文档索引、transform coverage、预构建后的本地服务 smoke 与差分空白检查通过。没有运行访问 TokenRouter 业务源码的 `--check-sources`；完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行。Global OAuth、Global PAT、CN OAuth 三个 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.206 CodeBuddy choice 形状与 index 的流/非流一致性

2026-10-10，按循环只处理 CodeBuddy。`CodeBuddy/AGENTS.md` 推荐的 `cli2api@a6502521e1e509a4257153025c642240c39cd54b` 已提交 WorkBuddy 聚合器只消费首个 choice，宽松流复制器未提供目标 Server 的多 Surface choice 校验合同；两个未跟踪文档继续排除。本项只修目标自身的协议完整性，不推断新厂商 wire。

目标非流聚合器原拒绝非对象 choice、非零 index，却把显式不可解析 index 默认为 0；流式 decoder 则可转发非对象、非零和不可解析 index，再以 `[DONE]`+EOF 误记成功。固定形状/index 反例在旧实现先红。现两路共用校验：choice 必须是对象，显式 index 必须可解析为 0；缺省 index、数值 0 与兼容字符串 `"0"` 保持。Intl/CN × Claude/Codex/Gemini × 流/非流的十二组 HTTP 回环均在成功提交前返回 502，只向绑定账号发一次生成请求且不触发 refresh。正常唯一终态+EOF、WorkBuddy endpoint/header/body、Share/Account/Provider 绑定、同账号 401 预算、receipt schema v2/revision 2 与 CB-N4 disabled 决策不变。离线反例不能证明厂商发送该形状；两站真实 receipt、CN 模型目录/接受性和当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别回到 Antigravity。

验证收口：畸形 choice 单测先红后绿，十二组 Intl/CN HTTP 回环通过；完整 Rust 独立串行回归为 library 3424 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。CodeBuddy 私有 receipt Node 186/186、全量后端 Node audit 1909/1909、冻结 CodeBuddy reference-delta `--check-sources`、Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo check -q`、`cargo fmt --check`、严格 Clippy、本地服务 smoke 与差分空白检查通过。完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行；没有做部署测试。Intl/CN 两项 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.207 Antigravity replay 历史指纹保留工具业务字段

2026-10-10，按循环只处理 Antigravity。只读复核 `Antigravity/AGENTS.md` 推荐且工作树干净的 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` reasoning replay context fingerprint 用例，及 `Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` Gemini part 签名位置处理；参考不定义目标 Server 的哈希算法。本项不推断新 Google wire。

目标 `canonical_history_value` 原递归忽略 `thoughtSignature`、`thought_signature`、`cache_control`，使工具参数或工具结果里同名业务键变化时仍匹配旧历史指纹，并可能把旧签名回填至新上下文。两条闭环反例在旧实现先红。现只在 Gemini content/part 元数据位置剔除这些字段，并处理 part 的 `extra_content.google.thought_signature`；工具参数/结果在任意嵌套层级完整参加指纹和无 ID 调用参数匹配。原有签名/cache metadata 差异仍允许 replay，真实业务差异拒绝。只修 AG-D3 本地上下文隔离，不改 Antigravity/AGY 出站 wire、Account/Provider/Share 绑定、AG-N6 requestType、终态前 replay 提交、compaction disabled 决策或 receipt schema v2/revision 2。离线反例不证明厂商发送同名业务键；两条真实 OAuth rail receipt、AG-N6/AG-D3 专项接受性及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一类别为 Claude。

验证收口：两条闭环反例旧实现先红，最终 replay 定向 22/22；补充验证真正的 part 签名/cache 元数据及 `extra_content.google.thought_signature` 仍不改变历史匹配。最终代码完整 Rust 独立串行回归为 library 3426 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Antigravity 私有 receipt Node 165/165、全量后端 Node audit 1909/1909、冻结 reference-delta `--check-sources`、Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo check -q`、`cargo fmt --check`、严格 Clippy、本地服务 smoke 与差分空白检查通过。完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行；没有做部署测试。`antigravity_oauth` 与 `agy_oauth` 两项 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.208 Claude SSE 检查器失败状态不可洗白

2026-10-10，按循环只处理 Claude。只读复核 `Claude/AGENTS.md` 推荐且工作树干净的 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 已提交 `claude_executor_stream.go::validateClaudeStreamingResponse`：参考把畸形流和缺必要事件视为失败，不规定目标检查器对象的复用状态。本项只修目标本地语义生命周期，不推断新 Anthropic wire。

目标 `AnthropicSseInspector` 原在成功 `message_stop` 后遇到冲突帧时，`push` 报错但 `terminal()` 仍为成功且 `finish` 仍可通过；`finish` 因缺终态失败后，迟到 delta/stop 也可补成成功。两组固定序列在旧实现先红。现首次 `push`/`finish` 错误保留原分类并锁存失败；其后调用固定返回脱敏本地错误，成功终态与 message ID 不再暴露。正常 start/delta/stop、上游 error、流式/非流式响应和出站 Claude OAuth Messages/count_tokens 不变。HTTP 转发器此前已在首次错误时中断，本项不声称改变已提交的下游响应；Account/Provider/Share、CL-N7/CL-N8、静态模型目录、receipt schema 与 entitlement 决策不变。离线反例不证明厂商真实发送该序列；五份真实 operation receipt、thread/beta 接受性与当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一类别为 Codex。

首次全量 Rust library 3428 passed / 1 ignored，但集成 `claude_share_never_fails_over` 偶发观察到一次活端点请求；该测试单独重跑通过。检查夹具发现两个 Claude no-failover 测试先释放死端口、后绑定活端口，允许 OS 将同一临时端口立即复用。现令两监听在选端口时同时存活，确认地址互斥后才释放死端口；两条定向集成测试通过。这是测试夹具的确定性修复，不改变生产路由。完整 Rust 独立重跑与最终静态检查见后续验证收口。

验证收口：两条检查器状态反例先红后绿，Anthropic 语义定向 19/19；修正夹具后最终代码的完整 Rust 独立串行回归为 library 3428 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Clippy 首轮仅提示两个新增 getter 的 `bool::then` 闭包可简化；等价修改后 `cargo check -q`、`cargo fmt --check`、严格 Clippy 和完整 Rust 重跑均通过。Claude 私有 receipt Node 252/252、全量后端 Node audit 1909/1909、冻结 reference-delta `--check-sources`、离线 wire profile、Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、本地服务 smoke 与差分空白检查通过。完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行；没有做部署测试。五项 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.209 Codex 空输出项公告的字段闭集门槛

2026-10-10，按循环只处理 Codex。官方 [OpenAI Docs Responses streaming 指南](https://developers.openai.com/api/docs/guides/streaming-responses) 确认流由带类型语义事件构成，不定义私有订阅的未知字段形状。`Codex/AGENTS.md` 推荐的干净 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 启动缓冲仅接受已知空输出项；干净 `codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192` 没有目标 Server 的字段闭集语义。本项只借鉴“空公告先确认”的边界，不推断新 Codex wire。

目标 `is_empty_startup_output_item` 原仅查已知内容字段是否为空，message、reasoning、function_call、custom_tool_call item 上附带未知业务字段时仍归为 Lifecycle；对象型 role 等伪元数据也可钻空。五种固定反例的首例先在旧实现上复现错误分类，现对四类 item 的已知字段分别设闭集，身份/状态/名称元数据须为字符串；未知字段与异常元数据一律 Business。正常 `id/status/role/call_id/name` 空公告保持 Lifecycle，HTTP JSON/SSE 与 WebSocket 共用分类器。本项只修 CX-N1 预提交门槛，不改变事件正文、出站 Responses/Images/WS、Account/Provider/Share、同账号恢复预算、预热启用状态或 receipt schema。离线反例不能证明厂商发送该形状；五份真实 operation receipt、厂商接受性及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一类别为 Cursor。

验证收口：未知 item 字段首例在旧实现上先红，修复后五种反例均为 Business，带标准 `status/call_id` 的空公告仍为 Lifecycle；Codex 语义定向 32/32。完整 Rust 独立串行回归为 library 3429 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。全量后端 Node audit/smoke 1909/1909、冻结 Codex reference-delta `--check-sources`、Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、差分空白检查通过；生成的 `docs/provider/coverage.md` 已核对，无需改动。本地服务 smoke 首次因二进制未预构建而超过 30 秒启动等待，预构建后重跑通过。完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行；未做部署测试。五项 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.210 Cursor 过期索引候选不得遮蔽有效停放会话

2026-10-10，按循环只处理 Cursor。只读核对 `Cursor/AGENTS.md` 推荐的 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 已提交 session manager：参考在按工具 ID 查找及按 conversation 获取之前清理过期会话；未提交 Codex 工作树内容排除。参考不定义目标 Server 的 scope-fenced response/tool 二级索引，本项不推断新 Cursor protobuf 或厂商 wire，`CUR-N2` 的 no-new-wire 结论不变。

目标 `resolve_index_binding` 原把仍留在主表的过期停放会话计入候选。同一作用域下过期和有效会话共用响应 ID 与工具 ID 时，两种查找都被误判为歧义；固定反例的首个响应 ID 断言在旧实现先红。现索引查找先执行惰性 TTL 清理，读取候选时再次排除已关闭/已过期项；持锁候选仍保守计入，防止误选。过期 owner 关闭并清理其索引，有效 owner 可以被解析；真正的两个有效候选仍拒绝归属。只改进本地会话查找，不改 AgentService h2/protobuf、OAuth/API Key、Account/Provider/Share 单绑定、冷续接 claim、完成响应缓存、模型目录或 receipt schema v2/revision 2。离线反例不证明 Cursor 真实 ID 行为；OAuth/API Key 两份真实 receipt、厂商接受性和当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一类别为 Grok。

验证收口：同 scoped ID 的过期/有效双候选反例先红后绿，两个有效候选仍由既有测试拒绝。完整 Rust 独立串行回归为 library 3430 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。全量后端 Node audit/smoke 1909/1909、冻结 Cursor reference-delta `--check-sources`、Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、预构建后的本地服务 smoke 和差分空白检查通过；生成的 `docs/provider/coverage.md` 已核对，无需改动。完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行；没有做部署测试。OAuth/API Key 两条 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.211 Grok replay 工具名与调用 ID 不得隐式裁剪

2026-10-10，按循环只处理 Grok。只读核对 `Grok/AGENTS.md` 推荐的干净 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f` 与 `sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 已提交实现；后者六处未提交 Codex 工作树改动排除。参考的 reasoning 隔离、Responses 终态扫描与 SSE ping 兼容只作为差分信号，不定义本 Server 的工具身份规范化规则。本项按目标既有精确上下文合同收紧 replay，不推断新 xAI wire。

目标 `call_fingerprint` 原对工具名 `trim()` 后哈希，使客户端把 `lookup` 改成 ` lookup ` 时错误复用旧 reasoning proof；`capture_output` 与 `apply` 同样裁剪 `call_id`，使上游捕获与客户端预检失去原始 ID 边界。固定闭环反例在旧实现先红。现工具名只检查非空白及 256 字节上限，原始字符串参加指纹；调用 ID 在上游捕获和客户端预检都要求非空、至多 256 字节且无首尾空白。客户端改名、带空白 ID、上游带空白 ID 或上游带空白名称后客户端改名均失败关闭；上游和客户端完全一致的合法带空白工具名仍可命中。只改变本地 Grok reasoning replay 判定，不改发往 xAI 的字段、HTTP/SSE/WS 生命周期、Account/Provider/Share scope、一次明确拒绝恢复预算、GR-N4 或 receipt schema。离线反例不证明真实厂商发送这些形状；inference/media/remote_compaction 三项真实 receipt、GR-N4 同账号版本/header 接受性及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；下一单类别为 Kiro。

验证收口：固定身份反例旧实现先红，新实现定向 1/1；完整 Rust 独立串行回归为 library 3431 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。全量后端 Node audit 1896/1896、smoke Node 13/13、冻结 Grok reference-delta `--check-sources`、Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、本地服务 smoke 与差分空白检查通过；生成的 `docs/provider/coverage.md` 已核对，无需改动。完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行；没有做部署测试。三项 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.212 Kiro 工具分片身份不得漂移或重用

2026-10-10，按循环只处理 Kiro。只读核对 `Kiro/AGENTS.md` 推荐且工作树干净的 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 已提交 `src/anthropic/stream.rs::ToolJsonAccumulator` 与 `src/kiro/model/events/tool_use.rs`：参考确认 `toolUseEvent` 按 ID 汇集任意 JSON 分片、`stop=true` 后解析，并允许无参工具收尾；它没有给出目标 Server 的同 ID 名称漂移或完成后重用合同。本项按目标多 Surface 工具身份边界收紧处理，不推断新的 Kiro/Amazon Q wire。

目标 `ToolJsonAccumulator` 原忽略同一 `toolUseId` 后续分片中不同的非空工具名，仍拼接参数并以首个名称输出；一次调用完成后再收到同 ID 也可能输出第二次工具调用。固定闭环反例在旧实现先红：`Read` 首片与 `Write` 末片被错误合成一次 `Read` 调用。现两种冲突都固定返回脱敏的 `KIRO_EVENT_STREAM_INVALID`；非流式转换与真实流桥接路径均拒绝，流式失败后不输出正常 `message_stop`。同名分片、首片空名后补名、无参工具恢复及已停止但 JSON 无效时的既有 best-effort 边界保留。已完成 ID 集合纳入流生命周期内存核算。只改本地工具事件一致性，不改 EventStream CRC/终态/EOF、出站请求、Account/Provider/Share 与 auth-kind×region 绑定、KI-N5 usage shadow、Compact/shared cache disabled 或 receipt schema v1/revision 1。离线冲突帧不证明真实厂商发送；八份真实 receipt、KI-N5 独立计量证据及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；下一单类别为 Qoder，其推荐 TokenRouter 业务源码仍需遵守 `project-doc` 技能门禁。

验证收口：身份冲突反例旧实现先红，修复后定向 1/1；完整 Rust 独立串行回归为 library 3432 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Kiro 私有 receipt Node、全量后端 Node audit 与 smoke Node 13/13、冻结 Kiro reference-delta `--check-sources`、Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、预构建后的本地服务 smoke 与差分空白检查通过；生成的 `docs/provider/coverage.md` 已核对，无需改动。完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行；没有做部署测试。八个 auth-kind×region `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.213 Qoder 工具调用显式 index 必须保留身份边界

2026-10-10，按循环只处理 Qoder。`Qoder/AGENTS.md` 推荐 TokenRouter，但当前 HEAD `6d676f1d100e11f2f068949f5779e960c862079c` 的 `AGENTS.md` 要求先使用本会话未加载的 `project-doc` 技能；读取门禁后即停止，未读取其业务源码或运行 `--check-sources`。最新业务增量继续 `unreviewed_skill_gate`。本项仅依据目标 Qoder codec/聚合器、既有单选项与 128 工具上限合同，以及冻结的自包含 CLI oracle，不推断新的 COSY wire。

目标 `canonical_qoder_message_delta` 原把显式非法 `tool_calls[].index` 回退为数组位置，`QoderChatSseAggregator` 回退为 0，兼容工具事件外层 `index` 也回退为 0；`index: null` 因而可被改写为有效工具分片，之后用 `[DONE]` 结束。固定反例在旧实现先红。现三处共用校验：缺省继续按原位置/0，显式值须可解析为非负整数且小于 128；`null`、非法字符串、负数和越界值在转发或聚合前返回本地 502，数字字符串等既有合法写法保持。Global OAuth、CN OAuth、Global PAT × Claude/Codex/Gemini 九组 HTTP 回环均失败关闭，只向绑定账号发一次生成请求且不触发 refresh。仅修本地工具身份，不改 COSY 签名/endpoint/body、site/rail 选择、Account/Provider/Share 单绑定、唯一终态+EOF、共享 attempt/401 预算或 receipt schema v2/revision 2。离线畸形索引不证明厂商发送；三条 rail 真实 receipt、登录/轮换、权威空目录、受控两段 401、TokenRouter 合规补审及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；下一单类别为 CodeBuddy。

验证收口：显式 `index: null` 首例旧实现先红，修复后定向 1/1，九组 HTTP 回环通过。完整 Rust 最终独立串行回归为 library 3434 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。首轮在并行 Node 审计负载下，独立 `state::tests::accepted_provider_commit_survives_caller_cancellation` 偶发失败；该测试仅固定等待 20 ms 后取消调用，单独复跑及无并行负载的最终全量回归均通过，未把首轮失败隐瞒为通过。Qoder 私有 receipt Node、全量后端 Node audit 与 smoke Node 13/13、自包含 Qoder reference-delta、冻结 CLI oracle、Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、预构建后的本地服务 smoke 与差分空白检查通过；生成的 `docs/provider/coverage.md` 已核对，无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。Global OAuth、Global PAT、CN OAuth 的三个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.214 CodeBuddy 工具调用显式 index 不得降级为缺省

2026-10-10，按循环只处理 CodeBuddy。只读核对 `CodeBuddy/AGENTS.md` 推荐的 `cli2api@a6502521e1e509a4257153025c642240c39cd54b` 已提交 `internal/providers/workbuddy/sse.go::mergeToolCalls`：参考按 index 聚合工具分片，但其宽松解码不定义目标 Server 的严格成功门槛；两个未跟踪文档排除。目标 `CodeBuddyChatSseAggregator` 原在显式 `index` 不可解析或为负数时回退到 ID/位置/空位，流式 decoder 则未检查工具 index，因此畸形工具分片可能被 `[DONE]` 加 EOF 洗成成功。固定 `index: null` 反例在旧实现先红。

现两路径共用索引校验：显式值必须能解析为 0～127 的非负整数；`null`、非法字符串、负数和 128 越界值在转发或聚合前失败。缺省 index 保留现有 ID/位置回退，合法数字字符串继续兼容。Intl/CN × Claude/Codex/Gemini × 流/非流十二组本地 HTTP 回环均拒绝畸形值，只向绑定账号发送一次生成请求且不触发 refresh。仅修本地工具分片身份，不改 WorkBuddy endpoint/header/body、Account/Provider/Share 绑定、唯一终态+EOF、receipt schema v2/revision 2 与 CB-N4 disabled 决策。离线反例不能证明厂商真实发送；两站真实 receipt、CB-N4 CN 模型目录/接受性及当前未提交工作树的 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；下一单类别回到 Antigravity。

验证收口：显式 `index: null` 旧实现先红，修复后定向 5/5（含十二组双站三 Surface 流/非流 HTTP 回环）；完整 Rust 独立串行回归为 library 3437 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。CodeBuddy 私有 receipt Node 186/186、全量后端 Node audit/smoke 1909/1909、冻结 CodeBuddy reference-delta `--check-sources`、Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy 与差分空白检查均通过；生成的 `docs/provider/coverage.md` 已核对，无需改动。本地服务 smoke 首次因脚本默认等待 30 秒而编译缓存不一致、服务尚未启动，改用已预构建的 `CARGO_INCREMENTAL=0` 环境后完整通过。完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行；没有做部署测试。Intl/CN 两个 `RUN_REAL=0` 入口仍各为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.215 Antigravity replay 同 ID 工具调用必须再核对语义

2026-10-10，按循环只处理 Antigravity。只读核对推荐且干净的 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 已提交 `TestPrepareAntigravityGeminiReasoningReplayRejectsReusedIDWithChangedCall` 和对应工具查找实现：同一 ID 复用但名称/参数已改时，参考拒绝旧签名；另一推荐的干净 `Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` 思考签名存取只作差分背景，不定义目标算法。本项按目标 AG-D3 上下文隔离收紧实现，不推断新 Google wire。

目标 `patch_model_content` 原只要命中缓存 ID，就把旧 `thoughtSignature` 注入当前调用，哪怕工具名或参数已变；旁边再放一条与旧调用语义相同的新 ID 调用也不能抵消这一错误。固定“同 ID 改参数”和“同 ID 改名”反例在旧实现先红。现同 ID 候选必须唯一且 name/规范化 args 精确匹配，否则整轮 replay 不应用，不继续退到其他语义候选；无 ID 的既有语义/出现序号匹配不变。Antigravity OAuth 与 AGY OAuth 的 Gemini HTTP 回环确认改后参数原样出站、旧签名不再注入、续接只到当前绑定账号一次。只改本地签名关联，不改 Antigravity/AGY endpoint、请求元数据、Account/Provider/Share scope、AG-N6 requestType、终态提交、compaction disabled 或 receipt schema v2/revision 2。离线 fixture 不证明 Google 实际发送这种历史；两条真实 rail receipt、AG-N6/AG-D3 专项接受性与当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 Claude。

验证收口：同 ID 改参单元反例在旧实现先红，修复后与双 rail HTTP 回环均通过；完整 Rust 独立串行回归为 library 3439 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Antigravity 私有 receipt Node 165/165、全量后端 Node audit/smoke 1909/1909、冻结 Antigravity reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、预构建后的本地服务 smoke 与差分空白检查通过；生成的 `docs/provider/coverage.md` 核对同步，无需改动。完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行；没有做部署测试。两条 `RUN_REAL=0` rail 各为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.216 Claude 终止原因后的业务内容不得伪装为成功

2026-10-10，按循环只处理 Claude。只读复核 `Claude/AGENTS.md` 推荐且干净的 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 已提交 `claude_executor_stream.go::validateClaudeStreamingResponse`：参考仅要求 `message_start` 与 `message_delta` 并检查 JSON 基本形状，不定义本 Server 的后终止业务栅栏。本项依据目标 Anthropic SSE/JSON 语义守卫收紧，不从参考推断新厂商 wire。

目标旧实现把显式布尔、数字或空白 `message_delta.delta.stop_reason` 当作合法进度；`end_turn` 已出现后仍可收新的内容块，最后 `message_stop` 被记为成功。固定非法类型和晚到内容反例先红。现 Messages JSON 与 SSE 共用终止字段类型校验：`stop_reason` 缺省/`null` 或非空字符串，`stop_sequence` 缺省/`null` 或字符串；SSE 非空原因后拒绝新的内容块与冲突的第二原因。没有原因的 usage-only delta 后继续内容仍兼容，同名原因及独立后续 usage 保留。Claude OAuth HTTP 回环确认迟到块在成功提交前返回 502，不写 completed 用量。仅改本地成功判断，不改出站 Messages/count_tokens、Account/Provider/Share 绑定、CL-N7/CL-N8、静态模型目录或 receipt schema v1/revision 1。离线反例不证明厂商发送该顺序；五份 operation 真实 receipt、thread/beta 接受性及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 Codex。

验证收口：非法 `stop_reason=false` 首例旧实现先红；修复后 Anthropic 语义单测 21/21、Claude OAuth 晚到内容 HTTP 回环通过。完整 Rust 独立串行回归为 library 3442 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Claude 私有 receipt Node 252/252、全量后端 Node audit/smoke 1909/1909、冻结 Claude reference-delta `--check-sources`、离线 wire profile、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、预构建后的本地服务 smoke 与差分空白检查通过；生成的 `docs/provider/coverage.md` 核对同步，无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。五个 `RUN_REAL=0` operation 各为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.217 Codex 错误帧优先于后续完成终态

2026-10-10，按循环只处理 Codex。只读核对 `Codex/AGENTS.md` 推荐且干净的 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 和 `codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192`：两者将 Codex 上游 `error` 视为失败边界，但没有目标 Server 的 HTTP SSE 双路径终态优先级合同。本轮只依据参考的失败信号与目标既有 `error`/`response.completed` 分类收紧本地实现，不推断新私有 wire。

目标 `ResponsesSseInspector` 原暂存 `error`，随后 `response.completed` 会被记为成功；`ResponsesSseAggregator` 也保留 `last_error` 却返回 completed JSON。跨网络块两条固定反例均先红。现流式检查器将先到错误提升为失败终态，不向下游回显伪完成帧；非流聚合器以原错误消息报上游失败。原有 `error` 后 EOF、`[DONE]` 或显式 `response.failed` 的失败路径不变。仅修普通 Codex HTTP Responses SSE/非流聚合，不改变 WebSocket/Images 出站、Account/Provider/Share 单绑定、同账号恢复预算或 receipt schema。离线冲突反例不能证明厂商真实发送；五份 operation 真实 receipt、厂商接受性和当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；下一单类别为 Cursor。

验证收口：两条 `success_after_error_frame` 回归先红后绿；完整 Rust 独立串行回归为 library 3444 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Codex 私有 receipt Node 205/205、全量后端 Node audit/smoke、冻结 Codex reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo check -q`、严格 Clippy、预构建后的本地服务 smoke 均通过；生成的 `docs/provider/coverage.md` 已核对无需改动。完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行；没有做部署测试。五个 `RUN_REAL=0` operation 均为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.218 Cursor 停放会话须在无后续请求时主动过期

2026-10-10，按循环只处理 Cursor。只读核对 `Cursor/AGENTS.md` 推荐的 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 已提交 session manager：其停放 h2 会话有可取消的 idle timer，获取或关闭会话时取消；22 项未提交 Codex 工作树内容排除。参考只提供主动资源清理的差分证据，不定义本 Server 的 scope、内存预算或新 Cursor wire；`CUR-N2=reviewed_no_wire_delta` 保持。

目标 `CursorSessionManager` 原仅在后续注册表操作时惰性清理过期停放会话。无后续请求时，h2 流与请求内存 reservation 可超过五分钟 TTL 长期留存；固定“停放后只读 has、等待到期并检查内存”的反例先红。现停放时设置仅持弱引用的可取消任务；续接或关闭取消旧任务，到期时复核精确 entry、状态和最新活动时间，再关闭流、释放内存并清理 response/tool 索引。既有惰性 TTL 清理继续兜底；运行中会话和新停放租约不会被旧任务关闭。仅修本地会话资源生命周期，不改 AgentService h2/protobuf wire、OAuth/API Key 认证、Account/Provider/Share 单绑定、冷续接 claim、模型目录或 receipt schema v2/revision 2。离线资源反例不证明厂商真实接受性；两条 rail 真实 receipt 和当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；下一单类别为 Grok。

验证收口：无后续请求的停放会话反例先红后绿，Cursor session 定向 27/27；完整 Rust 独立串行回归为 library 3445 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Cursor 私有 receipt Node 95/95、全量后端 Node audit/smoke、冻结 Cursor reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、预构建后的本地服务 smoke 均通过；生成的 `docs/provider/coverage.md` 核对无需改动。完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行；没有做部署测试。OAuth/API Key 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.219 Grok 图片编辑 multipart 只按分隔行切片

2026-10-11，按循环只处理 Grok。只读核对 `Grok/AGENTS.md` 推荐的干净 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f` 与 `sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 已提交 media 实现；后者六项未提交 Codex 工作树内容排除。sub2api 使用标准 MIME multipart reader，文本字段不要求 Content-Type。本项只借鉴分隔与字段类型信号，不推断新的 xAI wire 或 media entitlement。

目标 `split_multipart_parts` 原把图片内容中任意 `--boundary` 字节当成分片，随后 `trim_part_data` 会剔除真实图片末尾所有 CR/LF；普通 prompt 字段缺 Content-Type 也被拒绝。内嵌 boundary 字节、尾随换行的 PNG 和无 Content-Type 的 prompt 两条固定反例先红。现只有位于完整分隔行且后缀合法的 boundary 才切片，仅删除分隔行自身的换行，图片载荷原样校验并编码；Content-Type 只对图片必需。缺结束边界显式 400，既有 MIME/签名/数量/不支持字段校验保持。只修本地 Grok 图片编辑入站解析，不改 direct-XAI 出站 endpoint/body 形状、Account/Provider/Share 单绑定、Responses/SSE/WS、remote compaction、GR-N4 版本/header 或 receipt schema。离线字节反例不能证明真实 xAI 接受性；inference/media/remote_compaction 三份真实 receipt、GR-N4 同账号证据及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；下一单类别为 Kiro。

验证收口：两条反例先红后绿，含缺结束边界与既有 MIME/数量测试的 Grok multipart 定向 3/3；完整 Rust 独立串行回归为 library 3447 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Grok 私有 receipt Node 159/159、全量后端 Node audit/smoke、冻结 Grok reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy 与预构建后的本地服务 smoke 均通过；生成的 `docs/provider/coverage.md` 核对无需改动。完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行；没有做部署测试。三项 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.220 Kiro 工具 JSON 错误不得回显上游工具标识

2026-10-11，按循环只处理 Kiro。只读复核 `Kiro/AGENTS.md` 推荐且工作树干净的 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 已提交 `ToolUseEvent` 与 `ToolJsonAccumulator`：`toolUseId`、`name` 和 JSON 分片都来自上游。参考不定义本 Server 多租户下游错误展示策略，本项不推断新的 Kiro/Amazon Q wire。

目标已隔离 `error`/`exception` 帧中的上游诊断，但 `KiroToolJsonError::Invalid/Incomplete` 原把不可信工具 ID 和名称写入错误文本。以伪凭据作工具 ID/名称的无效 JSON、未完结 JSON，在非流式和流式两条路径分别构造固定反例；旧实现先红。现保留 `TOOL_JSON_INVALID` 与 `TOOL_JSON_INCOMPLETE` 分类，对下游仅公开固定说明与本地缓冲字节数，不回显上游标识或解析器详情；有效工具事件仍原样处理，聚合、恢复与内部错误字段不变。只收紧失败展示，不改出站请求、EventStream 终态/EOF、Account/Provider/Share 与 auth-kind×region 绑定、KI-N5 usage shadow、Compact/shared cache disabled 或 receipt schema v1/revision 1。离线恶意字段不能证明厂商真实发送；八份真实 receipt、KI-N5 专项证据及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 Qoder，其推荐 TokenRouter 业务源码仍受 `project-doc` 技能门禁。

验证收口：流式/非流式两种错误的同一固定反例先红后绿；完整 Rust 独立串行回归为 library 3448 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Kiro 私有 receipt Node 492/492、全量后端 audit/smoke Node、冻结 Kiro reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、预构建后的本地服务 smoke 与差分空白检查通过；生成的 `docs/provider/coverage.md` 核对无需改动。完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行；没有做部署测试。八个 auth-kind×region `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，无真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.221 Qoder usage 总数不得小于分项或通过饱和求和伪造

2026-10-11，按循环只处理 Qoder。`Qoder/AGENTS.md` 推荐 TokenRouter，但其 `AGENTS.md` 要求本会话使用未加载的 `project-doc` 技能；读取门禁后未读取业务源码，也未运行源码差分 `--check-sources`。最新业务增量继续为 `unreviewed_skill_gate`。本项只核对目标 Server 现有 Chat usage 合同和冻结自包含 CLI oracle，不推导新的 COSY wire。

目标 `canonical_qoder_usage` 原接受显式 `total_tokens < prompt_tokens + completion_tokens`；缺 total 时用饱和加法把溢出改写为 `u64::MAX`，跨 chunk 合并亦然。原生 wrapper decoder 与非流聚合器对矛盾 total、求和溢出均错误接受；固定反例先红。现两桶求和必须精确可表示，显式 total 不得小于该和，合并后的桶值溢出也失败关闭；合法较大 total 和缺 total 时精确求和保持。Global OAuth、CN OAuth、Global PAT × Claude/Codex/Gemini 的九组 HTTP 回环还确认矛盾 total 返回 502，只向原绑定账号发一次生成请求，不触发 refresh。只修本地计量一致性，不改 COSY 出站请求/签名、Global/CN 站点与 OAuth/PAT rail、Account/Provider/Share 单绑定、唯一终态＋EOF、同账号 401 预算或 receipt schema v2/revision 2。离线异常数值不证明厂商真实用量；Global OAuth、Global PAT、CN OAuth 三份真实 receipt、登录/轮换、权威空目录、受控两段 401、TokenRouter 合规补审与当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 CodeBuddy。

验证收口：计量定向反例旧实现先红、修复后通过；九组 HTTP 回环通过。最终完整 Rust 独立串行回归为 library 3450 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Qoder 私有 receipt Node 281/281、全量后端 Node audit/smoke、自包含 Qoder reference-delta、冻结 CLI oracle、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、预构建后的本地服务 smoke 与差分空白检查通过；生成的 `docs/provider/coverage.md` 已核对无需改动。没有运行会读取 TokenRouter 业务源码的 `--check-sources`；完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行。三条 `RUN_REAL=0` rail 各为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.222 CodeBuddy 流式 usage 必须保持对象形状

2026-10-11，按循环只处理 CodeBuddy。只读核对 `CodeBuddy/AGENTS.md` 推荐的 `cli2api@a6502521e1e509a4257153025c642240c39cd54b` 已提交 WorkBuddy SSE 聚合：参考将上游 usage 作为任意 JSON 承载，不定义目标 Server 的流/非流计量展示边界；参考工作树仅有两个未跟踪文档，均排除。本项依据目标非流聚合器现有“usage 必须是对象”合同收紧本地 decoder，不推断新的厂商 usage wire。

目标流式 decoder 原把显式数字、字符串或数组 usage 原样发往客户端，随后可被 `[DONE]` 与 EOF 记为成功；非流式聚合器则已拒绝这些值。三种非法形状的固定反例在旧实现先红。现流式在规范化之前要求非空 usage 为对象，`null` 视为缺失并移除，合法对象与显式零、CB-N6 cache 字段优先级不变。Intl/CN × Claude/Codex/Gemini × stream/non-stream 的十二组 HTTP 回环均在成功提交前返回本地 502，只向原绑定账号发一次生成请求，不触发 refresh。只修本地结果形状一致性，不改上游 endpoint/header/body、站点/Account/Provider/Share 绑定、唯一 `[DONE]`＋EOF、共享 attempt 预算或 receipt schema v2/revision 2。离线异常帧不证明真实厂商发送；两站真实 receipt、CB-N4 接受性与当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 Antigravity。

验证收口：非法 usage 外层形状的单元反例先红后绿，十二组 HTTP 回环通过；完整 Rust 独立串行回归为 library 3452 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。CodeBuddy 私有 receipt Node 186/186、全量后端 Node audit/smoke、冻结 CodeBuddy reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、预构建后的本地服务 smoke 与差分空白检查通过；生成的 `docs/provider/coverage.md` 核对无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。Intl/CN 两个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入与未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.223 Antigravity replay 工具结果 ID 与名称共同绑定旧调用

2026-10-11，按循环只处理 Antigravity。只读核对 `Antigravity/AGENTS.md` 推荐且工作树干净的 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`：其 `functionResponsesCanRestoreID` 对按 ID 关联的工具结果还核对非空名称；另一推荐 `Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` 只作既有 Gemini 签名保真差分背景。参考的特殊 `unknown` 名称规则不属于目标现有合同，不照搬；不推断新的 Google wire。

目标 `response_matches_calls` 原在结果 ID 命中后忽略名称，非空错误 ID 又可回退到同名旧调用。缓存 `read_file`，续接却给同 ID 的 `write_file` 结果时，旧实现插入带旧签名的 `read_file` 调用；固定反例先红。现非空结果 ID 必须精确命中缓存调用，提供的非空名称也必须匹配；无 ID 的同名关联不变。另覆盖错误 ID／同名反例，以及 `antigravity_oauth`、`agy_oauth` 的 Gemini HTTP 回环：改名结果原样出站，旧签名不注入，只向当前绑定账号发送一次续接请求。只收紧本地 AG-D3 replay 身份关联，不改出站 endpoint/header/body、Account/Provider/Share scope、AG-N6 requestType、终态提交、compaction disabled 或 receipt schema v2/revision 2。离线反例不能证明 Google 实际发送该形状；两条真实 OAuth rail receipt、AG-N6/AG-D3 专项接受性与当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 Claude。

验证收口：单元反例旧实现先红、修复后绿，双 rail Gemini HTTP 回环通过；完整 Rust 独立串行回归为 library 3454 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Antigravity 私有 receipt Node 165/165、全量后端 Node audit/smoke 1909/1909、冻结 reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、预构建后的本地服务 smoke 和差分空白检查通过。完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行；没有做部署测试。`antigravity_oauth`、`agy_oauth` 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.224 Claude SSE 容量上限按完整事件与剩余半帧分别执行

2026-10-11，按循环只处理 Claude。只读复核 `Claude/AGENTS.md` 推荐且干净的 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6` 的 `claude_executor_stream.go::validateClaudeStreamingResponse`：参考验证 SSE `data:` 行的 JSON 与基本生命周期，不定义目标 Server 8 MiB 单事件上限。本项依据目标既有 Anthropic 语义守卫合同修正容量检查，不推断新的厂商 wire。

目标 `AnthropicSseInspector::push_inner` 原在追加整个网络块后只要找到任一完整事件边界就跳过未完成事件的超限预检。固定“同块完整 `message_start` + 超过 8 MiB 的下一条半帧”反例先红：旧实现返回正常 `Lifecycle`，未立即拒绝超限半帧。现先排空并逐条检查完整事件，再对剩余未完成事件执行相同上限；多条各自小于上限、合计超过 8 MiB 的完整事件仍可通过。仅修本地 SSE 容量失败时机，不改变出站 Messages/count_tokens、Account/Provider/Share 绑定、CL-N7/CL-N8、429 scope、终态语义、receipt schema v1/revision 1 或已关闭能力。离线分块不能证明 Anthropic 实际发送该形状；五份 operation 真实 receipt、thread/beta 厂商接受性与当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 Codex。

验证收口：超限半帧单元反例旧实现先红，修复后与多完整事件正例转绿，Anthropic inspector 定向 38/38；完整 Rust 独立串行回归为 library 3456 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Claude 私有 receipt Node 252/252、全量后端 Node audit/smoke 1909/1909、冻结 Claude reference-delta `--check-sources`、离线 wire profile、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、预构建后的本地服务 smoke 与差分空白检查通过。完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行；没有做部署测试。五个 `RUN_REAL=0` operation 各为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入与未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.225 Codex 错误帧优先于后续 incomplete 终态

2026-10-12，按循环只处理 Codex。只读复核 `Codex/AGENTS.md` 推荐且干净的 `CLIProxyAPI@0f96f568e4dbf6f84ad7399a74b78344c5eac7e6`、`codex2api@b1bfe1b4ae591e19c4028f943b784ca65981e192`；前者将 `error` 识别为失败事件。官方 OpenAI Docs 的 Responses streaming 指南区分 `error` 与完成事件，却不定义异常并列序列的优先级；本项沿用目标 Server 已有的错误后 completed 失败和非流聚合合同，不推断厂商新 wire。

目标 `ResponsesSseInspector` 原仅在暂存 `error` 后看到 `response.completed` 时提升错误；若后续是 `response.incomplete`，就把错误降格为普通未完成终态。跨块固定反例先红。现两种后续终态都必须保留先到错误；无前置错误的正常 incomplete 继续报告未完成，非流聚合器原有失败门槛由新增回归锁定。Codex OAuth HTTP 回环证明已提交业务输出后仍以公开 `error` + 合成 `response.failed` 收尾，不发送伪 incomplete 或 `[DONE]`，usage 为 `provider_failed`；容量拒绝码继续按既有策略对客户端映射为 `server_error`，内部失败分类不变。仅修本地普通 Responses HTTP SSE 终态优先级，不改出站 Responses/Images/WS、Account/Provider/Share 单绑定、同账号恢复预算、CX-N13/CX-D3 或 receipt schema。离线冲突帧不证明真实上游会这样发送；`gpt_6_astra`、三个 Image 2.5 exact-model 与 WS prewarm 的五份真实 receipt、厂商接受性及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 Cursor。

验证收口：错误后 incomplete 的流式单元反例旧实现先红、修复后绿，非流聚合回归与 Codex OAuth 跨网络块 HTTP 回环通过；完整 Rust 独立串行回归为 library 3459 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Codex 私有 receipt Node 205/205、全量后端 Node audit/smoke 1909/1909、冻结 Codex reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、预构建后的本地服务 smoke 与差分空白检查通过；生成 coverage 核对同步，无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。五个 `RUN_REAL=0` operation 各为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入与未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.226 Cursor 同 ID Running/parked 仲裁边界复核

2026-10-12，按循环只处理 Cursor。只读复核 `Cursor/AGENTS.md` 推荐的 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 已提交 `cursorSessionManager.ts`：其 `findByToolCallIds` 只找 parked 会话并选首个匹配，不定义本 Server 同作用域重复 ID 的安全仲裁；22 项未提交 Codex 工作树内容继续排除，`CUR-N2=reviewed_no_wire_delta` 保持。目标 `resolve_index_binding` 同时计算 Running 与 parked 存活候选，初看可能因 Running 占位而拒绝唯一可获取的 parked 会话；但调用路径同时处理工具结果和重复续接，Running owner 可能正是重复结果的目标。若按可获取性排除它，会把结果误接到另一个 parked h2 流。故保留生产逻辑，不把可疑点误修成跨会话路由风险。

新增确定性双索引回归：同 scope 的 Running、parked 两个不同 conversation 绑定相同 response/tool-call ID 时都不可解析；Running 关闭并清理索引后，parked 恢复唯一可解析。`docs/provider/cursor.md` 与 `PROTOCOL_EVIDENCE.md` 已写清该保守边界。定向 Rust 通过；完整独立串行 Rust 为 library 3460 passed / 1 ignored，其他目标 124 + 1 + 1 passed；Cursor 私有 Node 95/95、全量后端 Node audit/smoke 1909/1909，冻结 Cursor reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、本地服务 smoke 与差分空白检查通过。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行。OAuth/API Key 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，未发真实请求；离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。两份真实 receipt、厂商接受性与当前未提交工作树的 committed-target observation 仍缺；最终整体 review 未完成，不做 UI 自动化或部署测试。本轮未提交，下一单类别为 Grok。

### 18.227 Grok SSE ping 不得吞掉错误载荷

2026-10-12，按循环只处理 Grok。只读核对 `Grok/AGENTS.md` 推荐且干净的 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f` 以及 `sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 的已提交实现；后者六项未提交 Codex 工作树改动排除。参考证明严格 Responses 客户端需要把厂商计费／保活 ping 规范化，也存在无 `type` 的费用 JSON；但不保证异常 ping 载荷的厂商形状。GR-N4 同账号版本/header 接受性不借此提升或改 wire。

目标 `grok_sse_event_is_ping` 原把任意无 `type` 的 JSON（或 `type=ping`）当作保活，导致 `event: ping` 携带 `{"error":{"message":"upstream failed"}}` 时错误被改写成 `: ping`。单元反例旧实现先红；现在共享 Responses 语义分类先识别错误帧、失败、不完整与成功终态，这些载荷保持原样由主门禁判定。普通无 `type` 的 `{"cost":"0"}` 仍按 ping 兼容。HTTP 回环在已完成搜索和成功终态后接错误 ping，主门禁于响应提交前返回 502，不写搜索能力证据。仅修 Grok OAuth Responses SSE 入站保真，不改出站 endpoint/header/body、HTTP JSON/WS、Account/Provider/Share 固定绑定、同账号恢复预算、remote compaction disabled 或 receipt schema v1/revision 1。离线冲突帧不证明 xAI 实际会这样发送；inference、media、remote_compaction 三份真实 receipt、GR-N4 同账号厂商接受性与当前未提交工作树的 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 Kiro。

验证收口：错误 ping 单元反例旧实现先红、修复后绿，HTTP 回环确认出站前 502 与无搜索证据；完整 Rust 独立串行为 library 3461 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Grok 私有 receipt Node 159/159、全量后端 Node audit/smoke 1909/1909、冻结 Grok reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、预构建后的本地服务 smoke 与差分空白检查通过；生成 coverage 核对无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。三项 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.228 Kiro EventStream 错误诊断隔离上游事件与 header 名

2026-10-12，按循环只处理 Kiro。只读核对 `Kiro/AGENTS.md` 推荐且工作树干净的 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 已提交 `src/kiro/model/events/base.rs`：未知事件类型被归入固定 `Unknown`，但参考不定义本 Server 面向客户端的诊断文本。本轮只采用上游事件名不可信这一边界信号，不推断新 Kiro/Amazon Q EventStream wire。

目标已隔离上游 `error/exception` 和工具 JSON 标识，却在 `KiroToolJsonError::from` 中对 `InvalidEventPayload`、`DuplicateHeader` 直接显示内部错误；前者包含原始 `:event-type` 与解析器文字，后者包含原始 header 名。以伪凭据作事件/header 名的反例旧实现先红。现保持 `KIRO_EVENT_STREAM_INVALID` 分类、内部 `WireError` 原值以及其他结构/CRC/容量诊断，仅对客户端把这两类改成固定说明。真实编码帧的非流转换与流式桥接均验证不回显；合法工具和事件不变。此项只修本地失败展示，不改出站请求、EventStream 帧解码/终态/EOF、Account/Provider/Share 与八种 auth-kind×region 绑定、KI-N5 usage shadow、Compact/shared cache disabled 或 receipt schema v1/revision 1。离线恶意 header 不证明厂商实际发送；八份真实 receipt、KI-N5 独立计量证据与当前未提交工作树的 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一类别为 Qoder。

验证收口：伪凭据诊断单元反例旧实现先红、修复后绿；真实编码帧的流式/非流式回归通过。完整 Rust 独立串行为 library 3463 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Kiro 私有 receipt Node 492/492、全量后端 Node audit/smoke 1909/1909、冻结 Kiro reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、预构建后的本地服务 smoke 与差分空白检查通过；生成 coverage 核对无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。八个 auth-kind×region `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.229 Qoder 工具调用 ID 不透明身份保真

2026-10-12，按循环只处理 Qoder。`Qoder/AGENTS.md` 推荐 TokenRouter；其 `AGENTS.md` 要求先加载当前会话没有的 `project-doc` 技能。未读取推荐仓业务源码，也未运行访问外仓源码的 `--check-sources`；最新参考业务增量继续为 `unreviewed_skill_gate`。本项依据目标 Server 既有工具分片精确 ID 合同和冻结的自包含 CLI oracle，不推断新 COSY wire。

目标 `canonical_qoder_tool_call` 原将上游 `" call-a "` ID 裁剪为 `"call-a"`，而非流聚合器会按同一工具索引精确比较后续 ID，导致两个不同上游身份可能被误合并。保留原 ID 的固定反例在旧实现先红；修复后只用裁剪结果判断 ID 是否全空，非空原值原样输出，首尾空白与无空白 ID 的跨分片冲突被拒绝。工具名称原有裁剪、全空白 ID 缺失、空 placeholder、工具 index、终态及聚合器精确比较均不变。只修本地身份保真，不改 COSY 出站 endpoint/header/body/签名、Global/CN 站点和三 credential rail、Account/Provider/Share 单绑定、共享 attempt/401 预算或 receipt schema v2/revision 2。离线带空白 ID 不证明厂商实际发送；三份真实 rail receipt、登录/轮换、权威空目录、受控两段 401、TokenRouter 合规补审和当前未提交工作树的 committed-target observation 均缺。最终整体 review 未完成，未做 UI 自动化或部署测试；下一单类别为 CodeBuddy。

验证收口：定向反例旧实现先红、修复后通过；完整 Rust 独立串行 library 3464 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Qoder 私有 receipt Node 281/281、冻结 CLI oracle 9/9、自包含 reference-delta、全量后端 Node audit/smoke 1909/1909、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、Clippy `--all-targets -D warnings` 与差分空白检查通过；生成 coverage 无需改动。本地服务 smoke 前两次因脚本默认编译环境与预构建的 `CARGO_INCREMENTAL=0` 不一致、超过 30 秒启动等待而失败；相同环境预构建后重跑通过。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行。Global OAuth、Global PAT、CN OAuth 三个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，无真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内部测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.230 CodeBuddy 缺失 index 时按完整工具 ID 找回

2026-10-12，按循环只处理 CodeBuddy。只读复核 `CodeBuddy/AGENTS.md` 推荐的 `cli2api@6cf7e4ebb8eab4b8bf43902aa3cd963124c4027a`：从上次已审 `a6502521e1e509a4257153025c642240c39cd54b` 到当前 HEAD，`internal/providers/workbuddy/` 没有源码差异；工作树中未跟踪的 `proxy.html`、`proxy.md` 排除。其已提交聚合器按显式 index 合并工具分片，不定义本 Server 的无 index 回退规则。本项依据目标 Server 自己的“首帧 index 可缺、同 ID 精确聚合”合同，不推断新的 WorkBuddy wire。

目标 `CodeBuddyChatSseAggregator` 原保存工具 ID 原值，却在后续分片缺少 index 时先裁剪 ID 再查找。并行工具首帧的 index 0 为 `call-a`、index 1 为 `" call-b "`，第二帧仅有 `" call-b "` 且排在首位时，旧实现找不到原 index 1，按位置误选 index 0，随后错误拒绝“ID 跨分片变化”；固定反例先红。现仅以裁剪结果判定 ID 是否全空，非空 ID 以原值精确查找；显式 index、真正无 ID 的位置回退、跨分片 ID 冲突拒绝和参数拼接保持。该改动只修本地非流工具身份，不改 WorkBuddy 出站 endpoint/header/body、Intl/CN 站点、Account/Provider/Share 单绑定、唯一 `[DONE]`+EOF、同账号恢复预算、receipt schema v2/revision 2 或 CB-N4 disabled。离线空白 ID 不证明厂商真实发送；两站真实 receipt、CN `deepseek-v4.1-flash` 目录/接受性与当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试；下一单类别为 Antigravity。

验证收口：定向反例旧实现先红、修复后通过；完整 Rust 独立串行 library 3465 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。CodeBuddy 私有 receipt Node 186/186、全量后端 Node audit/smoke 1909/1909、冻结 CodeBuddy reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、Clippy `--all-targets -D warnings`、相同构建环境预构建后的本地服务 smoke 和差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行。Intl/CN 两个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内部测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.231 Antigravity 思考 token 的 OpenAI usage 明细保真

2026-10-12，按循环只处理 Antigravity。只读核对 `Antigravity/AGENTS.md` 推荐且干净的 `CLIProxyAPI@091ff27f31285ec4fd1dd5823b44f7f51fb8f48b` 最近已提交的 `ab151f5d`：其 OpenAI Chat 转换把 `thoughtsTokenCount` 加入 completion 总数，并显示 `reasoning_tokens`。`dfe0a0ef` 的无工具流省略 `tool_calls:null` 在目标实际流桥未发现对应问题，不据此改生产代码。另一推荐 `Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` 保留既有签名差分背景。参考只提供计量投影线索，不证明 Google 原始用量口径或新 wire。

目标实际 Gemini→Anthropic→OpenAI 流桥已把候选与思考 token 合并进输出总数，但丢失显式思考明细；Responses `output_tokens_details.reasoning_tokens` 与 Chat `completion_tokens_details.reasoning_tokens` 的固定反例在旧桥先红。目标辅助 Gemini→OpenAI usage 转换则连 completion 总数也只算候选；候选 5／思考 7、仅思考 7 的反例先红。现 OpenAI 目标的流式桥在终态 usage 上附加显式思考明细，通用 Anthropic→OpenAI 转换保留该字段；非流 Antigravity/AGY 双 rail 的 Chat 与 Responses 也保留相同明细。辅助转换的 completion 总数改为候选＋思考，缺字段和显式零仍按既有兼容规则处理。Claude 原生 Messages usage 保持原形，没有增加 OpenAI 专用字段。只修本地计量投影，不改出站 endpoint/header/body、Account/Provider/Share 单绑定、AG-N6 requestType、AG-D3 replay/compaction、终态/EOF 或 receipt schema v2/revision 2。离线计量反例不证明厂商真实用量；双 rail 真实 receipt、AG-N6/AG-D3 专项接受性与当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试；下一单类别为 Claude。

验证收口：辅助转换与实际流式桥的反例先红后绿，Antigravity/AGY × Chat/Responses 非流式回归通过，Claude 原生 usage 形状断言通过。完整 Rust 独立串行 library 3472 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Antigravity 私有 receipt Node 165/165、全量后端 Node audit/smoke 1909/1909、冻结 reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、Clippy `--all-targets -D warnings`、相同构建环境预构建后的本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行。`antigravity_oauth`、`agy_oauth` 两个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内部测试、缺真实输入与未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.232 Claude deferred tool 的默认缓存断点避让

2026-10-12，按循环只处理 Claude。只读复核 `Claude/AGENTS.md` 推荐且工作树干净的 `CLIProxyAPI@091ff27f31285ec4fd1dd5823b44f7f51fb8f48b`：已提交 `claude_executor_cloaking.go::injectToolsCacheControl` 与 `caching_verify_test.go` 明确在默认 tool 断点注入时跳过尾部 `defer_loading`，全部 deferred 则不加 tool 断点。新近的原生 `tool_search`、能力开关、不可用时回退和每请求固定开关实现（`aeec5e97`、`52992659`、`956c3da1`、`29bd0415`、`ce518c9b`）也已与目标 Responses→Claude 路径对照：目标当前将内建搜索映射为兼容式 `tool_search` 函数，尚无原生能力开关、按模型/credential 判定或请求内固定决策。原生路径是独立能力扩展，不能把此轮缓存修复宣称为原生搜索落地；后续应先冻结官方/参考 wire fixture，再设计保守 opt-in、能力拒绝回退、完整流/非流映射和热更新期间请求一致性，真实账号 receipt 前保持关闭。

目标 `normalize_anthropic_cache_control` 原在无 system/既有 tool 断点时给最后一个工具自动加 `cache_control`，即使该工具 `defer_loading=true`。固定反例旧实现先红。现只对默认注入逆序找最后一个非 deferred 工具，并兼容目标已有 beta 判定承认的 `custom.defer_loading=true`；全部 deferred 时不加 tool 断点，最近 user message 的滚动断点照常注入。客户端显式 marker 不受此规则改动；确认 Native CLI 的最小修改路径仍不自动注入。不改 Claude OAuth endpoint/header、Account/Provider/Share 单绑定、CL-N7/CL-N8、模型目录、receipt schema v1/revision 1 或 CCH 的最终签名顺序。离线 fixture 不证明真实 Anthropic 接受性；五份真实 operation receipt、thread/beta/原生工具接受性和当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；下一单类别为 Codex。

验证收口：默认断点反例在旧实现先红，修复后缓存模块 8/8；完整 Rust 独立串行 library 3474 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Claude 私有 receipt Node 独立复跑 252/252，全量后端 Node audit/smoke 1909/1909；首次与 Rust 编译并行的 Claude 专项运行出现 16 项夹具失败，独立复跑和全量复跑均未复现，本轮未把它归因于缓存逻辑。冻结 Claude reference-delta `--check-sources`、离线 wire profile、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、Clippy `--all-targets -D warnings`、相同构建环境预构建后的本地服务 smoke 与差分空白检查通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行。五个 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`，无真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过其内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.233 Codex previous-response 工具身份按原始 ID 与类型配对

2026-10-12，按循环只处理 Codex。只读复核 `Codex/AGENTS.md` 推荐、工作树均干净的 `CLIProxyAPI@091ff27f31285ec4fd1dd5823b44f7f51fb8f48b` 与 `codex2api@30656549b7f5806af1db99ab2212cabe87cb8328`。后者新提交 `c3635bb7`、`7c210fa5` 为原生 WS 工具续链增加上下文快照及连接保留；`responses_ws_context.go::responsesWSContextItemKey` 与 `response_cache.go::responseContextPairType` 以原始 `call_id` 和对应工具类型识别配对。目标已有固定 Share/账号的有界 previous-response 工具缓存与 HTTP/WS 共用展开路径，不引入参考的跨账号 replay、完整对话或连接保留策略；目标 `supports_search_tool` 当前只解析 Codex OAuth manifest，参考新提交 `11f04c20` 的 Claude 原生 route 宣告依赖上一轮仍未开放的原生能力，故本轮不把 Claude 兼容函数桥广告为原生工具搜索。

目标 `sanitize_replayable_tool_item` 和 `replayable_tool_item_key` 原裁剪 `call_id`，使 `" call-a "` 与 `"call-a"` 错误碰撞；`requires_previous_response_tool_context` 也裁剪 ID，且只按 ID 判断当前 tool output 有无配对，`function_call` 可以错误满足同 ID 的 `custom_tool_call_output`。原始 ID 和异类结果两条固定反例分别先红。现在只用裁剪结果排除全空 ID，缓存、注入、判重和缺历史门禁均按原始 ID；结果必须与相同调用类型精确配对。当前 input 中真正完整的一对不额外依赖旧缓存，缺配对且有 `previous_response_id` 时仍按既有 409 fail closed。此项只修本地工具续链身份，不改出站 Responses/Images/WS wire、Account/Provider/Share 固定绑定、同账号恢复预算、CX-N13/CX-D3、WS prewarm disabled 决策或 receipt schema v1/revision 1。离线含空白 ID/异类结果不能证明真实厂商发送；Astra、三个 Image 2.5 与 WS prewarm 五份真实 receipt、厂商接受性及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；下一单类别为 Cursor。

验证收口：两条身份反例先红后绿；previous-response 定向 Rust 17/17，WebSocket 缺历史时 409 回归通过。完整 Rust 独立串行 library 3480 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Codex 私有 receipt Node 205/205、全量后端 Node audit/smoke 1909/1909、冻结 Codex reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、Clippy `--all-targets -D warnings`、相同构建环境预构建后的本地服务 smoke 与差分空白检查通过；生成 coverage 无需改动。构建中发现工作区已有 `ShareUpstreamQuota` 新增可选 `banked_reset`，而 Ollama 投影旧初始化缺字段；只补 `src/state.rs` 一行 `None` 解除编译错误，并机械同步 Phase 0 writer 指纹，不改变该投影业务。完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行。五个 `RUN_REAL=0` operation 均为 `blocked_inputs/live_pending`，无真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过其内置测试、缺真实输入及未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.234 Cursor 会话键计入请求内存预算

2026-10-12，按循环只处理 Cursor。只读复核 `Cursor/AGENTS.md` 推荐的 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 已提交 session manager：以 conversation ID 保存同一 h2 流，默认限制 100 个会话、五分钟空闲 TTL；其 22 项未提交 Codex 工作树内容仍排除。参考未定义目标 Server 的多租户请求内存预算，本项不推断新 Cursor wire，`CUR-N2=reviewed_no_wire_delta` 保持。

目标 `try_build_plan` 在非 Responses 兼容入口也提取客户端 `previous_response_id`；无匹配会话时，`resolve_session_key` 会以该原值构造 conversation key。注册表和 `CursorSession` 各保留一份键字符串，但 `session_retained_bytes` 原未计入两份 scope/conversation ID。4096 字节与短 ID 的同内容会话内存差分反例旧实现先红。现计入两份字符串容量与注册表键固定开销，由现有 request-memory reservation 执行容量拒绝；入口取值、键精确匹配、OAuth/API Key scope、parked 续流、出站 protobuf、Account/Provider/Share 单绑定和 receipt schema v2/revision 2 均不变。离线长 ID 不证明厂商接受性，OAuth/API Key 两份真实 receipt 与当前未提交工作树的 committed-target observation 仍缺；最终整体 review 未完成，不做 UI 自动化或部署测试。验证收口后下一单类别为 Grok。

验证收口：会话键内存差分反例在旧实现先红、修复后绿；非 Responses 客户端 ID 到会话键的入口回归通过。完整 Rust 独立串行为 library 3482 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Cursor 私有 receipt Node 95/95、全量后端 Node audit/smoke、冻结 Cursor reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、Clippy `--all-targets -D warnings`、相同构建环境预构建后的本地服务 smoke 与差分空白检查均通过；生成 coverage 核对无需改动。完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行。OAuth/API Key 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.235 Grok 图片编辑 multipart 头部以最早空行结束

2026-10-12，按循环只处理 Grok。只读复核 `Grok/AGENTS.md` 推荐、工作树干净的 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f`，以及 `sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 已提交 `grok_media.go`：后者使用标准 multipart reader；其六项未提交 Codex 内容继续排除。参考只提供分帧线索，不定义目标 direct-XAI 的 entitlement 或新 wire，GR-N4 同账号版本/header 决策保持待证。

目标图片编辑已支持 LF-only 和 CRLF part 头部，但 `split_part_headers` 原在整个 part 先找 CRLFCRLF，找不到才找 LFLF。LF-only 头部后带 PNG 签名的图片数据内有 CRLFCRLF 时，旧实现会跨越真实头部结束，截坏图片并在出站前错误返回 400。实际图片编辑入口的固定反例先红。现比较两个候选分隔符的位置，选最早空行；图片载荷仍原样通过既有签名、MIME、大小与数量校验。完整 boundary 行、末尾换行、文本字段、未支持字段、出站 JSON、Account/Provider/Share 单绑定、Responses/SSE/WS、remote compaction disabled 和 receipt schema v1/revision 1 都不变。离线图片反例不能证明 xAI 真实接受性；inference、media、remote_compaction 三份真实 receipt、GR-N4 同账号证据和当前未提交工作树的 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一单类别为 Kiro。

验证收口：实际图片编辑入口的 LF-only 头部＋图片内 CRLFCRLF 反例旧实现先红、修复后绿；Grok multipart 定向 4/4。完整 Rust 独立串行为 library 3483 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Grok 私有 receipt Node 与全量后端 Node audit/smoke、冻结 Grok reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、Clippy `--all-targets -D warnings`、同构建环境预构建后的本地服务 smoke 和差分空白检查均通过；生成 coverage 核对无需改动。完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行。inference、media、remote_compaction 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过其内置测试、缺真实输入及未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.236 Kiro 工具顶层组合式 schema 的安全展开

2026-10-12，按循环只处理 Kiro。只读复核 `Kiro/AGENTS.md` 推荐且干净的 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903`：参考将上游 `TOOL_SCHEMA_INVALID`（如顶层 `oneOf`/`allOf`/`anyOf`）视为客户端请求错误，不跨账号重试。目标为兼容 Claude Code 原先会将顶层组合式 schema 展开为首个显式 object 分支，但多对象分支因此静默丢失合法工具参数形状；固定反例旧实现先红。现出站前拒绝多个分支、无显式对象、畸形组合及根级约束冲突，保持恰好一个显式对象分支的兼容展开。该分支中的 Claude Code 内建字段名递归映射，`Read.pages` 禁止规则同步进入分支，避免 schema 与输入不同名或绕过原有兼容门槛。

此项只收紧本地工具请求转换，不改 Kiro/Amazon Q 出站 endpoint、credential/region rail、EventStream、Account/Provider/Share 固定绑定、同账号 401 预算、KI-N5 usage shadow、Compact/shared cache disabled 或 receipt schema v1/revision 1。参考及离线反例都不能证明真实厂商接受性；八份 auth-kind×region 真实 receipt、KI-N5 专项证据和当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮验证收口后下一单类别为 Qoder，其推荐 TokenRouter 业务源码仍受当前会话缺失的 `project-doc` 技能门禁。

验证收口：多对象分支反例旧实现先红，新实现及单一对象字段映射、`Read.pages` 分支拒绝等 Kiro 定向 Rust 100/100；完整 Rust 独立串行为 library 3487 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216`）。Kiro 私有 receipt Node 492/492、全量后端 Node audit/smoke 1909/1909、冻结 Kiro reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、Clippy `--all-targets -D warnings`、本地服务 smoke 和差分空白检查均通过。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行。八个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收按预期阻断，不能计为发布通过。本轮未提交，不追加 committed-target observation。

### 18.237 Qoder 单 chunk 多 choice 不得合并为一条回答

2026-10-12，按循环只处理 Qoder。`Qoder/AGENTS.md` 推荐 TokenRouter，但其 `AGENTS.md` 要求先使用当前会话未加载的 `project-doc` 技能；读取门禁后没有读取业务源码或运行外仓源码差分审计，最新业务增量保持 `unreviewed_skill_gate`。本项只检查目标既有的单 choice index 0 合同和冻结 CLI oracle，不假定新的 COSY wire。目标原来逐个校验 `choices[].index=0`，却允许同一 chunk 带两个 index 0；流式转发会发布两条同身份 delta，非流聚合会把两份内容拼成一条回答。固定反例旧实现先红。现 decoder 规范化与非流聚合均在业务转发前要求一个 chunk 至多一个 choice；空 choices 的 usage-only chunk 和跨 chunk 的正常续接保留。

此项只修本地响应身份，不改 COSY 出站 endpoint/header/body/签名、Global/CN 站点和 OAuth/PAT rail、Account/Provider/Share 固定绑定、唯一终态+EOF、同账号 401 恢复预算或 receipt schema v2/revision 2。Global OAuth、Global PAT、CN OAuth 的三份真实 receipt、登录/轮换、权威空目录、受控两段 401、TokenRouter 合规补审及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮离线验证收口后下一类别为 CodeBuddy。

验证收口：双 choice 固定反例旧实现先红、修复后绿；Global OAuth、CN OAuth、Global PAT × Claude/Codex/Gemini 九组回环均在成功提交前返回 502，只向原绑定账号发一次生成请求且不触发 refresh。Qoder 定向 Rust 99/99。首次完整 Rust 独立串行回归只有既有 `accepted_provider_commit_survives_caller_cancellation` 时序测试失败；该测试单独重跑通过，未修改跨类别代码。随后无其他测试负载的完整复跑为 library 3489 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`RUST_MIN_STACK=16777216`）。Qoder 私有 receipt 与 CLI oracle Node 共 290/290，全量后端 Node audit/smoke 1909/1909，自包含 Qoder reference-delta、冻结 CLI oracle、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、Clippy `--all-targets -D warnings`、本地服务 smoke 与差分空白检查均通过。未运行受 `project-doc` 门禁约束的 TokenRouter 业务源码 `--check-sources`，完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行。三条 `RUN_REAL=0` rail 各为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.238 CodeBuddy 单 chunk 多 choice 不得拼接成一条回答

2026-10-12，按循环只处理 CodeBuddy。只读核对 `CodeBuddy/AGENTS.md` 推荐的 `cli2api@6cf7e4ebb8eab4b8bf43902aa3cd963124c4027a` 已提交 WorkBuddy SSE：非流聚合器只读取首个 choice，流复制器宽松处理全部；从此前已审提交至当前 HEAD，WorkBuddy 业务源码无差异，两个未跟踪文档排除。参考不定义目标 Server 的严格多租户失败合同。本项目流式 sanitizer 与非流聚合器原逐项验证 `index=0`，却允许同一 chunk 带两个 index 0；前者转发两条同身份分支，后者拼成一条回答。固定反例旧实现先红。现两条路径在业务输出前拒绝多 choice；空 choices 的独立 usage 帧、跨 chunk 的单 choice 续接及原有 index 兼容保持。

仅修本地响应身份，不改 WorkBuddy 出站 endpoint/header/body、Intl/CN 站点、Account/Provider/Share 固定绑定、唯一 `[DONE]`+EOF、同账号 401 恢复预算、receipt schema v2/revision 2 或 CB-N4 disabled 决策。两站真实 receipt、CN `deepseek-v4.1-flash` 目录/接受性和未提交工作树 committed-target observation 仍缺；最终整体 review 未完成，不做 UI 自动化或部署测试。本轮验证收口后下一单类别回到 Antigravity。

验证收口：双 choice 单元反例旧实现先红、新实现转绿；Intl/CN × Claude/Codex/Gemini × stream/non-stream 十二组 HTTP 回环均在成功提交前返回 502，只向原绑定账号发一次生成请求且不触发 refresh。CodeBuddy 关键词 Rust 98/98；首次以默认线程栈运行触发既有 CodeBuddy provider-test 栈溢出，按既有验证约定设置 `RUST_MIN_STACK=16777216` 后通过，未修改跨类别测试。完整 Rust 独立串行为 library 3491 passed / 1 ignored，其他目标 124 + 1 + 1 passed。CodeBuddy 私有 receipt Node 186/186、全量后端 Node audit/smoke 1909/1909、冻结 CodeBuddy reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、Clippy `--all-targets -D warnings`、本地服务 smoke 与差分空白检查均通过。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行。Intl/CN 两个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.239 Antigravity 工具名称边界空白的最终出站校验

2026-10-12，按循环只处理 Antigravity。只读核对 `Antigravity/AGENTS.md` 推荐的干净 `CLIProxyAPI@b601f5e7375343343922ccab5e50653bc3450c3b` 已提交工具名映射：参考按原始名称建立 request-local sanitized map，不把裁剪后的名称与原始名称混用；另一推荐 `Antigravity-Manager` 的仓库约定已核对，本项不借用其账号池、UI 或其他运行策略。目标 Server 的最终 wire 规范化却先裁剪声明名做匹配，也裁剪调用/结果名做 ID 关联，再按未裁剪原值改写名称；`" lookup "` 可留在声明中或与调用产生不同 wire 名。声明、调用、结果三类固定反例旧实现先红。现最终出站首步统一拒绝这些字段及 allowedFunctionNames 的首尾空白，再做 ID 关联、名称映射和函数结果邻接；名称内部空格继续按既有规则映射，严格碰撞拒绝保持。实际 Gemini v1internal 清洗入口确认本地 400。

仅收紧本地工具身份，不改 Antigravity/AGY 出站 endpoint/header/body 的其他字段、Account/Provider/Share 单绑定、AG-N6 requestType、AG-D3 replay/compaction、终态与 receipt schema v2/revision 2。双 OAuth rail 的真实 receipt、AG-N6/AG-D3 专项厂商接受性和当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮验证收口后下一类别为 Claude。

验证收口：声明、调用、结果名称边界空白的固定反例先红后绿，实际 Gemini v1internal 清洗入口的 400 回归通过。完整 Rust 独立串行回归为 library 3493 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）；Antigravity 私有 receipt Node 165/165、全量后端 Node audit/smoke 1909/1909 通过。冻结 Antigravity reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、Clippy `--all-targets -D warnings`、同构建环境预构建后的本地服务 smoke 与差分空白检查均通过，生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行。`antigravity_oauth`、`agy_oauth` 两条 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.240 Claude 托管 tool_search 的执行位置栅栏

2026-10-12，按循环只处理 Claude。只读复核 `Claude/AGENTS.md` 推荐、工作树干净的 `CLIProxyAPI@091ff27f31285ec4fd1dd5823b44f7f51fb8f48b`：`isResponsesClientToolSearch` 明确只把 `execution=client` 作为可经 Claude 兼容桥执行的搜索，hosted/server search 无法由 Claude 代执行；参考还在原生能力不可用时剥离搜索并按请求固定开关。目标 `openai_responses_to_anthropic` 原忽略搜索的 `execution`，把显式 hosted 声明当作普通 `tool_search` 函数；固定反例先红。现出站转换前拒绝显式非客户端执行的声明和历史 call/output，缺省 execution 的既有兼容输入及显式 `client` 保持。Claude API Key/OAuth 两类 Provider 的 Codex Responses 实际转换入口确认本地 400。

此项只修 Responses→Anthropic 兼容桥的执行语义，不启用原生 tool-search，不改 Claude OAuth endpoint/header/CCH、Account/Provider/Share 单绑定、其他 Provider 的 Responses→Chat 路径、缓存断点、模型目录或 receipt schema v1/revision 1。原生能力开关、模型/credential 判定、回退、完整流/非流映射及请求内热更新一致性仍按 §18.232 的独立能力计划，真实账号 receipt 前不开放。五份真实 Claude operation receipt、原生工具接受性与当前未提交工作树 committed-target observation 仍缺；最终整体 review 未完成，不做 UI 自动化或部署测试。验证收口后下一类别为 Codex。

验证收口：显式 hosted 声明的固定反例在旧转换上先红，修复后声明、历史 call/output 与实际 Claude API Key/OAuth 入口回归均通过；第一次修复后定向编译因新增测试少传 `gemini_path` 且对无 `Debug` 的成功值调用 `expect_err` 失败，修正测试调用后两项定向通过，未更改生产逻辑以迁就编译。完整 Rust 独立串行回归为 library 3495 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Claude 私有 receipt Node 252/252、全量后端 Node audit/smoke 1909/1909、冻结 Claude reference-delta `--check-sources`、离线 wire profile、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、Clippy `--all-targets -D warnings`、同构建环境预构建后的本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行。五个 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.241 Codex tool_search_output 的 previous-response 配对

2026-10-12，按循环只处理 Codex。只读复核 `Codex/AGENTS.md` 推荐且工作树干净的 `codex2api@30656549b7f5806af1db99ab2212cabe87cb8328` 和 `CLIProxyAPI@091ff27f31285ec4fd1dd5823b44f7f51fb8f48b`。前者 `responseContextPairType` 以调用类型及原始 `call_id` 配对，支持 `tool_search_call_output`；其其他 namespace/preflight 路径也认识 `tool_search_output`，但缓存配对表尚未覆盖该别名，不能照抄作为完成证据。目标自身 Responses 工具转换已产出/消费 `tool_search_output`，previous-response 缓存却只把 `tool_search_call_output` 当成搜索结果。带 `previous_response_id` 的缺历史搜索结果因此绕过发网前 409；固定反例旧实现先红。

现用单一结果→调用类型映射把两种搜索结果均精确配到 `tool_search_call`，只以原始 `call_id` 判断身份；已有完整配对不误报，结果可以进入有界缓存，已有缓存可注入调用，WS 缺缓存按既有 `response_context_unavailable` 返回 409。只修本地续链门禁与缓存识别，不扩大保存范围到完整对话，不改 Codex OAuth Responses/Images/WS 出站 wire、Account/Provider/Share 单绑定、同账号恢复预算、CX-N13/CX-D3、WS prewarm disabled 决策或 receipt schema v1/revision 1。离线别名形状不证明真实上游会发送；Astra、三个 Image 2.5 和 WS prewarm 五份真实 receipt、厂商接受性及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮验证收口后下一类别为 Cursor。

验证收口：`tool_search_output` 缺调用的固定反例在旧实现先红，修复后对应类型/原始 ID 配对、当前轮完整配对、有界缓存注入和 WS 缺历史 409 回归通过。完整 Rust 独立串行回归为 library 3496 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Codex 私有 receipt Node 205/205、全量后端 Node audit/smoke 1909/1909、冻结 Codex reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、Clippy `--all-targets -D warnings`、同构建环境预构建后的本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行。五个 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.242 Cursor 二级续接索引计入请求内存预算

2026-10-12，按循环只处理 Cursor。只读复核 `Cursor/AGENTS.md` 推荐的 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 已提交 `cursorSessionManager.ts`：它以 conversation ID 保存同一 h2 流，保留 pending tool-call 映射，关闭时清理；其 22 项未提交 Codex 工作树内容全部排除。参考不定义本 Server 的多租户二级索引或请求内存预算，本轮只采用会话索引生命周期信号，不推断新的 Cursor wire，`CUR-N2=reviewed_no_wire_delta` 保持。

目标 `response_sessions` 和 `tool_call_sessions` 为每个绑定复制 scoped ID、会话键及候选列表，原 `session_retained_bytes` 却只计主会话键和 pending tool-call map。4 KiB response ID 绑定后预算不增长的固定反例在旧实现先红。现绑定前按二级索引键、候选 Vec 和哈希槽保守预留请求内存；容量不足时在索引写入前拒绝，失败不会留下可续接的半成品索引，关闭或过期随会话释放 reservation。重复绑定可能多计，但不会少计或改变歧义仲裁。流式与非流式 response 入口在失败时关闭会话；工具调用走既有错误终态处理。只修本地资源边界，不改 OAuth/API Key scope、出站 AgentService protobuf、Account/Provider/Share 单绑定、100 会话容量、冷续接 claim 或 receipt schema v2/revision 2。离线容量反例不证明 Cursor 真实接受性，双 rail 真实 receipt 与当前未提交工作树 committed-target observation 仍缺；最终整体 review 未完成，不做 UI 自动化或部署测试。验证收口后下一单类别为 Grok。

验证收口：4 KiB 索引未计费反例旧实现先红，修复后 response/tool-call 两类绑定均计费；两类预算不足均在索引写入前失败且关闭后释放 reservation。新增两项定向 Rust 通过；首次编译仅因新增测试的 `MutexGuard` 借用类型不匹配失败，修正测试借用后生产逻辑未变。完整 Rust 独立串行为 library 3498 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Cursor 私有 receipt Node 95/95、全量后端 Node audit/smoke 1909/1909、冻结 Cursor reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、Clippy `--all-targets -D warnings`、同构建环境预构建后的本地服务 smoke 与差分空白检查通过；生成 coverage 核对无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行。OAuth/API Key 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.243 Grok 图片编辑 multipart 的标准 MIME boundary 解析

2026-10-12，按循环只处理 Grok。只读核对 `Grok/AGENTS.md` 推荐的干净 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f` 已提交 Console media 路径，以及 `sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 已提交 `grok_media.go`：前者接收结构化图片输入，后者使用标准 MIME parser 读取 multipart boundary；后者六项未提交 Codex 工作树内容排除。参考不定义目标 direct-XAI 接受性，GR-N4 同账号版本/header 决策继续 `live_pending_no_wire_change`，不推导新上游 wire。

目标图片编辑入站原按小写字面 `boundary=` 拆 Content-Type；合法的大小写变体 `Multipart/Form-Data; Boundary="..."` 被错误拒绝，而带 boundary 的伪媒体类型 `multipart/form-dataevil` 可能通过。实际转换入口正反例中合法输入在旧实现先红。现复用已有 `multer::parse_boundary` 对媒体类型和参数做标准 MIME 解析，继续保留 boundary 长度/字符限制、分隔行及图片字节保真、最多三图、签名/MIME/大小和不支持字段拒绝。仅修本地入站解析，不改出站 JSON/endpoint、Account/Provider/Share 单绑定、Responses/SSE/WS、remote compaction disabled 或 receipt schema v1/revision 1。离线 MIME 反例不证明 xAI 真实接受性；inference/media/remote_compaction 三份真实 receipt、GR-N4 同账号证据和当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；验证收口后下一类别为 Kiro。

验证收口：合法 MIME 大小写变体固定反例在旧实现先红，修复后与伪媒体类型拒绝、现有图片签名/数量/字节保真等 Grok multipart 定向 5/5 通过。完整 Rust 独立串行为 library 3499 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Grok 私有 receipt Node 159/159、全量后端 Node audit/smoke 1909/1909、冻结 Grok reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、同构建环境预构建后的本地服务 smoke 与差分空白检查均通过；生成 coverage 核对无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行。inference、media、remote_compaction 的 `RUN_REAL=0` 各为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.244 Kiro Claude Code 工具别名冲突不得静默覆盖

2026-10-12，按循环只处理 Kiro。只读核对 `Kiro/AGENTS.md` 推荐且工作树干净的 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 已提交 `src/anthropic/converter.rs`：`Write` 等内建工具输入的别名采用明确的 `take_first` 优先级；参考不定义目标 Server 的双键冲突策略，也不能证明双键输入的真实接受性。目标原逐键重写，`Write` schema 同时声明 `file_path` 与 `path` 时会静默丢失一个 property，并使 `required` 出现两个 `path`；历史工具输入双键还可能因对象顺序而改写参数含义。两条固定反例在旧实现先红。现仅对 Claude Code 内建工具模式，于发网前检查 schema 的属性、必填项、嵌套 items/组合分支和历史 `tool_use.input` 的映射后键冲突，返回本地 400；单别名输入和 Raw 模式不变。

此项仅修本地请求转换，不改 Kiro/Amazon Q endpoint/header/body 的其他部分、EventStream、Account/Provider/Share 与八种 auth-kind×region 单绑定、KI-N5 usage shadow、Compact/shared cache disabled 或 receipt schema v1/revision 1。离线双键测试不证明厂商实际发送该形状；八份真实 receipt、KI-N5 独立计量证据及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮验证收口后下一单类别为 Qoder。

验证收口：schema 和历史输入双键反例在旧实现先红，修复后定向 3/3 通过；新增单别名正例 1/1 通过。完整 Rust 独立串行为 library 3502 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Kiro 私有离线 receipt Node、全量后端 Node audit/smoke、冻结 Kiro reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、同构建环境预构建后的本地服务 smoke 与差分空白检查均通过；生成 coverage 核对无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。八个 auth-kind×region `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.245 Qoder 显式非字符串语义文本不得被吞掉

2026-10-12，按循环只处理 Qoder。`Qoder/AGENTS.md` 推荐 TokenRouter，但其 `AGENTS.md` 要求先使用本会话不可用的 `project-doc` 技能；读取门禁后未读取业务源码，也未运行访问该仓源码的差分审计，最新增量继续 `unreviewed_skill_gate`。本项仅审目标 Server 的 Chat/内容块文本合同和冻结的自包含 CLI oracle，不推断新 COSY wire。目标 decoder 原把显式非字符串的 reasoning 别名、`content_block_delta.data.text` 和 `type=text` 内容块 `text` 当成缺失，随后可由成功终态洗成空回答；固定反例在旧实现先红。现这些字段只接受缺失、null 或字符串，三个 reasoning 别名即使被首选字段遮住也逐一验证；其他显式类型在转发前返回本地 502 并锁存失败。合法字符串和 null 的兼容形状保持。Global OAuth、CN OAuth、Global PAT × Claude/Codex/Gemini × 流/非流十八组回环均确认只向原绑定账号发一次生成请求、不触发 refresh。

此项仅修本地响应语义，不改 COSY endpoint/header/body/签名、Global/CN 站点和 OAuth/PAT rail、Account/Provider/Share 单绑定、唯一终态+EOF、共享 attempt/401 预算或 receipt schema v2/revision 2。离线畸形文本不证明厂商实际发送；Global OAuth、Global PAT、CN OAuth 三份真实 receipt、登录/轮换、权威空目录、受控两段 401、TokenRouter 合规补审及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮验证收口后下一单类别为 CodeBuddy。

验证收口：显式非字符串 reasoning 反例在旧 decoder 上先红，修复后 reasoning 三别名、内容块文本、`content_block_delta` 文本五类拒绝及 null/字符串正例通过；十八组三 rail × 三 Surface × 流/非流 HTTP 回环均在成功提交前返回 502，只向原绑定账号发一次生成请求且不触发 refresh。完整 Rust 独立串行为 library 3504 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Qoder 私有 receipt 与 CLI oracle Node 290/290、全量后端 Node audit/smoke 1909/1909、自包含 Qoder reference-delta、冻结 CLI oracle、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、Clippy `--all-targets -D warnings`、同构建环境预构建后的本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。未运行受 `project-doc` 门禁约束的 TokenRouter 业务源码 `--check-sources`，完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。Global OAuth、Global PAT、CN OAuth 的 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.246 CodeBuddy 空格文本分片不得被当成空心跳

2026-10-12，按循环只处理 CodeBuddy。只读核对 `CodeBuddy/AGENTS.md` 推荐的 `cli2api@6cf7e4ebb8eab4b8bf43902aa3cd963124c4027a` 已提交 WorkBuddy `sse.go::sanitizeDelta/dropEmptyString`：只移除恰好 `""` 的稠密文本字段，保留 `" "`；推荐仓未跟踪 `proxy.html`、`proxy.md` 排除。目标 sanitizer 原对 `content`、`reasoning_content`、`reasoning` 和 `refusal` 调用会裁剪字符串的 `semantic_empty`，独立空格分片被吞，`"left" + " " + "right"` 可能变成 `"leftright"`。decoder→非流聚合的固定反例在旧实现先红。现这些文本字段只删除 null 或真正的空字符串，原样保留空格；显式非字符串值在流式转发前本地拒绝，与非流聚合器的字符串边界一致。Intl/CN × Claude/Codex/Gemini × 流/非流十二组回环确认空格片段到达下游，只向原绑定账号发送一次生成请求且不触发 refresh。

此项仅修本地响应文本保真，不改 WorkBuddy endpoint/header/body、Intl/CN 站点、Account/Provider/Share 单绑定、唯一 `[DONE]`+EOF、同账号恢复预算、receipt schema v2/revision 2 或 CB-N4 disabled。离线空格帧不证明厂商实际发送；Intl/CN 两份真实 receipt、CN `deepseek-v4.1-flash` 目录/接受性与当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮验证收口后下一单类别为 Antigravity。

验证收口：空格独立分片的 decoder→非流聚合反例在旧实现先红，修复后内容与 reasoning 精确拼接、四类显式非字符串文本拒绝通过；新增 Intl/CN × Claude/Codex/Gemini × 流/非流十二组 HTTP 回环证明空格到达下游，且仅向原绑定账号发一次生成请求、不触发 refresh。首次测试编译因新增测试误用不存在的 `push/finish` 便捷方法失败，改用现有 `push_classified/finish_classified` 后生产反例才正式先红。完整 Rust 独立串行为 library 3507 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。CodeBuddy 私有 receipt Node 186/186、全量后端 Node audit/smoke 1909/1909、冻结 CodeBuddy reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、同构建环境预构建后的本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。Intl/CN 的 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.247 Antigravity Gemini 末尾纯 thought 历史 turn 清理

2026-10-12，按循环只处理 Antigravity。只读核对 `Antigravity/AGENTS.md` 推荐且工作树干净的 `CLIProxyAPI@091ff27f31285ec4fd1dd5823b44f7f51fb8f48b` 与 `Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b`。前者新增 `a2718314` 在 Gemini 目标删除末尾纯 thought 的 model turn，以规避只追加空 user turn 仍被拒绝的历史；另一个 `15d2148b` 针对 model-role 嵌套媒体工具结果，目标转换通常使用 user-role，未据此强行迁移。参考不证明 Google 对目标请求的实际接受性。

目标 Codex Responses 的有效签名 reasoning 项，经 Responses→Anthropic→Gemini 的真实转换链，可成为末尾只有 thought part 的 `role=model` turn；首次 Antigravity 出站与 replay 规范化原都未清理。固定全链路反例在旧实现先红，显示最终 v1internal envelope 保留该尾部。现仅当最终模型明确为 Gemini 时，在最终 wire 边界连续删除这样的尾部 turn，并至少保留一个 turn；正文、函数调用、媒体、未知 part 字段、Claude 目标及无模型请求保留。首次封装和 replay envelope 共用幂等处理，不用合成空 user turn 掩盖错误。仅修本地历史边界，不改 endpoint/header、AG-N6 requestType、AG-D3 replay/compaction、Account/Provider/Share 单绑定或 receipt schema v2/revision 2。离线反例不等于厂商真实接受；双 OAuth rail 真实 receipt、AG-N6/AG-D3 接受性和当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮收口后下一单类别为 Claude。

验证收口：真实 Responses→Gemini→v1internal 反例旧实现先红、修复后通过；wire 回归覆盖连续尾部、幂等、至少保留一 turn、正文/工具/媒体保护、外层最终模型优先于内层客户端模型及 raw body 不提前清理。第一版正例断言误把既有工具 ID 规范化视为本项改动，修正为检查 turn/part 保留后通过。完整 Rust 独立串行为 library 3509 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Antigravity 私有 Node 165/165、全量后端 Node audit/smoke 1909/1909、冻结 Antigravity reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、本地服务 smoke 与差分空白检查通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行。两条 `RUN_REAL=0` rail 各为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.248 Claude 无效缓存标记不得挤掉有效断点

2026-10-12，按循环只处理 Claude。只读复核 `Claude/AGENTS.md` 推荐且工作树干净的 `CLIProxyAPI@091ff27f31285ec4fd1dd5823b44f7f51fb8f48b` 已提交 `be8c35f2`：`isValidClaudeCacheControl` 只将 `type=ephemeral` 的对象纳入缓存断点决策，null、非对象与其他 type 不占四项限额，也不改变 TTL 顺序或阻止默认注入。参考并未证明厂商接受任意无效缓存字段；目标 Native CLI 原始输入也不因本项被静默删除。

目标 `collect_cache_paths` 原只检查字段是否存在，null/布尔/其他 type 会挤占四断点预算，并让其后有效的 `ttl=1h` 被误降级；最近 user 块上的 null 还会阻止默认滚动断点注入。固定反例在旧实现先红。现只把 `type=ephemeral` 对象当成策略断点，无效字段不参与计数、TTL 和默认 system/tool/message 注入判定；默认注入可覆盖命中的无效字段，其他原始字段保留给上游判断。仅修 Claude OAuth 本地缓存策略，不改 endpoint/header/CCH、Account/Provider/Share 单绑定、CL-N7/CL-N8、模型目录或 receipt schema v1/revision 1。离线反例不证明真实 Anthropic 接受性；五份真实 operation receipt、thread/beta 厂商接受性及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮收口后下一单类别为 Codex。

验证收口：两条固定反例旧实现先红，修复后默认 system/tool/message 注入、四项限额和 TTL 顺序均通过。第一次修复后的 TTL 测试仍失败，查明夹具中一个真实五分钟工具断点按工具→系统顺序本就应降级后续一小时断点；将该工具断点改为一小时后验证目标边界，生产逻辑未为错误断言改动。完整 Rust 独立串行为 library 3511 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Claude 私有 receipt Node 与全量后端 Node audit/smoke 均通过；冻结 Claude reference-delta `--check-sources`、离线 wire profile、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、预构建后的本地服务 smoke 与差分空白检查通过；生成 coverage 无需改动。第一次本地 smoke 因 `cargo run` 重编译超过脚本约 30 秒的健康等待窗口而超时，同版本预构建后复跑通过。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行。五个 `RUN_REAL=0` operation 均为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.249 Codex OAuth Chat 工具调用 ID 长度上限与配对

2026-10-12，按循环只处理 Codex。只读核对 `Codex/AGENTS.md` 推荐且工作树干净的 `CLIProxyAPI@091ff27f31285ec4fd1dd5823b44f7f51fb8f48b` 与 `codex2api@3065654914f5806af1db99ab2212cabe87cb8328`。前者 `b0debb35` 明确把 Chat 兼容转换里超过 64 字节的工具 `call_id` 缩短为前缀加 SHA-256 短摘要，冲突时重试并保留原 ID 到结果的关联；后者的原生 WS 续链接口按调用 ID 配对，但本轮未找到其对 Chat 64 字节边界的同等处理，不把它当作证明。参考不证明当前厂商账号必然接受缩短形状。

目标 Codex OAuth 的 Chat→Responses 入口原把显式过长 `tool_calls[].id` 与相应工具结果 ID 原样发往上游；实际适配器固定反例旧实现先红。现在仅在 Codex OAuth Chat 兼容入口复制原请求后，用请求内映射对过长 ID 作 UTF-8 安全前缀加 64-bit SHA-256 摘要的确定性缩短，并先预留原有短 ID、对冲突换摘要；工具调用及结果使用同一新 ID，长度不超过 64 字节。多字节与短 ID 冲突回归证明重复转换结果确定，普通 Chat→Responses 和原生 Responses 输入不变。只修本地出站兼容转换，不改 Images/WS、Account/Provider/Share 单绑定、previous-response 上下文门禁、CX-N13/CX-D3、WS prewarm disabled 或 receipt schema v1/revision 1。离线反例不证明真实 OpenAI 上游接受性；Astra、三个 Image 2.5 与 WS prewarm 五份真实 receipt、厂商接受性及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮收口后下一单类别为 Cursor。

验证收口：Codex OAuth 实际适配器的超长工具 ID 反例在旧实现先红，新实现同一历史调用/结果精确配对且各自不超过 64 字节；多字节、冲突短 ID、重复转换确定性及普通非 OAuth 桥保真回归通过。完整 Rust 独立串行为 library 3513 passed / 1 ignored，其他目标 124 + 1 + 1 passed（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Codex 私有 receipt Node 205/205、全量后端 Node audit/smoke 1909/1909、冻结 Codex reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、同版本预构建后的本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行。五个 `RUN_REAL=0` operation 均为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.250 Cursor 显式图片不得静默退化为纯文本

2026-10-13，按循环只处理 Cursor。只读复核 `Cursor/AGENTS.md` 推荐的 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 已提交 `open-sse/utils/cursorImages.ts`：不合法的显式图像来源抛出脱敏错误，远程图像另设 URL/地址、大小和格式限制；其未提交 Codex 工作树内容不作证据。参考不证明 Cursor 厂商接受任意具体错误文案，也不提供目标项目的大图压缩实现。

目标 `request_builder` 原在 OpenAI Chat、Responses 和 Gemini 的非法 URL、Anthropic/Gemini 的无效内联 base64 上把图像直接丢弃，仍将文字请求送入 Cursor。四协议固定反例的第一例在旧实现先红；现于请求分解前检查显式图片能否被本地提取，缺字段、无效来源及会被忽略的位置固定、脱敏地拒绝。正常 HTTP(S)、data URI 与内联图像仍进入既有加载器，由其执行内容签名、大小、远程 SSRF 与重定向检查。仅修本地“明确给图不能暗中丢图”的边界，不改每图 1 MiB 限额、不声称实现大图压缩，也不改 Cursor AgentService protobuf、OAuth/API Key rail、Account/Provider/Share 单绑定、模型目录、会话续接或 receipt schema v2/revision 2。离线反例不是两条真实账号 rail 的接受性证明；OAuth/API Key 真实 receipt 和当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮收口后下一单类别为 Grok。

验证收口：四协议的无效图片 URL、无效 base64、缺来源和会被忽略的位置，以及合法 HTTP(S)/data URI/内联输入的两组定向测试通过；首个旧实现反例已先红。完整 Rust 独立串行为 library 3515 passed / 1 ignored，API 合同 124/124，另两目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）；Cursor 私有 Node 95/95、全量后端 Node audit/smoke 1909/1909、冻结 Cursor reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy 和差分空白检查通过，生成 coverage 无需改动。首次本地 smoke 在不同于预构建的 Cargo 增量环境下未赶上健康等待窗口；使用同一环境复跑通过，未把首轮超时归因为代码缺陷或证明其唯一成因。完整 `scripts/static-checks.sh` 会运行 Web UI 测试，按禁令未运行。OAuth/API Key 两条 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.251 Grok 图片编辑 multipart 字段名不能被伪装

2026-10-13，按循环只处理 Grok。只读核对 `Grok/AGENTS.md` 首选且工作树干净的 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f` 图片路径，以及次选 `sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 已提交 `backend/internal/service/grok_media.go`：后者用标准 multipart reader 的 `FormName()` 读取字段名；六项未提交 Codex 工作树内容全部排除。参考不证明 direct-XAI 的新 wire 或当前厂商账号接受性。

目标 `multipart_disposition_param` 原按每个分号切开，且不检查 disposition 类型。实际图片编辑入口中 `attachment; name="image"` 被当成有效图片，固定反例旧实现先红；`form-data; name="image;ignored"` 也可能截成 `image`，重复 `name` 存在歧义，合法 quoted-pair 转义反而漏识别。现按引号外分号分段，仅承认 `form-data`，解码引号内转义，重复目标 `name` 与不完整参数不再形成有效字段。图片内容、boundary、MIME/签名/大小/数量限制和出站 JSON 不变；不改 Account/Provider/Share 单绑定、Responses HTTP/SSE/WS、GR-N4 版本/header、remote compaction disabled 或 receipt schema v1/revision 1。离线 multipart 反例不证明 xAI 实际接受性；inference/media/remote_compaction 三份真实 receipt、GR-N4 同账号证据和当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮收口后下一单类别为 Kiro。

验证收口：实际图片编辑入口的 `attachment` 伪字段反例在旧实现先红，修复后连同引号内分号、重复 `name` 和合法转义字段名回归通过；multipart 图片编辑专项 6/6。完整 Rust 独立串行回归为 library 3516 passed / 1 ignored，API 合同 124/124，其他两目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Grok 三 operation 私有 Node 159/159、全量后端 Node audit/smoke 1909/1909、冻结 Grok reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、预构建后的本地服务 smoke 和差分空白检查通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行。三项 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收返回预期 `blocked_inputs`，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.252 Kiro 预处理过的图片不得在请求构造时消失

2026-10-13，按循环只处理 Kiro。只读复核 `Kiro/AGENTS.md` 推荐、工作树干净的 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903`：其 `src/image_resize.rs` 明确以不丢图片为处理原则，Kiro 模型请求在 `src/kiro/model/requests/conversation.rs` 将图片承载于 user message 的 `images`；参考未证明 system 或 assistant 图片有原生承载能力，也不授权猜测新的上游 wire。

目标 `prepare_anthropic_images_with_memory` 原遍历并处理 system、assistant 及对象型内容中的显式图片，但后续请求构造只搬运 user 内容数组直系 image 与其中 tool_result 内容数组直系 image。实际 `prepare_kiro_request` 的 system 图片反例在旧实现先红：出站 user `images=[]` 却成功返回。现图片预处理前核对位置，无法进入 Kiro wire 的图片固定、脱敏地 400 拒绝；正常 user 与 tool_result 图片继续原路径。图片数据、尺寸、格式、去重和内存预算规则不变；不改 Kiro/Amazon Q endpoint/header、EventStream、Account/Provider/Share 与八种 auth-kind×region 单绑定、KI-N5 usage shadow、Compact/shared cache disabled 或 receipt schema v1/revision 1。离线反例不证明真实厂商接受性；八份真实 receipt、KI-N5 独立计量证据和当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮收口后下一单类别为 Qoder，其推荐参考的技能门禁仍需另行遵守。

验证收口：实际请求构造的 system 图片反例在旧实现先红；修复后 system、assistant、对象型 user 与对象型 tool_result 图片拒绝测试，连同 user/tool_result 数组直系图片正例通过，定向 4/4。完整 Rust 独立串行为 library 3518 passed / 1 ignored，API 合同 124/124，其他两目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）；Kiro 私有 receipt Node 与全量后端 Node audit/smoke 1909/1909、冻结 Kiro reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、预构建后的本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行。八个 auth-kind×region `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.253 Qoder 工具调用兼容别名不得静默改写身份

2026-10-13，按循环只处理 Qoder。`Qoder/AGENTS.md` 推荐 TokenRouter；其 `AGENTS.md` 要求先使用本会话未加载的 `project-doc` 技能。读取门禁后没有读取推荐仓业务源码或运行其 `--check-sources`，最新参考业务增量继续保持 `unreviewed_skill_gate`。本项只依据目标 Server 的工具分片身份合同、冻结自包含 CLI oracle 和本地回环，不推断新 COSY wire。

目标把 `id`、`tool_call_id`、`call_id` 和 `function.name`、`name`、`tool_name` 分别当作同一工具 ID/名称的别名，却只采用首个非空值。`id=call-a`、`call_id=call-b` 的固定反例在旧实现先红，错误地向下游输出 `call-a`。现并存的非空别名必须一致，显式非字符串/null 值也不能被回退掩盖；冲突在转发前固定、脱敏地返回本地 502。相同别名、单一别名及工具 ID 的原始空白保留；不改 COSY endpoint/header/body、Global/CN 站点、OAuth/PAT rail、Account/Provider/Share 单绑定、唯一终态+EOF、共享 attempt/401 预算或 receipt schema v2/revision 2。离线别名冲突不能证明厂商真实发送；三条 rail 真实 receipt、登录/轮换、权威空目录、受控两段 401、TokenRouter 合规补审及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮验证收口后下一单类别为 CodeBuddy。

验证收口：冲突 ID 首例在旧实现先红，修复后连同冲突工具名、非法 ID 类型及相同别名/原始空白正例通过；Global OAuth、CN OAuth、Global PAT × Claude/Codex/Gemini 九组 HTTP 回环均在响应提交前返回 502，仅向原绑定账号发一次生成请求且不触发 refresh。Qoder 定向 Rust 86/86；完整 Rust 独立串行为 library 3520 passed / 1 ignored，API 合同 124/124，其他两目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Qoder 私有 receipt 与 CLI oracle Node 290/290、全量后端 Node audit/smoke 1909/1909、自包含 Qoder reference-delta、冻结 CLI oracle、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、预构建后的本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。没有运行受 `project-doc` 门禁约束的 TokenRouter 业务源码 `--check-sources`，完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行。三条 `RUN_REAL=0` rail 各为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.254 CodeBuddy 显式非数组工具分片不得在流式清洗时消失

2026-10-13，按循环只处理 CodeBuddy。只读核对 `CodeBuddy/AGENTS.md` 推荐且业务工作树干净的 `cli2api@6cf7e4ebb8eab4b8bf43902aa3cd963124c4027a` 已提交 WorkBuddy SSE：非流聚合按工具数组读取，流式清洗可删除空占位。参考的宽松错误处理不定义本 Server 的成功门槛；未跟踪的 `proxy.html`、`proxy.md` 全部排除。

目标非流聚合器已拒绝非数组 `tool_calls`，流式清洗器却只在字段是数组时校验；显式空字符串会被删除，随后 `finish_reason=tool_calls` 可被正常转发。实际解码入口固定反例在旧实现先红。现显式字段只允许数组或 `null`，其余类型在响应业务转发前固定、脱敏地 502 拒绝；空占位、合法工具分片和无 index 的既有兼容不变。此项不改 CodeBuddy 出站 endpoint/header/body、Intl/CN 站点、Account/Provider/Share 单绑定、唯一 `[DONE]`+EOF、同账号 401 预算或 receipt schema v2/revision 2。离线形状不能证明厂商真实发送；两站真实 receipt、CN 精确模型能力证据与当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮验证收口后下一单类别为 Antigravity。

验证收口：实际流式解码的空字符串 `tool_calls` 反例旧实现先红；修复后空字符串、对象、数字、布尔值拒绝及 `null` 占位正例通过。Intl/CN × Claude/Codex/Gemini × 流/非流十二组 HTTP 回环均在成功提交前返回 502，仅向原绑定账号发一次生成请求且不触发 refresh。CodeBuddy 定向 Rust 53/53；完整 Rust 独立串行为 library 3522 passed / 1 ignored，API 合同 124/124，其他两目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。CodeBuddy 私有 receipt Node 186/186、全量后端 Node audit/smoke 1909/1909、冻结 CodeBuddy reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy、预构建后的本地服务 smoke 与差分空白检查通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行。Intl/CN 两个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.255 Antigravity 显式非字符串工具 ID 不得被自动生成或配对掩盖

2026-10-13，按循环只处理 Antigravity。只读核对 `Antigravity/AGENTS.md` 推荐的 `CLIProxyAPI@bf9341629ef2300ac9d846a2e80fe2756f63a671` 与 `Antigravity-Manager@601f5e7375343343922ccab5e50653bc3450c3b` 已提交工具回放实现：工具调用/结果用字符串 ID 追踪；缺失 ID 可由各自局部规则处理。参考并不证明厂商接受显式数字/null ID，也不授权放宽本 Server 的最终出站身份边界。

目标在 `normalize_tool_call_ids` 中将显式非字符串 `functionCall.id` 当作缺失并生成 `tool_call_0`，也可把非字符串 `functionResponse.id` 当缺失后按唯一工具名配对；数字调用 ID 的固定反例在旧实现先红。现最终 wire 规范化前同时核对 camelCase/snake_case 工具调用和结果，显式 ID 必须是字符串，错误类型固定、脱敏地本地 400 拒绝；真正缺失 ID 的原兼容生成与配对保持。仅修本地出站身份，不改 Antigravity/AGY endpoint/header/body 其他字段、模型/requestType、签名 replay、Account/Provider/Share 单绑定、同账号恢复或 receipt schema v2。离线类型反例不能证明厂商真实发送；双 rail 真实 receipt、AG-N6、compaction 与当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮收口后下一单类别为 Claude。

验证收口：显式数字调用 ID 的固定反例先红后绿；数字结果 ID、孤立结果的 `null` ID、snake_case 布尔 ID 均拒绝，真正缺失 ID 的配对仍通过。Antigravity 定向 Rust 97/97；完整 Rust 独立串行回归为 library 3523 passed / 1 ignored，API 合同 124/124，其他两目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Antigravity 私有 Node 165/165、全量后端 Node audit/smoke 1909/1909、冻结 Antigravity reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、同构建环境预构建后的本地服务 smoke 与差分空白检查通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。`antigravity_oauth`、`agy_oauth` 两条 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.256 Claude redacted thinking 不透明内容块不得被误判为普通思考

2026-10-13，按循环只处理 Claude。只读核对 `Claude/AGENTS.md` 推荐且业务工作树干净的 `CLIProxyAPI@bf9341629ef2300ac9d846a2e80fe2756f63a671` 已提交 Responses 转换 fixture：`redacted_thinking` 由带非空字符串 `data` 的独立 `content_block_start` 表示，直接 `content_block_stop`，不接受普通 thinking 文本增量。参考的宽松 executor 完成检查不定义目标 Server 的严格成功边界；此形状仍需真实 Anthropic 接受性验收。

目标 SSE 检查器原将 redacted 和普通 thinking 混为同一类别，缺失、空值或非字符串 `data` 可进入正常成功流，`thinking_delta` 也可附着其上；非流式 Messages JSON 同样会接纳缺 `data` 的 redacted 块。两条固定反例在旧实现先红。现将 redacted 作为独立块类别，要求非空字符串 opaque `data`，拒绝后续 delta；有效数据不解析、不改写、不记录，未知未来块仍按原兼容策略处理。仅修 Claude 入站响应完整性，不改出站 Messages/count_tokens、CL-N7/CL-N8、Account/Provider/Share 单绑定、模型目录或 receipt schema v1/revision 1。离线反例不能证明厂商真实发送；五项真实 operation receipt、thread/beta 接受性和当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮验证收口后下一类别为 Codex。

验证收口：SSE/JSON 两条反例旧实现均先红，修复后缺失、`null`、数字、空字符串 `data` 与 redacted 后的 thinking delta 均拒绝；有效不透明块和原有未知未来块保持通过。Claude HTTP 非流入口对缺 `data` 返回 502。完整 Rust 独立串行回归为 library 3525 passed / 1 ignored，API 合同 124/124，其他两目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Claude 私有 receipt Node 252/252、全量后端 Node audit/smoke 1909/1909、冻结 Claude reference-delta `--check-sources`、离线 wire profile、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、同构建环境预构建后的本地服务 smoke 与差分空白检查通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。五个 `RUN_REAL=0` operation 各为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入与未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.257 Codex WebSocket 已完成响应的迟到中断不得污染下一轮

2026-10-13，按循环只处理 Codex。只读复核 `Codex/AGENTS.md` 推荐且工作树干净的 `CLIProxyAPI@bf9341629ef2300ac9d846a2e80fe2756f63a671` 与 `codex2api@84a969d8eede5d1d9bb4ceb25d97012f3e34d233`。前者 `6331b38b` 支持原始 `response.interrupt` 控制帧，`d318bcc3` 修复完成后的迟到中断污染下一轮；后者最新定价数据库锁提交不作为中断协议依据。参考不证明目标私有 OAuth entitlement，也不要求复制其 HTTP 本地取消接口。

目标保留的上游 WebSocket 原会收到已完成响应的迟到中断，本地真实回环旧实现先红。现只对本桥接、同一物理上游连接已观测终态的响应 ID 作有界记录并幂等忽略；未知空闲中断返回脱敏本地错误，活动中断保留原始帧及扩展字段，写入待完成时也走有界队列。终态记录最多 32 项、单 ID 最多 512 字节，连接变化隔离。仅修 Codex WS 控制帧生命周期，不改出站 `response.create`、Images、Account/Provider/Share 单绑定、同账号恢复预算、WS prewarm disabled 或 receipt schema v1/revision 1。HTTP fallback 期间仍不支持从 WS 数据帧触发本地 HTTP 取消；未观测终态或记录已淘汰时也不承诺幂等。五份真实 operation receipt 与当前工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮验证收口后下一类别为 Cursor。

验证收口：迟到中断真实 WebSocket 回环旧实现先红，修复后连续两轮无上游污染；活动中断回环保留原始控制帧，ID 类型、终态记录容量/连接隔离和 pending-write 控制队列单测通过。冻结 Codex reference-delta 首次因旧 steering 测试锚点被改名而失败，将新增中断断言拆为独立测试、保留原锚点后通过，没有放宽审计。完整 Rust 独立串行为 library 3529 passed / 1 ignored、API 合同 124/124、其他两目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）；Codex 私有 Node 212/212、全量后端 Node audit/smoke 1909/1909、Codex reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、同构建环境预构建后的本地服务 smoke 与差分空白检查通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。五个 `RUN_REAL=0` operation 均为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入与未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.258 Cursor 大图必须先安全缩放再适配 1 MiB wire

2026-10-13，按循环只处理 Cursor。只读核对 `Cursor/AGENTS.md` 推荐的 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 已提交 `open-sse/utils/cursorImages.ts`：单图可先读取到 16 MiB，再经尺寸/像素防炸弹、JPEG 质量和边长阶梯处理到不超过 1 MiB，默认/高细节有不同软目标；最多 12 图。其未提交 Codex 工作树改动不作证据。参考不证明本 Server OAuth/API Key 的真实账号接受性。

目标原在 Cursor 图片 loader 上把 1 MiB wire 限额当入口上限，约 3 MiB 的真实有效 PNG 在旧实现固定反例先红。现分离入口和最终 wire 上限，保留既有签名、MIME、远程 SSRF 与重定向核验，新增解码前最长边/总像素门槛、阻塞线程 JPEG 质量/边长处理、请求内存预留以及 Chat/Responses `detail=high/original` 质量目标；输出仍不得超过 1 MiB，过大、损坏或不支持的图片固定脱敏地失败，不降为纯文本。仅改 Cursor AgentService 的图片准备，不改 protobuf 字段、Account/Provider/Share 单绑定、OAuth/API Key 选择、模型目录、会话续接、同账号恢复、CUR-N1 两条私有 receipt 门禁或 schema v2/revision 2。真实 receipt 与当前未提交工作树 committed-target observation 仍缺；最终整体 review 未完成，不做 UI 自动化或部署测试。本轮验证收口后下一类别为 Grok。

验证收口：有效约 3 MiB PNG 在旧 loader 先因 1 MiB 入口限额红灯，新路径成功产出 JPEG 并保持最终 1 MiB 上限；默认和高细节软目标、尺寸/像素炸弹、损坏图片、请求内存耗尽及 12 图前置门槛有定向测试。首次新增高细节参数后的编译仅因两处旧测试调用少传参数失败，补齐后 Cursor 模块 Rust 273/273 通过。完整 Rust 独立串行为 library 3535 passed / 1 ignored、API 合同 124/124、其他两目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）；Cursor 私有 Node 95/95、全量后端 Node audit/smoke 1909/1909、冻结 Cursor reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、同构建环境预构建后的本地服务 smoke 和差分空白检查均通过，生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。OAuth/API Key 两条 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.259 Grok 工具选择不能脱离有效工具声明

2026-10-13，按循环只处理 Grok。只读核对 `Grok/AGENTS.md` 推荐且干净的 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f`；其 `df4dde39` 与 `6db9f67f` 已提交实现/回归要求 `tool_choice` 只和非空有效工具数组一起到达 Grok Console。次选 `sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 的六项未提交 Codex 文件仍排除。参考不证明本 Server 的 Grok OAuth 真实账号接受性。

目标 Grok `sanitize_tools` 原在 `tools` 缺失时直接返回，导致孤立 `tool_choice` 留在实际出站请求；`tools=null` 更早被误当畸形数组 422 拒绝，空数组已有清理。HTTP 首个固定反例旧实现先红。现把缺失、`null` 与空数组统一成无工具状态，两字段一起省略；非 null 畸形类型仍 422，非空有效工具和原有匹配选择保留，HTTP/WS 共用。只修最终 Grok 工具配对边界，不引入默认工具、不重排 Account/Provider/Share、模型、reasoning、同账号恢复或 receipt schema v1/revision 1。GR-N2 inference/media/remote_compaction 三份真实 receipt 及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮验证收口后下一类别为 Kiro。

验证收口：缺失工具时孤立 `tool_choice` 的实际 HTTP 请求反例在旧实现先红；修复后缺失、`null`、空数组在 HTTP/WS 均删除两字段，合法 `web_search` + `auto` 保留，非 null 畸形工具类型仍 422。定向 Rust 1/1；完整 Rust 独立串行为 library 3536 passed / 1 ignored、API 合同 124/124、其他两目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Grok 私有 receipt Node 159/159、全量后端 Node audit/smoke 1909/1909、冻结 Grok reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、同构建环境预构建后的本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。inference、media、remote_compaction 三个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入与未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.260 Kiro reasoning 显式畸形字段不得静默丢失

2026-10-13，按循环只处理 Kiro。只读核对 `Kiro/AGENTS.md` 推荐且干净的 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 已提交 `ReasoningContentEvent`：`text`、`signature`、`redactedContent` 为可选字符串，显式数字/对象/数组不是有效字段。参考未定义本 Server 既有包裹或别名兼容，也不能证明厂商实际发送的全部形状。

目标原将 reasoning 事件收成任意 JSON，后续 `as_str()` 读取会把显式错误类型当作字段缺失；对象型 `redactedContent` 的固定 EventStream 反例在旧实现先红，却可让流走到正常结束。现共用解析入口对目标已识别的文本、签名和加密思考字段要求字符串或 `null`；顶层或包裹的 reasoning 只接受对象、字符串和既有空占位，未知对象字段继续兼容。畸形值以固定脱敏 `KIRO_EVENT_STREAM_INVALID` 拒绝，非流与流式共用，流式不发成功 `message_stop`；合法 opaque 字符串保持原样。仅修入站成功完整性，不改 Kiro/Amazon Q 出站请求、八种 auth-kind×region 的 Account/Provider/Share 单绑定、EventStream CRC/容量/EOF、KI-N5 usage shadow、Compact/shared cache disabled 或 receipt schema v1/revision 1。八份真实 receipt、KI-N5 专项证据和当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮验证收口后下一单类别为 Qoder。

验证收口：EventStream 解析入口的对象型 `redactedContent` 首例旧实现先红；修复后数字文本、数组签名、畸形包裹值均拒绝，字符串/`null` 正例通过；非流与流式闭环都返回脱敏错误，流式不发成功终态。reasoning 关键词 Rust 72/72；完整 Rust 独立串行为 library 3537 passed / 1 ignored、API 合同 124/124、其他两目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Kiro 私有 receipt Node 492/492、全量后端 Node audit/smoke 1909/1909、冻结 Kiro reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、同构建环境预构建后的本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。八个 auth-kind×region `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.261 Qoder 空心跳不能靠 `[DONE]` 变成成功回答

2026-10-13，按循环只处理 Qoder。首选 TokenRouter 的 `project-doc` 技能当前不可调用，遵守其门禁，不读业务源码也不运行其 `--check-sources`；仅借目标 Server 的官方 CLI oracle 和次选 `cli2api@6cf7e4ebb8eab4b8bf43902aa3cd963124c4027a` 已提交 `9d5eb0b` 做差分。后者在首次下游字节前拒绝仅心跳的 200 流，非流也拒绝空回答；未跟踪 `proxy.html`、`proxy.md` 排除。其账号池 failover 与任意截断流补终态不迁入 Server。

目标原把裸 `[DONE]` 当成功终态，空 wrapper/空 delta 后的 EOF 会附加成功 `[DONE]`；非流聚合器甚至能把仅 `[DONE]` 补为 `stop`。固定空流反例旧实现先红。现共用解码器仅转发有意义的规范 chunk，完成时要求有效输出、明确结束理由、唯一终态和真实 EOF；已有内容的 Anthropic 风格 `message_stop` 可按是否有工具生成明确 `stop`/`tool_calls`，原生 Chat 仅有内容加裸 `[DONE]` 仍失败关闭。非流直接聚合的空 `[DONE]` 同样拒绝。三凭据 rail × 三 App × 流/非流本地回环均在响应提交前 502，仅向原绑定账号发送一次生成请求且不 refresh。只修入站成功边界，不改 COSY 出站、站点/凭据 rail、Account/Provider/Share 单绑定、同账号 401 预算或 receipt schema v2/revision 2。真实三 rail receipt、登录/轮换、权威空目录、受控两段 401、TokenRouter 合规补审和当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮验证收口后下一类别为 CodeBuddy。

验证收口：裸 `[DONE]` 空流首例旧实现先红；修复后空 wrapper/空 delta、非流直接聚合及“有文本但没有结束理由”均拒绝，已有内容/工具的 Anthropic `message_stop` 与原生明确 finish 正例保留。首次绿灯编译仅因新增 HTTP fixture 把 `Bytes` 直接当字符串格式化而失败，改为字节拼接后通过，未改变生产逻辑。三 rail × 三 App × 流/非流 18 组本地回环均在提交前 502、单绑定账号生成一次且零 refresh；Qoder 关键词 Rust 105/105。完整 Rust 独立串行为 library 3540 passed / 1 ignored、API 合同 124/124、其他两目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Qoder 私有 receipt Node 281/281、全量后端 Node audit/smoke 1909/1909、自包含 Qoder reference-delta 与官方 CLI oracle、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、同构建环境预构建后的本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。按 TokenRouter 的 `project-doc` 门禁未读其业务源码，也未运行读取外部对象的 `--check-sources`；完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行，没有做部署测试。三条 `RUN_REAL=0` rail 各为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.262 CodeBuddy usage-only 尾帧的流/非流兼容

2026-10-13，按循环只处理 CodeBuddy。只读核对 `CodeBuddy/AGENTS.md` 推荐的 `cli2api@6cf7e4ebb8eab4b8bf43902aa3cd963124c4027a` 已提交 `internal/providers/workbuddy/sse.go::Aggregate`：`Choices` 可缺省而 `Usage` 仍保留；两个未跟踪文档排除。目标流式 decoder 原已接受只有对象 `usage` 的独立尾帧，非流聚合器却要求每个 JSON 帧都有 `choices`。固定 decoder→aggregator 反例在旧实现先以 502 红灯。现仅在 usage 已通过对象形状校验时允许缺省 choices，显式非数组 choices、缺两者、畸形 usage 继续失败；缓存 read/write、total、唯一 `[DONE]` + EOF 保持。Intl/CN × Claude/Codex/Gemini × stream/non-stream 十二组离线 HTTP 回环已验证同一尾帧均可返回缓存计量，单绑定账号仅生成一次、零 refresh。参考宽松的首个 `[DONE]` 停止扫描不迁入目标；不改 WorkBuddy 出站 wire、Account/Provider/Share、同账号 401 预算、receipt schema v2/revision 2 或 CB-N4 disabled。离线省略形状不证明厂商实际发送；双站真实 receipt 和当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮收口后下一类别为 Antigravity。

验证收口：固定单元反例旧实现先红，修复后 CodeBuddy 关键词 Rust 105/105，缺省/畸形 choice 与 usage 负例维持拒绝。完整 Rust 独立串行为 library 3543 passed / 1 ignored、API 合同 124/124、其余两目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。CodeBuddy 私有 receipt Node 186/186、全量后端 Node audit/smoke、冻结 CodeBuddy reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、同构建环境预构建后的本地服务 smoke 和差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。Intl/CN 两条 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.263 Antigravity 末尾模型角色媒体工具结果的 turn 修复

2026-10-13，按循环只处理 Antigravity。只读核对 `Antigravity/AGENTS.md` 推荐的干净 `CLIProxyAPI@bf9341629ef2300ac9d846a2e80fe2756f63a671` 已提交 `15d2148b`：其 Gemini 上游 HTTP fixture 对末尾 `model` 角色、`functionResponse.parts` 含图片媒体报 400，并用追加空 `user` turn 修复；文本工具结果与 user 角色媒体结果不变。另一推荐 `Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` 仅作预算/签名背景，不将其桌面或池化策略迁入。本轮还核对 CLIProxyAPI `9126772d` 的 schema dependent 关键词：目标 Antigravity 已有 allowlist 删除，故不重复修改。

目标原生 Gemini 输入可以保留模型角色的媒体工具结果，最终封装的固定反例在旧实现先红。现仅当最终外层模型明确为 Gemini，且末尾 `model`/`assistant` 角色工具结果的嵌套 parts 含 `inlineData`/`fileData`（含 snake_case）时追加一次空 user turn。已验证幂等，普通文本结果、原 user 角色媒体结果、Claude 最终模型及无 envelope 的 raw body 原样保持；图片字节和工具 ID/名称关联不改。Antigravity OAuth 与 AGY OAuth × 原生 Gemini 适配器的最终请求回归通过。只修最终入站历史转换，不改上游 endpoint/header/其余 body、AG-N6 requestType、AG-D3 replay/compaction、Account/Provider/Share 单绑定、同账号恢复或 receipt schema v2/revision 2。离线反例不能证明 Google 真实接受；两条 rail 真实 receipt、AG-N6/AG-D3 专项证据与当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮收口后下一类别为 Claude。

验证收口：最终 wire 固定反例旧实现先红，修复后 Antigravity 关键词 Rust 110/110，双 rail 原生 Gemini 封装与正反例通过。完整 Rust 独立串行为 library 3545 passed / 1 ignored、API 合同 124/124、其余两目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Antigravity 私有 receipt Node 165/165、全量后端 Node audit/smoke、冻结 Antigravity reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、同构建环境预构建后的本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。`antigravity_oauth`、`agy_oauth` 两条 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.264 Claude 历史工具 ID 不得以不可移植字符出站

2026-10-13，按循环只处理 Claude。只读核对 `Claude/AGENTS.md` 推荐且工作树干净的 `CLIProxyAPI@bf9341629ef2300ac9d846a2e80fe2756f63a671` 已提交 `e9c8769a`：Claude executor 将历史 `tool_use.id` 与 `tool_result.tool_use_id` 中非 `[A-Za-z0-9_-]` 的非空 ID 成对改成可移植别名，并避免与原有合法 ID 碰撞；其 Devin 专属双向编码不迁入本 Server。目标 Claude OAuth 最终请求原只处理工具名称，`call/one` 固定反例在旧实现原样出站、先红。现于最终 CCH 签名前用域分离 SHA-256 URL-safe 短别名做请求内 ID 映射，调用/结果共用，预占合法 ID，碰撞顺延；合法 ID、普通字段、空值和非字符串不因本项改变，二次规范化幂等。Claude OAuth 生产请求准备入口与 Messages/count_tokens 共用处理；不改 endpoint/header/beta、工具名恢复、CL-N7/CL-N8、Account/Provider/Share 单绑定、模型目录或 receipt schema v1/revision 1。离线反例不能证明厂商真实拒绝的完整形状；五份真实 operation receipt、thread/beta/工具 ID 接受性和当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮收口后下一类别为 Codex。

验证收口：固定 OAuth 请求反例旧实现先红，修复后 Claude OAuth 关键词 Rust 86/86，合法 ID 占位碰撞、调用/结果一致、普通字段保留、幂等及 Provider 生产请求准备入口通过。完整 Rust 独立串行为 library 3547 passed / 1 ignored、API 合同 124/124、其余两目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Claude 私有 receipt Node 252/252、全量后端 Node audit/smoke、冻结 Claude reference-delta `--check-sources`、离线 wire profile、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、同构建环境预构建后的本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。五个 `RUN_REAL=0` operation 各为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.265 Codex 无工具请求不得保留并行工具调用标志

2026-10-13，按循环只处理 Codex。只读核对 `Codex/AGENTS.md` 推荐且工作树干净的 `CLIProxyAPI@bf9341629ef2300ac9d846a2e80fe2756f63a671` 和 `codex2api@84a969d8eede5d1d9bb4ceb25d97012f3e34d233`。前者已提交 `75fa6265` 在最终 `tools` 缺失或为空时删除 `parallel_tool_calls`，非空工具保持原设置；后者近期原生 WS 续链与共享上下文改动不作为这个字段的独立协议证明，也不迁移其连接池策略。目标 Codex OAuth 普通路径原在无工具时补 `tools: []` 与 `parallel_tool_calls: false`，客户端显式 `true` 可原样出站；Lite 无条件写入 `false`，Compact/WS 也缺少同一最终工具配对门槛。普通/Compact/Lite 实际请求准备的固定反例旧实现先红。现工具清洗后共用判断，最终顶层工具数组缺失或为空时省略并行标志；有工具时普通/Compact/WS 保持既有值，Lite 仍按原规则强制 `false`。普通 Responses、Compact、Lite、原生 WS 与 WS→HTTP fallback 共用这些准备边界；不改 endpoint/header、模型、工具 schema、Images、Account/Provider/Share 单绑定、同账号恢复、WS prewarm disabled 或 receipt schema v1/revision 1。离线反例不证明厂商真实接受；五份真实 operation receipt 和当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮验证收口后下一类别为 Cursor。

验证收口：普通/Compact/Lite 固定反例在旧实现先红，修复后有工具正例、图片工具剔除后为空及原生 WS 普通/Lite 分支通过。完整 Rust 独立串行为 library 3550 passed / 1 ignored、API 合同 124/124、其余两个集成目标各 1/1、主程序测试目标 0/0（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Codex 私有 receipt Node 205/205、全量后端 Node audit/smoke、冻结 Codex reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、预构建后的本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。五个 `RUN_REAL=0` operation 均为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.266 Cursor 内建工具桥接不得靠名称子串猜测

2026-10-13，按循环只处理 Cursor。只读核对 `Cursor/AGENTS.md` 推荐的 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 已提交 `open-sse/executors/cursor/builtinToolBridge.ts`；该文件的工作树对象与 HEAD 一致，22 项未提交 Codex 文件排除。参考 `namedTools` 只按显式完整别名选原生工具候选，随后用声明 schema 核对，不会把 `undelete` 猜作 Delete。目标 `resolve_mcp_tool_by_aliases` 原还允许 `lower.contains(alias)`，导致原生 Delete/Read/Grep/Shell 可误选包含相应片段但语义不同的客户端工具；生产桥接 helper 的 `undelete` 固定反例旧实现先红。现匹配只接受大小写无关的完整固定别名，或目标 Responses 点号命名空间的完整末段；`functions.grep` 保持，`functions.undelete`、`breadboard`、`research_notes`、`unshell` 不再误选。合法 `read_file`、`web_fetch`、`ripgrep` 仍由既有显式别名和 schema 验证处理；未匹配的内建工具走原有类型化上游拒绝，不输出伪工具调用。此项只修本地工具路由，不推断新 Cursor wire，`CUR-N2=reviewed_no_wire_delta` 不变；不改 AgentService protobuf、OAuth/API Key rail、Account/Provider/Share 单绑定、会话续接、模型目录、图片、同账号恢复或 receipt schema v2/revision 2。OAuth/API Key 两份真实 receipt、厂商接受性与当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮验证收口后下一类别为 Grok。

验证收口：`undelete` 固定反例在旧实现先红；修复后四组误匹配负例、点号命名空间完整叶子正例和既有显式别名矩阵均通过。Cursor 定向 Rust 274/274；完整 Rust 独立串行为 library 3551 passed / 1 ignored、API 合同 124/124、其余两个集成目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Cursor 私有 receipt Node 95/95、全量后端 Node audit/smoke、冻结 Cursor reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、预构建后的本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。OAuth/API Key 两条 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.267 Grok 强制函数选择必须匹配已声明函数名

2026-10-13，按循环只处理 Grok。只读核对 `Grok/AGENTS.md` 首选且工作树干净的 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f` 已提交 `responses_tool_choice.go::normalizeToolChoice`，其对函数选择核对已声明工具身份；次选 `sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 已提交 `openai_gateway_grok.go::shouldDropGrokToolChoice` 在最终过滤后比较函数名，六处未提交 Codex 文件排除。前者完整别名转换及后者账号池/质量策略均不迁入目标。目标 `should_drop_tool_choice` 原仅比较 `type`，导致仅声明 `lookup` 时强制选择 `missing` 仍出站；实际 HTTP 请求固定反例旧实现先红。现对象型函数选择必须与清理后保留的函数名精确匹配，hosted 工具仍按类型，普通 `auto|none|required` 不变；HTTP Responses、Chat 转换、WebSocket `response.create` 和其 HTTP fallback 共用请求准备规则。不改 endpoint/header、模型、reasoning、Account/Provider/Share 单绑定、同账号恢复、quality observer 或 receipt schema v1/revision 1。离线反例不证明 xAI 真实接受；GR-N2 三份真实 receipt 和当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮验证收口后下一类别为 Kiro。

验证收口：HTTP `missing` 固定反例旧实现先红，修复后已声明函数、未声明函数、嵌套函数选择和 hosted 工具在 HTTP/WS 均通过；定向 Rust 1/1。完整 Rust 独立串行为 library 3552 passed / 1 ignored、API 合同 124/124、其余两个集成目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Grok 私有 receipt Node 159/159、全量后端 Node audit 1896/1896 + smoke 13/13、冻结 Grok reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、同构建环境预构建后的本地服务 smoke 和差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。inference、media、remote_compaction 三个 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.268 Kiro 无名工具调用不得以成功工具块出站

2026-10-13，按循环只处理 Kiro。只读核对 `Kiro/AGENTS.md` 推荐、工作树干净的 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 已提交 `src/kiro/model/events/tool_use.rs::ToolUseEvent`：工具 `name` 必填，而 `input`/`stop` 可缺省。目标为兼容分片，允许后续事件省略名称，不能直接复制参考的逐帧必填规则。目标累积器原可让同一 ID 的所有事件都无名称，最终以 `name:""` 的 `tool_use` 和成功终态输出；`stop=true` 的实际 EventStream 固定反例旧实现先红。现仅在完成调用或 EOF 恢复无参调用时要求已绑定非空白名称；前片有名、后片省略仍可正常完成，原有工具名冲突、JSON 截断/错误和无参恢复边界不变。流式/非流式共用累积器，以固定脱敏 `KIRO_EVENT_STREAM_INVALID` 拒绝无名完成。只修入站成功完整性，不改 Kiro/Amazon Q 出站请求、八种 auth-kind×region Account/Provider/Share 单绑定、EventStream CRC/容量/EOF、KI-N5 usage shadow、Compact/shared cache disabled 或 receipt schema v1/revision 1。离线反例不证明厂商真实发送；八份真实 receipt、KI-N5 专项证据和当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮验证收口后下一类别为 Qoder。

验证收口：实际 EventStream `stop=true` 无名工具反例旧实现先输出成功空名调用，修复后已停止/未停止空输入在非流式与流式 builder 均固定拒绝，后续片段省略已绑定名称的正例保留；定向 Rust 3/3。完整 Rust 独立串行为 library 3554 passed / 1 ignored、API 合同 124/124、其余两个集成目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Kiro 私有 receipt Node 492/492、全量后端 Node audit 1896/1896 + smoke 13/13、冻结 Kiro reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、同构建环境预构建后的本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。八个 auth-kind×region `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.269 Qoder 强制选择不存在的工具不得放宽为全部工具

2026-10-13，按循环只处理 Qoder。`Qoder/AGENTS.md` 首选 TokenRouter 的 `project-doc` 技能在当前会话不可调用，遵守其门禁，未读取业务源码、运行仓库命令或执行 `--check-sources`；最新参考增量维持 `unreviewed_skill_gate`。次选 `cli2api@6cf7e4ebb8eab4b8bf43902aa3cd963124c4027a` 已提交 `internal/providers/qoder/adapter.go` 保留客户端工具列表与选择字段；两个未跟踪文档排除。该参考不能替目标决定 COSY 不转发选择字段时的失败策略，也不迁入账号池。目标实际 payload builder 原用选择名称过滤工具，但名称不存在时悄悄回退完整工具列表；Global/CN 固定反例旧实现先红。现明确区分 `none`、`auto`、`required` 和指定函数：指定函数只暴露精确匹配工具，未声明或畸形选择、无工具的 `required` 发网前拒绝，不再把强制调用退化为自动选择。Claude/Codex/Gemini 入口共用规范 Chat builder；不改 COSY wire 编码/签名、站点/凭据 rail、Account/Provider/Share 单绑定、同账号 401 预算、模型目录或 receipt schema v2/revision 2。离线反例不证明厂商真实接受；Global OAuth、Global PAT、CN OAuth 三条真实 receipt、登录/轮换、权威空目录、受控两段 401、TokenRouter 合规补审与当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮验证收口后下一类别为 CodeBuddy。

验证收口：Global/CN 实际 payload 的未声明函数选择旧实现先回退全部工具，修复后自动/必需/禁止/合法指定、畸形指定、未知模式和无工具必需模式定向 Rust 2/2；三 rail × Claude/Codex/Gemini 本地 HTTP 回环 9 组均在发起生成前返回 400，单绑定账号生成零次、refresh 零次。完整 Rust 独立串行为 library 3557 passed / 1 ignored、API 合同 124/124、其余两个集成目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Qoder 私有 receipt Node 281/281、全量后端 Node audit 1896/1896 + smoke 13/13、自包含 Qoder reference-delta 与官方 CLI oracle、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、同构建环境预构建后的本地服务 smoke 和差分空白检查均通过；生成 coverage 无需改动。按 TokenRouter 的 `project-doc` 门禁未读取其业务源码，也未运行外部源码的 `--check-sources`；完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行，没有做部署测试。三条 `RUN_REAL=0` rail 均为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.270 CodeBuddy 非空旧式 function_call 的失败关闭

2026-10-13，按循环只处理 CodeBuddy。只读复核 `CodeBuddy/AGENTS.md` 首选的 `cli2api@6cf7e4ebb8eab4b8bf43902aa3cd963124c4027a` 已提交 WorkBuddy SSE：清洗器删除空 `function_call`，非流聚合器只累计 `tool_calls`；两个未跟踪文档排除。目标同样不聚合旧式调用，但原会保留非空 `delta.function_call`，使 `finish_reason=function_call` 加 `[DONE]` 在非流路径生成未包含该工具的成功回答。实际 decoder 固定反例旧实现先红。现流式 decoder 与直接非流聚合器都拒绝非 dummy 旧式字段，空占位继续清理，正常 `tool_calls` 不变。只修本地入站成功完整性，不推断新的两站 wire，不改 WorkBuddy 出站请求、双站与单账号绑定、同账号 401 预算、唯一终态+EOF 或 receipt schema v2/revision 2。Intl/CN 真实 receipt、CN 精确模型能力证据及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，未做 UI 自动化或部署测试；本轮验证收口后下一类别为 Antigravity。

验证收口：固定 decoder 反例旧实现先红、修复后通过；直接聚合入口和 Intl/CN × Claude/Codex/Gemini × 流/非流十二组 HTTP 回环均拒绝非空旧式调用，只向原账号生成一次、零 refresh。完整 Rust 独立串行为 library 3559 passed / 1 ignored、API 合同 124/124、其他两个集成目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。CodeBuddy 私有 receipt Node 186/186、全量后端 Node audit/smoke 1909/1909、冻结 CodeBuddy reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。Intl/CN 两个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入与未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.271 Antigravity 双拼写工具字段不得表达两个身份

2026-10-13，按循环只处理 Antigravity。只读核对 `Antigravity/AGENTS.md` 推荐、工作树干净的 `CLIProxyAPI@bf9341629ef2300ac9d846a2e80fe2756f63a671` 和 `Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b`：前者 Gemini 转换识别 `functionCall`/`function_call`、`functionResponse`/`function_response` 两套写法，后者 pipeline estimator 优先选驼峰再回退下划线；参考都不能证明同一 part 同时带两套字段的真实厂商语义。目标最终 wire 原也只给优先项规范化 ID 和关联结果，另一项可带着冲突的工具身份出站。调用 ID 冲突的固定反例旧实现先红。现最终出站前拒绝同一 part 同时出现同语义双拼写，调用和结果均覆盖；即使初始值相同，归一化后仍可能分叉，因此一律拒绝。只带任一种拼写的既有兼容、工具名/ID 正规化及 replay 路径不变；错误固定且不回显工具内容。Antigravity/AGY 两 rail 的原生 Gemini 请求准备均由同一边界拒绝。不改 endpoint/header、模型/requestType、Account/Provider/Share 单绑定、AG-N6、AG-D3 replay/compaction、同账号恢复或 receipt schema v2/revision 2。离线反例不证明厂商实际发送；两条真实 receipt、AG-N6/AG-D3 厂商接受性及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮验证收口后下一类别为 Claude。

验证收口：最终 wire 调用 ID 冲突反例旧实现先红，修复后双拼写调用/结果及初始值相同的双拼写均拒绝，单一驼峰/下划线正例保留；Antigravity/AGY 两 rail 原生 Gemini 请求准备定向通过。完整 Rust 独立串行为 library 3561 passed / 1 ignored、API 合同 124/124、其他两个集成目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Antigravity 私有 receipt Node 165/165、全量后端 Node audit/smoke 1909/1909、冻结 Antigravity reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。`antigravity_oauth`、`agy_oauth` 两条 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入与未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.272 Claude 非流式已知内容块不得凭完整外壳伪装成功

2026-10-13，按循环只处理 Claude。只读核对 `Claude/AGENTS.md` 推荐且干净的 `CLIProxyAPI@bf9341629ef2300ac9d846a2e80fe2756f63a671` 已提交原生 Messages 非流转换测试：文本块带字符串，`tool_use` 带 `id`、`name` 与对象型 `input`，转换器据此生成客户端工具调用。参考不证明畸形上游块的真实形状，也不定义本 Server 的严格成功门槛。目标 SSE 起始工具块已有较强校验，但非流 `validate_message` 原只检查外壳及 `redacted_thinking`；数字 `text.text`、对象型 `thinking.thinking`、缺 ID 或非对象 input 的 `tool_use` 可能在完整 usage 下被记为成功。JSON 检查入口固定数字文本反例旧实现先红。现对已知完整文本/思考块要求字符串，对 `tool_use`/`server_tool_use` 要求非空 ID/名称和对象 input；空文本与未知未来块保持兼容，SSE 分片仍按原生命周期规则，不套完整块校验。Claude OAuth 非流 HTTP 回环中缺 ID 工具块在业务成功前固定、脱敏地 502 拒绝，只请求绑定上游一次。不改出站 Messages/count_tokens、beta、CCH、CL-N7/CL-N8、Account/Provider/Share 单绑定或 receipt schema v1/revision 1。五项真实 operation receipt、thread/beta 厂商接受性及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮验证收口后下一类别为 Codex。

验证收口：非流 JSON 数字文本反例旧实现先红；修复后已知文本/思考/工具块的缺字段与错误类型拒绝，合法空文本及未知未来块正例保持，Claude OAuth 非流 HTTP 缺 ID 工具块固定 502，原绑定上游请求一次。完整 Rust 独立串行为 library 3563 passed / 1 ignored、API 合同 124/124、其他两个集成目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Claude 私有 receipt Node 252/252、全量后端 Node audit/smoke 1909/1909、冻结 Claude reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。五个 `RUN_REAL=0` operation 均为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入与未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。
### 18.273 Codex OAuth Responses include 只转发已支持的显式来源

2026-10-13，按循环只处理 Codex。只读核对 `Codex/AGENTS.md` 推荐且干净的 `CLIProxyAPI@bf9341629ef2300ac9d846a2e80fe2756f63a671` 与 `codex2api@84a969d8eede5d1d9bb4ceb25d97012f3e34d233`；CLIProxyAPI 已提交 `2044a01f` 把 Codex 出站 `include` 限定为必需加密推理内容，以及客户端数组显式请求的网页搜索来源。目标普通 Responses HTTP 原保留未知、非字符串和重复 `include`，WS `response.create` 也没有同样边界；HTTP 固定反例旧实现先红。现两条路径共用白名单归一化，不从 `web_search` 工具声明推断来源请求，独立 Images 和 compact 不变。不改 endpoint/header、Account/Provider/Share 单绑定、同账号恢复或 receipt schema v1/revision 1。参考和离线测试均不证明厂商真实接受；五份真实 operation receipt 和未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮验证收口后下一类别为 Cursor。

验证收口：HTTP 的未知/非字符串/重复 include 固定反例旧实现先红，修复后与原生 WS 的相同来源请求结果一致；缺失、非数组和未知值回到必需项。完整 Rust 独立串行为 library 3565 passed / 1 ignored、API 合同 124/124、其余两个集成目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Codex 私有 receipt Node 205/205、全量后端 Node audit/smoke 1909/1909、冻结 Codex reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、同构建环境预构建后的本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；未做部署测试。五个 `RUN_REAL=0` operation 均为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入与未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.274 Cursor 推荐提交态与其他分支修复隔离复核

2026-10-13，按循环只处理 Cursor。推荐 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 工作树 22 项未提交变更均排除；Cursor 执行器、图片、会话及内建工具文件相对 HEAD 无工作树差分。`git log --all` 可见空工具调用、部分超时、导入 token 到期和 Grok 4.7 变体的修复提交，但四者都不是当前 HEAD 的祖先，不把其他分支的代码误记为成熟参考能力。当前 HEAD 的图片入口/压缩约束已有目标对应实现；目标空终态与 marker-only 工具门槛不弱于该 HEAD。多协议部分输出超时仍以显式失败结束，不把非 HEAD 的 Chat 专用 `length` 策略扩成跨协议成功；Grok 4.7 合成模型变体也不凭另一分支代码进入目标公开目录。没有证实新的本地 wire 缺口，`CUR-N2=reviewed_no_wire_delta` 保持，故本轮不改 Cursor 生产代码。OAuth/API Key 两条真实 receipt、厂商接受性和未提交工作树 committed-target observation 仍缺；最终整体 review 未完成，不做 UI 自动化或部署测试。复核收口后下一类别为 Grok。

复核验证：Cursor 关键词 Rust library 338/338、私有 receipt Node 95/95、冻结 Cursor reference-delta `--check-sources`、Server Provider/coverage/UI matrix、文档索引与 `git diff --check` 通过；目标生产代码未变，上轮完整 Rust library 3565/3565 通过的证据仍适用，但本轮不把定向测试冒充新的全量运行。OAuth 和 API Key 两条 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`，没有厂商请求。`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.275 Grok 拒答内容应计入可见质量输出

2026-10-13，按循环只处理 Grok。只读核对 `Grok/AGENTS.md` 首选且干净的 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f` 已提交 `quality_retry_scan.go`：其 Responses message 内容的 `refusal` 字符串计为可见输出，最近 `7f3f3d3c` 还避免从 usage output−reasoning 虚构可见 token。目标本来就只从实际文本计数，不迁移参考的质量 hold/重试、账号池或 token 比例策略；次选 `sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 的六项未提交 Codex 文件排除。目标完整 `refusal` 响应原误记为 `empty`，固定 JSON 反例旧实现先红。现仅在脱敏旁路计数拒答文本，流式 delta、done 与完成快照按优先级避免重复；空占位不妨碍快照补证。既有固定 outcome/长度桶、正文不保留原则不变。不改 HTTP/SSE/WS wire、主终态、Account/Provider/Share 单绑定、同账号恢复、GR-N4 版本/header 或 receipt schema v1/revision 1。离线反例不证明 xAI 真实发送此形状；inference、media、remote_compaction 真实 receipt、GR-N4 同账号证据和当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮收口后下一类别为 Kiro。

验证收口：完整拒答 JSON 的 `empty` 反例在旧实现先红，修复后非流、流式 delta/done、仅 done、空占位后快照与避免重复计数均通过。最终代码完整 Rust 独立串行为 library 3566 passed / 1 ignored、API 合同 124/124、其余两个集成目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Grok 私有 receipt Node 与全量后端 Node audit/smoke 1909/1909、冻结 Grok reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、同构建环境预构建后的本地服务 smoke 和差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；未做部署测试。inference、media、remote_compaction 三个 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.276 Kiro 字面 tool_use XML 不得泄漏到助手文本

2026-10-13，按循环只处理 Kiro。只读核对 `Kiro/AGENTS.md` 推荐且工作树干净的 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903`：已提交的非流 `strip_tool_use_xml_leaks` 与流式 `ToolUseXmlLeakFilter` 删除字面 `<tool_use ...>…</tool_use>`，结构化 `toolUseEvent` 单独处理。目标原有过滤器只识别 `<function_calls><invoke>`；同一 EventStream 中字面标签与原生工具事件并存时，前者作为助手文本原样发给客户端，固定非流反例旧实现先红。现先过滤真 `tool_use` XML，再沿用 invoke 救援；跨 chunk 开闭标签、未闭合块和 `<tool_user>` 近似标签已覆盖，过滤器保留容量进入请求生命周期预算。结构化工具 ID/名称/input、去重及无参恢复不变。不改 Kiro/Amazon Q 出站、EventStream CRC/终态/EOF、八种 auth-kind×region Account/Provider/Share 单绑定、KI-N5 usage shadow、Compact/shared cache disabled 或 receipt schema v1/revision 1。离线反例不能证明厂商真实发送；八份真实 receipt、KI-N5 专项证据和当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮收口后下一类别为 Qoder。

验证收口：实际 EventStream 的字面标签与原生工具并存反例旧实现先红；修复后非流输出只保留可见文字和单个结构化工具，跨 chunk 开闭标签、截断块及近似标签定向 2/2 通过。最终代码完整 Rust 独立串行为 library 3568 passed / 1 ignored、API 合同 124/124、其余两个集成目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。全量后端 Node audit/smoke、冻结 Kiro reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、预构建后的本地服务 smoke 和差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；未做部署测试。八个 auth-kind×region `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.277 Qoder 外层 null 错误字段不得遮住内层限额证据

2026-10-13，按循环只处理 Qoder。`Qoder/AGENTS.md` 首选 TokenRouter 的 `project-doc` 技能在当前会话不可调用；遵守其门禁，未读业务源码、未运行仓库命令或 `--check-sources`，最新业务增量继续 `unreviewed_skill_gate`。只读核对次选 `cli2api@6cf7e4ebb8eab4b8bf43902aa3cd963124c4027a` 已提交错误状态与空流分类：其按状态分类，不能决定目标 Server 已支持的 `112`/`115` 内嵌错误别名优先级；账号池/截断流补终态不迁入。目标 `QoderUpstreamError` 原以第一个存在的顶层 `code`、message、reset 字段为准，显式 `null` 会挡住已支持的 `/error` 或 `/data` 内层值。`code:null` + `error.code=115` 的固定错误体反例先红，限额错误误报普通 400；实际 SSE wrapper 也覆盖同一分类路径。现只让 `null` 回退，非 null 外层字段仍优先，未知外层码不得被内层 `115` 洗成限额；仅既有 `112`/`115` 可出现在下游，message 保持脱敏。不改 COSY 出站、SSE 终态、三 rail × 三 Surface 的 Account/Provider/Share 单绑定、同账号 401 预算或 receipt schema v2/revision 2。离线反例不证明厂商真实发送；三条真实 rail receipt、TokenRouter 合规补审及当前未提交工作树 committed-target observation 仍缺。最终整体 review 未完成，不做 UI 自动化或部署测试；本轮收口后下一类别为 CodeBuddy。

验证收口：固定限额错误反例旧实现先返回 `code=None`、HTTP 400；修复后返回既有 `115`、HTTP 429，message 与 reset 时间也取到原本已支持的内层值。实际 SSE wrapper 分类入口、非 null 顶层 `112` 优先和未知码不降级为 `115` 的正反例通过。最终代码完整 Rust 独立串行为 library 3569 passed / 1 ignored、API 合同 124/124、其余两个集成目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。全量后端 Node audit/smoke（含 Qoder 私有 receipt）、自包含 Qoder reference-delta 与官方 CLI oracle、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、预构建后的本地服务 smoke 和差分空白检查均通过；生成 coverage 无需改动。没有运行受 TokenRouter `project-doc` 门禁约束的业务源码 `--check-sources`；完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行，未做部署测试。Global OAuth、Global PAT、CN OAuth 三个 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.278 CodeBuddy 拒答分片不得在非流聚合中丢失

2026-10-13，按循环只处理 CodeBuddy。只读核对 `CodeBuddy/AGENTS.md` 推荐的 `cli2api@6cf7e4ebb8eab4b8bf43902aa3cd963124c4027a` 已提交 WorkBuddy `sse.go`：流式清洗保留非空 `refusal`，非流聚合器却只收集内容与思考；两个未跟踪文档排除。目标流式 decoder 原已保留拒答分片，非流聚合器未收集，两个拒答分片加 `content_filter` 结束的 decoder→aggregator 固定反例在旧实现先红，返回 `message.refusal=null`。现按原顺序收集 `delta.refusal` 到完整回答的 `message.refusal`，纳入既有请求内存预算；上游 `finish_reason` 原样保留。此项只对齐目标流/非流可见语义，不推断新的厂商 wire，不改出站请求、Intl/CN 站点、Account/Provider/Share 单绑定、同账号 401 预算、唯一 `[DONE]`+EOF、receipt schema v2/revision 2 或 CB-N4 disabled。两站真实 receipt、CN 精确模型能力和当前未提交工作树 committed-target observation 仍缺；最终整体 review 未完成，不做 UI 自动化或部署测试。验证收口后下一类别为 Antigravity。

验证收口：decoder→aggregator 拒答反例旧实现先红、新实现转绿；完整 Rust library 串行回归 3570 passed / 1 ignored，API 合同 124/124，其他两个集成目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。CodeBuddy 私有 receipt Node 186/186、全量后端 Node audit/smoke 1909/1909、冻结 CodeBuddy reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、本地服务 smoke 和差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。Intl/CN 两个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入及未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.279 Antigravity 工具配置双拼写不得形成相互矛盾的出站语义

2026-10-13，按循环只处理 Antigravity。只读核对 `Antigravity/AGENTS.md` 推荐且工作树干净的 `CLIProxyAPI@bf9341629ef2300ac9d846a2e80fe2756f63a671` 和 `Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b`：前者 Gemini request 转换显式遍历两种函数声明拼写及两种允许名称路径，后者优先提取 `toolConfig` 再回退 `tool_config`。参考均不定义双拼写并存的厂商语义，也不决定目标 Server 的失败策略。目标最终 wire 原只拒绝工具调用/结果 part 的双拼写；工具声明、顶层 `toolConfig`、内层 `functionCallingConfig` 和 `allowedFunctionNames` 的别名冲突只处理优先项，另一套可未校验地出站。四类固定反例中，冲突声明在旧实现先红。现四层都在最终出站前以固定本地错误拒绝；单一驼峰或下划线写法仍通过并保持幂等。此项不推导新 Google wire，不改 endpoint/header、单拼写请求、AG-N6 requestType、AG-D3 replay/compaction、Account/Provider/Share 单绑定、同账号恢复或 receipt schema v2/revision 2。两份真实 OAuth receipt、AG-N6/AG-D3 接受性和未提交工作树 committed-target observation 仍缺；最终整体 review 未完成，不做 UI 自动化或部署测试。本轮验证收口后下一类别为 Claude。

验证收口：四层双拼写反例在旧实现先放行第一项，修复后全拒绝；原始与 v1internal envelope 的单拼写正例及二次规范化幂等通过。Antigravity OAuth 与 AGY OAuth 的 Gemini 最终请求回归均在发网前返回固定、本地且不含凭据的 400。完整 Rust library 串行回归 3572 passed / 1 ignored，API 合同 124/124，其他两个集成目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。全量后端 Node audit/smoke 1909/1909、冻结 Antigravity reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、预构建后本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；未做部署测试。两条 `RUN_REAL=0` 入口分别为 `blocked_inputs/live_pending`，没有真实 Google 请求；离线 readiness 因跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.280 Claude 原生混合前置 system 不得丢失努力档位与非文本块

2026-10-13，按循环只处理 Claude。只读核对 `Claude/AGENTS.md` 首选且工作树干净的 `CLIProxyAPI@bf9341629ef2300ac9d846a2e80fe2756f63a671`：其 `2d8ec73b` 将 `output_config`、空 content 的 system 视为可跨 user run 保留的 effort directive；参考不定义目标 Server 的前置文本提升，也不能证明所有未来内容块的 Anthropic 接受性。目标原本保留独立空 directive，但 `hoist_leading_text_system_messages` 遇到同一前置 system 消息里的文本、`output_config` 与非文本块时，只要提升了文本就删掉整条原消息。混合消息固定反例在旧实现先红，首条消息直接变为 user。现仅移走非空文本块；同一消息的其他字段及非文本块按原位置留下，必要时保留空 content directive。请求签名仍在改写后计算，纯文本、独立 directive、user 首条和中途 system 的既有路径不变。不改 OAuth endpoint/header/beta、Account/Provider/Share 单绑定、CL-N7/CL-N8、模型目录或 receipt schema v1/revision 1。五份真实 operation receipt、thread/beta 厂商接受性与未提交工作树 committed-target observation 仍缺；最终整体 review 未完成，不做 UI 自动化或部署测试。本轮验证收口后下一类别为 Codex。

验证收口：混合文本、`output_config` 和非文本块的固定反例在旧实现先丢失后两者，修复后保留；确认 Native CLI 的完整 forward-contract 回归验证空 content effort directive 与最终 CCH 一致。完整 Rust library 串行回归 3574 passed / 1 ignored，API 合同 124/124，其他两个集成目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。全量后端 Node audit/smoke 1909/1909、冻结 Claude reference-delta `--check-sources`、离线 wire profile、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、预构建后本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。五个 `RUN_REAL=0` operation 各为 `blocked_inputs/live_pending`，无真实 Anthropic 请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.281 Codex WS→HTTP 回退中断帧不得意外终止请求

2026-10-13，按循环只处理 Codex。只读核对 `Codex/AGENTS.md` 推荐且干净的 `CLIProxyAPI@bf9341629ef2300ac9d846a2e80fe2756f63a671` 和 `codex2api@84a969d8eede5d1d9bb4ceb25d97012f3e34d233`。前者 `6331b38b` 将 `response.interrupt` 作为独立控制帧，并能在无活动 WS 时交给本地 HTTP 取消；后者近期的原生 WS 续链/保留不定义目标回退路径。目标原来在 WS→HTTP fallback 的请求等待、容量退避和 SSE 读取时，把中断 Text/Binary 帧当成非法并发请求；已输出业务增量后发送未知 ID 中断的回环固定反例在旧实现先红，连接被重置。现仅对 Codex 顶层 `response.interrupt` 返回不含客户端 ID 的本地错误帧，继续原 HTTP 轮次；缺失/非法 ID 也固定拒绝，普通并发 `response.create` 与 Grok 保持原规则。此项不伪装为跨传输取消：匹配 ID 的 HTTP 本地取消、合成 `response.incomplete`、续链上下文及其精确 usage 生命周期仍是待实施差异，需另做端到端验证。出站请求、单账号绑定、同账号恢复预算、Provider outcome、receipt schema v1/revision 1 均未改。五份真实 operation receipt、私有 WS 接受性和未提交工作树 committed-target observation 仍缺；最终整体 review 未完成，不做 UI 自动化或部署测试。本轮验证收口后下一类别为 Cursor。

验证收口：固定未知中断反例旧实现重置连接，新实现返回脱敏错误且同一连接仍应答 Ping；缺失 ID、Binary 中断、非中断帧与非 Codex 路径的局部回归通过。完整 Rust 串行回归为 library 3576 passed / 1 ignored、API 合同 124/124、另两项集成各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。全量后端 Node audit/smoke 1909/1909、冻结 Codex reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、预构建后本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。五个 `RUN_REAL=0` operation 均为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.282 Cursor 显式工具选择不得静默放宽

2026-10-13，按循环只处理 Cursor。只读核对 `Cursor/AGENTS.md` 推荐的 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 已提交 `builtinToolBridge.ts::selectCursorBridgeTools`：无效 OpenAI 指定函数不会扩大为所有候选工具；参考的 Cursor 文件与 HEAD 对象相同，未提交 Codex 工作树内容排除。目标四种入口原可能把显式无效名称或 Gemini `ANY` 多/非字符串允许列表降为 `Auto`/不受限 `Required`，让其他声明工具参与执行。OpenAI Chat 固定反例在旧实现先红；现请求合同及计划构造前置失败关闭，错误固定且不回显客户端内容。四协议合法单名称选择、`none` 和 `required` 保留；Gemini 多名称允许列表在本地无法精确保真，故明确拒绝，不臆测上游会支持。仅改 Cursor 本地工具选择，不改 AgentService protobuf、OAuth/API Key 账号/Share 单绑定、会话续接、同账号恢复、`CUR-N2=reviewed_no_wire_delta` 或 receipt schema v2/revision 2。两份真实 rail receipt、厂商接受性和未提交工作树 committed-target observation 仍缺；最终整体 review 未完成，不做 UI 自动化或部署测试。验证收口后下一类别为 Grok。

验证收口：OpenAI Chat 非字符串指定函数反例旧实现先放行、修复后与 Responses、Anthropic、Gemini 的同类反例均在请求准备前拒绝；四协议合法单名称及对象式 `none` 正例通过。完整 Rust library 3578 passed / 1 ignored、API 合同 124/124、另两项集成各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。全量后端 Node audit/smoke 1909/1909、冻结 Cursor reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、预构建后本地服务 smoke 和差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。OAuth/API Key 两条 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.283 Grok 空文本占位不得遮住质量快照

2026-10-13，按循环只处理 Grok。只读核对 `Grok/AGENTS.md` 首选且干净的 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f` 已提交 `quality_retry_scan.go`：只把非空 output-text delta 计为可见输出，输出项另作聚合观察；次选 `sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 的六项未提交 Codex 工作树文件排除。目标 `GrokQualityObserver` 原遇空 `response.output_text.delta` 或空白 `response.output_text.done` 就标记文本来源已出现，完成快照里的真实文本被屏蔽，错误记录 `empty`。空 delta＋空 done＋非空完成快照的固定反例在旧实现先红。现只有非空可见文本才锁定 delta/done 来源；已有有效 delta 继续优先且不重复统计，有效 done 也可在空 delta 后补证。只修脱敏旁路质量观察，不改 HTTP/SSE/WS wire、主成功终态、账号/Share 绑定、同账号恢复、GR-N4 或 receipt schema v1/revision 1。三份真实 operation receipt、厂商接受性和未提交工作树 committed-target observation 仍缺；最终整体 review 未完成，不做 UI 自动化或部署测试。验证收口后下一类别为 Kiro。

验证收口：固定空 delta＋空白 done＋有效完成快照反例旧实现先误判为 `empty`，修复后记为 `text`；空 delta 后有效 done 的正例也通过。完整 Rust library 3579 passed / 1 ignored、API 合同 124/124，另两项集成各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。全量后端 Node audit/smoke 1909/1909、冻结 Grok reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、预构建后的本地服务 smoke 和差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。三个 `RUN_REAL=0` operation 均为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.284 Kiro 零输入 tokenUsage 快照不得被估算覆盖

2026-10-13，按循环只处理 Kiro。只读核对 `Kiro/AGENTS.md` 推荐且干净的 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903`：其 `metadataEvent.tokenUsage` 是单次调用最终快照，缺失输入分项按零处理，重复快照取最后一份；只有没有该快照时才使用 context/本地回退。目标原仅当 tokenUsage 输入合计大于零才写入精确值，因此先前 `contextUsageEvent` 或 `metricsEvent` 的正数可能在最终零输入快照后继续计费，后续 metrics 也能覆盖快照。固定 context＋metrics＋仅含 `outputTokens` 的快照反例在旧实现先红，实际输入报 123 而非 0。现对象型快照的零输入也具权威性，后续回退事件不能覆盖，重复快照可替换上一份且缺失输出/cache 分项归零；上游 cache 零值仍压过本地估算。不改 Kiro/Amazon Q 出站请求、EventStream wire、Account/Provider/Share 与八种 auth-kind×region 固定绑定、KI-N5 context-output shadow、Compact/shared cache disabled 或 receipt schema v1/revision 1。离线反例不证明厂商在八路实际发送该形状；八份真实 receipt、KI-N5 独立计量证据与当前未提交工作树 committed-target observation 仍缺，最终整体 review 未完成，不做 UI 自动化或部署测试。验证收口后下一类别为 Qoder，其首选 TokenRouter 的技能门禁仍需遵守。

验证收口：零输入快照反例旧实现报 123，新实现报 0；后续 metrics/context 不再反盖，第二份非零快照替换前值及第三份缺失输出归零的回归通过。最终代码完整 Rust library 3580 passed / 1 ignored、API 合同 124/124、另两项集成各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。全量后端 Node audit/smoke 1909/1909、冻结 Kiro reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、预构建后本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。八个 `RUN_REAL=0` auth-kind×region 入口均为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.285 Qoder 空别名不得遮住有效思考文本

2026-10-13，按循环只处理 Qoder。`Qoder/AGENTS.md` 首选 TokenRouter，但其 `project-doc` 技能当前未加载；遵守门禁，未读其业务文件或运行受限的 `--check-sources`。只读核对次选且业务工作树干净的 `cli2api@6cf7e4ebb8eab4b8bf43902aa3cd963124c4027a` 已提交 `direct.go`：它把 `reasoning_content` 作为规范思考字段，不能据此臆测目标的额外别名是厂商 wire。目标自身兼容合同支持 `reasoning_text`/`reasoning`，但原规范化和非流聚合在 `reasoning_content:null` 时仍选中了空占位，遮住有效低优先级文本。合法业务分片＋单个结束理由＋EOF 的 decoder→aggregator 固定反例旧实现先红，最终响应的思考字段为 `null`。现逐项保留已有限型校验，再取首个非 `null` 别名；直接 Chat 聚合入口也一致，显式空字符串不被下级覆盖。只修下游文本保真，不改 COSY 出站、SSE wrapper/唯一终态+EOF、Account/Provider/Share 与三 rail 固定绑定、同账号恢复或 receipt schema v2/revision 2。离线反例不证明厂商实际发此形状；三条真实 rail receipt、TokenRouter 合规补审、当前未提交工作树 committed-target observation 与最终整体 review 仍缺。不做 UI 自动化或部署测试；验证收口后下一类别为 CodeBuddy。

验证收口：完整 decoder→聚合的空别名反例旧实现将有效思考文本丢为 `null`，修复后保留；直接 Chat 聚合的同形正例也通过。首轮反例曾错误地同时给结束理由和 `[DONE]`，被既有唯一终态门槛正确拒绝，改成单终态＋EOF 后才用于红绿验证。完整 Rust library 3581 passed / 1 ignored、API 合同 124/124、另两项集成各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。全量后端 Node audit/smoke 1909/1909、自包含 Qoder reference-delta、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、预构建后的本地服务 smoke 和差分空白检查均通过；生成 coverage 无需改动。未运行 TokenRouter 外部对象 `--check-sources`；完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行，也没有做部署测试。Global OAuth、Global PAT、CN OAuth 三条 `RUN_REAL=0` rail 均为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.286 CodeBuddy 默认 reasoning 档位不得被空值遮住

2026-10-13，按循环只处理 CodeBuddy。只读核对 `CodeBuddy/AGENTS.md` 推荐且业务工作树干净的 `cli2api@6cf7e4ebb8eab4b8bf43902aa3cd963124c4027a` 已提交 `catalog.go::catalogModel`：规范化后的 `reasoning.defaultEffort` 为空时回退到 `reasoning.effort`；两个未跟踪文档排除。目标原在原始值层面先选 `defaultEffort`，若它是 `null` 或空白，后续有效 `effort` 被遮住；客户端明确请求 `reasoning:{}` 的最终 WorkBuddy payload 因此缺少 `reasoning_effort`。目录解析→请求构造的两种固定反例旧实现先红。现仅在首字段无有效文本时回退；显式非字符串首字段仍不回退，非空首字段仍优先，显式请求 effort 与目录菜单校验、reviewed 模型白名单及“未请求不自动开启 reasoning”不变。不改上游 endpoint/header、Intl/CN 站点、Account/Provider/Share 单绑定、同账号恢复、唯一 `[DONE]`+EOF、CB-N4 disabled 或 receipt schema v2/revision 2。离线反例不证明厂商真实接受；两站真实 receipt、CN 精确模型能力、当前未提交工作树 committed-target observation 和最终整体 review 仍缺。不做 UI 自动化或部署测试；验证收口后下一类别回到 Antigravity。

验证收口：目录 `defaultEffort:null` 与空白字符串两种固定反例，旧实现不能从 `effort:"high"` 生成显式请求所需档位，修复后均输出顶层 `reasoning_effort:"high"`；非空首字段优先、显式非字符串不回退和未请求不自动启用的边界回归通过。完整 Rust library 3582 passed / 1 ignored、API 合同 124/124、另两项集成各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。全量后端 Node audit/smoke 1909/1909、冻结 CodeBuddy reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、预构建后本地服务 smoke 与差分空白检查均通过；生成 coverage 无需改动。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。Intl/CN 两个 `RUN_REAL=0` 入口均为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.287 Antigravity replay 签名别名不得被空值遮住

2026-10-13，按循环只处理 Antigravity。只读核对 `Antigravity/AGENTS.md` 推荐且干净的 `CLIProxyAPI@bf9341629ef2300ac9d846a2e80fe2756f63a671` 与 `Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b`。前者 replay 原生签名读取逐项跳过空文本，后者识别驼峰及下划线拼写但不能证明空值回退；均不能据此推断 Google 真实发送多别名并存的形状。目标 `native_signature` 原先选第一个存在的字段再校验，`thoughtSignature:null` 会遮住有效 `thought_signature` 或 `extra_content.google.thought_signature`。非流/流式响应漏存签名，以及续轮请求在已有异值原生签名旁写入缓存签名、形成冲突的固定反例均在旧实现先红。现仅逐项应用原有有效签名门槛，取首个有效值；既有有效优先字段优先，异值冲突仍失败关闭。不改出站 endpoint/header、单拼写合法请求、AG-N6、AG-D3/compaction、Account/Provider/Share 单绑定、同账号恢复或 receipt schema v2/revision 2。两条真实 OAuth rail receipt、AG-N6/AG-D3 专项证据、当前未提交工作树 committed-target observation 与最终整体 review 仍缺。不做 UI 自动化或部署测试；验证收口后下一类别为 Claude。

验证收口：非流、流式捕获和续轮冲突两条生产路径反例在旧实现先红，修复后 Antigravity replay 定向 26/26 通过。完整 Rust 串行回归为 library 3584 passed / 1 ignored、API 合同 124/124、另两个集成目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）；后端 Node audit/smoke 1909/1909、冻结 Antigravity reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、本地 API 服务 smoke 和差分空白检查均通过；生成 coverage 无需手改。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。`antigravity_oauth` 和 `agy_oauth` 两个 `RUN_REAL=0` 入口都为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.288 Claude 嵌套工具引用须与声明别名一致

2026-10-13，按循环只处理 Claude。只读核对 `Claude/AGENTS.md` 首选且干净的 `CLIProxyAPI@bf9341629ef2300ac9d846a2e80fe2756f63a671`：其已提交 Claude 请求/响应映射覆盖 `tool_result.content[]` 与 `tool_search_tool_result.content.tool_references[]` 内的 `tool_reference.tool_name`，但不能据此推断厂商对未来嵌套形状的接受性。目标 Claude OAuth 已将非法 custom/MCP 工具名变为请求内别名，却只重写顶层历史引用；实际最终请求准备中，声明变成 `cc_tool_*`、嵌套引用仍为原名的固定反例旧实现先红。回程 JSON 的顶层与嵌套引用也未恢复原名，固定反例先红。现只匹配上述协议位置重写出站引用，并在响应恢复中处理 `tool_reference.tool_name`；同一 SSE patcher 复用此规则。未声明引用、普通文本同名字段和工具 `input` 原样保留，映射仍在最终 CCH 前。不启用原生 tool-search，不改 OAuth endpoint/header/beta、Account/Provider/Share 单绑定、CL-N7/CL-N8 或 receipt schema v1/revision 1。五项真实 operation receipt、thread/beta/工具引用厂商接受性、未提交工作树 committed-target observation 和最终整体 review 仍缺。不做 UI 自动化或部署测试；验证收口后下一类别为 Codex。

验证收口：实际 `apply_forward_contract` 的嵌套请求反例、JSON 回程引用反例均在旧实现先红，修复后两项通过；另加 SSE 多处分块的嵌套引用恢复测试。完整 Rust 独立串行回归为 library 3587 passed / 1 ignored、API 合同 124/124、另两个集成目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。后端 Node audit/smoke 1909/1909、冻结 Claude reference-delta `--check-sources`、离线 Claude wire profile、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、本地 API 服务 smoke 和差分空白检查通过；生成 coverage 无需手改。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有做部署测试。五个 `RUN_REAL=0` operation 都为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.289 Codex WS→HTTP 回退匹配中断的本地取消

2026-10-13，按循环只处理 Codex。只读复核 `Codex/AGENTS.md` 推荐且干净的 `CLIProxyAPI@bf9341629ef2300ac9d846a2e80fe2756f63a671` 与 `codex2api@84a969d8eede5d1d9bb4ceb25d97012f3e34d233`。前者已提交 `6331b38b` 对无活动上游 WS 的中断使用本地 HTTP 取消器，发 `reason=interrupted` 的 `response.incomplete`；其实现不核对响应 ID，不能照搬成目标的匹配规则。后者近期 WS 连接续链与上下文保留不定义 HTTP 回退取消。目标 §18.281 已保证未知中断不重置连接，但匹配 ID 同样被拒绝。已输出业务增量后发送匹配 ID 的实际回环反例旧实现先红。现仅在已观测到本轮 `response.created.response.id` 且 ID 精确匹配时停止本轮 HTTP 流，补发尚未提交的生命周期帧，按已有已完成输出项构造 `response.incomplete`，清理输出缓存并让同一客户端 WS 继续下一轮；未知、非法或未观测 ID 保持脱敏拒绝。用量记 499/`client_cancelled`，不把主动取消报成 Provider 成功/失败。不伪造未观测最终 usage 或未完成输出项，不保证中断 ID 可用于私有上游续链。出站请求、Account/Provider/Share 单绑定、同账号恢复与 receipt schema v1/revision 1 不变。五份真实 operation receipt、私有 WS 接受性、当前未提交工作树 committed-target observation 与最终整体 review 仍缺；不做 UI 自动化或部署测试。本轮验证收口后下一类别为 Cursor。

验证收口：匹配 ID 回环在旧实现只收到本地 `error`，修复后两轮都收到 `response.incomplete`，同一连接发起第二轮并产生两条最终 499/`client_cancelled` 用量记录；未知 ID 保持活动轮次及原 HTTP 读取。Codex HTTP fallback 定向 22/22 通过；完整 Rust library 3588 passed / 1 ignored、API 合同 124/124、另两项集成各 1/1。后端 Node audit/smoke、Codex reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、本地服务 smoke 与差分空白检查通过；生成 coverage 无需手改。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行，也没有做部署测试。五项 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。本轮未提交，不追加 committed-target observation。

### 18.290 Cursor Connect 内嵌额度错误不能误作网络故障

2026-10-13，按循环只处理 Cursor。只读核对 `Cursor/AGENTS.md` 推荐的 `OmniRoute@443d66996d69d7ecf887fd61158404a3cca1b192` 提交态 `cursor.ts::processFrame/tryParseJsonError` 与 `cursorErrors.ts::classifyCursorErrorKind`；相关 Cursor 文件在参考工作树中无差异，未提交 Codex 变更排除。参考把 Connect 数据帧的 JSON 错误与 protobuf 区分，并对 `resource_exhausted` 区分额度和请求大小；其账号池、客户端错误文本和通用恢复策略不迁入目标。目标原把 gRPC 状态 8 和 Connect 终态的同码拒绝报为 502/`NetworkFailure`，JSON 错误帧可能变成 protobuf 解码或空回答错误。gRPC 和 Provider outcome 两条固定反例旧实现先红。现识别至多 8 KiB 的顶层 JSON `error`、Connect 终态错误码及 gRPC 状态 8：额度返回 429，Provider outcome 为 `RateLimited`，只给当前绑定账号冷却；明确请求过大且无额度线索为 400，未知 JSON 错误固定 502。重试时间继续有界解析，不回显上游自由文本；流式已有部分输出时发送错误而非成功终态。非零其他 gRPC 状态、出站 AgentService wire、OAuth/API Key 凭据、Account/Provider/Share 单绑定、会话续接、`CUR-N2=reviewed_no_wire_delta` 和 receipt schema v2/revision 2 不变。离线反例不证明厂商真实发送这些错误；两份 rail receipt、当前未提交工作树 committed-target observation 与最终整体 review 仍缺，不做 UI 自动化或部署测试。本轮收口后下一类别为 Grok。

验证收口：Cursor 模块定向 279/279、Codex HTTP fallback 定向 22/22、完整 Rust library 3591 passed / 1 ignored；后端 Node audit/smoke、Cursor reference-delta `--check-sources`、Provider/Phase 0/coverage/UI matrix、文档索引、严格 Clippy、`cargo check -q`、本地服务 smoke 在本轮此前通过，未跑包含 Web UI 自动化的完整 `scripts/static-checks.sh`。完整 Rust 首次发现 Codex 匹配中断两轮复用测试偶发断开：测试夹具第二轮刷新目标时丢掉本地 WS URL，现把本地地址保存在测试 runtime plan，刷新仍保持本地；不是生产路由变更。另默认测试线程栈下 `api::providers::tests::codebuddy_provider_test_is_local_on_dry_run_and_reaches_strict_driver_for_all_surfaces` 单独运行会栈溢出，`RUST_MIN_STACK=16777216` 下单独及完整 library 均通过；故完整通过只对应明确增栈的测试配置，默认栈问题留待 CodeBuddy 类别处理。两条 Cursor `RUN_REAL=0` 仍为 `blocked_inputs/live_pending`，离线 readiness 因缺真实输入且禁做部署测试按预期阻断，不是发布通过。本轮未提交、未推送。

### 18.291 Grok 私有 doom-loop 控制帧不得泄漏给 Responses 客户端

2026-10-13，按循环只处理 Grok。只读核对 `Grok/AGENTS.md` 首选且干净的 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f` 已提交 `responses_response.go::isPrivateBuildControlEvent` 与 `responses_advanced_test.go::TestResponsesStreamAlwaysStripsBOMAndDoomLoopControlEvents`；参考将 Build 的 `response.doom_loop_check` 私有 SSE 控制事件从兼容输出中过滤。次选 `sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 六项未提交 Codex 文件排除。目标 Grok SSE 检查器原只规范化 ping，私有事件原样下传；分片固定反例旧实现先红。现仅在 JSON 对象 `type` 精确匹配、可选 SSE `event` 同名且无错误/失败/终态语义及 `id`、`retry`、未知字段时改为无数据注释；歧义帧保留给主语义门禁。实际 HTTP 回环证明合法文本和完成终态仍可见，而私有帧不出现在 Codex Responses 客户端。只修 Grok OAuth Responses SSE 入站，不改 HTTP JSON/WS、出站 wire、Account/Provider/Share 单绑定、同账号恢复、搜索/质量成功门槛、GR-N4 或 receipt schema v1/revision 1。参考的 Build 私有事件不证明目标 direct-XAI OAuth rail 实际发送；三份真实 operation receipt、GR-N4 同账号厂商接受性、当前未提交工作树 committed-target observation 及最终整体 review 仍缺。禁止 UI 自动化和部署测试；本轮收口后下一单类别为 Kiro。

验证收口：私有控制帧的每字节分片、CRLF/裸数据、错误/重连元数据保真单元反例先红后绿；Grok OAuth 实际 HTTP SSE 回环确认客户端只收到业务文本和完成终态。最终代码 `RUST_MIN_STACK=16777216 cargo test -q` 全通过：library 3593 passed / 1 ignored、API 合同 124/124、另两项集成各 1/1；此配置保留上一轮发现的 CodeBuddy 默认测试线程栈限制。后端 Node audit/smoke 1909/1909、Grok 私有 receipt 夹具 159/159、冻结 Grok reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings` 与差分空白检查通过；生成 coverage 无需手改。三项 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，未发送真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入且禁做部署测试按预期返回 `blocked_inputs`，不是发布通过。完整 `scripts/static-checks.sh` 含 Web UI 自动化，按禁令未运行；本轮未做本地服务 smoke、UI 自动化或部署测试，未提交、未推送。

### 18.292 Kiro 权威 tokenUsage 不得把畸形数字截断或伪装成零

2026-10-14，按循环只处理 Kiro。只读核对 `Kiro/AGENTS.md` 推荐且干净的 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 已提交 `src/kiro/model/events/metadata.rs::TokenUsage`：上游权威计数是带缺省零的 `i32`，不是可截断的浮点。目标 `metadataEvent`/`messageMetadataEvent` 原把浮点计数截断成整数；对象内字符串、越界值可能被当作零值权威快照，非对象 `tokenUsage` 则可能被当作无快照回退。实际 EventStream 分数输出计数反例在旧实现先红。现于共用 wire 解析入口要求显式计数为 `i32` 范围内的 JSON 整数，对既有 camel/snake 别名一起校验；整体 `tokenUsage:null` 和缺失字段原规则保持，合法负整数仍由最终用量归零。畸形快照固定、脱敏地以 `KIRO_EVENT_STREAM_INVALID` 终止；非流与流式都不把它变成成功终态。只修入站权威计量形状，不改出站 Kiro/Amazon Q wire、EventStream CRC/容量、Account/Provider/Share 与八路 auth-kind×region 固定绑定、同账号恢复、KI-N5 context-output shadow、Compact/shared cache disabled 或 receipt schema v1/revision 1。八份真实 receipt、KI-N5 专项厂商证据、当前未提交工作树 committed-target observation 和最终整体 review 仍缺。禁止 UI 自动化与部署测试；本轮收口后下一类别为 Qoder。

验证收口：实际 EventStream 的小数计数反例旧实现先接受，修复后分数、浮点整数写法、字符串、越界、显式 `null` 字段和非对象快照均拒绝；整数别名、合法负数、整体 `tokenUsage:null` 与无快照保持可用。流式/非流式闭环均以 `KIRO_EVENT_STREAM_INVALID` 结束，流式不发送 `message_stop`。`RUST_MIN_STACK=16777216 cargo test -q` 全通过：library 3595 passed / 1 ignored、API 合同 124/124、另两项集成各 1/1；明确增栈是此前 CodeBuddy 默认测试线程栈问题的现有验证配置。Kiro 私有 receipt 离线夹具 492/492、冻结 Kiro reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings` 与差分空白检查通过；生成 coverage 无需手改。八个 `RUN_REAL=0` scope 均为 `blocked_inputs/live_pending`，未发真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因跳过内置测试、缺真实输入且禁做部署测试按预期阻断，不是发布通过。完整 `scripts/static-checks.sh` 含 Web UI 自动化，按禁令未运行；本轮未做本地服务 smoke、UI 自动化或部署测试，未提交、未推送。

### 18.293 Qoder HTTP 200 内层错误不得被成功终态遮蔽

2026-10-14，按循环只处理 Qoder。`Qoder/AGENTS.md` 首选 TokenRouter，但其 `AGENTS.md` 要求当前会话不可用的 `project-doc` 技能；遵守门禁，未读其业务源码或运行访问外仓源码的 `--check-sources`，最新业务增量继续为 `unreviewed_skill_gate`。只读核对次选、已提交的 `cli2api@6cf7e4ebb8eab4b8bf43902aa3cd963124c4027a` 中 `direct.go::upstreamError/collectUpstream/writeOpenAIChunks`：参考会观察 HTTP 200 SSE body 里的 `error`；未跟踪的 `proxy.html`、`proxy.md` 排除，账号池和宽松终态不迁入。目标原把内层 `error` 当成无意义事件丢弃，后续成功终态可能把额度错误洗成回答；`115` 固定反例旧实现先红。现非 `null` 的内层顶层 `error` 在业务规范化前由既有上游错误分类处理，已知 `112`/`115` 分别为权限/限额，无法分类且无限额时间线索的错误为 502；即使同帧有成功 choice、此前已有部分输出也不能覆盖失败。`error:null` 的正常业务保持。仅修 Qoder 入站，不改 COSY 出站、Global OAuth/Global PAT/CN OAuth 三 rail 固定绑定、同账号恢复、唯一终态+EOF 或 receipt schema v2/revision 2。离线反例不证明厂商真实错误形状；三条真实 receipt、TokenRouter 合规补审、当前未提交工作树 committed-target observation 及最终整体 review 仍缺。不做 UI 自动化或部署测试；本轮收口后下一类别为 CodeBuddy。

验证收口：HTTP 200 内层 `115` 反例旧实现先接受、修复后按 429 失败；结构化、字符串、空对象错误、同帧成功 choice、前序部分输出与 `error:null` 正例均通过。`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216 cargo test -q` 全通过：library 3596 passed / 1 ignored、API 合同 124/124、另两项集成各 1/1；明确增栈沿用既有 CodeBuddy 默认测试线程栈限制。Qoder 私有 receipt 离线夹具 281/281、全量后端 Node audit/smoke 1909/1909、自包含 Qoder reference-delta、冻结 CLI oracle、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings` 与差分空白检查通过；生成 coverage 无需手改。受 TokenRouter `project-doc` 门禁约束的 `--check-sources` 未运行。Global OAuth、Global PAT、CN OAuth 三个 `RUN_REAL=0` 入口各为 `blocked_inputs/live_pending`，未发送真实请求。完整 `scripts/static-checks.sh` 含 Web UI 自动化，按禁令未运行；本轮未做本地服务 smoke、UI 自动化或部署测试，未提交、未推送。

### 18.294 CodeBuddy 非流收尾不得耗尽默认测试线程栈

2026-10-14，按循环只处理 CodeBuddy。只读核对 `CodeBuddy/AGENTS.md` 推荐的 `cli2api@6cf7e4ebb8eab4b8bf43902aa3cd963124c4027a` 已提交 `internal/providers/workbuddy/sse.go::Aggregate/rewriteChatStream`；工作树两个未跟踪文档排除。参考区分非流聚合与流式清洗，但不定义本 Server 的共享转发、usage durable commit 或线程栈，不据此引入新 WorkBuddy wire。此前待办的默认 2 MiB 栈 CodeBuddy Provider 三 Surface 自测单独复现 SIGABRT，3 MiB 通过；GDB 把溢出定位在 `forward_with_attempt` → `forward_codebuddy` → `finish_qoder_nonstream` → `log_usage` → `commit_usage_append` 的嵌套 poll。仅堆化测试 future 或仅堆化收尾 future 仍失败。现只在 CodeBuddy 非流已完成上游聚合后，用独立 Tokio 任务执行共享收尾并等待结果；复用既有 abort guard，在调用方取消时中止任务，Account/Share guard 随任务释放。默认栈反例先红后绿，默认栈 library 全套通过；不改变出站、SSE、错误分类、同账号恢复预算、Intl/CN 单账号绑定、receipt schema v2/revision 2 或 CB-N4 disabled。调试态默认栈问题不证明生产环境实际栈溢出。两站真实 receipt、CN 精确模型能力、当前未提交工作树 committed-target observation 与最终整体 review 仍缺。完整默认栈 `cargo test` 另在 Claude/Kiro API 合同用例溢出，留待对应类别；本轮收口后下一类别为 Antigravity。

验证收口：CodeBuddy Provider 三 Surface 单测默认栈旧实现 SIGABRT，最终实现通过；默认栈 library 3596 passed / 1 ignored。`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216 cargo test -q` 全通过：library 3596 passed / 1 ignored、API 合同 124/124、另两项集成各 1/1。CodeBuddy 私有 receipt 离线夹具 186/186、全量后端 Node audit/smoke 1909/1909、冻结 CodeBuddy reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings` 与差分空白检查均通过；生成 coverage 无需手改。Intl/CN 两个 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，未发送真实请求。完整 `scripts/static-checks.sh` 含 Web UI 自动化，按禁令未运行；本轮未做本地服务 smoke、UI 自动化或部署测试，未提交、未推送。

### 18.295 Antigravity Gemini 尾部 assistant 纯思考回合不得残留

2026-10-14，按循环只处理 Antigravity。只读核对 `Antigravity/AGENTS.md` 推荐且干净的两个参考：`CLIProxyAPI@bf9341629ef2300ac9d846a2e80fe2756f63a671` 的已提交 `a2718314` 在最终 Gemini 内容边界清理 `model` 或 `assistant` 纯思考尾回合；`Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` 的 thinking store 区分 `thought:true` 与工具/正文，但没有对应尾部删除规则。目标已清理 `model`，却漏掉自身其他尾部判断也接受的 `assistant`。`user` 后跟签名 assistant 纯思考回合的最终 v1internal wire 反例旧实现先红，尾部原样保留。现仅把纯思考尾部谓词扩展到 `assistant`；仍要求每个 part 显式 `thought:true` 且只有思考文本/签名字段、至少保留一个回合。带正文、工具或媒体的 assistant 回合及 Claude 目标不删；正常工具名称/ID 规范化继续运行。此项只修 Gemini 目标最终出站内容，不改 endpoint/header、Account/Provider/Share 单绑定、AG-N6 requestType、AG-D3 replay/compaction 或 receipt schema v2/revision 2。离线构造不证明双 rail 厂商实际发送或接受；Antigravity/AGY 真实 receipt、专项接受性、当前未提交工作树 committed-target observation 和最终整体 review 仍缺。不做 UI 自动化或部署测试；本轮收口后下一类别为 Claude。

验证收口：签名 assistant 纯思考尾回合反例旧实现保留、修复后移除；连续两个尾回合同样移除，混合正文/工具/媒体及 Claude 目标正例保持。测试曾错误要求工具回合整对象不变，与既有工具 ID 规范化冲突；现改为核对回合及 part 未被删除。Antigravity 定向 Rust 117/117；默认栈完整 library 3597 passed / 1 ignored，增栈 `CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216 cargo test -q` 完整通过：library 3597 passed / 1 ignored、API 合同 124/124、另两项集成各 1/1。Antigravity 私有 receipt 离线夹具 165/165、全量后端 Node audit/smoke 1909/1909、冻结 Antigravity reference-delta `--check-sources`、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings` 与差分空白检查通过；生成 coverage 无需手改。双 rail `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，未发送真实请求。完整 `scripts/static-checks.sh` 含 Web UI 自动化，按禁令未运行；本轮未做本地服务 smoke、UI 自动化或部署测试，未提交、未推送。

### 18.296 Claude OAuth Responses 缺省输出上限遵循模型能力

2026-10-14，按循环只处理 Claude。只读核对 `Claude/AGENTS.md` 首选且干净的 `CLIProxyAPI@bf9341629ef2300ac9d846a2e80fe2756f63a671` 已提交 `a881c036`：Responses 缺省 `max_output_tokens` 按已注册非 Fable 模型的 completion 上限设定，Fable 默认保守 64,000；参考 Sonnet 4.6 目录值与目标不同，不能照抄数值。目标共享 OpenAI→Anthropic 转换默认填 8,192，Claude OAuth 后续缺省填充因字段已存在而失效。实际 Codex Responses→Claude OAuth adapter 反例旧实现先红，Opus 5.5 缺省得到 8,192。现只在该入口、所有兼容上限字段缺失或为 `null` 时，转换前按目标静态模型目录填充值：非 Fable 用目录上限，Fable 限 64,000，未知模型仍沿用 8,192。显式值、Chat、Claude API Key、其他 Provider 和原生 Claude 请求不变；推理预算可读取正确上限。不改 endpoint/header、Account/Provider/Share 单绑定、原生 tool-search disabled 决策、CL-N7/CL-N8、模型目录或 receipt schema v1/revision 1。静态目录不证明真实订阅接受性；五份真实 operation receipt、当前未提交工作树 committed-target observation 和最终整体 review 仍缺。不做 UI 自动化或部署测试；本轮收口后下一类别为 Codex。

验证收口：固定反例旧实现先红，修复后覆盖 Opus 缺省/`null`、Fable 64,000、未知模型 8,192、显式 4,096 与非 OAuth Provider 保持 8,192。`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216 cargo test -q` 完整通过：library 3598 passed / 1 ignored、API 合同 124/124、另两个集成目标各 1/1。Claude 私有 receipt 离线夹具 252/252、全量后端 Node audit/smoke 1909/1909、Claude reference-delta `--check-sources`、离线 wire profile、Server Provider/Phase 0/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings` 与差分空白检查均通过；生成 coverage 核对无需手改。五项 `RUN_REAL=0` 均为 `blocked_inputs/live_pending`，没有真实请求；`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 因主动跳过内置测试、缺真实输入和未做部署验收按预期阻断，不是发布通过。完整 `scripts/static-checks.sh` 含 Web UI 自动化，按禁令未运行；本轮未做本地服务 smoke、UI 自动化或部署测试，未提交、未推送。

### 18.297 Codex 客户端内建整数工具字段的精确嵌套路径

2026-10-14，按循环只处理 Codex。只读核对 `Codex/AGENTS.md` 推荐且干净的 `CLIProxyAPI@bf9341629ef2300ac9d846a2e80fe2756f63a671` 与 `codex2api@84a969d8eede5d1d9bb4ceb25d97012f3e34d233`：前者已提交 `d7914afd` 扩充 Codex 客户端→非 Codex executor 的已知整数字段映射，新增 notes/history/memories/web/collaboration 的精确嵌套路径；后者近期 WS/身份增量不定义该修正。目标此前完成 CX-D3 第一批，但只按少数工具和顶层属性匹配，且递归 namespace 时不核对 namespace 名称。`notes__read_file.start_line.anyOf[0]` 仍为 `number`、任意 namespace 的 `wait_agent.timeout_ms` 可能误变 `integer`；固定正反例旧实现先红。现扩充参考列出的静态工具/字段路径，按 namespace 组合名称，只沿白名单中的对象/数组位置改 `type`，保留 schema 深度和容量门禁。官方 Codex UA、非 Codex Provider、Codex 路由三重范围不变；普通数值、未知工具/namespace、参数内容、Codex OAuth 原生目标和非官方客户端不动。不改 OAuth endpoint/header、Account/Provider/Share 单绑定、同账号恢复、CX-N13、Images/WS prewarm disabled 决策或 receipt schema v1/revision 1。离线 schema 不证明各目标上游接受性；五份真实 operation receipt、当前未提交工作树 committed-target observation 和最终整体 review 仍缺。不做 UI 自动化或部署测试；本轮收口后下一类别为 Cursor。

验证收口：嵌套 `anyOf`、web 数组路径与 collaboration namespace 正例，以及未知 namespace、普通数值字段、非官方客户端和 Codex executor 反例均通过；本次续跑 Codex 定向 Rust 3/3、`cargo check -q` 与严格 Clippy `--all-targets -D warnings` 通过。此前同一工作树的完整 Rust 为 library 3599 passed / 1 ignored、API 合同 124/124、另两项集成各 1/1；Codex 私有离线夹具 205/205、全量后端 Node audit/smoke 1909/1909，格式、冻结参考差分、coverage、合同、文档索引和差分空白检查均通过。真实账号 receipt 属于后续独立验收，不作为本 goal 本地实施完成的阻断条件；未提交工作树仍需在最终证据复核中如实标注，整体 review 尚未完成。没有运行 UI 自动化或部署测试，本轮未提交、未推送。

### 18.298 Cursor 当前提交态与本地计划收口复核

2026-10-14，按循环只处理 Cursor。`Cursor/AGENTS.md` 首选的 `OmniRoute` 当前 `HEAD=443d66996d69d7ecf887fd61158404a3cca1b192`，与既有冻结点相同；22 项未提交改动仍未触及 Cursor 执行器、协议、工具桥接、图片或会话文件，全部排除。冻结 Cursor reference-delta 的十个 legacy 字段、八条不可变 observation 与 `CUR-N2` 无 wire 差分复核继续成立。逐项回看参考 `cursor.ts` 的 Connect JSON 错误、空终态、KV/Exec 事件、工具终态和会话清理，与目标的 `agent_driver`、`agent_proto`、`session`、`request_builder`、`image` 现行实现及 §18.250、§18.258、§18.282、§18.290 后续修正：没有发现新的已提交参考行为缺口。参考在部分输出后把内嵌错误当作干净终止的宽松做法不迁入；目标保持显式失败和固定 Account/Provider/Share 绑定。故本类别无新增生产代码，计划内可离线实施项维持已完成；OAuth/API-key 两条真实 receipt 仍如实标记 `live_pending`，但采集不属于本 goal。未提交工作树的 committed-target observation 只能等提交态证据复核，最终整体 review 尚未完成。

本轮验证：Cursor Rust library 定向 343/343、API 合同 124/124、Cursor 私有 receipt 离线测试 95/95、冻结参考差分 `--check-sources`、Server Provider coverage/UI matrix 和 `git diff --check` 均通过。以上不证明厂商真实接受性，也不代表新的全量 Rust 运行；没有执行 UI 自动化或部署测试，本轮未提交、未推送。下一类别为 Grok。

### 18.299 Grok Responses SSE 流首 BOM 不得吞掉首个事件

2026-10-14，按循环只处理 Grok。首选且干净的 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f` 已提交 `responses_response.go::normalizeResponseStream` 和 `responses_advanced_test.go::TestResponsesStreamAlwaysStripsBOMAndDoomLoopControlEvents` 会在兼容流边界移除 UTF-8 BOM；次选 `sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 的六项未提交 Codex 修改排除。参考不证明目标 direct-XAI OAuth rail 实际发送 BOM，但流首 BOM 是确定的 SSE 解析边界。目标 Grok SSE 包装层原样下传 BOM，紧贴首个 `data:` 时共享解码器将该字段当作未知字段，唯一 `response.completed` 可丢失；固定分片反例在旧实现先红。现仅在 Grok OAuth Responses SSE 流首探测最多三个字节，完整 BOM 才移除；未匹配前缀、流中间 BOM 和 EOF 不完整前缀保持原样，交给主协议门禁。探测缓冲纳入同一请求内存预算，搜索/质量观察和主终态仍按原规则。不改出站 wire、HTTP JSON/原生 WS、Account/Provider/Share 单绑定、同账号恢复、GR-N4 版本/header、remote compaction disabled 或 receipt schema v1/revision 1。`PROTOCOL_EVIDENCE.md` 与 Grok Provider 文档已同步；真实账号 receipt 是本 goal 外的后续验收，状态继续 `live_pending`，最终整体 review 未完成。

验证收口：完整 BOM 在任意两块边界均被移除，主 Responses 检查器确认唯一完成终态；非流首匹配前缀、流中间 BOM 与 EOF 半截前缀不被静默删除。`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216 cargo test -q` 全通过：library 3600 passed / 1 ignored、API 合同 124/124、另两项集成各 1/1。Grok 私有 receipt 离线测试 159/159、冻结 Grok reference-delta `--check-sources`、Provider coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings` 与差分空白检查均通过。完整 `scripts/static-checks.sh` 含 UI 自动化，按禁令未运行；没有做部署测试，本轮未提交、未推送。下一类别为 Kiro。

### 18.300 Kiro/Amazon Q Compact 禁用门禁覆盖两种入口与流式矩阵

2026-10-14，按循环只处理 Kiro。首选且干净的 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` 的 `responses_compaction.rs` 把末尾唯一 `compaction_trigger` 作为独立 RemoteCompact 操作，内部强制非流摘要并另行映射 compact 输出；这再次证明普通生成 executor 不能代替 Kiro Compact。目标已在 `forward_with_attempt` 发网前调用 KI-N3 禁用门禁，但既有零发网回环只覆盖显式 `/compact`。现扩充同一真实转发入口的 decoy 矩阵：Kiro 与 Amazon Q 分别验证 `/compact` 和普通 Responses 末尾 `compaction_trigger`，每种再覆盖 `stream=false/true`，八个请求均稳定 400，catalog、token 和 inference decoy 合计零请求。生产代码、出站 wire、Account/Provider/Share 单绑定、同账号恢复、KI-N5 usage shadow、shared cache 与 receipt schema v1/revision 1 均不变。此项只加强 KI-N3 P0 的离线 fail-closed 证明；P1 的专属 Compact executor 仍不启用，厂商真实 receipt 另行验收，不能将禁用测试冒充 Compact 能力通过。最终整体 review 尚未完成。

验证收口：扩充后的 KI-N3 回环 1/1，Kiro Rust 定向 228/228、八路私有 receipt 离线测试 492/492；`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216 cargo test -q` 全通过：library 3600 passed / 1 ignored、API 合同 124/124、另两项集成各 1/1。冻结 Kiro reference-delta `--check-sources`、Provider coverage、`cargo fmt --check`、严格 Clippy `--all-targets -D warnings` 与差分空白检查通过。完整 `scripts/static-checks.sh` 含 UI 自动化，按禁令未运行；没有做部署测试，本轮未提交、未推送。下一类别为 Qoder。

### 18.301 Qoder 首选参考门禁重核

2026-10-14，`Qoder/AGENTS.md` 仍只推荐优先参考 TokenRouter。其链接目标 `/data/projects/proxy/TokenRouter` 当前工作树已删除根目录 `AGENTS.md`，从该仓根目录到 `backend/internal/upstream/qoder/` 也没有其他适用的 `AGENTS.md`；因此 §17.9 所记的 `project-doc` 阻断不再适用于**当前工作树**。删除仍是未暂存的 ` D AGENTS.md`，`TokenRouter@c25dbf0cfa5a806460ed0fbc5c43a55797148537` 的已提交树仍含旧文件；不可把删除说成提交态事实，文件恢复时须重核指令。既有 `QODER-SKILL-GATE-2026-09-28` 是历史观察，不改写。当前已运行只读 `node scripts/audit/audit-qoder-reference-delta.mjs --check-sources` 并通过；它只复核冻结的 `TokenRouter@7faf9469bc695` 对象，不证明 `6d676f1d100e11f2f068949f5779e960c862079c..c25dbf0cfa5a806460ed0fbc5c43a55797148537` 的 Qoder 业务增量无差异。该区间含大量 Qoder 实现、模型目录与 gateway 改动，需继续按已提交对象逐项补审，再决定是否修目标实现或追加新证据。

真实账号 receipt 采集与厂商验收不在本 goal 内；Global OAuth、Global PAT、CN OAuth 的 `live_pending` 继续如实保留，也不因离线补审通过而启用未验证能力。当前 Qoder 增量补审及最终整体 review 均未完成；本节只是移除已失效的本地技能门禁，不是 Qoder 类别收口。

### 18.302 Qoder committed-source 补审首批差异与 Responses 续接缺口

2026-10-14，只处理 Qoder。参考 `TokenRouter@7faf9469bc695` 的已提交 `backend/internal/service/qoder_gateway_service.go` 已有 `previous_response_id` 解析、响应 ID→会话别名、追加式会话计划；当前 `TokenRouter@c25dbf0cfa5a806460ed0fbc5c43a55797148537` 的已提交 `backend/internal/upstream/qoder/{payload.go,conversation.go,execute.go}` 将它迁至新模块，并在 `Execute` 的 Responses 路径继续启用。目标 `src/proxy/transforms.rs::openai_responses_to_chat_with_reasoning_effort` 生成 Chat 时不保留 `previous_response_id`，`src/proxy/forwarder.rs::forward_qoder` 与 `src/proxy/providers/qoder/mod.rs::prepare_canonical_request` 只见转换后的 body，也没有 Qoder 续接别名；因此当前 Codex Responses 客户端声明该字段时可被静默当成新会话。这是协议语义缺口，不可用现有 Qoder 111 项定向 Rust 和 281 项私有 receipt 离线测试通过来宣称覆盖。

**QD-N3 待实施**：先在 Qoder 原始 Responses 入口固定流/非流反例，证明 `previous_response_id` 不得静默丢失；随后按本 Server 的单账号边界实现精确响应 ID→COSY 会话映射，作用域包含 Share、用户、Provider revision/runtime、Account 身份/代际与实例、站点、credential rail、模型，状态须有 TTL、条数和内存上限。仅在唯一终态与 EOF 且输出成功后发布下一 ID；缺失、过期、歧义、身份漂移或续接所需历史不可用时发网前明确失败，不跨账号/站点/rail fallback，不把客户端 ID 裁剪成另一个身份。回环至少覆盖首轮→第二轮只追加新 input、工具结果、系统/工具继承、错误/取消不发布、并发冲突与两代际隔离，并逐个核对 Claude/Gemini 和无续接 Responses 正例。若实现前需要暂时阻断该字段，应把显式拒绝仅作为中间安全门槛，不能冒充 QD-N3 完成。当前不启用任何未经证据支持的新 COSY capability，三 rail `live_pending` 不变。

同区间其他已定位差异：`5ec14856e` 移除静态目录隐式白名单、`3bb44a6d3` 把 Qoder 1.24.2 模型属性和管理员覆盖接入请求，目标已有按绑定账号实时目录的精确启用门禁、同站别名和保守能力矩阵，不能用较新版本的静态值覆盖冻结 1.1.32 oracle 或放宽权威空目录；`4440740a5` 区分上游自报模型与合成的下游别名，目标 Qoder 尚无可信自报模型输入，不能把合成模型写作厂商观察；`871edf920` 将流式上游执行与客户端断连分离、保留内部终止以收集尾部 usage，目标目前由下游 body 拥有上游流，断连会走中断结算。后者需进一步核对后台收集、请求超时、资源预算和单绑定守卫的完整生命周期，不能直接照搬脱离取消的 Go context。以上仍是补审中的差异分类，不是当前 HEAD 全部 Qoder/gateway 改动的审计收口。

本轮只读验证：冻结 Qoder reference-delta `--check-sources` 通过；`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216 cargo test -q qoder` 为 library 111/111、API 合同筛选 1/1；`node --test scripts/audit/qoder-real.test.mjs` 为 281/281；计划文件 `git diff --check` 通过。没有运行真实账号、UI 自动化或部署测试，没有提交、推送。QD-N3 与断连结算差异尚未实施，不能把上述现有检查当成新能力证明。

### 18.303 Qoder Responses 未实现续接的生成前失败关闭

2026-10-14，只处理 Qoder。先在真实 Qoder HTTP 转发入口加入 Global OAuth、CN OAuth、Global PAT × 流/非流六组未知 `previous_response_id` 反例；旧实现第一组返回 200，证明 Responses→Chat 转换静默丢弃续接声明并照常生成。现仅在 Qoder Codex Responses 的原始 JSON 已由 adapter 解析、但尚未转换为 Chat 前检查该字段：缺失和 `null` 不变；非空、至多 512 字节、无首尾空白的字符串因为当前没有作用域化别名而固定返回 409 `response_context_unavailable`；非字符串、空值、边界空白和超长值固定返回 400。六组均要求生成和 refresh 请求为零，合法无续接请求仍走原路径。错误不回显客户端 ID，其他 Provider/Surface 不进入此门禁。`PROTOCOL_EVIDENCE.md` 和 Qoder Provider 文档已同步。

这是 QD-N3 的**中间安全门槛**，不是完整续接：当前任何非空 ID 都会被拒绝；后续仍须按 §18.302 实现有界响应 ID→COSY 会话、工具结果配对、成功终态发布与身份代际隔离，并以首轮→第二轮回环证明真实续接。出站 COSY wire、三 rail 单绑定、401 预算、唯一终态+EOF 与 receipt schema 不变；真实账号验收在本 goal 外且 `live_pending` 不提升。没有做 UI 自动化或部署测试，本轮不提交、不推送。

验证收口：未知续接 ID 的实际 HTTP 回环在旧实现先返回 200；预检后六组 rail × 流式矩阵全部 409 且生成/refresh 为零，畸形 ID 单测也通过。Qoder 定向 Rust 113/113；`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216 cargo test -q` 全量为 library 3602 passed / 1 ignored、API 合同 124/124、另两项集成各 1/1。冻结 Qoder reference-delta `--check-sources`、Qoder CLI oracle、Server Provider 合同/coverage/UI matrix、transform coverage、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings` 与差分空白检查均通过。此前同一工作树的 Qoder 私有 receipt 离线夹具 281/281 不覆盖新增续接语义；没有运行真实账号、UI 自动化或部署测试。QD-N3 完整续接与 TokenRouter 当前 HEAD 全量差分补审仍待继续。

### 18.304 Qoder 续接别名缓存与并发所有权准备

2026-10-14，继续只处理 Qoder。目标新增尚未接入生产转发的响应别名缓存，以当前绑定 runtime scope、Share、用户命名空间、精确模型键与精确响应 ID 组成摘要键；scope 已包含 Provider revision/runtime、Account 身份与代际/实例、站点和凭据 rail。缓存限制为 2 小时、1024 项、8 MiB 总量和 64 KiB 单项，超限拒绝或淘汰最旧项；保存 COSY session ID、system 指纹、工具名及待配对调用。新增原子领取操作，同一别名即使并发也只能由一个续接请求取得，避免两次追加同一 COSY 会话。作用域、过期、冲突、容量、淘汰及并发领取三项单元测试均已通过。当前没有把该缓存接入 Qoder 请求/响应链路，原 `previous_response_id` 409 门禁仍生效，不宣称 QD-N3 完成。

复核首选参考当前已提交 `conversation.go`：Responses 续接可只提交新增 input，省略的 system/tools 从既有会话继承；函数结果必须与明确的调用配对。目标接入时需要把上一响应的未完成调用和本次输出配对，验证显式 system/tools 与缓存状态一致，并确保流式只在真实 EOF、唯一终态和下游完成后发布别名。参考 `871edf920` 的流式脱离客户端取消只用于有界尾部收集，本 Server 不应直接照搬其上下文所有权；断连结算与当前 HEAD 其他 Qoder/gateway 差分仍需后续补审。真实账号验收属于本 goal 外的独立步骤，三条 rail 保持 `live_pending`。

别名不能使用厂商重复或缺省的 Chat ID。目标现只在 Qoder Codex Responses 路由为每次请求生成随机下游 ID，并在 SSE decoder 规范化时统一覆写 Chat chunk 的 ID；非流聚合与流式 Responses 终态由同一 ID 派生，其他 Surface 不变。固定上游始终返回 `chat-qoder-fixture` 的三 rail × 流/非流回环，各连续两次请求均得到不同的 `resp_` ID，且不泄漏上游 fixture ID。该步骤仅建立可发布别名所需的唯一响应身份；尚未发布任何别名或接受续接请求。新增回环 1/1、`cargo fmt --check` 和先前的 `cargo check -q` 通过；完整续接仍待实施，定向/全仓验证须在接线后重新运行。

本轮离线验证收口：Qoder 定向 Rust library 117/117、API 合同筛选 1/1；完整 `CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216 cargo test -q` 为 library 3606 passed / 1 ignored、API 合同 124/124、另两个集成目标各 1/1。冻结 Qoder reference-delta `--check-sources`、文档索引、Provider coverage、`cargo fmt --check`、严格 Clippy `--all-targets -D warnings` 和差分空白检查通过。未运行真实账号、UI 自动化或部署测试；未提交、未推送。QD-N3 完整续接与当前 HEAD 全量差分补审仍未完成，最终整体 review 也未完成。

### 18.305 Qoder Responses 两轮续接接线与隔离回归

2026-10-14，继续只处理 Qoder。已将 §18.304 的有界响应别名缓存接入 Codex Responses 转发：保留转换前原始 `previous_response_id`，只读取得当前账号已有的 session/catalog，按 runtime、Share、用户、上游模型键和精确响应 ID 查找，再核对原始下游模型名。首次请求使用独立 COSY conversation session；命中别名的第二轮只追加本轮 input，省略的 system/tools 从缓存继承，显式改变指纹、孤儿工具结果或与上一轮调用不匹配的 ID 在发网前拒绝。准备成功后原子领取，重复或并发续接不能向同一 session 追加两次；未知、过期、账号代际/凭据、Share、用户及模型漂移均失败关闭。非流在完成响应通过校验后发布新 ID；流式在唯一终态、上游 EOF 和下游继续消费完成事件后才发布，取消或失败不发布。不改 COSY endpoint/header/签名、三 rail 单账号绑定、同账号 401 预算或 receipt schema。

测试夹具中含 `finish_reason=tool_calls` 的帧后原又发送第二个 `[DONE]`，这违反现有唯一终态规则；删除重复终态后，工具结果续接回环通过。作用域回归还暴露单模型策略把不同客户端模型名映射到同一上游键时可误用别名；现在缓存同时保存原始下游模型名并在发网前精确核对，不放宽隔离断言。Global OAuth、CN OAuth、Global PAT × 流/非流的首轮→次轮、工具结果、取消、Share/用户/模型/账号漂移以及并发领取共六项 Responses 定向测试全通过；Qoder Rust 定向 library 123/123、API 合同筛选 1/1。完整 `CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216 cargo test -q` 为 library 3612 passed / 1 ignored、API 合同 124/124、另两个集成目标各 1/1。`PROTOCOL_EVIDENCE.md` 与 Qoder Provider 文档已按当前行为更新，生成类 coverage 未手改。

补充验证：冻结 Qoder reference-delta `--check-sources`、Qoder 私有 receipt 离线夹具 281/281、`cargo fmt --check`、`cargo check --tests -q`、严格 Clippy `--all-targets -D warnings`、Provider coverage、文档索引和差分空白检查通过。这是 QD-N3 的离线实现证据，不是厂商验收或 Qoder 类别收口：TokenRouter 当前 HEAD 剩余 committed-source 差分、断连结算与最终整体 review 仍待核对。真实账号 receipt 采集明确不属于本 goal，三 rail 继续 `live_pending`，不做 UI 自动化或部署测试。本轮未提交、未推送。

### 18.306 Qoder 候选终态、上游 EOF 与断连账务

2026-10-14，继续只处理 Qoder。只读核对 `TokenRouter@c25dbf0cfa5a806460ed0fbc5c43a55797148537` 的 Qoder `execute.go` 与 `871edf920` 的服务端 abort／客户端取消分离：参考会在客户端断连后受限地继续收集上游 usage，但它持有独立 Key 租约与后台执行所有权，本 Server 不直接移植其 detached context。目标 Qoder decoder 虽然直到上游 EOF 才承认成功，原流转换器却能把候选 `finish_reason` 提前转换成 Claude `message_stop` 或 Codex `response.completed`；账务收尾又排在最终 `yield` 后。固定回环旧实现中，Global OAuth Claude 客户端取到 `message_stop` 立即断连被误记为 `client_cancelled`；候选终态后迟到错误还可能在成功事件已外发后才暴露。

现仅在 Qoder 流式转发边界暂存候选终态开始的下游输出，正文继续按原规则流出；暂存额外纳入请求内存预算。只有唯一终态、上游 EOF、runtime 身份与转换收尾都通过，才交付暂存的完成事件，并在最终 chunk 交付前完成成功账务。终态前断连仍由 guard 记中断，尾部错误／超时／预算不足仍失败关闭。Codex Responses 别名继续等客户端在完成事件后继续消费才发布：最终 chunk 到手即断连可算已完成，但该 ID 不可续接。Global OAuth、CN OAuth、Global PAT × Claude/Codex 的最终 chunk 断连和候选终态后错误两组新回环均通过；Qoder Rust 定向 library 125/125、API 合同筛选 1/1。共享 Claude 错误帧在 `event: error` 后仍发送语法性的 `message_stop`，测试要求它只出现在错误之后且成功 `message_delta` 不得提前外发，不把该错误收尾当成成功。COSY 出站 wire、401 预算、Account/Share 绑定、其他 Provider 和 receipt schema 均不变。

同一已提交对象区间的 Qoder 目录差分复核：`5ec14856e` 删除静态目录隐式白名单、`3bb44a6d3` 从较新模型目录注入能力已按 §18.302 保守分类；`4440740a5` 只新增自报模型不应从合成 alias 推断的回归，目标没有可信自报字段；`23e7fdbe4` 移除未使用的非流空白 keepalive；`4b00ccbc5` 迁移测试和不适合本 Server 的跨 Provider 切换入口；`eab81c2c4` 的逆序遍历、map 复制和 min/max 等价改写，以及其余注释、声明顺序、命名整理均不提供新 Qoder wire 证据。相关 gateway Qoder 命名与模型映射增量仍需按入口补审，不能把本段写成当前 HEAD 全量收口。真实账号 receipt 明确在本 goal 外，三 rail 保持 `live_pending`；最终整体 review 未完成，不做 UI 自动化或部署测试，本轮不提交、不推送。

### 18.307 Qoder 完成事件到手即续接的发布边界

2026-10-14，继续只处理 Qoder。§18.306 的初版把 Codex Responses 别名发布排在最终 `yield` 之后；客户端按事件流常规做法在收到 `response.completed` 后立即开始下一轮、没有额外 poll HTTP EOF 时，三 rail 固定回环的首个 Global OAuth 样本先返回 409，说明“已完成却不能续接”。现在只在 Qoder 的上游唯一终态、EOF、runtime 身份、输出转换和待配对工具调用全部通过后，于最终事件交付前发布下一别名；发布失败先记流式失败并发送失败事件，不向客户端交付 `response.completed`。成功账务也在同一最终交付边界提交。终态前取消不会运行发布，终态后的立即续接可命中同账号原 COSY session；不复制 TokenRouter 的账号池或客户端断连后后台推理所有权。先前 §18.305～18.306 所记“完成事件后额外 poll 才发布”的时序已由本节取代，三 rail 的真实账号验收仍在本 goal 外且维持 `live_pending`。

最新代码验证：`cargo fmt --check`、严格 `cargo clippy --all-targets -- -D warnings`、冻结 Qoder reference-delta `--check-sources` 与 `git diff --check` 通过；`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216 cargo test -q qoder` 为 library 125/125、API 合同筛选 1/1。此前同一实现的完整 Rust library 3614 passed / 1 ignored、API 合同 124/124 与另外两个集成目标各 1/1，不能以本次定向复跑替代下一轮整体验证。没有运行真实账号、UI 自动化或部署测试。

### 18.308 Qoder 首选参考的 gateway 入口补审

2026-10-14，继续只处理 Qoder。只读按已提交对象比较 `TokenRouter@6d676f1d100e11f2f068949f5779e960c862079c..c25dbf0cfa5a806460ed0fbc5c43a55797148537` 的 Qoder 专属 app、gateway/httpapi、gateway/provider、gateway/text 入口，并与目标 `src/proxy/providers/qoder/mod.rs`、`src/proxy/qoder_runtime.rs` 及 `src/proxy/forwarder.rs` 对照。参考当前工作树仍是未暂存 ` D AGENTS.md`，HEAD 中旧文件仍在；本次只读补审不把工作树删除冒充提交态事实，恢复文件时重核指令。

直接影响 Qoder 的差分可归为三类。`3bb44a6d3` 将统一模型目录的属性解析接到 Qoder runtime，并可按管理员配置改变上下文及思考配置；它依赖参考的较新 1.24.2 模型数据，目标则坚持冻结的 1.1.32 CLI oracle、绑定账号实时启用目录和精确 `model_config`，不能因参考新增属性而扩大能力。`5ec14856e`、`d196e2371` 和 `68e47296f` 调整默认目录、已配置模型扫描及模型映射 API；目标已有绑定账号的权威空目录门禁与显式 alias 解析，未发现需据此放宽的 Qoder 路由。`a3d7407d3` 给参考的异步完成记录任务包装请求上下文；目标在 Qoder 成功终态交付前完成本地账务决策，不迁入参考的异步 worker/Key 租约。参考 HTTP 入口的模型属性错误展示与 `QoderRequestMetadata` 提取、请求生命周期导出命名、`errors.AsType`、Endpoint 同型化、测试迁移和大量注释重排，不形成新的 COSY wire 或本 Server 的单账号能力证据。`593de6d11` 的 Qoder 图片计价回退是参考商业计费路径，不可移植为目标的 Qoder 媒体能力。

这完成了上述 Qoder 命名入口的直接行为差分分类，**不是**整个 gateway 共享执行、完成与错误策略的 HEAD 差分收口；后续需只挑实际可达 Qoder 的共享路径核对，再决定是否产生新反例或关闭类别。§18.305～18.307 的 Responses 续接和终态修复仍以目标 HTTP 回环为证，不由参考重构推定真实厂商接受性。真实账号验收在本 goal 外，Global OAuth、Global PAT、CN OAuth 均保持 `live_pending`；最终整体 review 未完成，不做 UI 自动化或部署测试。本轮未提交、未推送。

### 18.309 Qoder 可达共享路径与旧审计缺口

2026-10-14，继续只处理 Qoder。按当前 `TokenRouter@c25dbf0cfa5a806460ed0fbc5c43a55797148537` 的调用链，Chat 进入 `gateway/qoder.go`，兼容 Messages/Responses 进入 `gateway/text/qoder_compatible.go`；实际推理均进 `upstream/qoder/execute.go`，再到同目录的独立 SSE/协议转换。通用 `gateway/text/responses.go` 与 `gateway/forward/conversion_sse.go` 的 OpenAI/Messages 修复不是这条 Qoder 输出路径，不能把其宽松终态或共享转换器当成 Qoder 行为。完成记录可达 `gateway/provider/completion_snapshot.go`、`gateway/completion/{record,usage_writer}.go`；`2211057d3` 将显示请求 ID 与结算去重键拆开并增加请求详情关联，`4440740a5` 新增上游自报模型投影，`a3d7407d3` 调整异步记录上下文/请求详情更新，`593de6d11` 保留缺价媒体计量单位。这些是参考的多 Key 商业记录语义；目标没有可信 Qoder 自报模型或相同结算组件，现有 Qoder 成功/中断记账及单 Share/Account 守卫须以本仓库回环和整体 review 验证，不能因参考重构直接迁入。`871edf920` 的断连后有界尾部收集已在 §18.306 按所有权边界处理。

复查 §17.9 还发现**更早** `TokenRouter@7faf9469bc6957716923b5b4a98665c0fb9715e0..6d676f1d100e11f2f068949f5779e960c862079c` 当时受旧技能门禁而未审，不能仅凭 §18.302～18.308 的 `6d676f1..c25dbf0` 补审宣告当前 HEAD 全量收口。该旧区间主要把旧 `service/qoder_gateway_service.go` 拆到 `upstream/qoder` 与原生 gateway；Git rename 对比显示 `client.go` 96%、`models.go` 98%、`oauth.go` 97%、`site.go` 97% 保留。已逐项复核这些迁移文件：COSY client 删除未使用的无 context 包装与单事件便捷包装，站点/模型改注释，OAuth 的 PKCE 由同样的 32 随机字节、无填充 base64url 和 SHA-256 challenge 改为共用 helper，未见相应 wire 值变化。`f230af1db`、`d7ae0aa53` 在 Qoder 入口改分组/商业价格及额度投影，不是单账号 COSY wire。旧 service 的 conversation、payload、stream converter 与新模块之间仍有大量跨文件搬迁，后续要按会话、请求构造、SSE/错误和终态四条可达路径补完语义对照；本段只是把遗漏区间重新纳入审计，并未给出全量 no-wire 结论。

旧区间首批跨文件逐项对照：旧 `planWithOptions` 与新 `QoderConversationStore.PlanWithOptions` 均按 system/tools/message 指纹判断前缀或追加、在接受后暂存且仅回滚本次版本；旧 Responses 解析与新 `ParseQoderResponsesPayload` 均保留 `previous_response_id`、生成响应 ID 并把新增 input 交给会话规划。这说明 §18.302 发现的目标续接缺口并非只由较新 HEAD 创造。旧 `streamQoderEvents` 与新 `StreamQoderEvents` 在处理 `IsDone` 时都提前返回，未等待真实上游 EOF；目标已实施的唯一终态+EOF 门槛因此必须继续独立保留，不能以两版参考都接受作为放宽理由。旧 handler 的 401/403 可刷新、`112`/`115` 不刷新与 429/5xx 可切换分类，在新 `MayRefreshAttempt`/`MaySwitchCompatibleAttempt` 中也保留；目标仍只允许绑定账号内恢复，不迁移参考的跨 Provider 切换。以上是已核对的核心路径，不等于旧区间每个输出/错误分支已收口。

本项只读检查，没有修改生产代码，也没有以外仓作为构建或测试输入；真实账号、UI 自动化和部署测试均未运行。三条 Qoder rail 保持 `live_pending`，最终整体 review 未完成。

### 18.310 Qoder 参考门禁与流式失败的部分用量

2026-10-14，核对当前文件系统：`Qoder/AGENTS.md` 仍推荐优先查看 TokenRouter；该参考仓根目录 `AGENTS.md` 在工作树中是未暂存删除（` D AGENTS.md`），Qoder 源码路径下没有其他适用的 `AGENTS.md`。故旧文件要求先加载 `project-doc` 的门禁不再限制**当前工作树**的只读协议研究；HEAD 仍含旧文件，恢复时必须重核。历史 §17.9 的阻断记录不改写。目标仓 `AGENTS.md` 的外仓只读证据、协议文档核对等约束继续适用，不能把门禁解除解读为参考仓可参与构建或运行。

旧 `service/qoder_gateway_service.go` 的 Chat、Claude、Responses 三种流式 writer 在已观察到 usage 后发生读取／转换错误时返回 `nil, err`；新 `upstream/qoder/stream_conversion.go` 三种 writer 将 `HasUsage` 记入结果，并在错误时通过 `qoderPartialStreamResult` 保留“已有输出且有 usage”的部分结果。这是迁移区间的实质性失败账务改进，不是新的 COSY 出站 wire。目标 `finish_qoder_stream_failure` 已从累计器取出已观察 usage，以失败状态写 usage log、Share 调用和 Provider 结果。现有候选终态后迟到上游错误回环补充断言：Global OAuth、CN OAuth、Global PAT × Claude/Codex 六组均保留 `2/1/3` input/output/total tokens，`stream_status=upstream_error` 且 outcome 非成功，也未向下游交付 `response.completed`；定向 `cargo test -q qoder_late_error_after_terminal_never_exposes_success_before_failure` 为 1/1。此次只强化测试和证据，无生产代码改动；读失败等其他分支以及旧迁移区间的会话／请求／终态差分仍待补审，不宣告 Qoder 类别收口。

真实账号验收不属于本 goal；Global OAuth、Global PAT、CN OAuth 继续 `live_pending`。最终整体 review 未完成，不做 UI 自动化或部署测试，本轮不提交、不推送。

### 18.311 Qoder 迁移区间的会话／请求路径与上游读取失败回环

2026-10-14，继续只处理 Qoder。只读对照 TokenRouter 已提交 `7faf9469bc6957716923b5b4a98665c0fb9715e0..6d676f1d100e11f2f068949f5779e960c862079c` 的旧 `service/qoder_gateway_service.go` 与迁移后的 `upstream/qoder/{conversation,payload,execute,stream_conversion}.go`。`planWithOptions` 到 `PlanWithOptions` 保留 system/tools/message 指纹、Responses 只追加 input 的续接、接受状态提交和失败回滚；`parseQoderResponsesPayload` 到 `ParseQoderResponsesPayload` 仍读 `previous_response_id`。请求组装保留独立 request/session/request-set ID、`chat_record_id=request_id`、站点版本、模型配置、system/tools、消息和最后文本块的 ephemeral cache-control；迁移本身未显示需在目标改写的 COSY 请求字段。会话键从参考旧版的 account-scoped 改为新版 provider-scoped，属于参考多 Key 架构的作用域变化；目标继续以绑定 Account 身份/代际、Provider runtime、Share、用户、站点和 rail 做更严格隔离，不把参考作用域缩小移植进来。

流式 writer 的已观测部分用量改进已在 §18.310 分类。为补其“网络读取失败”分支，在目标 Qoder HTTP 回环中加入上游先发正文、再发权威 `2/1/3` usage、最后中断读取且不发终态的夹具；首次夹具错误过早发生于响应建立前，延迟第三帧后才命中预期的已提交流路径。Global OAuth、CN OAuth、Global PAT × Claude/Codex/Gemini 九组均得到部分正文，usage log 保留 `input=2/output=1/total=3`、`stream_status=upstream_error`、outcome 非成功，只发出一次生成请求且不触发 refresh；Codex 均未交付 `response.completed`。Codex 三 rail 还用已交付的 `response.created` ID 立即请求下一轮，均在发网前返回 409，证明失败流没有发布续接别名。§18.310 的“读失败待补审”由此关闭；此项只新增测试，生产代码、COSY wire 和 receipt schema 不变。`cargo test -q qoder_stream_read_failure_preserves_observed_usage_without_success` 1/1；最终 Qoder Rust 定向 library 126/126、API 合同筛选 1/1；冻结 reference-delta `--check-sources`、文档索引、`cargo fmt --check` 和差分空白检查通过。`PROTOCOL_EVIDENCE.md` 与 Qoder Provider 文档已核对，无新行为需要改写；生成 coverage 未手改。

旧迁移区间的其他输入转换、输出终态及可达错误分支，以及较新区间尚未收口的 gateway 共享路径，仍需逐项完成；以上不证明 Qoder 类别或最终整体 review 完成。真实账号验收在本 goal 外，三条 rail 保持 `live_pending`；不做 UI 自动化或部署测试，本轮不提交、不推送。

### 18.312 Qoder 三种流式 writer 与事件循环的迁移差分

2026-10-14，继续只处理 Qoder。对 `TokenRouter@7faf9469bc695` 旧 `WriteQoderOpenAIStreamResponse`、`WriteQoderAnthropicStreamResponse`、`WriteQoderResponsesStreamResponse` 及 `streamQoderEvents`，与 `TokenRouter@6d676f1d100e11f2f068949f5779e960c862079c` 新 `stream_conversion.go` 的对应函数逐段文本差分。三个 writer 的正文、工具、reasoning、usage 映射和完成事件控制分支保留；除 Gin→OutputContext、兼容协议类型→原生协议类型及函数重命名外，可见的实质增量是显式 `HasUsage` 与错误时 `qoderPartialStreamResult`，已由 §18.310～18.311 的目标回环覆盖。事件循环的扫描、keepalive、`IsDone` 提前返回和错误分支在所比区间只作类型/命名迁移；旧 `pkg/qoder/client.go` 到新 `upstream/qoder/client.go` 的重命名差分也未改 `ParseSSELine`/事件归一化函数主体，仅删未使用的无 context/单事件便捷入口。再看 `6d676f1..c25dbf0` 的 parser 函数差分，`ParseSSELine`、内容块、工具和 usage 事件函数的相应 hunk 是说明注释/字段注释，未据此推导新增 wire。目标继续要求唯一终态及上游 EOF，不继承提前返回。此结论覆盖上述可达 writer、事件循环与 parser 控制逻辑，不替代对协议序列化器、错误提取和其余 gateway 路径的核对。

本节只读对照；没有修改 TokenRouter、目标生产代码或生成文档。真实账号验收仍在本 goal 外，三 rail 保持 `live_pending`；Qoder 类别及最终整体 review 尚未收口，不做 UI 自动化或部署测试，本轮不提交、不推送。

### 18.313 Qoder 三种输入解析与工具消息的迁移差分

2026-10-14，继续只处理 Qoder。逐段对照 `TokenRouter@7faf9469bc695` 旧 `service/qoder_gateway_service.go` 与 `TokenRouter@6d676f1d100e11f2f068949f5779e960c862079c` 新 `upstream/qoder/payload.go`：Chat、Responses、Claude 三种请求解析仍以同名字段取得模型、system、工具、token 上限、thinking、显式 session/prompt cache key 和 metadata；Responses 的 `previous_response_id` 与响应 ID 逻辑保持。三种消息解析、Responses 工具调用/结果配对、Claude 内容块、工具声明/名称映射、最终 COSY message 构造等对应函数的差分是 `apicompat`→原生协议类型、导出命名及调用名迁移，未见新增可移植的单账号 Qoder wire。相关旧/新请求结构体中这些实际读取字段与 JSON tag 也一致。

Claude 请求只借通用 `AnthropicToResponses` 转换后的 `Tools`：桥迁移将采样参数和 reasoning 规则改为 `RequestOptions`，但 Qoder 调用前已清空 `System`/`Messages`，之后只读取 `responsesReq.Tools`；两版 `convertAnthropicToolsToResponses` 的工具转换逻辑保持。较新 `3bb44a6d3` 的 Qoder payload 差分仅让参考模型目录/管理员覆盖改变 context 与 thinking 能力，已在 §18.302 按目标冻结 CLI oracle、实时目录与保守能力门禁分类；`eab81c2c4` 的逆序遍历、`maps.Copy` 是等价整理。目标 `src/proxy/adapters.rs` 先按 Claude/Codex/Gemini Surface 转规范 Chat，再由 `src/proxy/qoder_runtime.rs` 检查工具历史、续接和只支持的内容并组装 COSY payload；它不因参考宽松丢弃多模态内容而放宽失败边界。此项只读对照，没有新增生产代码。

至此旧迁移区间的主要会话、请求组装、输入转换与流式 writer/事件循环已经按可达路径分类；仍需继续核对非流输出聚合、错误提取/结算和较新 HEAD 的相关共享序列化路径，不能凭本节宣布 Qoder 完成。真实账号验收在本 goal 外，三 rail 继续 `live_pending`；最终整体 review 未完成，不做 UI 自动化或部署测试，本轮不提交、不推送。

### 18.314 Qoder 非流输出构造与嵌套错误分类

2026-10-14，继续只处理 Qoder。只读逐段核对 `TokenRouter@7faf9469bc695` 旧 `service/qoder_gateway_service.go` 的 Chat、Claude、Responses 非流处理和 `BuildQoderOpenAICompletion`、`BuildQoderAnthropicMessage`、`BuildQoderResponsesResponseWithID`，与 `6d676f1d100e11f2f068949f5779e960c862079c` 新 `upstream/qoder/{execute,stream_conversion}.go` 的对应逻辑。三路仍先收集 SSE 事件、转换客户端协议，再记录 usage、提交会话；三个构造函数的正文、reasoning、工具、stop reason 和 usage 映射保留，Responses bridge 由通用调用改为显式注入时间/随机源。`6d676f1..c25dbf0c` 在这些构造函数的差分主要是注释；未见新增可移植的 COSY 非流输出 wire。参考事件循环遇 `IsDone` 提前返回，目标的 `aggregate_qoder_nonstream` 则等待上游 EOF、唯一终态及 runtime fence，不能放宽。目标非流转换、别名发布与成功账务仍在最终响应提交前完成。

错误提取的可达差异是参考 `client.go::applyQoderErrorPayload` 可继续深入 `data` 并解析 JSON 字符串 message；其较新 HEAD 差分主要是注释。目标 `QoderUpstreamError::from_status_body` 原只看顶层、一层 `error`/`data`，两层 `data` 中的 `115`、message 和限额重置时间都漏掉，固定反例在旧实现先红。现对 `error`/`data` 最多深入 8 层；至多 64 KiB 的 JSON 字符串 message 只作为缺失 code/reset 的后备。外层非 null code 优先，未知 code 不能被内层 `115` 洗成限额，公开 code 仍只允许 `112`/`115`，message 脱敏和一次同账号 401 预算不变。此项不改 COSY 请求或成功输出，不借参考的多 Key 结算/断连所有权；真实账号验收在本 goal 外，三 rail 继续 `live_pending`。较新 HEAD 可达共享序列化与完整 Qoder 类别收口、最终八类 review 仍待完成，不做 UI 自动化或部署测试，本轮不提交、不推送。

验证：新增固定反例旧实现失败、修复后 1/1；Qoder Rust 筛选为 library 127/127、API 合同 1/1，其他筛选目标 0/0。冻结 Qoder reference-delta `--check-sources`、Server Provider 合同、Provider coverage、UI Provider 静态矩阵、文档索引、`cargo fmt --check`、严格 Clippy `--all-targets -D warnings` 与 `git diff --check` 均通过。本轮没有运行完整 Rust 全量、真实账号、UI 自动化或部署测试；不能以定向通过宣称最终整体 review 完成。

### 18.315 Qoder 当前 HEAD 可达共享执行、输出与完成路径

2026-10-14，继续只处理 Qoder。按 `TokenRouter@c25dbf0cfa5a806460ed0fbc5c43a55797148537` 的实际调用链，原生 Chat 经 `gateway/qoder.go`，兼容 Messages/Responses 经 `gateway/text/qoder_compatible.go` 和 `gateway/httpapi/qoder_compatible_attempt.go`，最终均由 `upstream/qoder/execute.go` 产生客户端协议输出。`gateway/output.go` 把 HTTP 字节提交与可重试的语义输出分开；已服务且有 usage 的失败先结算后结束，不再刷新或切换。`ForwardQoderAttempt` 只有同时满足 `Served`、`HasUsage` 才把失败的部分结果传给完成记录；兼容入口同步捕获结算输入、异步写商业 usage。目标则以单 Share/Account 绑定、下游成功事件交付前的账务提交，以及流式失败时的已观测 usage、失败 outcome 和不重试回环落实自己的所有权，不迁移参考的多 Provider/Key 选择、断连后继续推理或商业计费 worker。

对 `6d676f1d100e11f2f068949f5779e960c862079c..c25dbf0cfa5a806460ed0fbc5c43a55797148537` 的这些可达共享文件逐项核对：`gateway/qoder.go`、`gateway/output.go`、`gateway/text/qoder_compatible.go` 及 HTTP attempt/error presenter 的主体执行、提交和失败分支保持，主要增加注释、声明整理、`errors.AsType` 与 `QoderRequestMetadata` helper 提取。`unified_text_executor.go` 增加模型定价前检并投影自报模型；前者是参考资金准入，后者需要可信上游自报，不授权目标在冻结 CLI oracle 与绑定账号实时目录之外扩大模型能力。`gateway/provider/completion_snapshot.go`、`gateway/completion/{record,usage_writer}.go` 的显示请求 ID／结算去重键拆分、请求详情补录、自报模型及缺价媒体量保留属于参考多 Key 商业记录语义，已在 §18.309 分类；目标没有同构组件或可信 Qoder 自报字段。共享 OpenAI/Messages SSE 转换器仍不在 Qoder 输出调用链上。当前审查未找到新的可移植单账号 COSY wire，目标既有唯一终态+EOF、同账号一次 401 和 QD-N3 Responses 续接保持；本节不声称所有 Qoder 控制面迁移文件或最终八类 review 已完成。

本节只读比较，没有修改生产代码或外仓，也没有运行真实账号、UI 自动化或部署测试。三条 Qoder rail 继续 `live_pending`；本轮未提交、未推送。

### 18.316 Qoder 旧迁移区间的认证与编码原语

2026-10-14，继续只读比较 `TokenRouter@7faf9469bc6957716923b5b4a98665c0fb9715e0` 旧 `backend/internal/pkg/qoder` 与 `6d676f1d100e11f2f068949f5779e960c862079c` 新 `backend/internal/upstream/qoder` 的同名生产文件。`signature.go` 对应文件无文本差分；`auth.go` 仅删除不带 context 的 PAT/refresh 便捷包装；`encoding.go` 删除字符串便捷包装、测试专用 panic helper 和虚置 import 引用，`Encode`/`Decode`/`EncodeJSON` 主体不变；`session.go` 删除默认 Global/无显式 profile 的包装，站点 profile、COSY payload 与 AES 主体不变。`auth_status.go` 的 `AccountID`→`ProviderID`、`IsSubAccount`→`IsSubProvider` 是 Go 字段名迁移，JSON tag 仍分别为 `accountId`、`isSubAccount`，identity 取值仍用同一响应字段。旧 `local_auth.go` 搬至 `localauth` 子包，解密/JSON 读取仍相同，删除自动装配本地桌面身份的 helper；本 Server 的三 rail 由受控 Account 导入/device flow/PAT 建立，不应把本地桌面文件读取引入服务端。以上不形成新的 origin、签名、凭据轮换或 COSY wire 修改理由。

新拆出的 `authorization.go`、`credential_builder.go`、`refresh_exchange.go` 与 `quota_usage.go` 对应旧 service/provider 控制面逻辑，仍需逐项追踪其实际调用与旧实现，特别是 CN 身份完成、持久化后 generation fence 和 quota 显式零的业务边界。当前只是关闭上述同名原语文件的迁移差分，不宣布 Qoder 类别或最终八类 review 收口。真实账号验收在本 goal 外，Global OAuth、Global PAT、CN OAuth 继续 `live_pending`；不做 UI 自动化或部署测试，本轮未提交、未推送。

### 18.317 Qoder 旧迁移区间的 OAuth 完成与凭据交换

2026-10-14，继续只读追踪旧 `service/qoder_oauth_service.go::completeSessionOnce` 与新 `upstream/qoder/authorization.go::CompleteAuthorization`：CN 仍先验证 token、取 userinfo、调用 CN status 完成身份，并以 OpenAPI user ID 而非可能不同的 COSY account ID 查询可选组织信息；Global 仍允许 userinfo 查询失败后用 token response user ID 构造身份，并只写固定脱敏 warning。两版 token-info 组装均裁剪凭据、保留 site/refresh mode 和非零 RFC3339 expiry；这段搬迁没有改变 OAuth 站点、PKCE 或身份主数据优先级。目标 Qoder 的站点/rail 显式绑定、CN 完整身份闭环和刷新 receipt durable commit 门槛比参考更严格，不因搬迁回退。

旧 `service/qoder_token_refresher.go::Refresh/refreshIdentity/qoderTokenInfoCredentials` 与新 `upstream/qoder/refresh_exchange.go::Refresh/refreshIdentity/TokenInfoCredentials` 对应分支也保留：PAT 按原站点重建 job-token 身份；CN20 只走 CN OpenAPI refresh/userinfo/status；导入的 CN COSY 和 Global COSY 各用原 rail，缺 refresh token、缺 machine ID 或缺返回 security token 时拒绝；新身份字段裁剪，未轮换的 refresh token 仍可从原凭据保留。参考把 exchange 与保存者拆开，新 `provider/provider/qoder_refresh.go` 只合并凭据并返回 map，持久化由调用方的 refresh coordinator 执行；不能把仅 exchange 成功当作目标 Account 代际已安全轮换。目标的 pending receipt／generation fence 需继续以本仓库离线回环验收，不以参考多 Key cache 作为实现模板。当前没有发现需改 COSY/OAuth 出站 wire 的新差分；quota 迁移、持久化后缓存作废与当前 HEAD 控制面增量仍待进一步核对，Qoder 类别和最终 review 未完成。真实账号验收在本 goal 外，三 rail 仍 `live_pending`；不做 UI 自动化或部署测试，本轮未提交、未推送。

### 18.318 Qoder quota 显式零与服务端调度边界

2026-10-14，只读对照旧 `service/account_usage_service.go` 中的 `qoderQuotaProgressRaw.UnmarshalJSON`、`qoderJSONHasAnyField` 与新 `upstream/qoder/quota_usage.go`：两版都用独立 presence 位区分字段缺失、`null` 与数值零／布尔 false；`remaining:0` 不会被 `total-used` 覆盖，`available:false` 不会被推断为 true。新版主要把原有 quota wire 结构和归一化搬到 Qoder upstream 包，并补充说明性注释，未见新的 quota 字段选择或实际可用性证据。目标 `src/clients/oauth/quota.rs::parse_qoder_quota_update` 同样保留显式零，但不把个人账户的全零、缺少完整余额证据直接判为耗尽；只在各已存在 bucket 的剩余额可信且无正余额，并有 `isQuotaExceeded=true` 或正容量证据时设置限额。它还拒绝冲突 alias、负数和超容量，维持本 Server 单 Account 调度的保守策略。参考额度展示和多 Provider 冷却不授权目标改变站点／rail 或跳过实时目录；本项无生产改动。

仍需核对旧迁移区间的持久化／缓存作废调用链、当前 HEAD 控制面增量，以及 Qoder 收口前的完整目标回归；真实账号验收在本 goal 外，三 rail `live_pending`，最终八类 review 未完成。不做 UI 自动化或部署测试，本轮未提交、未推送。

### 18.319 Qoder 会话缓存、刷新持久化后的失效与停机所有权

2026-10-14，只读追踪 `TokenRouter@7faf9469bc695` 旧 `service/qoder_token_provider.go`、`qoder_gateway_service.go`、`token_refresh_service.go`、`token_cache_invalidator.go`，以及当前 `c25dbf0c` 的 `provider/qoder_sessions.go`、`provider/provider/{qoder_tokens,qoder_request_refresh}.go`、`provider/{refresh_attempts,refresh_post_actions,token_cache_invalidator}.go`。旧、新会话缓存都以完整凭据摘要和代际隔离 singleflight：较旧 `_token_version`／更新时间快照不能反向覆盖已观察到的新身份，`InvalidateAccount`→`InvalidateProvider` 接受权威快照时提升代际并淘汰旧 session，在途构建写缓存前复核代际。请求失败触发的刷新也保留“持锁则等数据库出现不同凭据摘要；有刷新结果用其快照，否则重读；无可用重读时仅作 ID 失效”的分支。后台刷新成功或已持久化但尝试超时／请求取消时，两版都先做缓存失效再同步调度快照；当前版将此序列拆为 `RefreshPostActions` 与组合 invalidator。新缓存另外由 activity 管理共享构建的停机取消／等待，旧版只有独立的 90 秒构建预算。这属于参考仓共享异步任务所有权改进，不等于 Qoder 上游协议发生变化。

目标 `src/state.rs::prepare_qoder_runtime` 与 `src/proxy/qoder_runtime.rs::QoderRuntimeScope` 不共享参考的 Provider-ID 会话缓存：scope 包含 Provider revision/runtime 指纹、绑定 Account 的认证代际、刷新代际、incarnation、站点、rail 和请求身份指纹。OAuth 刷新先经 `commit_native_refresh_success` 的持久化门槛，随后重取 Account；PAT 交换和目录写入前复核当前快照，出站使用和续接也核对 generation/scope。代际变化产生新 scope，旧 session/catalog 不会被新请求命中；旧项按缓存上限回收。目标的刷新 flight 由 `managed_account_refreshes` 管理停机，不采用参考的脱离单请求之共享 Go session 构建。此处未找到需要直接移植的单账号 wire 或缓存语义，亦不能把参考组合 invalidator 复制到目标的状态所有权边界。此项没有修改生产代码；当前 HEAD 其余控制面增量和 Qoder 完整回归仍待收口。

TokenRouter 当前工作树的根 `AGENTS.md` 是未暂存删除（HEAD 仍追踪），仓内没有其他现存 `AGENTS.md`；旧文件的 `project-doc` 门禁不限制本次当前工作树的只读研究，若恢复文件须重核。`Qoder/AGENTS.md` 仍指定 TokenRouter 为首选；目标仓 `AGENTS.md` 的外仓只读证据及文档核对约束仍适用。真实账号验收不属于本 goal，Global OAuth、Global PAT、CN OAuth 均保持 `live_pending`；不做 UI 自动化或部署测试，本轮不提交、不推送。

### 18.320 Qoder 当前 HEAD 控制面增量复核

2026-10-14，继续只读审查 `TokenRouter@6d676f1d100e11f2f068949f5779e960c862079c..c25dbf0cfa5a806460ed0fbc5c43a55797148537` 中 Qoder 可达的授权、刷新、会话、额度、模型和管理探针文件。`provider/qoder_refresh_identity.go` 删除时，筛选 `pat`、COSY token、machine、用户/组织、site 与 refresh mode 的 `QoderRefreshCredentialsHash` 原样搬入 `provider/qoder_refresh.go`；请求失败刷新与锁竞争等待两版都使用该摘要，不把 `_token_version`、过期时间或模型映射变化误判为已换认证身份。目标不沿用其多进程 DB 锁等待：当前同账号强制刷新按 Account 认证/刷新代际 singleflight、持久化门槛与 runtime scope 复核；PAT 401 仅淘汰当前 scope 后重新换 job token，同一请求最多恢复一次。目标的凭据指纹还覆盖请求实际使用的 profile、machine、endpoint 和 relogin 状态，非认证元数据变更只会使旧 runtime 失效，不会跨账号或跨站点重试。

参考的 `provider/qoder_authorization.go`、`provider/provider/qoder_authorization.go`、`upstream/qoder/{authorization,oauth,auth_status,credential_builder,refresh_exchange,site,session}.go` 该区间可达主体保持授权 proof、CN/Global 身份与签名/站点选择；改动主要是注释、声明位置及 `WaitGroup.Go` 等等价写法。`provider/provider/qoder_usage.go` 的 `errors.As`→`errors.AsType`、`provider/qoder_validation.go` 的直接返回验证错误、测试探针映射签名改为直接裁剪输入，对已核对的 Qoder 业务分支不构成新 wire。模型目录的 `5ec14856e` 删除静态空白名单、`3bb44a6d3` 注入目录属性至 context/thinking 已在 §18.302 与 §18.306 分类；本 Server 仍按官方 CLI oracle、绑定账号实时目录和保守能力规则判定，不能用参考管理员覆盖或模型广场取代账号授权。`4440740a5` 自报模型记录不提供可信 Qoder 上游字段，已在 §18.315 排除。gateway 执行与完成路径见 §18.308、§18.315；输出、错误提取、刷新持久化和 session fence 见 §18.310～18.319。至此所列 Qoder 可达主体的旧迁移与当前 HEAD 增量均已分类，未发现本节还需迁移的新单账号 COSY 出站字段；这不是厂商真实接受性证明。

本节没有修改生产代码或外仓。冻结的 schema-v2 reference-delta `--check-sources` 只复核其历史 `7faf9469` 对象，不自动证明本节的 `c25dbf0c` 补审；最新补审以本节及前述逐路径记录为证。Qoder 定向 Rust library 127/127、API 合同筛选 1/1，私有 receipt 离线夹具 281/281、官方 CLI oracle、历史 reference-delta `--check-sources` 和文档索引通过；完整目标回归仍在进行，Qoder 类别暂不宣告收口。真实账号验收不属于本 goal，三 rail 继续 `live_pending`；不做 UI 自动化或部署测试，本轮不提交、不推送。

### 18.321 Qoder 离线实施收口与最终整体 review 入口

2026-10-14，§18.320 后没有再发现需改动的 Qoder 单账号出站 wire；本轮把 Qoder 当前 HEAD 只读补审及历史 `project-doc` 门禁已解除的**当前工作树**状态写入 Provider coverage 生成源，并重新生成 `docs/provider/coverage.md`。该文档现在明确区分 2026-09-28 的不可变 `unreviewed_skill_gate` 历史、2026-10-14 的逐路径补审与三 rail 仍缺真实 receipt；旧 oracle 的 `65` Rust / `7` 私有验收夹具计数也明确标作冻结基线，当前回归数字以本节为准。`docs/provider/qoder-cosy.md` 同步说明历史与当前状态，不修改旧 reference-delta observation。Phase 0 writer inventory 通过生成脚本只刷新当前 `src/api/providers.rs`、`src/state.rs` 的源码摘要；外仓未写入，也未成为构建或运行输入。

验证：Qoder 定向 Rust library 127/127、API 合同 1/1；完整 Rust library 3616 passed / 1 ignored、API 合同 124/124、其余两个集成目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Qoder 私有 receipt 离线测试 281/281；全量后端 Node audit/smoke 首轮 1905/1909，有 4 项失败且首轮输出未保留可辨失败名，不能确认原因；在文档生成与 Rust 编译停止后的独立完整复跑为 1909/1909，保留首轮波动供最终 review 检查。`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、官方 CLI oracle、冻结 reference-delta `--check-sources`、Provider/Phase 0/coverage/UI 静态矩阵、transform coverage、文档索引、差分空白检查以及本地 server health/setup/auth/Provider/Share smoke 通过。完整 `scripts/static-checks.sh` 含 Web UI 测试，按禁令未运行；没有部署测试。

当前工作树级 Qoder 离线实施和可达参考差分已收口，可进入**八类合并后的整体 review**；这不等于已完成该 review，也不把未提交工作树冒充 committed-target observation。冻结 Qoder reference-delta 的 `--check-sources` 仍只校验历史对象，当前 HEAD 结论以 §18.302～18.320 的只读路径记录为证。真实账号验收明确在本 goal 外，Global OAuth、Global PAT、CN OAuth 三 rail 保持 `live_pending`，不据此阻断本 goal 的离线实施收口；本轮未提交、未推送。

### 18.322 八类整体 review：证据一致性与 Claude 续线程缺口

2026-10-14，开始八类合并后的整体 review。第 0～16 节和 §18.1～18.4 是其各自冻结日期的历史判定，不再以其中“Qoder 当前仍受 `project-doc` 阻断”或“真实 rail 未完成则整个计划不能结束”的旧语句判定**本 goal** 的当前状态。用户已明确真实账号验收在本 goal 外；所有 rail 继续按各自合同 `live_pending`，不伪造 receipt、不提升 `live_verified`。本 goal 仍须完成离线实施、相称回归和八类最终 review；UI 自动化及部署测试继续禁止。

| 复核面 | 当前工作树证据与判断 |
| --- | --- |
| 八类参考差分 | 八个自包含 `audit-*-reference-delta.mjs` 默认审计均通过。Qoder 原结构化证据只有 9 月门禁，本轮在 `qoder-reference-delta.json` **追加** `QODER-CURRENT-HEAD-READ-ONLY-2026-10-14`，保留旧记录和所有 schema-v1 字段不变；脚本以独立不可变摘要校验两条记录。显式 `--check-sources` 已验证旧冻结文件及 `7faf9469`、`6d676f1`、`c25dbf0` 三棵 tree；默认审计不访问外仓。tree 校验不替代 §18.302～18.320 的逐路径结论，也不证明目标提交态。 |
| 产品与状态边界 | Server product/web boundary、source provenance、SQLite authority、Provider conformance、coding-plan/web-session registry、Provider coverage、UI Provider **静态矩阵**及文档索引审计均通过。当前 `src/proxy/claude_thread_alias.rs` 虽未跟踪，但由 `mod.rs`、`state.rs` 和转发热路径实际接入，Rust 编译/测试覆盖它；未跟踪状态必须在交付时保留，不能误删。 |
| 当前离线回归 | 独立完整后端 Node audit/smoke 为 1909/1909。新增 Claude 反例旧实现先红、修后 1/1；完整 Rust library 3617 passed / 1 ignored、API 合同 124/124、其余两个集成目标各 1/1。`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、Qoder `--check-sources`、Provider/Phase 0 合同、CLI oracle、transform coverage、生成 coverage 与差分空白检查通过。此前 §18.321 的首轮 Node 波动记录仍保留，本轮独立完整复跑通过不抹去历史。 |
| Claude review 发现 | 无声明续线程从缓存恢复别名时，`restore_request_names` 漏掉 `tool_result.content[]` 和 `tool_search_tool_result.content.tool_references[]` 中的协议 `tool_reference`。固定反例旧实现仍发送非法原名；现复用普通 Claude 请求路径的嵌套引用改写，仅改协议位置，不碰普通文本和工具 `input`。未改变线程缓存作用域、出站 endpoint/header、固定绑定或真实状态。 |

本节是整体 review 的**第一批**证据和修复，不宣告八类最终 review 已完成。仍须逐项核对八类最新热路径与 §16/§18.4 中可离线退出条件、交叉 Provider 身份/预算/终态不变量及文档/合同覆盖是否充分；尤其需确认未提交工作树的全部现有改动没有被历史提交态观察误代表。真实账号 receipt、UI 自动化和部署测试明确排除，不作为本 goal 的剩余项。本轮不提交、不推送。

本地服务 smoke 首次由 `cargo run` 在 30 秒启动窗口内重新编译而未监听，脚本报连接拒绝；该轮没有形成服务行为结论。随后 `cargo build -q` 预构建完成，同一 smoke 在独立临时配置和 127.0.0.1 端口下复跑通过 health/version、Web fallback、setup、密码/API token 登录、Provider 创建与 Share 创建。没有部署或真实账号请求。

### 18.323 整体 review 的 Claude 续线程部分声明门槛

2026-10-14，继续仅复核 Claude。`claude_thread_alias::thread_mode_from_value` 原只以 `tools` 是否为空决定是否需要上一条 message ID 的别名状态。固定反例让本轮只声明 `mcp__new/name`，历史 `tool_use` 仍引用 `mcp__old/name`：旧单测判 `needs_state=false`，实际 HTTP 回环在无旧状态时发网并返回 200；两层旧行为均先红。相同缺口还覆盖嵌套 `tool_reference`、`tool_choice`、`tool_addition`/`tool_removal` 的工具引用字段和 `server_tool_use`，补充反例旧实现也先红。

现在只在这些精确协议位置引用了**本轮未声明**、且需要非法名称别名或 Claude Code 内建工具大小写归一的名称时，要求前一条消息的精确作用域状态；缺失则本地 404、零上游请求。有完整声明时历史名称与出站声明共用 alias；合法且无需改名的未知历史名称仍走原路径。普通文本和工具参数中的同名字段不参与检测。扫描前先检查原有 128 条工具声明上限，超出时本地 400，避免为异常大声明列表构建临时集合；正常名称先判断是否需要别名，避免重复小写分配。存在旧状态时 `restore_request_names` 对 choice、历史调用、嵌套引用及工具增删共用旧映射。只修 Claude 续线程的发网前完整性，不改 endpoint/header、缓存 TTL/容量/身份作用域、Account/Provider/Share 绑定、其他 Provider 或真实状态。

验证：部分声明的单测与 HTTP 零发网回环修后通过；choice/change 反例修后通过，完整声明的 HTTP 正例同时核对历史名称等于出站声明 alias。最终完整 Rust library 3620 passed / 1 ignored、API 合同 124/124、其余两个集成目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -D warnings`、Claude reference-delta、自包含 Provider conformance/coverage/UI 静态矩阵、文档索引及差分空白检查通过；本轮未重跑后端 Node 全量，§18.322 的独立 1909/1909 是此前同一工作树脚本版本的结果。`docs/provider/coverage.md` 生成状态与 conformance 等级未改，`PROTOCOL_EVIDENCE.md` 和 Claude Provider 文档已补本地边界。真实账号验收在本 goal 外，五项 Claude operation 仍 `live_pending`；未做 UI 自动化或部署测试，本轮不提交、不推送。八类整体 review 继续进行，不因本节局部通过宣告完成。

### 18.324 整体 review 的 Codex HTTP 回退错误优先级

2026-10-14，继续仅复核 Codex。`relay_codex_http_fallback_stream` 在 HTTP SSE 已向下游发送上游 `error` 后，如果又收到当前 `response.created` ID 的匹配 `response.interrupt`，旧实现仍合成 `response.incomplete` 并返回 `Cancelled`，把已发生的上游失败记为 499/`client_cancelled`。新增本地回环 `codex_http_fallback_error_precedes_matching_interrupt_outcome` 固定该顺序，旧实现先红：期望 `response.failed`，实际得到 `response.incomplete`。

现在仅在精确匹配中断且已有 `last_error` 时，先补发尚未交付的生命周期帧，再合成 `response.failed`，返回 `Completed(SemanticTerminal::Failure)`，沿用外层既有 Provider 失败结算；使用 `last_error.take()`，不复制错误内容。无先到达上游错误的匹配中断仍为 `response.incomplete`、499/`client_cancelled`；未知或不匹配 ID 仍不能取消当前 HTTP 轮次。该修复不改 Codex OAuth 出站 endpoint/header/body、Account/Provider/Share 单绑定、同账号恢复预算或 receipt schema v1/revision 1。离线竞态反例不证明厂商对中断或续接的真实接受性。

验证：Codex HTTP fallback 定向组 23/23；完整 Rust library 3621 passed / 1 ignored、API 合同 124/124、其余两个集成目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -- -D warnings`、Codex reference-delta 默认审计、Provider conformance/coverage、UI Provider 静态矩阵和文档索引通过；本轮尚未重跑后端 Node 全量，§18.322 的 1909/1909 是此前同一工作树脚本版本的结果。生成 coverage 状态未变，`PROTOCOL_EVIDENCE.md` 与 Codex Provider 文档已补失败优先级。真实账号验收不在本 goal 内，Codex 五项 operation 继续 `live_pending`；TokenRouter 当前工作树删除的根 `AGENTS.md` 不再施加旧 `project-doc` 门禁，但 `Qoder/AGENTS.md` 的首选参考和目标仓外部只读取证约束仍有效。八类整体 review 尚未逐项收口；不做 UI 自动化或部署测试，本轮不提交、不推送。

### 18.325 整体 review 的 Cursor marker-only 工具错误脱敏

2026-10-14，继续仅复核 Cursor。`Cursor/AGENTS.md` 推荐的 `OmniRoute` 当前提交 `443d66996d69d7ecf887fd61158404a3cca1b192` 与冻结 tree `8d1c312f61d115767c9478416cb039750eaf113a` 未变化；22 项未提交 Codex 工作树内容不作 Cursor 证据。冻结 reference-delta 的八条 observation 与 `CUR-N2=reviewed_no_wire_delta` 仍成立。本轮复核目标本地安全边界：Composer marker-only 工具调用没有可续接的 Exec/MCP 元数据，`cursor_delta_events` 的 Text/TurnEnded 和 `flush_cursor_marker_filter` 原将上游生成的工具名插入 `ProxyError.message`，流式入口会把该文字发给客户端。含 `private-marker-name` 的固定反例在旧代码先红；初版测试因 `unwrap_err` 要求成功类型实现 `Debug` 未编译，修正测试写法后才得到生产行为红灯。

现三条拒绝路径统一使用固定的 501 错误，既不猜测 marker 工具身份，也不回显上游名字。Anthropic Messages、OpenAI Chat、OpenAI Responses、Gemini 四种下游错误形状和原有失败关闭保持；不改 OAuth/API Key、Account/Provider/Share 单绑定、AgentService h2/protobuf、session/续接、Provider 选择、用量或 receipt schema v2/revision 2。顺带核对流式每帧 delta 循环：当前 `decode_agent_server_message` 最多从一个 protobuf oneof 帧返回一项 delta，不能把循环形式本身误判为同帧错误后继续发布内容的可达缺陷。离线 marker 反例不证明厂商实际发送该名称；两条真实 rail 继续独立 `live_pending`，真实账号采集不在本 goal 内。

验证：固定反例修后覆盖四种入口；Cursor Rust 定向 library 344/344、API 合同筛选 1/1、其他筛选目标 1/1；完整 Rust library 3622 passed / 1 ignored、API 合同 124/124、其余两个集成目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Cursor 私有 receipt 离线测试 95/95、冻结 reference-delta `--check-sources`、Provider coverage、UI Provider 静态矩阵、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -- -D warnings` 与差分空白检查通过。`docs/provider/coverage.md` 生成状态未变，`PROTOCOL_EVIDENCE.md` 与 Cursor Provider 文档已补本地脱敏边界。本轮未重跑全量后端 Node；§18.322 的 1909/1909 不能冒充本轮结果。八类最终整体 review 尚未完成；没有 UI 自动化、部署测试、真实账号请求、提交或推送。

### 18.326 整体 review 的 Grok SSE ping 显式类型门槛

2026-10-14，继续仅复核 Grok。`Grok/AGENTS.md` 首选的 `grok2api@7c889a960e2638341b4dae9a5c81af0e0f38c87f` 及次选 `sub2api@ab99d56e9626e6cd731592dae8553c9758a0efa2` 当前提交仍是冻结点；前者干净，后者六项未提交 Codex 工作树内容全部排除。两者没有新的已提交 Grok wire；参考的 Responses 兼容层处理 BOM/私有 Build 控制事件，并不定义目标 direct-XAI 计费 ping 的任意 JSON 形状。`GR-N4` 同账号版本/header 继续 `live_pending_no_wire_change`，不由离线 ping 修复推断上游接受性。

目标 `grok_sse_event_is_ping` 原将非空 JSON 的 `type` 读取为可选字符串：数组、字符串等非对象数据，以及对象中显式 `type=null`/数字，都与缺失 `type` 混同，把整帧改写成 `: ping`。含数组数据的固定反例在旧代码先红，证明不明上游内容会被静默丢弃。现仅接受 JSON 对象；对象的 `type` 只可缺失或精确等于字符串 `ping`，仍先拒绝错误、失败及终态语义。无数据 ping、正常无 `type` 的对象型计费 ping、合法 `type=ping` 保持；非对象与显式非字符串 type 原样透传，并在任意两块分片下保真。主 Responses 语义门禁仍决定其最终接受/拒绝，不把旁路过滤器变成新的成功证明。只改 Grok OAuth Responses SSE 入站过滤，不改出站 endpoint/header/body、HTTP JSON/原生 WS、Account/Provider/Share 单绑定、搜索/质量证据提交、同账号恢复、remote compaction disabled 或 receipt schema v1/revision 1。

验证：四个 ping 专项定向测试通过；Grok Rust library 264/264、API 合同筛选 2/2；完整 Rust library 3622 passed / 1 ignored、API 合同 124/124、其余两个集成目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Grok 三 operation 私有 receipt 离线测试 159/159、冻结 reference-delta `--check-sources`、Provider coverage/UI 静态矩阵、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -- -D warnings` 与差分空白检查通过；生成 coverage 状态未变。`PROTOCOL_EVIDENCE.md` 与 Grok Provider 文档已补本地过滤边界。本轮没有重跑后端 Node 全量；§18.322 的 1909/1909 不是本轮结果。inference、media、remote_compaction 三项仍各为 `live_pending`，真实账号验收不在本 goal 内。八类最终整体 review 尚未完成；没有 UI 自动化、部署测试、真实账号请求、提交或推送。

### 18.327 整体 review 的 Kiro 歧义工具名称脱敏

2026-10-14，继续仅复核 Kiro。`Kiro/AGENTS.md` 首选且干净的 `kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903` / tree `5d22f040f0e4b0aa775e61547540b3c040293cd8` 仍是冻结提交点。参考 `ToolUseEvent` 的 `name` 是上游事件字段，不能直接成为本 Server 的客户端错误文字。目标 `KiroToolNameRegistry::resolve` 对多个当前声明共享同一子名称、上游只返回该短名称的情况正确拒绝歧义，但旧错误把 `upstream_name` 格式化进 `KIRO_EVENT_STREAM_INVALID`。含 `private-child-name` 的真实 EventStream 非流转换固定反例先红；相同错误也可走流式桥接。

现仅将这条歧义错误改成固定说明，不回显短名称。精确声明名、唯一子名称和多候选拒绝决策不变；流式与非流转换都保持 `KIRO_EVENT_STREAM_INVALID`，流式拒绝后不发送成功 `message_stop`。不改 Kiro/Amazon Q 出站 endpoint/header/body、EventStream 帧/终态/EOF、工具 ID/JSON 聚合、Account/Provider/Share 与八种 auth-kind×region 单绑定、同账号恢复、KI-N5 usage shadow、Compact/shared cache disabled 或 receipt schema v1/revision 1。离线伪名称不证明厂商实际发送；八份真实 receipt 仍独立 `live_pending`，采集不在本 goal 内。

验证：修复后的非流/流式固定反例通过；Kiro Rust library 229/229、API 合同筛选 3/3；八路私有 receipt 离线测试 492/492，冻结 reference-delta `--check-sources` 通过。最终工作树完整 Rust library 3623 passed / 1 ignored、API 合同 124/124、其余两个集成目标各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。`cargo fmt --check` 首次仅发现新测试排版差异，修正后通过；严格 Clippy 首轮仅因测试使用 `err().expect()` 失败，改为等价 `expect_err()` 后通过，定向及完整 Rust 也在该最终写法上重跑通过。`cargo check -q`、Provider coverage/UI 静态矩阵、文档索引及差分空白检查通过；生成 coverage 状态未变。`PROTOCOL_EVIDENCE.md` 与 Kiro Provider 文档已补脱敏边界。本轮未重跑全量后端 Node；§18.322 的 1909/1909 不是本轮结果。八类最终整体 review 尚未完成；没有 UI 自动化、部署测试、真实账号请求、提交或推送。

### 18.328 整体 review 的 Qoder 零主计数用量别名回退

2026-10-14，继续仅复核 Qoder。`Qoder/AGENTS.md` 仍首选 TokenRouter，其当前工作树仅删除根 `AGENTS.md`，仓内没有现存的同名指令文件；旧 `project-doc` 门禁不再限制当前只读研究，HEAD 仍追踪该文件，恢复时须重核。已提交 `TokenRouter@c25dbf0cfa5a806460ed0fbc5c43a55797148537` 的 `backend/internal/upstream/qoder/client.go::ParseSSELine/qoderSSEMessageDeltaEvents` 对 Chat choice 和 event-envelope usage 都在 `prompt_tokens`/`completion_tokens` 为零时回退至 `input_tokens`/`output_tokens`，非零主计数优先。目标 `qoder_token_value` 原验证所有出现的字段，却总选第一个值；`prompt_tokens:0,input_tokens:5` 因此被规范化为零，可能低记用量。两种入口的 decoder→非流聚合固定反例先红，旧结果为 0 而预期为 5。

现只在主计数为零且后续别名非零时选别名；所有出现字段仍逐一通过现有限型验证，非法备用值不会被有效主值遮蔽。主计数非零、全零、数字字符串/有限小数的既有兼容、显式 `total_tokens` 一致性和溢出门槛保持。流式转换复用同一 canonical usage 入口；COSY 出站 endpoint/header/body/签名、Global OAuth/Global PAT/CN OAuth 三 rail、Account/Provider/Share 单绑定、唯一终态+EOF、同账号恢复与 receipt schema v2/revision 2 均未改。参考宽松的“总数为零则推导”不替代目标既有显式总数一致性规则。本地伪 usage 不证明厂商真实发此组合；三 rail 保持 `live_pending`，真实账号验收不在本 goal 内。

验证：反例旧实现先红，修后 Chat choice 与 `message_delta` 均通过；还固定了非零主字段优先、全零保持及非法备用字段拒绝。Qoder Rust library 128/128；完整 `CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216 cargo test -q` 为 library 3624 passed / 1 ignored、API 合同 124/124、另两项集成各 1/1。Qoder 私有 receipt 离线测试 281/281、Qoder reference-delta `--check-sources`、官方 CLI oracle、Provider coverage、UI Provider **静态矩阵**、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -- -D warnings` 及差分空白检查通过；生成 coverage 状态未变。`PROTOCOL_EVIDENCE.md` 与 Qoder Provider 文档已补本地计量证据。本轮未重跑后端 Node 全量 1909 项；此前 §18.322 的结果不是本轮结果。Qoder 本次最终 review 切片已收口，但八类合并后的整体 review 尚需下一类别 CodeBuddy 等余项；没有 UI 自动化、部署测试、真实账号请求、提交或推送。

### 18.329 整体 review 的 CodeBuddy 业务拒绝码与认证恢复边界

2026-10-14，继续仅复核 CodeBuddy。`CodeBuddy/AGENTS.md` 首选的 `cli2api@6cf7e4ebb8eab4b8bf43902aa3cd963124c4027a` 已提交 `internal/providers/workbuddy/client.go::Classify` 将 HTTP 401 与 `12153` 归为认证类，但没有定义本 Server 是否可刷新重放；两个未跟踪的 `proxy.html`、`proxy.md` 仍排除。目标 Provider 文档 §8.1 的 APISIX HTML 401 应保留一次同账号恢复；§8.2 的 `12005` 席位超限、`11212` 授权过期、`11216` 试用过期是不可恢复许可终态，§9.1 的 `12153` 需要重新登录。原 `CodeBuddyUpstreamError::is_authentication_failure` 只看 HTTP 401；HTTP 401 附带已知 `14003` 会错误刷新，首组 HTTP 回环在旧实现实测两次生成请求。初版修复虽挡住限流，却把映射为下游 401 的三个许可码及 `12153` 仍当作可恢复；旧 `LateUnauthorized` SSE 夹具也用 `12005` 虚构了可成功的刷新重放。该中间状态未作为结论交付。

现恢复资格要求原始 HTTP 401 且没有已识别的业务拒绝码：无业务码 HTML 401 和未知数字码 HTTP 401 在恢复资格判断上仍按原 HTTP 状态回退；`14003` 等已知限流/权限/请求拒绝、三项许可终态以及 `12153` 均不刷新，HTTP 403 也不因业务码映射为 401 而升级为可重试。`LateUnauthorized` 回环改为 `LateLicenseRejected`：非流在已收到正文但尚未提交下游时仍直接以 401 终止，不刷新绑定账号、不向诱饵账号发网；流式提交后无成功终态，亦不刷新。Intl/CN × Claude/Codex/Gemini × 流/非流的 48 组 HTTP 401 终态码回环各只发一次生成请求，刷新为零；另保留 12 组 HTTP 401+`14003` 限流回环、无业务码 HTTP 401 同账号一次恢复和单测中的 HTML/未知码回退。只改本地恢复决策和测试，不改 WorkBuddy 出站 endpoint/header/body、双站/三 Surface、Account/Provider/Share 单绑定、一次恢复预算、唯一 `[DONE]`+EOF、下游错误脱敏或 receipt schema v2/revision 2。离线合成错误不证明两站实际发送这些组合；Intl/CN 继续独立 `live_pending`，真实账号验收不在本 goal 内。

验证：最终 CodeBuddy 定向 Rust 113/113；新增 48 组终态码回环单独复跑 1/1；完整 Rust library 3627 passed / 1 ignored、API 合同 124/124、另两项集成各 1/1。CodeBuddy 私有 receipt 离线夹具 186/186、冻结 reference-delta `--check-sources`、Provider conformance/coverage、UI Provider **静态矩阵**、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -- -D warnings` 与差分空白检查通过。本轮未重跑全量后端 Node 1909 项，§18.322 的结果不是本轮结果。`PROTOCOL_EVIDENCE.md` 与 CodeBuddy Provider 文档已补本地恢复边界，生成 coverage 状态未改。CodeBuddy 本次整体 review 切片已收口，但八类合并后的最终 review 仍未完成；没有 UI 自动化、部署测试、真实账号请求、提交或推送。

### 18.330 整体 review 的 Antigravity 纯思考尾部签名别名

2026-10-14，继续仅复核 Antigravity。`Antigravity/AGENTS.md` 推荐的 `CLIProxyAPI@bf9341629ef2300ac9d846a2e80fe2756f63a671` 和 `Antigravity-Manager@b601f5e7375343343922ccab5e50653bc3450c3b` 均保持干净提交态。前者已提交 `a2718314` 在 Gemini 目标清理末尾纯思考 model/assistant turn，并在 `antigravityNativePartThoughtSignature` 识别 `thoughtSignature`、`thought_signature`、`extra_content.google.thought_signature`；后者仅作 pipeline/thinking store 交叉背景。目标 `native_signature` 同样识别这些别名，但 `drop_trailing_thought_only_model_turns` 仅白名单 `thoughtSignature`。最终 v1internal Gemini envelope 的固定 `thought_signature` 反例在旧实现先红：纯 thought 尾部仍留在 `request.contents`，可能碰到参考记录的“请求以 model turn 结束”拒绝。此为本地风险推断，不是 Google 真实错误复现。

现只把直接字符串 `thought_signature`、以及仅含 `google.thought_signature` 字符串的精确 `extra_content` 对象纳入已知 thought 元数据；嵌套还有其他字段时保留整 turn，正文、函数调用、媒体和其他未知字段仍不删。Gemini 尾部清理仍至少保留一条历史，Claude 最终模型及无 envelope 的 raw body 不变；首次封装和 replay 后归一化共用该边界。出站 endpoint/header、普通 body 其他字段、AG-N6 requestType、AG-D3 签名 scope/CAS、Account/Provider/Share 单绑定、同账号恢复、compaction disabled 和 receipt schema v2/revision 2 均未改。两条真实 OAuth rail、AG-N6 与 AG-D3 的厂商接受性保持 `live_pending`，真实账号验收不在本 goal 内。

验证：反例旧实现先红、修后通过；Antigravity Rust 定向 118/118，完整 Rust library 3628 passed / 1 ignored、API 合同 124/124、另两项集成各 1/1（`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`）。Antigravity 私有 receipt 离线夹具 165/165、冻结 reference-delta `--check-sources`、Provider coverage/UI **静态矩阵**、文档索引、`cargo fmt --check`、`cargo check -q`、严格 Clippy `--all-targets -- -D warnings` 与差分空白检查通过。本轮未重跑全量后端 Node 1909 项，§18.322 的结果不是本轮结果；没有真实账号、UI 自动化、部署测试、提交或推送。`PROTOCOL_EVIDENCE.md` 已补该边界，生成 coverage 状态未变。Antigravity 本次 review 切片已收口；八类合并后的跨 Provider 最终 review 仍未完成。

### 18.331 八类跨 Provider 离线整体 review 与交付边界

2026-10-14，在 §18.322～18.330 逐类 review 后，对照 §17.15、§18.2～18.4 的**当前可离线完成项**进行合并审计。第 0～17 节及 §18.1～18.4 中按旧日期冻结的“Qoder 仍受 `project-doc` 阻断”“真实 receipt 缺失则本 goal 不得结束”不是当前工作树判定：TokenRouter 当前只删除未提交的根 `AGENTS.md`，Qoder 可达 HEAD 已按 §18.302～18.320 补审；真实账号验收已由用户明确排除在本 goal 外，不能据此提升任何 `live_pending`。本节不改生产代码或外部仓。

| 计划要求 | 当前工作树的直接证据与判断 |
| --- | --- |
| 八类推荐参考与最新可达差分 | 当前 HEAD 分别为 CLIProxyAPI `bf934162`、Antigravity-Manager `b601f5e7`、codex2api `84a969d8`、OmniRoute `443d6699`、grok2api `7c889a96`、sub2api `ab99d56e`、kiro.rs `9066e9c4`、TokenRouter `c25dbf0c`、cli2api `6cf7e4eb`，与逐类 review 使用的提交一致。八个 reference-delta `--check-sources` 全通过；OmniRoute、sub2api、cli2api 的未提交业务外文件继续排除，TokenRouter 的 ` D AGENTS.md` 仅代表当前工作树，HEAD 中历史指令不改写。Antigravity、Claude、Codex、Cursor、Grok、Kiro、Qoder、CodeBuddy 的本轮 review 切片分别见 §18.330、§18.322～18.323、§18.324、§18.325、§18.326、§18.327、§18.328、§18.329。冻结对象通过不自动证明目标当前工作树已提交。 |
| R3-1 终态/工具与 R3-2 目录/计量 | CL-N8 的 `pause_turn` JSON/SSE 不冒充完成、CX-N13 精确空参数归一、KI-N4 零字节无参恢复均在现行源码和 Rust 测试中；AG-N12 的旧 token 晚到、成功空目录、代际证据 CAS 有状态/API 回环。KI-N5 仅保留 context-output 候选 shadow，明确 metrics/tokenUsage 仍优先，不在缺真实 receipt 时改收费权威。§18.5 后续各项反例和逐类复核记录仍为局部依据，本节全量绿灯不取代红灯记录。 |
| R3-3 差分后决策与不采纳项 | AG-D3 的双层 CAQS、多图历史 hash、并行工具和终态后 replay，CL-N7 的作用域化续线程，CX-D3/D4 的官方客户端精确 schema/终态差分，以及 CB-D3 的双站取消与最终 chunk 账务，均已有对应工作树实现、回环或明确绿/红记录。账号池/跨账号 fallback、动态未验证客户端指纹、伪造签名、静默丢坏工具未迁入；GR-N4 不凭版本参考改 wire，Kiro Compact/共享 cache、Grok remote compaction、Antigravity Compact 等无真实证据能力继续 disabled。 |
| 共享身份、资源与提交边界 | `ForwardAttemptContext` 统一保留 request 内 attempt/elapsed/memory 预算、`CommitGuard` 和 `BindingSnapshot`；主转发循环每次请求前重核 Provider/Account/Share 绑定，刷新只允许同账号代际前进，提交后不透明重放。各 Provider 的 §18.322～18.330 回归验证自身 terminal/EOF、取消、用量和 decoy；本节重新运行完整 Rust 与后端 Node，而不是用单一类别定向测试支持跨 Provider 结论。Provider conformance、Phase 0 writer、SQLite authority、source provenance、产品/网络边界、transform coverage、生成 coverage、UI Provider **静态矩阵**与文档索引审计均通过。 |
| 真实与提交态证据边界 | 所有真实 rail/operation 仍 `live_pending`，真实账号请求不在本 goal 内。当前目标 `HEAD=65451910144b8460ed5fa36d2c9c926936022de6`，有大量未提交实现和一个未跟踪但已由 Rust 编译/测试实际引用的 `src/proxy/claude_thread_alias.rs`；故只能称**当前工作树离线整体 review**，不能补写新的 `committed-target` observation、宣称已提交/推送，或用冻结旧对象替代当前源码 provenance。若交付要求提交态 observation，须先在明确的提交工作流中冻结并复核目标 tree；本轮不擅自提交整棵已有脏工作树。 |

当前完整离线验证：`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216 cargo test -q` 为 library 3628 passed / 1 ignored、API 合同 124/124、另两项集成各 1/1；独立后端 Node audit/smoke 1909/1909。八类参考 `--check-sources`、Qoder 官方 CLI oracle、Provider conformance/contract/Phase 0/coverage、SQLite、coding-plan/web-session registry、产品/Web/source 边界、transform coverage、文档索引、JSON 与脚本语法、`cargo fmt --check`、`cargo check -q`、严格 Clippy 和差分空白检查通过。本地服务 smoke 首次因 30 秒启动窗口内未监听而无服务行为结论；在同一 `CARGO_INCREMENTAL=0` 编译环境预构建后，独立临时配置和 127.0.0.1 端口复跑通过 health/version、Web fallback、offline setup、密码/API token 登录、Provider/Share 创建。此前 §18.321 的首轮 Node 1905/1909 波动仍保留，当前独立完整回归通过不抹去历史。完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行；没有做 UI 自动化、部署测试、真实账号验收、提交或推送。

**判断**：八类当前工作树的离线实施与合并 review 已有相称证据，未发现本节新增的可离线生产缺口；但计划要求的当前实现 `committed-target` 冻结证据仍缺，不能把本 goal 宣告为已完成的提交态交付。真实 receipt 的缺失不属于本 goal 的剩余项，保持独立后续验收。下一步只应在明确提交范围后复核 staged/committed tree、补对应不可变 observation 与最后一次离线检查；若交付仅要求工作树实现，应明确区分该边界，不把本节的工作树审计写成提交态结论。

### 18.332 当前工作树交付前复验（2026-10-14）

在 §18.331 之后重新核对现有工作树：目标 `HEAD` 与 `origin/main` 均为 `65451910144b8460ed5fa36d2c9c926936022de6`，仍有 93 个已修改跟踪路径和一个已被 `src/proxy/mod.rs`、`src/state.rs`、转发路径引用的未跟踪实现文件 `src/proxy/claude_thread_alias.rs`。变更路径均位于本次增强的代码、合同、审计、夹具或文档范围；路径归属检查不替代逐项 staged diff 复核。`Cargo.toml` 的 GIF feature 与 Kiro/Cursor 图片处理路径对应，`Cargo.lock` 同步依赖。没有暂存、提交或推送这些工作树改动。

当前独立复验：`CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216 cargo test -q` 为 library 3628 passed / 1 ignored、API 合同 124/124、另两项集成各 1/1；`node --test scripts/audit/*.test.mjs` 为 1896/1896，`node --test scripts/smoke/*.test.mjs` 为 13/13；`cargo fmt --check`、严格 Clippy `--all-targets -- -D warnings`、Provider coverage 生成检查、`git diff --check` 和八类 reference-delta `--check-sources` 均通过。TokenRouter 当前工作树仅删除未提交的根 `AGENTS.md`，其路径上无其他适用的同名文件；Qoder 参考源码审计可运行且通过，但该文件若恢复须重新核对门禁。完整 `scripts/static-checks.sh` 含 Web UI 测试，仍未运行；本轮没有 UI 自动化、部署测试或真实账号请求，各真实 rail/operation 保持 `live_pending`。

本节只加强**当前工作树**的离线验证，不产生新的 `committed-target` observation；提交态交付仍需先确定精确提交范围，再对 staged/committed tree 复核。真实账号验收已明确在本 goal 外，不得作为提交态证据的替代品，也不因本节测试通过而提升状态。

### 18.333 Claude 续线程内联工具定义的历史别名门槛（2026-10-15）

本次只处理 Claude。整体 review 对照目标自身 `claude_oauth::rewrite_claude_tool_change_name` 与 `claude_thread_alias::needs_prior_alias_state`：前者能在 `tool_addition.tool_definition.definition.name` 的非 server 内联定义中恢复旧别名，后者原只检查工具增删中的 `tool_reference`。只声明新工具、历史内联定义使用旧非法工具名的固定单测旧实现先报 `needs_state=false`；实际 HTTP 回环也先发上游请求并得到 502，而预期是缺旧状态时发网前 404。该差异来自目标现有协议位置不一致，不推断新的 Anthropic wire。

现将预检与改写共用工具增删名称位置判定：未由本轮声明且确实需要别名的旧内联定义须取得同一精确线程状态；有状态时复用旧 wire 名，缺状态时 404、零上游请求。`web_search_*` 等 server 定义不被误拦，普通文本、工具 `input`、无需改名的合法名称和 `tool_removal` 非引用形状不扩大。Claude alias 定向 16/16 通过；本次改动后的完整 Rust library 3628 passed / 1 ignored、API 合同 124/124、另两项集成各 1/1，Claude 私有 receipt 离线测试 252/252；Claude reference-delta `--check-sources`、Provider coverage、文档索引、`cargo fmt --check`、严格 Clippy `--all-targets -- -D warnings` 和差分空白检查通过。随后在同一生产代码工作树上重跑后端 Node 全量，结果见 §18.334。缓存身份、TTL/容量、OAuth endpoint/header、Account/Provider/Share 单绑定、成功终态、usage 与 receipt schema v1/revision 1 均不改。真实账号验收继续在本 goal 外，五项 operation 及续线程厂商接受性仍 `live_pending`；当前工作树未提交，不写新增 `committed-target` observation。没有运行 UI 自动化或部署测试。

### 18.334 Claude 修复后的八类离线整体复核（2026-10-15）

§18.333 只改变 Claude 续线程历史工具定义的本地发网前门槛及对应测试/文档，不改变其余七类 Provider、共享身份/预算/终态合同或任何真实状态。本节对照 §18.331 的八类合并审计和 §18.2～18.4 的当前可离线项复验：完整 `CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216 cargo test -q` 为 Rust library 3628 passed / 1 ignored、API 合同 124/124、其余两项集成各 1/1；`node --test scripts/audit/*.test.mjs` 为 1896/1896，`node --test scripts/smoke/*.test.mjs` 为 13/13。八类 reference-delta `--check-sources` 均通过；Qoder CLI oracle、Provider conformance/contract/Phase 0/coverage、SQLite authority、coding-plan/web-session registry、产品/Web/source 边界、transform coverage、UI Provider **静态矩阵**与文档索引均通过。Claude 定向 alias 16/16、私有 receipt 离线夹具 252/252、`cargo fmt --check`、严格 Clippy `--all-targets -- -D warnings` 和差分空白检查也通过。

本轮没有发现 Claude 修复引起的新跨 Provider 离线缺口，但这仍是**当前工作树**结论：目标 `HEAD` 与 `origin/main` 仍为 `65451910144b8460ed5fa36d2c9c926936022de6`，94 个任务相关路径（93 个已修改、1 个未跟踪实现）尚未形成新的 implementation commit/tree，旧 reference-delta observation 不能证明本次工作树已提交。真实账号验收不在本 goal 内，各 rail/operation 保持 `live_pending`；没有做真实请求、UI 自动化或部署测试。完整 `scripts/static-checks.sh` 包含 Web UI 测试，按禁令未运行。本 goal 若要求提交态交付，剩余步骤仍是确定提交范围、复核 staged/committed tree 并追加真实的不可变 target observation；不得把本节的离线绿灯写成提交态或 live 证据。

### 18.335 八类实现提交态冻结（2026-10-15）

在用户明确要求 `commit push` 后，精确复核并暂存 §18.334 的 94 个任务路径，`git diff --cached --check` 通过；实现提交为 `b9ef3c9abf8123ea36d0438bd027952e56ad9284`，父提交 `65451910144b8460ed5fa36d2c9c926936022de6`，tree `0ed8f7e6bdbf6da1e2076800b0673a4ed6f52da1`。此前八类逐项与整体复核的工作树现在对应一个真实、可读取的 Git 对象；这不追溯改变 §18.331～18.334 当时“未提交”的事实。

新增独立的 append-only 提交态 revision `assets/contract/provider-enhancement-committed-target.json`，逐类固定该实现提交、各自 reference-delta 的已提交 SHA-256、实现路径与离线 fixture 锚点；`scripts/audit/audit-provider-enhancement-committed-target.mjs` 校验 revision 摘要、提交父子/tree、八类清单、Git 对象内容及实现/fixture 确实位于父子差分，并接入常规静态检查。八个原有 reference-delta 历史 observation 均保持原样；此索引只补当前实现的 `committed-target` 证据，不能提升任何真实 rail/operation。

在相同生产代码的提交态上复跑：Rust library 3628 passed / 1 ignored、API 合同 124/124、另两项集成各 1/1；后端 Node audit 1896/1896、smoke 13/13。八类 reference-delta `--check-sources`、新增提交态审计、Qoder CLI oracle、Provider coverage、UI Provider **静态矩阵**、文档索引、`cargo fmt --check`、脚本语法和差分空白检查均通过。完整 `scripts/static-checks.sh` 含 Web UI 测试，仍未运行；没有真实账号请求、UI 自动化或部署测试。推送是否成功只以远端核对结果为准，不由本地提交态推断。

<a id="enhance-r4-20261027"></a>

## 19. 八类推荐反代的源码复核与 R4 增强计划（2026-10-27）

本轮交付是**对比分析和增强计划**。以下改造、回归用例和真实验收都是后续工作，不能与第 18 节已经实施的 N 系列混用。本轮未修改生产代码、协议合同、能力开关或真实验收状态。

### 19.1 研究范围、冻结点与判断方法

目标为 `/data/projects/tokenswitch-client`，冻结 `HEAD=e5b9e83ad488448473ad604fb855fbe28dd5f456`、tree `6fe459e01731bdb78c27548efef08660c8a84606`；研究开始时工作树干净。已核对 [开发约定](AGENTS.md)、[架构总览](docs/architecture/overview.md)、[协议证据](PROTOCOL_EVIDENCE.md) 和 [生成的 Provider coverage](docs/provider/coverage.md)。当前代码晚于 §18.335，因此以当前源码、调用链和已有测试确认“已实现”，不从旧计划的未勾选项推断缺失。

已逐个读取 `/data/projects/proxy/{Antigravity,Claude,Codex,Cursor,Grok,Kiro,Qoder,CodeBuddy}/AGENTS.md`，沿推荐路径研究以下九个不同仓库。表中的路径相对 `/data/projects/proxy`；类别目录中的软链接不重复计为独立证据。冻结的是**本地可达提交**，本轮没有拉取远端，不能称为互联网最新版本。

| 类别 | 推荐仓库及实际路径 | 本轮冻结 HEAD | 工作树处理 |
| --- | --- | --- | --- |
| Antigravity | `CLIProxyAPI` | `1f917e77c4562623aa49e9804d999524151a2f96` | 干净；同时供 Claude/Codex 对照 |
| Antigravity | `Antigravity/Antigravity-Manager` | `b601f5e7375343343922ccab5e50653bc3450c3b` | 干净 |
| Claude | `CLIProxyAPI` | `1f917e77c4562623aa49e9804d999524151a2f96` | 同上，专查 Claude executor/translator |
| Codex | `CLIProxyAPI`、`Codex/codex2api` | 前者同上；后者 `3c6adfda702efed67931b2d98a491d72bd9d91b5` | codex2api 干净 |
| Cursor | `OmniRoute` | `443d66996d69d7ecf887fd61158404a3cca1b192` | 21 个 tracked 改动、1 个 untracked；业务源码仅读提交对象 |
| Grok | `Grok/grok2api` | `e2fd7ab481a30a1965bb61395d437154cf247c92` | 干净 |
| Grok | `sub2api` | `ab99d56e9626e6cd731592dae8553c9758a0efa2` | 6 个 tracked 改动；业务源码仅读提交对象 |
| Kiro | `Kiro/kiro.rs` | `9066e9c4fe90c7e97d241900a6ce8eb52cc46903` | 干净 |
| Qoder | `TokenRouter` | `d15137eb59d4d85bdc27ae563c37fcf9b0edebcd` | 根 `AGENTS.md` 为 `UD`；不解决冲突，业务源码仅读提交对象 |
| CodeBuddy | `cli2api` | `c7e4e73f64e661028a235e71306dba54ece48435` | 排除 untracked `proxy.html`、`proxy.md` |

TokenRouter 当前根指令可读，已按其要求读取 `.agents/skills/project-doc/SKILL.md`、`.agents/skills/code-comments/SKILL.md`、`docs/index.md` 以及 Qoder 接口/架构入口，核对 `qoder_execution_boundary` 和 `qoder_account_contract`。历史“根指令删除，技能不适用”的描述只属于当时快照，本轮没有沿用。所有外仓均只读，未复制账号、私有配置或未提交业务变更。

相对 §18.335，CLIProxyAPI、codex2api、grok2api、TokenRouter、cli2api 出现新提交；Antigravity-Manager、OmniRoute、sub2api、kiro.rs 的冻结 HEAD 未变。后四个仍与目标当前实现重新对照；“参考未变”不代表目标无需复核。

本轮沿“凭据/身份 → 请求与工具转换 → 上游传输 → 流式状态与终态 → 用量/目录 → 取消、恢复和缓存”检查。结论采用以下状态，避免把参考项目的策略直接升格为协议规范：

| 状态 | 含义 | 后续动作 |
| --- | --- | --- |
| `confirmed_gap` | 源码可以直接证明丢信息、身份不完整、错误分类或资源保护缺口 | 先在本仓固化失败用例，再做窄范围修复；不等于厂商线上故障已复现 |
| `differential_first` | 双方行为有差异，但新行为的接受性或本产品适用性尚不充分 | 先比较最终出站报文和状态转换，形成取舍记录，不能直接替换 |
| `live_pending` | 离线材料不足以证明真实账号、站点、模型接受 | 逐 rail/operation 留存私有验收回执；不自动启用能力 |
| `reviewed_no_new_gap` | 本次检查范围未发现新的可确认专用协议缺口 | 保留基线和验证任务，不虚构改造项目 |
| `not_adopted` | 与固定绑定、语义保真、产品范围不符，或证据不足且风险高 | 明确拒绝迁入，除非后来有新的需求与证据 |

### 19.2 当前结论与优先顺序

目标已经具备统一固定绑定、同账号刷新代际、恢复预算、流式终态、请求生命周期内存预算和多种 Provider 专用续接能力。主要薄弱点集中在**跨协议信息保真、动态身份与证据的一致性、控制帧分类、进程级容量**。无需重建 Provider 框架、账号池或数据库层。

| 编号 | 优先级 / 状态 | 可定位的薄弱点 | 主要影响 |
| --- | --- | --- | --- |
| R4-CORE-01 | P0 / `confirmed_gap` | namespace 工具压平后碰撞，声明静默去重，历史名称与活动工具共用回退规则 | 错误工具身份、丢声明或错误回映；涉及使用共享 bridge 的多类 Provider |
| R4-AG-01 | P1 / `confirmed_gap` | 模型目录缓存和发布 CAS 没有包含动态 Antigravity UA/版本 | 版本变化后复用旧能力，或旧请求晚到污染新身份观察 |
| R4-CL-01 | P1 / `confirmed_gap` | Claude `thinking_tokens` 原样复制进 OpenAI details，未归一为 `reasoning_tokens` | 下游推理用量缺失或使用错误字段 |
| R4-CX-01 | P1 / `confirmed_gap` | Responses message 的 `commentary` / `final_answer` 阶段在转换时丢失 | 过程文本混入最终文本、跨协议历史无法保真；映射方案先差分 |
| R4-CX-02 | P1 / `confirmed_gap` | WS 配额仅记录部分 reset window，frame 方言与 metadata 用量覆盖不足 | 账户容量快照滞后；不能等同于请求 token 统计缺失 |
| R4-CX-03 | P1 / `confirmed_gap` | 原生 WS 的已知 metadata 被通用分类器当作业务输出 | 首有效内容计时、提交标记和空闲期限被控制信息推进 |
| R4-CX-04 | P1 / `confirmed_gap` | interrupt 的 mode、ACK 和 HTTP 回退局部语义不完整 | 控制失败可能被当生成失败；回退对丢弃部分 item 的语义不明确 |
| R4-CORE-02 | P1 / `confirmed_gap` | 单请求预算之外缺统一进程保留字节预算 | 多请求及会话缓存同时达峰时仍可耗尽进程内存 |
| R4-AG-02、R4-CL-02、R4-GR-01、R4-QD-01、R4-CB-01 | P1 / `differential_first` | 签名/模型约束/重试头/历史保留/客户端身份的新差异 | 差分成功才进入生产修改，不预定照搬结论 |
| R4-CUR-01、R4-KI-01、R4-LIVE-01 | P1 / 验证与 `live_pending` | 专用协议已较完整，主要缺当前真实回执和计量/资源证据 | 按账号类型、区域、站点、operation 独立验收 |
| R4-CX-05、R4-CORE-03、R4-QD-02 | P2 / 测量或补证后决策 | 出站压缩、统一性能里程碑、热点代码拆分及 CN PAT rail 候选 | 性能项先测量，新增 rail 先验证独立凭据合同 |

这里的 P0 表示优先阻断可证明的工具身份混淆，不表示已经发现外部攻击或线上事故。上述静态反例尚未作为新的 Rust 测试运行；本轮的检查结果见 §19.15。

### 19.3 共享协议与资源层

#### R4-CORE-01：工具声明、历史与回映使用独立且无碰撞的身份

**目标证据。** [transforms.rs](src/proxy/transforms.rs) 中 `ResponsesToolContext::add_spec`（约 222 行）在 `chat_name` 重复时直接返回；`flatten_namespace_tool_name`（约 838 行）拼接 `namespace__name`，长名 hash 的输入仍是拼接后的字符串；`openai_response_tools_to_chat`（约 4171 行）按压平名称只保留首个工具。`validate_response_tool_type_collisions`（约 4115 行）只覆盖普通 function 与 custom 同名，没有覆盖 namespace 产生的碰撞。`chat_name_for_response_function`（约 140 行）对未声明历史仍直接压平。

可由上述函数直接推出两个反例：`(namespace=a, name=b__c)` 与 `(namespace=a__b, name=c)` 都得到 `a__b__c`；普通 function `browser__js` 与 namespace `browser` 下的 `js` 也得到同名。顺序变化会改变被保留的声明及响应回映所有者。长名加 hash 不能修复相同拼接串；现有正常 namespace roundtrip 测试不足以覆盖此问题。

**参考证据。** TokenRouter 的 `backend/internal/protocol/bridge/responses_tool_identity.go` 用规范身份和 owner 表拒绝冲突；`responses_tool_history.go` 单独分配历史名称，预留活动 function/custom/tool_search 名称，按原始 `(namespace,name)` 排序，分组件编码后 hash，且不把历史身份授权给 selector 或未来工具调用。关键提交为 `b7967bdbb`、`f4a639dd4`、`99cbf5049`，配套 `_test.go` 包含声明碰撞和未声明历史用例。

**实施计划。** 在本仓共享 bridge 定义 `(kind, namespace, original_name)` 身份及请求内不可变双向映射。第一切片对活动声明的歧义在发网前稳定拒绝，消除静默首个胜出；第二切片为合法但未再声明的历史建立独立名称表，排序分配、长度受限、保留名冲突可检测。工具声明、`tool_choice`、历史调用和响应回映必须共用已审核的身份来源，历史表只服务历史。原生无需转换的 Responses 路径保持其原生名称；不要在 Qoder、CodeBuddy executor 各复制一份算法。

**验收。** 覆盖两个具体反例及工具顺序置换、长 UTF-8 名、custom 与内部保留名、仅 `tool_search`/`tools=[]` 的历史、`additional_tools`/发现结果、未声明 selector、同名不同 kind、流式与非流式回映。参数、结果和普通文本中的同名字串不能被递归替换。跨 Provider 调用链应验证“拒绝时零上游请求”和原有无冲突工具往返。Qoder 后续还会筛选历史，须与 R4-QD-01 联合验证，不能仅凭 bridge 单测宣称端到端保留成功。

**风险与回退。** 旧客户端可能依赖首个胜出；应返回明确冲突错误，而不是维持歧义执行。历史别名兼容需要遵守现有身份作用域和 TTL；回退可以撤销新增历史支持，但不能重新开放已知身份碰撞。

#### R4-CORE-02：在单请求预算之上增加进程总预算

**目标证据。** [request_memory.rs](src/proxy/request_memory.rs) 的 `RequestMemoryBudget::new`（约 189 行）为每次请求创建独立 `Arc/Mutex` 账本。`requestBodyLimits.memoryBudgetMb` 是单请求生命周期预算，默认 256 MiB；已有 Share/Account 并发准入和各缓存上限，但没有一个把这些保留字节合并约束的进程父预算。目标并非“没有内存保护”：八类 sticky budget、压缩解码、图像工作集、重试和 retained state 已有大量防护。

**参考证据。** codex2api 的 `security/request_memory.go` 用进程 singleton `processRequestMemory`、`TryAcquireRequestMemory`、resize/release 和高水位快照约束并发保留量；注释明确它统计逻辑保留字节，不能冒充 RSS。该原则比它的默认数值更值得吸收。

**实施计划。** 在现有 reservation 上增加进程父预算，保持单请求 sticky exhausted 语义；子预算与父预算增长须整体成功或撤销，缩容和 RAII 释放始终可完成。先覆盖 HTTP/WS 活跃请求，再处理图像、parked session、previous-response/replay 等跨请求保留对象的所有权转移；共享同一 buffer 只能按真实所有者计一次。进程额度不足归类为本地 capacity shed，不刷新凭据、不扩大 Provider cooldown、不跨账号重试。

**验收。** N 个各自未超限的请求合计超限时可控拒绝；覆盖创建失败、读取增长、gzip/图片峰值、取消、双重 drop、会话停放/恢复/淘汰、重试复用、动态降低上限与并发 resize。暴露 aggregate used/high-water/rejections/active reservations，压力测试同时观测 RSS，解释两者差值。预算默认值根据部署内存和测量确定，不抄参考仓的 128 MiB。

**风险与回退。** 重点防止双计、泄漏和持锁发网；进程预算先可观测，再启用硬准入。回退父预算不撤掉既有单请求限制，已占用内存不通过重置计数“释放”。

### 19.4 Antigravity：目录身份 fencing 与签名差分

| 方面 | 推荐实现 | 目标当前实现与判断 |
| --- | --- | --- |
| 目录能力与身份 | CLIProxyAPI `sdk/cliproxy/antigravity_models.go` 捕获 UA，并纳入 capability/backoff key；更新时控制旧 probe 的发布 | 目标已有 token/账号代际、成功空目录和晚到响应 CAS；缺 UA 版本维度，见 R4-AG-01 |
| 多轮签名 | CLIProxyAPI `internal/cache/antigravity_reasoning_replay_cache.go` 及 executor replay 测试持续扩展 | [antigravity_replay.rs](src/proxy/antigravity_replay.rs) 已有多维身份、TTL、工具 ID/历史摘要、多图与终态约束；新形状需差分 |
| thinking/usage 结构 | Antigravity-Manager `src-tauri/src/proxy/pipeline/{mod,policy,inbound,usage}.rs` 收敛分类和 canonical usage | 可借鉴小模块职责划分，目标已有自己的 Gemini/Anthropic/Responses 语义，不能整体替换 IR |
| 空思考“自愈” | Manager `pipeline/auto_heal.rs` 在已输出思考后追加“继续”并拼接下一次生成 | `not_adopted`：会引入额外请求、改变提示与终态，破坏本仓提交/用量边界 |

#### R4-AG-01（P1，`confirmed_gap`）

[provider_identity.rs](src/provider_identity.rs) 的 `spawn_antigravity_version_updater` 每三小时更新运行时版本；`antigravity_user_agent()` 根据当前值生成 UA。[antigravity_models.rs](src/clients/oauth/antigravity_models.rs) 的 `CacheKey`（约 86 行）包含账号 incarnation、auth/token generation、project、URL 和 token fingerprint，但不包含 UA。建 key（约 218 行）和发送请求（约 237 行）又分别读取身份。`state.rs::record_antigravity_model_catalog_observations_for_generation`（约 6476 行）及其消费者同样没有版本 fencing。于是同账号同 token 下，版本 A 的缓存/晚到目录仍可被版本 B 使用。

参考 CLIProxyAPI `02e9e852` 及 `antigravityCapabilityKeyForRoute`：在开始时捕获客户端身份，key 与实际发送使用同一 UA。目标应把**已捕获的版本/UA身份及其 generation** 贯穿 fetch、stale fallback、state 发布和能力消费；版本更改后旧观察不能作为新版本的 fresh 能力，旧进行中请求不能回填新代际。不能只清一次缓存而遗漏持久观察或正在执行的请求。

验收矩阵：同 token 切版本、读取版本与发送之间更新、旧请求晚到、版本更新失败、成功空目录、新版请求失败后的 stale 行为，以及两个 OAuth rail、不同项目/endpoint 的隔离。保持现有 token CAS；不将缺目录推断成全模型支持。回退必须同时处理版本字段与旧证据失效，不能只回退 HTTP UA。

#### R4-AG-02（P1，`differential_first`）

CLIProxyAPI `80aa2b1d`、`da21f1e5` 对 signed thought 前导、unsigned function call、非流式 replay、流式全局工具索引和 `tool_choice=none` 有新覆盖。目标 `capture_turn` 已能关联部分后置空签名 carrier，但不能由局部函数推出所有前置形状等价。

先构造完整两轮、最终 v1internal 报文差分：前置 signed thought→两个并行 call；call/text/call 分组；纯签名块；非流式→流式续接；caller 或账号代际变化；`tool_choice=none` 下历史声明和当前执行权限。只对能够复现的丢失补实现。Gemini sanitizer 的独立变化不能自动认定为 Antigravity 缺陷；compact 和未验证模型能力继续保持现有门禁。

### 19.5 Claude：usage 方言与模型约束

**已实现基线。** [claude_oauth.rs](src/proxy/claude_oauth.rs)、[claude_thread_alias.rs](src/proxy/claude_thread_alias.rs)、[anthropic_cache_control.rs](src/proxy/anthropic_cache_control.rs) 已覆盖 OAuth 身份、cache breakpoint/TTL、工具别名与线程状态、签名不透明性、429 作用域和固定绑定刷新。共享转换已把 `model_context_window_exceeded` 映射为 Chat `length` / Responses incomplete，refusal 有专用映射；这些不再列入待开发。

#### R4-CL-01（P1，`confirmed_gap`）

目标 `transforms.rs::openai_usage_from_anthropic_usage`（约 7125 行）和 `openai_responses_usage_from_anthropic_usage`（约 7152 行）将 `output_tokens_details` 直接 clone。输入 `output_tokens=10, output_tokens_details.thinking_tokens=4` 时，下游得到 `thinking_tokens`，规范读取 `reasoning_tokens` 的 Chat/Responses 客户端得不到对应明细。

CLIProxyAPI `43f5386b` 在 `internal/translator/claude/openai/chat-completions/claude_openai_response.go` 的 `claudeUsageTokens.Merge` / `applyReasoningTokens` 明确映射字段，区分缺失与显式零，且 reasoning 是 output 的子集。

计划在本仓共享 usage 转换层按目标方言归一；JSON 与流式累计结束使用同一规则，原生 Anthropic 保留其字段。验收包含 start/delta 分片、重复终态、details 缺失与零、非法类型/负值、同时出现两种名称时的冲突规则，以及 cache read/write 和 provider metering 保真。总 output 仍为 10，不能再加 4。回退可撤新字段映射，不能改变总 token 或重复写 usage。

#### R4-CL-02（P1，`differential_first`）

CLIProxyAPI `1d45a5f3` 的 `internal/runtime/executor/helps/claude_tool_choice.go` 按 routed Claude 5.5 模型把强制工具降为 auto，以保留 thinking；目标 `reconcile_forced_tool_choice` 对 any/tool 统一删除 thinking/context_management。双方有明确策略差异，但把 required 静默降 auto 同样违背调用者约束。

先按实际上游模型及入口（生成/count_tokens，直接 Claude/Antigravity 委托）比较最终请求和真实接受性，建立模型能力规则。若不能同时满足强制工具与 thinking，应明确拒绝该组合，或采用经过验证且保持强制结果的同绑定策略；不能擅自放宽工具选择或删除签名历史。保留无关模型行为。另将 `pause_turn` 放入策略差分：本仓已有 incomplete/null 及测试，参考的新 completed 表达不是直接替换理由，必须验证续线程、终态与客户端行为。

### 19.6 Codex：阶段保真、WS 观察与控制协议

**已实现基线。** [providers/codex/mod.rs](src/proxy/providers/codex/mod.rs)、[response_semantics.rs](src/proxy/response_semantics.rs)、[forwarder.rs](src/proxy/forwarder.rs) 已包含 OAuth/Responses、原生 WS、HTTP 回退、固定绑定和 token fencing、空启动事件缓冲、终态校验、工具参数补齐、previous-response 上下文、请求内存预算。当前源码还已支持 `parallel_tool_calls=false` 和带 sequence 的 keepalive；中断也已有原生透传和 HTTP 回退处理。不能把这些写成从零建设任务。

#### R4-CX-01（P1，`confirmed_gap`；呈现与回放方案先差分）

CLIProxyAPI `376015c3` 在 `internal/translator/codex/claude/codex_claude_response.go` 区分 `phase=commentary` 与 `final_answer`，并在 message item 边界重置 delta 状态；`531721bf` 又加入内部 marker 恢复历史，配有 commentary phase/replay/cross-format 测试。

目标 `transforms.rs::openai_responses_response_to_anthropic`（约 1569 行）和 `openai_responses_response_to_chat`（约 1631 行）只按 message/content 转文本；`stream_transforms.rs` 对 message 的 text/done 路径也不保留 phase。因此 `commentary: 正在检查文件` 和 `final_answer: 已完成修改` 会失去阶段区别。这个结论针对转换路径，不是说原生 Responses 透传必然丢 phase。

计划先在内部 message/item 状态保留 phase，明确无 phase 的兼容行为及目标协议的有损边界。原生 Responses 保留原字段；Messages/Chat 的展示与回放载体须单独形成合同，不能直接把公开 commentary 当成真实 reasoning，也不能照搬 `cpa:commentary:v1` 冒充供应商签名。需要借助服务器状态时，必须绑定现有 Share/用户/Provider/Account 身份、TTL 和内存预算；无法保真时应记录明确降级，不能静默制造 encrypted reasoning。

验收：多 message item、commentary→工具→final、done-only item 跟在已发 delta 的 item 后、JSON/SSE 一致、真实 encrypted_content 与 commentary 相邻、历史再入 Codex、历史转其他 Provider。不得漏最后一条回答、重复输出或把内部标记发给上游。交付分成“阶段捕获及失败用例”和“已审核的协议映射”两片，不为修 UI 展示而先引入私有签名协议。

#### R4-CX-02（P1，`confirmed_gap`）

目标 `providers/codex/mod.rs::record_quota_websocket_payload`（约 297 行）仅接受 `codex.rate_limits` / `rate_limits.updated`，然后交给 `domain/sharing/quota_cycle_source.rs::codex_observation` 记录周窗口。后者读取 `rate_limit.primary_window/secondary_window` 与 `limit_window_seconds`，不读取参考 frame 的 `rate_limits.primary/secondary`；也未从 `codex.response.metadata`/`response.metadata` 的 allowlist headers 更新 used_percent、plan、credits。目标已有其他账户用量查询和 HTTP header 处理，因此缺口是 **WS 数据来源接入不完整**。

codex2api `proxy/codex_usage_frames.go` 将上述 frames 规范化，隔离 metered/Spark 等非默认 bucket；credits 布尔值保留存在性。`auth/usage_frame_observation.go` 和 `auth/usage_frame_persist.go` 使用有界观察队列、身份/时间排序及合并持久化，相关提交包括 `376b9a0c`、`3fdbd449`、`1c759fa3`。

计划先冻结脱敏 frame 方言，新增小型 observer，把“上游账号剩余额度观察”与“本次推理 token 统计/Share 限额”分开；未知 bucket 不写主窗口，缺字段不覆盖较完整快照，重置时间禁止溢出。观察通过 `state.rs` 域方法发布，关联账号 incarnation/auth/token generation 和观察时间。当前 WS read loop 会 await quota 记录（`forwarder.rs` 约 13017 行）；加入更多写入时采用有界异步合并，避免把数据库延迟引入每帧读取，不直接搬参考的账号池或 cooldown 写法。

验收：两种 rate_limits 结构、metadata header 白名单、primary/secondary、缺失/零/false、额外 bucket、绝对/相对 reset、非法大数、旧 token 晚到、乱序/重复帧、队列满及持久化失败、重启恢复。关闭 observer 后推理仍可用，原有权威查询可恢复新鲜度；不得通过 metadata 推断一笔新的 token 消耗。

#### R4-CX-03（P1，`confirmed_gap`）

CLIProxyAPI `9e79552f` 将 `response.metadata` 纳入 `isCodexBootstrapBufferableEvent`；codex2api `proxy/overflow_compact.go::isCodexPreflightSSEEvent` 和 `proxy/wsrelay/read_pump.go` 分开处理前置信息、业务帧和空闲期遥测。

目标 `response_semantics.rs::classify_value`（约 420 行）对未匹配事件默认返回 Business。原生 WS 的 `classify_responses_websocket_message`（约 17011 行）直接调用它，所以无内容的 `response.metadata`、`codex.response.metadata`、`codex.rate_limits` 会计为业务输出，推进 `first_token_ms`、`emitted_business_event` 和 idle deadline。**不能把该结论直接套到所有 SSE：** public SSE 有 closed event visibility，裸 `response.metadata` 会先被过滤；native Codex 可见集合又有自己的例外，应分别测试。

计划引入精确的 metadata/control 分类，分开“允许转交”“用于配额观察”“首有效内容”“生成终态”“transport 已提交”。只对已审核的类型及形状生效，未知 `response.*` 不能笼统当作可丢遥测。验收覆盖 metadata→overload、metadata→EOF、metadata→文本、空闲期迟到 telemetry、错误帧优先级以及事件名/payload.type 冲突。

目标 `responses_websocket_http_replay_allowed`（约 11027 行）在 Codex `response.create` 已发出后禁止透明 HTTP 重放，这个边界必须保留。修 metadata 分类的收益是语义与计时正确，不能借机采用参考仓更宽的重放窗口。

#### R4-CX-04（P1，`confirmed_gap`；原生和回退分别收口）

codex2api `6794275a` 的 `proxy/responses_ws_interrupt.go` 校验 `mode=discard_partial_items`、response/stream 身份，跟踪 `response.interrupt.accepted/failed`，处理重复/已结束目标和 ACK 缺失；控制帧不会触发重连或请求重放。

目标 `codex_websocket_interrupt_id`（约 16943 行）只验证非空 response_id，不验证 mode。HTTP 回退匹配 ID 后直接合成 `response.incomplete`，output 来自 `collected_output_items()`（约 16167 行），没有独立 accepted/failed ACK。原生 WS 会转交上游帧，不能声称所有 ACK 均被丢弃；但通用 `classify_value` 对 accepted 默认判 Business，对带顶层 error 的 interrupt.failed 则会进入生成 Failure 分类，缺少控制失败与生成失败的区分。

计划建立最小 interrupt 状态：精确活动 response/连接身份、请求 mode、是否等待 ACK、已结束 ID 的有界记录。原生路径保留上游真实 ACK，拒绝事件不能取消另一轮；HTTP 回退只有在能够履行相同合同后才合成控制结果，否则明确 unsupported。`discard_partial_items` 应明确已完成与未完成 item 的规则，并与终态 output、previous-response 缓存一致；已经送出的字节无法撤回，实际产生的用量仍需记录。不要简单把所有 output 清空或伪造上游接受。

验收：缺失/非法 mode、错 ID、旧连接 ID、重复 interrupt、已完成目标、accepted 后终态、failed 后原生成继续、ACK 超时、先有生成错误再中断、HTTP 回退中的部分工具参数及文本。ACK 不占首有效 token、不被 lifecycle 缓冲至死等、不造成双终态/双 usage；所有分支都不自动重开生成。保留现有“生成错误先到则错误优先”回归。

#### R4-CX-05（P2，性能候选）

CLIProxyAPI `064e008b` 在 `internal/runtime/executor/codex_executor_request.go`、`internal/api/response_compression.go` 等处加入出站 zstd、协商式下游压缩和 WS 压缩；codex2api 也有 `proxy/codex_request_compression.go`。目标 [request_governance.rs](src/proxy/request_governance.rs) 已支持 gzip/deflate/br/zstd 解码，解码支持不能证明出站压缩已实现。

先测长历史请求的网络字节、CPU、峰值内存、首有效内容和取消延迟，仅在收益明确时引入大小/收益门槛及明确 endpoint 白名单。压缩拒绝回退须满足本仓现有提交和重试预算，不能照搬任意 400 后重发；SSE flush、Content-Length/Encoding、Vary 与解压额度必须有独立用例。此项不阻塞协议正确性修复。

### 19.7 Cursor：保持现有专用实现，补资源与真实验收

参考 OmniRoute `open-sse/executors/cursor.ts`、`cursor/agentEndpoint.ts`、`cursor/builtinToolBridge.ts`，目标对应 [agent_endpoint.rs](src/proxy/cursor/agent_endpoint.rs)、[agent_driver.rs](src/proxy/cursor/agent_driver.rs)、[response_state.rs](src/proxy/cursor/response_state.rs) 以及 [OAuth 客户端](src/clients/oauth/cursor.rs)。

| 方面 | 对照结果 |
| --- | --- |
| 动态 Agent URL | 双方均解析 GetServerConfig protobuf field 27、约束 api5 域；目标额外检查重复字段、URL 结构和大小，不能写成缺 discovery |
| 工具桥接与强制选择 | 目标已有 schema/名称解析、required/named 的提交前约束、`MAX_SEMANTIC_ATTEMPTS=3` 与绝对 deadline；不需要以无限重试换成功率 |
| 会话及 previous response | 目标将已完成 response context 与 parked h2 session 分离；前者已有 10 分钟 TTL、64 MiB 总量、8 MiB 单项、2000 项上限及身份 fencing |
| 认证与多模态 | 目标已有 OAuth/API-key 双 rail、公钥验证/交换、模型查询和图片路径；两条 rail 的真实接受性须分别证明 |

**R4-CUR-01（P1，验证任务）。** 本次范围为 `reviewed_no_new_gap`，不新增假设性的 wire 修复。新增工作的价值在于把取消、工具等待、parked session、h2 关闭与内存释放做成可观察的生命周期，并接入 R4-CORE-02 总预算。使用本地假上游验证客户端断开、超时、令牌更新、工具结果晚到、TTL/容量淘汰均释放资源，旧会话不被下一身份复用。随后分别采集 OAuth 与 API-key 的文本、图片、工具续接回执；缺哪条就保持哪条 `live_pending`，不从另一条推断通过。

### 19.8 Grok：区分 CLI/OAuth 与 Web/SSO，窄化重试研究

参考 grok2api 的代码根为 `backend/internal/`。已对照 `infra/provider/cli/adapter.go`、`application/gateway/service.go`，并检查 `infra/provider/web/sso_build.go`、`web/image.go` 的适用边界；sub2api 重点为 `backend/internal/service/grok_credential_failure.go`、`grok_free_quota_gate.go` 和 `backend/internal/pkg/xai/cli_identity.go`。

目标 [grok.rs](src/proxy/grok.rs)、[grok_cli.rs](src/domain/grok_cli.rs) 和 OAuth/媒体路径已有 turn index、作用域化 reasoning replay、质量观察、固定账号恢复、媒体归属和 cooldown。当前默认 `grok-shell/1.0.13` 是明确选择，不能因为参考使用较新 Build 版本就直接更新。

**R4-GR-01（P1，`differential_first`）。** grok2api `4e220e81` 在实际 turn 重提交时设置 `x-grok-transient-retry`，保持 `Idempotency-Key`；`isBuildTransientRetryStatus` 选择 5xx 并排除 525/526，同时区分空/循环质量错误。目标尚无该新 header，但已有自己的恢复预算。先比较首发、同绑定 5xx 重试、token 刷新、WS/HTTP 回退各自的 turn/idempotency 定义，确认只有真正的同轮重提交才递增，且提交后不重放、取消不重试、TLS 配置错误不伪装为瞬态流量。通过离线报文差分后仍需同一 CLI/OAuth rail 的真实回执；不能假定 Build 与目标 endpoint 的新版本合同完全相同。

sub2api 的 credential snapshot/CAS 和错误作用域值得作为并发反例来源；目标已有代际防护，应先测“旧 token 的撤销错误晚到，不能隔离新 token”，再决定是否缺实现。它的本地估算 95% free quota soft gate 不作为供应商权威额度导入。grok2api 新增 consent_token、Imagine requestId 筛选属于 Web/SSO 路径，不能据此声称目标 OAuth 缺功能。跨账号媒体重试、质量自动封号、强制继续生成和付费探针均不采纳；remote compaction 保持现有真实证据门禁。

### 19.9 Kiro：已有 EventStream/缓存，计量修正继续以证据为先

| 方面 | kiro.rs 参考 | 目标与判断 |
| --- | --- | --- |
| EventStream | `src/kiro/parser/frame.rs` 的长度、prelude/message CRC、16 MiB 上限 | [wire/frame.rs](src/proxy/kiro/wire/frame.rs) 已具备并更早校验 header 长度/prelude；不再提“补 CRC” |
| endpoint/凭据 | `src/kiro/endpoint/{mod,cli,ide}.rs` 区分 CLI/IDE、profileArn 和错误类别 | 目标 [kiro.rs](src/proxy/kiro.rs) 及 OAuth/Registry 已有相关边界；不能引入凭据池切换 |
| 工具流与缓存 | 参考的工具累积、空参数收尾、缓存逻辑 | 目标已有精确空参数恢复；[kiro_prompt_cache.rs](src/proxy/kiro_prompt_cache.rs) 已有 TTL、SQLite、有界 writer 和身份 scope |
| usage | `src/token.rs::input_tokens_excluding_output` 从 contextUsage 总量减输出 | 目标已有 `metadata.tokenUsage > metrics > context/fallback` 优先级及显式零，并把该减法作为 shadow 候选 |

**R4-KI-01（P1，`live_pending`）。** 参考注释认为 contextUsage 包含本轮输出，但这不能覆盖全部 auth kind、region 和 endpoint。目标测试 `kiro_context_output_subtraction_remains_shadow_only_without_live_receipt` 已明确该取舍。计划采集同轮 contextUsage、metadata/metrics、输出估算与上游账户用量的对应关系，区分供应商计量与兼容 token 展示；只有在证明适用条件后才更改 fallback，且不能覆盖显式权威 tokenUsage。

离线继续覆盖 context 缺失/零、输出大于估计上下文、late usage、截断 EventStream、取消、缓存写失败和身份切换。真实验收按现有四种 auth kind × 两个 region 八路独立完成，不能以某一路的观察全局扣减输入。Prompt Cache 不是新待办；未经验证的 shared cache 与 Compact 仍禁用。除了上述计量/真实证据工作，本次未发现新的专用 wire 缺口。

### 19.10 Qoder：共享工具身份优先，重审历史筛选边界

参考 TokenRouter 的 `backend/internal/upstream/qoder/{execute,payload,signature,session,credential_builder,quota_usage}.go` 和 `backend/internal/provider/provider/qoder_*.go`，按其接口文档区分平台执行器、凭据会话和 gateway 输出职责。目标对应 [qoder_runtime.rs](src/proxy/qoder_runtime.rs)、[qoder.rs](src/proxy/qoder.rs)、[OAuth 客户端](src/clients/oauth/qoder.rs) 及 [Provider facade](src/proxy/providers/qoder/mod.rs)。

目标已有 Global OAuth、Global PAT job-token、CN OAuth 三种 rail；COSY 编码/签名、模型/思考控制、目录与会话身份、嵌套 SSE 解包、工具流/usage 聚合、终态和内存边界均已有实现。目标还已在发网前拒绝未声明的指定工具和无工具的 required；不能照搬参考保留全部工具的宽松 fallback。参考平台执行边界可指导未来拆分，但不是重写目标 executor 的理由。

**R4-QD-01（P1，`differential_first`，依赖 R4-CORE-01）。** 目标 `qoder_runtime.rs::normalize_tool_history_with_continuation`（约 1005 行）只保留本轮声明或 continuation 已知名称，约 1093 行记录 `unknown_history_tool_dropped`，随后删除对应 orphan result；现有 `tool_history_filters_unknown_and_orphan_pairs_without_cross_batch_binding` 明确固定了这一策略。参考 `payload.go::QoderMessagesFromChatCompletions` / `NormalizeQoderToolCalls` 不以活动声明过滤有效历史，`NormalizeQoderResponsesToolPairing` 则按 call/result 配对保留。

因此用户在后续轮次移除某工具、但仍提交完整且已配对的调用历史时，目标可能丢掉工具结果上下文。它是已确认的实现差异，但改变现有测试合同之前应先证明 Qoder 接受该历史；不能把普通孤儿结果、歧义 ID 和合法退役工具混为一类。

计划建立“本轮可调用工具”和“已完成历史身份”两张表，沿 Responses→Chat→Qoder 的最终 payload 对照。验证 tools=[]、tool_choice=none、仅 tool_search、命名空间碰撞、并行结果乱序、跨 batch 同 ID、完整历史与服务器 continuation 两种入口。若上游接受，保留已配对历史但不重启工具授权；若不接受，明确返回不兼容或采用经过记录的降级，不通过伪造活动声明来骗过校验。Global/CN 的结果分别记录，参数/结果正文不改写。

**R4-QD-02（P2，能力扩展候选）。** 参考接口支持 CN 标准 `QODER_PAT`；目标 `domain/qoder.rs::QoderCredentialRail::parse` 仅允许 Global 使用 `pat_job_token`。这是 rail 覆盖差异，不是已有 CN OAuth 的缺陷。可在正确性项目完成后研究 CN PAT 交换、刷新、quota 签名、模型目录及身份 fencing，形成独立 Registry/导入/receipt 切片；证据不足前不复用 Global rail 冒充支持。企业专属 `PERSONAL_TOKEN`、组织/AK-SK 等不随此项扩张。

### 19.11 CodeBuddy：核对完整客户端身份，保留提示词与刷新语义

参考 cli2api 当前实现位于 `internal/providers/workbuddy/`，不是按旧项目名称猜测目录。已对照 `credential.go`、`headers.go`、`ttfb.go`、`payload.go` 以及 WAF/refresh 相关测试。目标为 [codebuddy.rs](src/proxy/codebuddy.rs)、[codebuddy_runtime.rs](src/proxy/codebuddy_runtime.rs)、[域身份](src/domain/codebuddy.rs)、[OAuth 客户端](src/clients/oauth/codebuddy.rs) 和 forwarder 的 CodeBuddy 路径。

| 参考增量 | 目标当前状态 | 决策 |
| --- | --- | --- |
| 30 秒 response-header 超时并区分 parent cancel | `forwarder.rs` 约 18818 行已有 response-header 超时，随后有首 body/idle 约束；默认值可配置 | 不重复开发 timeout；先测 CN/Intl 长尾再调参 |
| 非认证 refresh 失败不标 login_required | `codebuddy_refresh_rejection`（约 1470 行）已区分 invalid_grant、限流、网络和一般 ProviderRejected | 作为已有能力保留，补用例只针对新反例 |
| CLI 2.161.0、IDE/Product/Session headers、private-data 身份表 | 目标固定审过的 2.142.0；已有 agent/request/conversation headers，缺新增 IDE/Product/Session 组合 | R4-CB-01 先差分，不单独替换版本号 |
| WAF 身份文本清洗 | 参考 payload 规则改 system/developer/assistant，部分规则触及 user/tool/reasoning | `not_adopted`：不能以规避拒绝为由修改调用者语义或工具结果 |

**R4-CB-01（P1，`differential_first`）。** 比较两站的推理、登录/刷新、目录所需身份 tuple，核对 UA、IDE/Product version、session/request ID、origin 和 private-data 的组合。目标 `forwarder.rs` 约 18745 行发送 `X-Private-Data=false`；当前导入/登录合同限定个人账号，这与参考 CLI personal 默认一致，不是企业账号 bug。参考目录路径还可能选择不同于推理的客户端身份，不能从目录更多模型推导推理全部可用。

若新身份被真实两站验证，集中定义受审版本和 header 构造，明确 request ID 与 session ID 的生命周期，先兼容旧 profile 再迁移，不让存量账号因版本常量变化全部失效。验收包含 Intl/CN、身份相关头的路径作用域、刷新前后、model allowlist、新旧目录隔离、11128 诊断、11148 历史修复、终态后 usage 和取消 drain。回退须整套恢复身份 tuple 与目录证据，不能仅退 UA。v4.1 等未验证模型仍按现有能力门禁处理；错误分类和固定 prompt 保真优先于 WAF 字串替换。

### 19.12 横向工程改进与明确不迁入的行为

**R4-CORE-03（P2，先测量再拆分）。** TokenRouter `docs/architecture/gateway_request_lifecycle.md` 以及 `8eb3e4343` 的性能存储变更，将入口/准入前准备、排队、上游事件、有效内容和成功交付区分。目标已有 `first_token_ms`、审计记录、Claude TTFB 和内存指标，因此不能写成“没有可观测性”。应先确认不同 Provider 的计时起点和首内容定义，再补一致的 request/attempt 里程碑：准入完成、请求发出、响应头、首语义内容、首成功下游写入、终态、资源释放。SSE 心跳、WS metadata、重试等待和取消 drain 分别归类；这些指标不参与推理成功或 token 计算。

建议用相同假上游工作负载比较 p50/p95/p99、请求分配/保留字节、进程 RSS、取消释放时间及读循环写入阻塞；不写未经测量的“降低 30%”目标。指标标签仅使用低基数 Provider/transport/outcome，不放 token、工具参数、session ID 或用户文本。先修 R4-CX-03，再用更可靠的语义指标评估压缩与调参。

目标当前代码量如下，仅用于定位维护成本，不以行数作为功能缺陷证明：

| 文件 | 总行数 | 文件内主要 tests 模块开始行 | 改造建议 |
| --- | ---: | ---: | --- |
| `src/proxy/forwarder.rs` | 57,373 | 29,703 | 先抽新的 WS 控制状态、配额 observer 和完成处理，保留主编排接口 |
| `src/state.rs` | 34,561 | 22,377 | 沿既有域方法提私有实现，不把直接存储写权限下放到 Provider |
| `src/proxy/transforms.rs` | 11,850 | 7,432 | 工具身份/usage 规则独立成小模块，避免两种协议各写一套 |
| `src/proxy/stream_transforms.rs` | 10,454 | 6,235 | item 阶段、工具状态与终态契约保持清晰，不合并成通用 JSON 猜测器 |
| `src/proxy/cursor/agent_driver.rs` | 7,739 | 5,035 | 只沿可验证的会话/工具等待/完成边界拆，不替换 h2 实现 |

已有 `src/proxy/providers/*` facade 和 `src/proxy/execution/{context,recovery,transport,terminal}.rs` 可以承接切片，不从零“插件化”。纯结构重排应与协议行为提交分开；每片保留同一 BindingSnapshot、CommitGuard、attempt/elapsed/memory 预算与一次 usage 完成。状态修改走 `state.rs` 域方法，遵循 config → providers → accounts → usage → shares → ui_settings → sessions → oauth_logins 锁序；不引入 domain→proxy 或 proxy→clients 的逆向依赖。

| 不迁入项 | 原因 / 可保留的部分 |
| --- | --- |
| 参考项目的账号池、跨账号/Provider 故障转移、并行试号 | 与 Share 固定 Provider/Account 身份不符；只借鉴错误分类和同绑定有界恢复 |
| 输出思考/工具/正文后自动“继续”、拼接另一轮结果 | 会改变已提交结果、请求次数与用量；只保留诊断 |
| 静默 required→auto、任意坏工具丢弃、提示词/WAF 身份改写 | 会改变用户意图；优先精确校验、明确不支持或有证据的窄修复 |
| 伪造 thought signature、混用 commentary 与真实 encrypted reasoning | 破坏签名和历史作用域；内部语义不能冒充供应商凭证 |
| 按版本号高低自动更新客户端指纹、将另一 rail 的目录视为权威 | 参考版本不等于目标账号/站点可用；完整身份与证据一起验证 |
| 本地估算额度直接触发供应商级封号/财务行为 | Server 统计 token、状态和延迟，不承接 Router 的计价、余额与资金结算 |
| 外仓作为日常构建、测试、运行时依赖，或整体迁入桌面/UI/管理台 | 只允许本次只读研究和本仓独立实现；未来 CI 不依赖这些外部 checkout |

### 19.13 可执行的实施顺序、依赖与退出条件

**R4-EVID-01** 贯穿各切片：将本轮真正采用的 source commit、文件/函数、静态反例与决策追加到本仓证据，不覆盖历史 observation。新测试使用本仓脱敏 fixture/假上游，不执行外仓测试作为本仓验收，也不让参考目录成为 CI 输入。协议变更时同步 `PROTOCOL_EVIDENCE.md`、Provider 文档及合同源，再通过生成脚本更新 coverage；本轮只做计划，未提前改这些权威材料。

| 顺序 | 切片与依赖 | 可 review 的交付 | 完成条件 |
| --- | --- | --- | --- |
| A：证据与反例 | R4-EVID-01，按每个候选启动 | 最小输入/期望、当前实际路径、引用提交、状态和不采纳说明 | 能在本仓独立复现；区分已有通过与新失败，不能只有参考仓测试截图 |
| B：工具身份 | R4-CORE-01，最高优先 | 活动声明冲突拒绝；独立历史映射随后一片 | 碰撞换序均不误执行；零发网拒绝；普通工具往返、流式/非流式一致 |
| C：窄范围正确性 | R4-CL-01、R4-AG-01，可独立推进 | usage 方言归一；目录版本快照/CAS | 既有总 token 不变；旧版本/旧 token 均不能覆盖新证据 |
| D：资源父预算 | R4-CORE-02，先于引入新长期缓存/队列 | 可观察父预算→活跃请求准入→跨请求保留对象归属 | 并发总量受限，失败/取消/淘汰无泄漏，无 Provider 健康误处罚 |
| E：Codex 控制与观察 | R4-CX-03→R4-CX-04；R4-CX-02 复用精确 frame 分类；R4-CX-01 独立契约切片 | metadata/control 分类、interrupt 状态、quota observer、phase 往返 | native WS 与 HTTP fallback 均有反例；不放宽 create 后重放边界；不双计/双终态 |
| F：差分后决定 wire | R4-AG-02、R4-CL-02、R4-GR-01、R4-QD-01、R4-CB-01；Qoder 依赖 B | 最终报文/两轮状态差分与采纳或拒绝记录 | 有本仓失败证据才改代码；需真实接受性的项目保持 gate 直至回执有效 |
| G：验证与可选增量 | R4-CUR-01、R4-KI-01、R4-LIVE-01；之后 R4-CX-05、R4-CORE-03、R4-QD-02 | rail 验收记录、性能对照、必要的独立结构/能力切片 | 每项单独退出；无真实凭据不阻止 B～E 的离线正确性成果收口 |

建议一片对应一个主要行为变化及配套证据。R4-CX-01 的 phase 载体、R4-QD-01 的历史接受性等若差分不成立，可交付“维持当前行为及原因”，不能为凑齐改造数量而改 wire。参考观察到的新模型、登录方式、SIWC/attestation 或其他大型功能不自动进入本轮生产范围。

所有生产切片共同遵守以下完成标准：

- [ ] 记录修复前失败用例或明确的结构/容量测量；修复后同例通过，新增 fixture 可脱离外仓运行。
- [ ] 覆盖声明支持的 App/协议入口、stream/nonstream 和适用 transport；不要求未声明的 Surface 伪装可用。
- [ ] account/provider/share 身份、代际变化、取消、超时、终态/EOF、错误优先级与资源释放有相称验证。
- [ ] 事件输出、token 观察与最终记录各有单一所有者；控制 ACK、metadata 和 heartbeat 不制造业务 token。
- [ ] `cargo fmt --check`、`cargo check`、相关 Rust 回归及仓库要求的检查通过；共享行为改变后运行完整 Rust 与有关后端审计，使用仓库已有 regression stack 配置，不把历史绿灯当本轮结果。
- [ ] Provider coverage/conformance、相关 reference-delta 和文档索引保持一致；引用更新为实际实现提交/fixture，状态最多提升到本轮真实达到的层级。
- [ ] 给出按切片的回退：observer/优化可关闭，身份和缓存失效同步处理；不通过回退重新引入歧义工具、跨账号回退或无界资源。

### 19.14 真实验收矩阵与能力提升边界

**R4-LIVE-01（P1）** 复用现有私有 receipt 入口及 schema，不另造一套“成功截图”标准。回执必须关联精确账号身份、Provider/App、站点/region/credential rail、model、操作、客户端版本、目录新鲜度与 harness revision；日志和文档只保留摘要及脱敏证据。一次基础文本成功不能提升工具、图片、刷新或 compact，也不能替另一 rail 通过。

| 类别 | 必须独立保留的验证维度 | 本轮重点补证 |
| --- | --- | --- |
| Antigravity | `antigravity_oauth` / `agy_oauth`，对应 App/模型和目录身份 | 版本变更后的目录、签名工具两轮；compact 不随目录可见而启用 |
| Claude | 当前合同声明的五项 operation；线程/beta/模型约束单独记结果 | thinking usage、强制工具组合、续线程及 pause_turn，不跨模型推断 |
| Codex | 当前合同的五项 operation；native WS 与 HTTP fallback 分开 | control ACK、phase 往返、quota frames；图片 variant/prewarm 沿原门禁 |
| Cursor | OAuth / API-key 两 rail | 动态 endpoint、工具停放续接、图片、取消释放；避免只验登录成功 |
| Grok | inference / media / remote_compaction | 精确 CLI 身份和重提交语义；Web/SSO 结果不能顶替 OAuth |
| Kiro | 四 auth kind × 两 region 的八路 | contextUsage 与权威用量关系、缓存命中边界；不自动启用 shared cache/Compact |
| Qoder | Global OAuth / Global PAT job-token / CN OAuth | 历史工具接受性、目录、刷新/COSY、真实工具参数；候选 CN PAT 必须另建合同 |
| CodeBuddy | Intl / CN 个人账号两站 | 整套客户端身份、模型目录、工具、refresh 与取消尾部 usage |

本轮没有使用真实凭据或发起真实生成，既有 `live_pending` 全部保持。没有回执的能力保持现行 disabled/conditional 状态。离线实现完成、参考源码审计通过、真实接受、提交态证据是四个不同事实，应分别记录。

### 19.15 本轮分析交付检查

本轮只修改本计划文档，保留旧 §0～18 记录，并在顶部建立当前入口。所有八类都有推荐源、目标实现、已实现基线、差异或无新增缺口结论，以及后续动作；源码引用对应 §19.1 的冻结点，行号用于定位，后续实施时以函数和提交为准。

已运行八个默认 `audit-*-reference-delta.mjs`（Antigravity、Claude、Codex、Cursor、Grok、Kiro、Qoder、CodeBuddy），全部通过；它们校验的是**已有冻结资产与观察记录**，不是本轮新 HEAD 的全覆盖证明。本轮未追加这些资产，也未把默认审计写成 `--check-sources` 的结果。

`node scripts/audit/audit-docs-index.mjs`、`node scripts/audit/audit-provider-coverage.mjs --check` 与 `git diff --check` 通过；另对新增章节的本地链接做了存在性检查。本轮是文档分析，未运行新的 Rust 反例、全量 cargo、UI、部署或真实账号验收，未提交、推送。各 R4 切片仍为待实施/待验证，分析完成不代表增强代码已经完成。

<a id="enhance-r4-implementation"></a>

## 20. R4 逐类实施与验收进度（2026-10-27 起）

用户已要求实施第 19 节全部计划，每次只推进一类反代，选择项自动采用推荐方案，最后做整体 review，并禁止 UI 自动化和部署测试。本节是当前实施记录；第 19 节的“尚未实施”是研究交付时的历史状态。研究目标基线仍为 `e5b9e83ad488448473ad604fb855fbe28dd5f456`，研究文档的未提交改动保留。

| 类别 | 本轮项目 | 当前状态 |
| --- | --- | --- |
| Claude | R4-CL-01、R4-CL-02，附本类 R4-EVID-01 / R4-LIVE-01 | 离线实现、完整回归与本类 review 完成，详见 §20.1；五项真实验收仍 live_pending |
| Qoder | R4-CORE-01、R4-QD-01、R4-QD-02，附本类证据与验收 | 共享身份、已声明历史修复、完整离线回归与本类 review 完成，详见 §20.2；退役历史、CN PAT 和三 rail 真实验收继续 live_pending |
| Antigravity | R4-AG-01、R4-AG-02，附本类证据与验收 | 离线增强、隔离后端回归和本类 review 完成，详见 §20.3；两 rail 真实验收仍 live_pending，并行 Market 改动未计入本类集成验收 |
| Codex | R4-CX-01～05、R4-CORE-02 / 03 的共享入口，附本类证据与验收 | 离线实现、正式测量、本类 review 和主仓增量同步完成；57项 R4、3898项 Rust、1917项后端 Node 及10项本地 smoke 通过，验证范围详见 §20.4；本轮维持现有编码，五项真实 operation 仍 live_pending |
| Cursor | R4-CUR-01，父预算的会话资源切片，附本类证据与验收 | 离线实现、3914 项 Rust / 1917 项后端 Node / 10 项本地 smoke、本类 review 与主仓增量同步完成；两 rail 仍 live_pending，验证范围详见 §20.5 |
| Grok | R4-GR-01，父预算的媒体/replay 切片，附本类证据与验收 | 差分、资源实现、17项R4、完整Rust3931/Node1917/本地smoke10、本类review与主仓同步完成；三个operation仍live_pending，详见 §20.6 |
| Kiro | R4-KI-01，父预算的 EventStream/cache 切片，附本类证据与验收 | 13项R4、完整Rust3944/Node1917/本地smoke10、本类review及主仓同步完成；八路仍live_pending，详见 §20.7 |
| CodeBuddy | R4-CB-01，父预算的目录/流资源切片，附本类证据与验收 | 八项R4、完整离线回归、本类review及主仓同步完成；两站仍live_pending，详见 §20.8 |
| 跨类 review | 回查全部 R4 编号、共享资源归属、错误与终态、证据和检查范围 | 五组资源/取消修复与历史审计校正完成；25项新增Rust和四项新增Node回归、完整后端及本地smoke通过，主仓同步结果见 §20.9 |

真实接受性按 §19.14 的矩阵继续独立验收；缺真实输入的项目明确保留 `live_pending`，不冒称通过，也不阻塞其他可实施切片。八类可离线实施范围及整体 review 已收口；真实回执、主仓并行改动的完整Rust集成、部署验证和列明的可选扩展没有因此变成已完成。


### 20.1 Claude：R4-CL-01 / 02 实施与验证

本类依次运行旧实现反例、修复和相同用例；没有同时实施其他 Provider。三条最初回归在旧生产实现上全部失败：JSON details 只有 thinking 没有 reasoning，SSE 稀疏更新覆盖已观察 thinking，以及 Opus 5.5 forced choice 被接受。测试自身的 Rust 类型推导错误先修正，未将编译失败算作行为反例；修复后的新增五条 `claude_r4` 测试均已通过。

| 项目 | 当前交付与取舍 | 验证边界 |
| --- | --- | --- |
| R4-CL-01 | JSON/SSE 共享 thinking→reasoning 映射；非负整数、0、双名称优先级、稀疏合并；原生 Anthropic 不改写 | Chat/Responses 两种下游，重复终态、cache/总 tokens/provider metering 保真；不新增计费记录 |
| R4-CL-02 | 推荐选择明确拒绝已审核 Opus 5.5 的 any/tool，保留其他模型旧策略和 count_tokens | Messages/Chat/Responses × stream/nonstream 均 400，假上游请求为 0；最终模型映射先于检查 |
| pause_turn 差分 | 保持既有 incomplete/null，不采纳参考 completed，不自动继续 | 复用已有 JSON/SSE 回归，真实续线程接受性仍待补证 |
| R4-EVID-01 | 追加独立 r4Reviews，冻结 source commits/文件 SHA-256；旧 observation/snapshot 摘要不变 | 本轮是 working_tree_fixture_verified，implementationCommit=null，不冒充提交态 |
| R4-LIVE-01 | 五 operation 均以 RUN_REAL=0 核对输入 | 均 blocked_inputs/live_pending，缺 Server/Router token、账号/Provider/Share/模型及 receipt；未发真实请求 |

定向 Rust 5/5，Claude 私有 receipt 离线 Node 测试 252/252；完整 `cargo test` 本轮通过：library 3690 passed / 1 ignored、API 合同 124/124、其余两个集成目标各 1/1。`cargo fmt --check`、`cargo check`、严格 `cargo clippy --all-targets -- -D warnings`、Claude reference-delta `--check-sources`、wire profile、Provider coverage/conformance、UI Provider **静态矩阵**、transform coverage、proxy bridge contract、文档索引、证据脱敏及 `git diff --check` 均通过。本地临时配置、空闲 loopback 端口的 `scripts/smoke/smoke-local.sh` 十项后端 HTTP 检查通过，临时服务退出并清理配置。首次 Clippy 指出新增测试断言应使用 expect_err；修正后严格检查及完整 Rust 回归重新通过。未运行 UI 自动化或部署测试，未提交、推送。

`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0 scripts/release-readiness.sh` 本轮实际退出 1、decision=not-ready：Router 跨仓 Token Market 审计在 `frontend/components/i18n/locale-provider.tsx`、`src/market_fx.rs`、`src/market_billing.rs` 报三项合同不一致；这些文件不在当前 Server 改动中。RUN_TESTS=0 本身保留 local-contracts-unverified，缺真实输入仍 blocked；部署测试按用户要求未执行。该汇总不能标为通过，也不据此改写外部 Router 仓库或削弱审计。

兼容性与回退：已知 Opus 5.5 的强制工具请求现在得到本地 400，调用者需明确选择 auto/none 或另一个支持强制工具的模型；Server 不自动切模型。usage 回退只撤销明细字段归一，不能改变 output/total 或记录次数；模型约束回退须评审完整策略，不能引入静默 required→auto。其余模型、原生 Anthropic usage、固定绑定及 count_tokens 不因本切片改变。

本类 review 已核对最终模型映射 → Claude contract 的调用顺序、生成/count_tokens 分离、共享转换原生透传边界、usage 总数及单终态、域依赖方向和状态写入约束。没有发现需要扩大本类生产修改的新增问题。Antigravity 委托合同按用户要求留到其独立类别；五份真实回执、续线程/工具/模型厂商接受性继续待输入。本轮只收口 Claude 的离线切片，八类总目标保持进行中，下一轮接续 Qoder / R4-CORE-01。

### 20.2 Qoder：R4-CORE-01 / R4-QD-01 / 02 实施与验证

本类只推进 Qoder 与其必需的共享工具身份依赖。参考仍为 Qoder/AGENTS 推荐的 TokenRouter；当前根 AGENTS 存在，已加载 project-doc/code-comments，按文档路由只读研究提交 `d15137eb59d4d85bdc27ae563c37fcf9b0edebcd` / tree `df18b022d78c4760a89f5d0c372b5467bbc4c60f`，不沿用早期 skill 不可用或根文件被删除的历史状态。业务源码用 Git 提交对象读取，没有写入、构建、测试或运行外仓。新证据追加为 r4Reviews，八个既有证据区块的序列化 SHA-256 前后相同；旧 observation、snapshot、官方 oracle 与 65/9/7 基线计数未改。

四条共享 bridge 反例在旧实现成功编译后全部失败：活动名称碰撞被接受、退役历史误用当前身份、历史授权未声明/错误 kind 的 selector，以及空声明被历史发现重新激活。另一个旧 Qoder builder 反例证明：当前仍声明 read、但选择 none/write 后，最终 payload 删除已配对 read 历史。最初测试自身的 Vec Display 编译问题已先修正，不算行为红灯。

首轮修复后新增用例 8/9 通过；三 Surface 回环继续在 Gemini 命名选择时失败，定位到通用 Gemini 转换在 builder 之前已按 allowedFunctionNames 筛掉声明。现从原始 Gemini 直接函数声明捕获名称集合，通过 Qoder 专用内部字段传给历史匹配，不从客户端的同名 JSON 字段取值；解析工作集与集合保留字节均计入请求预算。当前可调用工具仍由既有 Gemini 过滤及 Qoder tool_choice 决定。随后 12 条 qoder_r4 定向测试全部通过。

| 项目 | 当前交付与决定 | 验证和保留门槛 |
| --- | --- | --- |
| R4-CORE-01 活动身份 | 共享 `(kind, namespace, original_name)`；namespace/function/custom/内部模拟名称碰撞明确拒绝；完全同身份重复兼容 | 两种顺序、长 UTF-8、Chat/Anthropic/Grok 共享兼容入口；三 rail × stream/nonstream 回环拒绝时 catalog、exchange、refresh、generation 均为 0 |
| R4-CORE-01 历史身份 | 新 `responses_tool_identity.rs` 独立分配历史别名，排序、预留裸名/内部名/当前名、ASCII≤64 字节、分组件 hash 与有界碰撞重试 | 长名、同拼接串、同名不同 kind、历史不进入 selector/响应回映；非法空名字不伪造成新工具；原始参数字符串保真，map/error 字节纳入预算 |
| R4-CORE-01 声明边界 | 只扫描直接 additional_tools/已完成或缺状态的 tool_search_output；tools=[]/null reset 优先 | 不递归采纳参数或结果中的同形 JSON；正常发现与 namespace JSON/SSE 旧用例保留；原生 Responses 请求值保持不变 |
| R4-QD-01 已声明历史 | 完整声明身份与当前可调用工具可见性分开；Gemini 源声明在 subset 过滤前捕获 | 三 rail × Claude/Codex/Gemini × stream/nonstream × none/named 最终解码 COSY 请求保留 read 历史、结果与关联，当前 tools 仍为空或仅 write |
| R4-QD-01 已撤销历史 | 参考保留、目标过滤的差异维持真实接受性门禁；没有伪造活动声明来保留历史 | 新 qoder-r4-history-delta.json 冻结两组 Responses→Chat→COSY 最终 payload 投影，Global/CN 各验证；参考为只读源码观察，未执行外仓，不标已支持退役历史 |
| R4-QD-02 CN PAT | 推荐暂缓开放，不复用 Global rail | 参考 CN OpenAPI jobToken/exchange + personal_token → userinfo → Gateway status，保留 refresh/expiry；缺独立官方包 digest、CN PAT oracle/mutation、Registry/导入/轮换合同及真实 receipt，继续 researched/live_pending |
| R4-EVID-01 / LIVE-01 | 追加三条 R4 review，implementationCommit=null，区分工作树 fixture 与参考研究 | 三条现有 real harness 的 RUN_REAL=0 输入核对均 blocked_inputs/live_pending；不发真实请求，不新增或提升能力 |

本轮定向 Rust 12/12、Qoder Node 离线测试 290/290；最终完整 cargo test 通过：library 3702 passed / 1 ignored、API 合同 124/124、其余两个集成目标各 1/1。首轮完整回归曾有一个 Grok 旧用例仍期待静默删除未声明的指定工具；这与本切片的严格 selector 合同冲突，现更新为 HTTP/WebSocket 均明确 422，并保留合法 function/hosted 选择的断言，再重新运行完整回归。该文件只调整共享合同测试，没有开始 Grok 专用增强。最终 cargo fmt --check、cargo check、严格 cargo clippy --all-targets -- -D warnings、Qoder reference-delta --check-sources、CLI oracle、Provider coverage/conformance、UI Provider 静态矩阵、transform coverage、proxy bridge contract、文档索引、证据脱敏和 git diff --check 均通过。预先构建后，随机 loopback 端口、临时配置的 scripts/smoke/smoke-local.sh 十项后端 HTTP 检查通过，临时 listener 已确认关闭、配置由脚本清理。未执行 UI 自动化或部署测试。

本轮 RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0 scripts/release-readiness.sh 实际退出 1、decision=not-ready：外部 Router 的 Token Market 审计仍在 frontend/components/i18n/locale-provider.tsx、src/market_fx.rs、src/market_billing.rs 报三项合同不一致；RUN_TESTS=0 自身还保留 local-contracts-unverified，真实输入不足仍 blocked。不能把手工已通过的本地检查冒充该汇总门禁通过，也没有改写外仓或削弱审计。三 rail 另以 RUN_REAL=0 再次核对，均 blocked_inputs/live_pending，没有真实发网。

本类 review 已核对活动/历史/selector/响应表的权限隔离、native Responses 透传、三 Surface 的声明捕获时机、Qoder batch/continuation 精确关联、请求内存归属与释放、无新增状态写路径或反向域依赖，以及旧 oracle/真实门禁不被离线 fixture 覆盖。回退只能撤销新增历史支持并明确报告不兼容，不能恢复歧义声明或以静默放宽 selector 换兼容；CN PAT 的开放须另过官方 oracle 与独立 rail 验收。未知退役历史保留、CN PAT 和三份真实 receipt 均未计完成；本轮收口 Qoder 可完成的离线切片，八类总目标继续 active。尚未提交、推送，下一类接续 Antigravity。


### 20.3 Antigravity：R4-AG-01 / 02 实施与验证

本轮只推进 Antigravity / Agy 与必要共享转换，没有开始 Codex。按 Antigravity/AGENTS 推荐，只读核对 CLIProxyAPI `1f917e77c4562623aa49e9804d999524151a2f96` 和 Antigravity-Manager `b601f5e7375343343922ccab5e50653bc3450c3b`；tree 与十三个来源文件 SHA-256 已冻结在独立 r4Reviews，业务源码通过提交对象读取，没有写入、构建、测试或运行外仓。

| 项目 | 当前交付与决定 | 验证和保留门槛 |
| --- | --- | --- |
| R4-AG-01 客户端身份 | 新领域模块捕获 version / 完整 UA / generation，贯穿目录 key、实际 HTTP、stale、持久观察、发布 CAS、搜索选择与推理头 | 两 rail、同 token 切版本、A→B→A、旧请求晚到、更新失败、空目录、project/endpoint/rail 隔离；128 项上限与旧 token/incarnation 栅栏保留 |
| R4-AG-01 证据失效 | 旧无版本目录、版本变化和进程重启后的观察为 stale/superseded；旧容量错误不能写成新身份 | 同身份 stale 不刷新持久证据；当前身份可替换旧代际观察；独立 project/privacy/quota 探测保留各自合同；缺目录不等于全模型支持 |
| R4-AG-02 两轮签名 | 客户端省略前置 signed thought/carrier、保留 unsigned calls 时，只给同轮首个匹配调用回填；原思考段优先，签名冲突拒绝 | 两 rail × Claude/Gemini Surface × thought/carrier/call-text-call，共十二组完整 HTTP 两轮；nonstream→stream、历史声明与 NONE、名称/参数/ID/历史变更拒绝；既有 caller/账号代际隔离回归保留 |
| R4-AG-02 流式工具 | 不同 chunk 复用 part 位置且显式 ID 不同时分别保留，连续下游索引为 0/1/2 | 同一显式 ID 的参数分片正例通过；旧无 ID 嵌套参数合并回归通过；完整无 ID 调用与参数分片的歧义继续待独立 wire 证据，不擅改合同 |
| R4-CL-02 委托切片 | Antigravity 委托按自身 Gemini 合同处理 any/named/none 与 thinking，不直接继承原生 Claude Opus 5.5 拒绝规则，也不静默改 auto | 两 rail 的最终报文差分通过；仅证明字段保真，模型 entitlement、thinking/工具组合接受性和 Compact 均不因 fixture 提升 |
| R4-EVID-01 / LIVE-01 | 追加三条 working_tree_fixture_verified review，implementationCommit=null；记录隔离验证范围；旧十三个顶级证据字段摘要未变 | reference-delta 普通及 --check-sources 通过，十八个旧 delta、二十二个不可变 observation 保留；两份真实入口输入核对均 blocked_inputs/live_pending |

旧生产实现成功编译后的行为红灯确认：无版本目录观察误作 fresh、前置 signed thought/carrier 签名丢失、重复 stream-local part 位置的三个不同显式工具 ID 被合成一个。修复后，完整 Claude Surface 两轮用例还曾因测试 Provider 默认映射到 Claude Sonnet 而失败：该模型不进入 Gemini replay。现测试明确绑定 Gemini 目标，并核对最终出站模型；没有把该 fixture 配置问题算作生产缺陷或扩大 replay 模型范围。

验证期间，主工作树出现并行 Share Market 改动，导致一次编译报新增字段未补齐和私有方法调用。全部并行修改均保留，本轮后续检查移至同 HEAD 的独立工作树 `/data/projects/tokenswitch-r4-antigravity-review.5qmvu_3k`，带入 Claude/Qoder/Antigravity 修改，对 state.rs 仅带入本类十个 diff hunk。最终核对确认其余相关 Rust 文件字节与主树相同，state.rs 的本类十个 hunk 相同；隔离结果不代表包含并行 Market 改动的整体根工作树通过。

隔离快照最终验证：新增 antigravity_r4 定向 14/14；完整 cargo test 为 library 3716 passed / 1 ignored、API 合同 124/124、其余两个集成目标各 1/1；cargo fmt --check、cargo check、严格 cargo clippy --all-targets -- -D warnings 和 cargo build 均通过。Antigravity Node 离线 harness 165/165；Provider coverage/conformance、UI Provider **静态矩阵**、transform coverage、proxy bridge contract、文档索引、证据脱敏与 git diff --check 均通过。没有运行 UI 自动化或部署测试。

本地 smoke 首轮 cargo run 启动未在三十秒内监听，保留该失败记录；随后核对隔离构建产物来源并校验 SHA-256，以临时启动器让未修改的 scripts/smoke/smoke-local.sh 直接启动该二进制，十项后端 HTTP 检查全部通过。两次均确认临时 listener 关闭、配置清理；日志权限 0600，未输出其中的临时 token。

本轮 RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0 scripts/release-readiness.sh 实际退出 1、decision=not-ready。此次外部 Router 静态审计报告四项：frontend/components/i18n/locale-provider.tsx 和 src/market_fx.rs 的退役 endpoint 残留、src/models.rs 缺少 Share Contract v8 reader 常量、src/market_billing.rs 缺少保留的 Market capability。RUN_TESTS=0 还保留 local-contracts-unverified，真实输入不足仍 blocked，部署测试按用户要求未执行。没有改写外部 Router 或削弱门禁；本轮手动通过的隔离检查不等于该汇总门禁通过。

两 rail 的真实输入仍缺 Server/Router token、Share URL、独立账号/Share/Claude+Gemini Provider/model 及私有 receipt；RUN_REAL=0 未发真实请求，继续 live_pending。Manager 模块职责可参考，追加“继续”、二次生成和终态/usage 拼接的 auto_heal 不迁入，也不整体替换本仓 IR。

本类 review 已核对领域依赖方向、状态写入封装、客户端身份贯穿与持久观察失效、版本/凭据/发布 revision 栅栏、已有签名冲突拒绝、并行工具签名归属、显式 ID 与分片兼容、委托/原生 Claude 策略隔离，以及旧证据和真实能力门禁。回退须成套处理缓存、发布、消费和旧观察失效策略，不能只退 UA 或放宽工具约束。可实施的离线切片已收口；无 ID 歧义、两 rail 真实回执与并行 Market 集成验证未计完成。未提交、推送，八类总目标继续 active，下一类接续 Codex。


### 20.4 Codex：控制、观察与父预算入口（离线收口）

本轮只推进 Codex 及其必要共享资源入口。按 Codex/AGENTS 推荐，只读使用 CLIProxyAPI `1f917e77c4562623aa49e9804d999524151a2f96`（tree `00273ce1709eac116a12932c5337ed41a9d449f6`）与 codex2api `3c6adfda702efed67931b2d98a491d72bd9d91b5`（tree `6630ed69c78dd11dfd8bbbc3220155f3df4bfefb`）；实际采纳点及文件摘要单独追加 r4Reviews，旧 observations/snapshot 摘要保持不变，不以参考目录作为构建、测试或运行时输入。实现仍未提交，implementationCommit=null。

| 项目 | 当前工作树行为 | 仍需独立处理 |
| --- | --- | --- |
| R4-CX-03 | 精确形状的 metadata/control 与业务、transport commit、first/idle deadline、生成终态分离；空闲 metadata 不进入下一轮，未知事件继续保守处理，SSE 可见集合不扩大 | 完整隔离回归通过；真实帧与厂商接受性保持独立 live 状态 |
| R4-CX-04 | mode=discard_partial_items、活动 response/物理连接、去重、真实 accepted/failed ACK 与生成独立，30秒 ACK 上限；终态先到不伪造 ACK，超时丢连接且不重放/双结算 | HTTP fallback 明确 unsupported 并继续本轮生成；未实现/未声称 HTTP 端完整取消合同 |
| R4-CX-02 | 新旧 rate-limit 方言与 metadata 额度头白名单；默认 bucket、显式零/false、逐字段观察时间和 credits balance 时间；有界、计入父预算的异步合并/最多三次提交尝试 | 各字段保留自己的新鲜度；权威 quota 查询仍负责恢复，真实厂商帧待 live 输入 |
| R4-CORE-02 入口 | 现有 request reservations 与 Codex observer 共用进程父账本，默认观测、显式部署硬上限；父/子原子增长、sticky 失败、缩容/drop 释放与 aggregate 指标 | 尚未完成全部类别独立缓存的 owner review，也未按真实部署测量选定默认硬阈值，不把此行标为整个 CORE-02 完成 |
| R4-CX-01 | 已实现内部 phase 捕获、Messages item 文本块边界及有界降级指标；Chat/Messages 保留公开文本并明确无法无损回放阶段，原生 Responses 保留原字段；6 项 phase 定向验证通过 | 不采纳 cpa:commentary 私有签名，不把 commentary 变成真实 reasoning；缺标准 phase 载体的有损边界保留 |
| R4-CORE-03、R4-CX-05 的传输验收 | Codex request/attempt 单调里程碑与独立 wait/owner release 已落地，见本节末续接记录；R4-CX-05 仍只有初始 codec 探针，保持现有 wire/压缩配置 | 实际 Rust Server 同负载测量、压缩独立决策及本类完整 review 待做，不开启下一 Provider |

metadata 旧实现的固定反例先出现 4 failed / 2 passed；修复 metadata 后，中断反例出现 3 failed / 6 passed。已有 event/type 冲突拒绝原先就通过，未把它写成新增实现。控制状态第一批 15 项通过后，进一步新增身份变化、配额、并发父预算、共享 owner、上限下降、原子回滚、关闭/溢出/重启及提交失败恢复的用例。身份变化收尾沿用本仓本地 `error` + Close 合同及唯一 interrupted/502 usage，不伪造上游 response.failed；原专项中的错误断言已修正。

新配额投影不保留原始帧或敏感 headers，不修改权威 quota 查询结果、Account cooldown 或本次 token/Share 消耗。发布核对 Provider revision/绑定、账号 incarnation/auth/token generation；逐字段时间防止乱序或缺失字段覆盖更完整快照，weekly-cycle 仍走既有独立观察入口并增加 token 栅栏。禁用、队列满、父预算不足、持久化失败及重启丢失队列都不能阻塞/重启生成；不迁入参考的账号池、cooldown 写法、宽前缀丢帧或 create 已发送后的 HTTP 透明重放。

父预算度量逻辑保留字节而非 RSS；先观测再由部署选择阈值，不复制参考的 128MiB。新环境项、额度观察关闭方式及指标口径已加入 .env.example、配置指南和 Codex 文档，coverage 由生成源更新。Account 新增可缺省的 codexPassiveQuota 字段，其余类别的现有 fixture 只补默认值，不属于开启其他类别的协议增强。

验证范围仍是 `/data/projects/tokenswitch-r4-codex-review.15ykc9zh`：带入此前 Claude/Qoder/Antigravity 修改，排除并行 Share Market 修改。最终离线检查见本节末表；该结果不能算作包含并行 Share Market 修改的整个主工作树回归通过。未做 UI 自动化或部署测试，五项真实 operation 保持 live_pending。


R4-CX-05 已补独立、可复现的初始 codec 探针与四组冻结数据：短请求55→64字节，重复长历史976896→4138字节，工具历史1467494→400524字节，高熵base64文本1048625→786942字节。每组51次的3级编码CPU中位数分别约0.004、0.187、7.519、1.402ms。此数据只来自 Python 3.10.12 / 宿主 libzstd 1.4.8，测量时有其他编译/测试负载；不是 Rust Server 基准，也没有测真实网络、首语义内容、取消或部署RSS。压缩后逐字节回环一致，输入与探针摘要已冻结；仍不启用新出站/下游/WS压缩。R4-CORE-03 的时间里程碑、实际 Server 同负载对照、endpoint/提交后重发边界及部署硬预算选择继续待做，不能把初始 codec 数字当作本类性能项全部完成。


R4-CX-01 的两条新增反例在旧实现成功编译后均失败：SSE 把不同 message 合成单文本块（JSON 则有两个块），且 Responses→Messages 的长期转换状态 retained_bytes 为零。修复保留本仓既有 per-item delta 去重，增加完成集合/当前 item 边界及阶段捕获；不宣称从零补每 item 去重。未知 phase 不进入动态标签或长期原字符串，真实 encrypted reasoning 继续走已有认证封装。6 项 phase 专项全部通过；其中原生透传、缺失/未知阶段、稀疏及冲突、多 item/工具/真实 reasoning 和历史降级均有独立断言。新增原生 SSE fixture 曾误用不存在的 transform_chunk 方法，已改为实际 push 入口后编译通过；该编译错误不算行为红灯。完整回归成绩见本节末表。

第一轮完整 Rust 回归为 library 3739 passed / 1 ignored、API 123 passed / 1 failed；失败是非活动账号测试期望零出站但计到一次连接。带请求目标诊断后的同一用例、24 次并发复跑与 API 124 项复跑均通过，尚未捕获再次失败的具体目标。源码追踪发现 setup 会启动一个同样使用 http_client 的 Router 隧道任务；本测试改用同一 setup 域入口并显式 start_client_tunnel=false，在安装计数代理前即不启动该无关后台任务，保留三条账号动作的冲突状态、错误码与零连接断言，并保留仅记录请求首行的诊断。此处是测试隔离修正，不能把未再次捕获的连接说成已确认的厂商账号请求或已确认的 Router 连接。


Codex 独立保留对象的 owner review 确认如下缺口，现已补齐本轮离线实现。9 项新增资源用例与 phase、metadata、interrupt、quota、父/子预算等合计 39 项 R4 专项全部通过；完整回归结果见本节末表。不能将本表当作所有 Provider 独立缓存或真实部署 RSS 已完成：

| 对象 | 保留的现有界限 | 当前父预算实现与验证 |
| --- | --- | --- |
| `codex_models.rs::ManifestModelCache` | 最多 4 个身份 scope，不跨账号/代际借用能力 | 模型/能力字符串按容量保留 owner，索引固定容量先准入；替换、淘汰、drop 释放。可选缓存拒绝保留最近有效身份快照，不改变当前推理健康 |
| `previous_response_cache.rs` | 10 分钟 TTL、64 MiB 编码字节、2000 entries；8 MiB / 200 items 每条；有界 tombstones | 独立核算 JSON 分配容量、scope、索引估值、tombstone，另报 retained 字节；无额外完整序列化副本的 counting writer 维持编码上限。TTL/drop 释放，父拒绝保持 required-context strict miss；tombstone 预算不足可省略诊断 |
| `ResponsesUpstreamWebSocket` 的 idle read queue / cached socket | 128 帧队列及原连接数/idle/max-age 上限 | idle 帧向父预算预留，active 帧沿用请求 owner；已排队帧不随 turn 变更重复计费或提前释放。wrapper/通道槽位/池索引另有逻辑估值，actor 持共享 owner。满队列等待的第 129 帧、abort、peer close、TTL/容量淘汰、acquire 和容量失败均验证释放 |
| referral `SessionClientPool` | 64 会话、每 host 最多 2 个 idle 连接 | key/entry/索引 owner 随池及进行中的 client clone 持有，淘汰不提前释放；最后 clone drop 归还。cookie/TLS/HTTP 内部占用不透明，不用逻辑估值声称 RSS 全覆盖 |

以上仍属于当前 Codex 类别；其他 Provider 的专用缓存留到各自类别逐项 review。没有用默认关闭、直接删除已有缓存或放宽跨身份复用来绕过这些验收。


资源专项开始前的严格 Clippy 因 phase 扩大后的 GeminiOpenAiTarget::Chat 枚举尺寸差异失败；已对 Chat 状态增加间接存储，并将这份新 heap allocation 纳入 retained bytes，不用 allow 掩盖告警。同时发现 Responses→Gemini 复用的 Responses→Messages 中间状态仍被旧分支计为零，现与原 Messages bridge 共用同一 retained_bytes，phase 预算用例已覆盖两条路径。当前 39 项 R4 专项包含这项回归。


本轮源码冻结后完整 `cargo test -- --test-threads=8` 已退出0：library 3754 passed / 1 ignored，API 124 passed，Cursor fixture 与 Router lease 各1 passed，doc-tests 0项。后端 Node 全套1910/1910通过；这不包含 UI 自动化。最终版本的严格 Clippy、cargo check、构建、格式检查及本地 smoke 也已通过，成绩见下表；没有使用 phase 之前的旧成绩替代最终代码验证。

前一轮四类 owner 切片 review 时，已区分“长期缓存 owner”和当时尚待收敛的临时路径：`src/image_store.rs::ImageCapabilityStore` 自身只保留路径，`StoreSnapshot` 是每次扫描的临时对象，256 MiB 是磁盘 payload 总量上限；`get_at` 仍在 `fs::read` 时读入整个 payload，GET/HEAD 共用该路径，返回的 Bytes 生命周期尚无独立父 owner。`forwarder.rs::inject_previous_response_context` 的 lookup clone、清理/合并临时 JSON 以及 WS 再序列化也需要沿请求预算明确所有权和峰值。后续在当前 Codex 类别处理这些入口，保留图片完整性/跨进程锁、HEAD/GET 合同及 required-context miss，不将本轮四类长期对象的绿灯写成全部图片/缓存临时分配已覆盖。R4-CORE-03 和实际 Server 对照测量仍未完成，不开始下一 Provider。


R4-CORE-03 后续实现须保持既有成功/用量/重试语义：统一起点使用本地单调时钟，request 与 attempt 分开，另记录 retry wait；不能更改现有 first_token_ms 的统计口径来制造改进。HTTP 的 Body poll/yield 只能称 body handoff，不能据此声称 socket 成功写入；WS 的真实 writer completion 与保守提交决策也要分开：`send_responses_upstream_while_serving_downstream` 在 peer-terminal 与 write-error 竞态时可返回 Sent 以禁止重放，这不证明写入实际成功。语义首内容继续排除已审核 metadata/control/keepalive，终态、取消 drain 和最终 owner 释放分别记录。指标只能使用有界 Provider/surface/phase/result 标签，不使用用户、session、响应 ID、工具参数或任意模型字符串。此段是设计约束，尚未把里程碑功能标成实现。


本切片最终离线验收如下。313 个 Rust 文件在最终编译前冻结摘要，各步骤前后均一致；严格 Clippy 中间还曾发现新测试夹具的多余 `.into()`，删除后对最终源码重新运行全目标 Clippy 和完整 Rust 回归，两者均通过。

| 检查 | 实际结果与范围 |
| --- | --- |
| `cargo fmt --check`、`cargo check` | 全部退出0 |
| `cargo clippy --all-targets -- -D warnings` | 最终版本退出0；没有增加 allow 屏蔽告警 |
| 完整 `cargo test -- --test-threads=8` | library 3754 passed / 1 ignored；API 124 passed；Cursor/Router lease 各1 passed；doc-tests 0项；合计3880通过 |
| 后端 Node 全套 | 1910 passed / 0 failed；不含 UI 自动化 |
| `cargo build` 与本地后端 smoke | 本隔离树实际构建退出0，核对 `.d` 来源和源码摘要后复制独立产物；smoke 原脚本通过临时 cargo launcher 启动该产物，10项HTTP检查通过，listener和临时配置均已清理，含临时token的日志仅留0600文件 |
| Codex reference-delta `--check-sources` | 18 deltas、22份旧 immutable observations、5份 R4 working-tree reviews 与5项 live_pending operation，通过；旧证据未重写 |
| 本仓静态合同 | conformance、Server Provider、Phase0、coverage、UI Provider 静态矩阵、transform、7项 bridge、docs index、redaction、`git diff --check` 全通过；生成文档由源生成 |
| 离线 readiness | `RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 实际退出1，decision=not-ready / verificationState=failed，未做部署测试或真实请求 |

readiness 的本地合同失败来自只读外部 Router：`frontend/components/i18n/locale-provider.tsx`、`src/market_fx.rs` 存在退役 Token Market 路径，`src/models.rs` 缺 Share Contract v8 reader constant，`src/market_billing.rs` 缺保留的 Market capability。另缺8项真实输入，`RUN_TESTS=0` 的本次 readiness 调用自身仍报告 local-contracts-unverified，用户禁止部署测试故保留 deployment-not-tested；不能用上表独立执行的后端绿灯改写该命令的结果。未修改外仓、未削弱审计，五项 Codex 真实验收继续 live_pending，implementationCommit 继续为 null。本轮临时内存路径、CORE-03/实际 Server 测量和 Codex 本类完整 review 尚未完成，总目标保持进行中。


本切片的49文件 Codex 增量已同步回 `/data/projects/tokenswitch-client`。补丁来自实施前文件快照→隔离树，先检查后应用；没有使用相对HEAD的整份diff或整文件覆盖。与并行 Share Market 重叠的 `model_health.rs`、`router_contract.rs`、`state.rs`、`tests/api_contract.rs`，逐文件核对为“同步前主仓内容应用该增量”的精确结果；其余838个主仓文件摘要不变，两个Phase0摘要明确排除后从主仓当前源重新生成。上述隔离 Rust/Node/build/smoke 绿灯仍不代表并行 Market 改动已经整体回归。没有提交、推送、UI自动化或部署测试；当前继续保持 Codex 类别，后续入口见上文临时内存与性能待办。


#### Codex 图片下载与 previous-response 工作集（续接切片）

基于上一轮同步后的新快照继续，仍只推进 Codex。`ImageCapabilityStore` 现在除 root 外持同一进程父账本句柄，不在内存长期缓存图片；256 MiB 仍是磁盘总量。GET 先核对 metadata/文件长度，再预留 payload 与 owner，按固定长度读取并以额外一字节探测拒绝越界，最后验证 SHA-256。Bytes 通过共享 owner 绑定内存，clone/slice 最后释放才归还；父预算不足走既有本地 capacity 503，不当作文件损坏或 Provider 故障。HEAD 仍验证全图 SHA，只循环使用最多64 KiB buffer，保留原 Content-Length、MIME、空 body 及 Router Share 鉴权合同。跨进程文件锁、TTL/淘汰和原子落盘均保留；取消不能强制中止已经启动的 blocking 文件任务，但其完成结果被丢弃时会释放 owner。

previous-response 新增 domain/state 的同步借用回调，proxy 在锁内先预留临时工作集再按原白名单清理/复制工具项；不再先深拷贝缓存 Vec 或当前 input。当前 input 移入合并向量，opaque call ID、完整身份 scope、敏感字段清理和去重合同保留。HTTP/WS 解析前准入保守结构估值，成功后调整到 retained bytes 加工具配对索引 allowance；lookup 前另预留完整 scope 临时 key。再序列化前计精确长度并一次分配。HTTP 输出转入现有 Bytes owner，WS 输出预留移交 normalized turn owner，不重复记同一 wire。缓存存在但本次工作集不足返回 capacity，不能增加 required-context-unavailable 计数或开启重放；真正缓存/身份 miss 继续严格处理。该实现不把 JSON/索引估值称作精确 RSS。

新增7项生命周期/容量用例与原有39项合计46项 Codex R4 专项在最终源码上全部通过。完整 Rust 回归为 library 3761 passed / 1 ignored、API 124 passed、Cursor fixture/Router lease 各1 passed，总计3887 passed；后端 Node 1910 passed / 0 failed。最终 cargo fmt --check、cargo check、严格全目标 Clippy 与构建均退出0。313个 Rust 文件在最终编译前冻结，编译过程中无源码变化；补齐 lookup key 与配对索引 allowance 后重新执行了完整回归，没有以第一轮成绩代替最终验证。

本地 smoke 原脚本使用最终构建的独立副本，10项HTTP检查通过，listener/config/launcher 均清理。为减少构建磁盘占用，smoke 副本仅去除调试信息，并逐个核对 ELF 全部带 SHF_ALLOC 的节的地址、大小、类型和内容摘要保持一致；原构建和副本摘要分别保留，不冒称两者文件字节一致。临时日志为0600，未将token输出到交付文档。Codex reference-delta --check-sources、本仓 conformance/Provider/Phase0/coverage/transform/bridge/docs、UI Provider 静态矩阵、redaction 与 diff 检查通过。

离线 readiness 实际使用 RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0，仍退出1 / not-ready：同一外部 Router 四处合同问题、8项真实输入缺失、该调用自身 local-contracts-unverified 及按约束未做部署测试分别保留。独立后端绿灯不能改写其结果；五项真实 operation 继续 live_pending。R4-CORE-03 统一里程碑、实际 Rust Server 同负载的延迟/取消/阻塞/RSS测量、R4-CX-05 独立决策和 Codex 本类完整 review 仍未完成，不进入下一 Provider。


#### Codex 转发时间里程碑与请求副本（续接切片）

R4-CORE-03 已增加独立 `request_timing.rs`，在 Codex HTTP/WS 的生产转发路径观察 request/attempt：准入、发送、响应头、首 Business 语义内容、HTTP body handoff、WS 本地发送成功、终态与末次已核算 owner 释放。HTTP 起点是转发入口，已接收的 API body 与鉴权耗时不包含其中；WS 从 `response.create` 数据帧开始。保留原 `first_token_ms` 和成功/usage/重试判定。失败后恢复的中间 attempt 不提前发布 request 终态；入队时捕获 attempt，不让迟到的 writer 结果污染下一次尝试，也不把保守 Sent 当成实际写入成功。没有新增 TokenRouter 计时代码审计，时间实现为本仓独立设计；codex2api 既有冻结来源仅支持 owner 生命周期原则。

operation wait 区分 retry、headers、upstream read/write、downstream write/demand、cancel drain，读取等待不跨 body yield；区间可以重叠，不能相加成总延迟。HTTP handoff 不能声称 socket 写成功，WS sink 完成也不证明远端消费。release 由预算最后一个 owner drop 报告，Bytes clone/slice 或 actor 仍持有时不会提前计为释放；取消 drain 不冒充异步 usage 结算完成。结果只含 complete/incomplete/failed/cancelled/retried/unfinished，未归类异常保持 unfinished；有界指标标签不含用户、模型、session、response ID 或工具内容。

请求准备检查同时收敛三处副本：HTTP 的 opaque previous_response_id 在复制前准入，WS 直接借用 ID；嵌套 response body 用 take 移出，active body 在最后一次借用后移交。保持原 ID 字节、空字符串、平面/嵌套请求与 required-context miss。此项不声称周边所有 policy normalization、parser/library scratch 或图片目录扫描已完整核算。

新增10项回归覆盖 metadata/control/liveness、重试起点与结果隔离、空终态、HTTP handoff、末次 Bytes 释放、取消 drain、完成后的迟到关闭、生产 HTTP 转发/聚合、WS 入队 attempt、opaque ID 容量与嵌套请求抽取。最终完整 Rust 日志确认56项 Codex R4 专项全部通过；完整回归为 library 3771 passed / 1 ignored、API 124 passed、Cursor fixture/Router lease 各1 passed，合计3897 passed。后端 Node 为1910 passed / 0 failed。格式/check、严格全目标 Clippy、完整测试和 build 全部退出0，314个 Rust 文件在格式化后冻结，整个有效编译过程无源码变化。一次在格式化结束前误启动的专项编译已主动停止（143）并排除；静态检查中误写的不存在脚本也已排除，随后仓库实际 redaction 检查通过。

最终构建的独立去调试副本通过原本地 smoke 的10项 HTTP 检查；全部 ELF SHF_ALLOC 节的地址、类型、大小和内容摘要保持不变，原件/副本 SHA 分别留存。listener/config/launcher 均已清理，日志0600。Codex reference-delta --check-sources、conformance、Server Provider/Phase0/coverage、transform/bridge、文档索引、UI Provider静态矩阵和差分检查通过。验证仅覆盖隔离树，不覆盖主仓并行 Share Market 变更；没有UI自动化或部署测试。

本时间切片已以14文件增量同步主仓，874个无关文件在同步期间保持原摘要，两份Phase0生成件按主仓源重新生成；同步时主仓HEAD为075924cb3730eca0a300648a9d4c87e83c2c8dea。主仓重跑上述静态审计全部通过。离线readiness明确使用RUN_TESTS=0 / RUN_REAL=0 / RUN_DEPLOYMENT_TESTS=0，实际退出1、decision=not-ready、verificationState=failed：外部Router四处合同问题、8项真实输入缺失、local-contracts-unverified与deployment-not-tested分别保留。主仓静态绿灯与隔离树后端回归不合并宣称为并行Market的全量集成验证。

仍仅处理 Codex：真实 Rust Server 同工作负载 p50/p95/p99、首语义内容、取消释放、读写阻塞与 RSS 测量，R4-CX-05 独立压缩决策及本类完整 review 尚未完成。新时钟的 fixture 不是性能改进或厂商接受证据，五项真实 operation 继续 live_pending；不进入 Cursor。


#### Codex 实际 Server 探针与回退写入观测（正式采样中）

以下更新接续上文各历史切片；旧段落中的待办和旧验证成绩保留其当时范围，当前状态以本段及后续正式收口段为准。新增 `src/test_support/codex_server_probe.rs` 和 `scripts/bench/codex-server-probe.py`，仅在 Linux 的独立、默认 ignored 测试进程装配真实 `api::app_router`、TCP listener、正常 v2 签名 Share ingress 和固定合成 CodexOAuth 绑定。HTTP/WS endpoint override 只使用既有 cfg(test) 入口；在启动 API listener 前，核对 runtime plan 的 scheme、127.0.0.1、精确临时端口及无 credentials/query/fragment。没有新增生产任意 endpoint 开关，也没有引入 proxy→api/clients 依赖。

四条路径是 native WS、WS 的 HTTP fallback、HTTP SSE 和 HTTP JSON 聚合；四种输入复用旧 codec 探针的 short、long_history、tool_history、base64_entropy 生成器及原始输入摘要。另有三条流路径的取消与慢读，合计22行。准备输入包含 stream 选择，WS 的 response.create envelope 在其后添加；实际送达假上游的规范化应用字节另计，两者均不含 transport framing、headers 或 TLS。正式采样采用101次/项，慢读31次/项，各排除5次 warmup；分位数按 nearest-rank 计算。每次要求仅一次上游 generation，并等待末次 request owner 释放及 high-water 回调后再清 warmup。

慢读输出为8 MiB、每个客户端 chunk/frame 延迟5ms；使用16个已完成512 KiB message item，再由既有稀疏 terminal 重建，保持每个 HTTP SSE 未完成事件低于2 MiB，未放宽128 MiB完整事件或其他生产限制。HTTP 取消丢弃 body；WS 明确发送 Close 并等待有界 peer closure 后丢弃 socket。Server cancel_drain 与客户端返回后观察到 owner release 是不同起点；HTTP 首到达字节与 Server first_semantic 也分别记录。

前期试运行边界均保留：错误注册 /responses 已改为 /v1/responses；8 MiB terminal 的单行、随后多行形状都不满足既有整个 pending-event 的2 MiB上限，多行并不能绕过该限制；立即 Close/drop 曾得到2次cancelled和1次failed，后改为等待关闭握手，未改生产分类。另一次 settingsConfig 中的测试 WS URL 未进入 runtime plan，可能回退默认厂商地址，已停止并排除该轮，不能把它记作“零可能厂商连接”或 live/性能证据；未使用真实用户凭据。最终装配直接安装测试 runtime plan，并在 API listener 启动前校验回环端点。

实际小样本还暴露一处生产观测遗漏：六条 fallback_ws 行均缺 downstream_write 和 downstream_write_completed。红灯记录来自当时实际 Server 报告，而非猜测。`relay_codex_http_fallback_event` 现在只对实际 sink await 计等待，Ok 后记写入完成，保留原来的错误返回和生成/用量/重试语义。新增普通回归通过真实 TCP WS 验证交付、等待/完成标记，并确认单次发送不会制造 first_semantic、terminal 或成功结果。两条 WS 的探针也增加对应断言。

最终生产代码与探针上，315个 Rust 文件格式化后冻结；cargo fmt --check、严格全目标 Clippy、cargo check、完整 cargo test 和 cargo build 均退出0，编译期间源摘要未变。完整 Rust 为 library3772通过/2忽略、API124通过、Cursor fixture及Router lease各1通过，共3898通过/2忽略，其中57项 Codex R4 专项通过；独立小样本22行全部通过。新构建的独立 strip-debug 副本逐个核对全部 ELF SHF_ALLOC 节不变，原本地后端 smoke 的10项HTTP检查通过，listener/config/launcher均清理，含临时token的日志保留0600。

正式101/31次采样正在运行，当前没有正式分位数或最终数据审计成绩。RSS采样覆盖整个debug测试进程，包含Server、假上游、客户端、collector、1ms sampler及allocator retention；逻辑账本不是allocator分配计数或RSS，顺序负载也不是生产容量或并发部署压测。普通生产后台调度及Router tunnel未启动；没有前后提速声明。新数据合同的后端Node、reference-delta和文档审计仍待正式资产冻结后执行，不能以较早的1910项Node成绩替代。验证继续只覆盖隔离树，不包含主仓并行Share Market修改；五项真实operation保持live_pending，没有UI自动化、部署测试、提交或推送。


#### Codex 正式 Server 测量、压缩决定与本类 review

正式报告已冻结至 `assets/contract/codex-r4-server-probe.json`，采集时间 `2026-10-27T15:10:55.508414532+00:00`。四路径22行全部完成：19条普通/取消行各101个 measured samples，三条慢读行各31个，合计2012次 measured generation；另有110次 warmup。每次恰好一次上游生成，request owner release 和 high-water 回调均达到预期，两个WS路径均有真实下游写入等待/成功观测；warmup不进入分位数。最终driver记录314个Rust/构建输入文件的聚合摘要及三个探针文件的摘要，测量前后均一致；外层runner另冻结315个Rust文件。测试二进制摘要、工作树HEAD、主机/编译配置与清理结果均在资产中，没有把未提交实现写成提交态。

下表是同一debug装配的实测基线，所有延迟均为毫秒，单元格顺序为p50 / p95 / p99。Server起点是已完成API接收/鉴权后的转发入口或WS数据帧接收；客户端WS turn起点不含握手，HTTP客户端起点包含入口处理。HTTP首到达可只是启动字节，不能替代本表的首语义内容；这些时钟也不能直接相减归因。

| 路径 | 输入 | Server首语义内容（ms） | 客户端完成（ms） |
| --- | --- | --- | --- |
| native_ws | short | 24.510 / 26.191 / 27.744 | 40.277 / 42.879 / 43.731 |
| native_ws | long_history | 281.681 / 314.307 / 316.335 | 358.120 / 402.029 / 403.242 |
| native_ws | tool_history | 583.926 / 606.775 / 611.272 | 702.385 / 745.245 / 763.004 |
| native_ws | base64_entropy | 249.158 / 272.918 / 282.709 | 327.087 / 356.748 / 367.917 |
| fallback_ws | short | 27.120 / 28.597 / 29.290 | 43.551 / 45.322 / 46.555 |
| fallback_ws | long_history | 830.322 / 845.595 / 855.010 | 903.036 / 918.619 / 927.266 |
| fallback_ws | tool_history | 1654.884 / 1666.941 / 1673.864 | 1765.326 / 1808.362 / 1812.899 |
| fallback_ws | base64_entropy | 768.963 / 784.765 / 825.104 | 842.945 / 858.586 / 899.010 |
| http_sse | short | 8.638 / 9.805 / 10.249 | 84.096 / 88.241 / 91.664 |
| http_sse | long_history | 533.205 / 536.208 / 537.722 | 717.496 / 722.336 / 725.935 |
| http_sse | tool_history | 1117.901 / 1126.632 / 1133.979 | 1375.593 / 1385.668 / 1392.931 |
| http_sse | base64_entropy | 478.816 / 484.164 / 485.661 | 673.277 / 680.405 / 794.893 |
| http_json | short | 23.175 / 25.455 / 26.137 | 47.515 / 49.872 / 50.772 |
| http_json | long_history | 545.328 / 558.365 / 566.444 | 719.633 / 731.188 / 738.951 |
| http_json | tool_history | 1148.251 / 1160.026 / 1168.767 | 1395.008 / 1408.014 / 1418.543 |
| http_json | base64_entropy | 491.796 / 497.933 / 512.000 | 674.976 / 682.351 / 704.103 |

取消测量分别保留客户端调用返回、返回后观察到owner释放及Server明确取消至末次owner释放三个口径，不能把关闭握手耗时或两者的差值解释为生产取消成本。

| 路径 | 客户端返回（ms） | 返回后观察释放（ms） | Server cancel_drain（ms） |
| --- | --- | --- | --- |
| native_ws | 102.194 / 117.318 / 121.525 | 0.059 / 0.075 / 0.103 | 10.725 / 20.034 / 21.453 |
| fallback_ws | 56.209 / 60.184 / 62.282 | 0.058 / 0.089 / 0.094 | 4.566 / 5.121 / 5.276 |
| http_sse | 20.314 / 22.411 / 24.250 | 3.165 / 4.450 / 4.673 | 0.133 / 0.205 / 0.254 |

8 MiB慢读仍按每个客户端chunk/frame延迟5ms；HTTP chunk边界由传输决定，WS按frame延迟，因此不同路径的客户端完成时间不能直接作为协议优劣结论。31个样本的nearest-rank p99就是该行最大值。

| 慢读路径 | 客户端完成（ms） | Server首语义内容（ms） | 整进程采样峰值RSS（MiB） |
| --- | --- | --- | --- |
| native_ws | 1689.347 / 1716.930 / 1781.334 | 19.544 / 51.044 / 151.501 | 279.88 |
| fallback_ws | 3808.549 / 3844.502 / 3848.216 | 556.684 / 572.877 / 576.187 | 289.90 |
| http_sse | 5357.623 / 5396.810 / 5398.935 | 553.949 / 558.125 / 560.550 | 318.34 |

全部行的整进程采样RSS峰值为318.34 MiB，采样逻辑保留量峰值为8415379字节。RSS包含Server、假上游、客户端、collector、1ms sampler和allocator retention；顺序执行、debug代码、warmup及前面各行会影响后续RSS，不是独立生产Server的容量或前后提速证据。请求owner释放后仍可能有物理socket/actor父账本owner，当前非零行记录为`[["native_ws", "short", 20104], ["native_ws", "long_history", 20104]]`；后续物理owner释放与request owner释放不同，不能声称每一行父账本均为零。没有allocator分配计数，采样也可能漏掉更短峰值。普通后台调度和Router tunnel没有启动，进程父预算维持默认观测模式，不能据此设置部署硬阈值。

R4-CX-05本轮决定为`keep_current_encoding`：HTTP出站、下游和WS编码保持现状，候选本轮关闭。CLIProxyAPI的出站压缩有端点/身份/大小/收益门槛，下游另处理协商、Vary和SSE flush，WS另协商扩展；codex2api采用不同默认值与路径策略。codec压缩率与当前未压缩Server基线都不能证明厂商接受、网络收益、flush安全、codec scratch预算或WS协商。因此没有引入新压缩、通用400/415后明文重发或生成重放；未来启用必须重新具备相同端点/rail的真实接受证据、owner预算和相称的传输对照。

本类review逐项核对CX01～05及Codex的CORE02/03入口：phase在标准协议的有损边界明确，metadata/control不制造业务内容或成功，中断ACK独立于生成终态，被动quota不写token/健康冷却，身份/代际栅栏、固定绑定、create发送后不透明HTTP重放、缓存/临时工作集owner和实际写入计时保留各自所有者。未新增TokenRouter计时业务源码研究，时间模型是本仓独立设计。旧18条source delta、22条不可变observation及历史codec资产不覆盖；新增第七份R4-CX-05 review和本类working-tree review，implementationCommit仍为null。五项live operation仍live_pending；其他Provider的独立缓存、计时范围和最终跨类review继续待做。

上文的正式采样中、旧Node成绩和旧待办均为当时记录。本段关闭实际Server测量与本轮压缩决策；最终数据合同、当前后端Node、静态审计及保护并行Share Market的主仓增量同步结果在下文追加，不以隔离树完整回归替代并行修改的集成验收。没有UI自动化、部署测试、提交或推送。


正式资产冻结后的最终后端审计：新增纯数据合同5/5，当前完整后端Node为1917/1917、0失败。第一次全套运行是1914通过/1失败：产品边界审计没有继承src/lib.rs中cfg(test)外置模块的条件，误将探针客户端归为生产构造器。只修审计及其Node回归，不改已测Rust/driver/fixture：仅对声明式crate root的显式测试模块识别继承，出现生产模块/路径/include引用则撤销排除；注释、字符串、未知path属性不获得豁免，目录名本身不授权。新增两项回归包含上述正反例，最终全套重跑通过；生产代码绕过统一HTTP构造器的拒绝继续有效。

最终14项数据/后端/静态检查均通过，包括Codex reference-delta --check-sources、conformance、产品边界、Server Provider、Phase0/coverage、transform/bridge、文档索引、UI Provider静态矩阵、脱敏与差分；另核对五项状态写入/依赖方向检查。独立重建全部22行prepared JSON并核对字节数/摘要，也核对四个原始codec输入；正式报告SHA-256为042c158555d9103998067ad9edf6506adb72311976eca7ffca64cfc9372b7e20。315个已冻结Rust文件在这些后端检查中继续不变；没有为JS审计改动重复宣称新Rust编译或新的厂商接受。17文件主仓增量预检无重叠，实际同步及主仓离线readiness结果待下文记录。


Codex 主仓同步与离线收口：按post-timing基线重新生成17文件增量，预检及应用均无重叠，876个无关文件逐项摘要不变，没有新增无关文件；Phase0两份生成资产从主仓源码重新生成。同步时主仓HEAD为075924cb3730eca0a300648a9d4c87e83c2c8dea，这不是隔离树回归的e5b9e83基线。主仓cargo fmt --check及12项相关静态/源码/文档检查全部通过，文档索引为51文件/146链接，核验期间Rust源码未变。没有在主仓重新运行包含并行Share Market改动的完整Rust回归，3898/1917/10等完整成绩继续保留原隔离范围。

本轮实际RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0的离线readiness退出1、decision=not-ready。外部Router合同仍有四处失败：frontend/components/i18n/locale-provider.tsx及src/market_fx.rs含退役Market端点，src/models.rs缺Share Contract v8 reader constant，src/market_billing.rs缺保留Market能力；同时缺八项真实输入，local-contracts-unverified和deployment-not-tested仍阻塞。未修改Router或放宽门禁。Codex本类离线状态收口为offline_complete，五项真实operation继续live_pending；提交态implementationCommit=null，本轮未提交或推送。随后仅进入Cursor，其他类别和最终跨类review仍未完成。


### 20.5 Cursor：R4-CUR-01 与长期资源父预算

**范围与来源。** 续用隔离树 `/data/projects/tokenswitch-r4-codex-review.15ykc9zh`，以 Codex 收口后的独立增量基线开始；底层提交仍为 `e5b9e83ad488448473ad604fb855fbe28dd5f456`，不包含主仓并行 Share Market 的完整集成。已读取 Cursor/AGENTS.md 与 OmniRoute 根约定，按冻结 `443d66996d69d7ecf887fd61158404a3cca1b192` 读取 `cursor.ts`、`agentEndpoint.ts`、`builtinToolBridge.ts`、`cursorSessionManager.ts`，排除 21 个 tracked/1 个 untracked 变更。未发现新的专用 wire 缺口；动态 endpoint、工具约束、双 rail 和身份 fencing 继续使用已有实现。

**实际补强。** running/parked session 原已通过请求 reservation 接入父预算；本片为 completed Responses、API-key token/cooldown、模型/endpoint cache、discovery/exchange single-flight 和冷续接 claims 增加独立 RAII 归属。缓存和注册表使用有界 B-tree，索引按稀疏节点保守估算，避免删除条目后空 HashMap capacity 脱离账本。completed-cache 保持 10 分钟 TTL、64 MiB serialized 总量、8 MiB 单项、2000 项；序列化大小采用有上限的计数 writer，避免为判断能否缓存先分配完整 JSON 副本。其余原有 TTL、容量和精确身份条件不变。

- 新 single-flight 在发网前预留父预算；不够时返回本地 memory-capacity，避免未计量的并发 discovery/exchange。
- continuation claim 全批预留成功后才发布；父预算拒绝不消费半批 ID，使用既有 `tokenswitch_request_memory_exhausted` 分类。条目数量耗尽仍保留独立 claim-capacity 错误，不把两者混淆。
- 同 key 替换若无法缓存，会移除旧 token、目录、endpoint 或 completed context；旧授权不会因容量压力复活。新获取的 token/目录/endpoint 仍可供当前调用者使用而不保留；completed context 缓存失败不改当前响应，后续缺失照既有 state-loss 合同处理。
- 关闭 session 时释放实际 Vec/String/HashMap capacity 和 opaque local-task state；先移除索引，再缩容 reservation。外部仍持有关闭后的 Arc 时保留外壳费用，直到最后 owner drop。parked 续接先向新请求预留，父预算失败仍保留原 owner 至关闭清理。
- 独立缓存和 claims 保持惰性过期；parked h2 继续使用主动 TTL timer。不能声称所有缓存到期时都已有后台 sweep，也不能把注册表删除等同于整个父账本归零。

**验证与反例。** 结构审查确认上述独立缓存原不接父预算，关闭的 `.clear()` 也保留了容器容量。首次 Cursor 定向运行 360 通过/1 失败：旧测试关闭会话后仍持 Arc，却断言预算为零，新账本正确留下 1,898 逻辑字节外壳。已改为先检查只留小外壳、再在最后 Arc 释放后归零；失败日志独立保留。h2 夹具首次严格编译另报异步请求体 `Unpin` 错误，固定 body 后严格全目标 Clippy 与 364 项 Cursor 定向测试通过；这轮包括 15 项新增 R4 测试。随后补充第 16 项转义 JSON 长度边界，随最终完整回归验收。

16 项 R4 合同覆盖 cache/request clone 双 owner、父预算拒绝、替换/计数淘汰/惰性过期、credential/目录/endpoint 归属、原子 claim、single-flight waiter、parked 转移失败和关闭外壳。纯回环 h2 假上游实际观察取消和首内容超时后上游 request 结束、response owner drop；OAuth CLI 与 API-key SDK 两 rail 的 parked TTL/容量淘汰均关闭旧流，新的 token 代际下迟到工具/response ID 不能获得旧 stream。夹具只组装本地传输和 registry，未访问厂商、未放宽生产 HTTPS/endpoint 校验，也不证明真实刷新/工具/图片接受性。

**计时、证据与回退。** 本类已有 `firstTokenMs` 从 native AgentService driver 入口计时，晚于共享 request preparation 与 managed-auth refresh；只有非终态批次的渐进业务输出才有首内容时间，header、KV/context/heartbeat 不满足 first-output deadline。h2 deadline 从发出请求开始，工具续接后重置绝对首输出阶段。本片记录该范围，未新增完整 milestone 或成功 socket-write 计量，也无 Cursor 的 RSS、p50/p95/p99、生产并发或提速结论。新的 R4 working-tree review 不修改八条旧 observation、旧 CUR-N2 no-wire 结论和两 rail receipt schema；`implementationCommit=null`，OAuth/API-key 各自 `live_pending`。父预算默认继续只观测，回退可重启并设 `TOKENSWITCH_PROCESS_MEMORY_BUDGET_MB=0`，不撤销请求预算、身份栅栏、有界缓存或实际释放逻辑。

**最终离线检查。** 最终 `cargo fmt --check`、`cargo check`、严格全目标 Clippy、完整 Rust **3914 passed / 2 ignored** 与 `cargo build` 通过；其中 16 项 R4 新用例全部通过。冻结输入在各 Rust 步骤及后端审计期间均未变。后端 Node **1917/1917** 和另外 12 项源码/Provider/conformance/产品边界/Phase0/coverage/bridge/文档/静态 UI matrix/脱敏/差分检查通过。新构建的本地后端 smoke **10/10**，strip-debug 副本全部 ELF SHF_ALLOC 节保持一致，listener、临时 config 和 launcher 清理完成，日志为 0600 且不输出完整 token 日志。上述成绩的范围均为隔离树，不能声称涵盖主仓并行 Share Market 完整集成。

**主仓增量同步与离线 readiness。** 18 个源/文档文件按 Codex 收口基线生成增量，无重叠地应用到主仓 `075924cb3730eca0a300648a9d4c87e83c2c8dea`；876 个无关文件摘要不变，未新增无关文件。coverage 与 Phase0 三份生成件从主仓重新生成。主仓 `cargo fmt --check` 及 12 项相关源码/合同/文档/脱敏/差分检查全部通过，核验期间 Rust 源码不变；这不替代包含并行 Share Market 改动的主仓完整 Rust 回归。

本次 `RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 离线 readiness 实际退出 1、`not-ready / failed`：外部 Router 的两处退役 Market 端点、缺 Share Contract v8 reader constant、缺保留 Market 能力四处合同问题仍在，八项真实输入缺失，且保留 `local-contracts-unverified` 和 `deployment-not-tested`。未修改外仓或放宽门禁。Cursor 本类离线切片收口，两个 rail 仍 `live_pending`，`implementationCommit=null`；下一类为 Grok，八类总体与最终跨类 review 仍未完成。没有提交、推送、子代理、UI 自动化或部署测试。


### 20.6 Grok：R4-GR-01 与媒体/replay/目录资源归属

范围延续 Cursor 收口后的隔离增量基线，底层提交仍为 e5b9e83，未覆盖主仓并行 Share Market 完整集成。已按 Grok/AGENTS.md 核对推荐 grok2api@e2fd7ab4 和 sub2api@ab99d56e 的提交态：前者干净，后者六项未提交修改排除；CLI adapter/gateway、Web/SSO边界、凭据CAS、free quota与CLI身份七份文件的精确来源追加到r4Sources，旧历史不覆盖。

R4-GR-01决定 keep_current_retry_contract：参考在gateway逻辑请求外生成Idempotency-Key，TransientRetry跨selector尝试递增，5xx排除525/526。目标不存在该新5xx重提交合同，也不自动生成这两个header；回环实际观察500/503/525/526各一次POST，并确认不信任客户端自报计数。保留同绑定401、明确proof拒绝和WS→HTTP fallback的原有turn、attempt/elapsed与commit门槛。已有凭据CAS测试覆盖旧refresh success/failure晚到、bearer切换后迟到replay提交；不另造账号池。新header/版本接受性继续live_pending；Web consent/Imagine、质量自动重试/封号、95%本地估算额度均不迁入。

本片补父预算的长期owner：replay proof与CAS占位改B-tree，缓存miss可不安装generation，替换预留失败移除旧proof；请求clone和缓存分别计费。媒体归属采用不可变Arc表，候选在复制条目前预留，持久化/读取共享同表；容量或写盘失败保留旧表，最后Arc释放才退账。schema4、4096项与既有身份键不变。模型目录Arc payload、128项、revision/凭据门槛不变；无法发布新目录返回本地503而不刷新凭据。OIDC/JWKS各8项，预算拒绝只跳过缓存，当前文档继续按原验证处理。序列化大小改有上限计数writer，不为校验再分配完整副本。

复核发现媒体任务提交通用错误分支会将新本地容量错误记为Provider失败；已单独走memory-capacity日志/usage和capacity shed，回环验证无账号健康处罚且不重放。若上游已生成任务而本地归属提交失败，任务可能已存在；此时失败关闭，不声称跨上游/磁盘原子性。逻辑稀疏树/JWK估算不是RSS，控制面响应/解析/持久化scratch和一般账号/config状态不在全覆盖声明内。缓存仍惰性过期，未增加后台sweep。本类firstTokenMs各自起点已记录：HTTP晚于绑定/准入、早于adapter/auth refresh；WS从UsageTurn开始，晚于API鉴权和物理连接；媒体另从执行入口开始。没有新增全milestone、成功socket-write、Grok分位数/RSS或提速结论。

首轮生产cargo check通过，新增测试因误用未引入uuid而编译失败；改用现有opaque_id，未新增依赖。修复后严格全目标Clippy、Grok定向281/281通过，其中16项R4合同覆盖独立owner、cache miss/替换/淘汰/过期、Arc最后释放、候选准入/写盘失败、目录/JWKS压力、转义JSON和实际错误分类。两轮Rust调用均冻结输入，期间未变；失败记录保留。完整Rust、后端Node、本地smoke、主仓同步和readiness尚在收口，不能以定向结果冒充全量。三个真实operation仍live_pending，implementationCommit=null；最终跨类review未完成，无UI自动化、部署测试、提交或推送。


完整回归期间补审发现媒体快照的提交后错误对账会再次申请整表resident owner；old/live与candidate恰占满预算时，即使磁盘已提交也可能无法确认。已为通用持久化trait增加可覆盖的对账值读取入口，Grok特化只加载短期plain store/value，不制造第三份长期owner；其他存储保持默认语义。第17项R4回归模拟已写盘后报错，在两个owner耗尽预算时仍确认提交，且最后释放归零。原先所谓final一轮仅fmt/check及Node1917、12项静态检查完成，完整Rust仍在编译时主动中断（exit130），没有完整Rust/build/smoke结果；该轮报告与日志以pre-reconcile单独保存。以下最新全量验证须覆盖修复后的冻结输入。


Grok 修复后完整离线检查：fmt/check、严格全目标Clippy、cargo build通过；完整Rust为3931通过/2忽略，其中17项新增R4全部通过。后端Node1917/1917及另外12项相关源码/合同/文档检查通过，另核对五项状态写入/分层约束。全部385份冻结构建输入在各Rust阶段及后端检查期间不变。新构建本地后端smoke10/10，strip-debug副本全部SHF_ALLOC节一致，临时listener/config/launcher已清理，日志0600且未公开token日志。成绩范围是隔离树，不包含主仓并行Share Market完整集成。媒体提交后对账不申请第三份resident owner，容量错误不罚账号；review保留固定绑定、commit/CAS、可选缓存miss及未覆盖scratch边界。下一步只同步本类16文件增量并核验主仓，不将新实现冒充提交态或厂商真实接受。


Grok 主仓同步与收口：16个源/文档文件按Cursor收口基线增量应用，src/state.rs与并行主仓有差异但hunk预检/应用均无冲突，880个无关文件摘要不变、无新增无关文件，coverage和Phase0三份生成件从主仓重生。主仓fmt及12项相关源码/合同/文档检查通过，核验期间Rust源码不变；不替代并行Share Market的完整Rust集成。实际RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0 readiness退出1/not-ready：外部Router两处退役Market端点、缺Share Contract v8 reader constant及缺retained Market能力四处问题仍在，八项真实输入、local-contracts-unverified和deployment-not-tested保持阻塞。未修改外仓或放宽门禁。Grok离线切片收口，三个operation仍live_pending，implementationCommit=null；下一类Kiro，随后CodeBuddy与最终整体review。无提交、推送、子代理、UI自动化或部署测试。


### 20.7 Kiro：R4-KI-01 与 Prompt Cache/writer 资源归属

推荐kiro.rs@9066e9c4/tree5d22f040工作树干净，七份提交态来源已追加，未执行外仓。contextUsage减输出继续shadow-only/live_pending，metadata/metrics/显式零的优先级与四auth kind×两region合同不变。现有CRC、16MiB frame、空参数恢复、身份scope、SQLite CAS和Compact零发网均保持。

本片已实现独立缓存/dirty owner、B-tree索引、pending与in-flight合计8192上限、原子发布前准入，以及无writer不积累无用dirty。失败批次移动owner回队列，不需再次预留，旧batch不能覆盖新generation；容量拒绝保留原TTL/state/删除记录，只停止本次可选估算，不制造命中、不罚账号、不改变vendor usage。expiry仍惰性，SQLite/legacy启动解析及连接scratch不在完整覆盖声明。逻辑估算不是RSS。

十三项R4回归已写入：七项Prompt Cache/写盘合同、四项目录/IDE owner合同及两项真实EventStream adapter owner合同；后者覆盖取消、EOF、截断和idle timeout，外部Bytes在stream drop后可继续持有owner，最后释放才退账。它们不证明厂商socket或取消健康分类。已有firstTokenMs/完整frame与idle deadline口径保持，没有新增milestone、socket-write或性能分位数。当前尚待编译/完整离线回归和主仓增量同步，不能以已写测试冒称通过。八路RUN_REAL=0均blocked_inputs/live_pending，无UI自动化、部署测试、提交或推送。


Kiro 资源清单复核补入独立模型目录与IDE版本缓存：原模型HashMap没有计数上限/统一惰性清理；现B-tree最多128目录，5分钟fresh/24小时最大stale不变，cache snapshot的Arc payload/owner共享直到最后释放。发布前预留，压力下移除被替代旧目录，当前已获取结果继续返回且不缓存；IDE仅一份可选保留值。四项新增回归核对最后owner、替换拒绝、淘汰/到期、IDE压力。控制面返回Vec/String投影及解析scratch未因此全覆盖。原有跨区域discovery候选只在既定条件下保留，不扩大推理的区域/认证rail恢复。第一轮fmt/check/严格Clippy通过后，在Rust定向测试编译阶段主动中断（exit130）补齐此遗漏，完整测试未获结果；旧报告保存，新输入须重新验证。

第二轮冻结387份构建输入后，fmt/check、严格全目标Clippy及Kiro定向243/243通过，十三项新增R4全部通过，输入在所有步骤间不变。review仅提升为working_tree_fixture_verified，仍不是提交态或厂商真实接受；implementationCommit=null，八路live_pending。接下来冻结最终资产，执行完整Rust、后端Node、相关审计及本地smoke，再按本类增量同步主仓。


Kiro 修复后完整离线检查：最终fmt/check、完整Rust3944通过/2忽略及cargo build通过，其中十三项R4全部通过；严格全目标Clippy引用第二轮相同321份Rust源码的通过记录，之后只更新review状态JSON，未改变Rust实现。387份最终冻结输入在Rust步骤与后端审计中不变。后端Node1917/1917及12项相关源码/合同/文档审计通过，另核对七项状态写入/依赖方向约束。本地后端smoke10/10，strip-debug副本全部SHF_ALLOC节一致，临时listener/config/launcher清理完成、日志0600。review核对dirty与in-flight owner移动、批量准入原子性、旧generation不能覆盖新状态、目录压力不复活旧授权及EventStream输出Bytes末次释放；计量优先级、CRC/截断和固定身份仍保持。逻辑保留量不等于RSS，不声称解析/SQLite内部scratch已全覆盖，也不证明厂商socket、八路真实接受或取消健康分类。结果范围是隔离树，未包含主仓并行Share Market完整集成；八路继续live_pending，implementationCommit=null，下一步按本类增量同步主仓。


Kiro 主仓同步与收口：13个源/文档文件按Grok收口基线增量应用，hunk预检及应用无冲突，885个无关文件摘要不变、无新增无关文件；coverage及Phase0三份生成件从主仓重生。主仓fmt及12项相关源码/合同/文档检查通过，核验期间Rust源码不变；不替代主仓并行Share Market完整Rust集成。实际RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0 readiness退出1/not-ready：外部Router四处合同问题、八项真实输入缺失、local-contracts-unverified及deployment-not-tested仍在，未修改外仓或放宽门禁。Kiro离线切片收口，八路真实验收仍live_pending，contextUsage减输出仍shadow-only，implementationCommit=null。下一类CodeBuddy，之后做最终跨类review；无提交、推送、子代理、UI自动化或部署测试。


### 20.8 CodeBuddy：R4-CB-01 与目录/并发发现资源归属

只读研究cli2api@c7e4e73f/tree06520c39的客户端身份、refresh、response-head deadline和WAF相关实现/测试，共11份committed对象及明确函数锚点；排除未跟踪proxy.html/proxy.md，未执行外仓。本仓已有超时、非认证refresh分类、11128诊断、11148历史修复、终态usage和取消guard，不重复从零开发。参考CLI2.161.0、Global/CN Desktop5.8.4/5.8.3、IDE2.168.2及chat-only IDE/Product/Session组合只构成差分候选。没有本仓两站真实接受证据，保持现有2.142.0整套身份与目录来源，不单独升UA，不把Global desktop目录更多模型外推到生成。个人CLI X-Private-Data=false保持；企业不随此项开放。WAF正文重写不采纳。

本地目录改为最多128项B-tree，保留8分钟fresh/24小时最大stale，查询或发布惰性清理。不可变Arc payload与resident reservation共享到最后snapshot释放；同key新目录无法缓存时移除旧授权，当前新结果仍可用且不缓存。新single-flight发目录请求前准入父预算，最多128个活跃/保留注册；等待者与guard共享owner。容量拒绝经state/API/forwarder映射为本地503 memory-capacity，不刷新、不重放、不计Provider NetworkFailure。索引/旧snapshot保留量为逻辑估算，控制面fetch/parse及不缓存结果scratch不宣称全覆盖。

八项R4回归已写入：六项目录/flight owner合同、两站×三入口的目录准入拒绝零请求/无lease泄漏、提示词/思考/工具结果正文保真；尚待编译通过。现有两站三入口报文、固定账号401及取消/终态尾部usage夹具继续复用，未伪造新身份接受。firstTokenMs仍是现有尝试起点至第一个非空下游transform输出，header与body/idle deadline保留各自范围；没有新增milestone、socket-write或性能结论。两站RUN_REAL=0均blocked_inputs/live_pending，implementationCommit=null；完整验证及主仓同步待做，最终跨类review仍未完成。


CodeBuddy 首轮冻结388份构建输入，fmt/check、严格全目标Clippy及定向121/121通过，八项新增R4全部通过，输入在所有步骤间不变。先前“尚待编译”是当时状态；review现为working_tree_fixture_verified，实施提交仍为null，两站继续live_pending。随后冻结最终证据并完整验证，尚不宣布主仓完整集成或最终跨类review完成。


CodeBuddy 修复后完整离线检查：最终fmt/check、完整Rust3952通过/2忽略及cargo build通过，八项R4均通过；严格全目标Clippy引用首轮相同322份Rust源码的通过记录，之后只更新review状态JSON。388份最终冻结输入在Rust步骤与后端审计期间不变；后端Node1917/1917、12项相关源码/合同/文档审计和七项状态写入/依赖方向检查通过。新构建的本地后端smoke10/10，strip-debug副本全部SHF_ALLOC节一致，临时listener/config/launcher已清理，日志0600。review确认目录snapshot直到最后Arc释放才退账，替换拒绝不复活旧授权，single-flight waiter/guard保留owner，容量拒绝在两站三入口零出站且不刷新或罚账号；提示词、思考与工具正文保持。逻辑索引估算不代表RSS，控制面获取/解析及不缓存结果scratch不在全覆盖声明。成绩范围为隔离树，不含主仓并行Share Market完整集成；两站真实接受仍live_pending，保留2.142.0整套身份和目录来源，implementationCommit=null。下一步仅同步本类增量并核验主仓。


CodeBuddy 主仓同步与收口：14个源/文档文件按Kiro收口基线增量应用，hunk预检及应用无冲突，885个无关文件摘要不变、无新增无关文件；coverage及Phase0三份生成件从主仓重生。主仓fmt及12项相关源码/合同/文档检查通过，核验期间Rust源码不变；不替代主仓并行Share Market完整Rust集成。实际RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0 readiness退出1/not-ready：Router四处合同问题、八项真实输入缺失、local-contracts-unverified及deployment-not-tested保持，未修改外仓或放宽门禁。CodeBuddy离线切片收口，Intl/CN两站仍live_pending，保留2.142.0身份及原目录来源，CB-N4保持禁用，implementationCommit=null。随后进行最终跨类review，包括早期独立缓存和Cursor取消分类的复核；无提交、推送、子代理、UI自动化或部署测试。


### 20.9 最终跨类 review：缓存所有权、取消分类与交付范围

本节复核八类 R4 切片，沿用 CodeBuddy 收口后的隔离基线。外部推荐仓仅作为既有提交态研究证据，本次 review 不执行或修改外仓，也不引入新账号池、版本头或能力开关。主仓并行 Share Market 改动继续按增量保护；完整后端成绩属于隔离树，不能替代主仓并行改动的完整集成。

**实际发现与修复。** 以下是代码中独立复核到的遗漏；25项新增Rust回归及完整离线验证已通过，具体成绩和范围见本节验证记录。

| 编号 | 实际缺口 | 修复与保持的合同 |
| --- | --- | --- |
| R4-REVIEW-AG-REPLAY | replay/CAS占位未计父预算，读取先深拷贝后申请请求预算，大小检查分配整份JSON | B-tree entry/tombstone owner；请求借用期间先准入再clone；未安装generation不能发布；替换拒绝不恢复旧proof；计数writer维持原编码/TTL/turn/item/entry上限，保留身份和CAS |
| R4-REVIEW-AG-CATALOG | 目录payload、key/index缺父owner，惰性清理只触及当前key | Arc共享payload/reservation，按身份/revision判定后准入并清理过期；拒绝返回当前未缓存目录、移除被替代授权；固定大小admission floor阻止较早in-flight结果在容量恢复后重装旧缓存，已有state发布revision栅栏不变。容量拒绝与superseded结果仍不同 |
| R4-REVIEW-QD-RUNTIME | session、目录、两类flight、response alias独立HashMap无父owner，session请求估算未含全部payload | 有界稀疏B-tree；session owner位于公开Arc的目标内，raw Arc末次释放才退账；目录不可变共享；flight在发网前准入，guard/waiter持owner。alias lookup与claim共用同一Arc，不深拷贝或提前退账；本地拒绝不刷新、不重试、不罚账号 |
| R4-REVIEW-CURSOR-CANCEL | 活跃流被下游drop仍记interrupted + Provider NetworkFailure | 记client_cancelled/Usage Interrupted，不发送Provider失败或成功样本；真实上游failed、429、parked完成分支独立保留。旧record_provider_outcome只写metrics，不能把此问题夸大成原来直接触发账号cooldown |
| R4-REVIEW-CL-ALIAS | Claude线程工具别名缓存及请求clone缺父owner，FIFO容器保留高水位容量 | 稀疏B-tree及固定sequence替代FIFO；entry owner与请求clone分别计量，clone前回调准入。相同别名重复发布不增长内存，冲突仍保留不可覆盖标记；128 aliases、1024 entries、64KiB/8MiB和10分钟TTL不扩大 |
| R4-REVIEW-EVID | Antigravity旧观察从当前工作树读取历史锚点，迁移准入后误报AG-OBS-0017缺失 | 22条历史观察从声明的本仓Git提交读取，新增baseline/implementation tree校验；当前capability/R4及八项资源回归锚点继续检查工作树。四项Node回归保证迁移可通过、提交树漂移/历史改写/当前准入缺失均拒绝，历史JSON和摘要不改写 |

Qoder新session payload准入失败返回本地503/tokenswitch_request_memory_exhausted；已准入payload的可选缓存索引拒绝不影响当前session使用。目录缓存拒绝返回当前结果，绝不沿用旧目录。response alias是可选保留状态：内存不足时当前普通响应照常完成，下一次required continuation按既有严格state-miss处理；不把缓存失败冒充生成失败或消耗账号恢复预算。所有缓存仍为访问/发布时惰性清理，不宣称新增后台sweep。

**全部R4编号的处置。** 共享工具身份CORE-01、Claude CL01/02、Antigravity AG01/02、Codex CX01～04均已有实现或保持调用者约束的明确差分决定。CUR01、GR01、KI01、QD01、CB01分别按§20.2/5～8收口，保留各自fixed binding、身份/代际、提交后不重放、终态和用量owner。QD02已有独立CN PAT研究/拒绝复用Global rail的决定，证据不足继续不启用；KI01减输出仍shadow-only；GR01不新增无接受性证据的5xx重提交和header；CB01不单独升级UA或清洗提示词。EVID01的来源与历史追加策略不变；LIVE01的真实矩阵不从离线fixture提升。

**计时与可选优化的明确范围。** CORE-03已交付各类既有起点/deadline清单，以及Codex独立request/attempt/重试等待/语义内容/body handoff/WS本地writer完成/末次request owner释放和正式Server同负载测量。CX05本轮决定keep_current_encoding；没有厂商接受、端点/rail、codec scratch和flush证据，不开启新压缩或失败后自动明文重发。第19.13 G阶段的跨类统一新增milestone与其他Provider分位数测量保留为后续可选扩展，当前不标为已实现；本轮选择维持已有计时口径，不以统一字段名混合不同起点，不宣称八类统一首语义时钟、HTTP成功socket-write、提速或部署RSS硬上限。正式Codex资产是当时冻结源码的历史测量，不外推成这些review修复后的重测。

**预算覆盖边界与回退。** 父账本是逻辑保留字节/保守索引估值，默认观测；本轮覆盖上述八类已列举的活跃请求和专用跨请求对象。一般账号/config持久状态、控制面返回投影、获取/解析/SQLite/密码学/HTTP/TLS内部scratch和其他未列Provider缓存不因此全覆盖。Amazon Q的独立控制面目录与普通server状态不能以Kiro或八类的绿灯宣称已接父预算。设TOKENSWITCH_PROCESS_MEMORY_BUDGET_MB=0并重启可关闭父硬准入，仍保留单请求sticky预算、有界缓存、身份栅栏与取消释放逻辑；不通过重置用量账本释放现有owner。

**审计修正的失败记录。** 第一轮后端Node1917/1917和其他相关合同通过，但Antigravity默认审计因历史AG-OBS-0017在当前facade查找已迁入缓存的snapshot.retained_bytes()而失败；其他七类默认审计通过。只读核对22条历史观察的21份不同提交态文件与全部tree均一致后，修正历史读取对象并保留当前实现检查。旧失败及第一次Node成绩另存，不把该轮写成整套通过；脚本修正不改变已冻结Rust构建输入，最终后端重新全量验证。

最终跨类 review 完整离线检查：fmt/check、严格全目标Clippy及cargo build通过；完整Rust为3977通过/2忽略、零失败，包含25项新增review回归。后端Node为1921/1921，其中四项新增审计回归通过；另27项相关检查（八类reference-delta默认与显式source审计、conformance、产品边界、Provider/Phase0/coverage、transform/bridge、文档、静态UI矩阵、脱敏和diff）及七项状态写入/依赖方向检查通过。Rust的391份冻结构建输入在各阶段不变，后端审计另冻结脚本输入。新构建本地后端smoke10/10；strip-debug副本全部SHF_ALLOC节一致，日志0600、临时listener/config/launcher已清理。完整后端成绩属于隔离树，未包含主仓并行Share Market的完整Rust集成；厂商真实receipt继续live_pending、implementationCommit=null，未做UI自动化或部署测试，也未提交或推送。

最终主仓同步与整体 review 收口：19个源/文档文件按CodeBuddy收口后的review基线增量应用，hunk预检/应用无冲突；884个无关文件摘要不变，无新增无关文件。src/state.rs保留主仓并行差异，coverage和Phase0三份生成件从主仓源重生。主仓fmt及另外27项相关合同/来源/文档检查通过，期间Rust源码不变；隔离完整Rust/Node/smoke成绩不替代主仓并行Share Market完整Rust集成。实际RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0 readiness退出1/not-ready：只读Router合同仍报4处问题（frontend/components/i18n/locale-provider.tsx、src/market_fx.rs、src/models.rs、src/market_billing.rs），缺8项真实输入，local-contracts-unverified、deployment-not-tested保持；不以独立通过的后端检查改写该命令结果，不修改外仓或放宽门禁。八类离线实施及最终整体review收口，全部真实rail/operation仍live_pending，明确的可选扩展保留于上文；未提交、推送、调用子代理、做UI自动化或部署测试。

### 20.10 完成性复核与继续实施：CORE-03 跨类计时及主仓集成

上一目标轮次属于实际进展：完成五组资源/取消修复、历史审计校正、冻结后端验证与19文件主仓增量同步。§20.9 的成绩和边界保持，但其“全部离线实施收口”不足以证明原始目标的全部规划已经完成。本节以原始§19要求重新核验，不将已存在的较窄实现当作全部完成。

完成性复核起点源码显示 `request_timing.rs::TimingSlot::codex` 及 `forwarder.rs` 的普通HTTP计时准入只在 `oauth.openai_codex` 驱动启用；其他Provider的独立计时起点清单不等于一致request/attempt里程碑已接入。§19.12明确要求在确认语义后补齐统一里程碑，不能仅因§19.13 G包含可选增量，就把整个跨类计时交付移出本目标。继续按每次一类推进，先Claude，再依次补齐其余类别，保持原首token、成功、用量、恢复、deadline和固定绑定语义；HTTP只报告body handoff，不能冒充socket写成功。

主仓与上一隔离树另有并行Share Market差异。全量Rust/Node/smoke成绩目前只证明旧隔离快照；完成性复核还要对当前主仓的冻结快照做完整后端集成验证，并核对主仓源在验证期间是否变化。外仓继续只读，Router四处合同问题、真实输入缺失和禁止部署测试分别记录，不放宽readiness。真实回执缺失不能提升能力，也不阻止可独立完成的离线实现。

| 项目 | 当前证明 | 当前结论与下一步 |
| --- | --- | --- |
| 八类首轮正确性/资源切片 | §20.1～20.9；391份冻结输入、3977 Rust、1921 Node、smoke10及主仓增量验证 | 已有成绩保持原范围；继续按源码和真实测试结果核对，不重写历史观察 |
| CORE-03统一request/attempt | 全部八类及本轮声明的rail/协议入口已完成定向实现、验证和主仓增量同步，详见§20.10各类记录 | 已纳入当前主仓完整集成与最终review；各协议真实边界和独立门禁保持，见§20.11 |
| 当前主仓完整集成 | 当前主仓398份冻结输入；完整Rust4028通过/2忽略、严格全目标Clippy、Node1921、另28项检查和本地smoke10/10 | 离线集成完成；来源、限制和实际readiness结论见§20.11 |
| 真实接受与候选wire | 各类rail/operation保留私有receipt合同及live_pending | 不伪造接受；差分后的保守决定与需要真实回执的条件分别保留 |
| UI自动化/部署测试 | 用户明确禁止 | 持续不执行，不以缺这两类验证制造替代性完成声明 |

#### 20.10.1 Claude：统一观察器接入与取消边界

本类只接入 `ClaudeOAuth`，没有把普通 Anthropic API-key 或其他 Provider 提前计为已覆盖。`TimingSlot` 使用有限静态 Provider 标签，并冻结首次 request 的 Provider/surface；Messages、Chat、Responses、Gemini 三类 App Surface 的流/非流路径，以及独立 `count_tokens` operation，共用 request/attempt 里程碑。HTTP 起点仍是转发入口，不包含 API 收包和鉴权；各 attempt 保留独立起点，原 `first_token_ms`、deadline、提交、恢复、用量与健康规则保持。

SSE 复用 terminal detector 已解析的 JSON；非流式原生路径复用既有语义验证，转换路径复用既有 usage 解析结果，不为指标再建立完整响应树。语义 guard 关闭时的 `count_tokens` 仍单独做非权威观察，失败不增加响应拒绝；有效零计数也算结果。首语义内容只接受非空文本/thinking、有效 redacted data、带合法标识及对象 input 的工具开始或非空参数 delta；空 block、签名、ping、usage、停止原因与 block stop 均不算首内容。`max_tokens`、`pause_turn`、`model_context_window_exceeded` 只将本 attempt 的完成观察标记为 incomplete，不能继承到后续重试。

统一 forwarding future 的取消包装在销毁 pending future/预算 owner 前记录 cancelled，补齐等待响应头期间的取消顺序。流终态沿既有最终验证/结算路径观察；读流/转换错误只影响观察，不增加重试或 Provider 处罚。HTTP 只记 body handoff，未添加 socket 成功写入声明；最后已核算 request owner 的释放独立于语义终态和用量持久化。回环夹具覆盖九种成功请求形状、headers 等待取消、正文交付后的取消/上游错误及不重放、空控制事件、incomplete 与 attempt 隔离。

Claude CORE-03 最终定向验证：格式与include文件单独格式检查、cargo check、严格 `cargo clippy --lib --tests -- -D warnings` 通过；相关Rust测试574通过、零失败，包含本类新增5项、既有Codex HTTP/计时及共享adapter回归。393份冻结构建输入在这些步骤间保持不变，快照已包含冻结时主仓的并行Share Market改动；这次定向测试不替代最终全量集成。Claude/Codex reference-delta、coverage、Phase0、静态UI矩阵、文档索引、产品边界、transform、bridge与conformance共10项审计通过。生产review确认桥接JSON复用usage解析，Codex原地image-tool重试仅走Responses/Chat且标签一致，没有新增Gemini重试路径或成功socket写入声明。下一步仅增量同步本类10个源/文档文件，并核验主仓。

其他类别统一观察器、当前主仓完整后端集成与最终全部规划 review 继续待做；真实 operation 仍分别保持 `live_pending`，未提交或推送。

Claude CORE-03 主仓同步与本类收口：10个源/文档文件以冻结主仓为基线增量应用，预检与应用无冲突，897个无关文件摘要不变且无无关新增。主仓393份构建输入与本轮已验证树逐份摘要一致；主仓fmt、include单独格式、10项相关源码/合同/文档审计及diff检查全部通过，验证期间输入不变。本类574项相关Rust回归与严格lib/tests Clippy的范围保持，不冒充当前主仓最终全量Rust/Node/smoke集成。未改变registry/API或手改生成件。下一类仅推进Antigravity CORE-03；其余类别及最终全量集成/review仍待完成，总目标继续进行。全部真实operation/rail仍live_pending，未做UI自动化或部署测试，未提交、推送或调用子代理。

#### 20.10.2 Antigravity：两条 rail 的首内容与聚合路径

本类将统一观察器扩展到 `AntigravityOAuth` / `AgyOAuth`，保持两个独立静态 Provider 标签。按当前 registry/requirements，两条 rail 均覆盖 Claude 与 Gemini App 的流/非流，Gemini `countTokens` 使用独立 surface；没有把未登记的 Codex App 或 Gemini CLI 提前记作已覆盖。HTTP 起点、准入与 headers 沿共享转发入口，原 `first_token_ms`、first-byte/idle/overall deadline、用量、重试次数/条件和绑定保持。

非流式也会请求并聚合上游 SSE，因此在 `GeminiV1InternalSseAggregator` 复用已解析事件观察首内容，在成功 `finish` 后才观察聚合终态；流式复用 terminal detector 的既有解析，终态仍沿既有转换/最终结算路径。普通 JSON 和计数复用现有 embedded-error 检查的 Value，没有另建完整响应树。首语义内容识别实际文本/thinking、有效工具名及参数形状、媒体内容或 URI、可执行代码/执行输出；空文本、纯签名 carrier、usage、停止原因、心跳不算内容。有效 `totalTokens=0` 作为计数结果；负数/缺失不伪造首内容。`MAX_TOKENS` 只将当前 attempt 的完成观察为 incomplete，正常 blocked prompt 可有完整终态而没有首内容，不改原拒绝/成功规则。

两处 Google RPC 短延迟恢复的原有 sleep 分别记录 Retry wait，保留同账号、同 rail、原始延迟与总 attempt 预算；中间 attempt 不提前发布 request 终态。等待 headers、聚合尚未 EOF 或已交付正文时取消，都沿共享取消/owner 观察；HTTP body handoff 和最后已核算 request owner 释放独立，不声称 socket 写入成功。新增六项回环/语义用例核对两 rail × 两 App × 流非流、两 rail 零计数、聚合结束前首内容、headers/聚合/提交后取消、提交后 error 不重放、真实短延迟恢复与 attempt 隔离。

Antigravity CORE-03 最终定向验证：cargo fmt、include文件单独格式检查、cargo check和严格 `cargo clippy --all-targets -- -D warnings` 全部通过；相关Rust回归528通过、零失败，包含本类六项及既有Claude/Codex计时、Gemini/聚合/终态/adapter回归。394份冻结构建输入在这些步骤间保持不变，快照已包含冻结时主仓的并行Share Market修改。Antigravity/Claude/Codex reference-delta、coverage、Phase0、静态UI矩阵、文档索引、产品边界、transform、bridge与conformance共11项审计通过。最终生产差异review确认两处Retry wait包裹原sleep，聚合deadline、返回值、错误文本及原embedded-error判定保持；观察复用已有解析，不增加响应拒绝或重放。下一步仅增量同步本类8个源/文档文件并核验主仓。

当前主仓完整后端集成、剩余类别与最终全部规划 review 仍待完成；两 rail 及 Compact 等真实能力门禁保持 `live_pending` / disabled，未提交、推送、做 UI 自动化或部署测试。

Antigravity CORE-03 主仓同步与本类收口：8个源/文档文件以冻结主仓为基线增量应用，预检与应用无冲突，900个无关文件摘要不变且无无关新增。主仓394份构建输入与本轮已验证树逐份摘要一致；主仓fmt、include单独格式、11项相关源码/合同/文档审计及diff检查全部通过，验证期间输入不变。本类528项相关Rust回归与严格全目标Clippy的范围保持，不冒充当前主仓最终全量Rust/Node/smoke集成。未改变registry/API或手改生成件。下一类仅推进Cursor CORE-03；其余类别及最终全量集成/review仍待完成，总目标继续进行。全部真实operation/rail仍live_pending，未做UI自动化或部署测试，未提交、推送或调用子代理。

#### 20.10.3 Cursor：h2 流、缓冲重试与停放请求的计时归属

本类扩展 `CursorOAuth` / `CursorApiKey` 的有限静态标签，沿共享转发入口保留request起点和准入，四种下游格式覆盖登记的Claude/Codex/Gemini App。原 `firstTokenMs` 仍从native driver入口计时，且不把terminal-only/缓冲flush作为渐进首token；新增统一指标独立观察已解码并经过既有marker/工具处理的业务内容，不改变原first-output deadline、语义重试、usage或健康判断。

h2新建请求在原发送和headers边界观察，逐次实际body读取独立累计UpstreamRead wait；MCP/KV发送只确认入队，不声称上游socket写入完成。停放后续接转移原stream到新request预算，不伪造一组新headers；工具结果入队可以记录新request的SendStarted。工具输出完成当前turn，但parked h2及预算owner仍可能保留到续接、关闭或TTL。最后已核算owner释放沿真实预算析构记录，不能将HTTP完成写成整个会话资源已释放。

Cursor约束工具的流式驱动可能在Response已返回后于Body poll内部恢复/重试，因此共享HTTP观察器改为在poll之后读取当前TimingSlot，交付、带内错误及取消归到实际attempt；上一帧到下次poll的DownstreamDemand仍绑定上一帧的attempt。Auth/语义重试复用原固定surface和绑定，独立开始下一attempt并观察既有恢复准备等待；没有增加重试资格、次数、刷新或厂商请求。首内容与终态可以来自被丢弃的上游attempt，但中间attempt不提前发布request终态，且不把其内容冒充已交付结果。

新增本地h2用例覆盖两rail×四格式×流非流、控制/空内容排除、提交后取消并关闭双向h2、HTTP200中的带内失败、工具停放/续接预算转移，以及两rail约束工具的接受和预算耗尽；共享观察器另测Body内部切换attempt后的交付和取消。测试使用本仓回环夹具，不放宽生产TLS/endpoint校验或使用厂商凭据。结构缺口以Antigravity收口基线摘要及源码锚点记录。本类最终验证见下文；真实两rail继续 `live_pending`，回退可移除本类计时白名单/接线，保留全部资源、身份和协议合同。

验证过程的失败记录保留：首轮夹具误用 `InboundProtocol::OpenAiChatCompletions`，更正为本仓实际 `OpenAiChat` 后完成编译；随后相关回归666通过/1失败，失败用例在Rust部分移动后仍保留 `DriveOutcome::memory`，却提前要求最后owner释放。已明确绑定该独立响应owner：转移会话后仍持有它时必须未释放，显式丢弃后才要求释放；续接最终响应同样显式释放。此修正仅改新夹具，不改生产释放行为或降低断言强度，重新验证成绩另行记录。曾在格式化结束前捕获的初始快照亦被不变性校验拒绝，未进入编译/测试；正式成绩只采纳格式化结束后冻结且各阶段摘要不变的快照。

Cursor CORE-03 最终定向验证：cargo fmt、include文件单独格式检查、cargo check、严格 `cargo clippy --all-targets -- -D warnings` 全部通过；相关Rust回归667通过、零失败，含本类六项新回环/观察器用例及既有Claude/Antigravity/Codex计时、Cursor生命周期/身份/adapter/终态回归。395份构建输入在全部步骤间摘要不变；与666通过/1失败的上一快照相比，仅新夹具文件变化，生产源码不变。Cursor/Antigravity/Claude/Codex reference-delta、coverage、Phase0、静态UI矩阵、文档索引、产品边界、transform、bridge和conformance共12项审计通过。最终差异review确认工具约束、原重试条件/预算/绑定、TLS、deadline、usage和健康规则保持。下一步仅将本类10个源/文档文件增量同步主仓并核验；当前主仓完整后端集成及Grok/Kiro/Qoder/CodeBuddy的CORE-03继续待做。

Cursor CORE-03 主仓同步与本类收口：10个源/文档文件按Antigravity收口基线增量应用，预检与应用无冲突，899个无关文件摘要不变且无无关新增。主仓395份构建输入与本轮已验证树逐份摘要一致；主仓fmt、include单独格式、12项相关源码/合同/文档审计及diff共15项检查通过，验证期间输入不变。本类667项相关Rust回归与严格全目标Clippy的范围保持，不冒充当前主仓最终全量Rust/Node/smoke集成。共享Body观察器已随Claude/Antigravity/Codex定向回归核对，未改变registry/API或手改生成件。下一类仅推进Grok CORE-03；其余类别与最终全量集成/review仍待完成，总目标继续进行。真实rail/operation仍live_pending，未做UI自动化或部署测试，未提交、推送或调用子代理。

#### 20.10.4 Grok：HTTP、WS 与媒体的统一观察

本类复核确认：共享TimingSlot原先未准入GrokOAuth，WS新回合仅构造Codex时钟，图片/视频的独立转发路径没有统一request/attempt观察；完整Responses JSON直接识别为终态时还会漏记终态中已有内容。已将这些缺口的当前基线文件摘要与结构锚点保存于本轮审计记录，没有回滚生产源码制造失败。

按Grok/AGENTS.md只读核对grok2api `e2fd7ab481a30a1965bb61395d437154cf247c92` 的 `backend/internal/application/gateway/timing.go`、`backend/internal/infra/provider/cli/semantic_streamidle.go`、`backend/internal/infra/provider/cli/video.go`，以及sub2api `ab99d56e9626e6cd731592dae8553c9758a0efa2` 的 `backend/internal/service/openai_gateway_grok_sse_filter.go`、`backend/internal/service/grok_media.go`；五份文件均逐字节对应已提交对象。参考支持区分阶段等待、有效内容、ping及视频进度/结果，本仓观察器和取消/owner机制独立实现，不采用参考的超时、池化或重提交策略。

Grok HTTP接入有限静态Provider/surface标签，复用原发送/headers/body读等待；Responses JSON/SSE复用已有Value解析，首内容观察排除已审核ping、keepalive、doom-loop control和空delta，done-only终态内的文本、工具或不透明内容可以单独记录。观察结果不改变原Business提交、可见性、first_token_ms、usage、deadline、健康或重试合同；guard关闭时复用usage解析仍只观察，不新增拒绝。

WS每个response.create按真实Provider创建request/attempt，沿已有本地writer完成、读取、HTTP回退和资源所有权路径记时；同账号401刷新与原proof拒绝恢复分别保留retry wait/独立attempt。复用WS连接的新attempt不伪造新headers。HTTP回退仍受原pre-commit与总预算限制，提交后不重放。

图片/视频独立入口建立四个固定surface：image_generation、image_edit、video_generation、video_status。pending forward取消先于其future/预算owner释放；图片connected、空白、keepalive及纯progress不记首内容；JSON复用EOF已解析Value，SSE以借用RawValue和逐项数组观察避免再保留一棵大图/base64对象树，多行data仅在已有预算可容纳时做临时拼接。媒体的带内错误可记为计时failed，而原HTTP/JSON成功及能力/健康决策保持；EOF不覆盖已观察failure。视频提交在解析有效task id时记首内容；status请求完成不代表后台视频任务已完成。body handoff、终态和末owner释放继续分开，均不宣称HTTP成功socket写入。

新增本地回环覆盖三App/四推理Surface的JSON与SSE、流式EOF前首内容、headers/body取消、提交后错误不重放、媒体心跳/进度/图片结果、JSON编辑/视频提交和状态、401刷新及native WS/HTTP fallback；目前源码与夹具已写入，格式化、冻结编译验证、审计及主仓同步尚待完成。remote_compaction保持原有disabled/设计门禁，没有新增远程压缩执行路径；inference、media、remote_compaction真实验收仍分别live_pending。

Grok首轮冻结验证记录：397份输入在fmt/include格式、cargo check及测试编译期间保持不变；cargo check通过但提示MediaArray的Visitor impl嵌套位置，测试装配因新夹具直接修改Arc内plan而报E0596，未执行测试，Clippy未运行。已将impl移至模块作用域，夹具采用Arc::make_mut；没有把这次编译失败记为通过。

本类差异review又补强三处：媒体后续completed帧与EOF均不能覆盖已观察failure；完整Responses JSON的ErrorFrame通过独立document观察记failed，guard关闭也不新增响应拒绝；图片SSE的parser/多行拼接scratch使用请求及进程父预算的可选预留，拒绝只跳过观察，不能将转发预算标exhausted或改变恢复资格。正常必需预留仍维持原拒绝/耗尽行为。新增边界回归覆盖本地/父预算拒绝、共享scratch末owner、multiline CRLF、空白/转义/false错误形状和错误后的完成帧；后续须在重新格式化、冻结输入后验证。

Grok第二轮冻结验证如实记录：fmt/include格式与cargo check通过，397份构建输入全程不变，相关回归659通过、3失败，Clippy未运行。三处分别为新夹具喂入原normalizer拒绝的billing ping形状、误对Grok非流响应要求Codex专用SSE聚合、以及保留下游帧后的owner断言。前两项改为实际支持的ping/流式合同并保留非法形状拒绝断言，未放宽guard或启用Grok非流SSE聚合。第三项除将夹具明确读至hello业务帧外，review确认既有预留只跟随StreamForwardState；已将Grok普通输出及两种尾帧的原reservation移交实际Bytes owner，避免重复预留，且不延长account lease。

WS连接级观察槽仅持当前ForwardTiming，不持预算；每个turn、handshake/HTTP回退/proof恢复同步当前attempt。外层取消保护在pending future/owner析构前记录取消，异常返回补failed，正常断开仅结束尚未完成的turn，已完成turn保持结果。新增真实回环覆盖headers待定时abort、提交后abort和malformed上游失败不HTTP重放，另核对已完成turn与连接后续退出隔离。重新格式化、冻结验证和同步仍待完成。

Grok CORE-03 最终定向验证：fmt/include单独格式、cargo check、严格全目标Clippy全部通过；相关Rust回归664通过/零失败，另补跑全部名称含websocket的76项回归亦零失败，两组有重叠不相加。397份构建输入在全部步骤间保持不变；13项reference-delta/coverage/Phase0/静态UI矩阵/文档/产品边界/transform/bridge/conformance审计通过。前三项失败的修正与WS异常退出补强已由真实回环验证，未放宽ping形状、Grok非流SSE接受或提交后重放。Grok普通输出与两种尾帧转交原内存reservation给实际Bytes owner，不重复预留，不持account lease；共享WS槽不持预算且已完成turn不被后续错误改写。下一步仅按Cursor收口基线增量同步本类10个源/文档文件并核验主仓；当前主仓完整集成及Kiro/Qoder/CodeBuddy CORE-03仍待完成。厂商真实operation继续live_pending，remote compaction保持原门禁，未做UI自动化、部署测试、提交、推送或子代理调用。

Grok CORE-03 主仓同步与本类收口：10个源/文档文件按Cursor收口基线增量应用，预检与应用无冲突，901个无关文件摘要不变且无无关新增。主仓397份构建输入与本轮已验证树逐份摘要一致；主仓fmt、include单独格式、13项相关源码/合同/文档审计及diff共16项检查通过，验证期间输入不变。本类664项相关Rust回归与严格全目标Clippy的范围保持，不冒充当前主仓最终全量Rust/Node/smoke集成。共享WS/Responses观察器已随Codex等定向回归核对，未改变registry/API或手改生成件。下一类仅推进Kiro CORE-03；其余类别与最终全量集成/review仍待完成，总目标继续进行。真实rail/operation仍live_pending，未做UI自动化或部署测试，未提交、推送或调用子代理。

#### 20.10.5 Kiro：完整EventStream、内容与本地计数的观察

遵循Kiro/AGENTS.md，只读复核kiro.rs@9066e9c4fe90c7e97d241900a6ce8eb52cc46903的src/anthropic/stream.rs、src/kiro/parser/frame.rs和src/token.rs，三份工作树均与已提交Git对象逐字节一致。参考区分初始空块、实际内容、metadata与最终事件；本仓独立实现计时，不迁入参考的用量减法、state manager、超时或重试策略。当前基线明确缺Kiro/AmazonQ标签、独立send/401循环的headers/retry计时及builder内容观察，已记录摘要和源码锚点。

KiroOAuth和AmazonQOAuth沿共享入口保留request起点与准入，覆盖已声明Claude/Codex App的messages、chat/responses及本地count_tokens，不虚构Gemini Surface。独立HTTP循环观察send/headers与原401刷新准备等待，只在既有同账号刷新后开始新attempt，不增加请求、跨身份恢复、次数或期限。本地计数只记完成和body handoff，没有上游send/headers/首语义内容。

流式路径在既有SseBuilder构造Value时观察已规范化文本、thinking、redacted内容及已完成工具；初始message_start、空块、纯签名、usage、未知metadata和未完成工具参数不算FirstSemantic，不新增JSON解析。沿真实EventStream读取记录wait，完整endEvent只记语义终态，随后仍按原合同检查EOF、CRC、尾部帧与工具结束；异常和容量错误覆盖为failed，不能因先见endEvent提升成功。非流路径维持完整缓冲及既有严格解析，在成功解析的message Value观察内容和终态，不声称EOF前已经解析。旧first_token_ms、usage优先级及shadow-only减输出、健康、deadline、Prompt Cache和Compact门禁不变。

本地新增回环覆盖两产品×三Surface×流/非流及本地计数、控制/部分wire前缀排除、提交后截断/取消不重放、实际Bytes末owner、待headers取消和原401刷新attempt；builder回归另覆盖完整工具与thinking/redacted内容。Kiro四auth kind×两region仍独立live_pending；AmazonQ共享协议计时不代表其控制面目录或凭据已真实验收。格式化、冻结Rust验证、审计与主仓同步待完成。

Kiro第一轮冻结验证：398份构建输入不变，fmt/include格式、cargo check及14项相关审计通过；测试编译因新夹具未引入AUTHORIZATION常量报E0425，未执行测试、未运行Clippy。已改为与既有夹具一致的authorization头名查询，仅修测试命名，不改生产源码；重新格式化后冻结验证，不能把这次编译失败记为通过。

Kiro第二轮冻结验证：398份输入不变，fmt/include格式、cargo check及636项相关Rust回归通过；严格全目标Clippy因新刷新夹具的server句柄未使用而失败。已补显式server.abort()清理该回环服务，不改生产源码或断言；失败成绩保留，重新格式化退出后复验。

Kiro CORE-03 最终定向验证：fmt/include单独格式、cargo check及严格全目标Clippy全部通过；相关Rust回归636通过、零失败。398份构建输入在全部阶段保持不变；与第二轮相比仅刷新夹具增加显式服务清理，生产源码摘要不变。14项来源/合同/coverage/Phase0/静态UI矩阵/文档/产品边界/transform/bridge/conformance审计通过。本类七文件差异review确认原401恢复资格、次数与账号绑定、EventStream EOF/CRC/工具终态、usage/shadow、deadline和Prompt Cache门禁均保持。下一步仅按Grok收口基线增量同步主仓，Qoder/CodeBuddy及最终当前主仓完整集成继续待完成；真实八路及Compact等能力仍live_pending/disabled，未做UI自动化或部署测试，未提交、推送或调用子代理。

Kiro CORE-03 主仓同步与本类收口：7个源/文档文件按上一类收口基线增量应用，预检/应用无冲突；905个无关文件摘要不变，无无关新增。主仓398份构建输入逐份匹配已验证树；fmt/include单独格式、14项相关审计及diff共17项主仓检查全部通过，期间输入不变。本类636项定向Rust与严格全目标Clippy成绩保持原范围，当前主仓最终完整集成仍待完成。下一步仅推进Qoder；总目标继续进行。真实rail/operation继续live_pending，未做UI自动化、部署测试、提交、推送或子代理调用。

#### 20.10.6 Qoder：COSY读取、认证恢复与EOF终态

按Qoder/AGENTS.md推荐，只读研究TokenRouter当前提交d15137eb59d4d85bdc27ae563c37fcf9b0edebcd。已先加载project-doc、完整读取根索引和相关导航/章节，再按code-comments核对选定输出观察与执行注释；文件摘要见PROTOCOL_EVIDENCE。参考区分平台内容、sink写入、终态与断连，当前选定输出观察没有发现影响本切片的注释/实现矛盾；外仓文档影响仅作只读评估，没有修补、构建或执行外仓。既有“project-doc不可用”的历史记录属于当时会话，不冒充本轮门禁；本轮确已读取并应用仓内技能。

本轮基线缺Qoder静态标签及独立COSY循环观察，已记录基线摘要/锚点。QoderCosy沿共享转发入口保留request/准入起点；独立send/headers和每次真实body读取接等待计时；只有原先允许的同账号认证恢复才记录Retried/Retry等待并创建新attempt，OAuth刷新与PAT重交换不改变资格、次数、绑定或deadline。Responses续接仍禁止该恢复，不创建新推理策略。

解码器在原canonical Value处观察文本、reasoning及实际工具标识/名称/参数；role、空块、usage、空工具占位、finish-only和部分wire不记首内容，不重复解析JSON。length只作本attempt incomplete提示。原唯一终态加EOF成功后才观察终态，后续转换/身份/alias发布错误仍为failed。取消与末次实际Bytes/预算owner释放分开；不迁入参考的断连后后台收集或跨Provider故障转移，不更改用量、健康、COSY报文、站点、目录准入、恢复预算或历史保留规则。

新增四项夹具覆盖三rail×四Surface×流/非流、EOF前首内容与延后终态、原认证恢复独立attempt、待headers及提交后取消/截断/实际Bytes末owner。格式化、冻结Rust验证、审计和主仓同步待完成；Global OAuth/Global PAT/CN OAuth继续live_pending，CN PAT仍候选disabled，未做UI自动化或部署测试。

Qoder首轮冻结验证：398份输入不变，fmt/include格式、cargo check与15项审计通过；相关Rust660通过/1失败，Clippy未运行。失败的新等待headers夹具误把含query的QODER_GENERATION_PATH直接注册为Axum path，真实请求先返回404；已仅将夹具注册改为实际path部分，保持请求query、生产代码和取消断言不变，重新格式化退出后复验。

Qoder CORE-03 最终定向验证：fmt/include单独格式、cargo check及严格全目标Clippy全部通过；相关Rust回归661通过、零失败。398份冻结构建输入全程不变；与首轮660通过/1失败相比只修夹具path注册，生产源码不变，失败记录保留。15项来源/合同/coverage/Phase0/静态UI矩阵/文档/产品边界/transform/bridge/conformance审计通过。七文件最终差异review确认独立COSY读取/headers、三rail原认证恢复预算与绑定、唯一终态+EOF、Responses alias和真实Bytes末owner边界保持；计时无权改变成功、用量、健康或重试决策。下一步仅增量同步主仓；CodeBuddy与当前主仓完整集成/review仍待完成。三rail真实验收继续live_pending，CN PAT保持候选门禁，未做UI自动化、部署测试、提交、推送或子代理调用。

Qoder CORE-03 主仓同步与本类收口：7个源/文档文件按上一类收口基线增量应用，预检/应用无冲突；905个无关文件摘要不变，无无关新增。主仓398份构建输入逐份匹配已验证树；fmt/include单独格式、15项相关审计及diff共18项主仓检查全部通过，期间输入不变。本类661项定向Rust与严格全目标Clippy成绩保持原范围，当前主仓最终完整集成仍待完成。下一步仅推进CodeBuddy；总目标继续进行。真实rail/operation继续live_pending，未做UI自动化、部署测试、提交、推送或子代理调用。

#### 20.10.7 CodeBuddy：规范化Chat内容、两站与独立恢复

按CodeBuddy/AGENTS.md，只读核对cli2api@c7e4e73f64e661028a235e71306dba54ece48435的WorkBuddy ttfb.go、ttfb_test.go和sse.go，三文件工作树均逐字节等于Git对象，摘要见PROTOCOL_EVIDENCE。参考将响应头等待与body生命周期区分，清理空thinking/tool字段；不采纳它的30秒默认、跨账号failover、忽略解析错误或遇DONE即停止聚合。本仓严格DONE+EOF、错误锁存、固定绑定、license/limit语义和原恢复预算继续保持。

当前基线缺CodeBuddy静态标签、独立发送/恢复/读取观察，已记录摘要。CodeBuddyOAuth接入有限标签，保留共享request/准入起点；send/headers及实际body读取记录对应等待。仅原有runtime、generation和nonstream聚合三处获准的同账号恢复记Retried/Retry，并在成功准备后开始新attempt，没有新增恢复或发网路径。已有spawn/abort所有权保持，外层取消先记录，真实预算/Bytes末owner才记释放。

解码器复用既有sanitize后的Value观察文本、refusal、reasoning和实际工具字段；空字段/空工具占位、role、usage、finish-only及部分wire均不记首内容。length只提示当前attempt的incomplete，不改变原输出/用量；唯一DONE+EOF成功后才观察终态，后续转换/身份或内存错误保持failed。HTTP仍只报告body handoff，不声称socket成功写入；不改站点、客户端身份、提示词、目录准入、健康、恢复资格或deadline。

新增四项本地回环/解码夹具覆盖两站×四Surface×流非流、控制/部分wire排除与EOF终态、原401恢复独立attempt、headers取消及提交后取消/截断/实际Bytes末owner。格式化、冻结Rust验证、审计和主仓同步待做；两站真实receipt保持live_pending，不做UI自动化或部署测试。

CodeBuddy CORE-03 最终定向验证：fmt/include单独格式、cargo check及严格全目标Clippy全部通过；相关Rust回归665通过、零失败，含本类四项新增回环/解码测试。398份冻结构建输入全程不变；16项来源/合同/coverage/Phase0/静态UI矩阵/文档/产品边界/transform/bridge/conformance审计通过。七文件最终差异review确认只在原三处同账号恢复接入attempt/wait，保持既有恢复资格、次数、绑定、spawn/abort所有权、唯一DONE+EOF、错误锁存、usage与deadline；sanitize后复用Value，没有增加解析、发网或成功socket-write声明。本轮没有失败的Rust验证轮次。下一步仅增量同步主仓；随后对当前主仓做完整后端集成及全部R4最终review。Intl/CN真实验收继续live_pending，未做UI自动化、部署测试、提交、推送或子代理调用。

CodeBuddy CORE-03 主仓同步与本类收口：7个源/文档文件按上一类收口基线增量应用，预检/应用无冲突；905个无关文件摘要不变，无无关新增。主仓398份构建输入逐份匹配已验证树；fmt/include单独格式、16项相关审计及diff共19项主仓检查全部通过，期间输入不变。本类665项定向Rust与严格全目标Clippy成绩保持原范围，当前主仓最终完整集成仍待完成。下一步仅推进最终主仓集成与整体review；总目标继续进行。真实rail/operation继续live_pending，未做UI自动化、部署测试、提交、推送或子代理调用。

<a id="enhance-r4-final-review"></a>

### 20.11 当前主仓完整集成与最终 R4 review

本次直接验证 `/data/projects/tokenswitch-client`，HEAD 为 `075924cb3730eca0a300648a9d4c87e83c2c8dea`，实现位于未提交工作树。冻结398份构建输入，其中332份Rust文件，包含冻结时已保留的并行Share Market修改；后端审计另冻结脚本，共484份输入。以下成绩属于当前主仓，不沿用§20.9隔离树的全量成绩。CodeBuddy收口至全部验证结束，仓库文件清单和摘要无变化，无额外新增或删除；最终只增量更新本计划和PROTOCOL_EVIDENCE.md。

**完整后端集成。** 所有Rust步骤顺序执行：include文件单独格式检查、cargo fmt --check均退出后才开始cargo check；随后完整cargo test、cargo build、严格cargo clippy --all-targets -- -D warnings。全部通过，完整Rust六个测试目标合计4028通过、2忽略、零失败。CARGO_INCREMENTAL=0、CARGO_BUILD_JOBS=4、RUST_MIN_STACK=67108864；所有步骤间输入摘要不变，没有在编译期间修改源码、fixture或构建输入。

仅运行scripts/audit和scripts/smoke中的后端Node测试，1921/1921通过、零跳过。另28项检查全部通过：八类reference-delta各自默认与显式--check-sources、conformance、产品边界、Server Provider/Phase0/coverage、transform/bridge、文档索引、静态UI矩阵、后端状态写入/持久化与依赖方向、脱敏及diff检查。静态UI矩阵是源码/合同审计，没有运行浏览器或UI自动化；后端状态检查保留仓库原规则，未修改门禁。

新构建的当前主仓二进制通过本地后端smoke10/10。构建依赖文件确认来源于当前主仓；为本地启动制作的strip-debug副本与原二进制全部SHF_ALLOC节逐份一致。临时loopback listener、配置和启动器均已清理，日志权限0600；没有真实厂商生成或部署测试。

**按§19逐项核对交付及取舍。** 下表是当前结论，前文各次“待验证”和失败记录保留其发生时点，不被本表改写。离线决定完成不等于真实接受或提交态证据完成。

| R4项目 | 最终离线交付 / 推荐决定 | 保持的边界与证据入口 |
| --- | --- | --- |
| CORE-01 | 活动工具身份冲突明确拒绝；历史身份独立、稳定分配，不授权selector或未来调用 | 共享bridge与三rail最终COSY回环，零发网拒绝；正文/参数不递归替换，见§20.2 |
| AG-01 / AG-02 | 目录版本/UA/generation贯穿key、发送、stale、发布和消费；补前置签名回填及显式工具ID分流 | 保留token/CAS、成功空目录和两rail隔离；无ID歧义及模型/Compact接受性不猜测，见§20.3/9 |
| CL-01 / CL-02 | thinking→reasoning明细归一且总tokens不变；已审核Opus5.5强制工具明确400；pause_turn维持incomplete | 不静默required→auto，不把Antigravity委托套成原生Claude合同，见§20.1/3 |
| CX-01 | 原生Responses保留phase；标准Chat/Messages明确有损边界和降级观察 | 不发明私有签名或把commentary冒充encrypted reasoning，见§20.4 |
| CX-02 | 被动quota按字段时间、精确账号/代际发布；队列有界且有父owner | 不改变token记录、权威quota查询或健康冷却，见§20.4 |
| CX-03 / CX-04 | 已审核metadata/control与业务分开；原生interrupt有mode、身份、真实ACK和超时状态；HTTP fallback明确unsupported | ACK不制造首内容或生成终态；create发送后不透明重放，不伪造HTTP取消成功，见§20.4 |
| CORE-02 | 请求及本轮八类专用长期对象接进程父预算，准入、转移、替换、淘汰和末owner释放有回归 | 默认观测、显式配置硬阈值；逻辑估值不等于RSS，通用状态/解析/TLS/SQLite等scratch未声称全覆盖，见§20.4～9 |
| CORE-03 | Codex及其余七类完成统一request/attempt、阶段等待、首语义内容、终态/取消与实际末owner观察 | 低基数标签；原first_token_ms、成功、usage、deadline与恢复规则保持；覆盖与逐类成绩见§20.10 |
| CUR-01 | 两rail的parked/完成缓存、h2及预算转移有生命周期回归；下游取消不再记Provider NetworkFailure | 工具turn结束不等于parked会话资源释放；真实两rail独立live_pending，见§20.5/9/10.3 |
| GR-01 | 核对turn/idempotency与身份后维持当前wire；补媒体/replay/目录资源归属及HTTP/WS/媒体观察 | 不新增无接受证据的5xx重提交或header；Web/SSO不能代替CLI/OAuth，remote_compaction保持门禁，见§20.6/10.4 |
| KI-01 | EventStream/缓存与资源回归通过；contextUsage减输出继续shadow-only | 权威tokenUsage优先、显式零/CRC/EOF保持；四auth kind×两region仍live_pending，AmazonQ计时不代表其控制面已验收，见§20.7/10.5 |
| QD-01 | 完整源声明与当前可调用子集分开，保留仍声明工具的已配对历史 | 已撤销/未知工具历史仍按原过滤及真实接受性门禁，不伪造活动声明，见§20.2/10.6 |
| QD-02 | CN PAT研究及独立合同缺口已记录，推荐暂不开放 | 不复用Global rail冒充CN支持，见§20.2 |
| CB-01 | 完整身份tuple差分后维持受审2.142.0及原目录来源；两站资源和规范化内容观察回归通过 | 不单独升级UA、不做WAF提示词清洗；个人账号private-data、license/limit、唯一DONE+EOF及原恢复保持，见§20.8/10.7 |
| CX-05 | 完成codec及正式Server测量后的推荐决定为keep_current_encoding | 不开启新出站/下游/WS压缩，不对任意400/415明文重发；历史基准不外推为本次源码重测，见§20.4 |
| EVID-01 | 实际采用的来源、文件摘要、反例及决定已追加；八类默认/source审计均通过 | 历史observation不覆盖；implementationCommit=null，不伪造已提交实现；source审计仅证明声明范围，见§20.1～10及PROTOCOL_EVIDENCE.md |
| LIVE-01 | 沿用独立rail/site/operation私有receipt合同，所有真实状态保留live_pending | 离线实现、真实接受、候选能力与提交态分别记录；无回执不提升能力，见§19.14 |

统一观察器的白名单为CodexOAuth、ClaudeOAuth、AntigravityOAuth/AgyOAuth、CursorOAuth/CursorApiKey、GrokOAuth、KiroOAuth/AmazonQOAuth、QoderCosy、CodeBuddyOAuth。它不代表普通API-key Provider或未声明App Surface全部覆盖。HTTP起点为转发入口，不含API收包/鉴权；HTTP只观测body handoff，成功socket写入没有实现或声明。WS仅在实际本地writer完成时记录写入；入队、保守Sent、终态、用量持久化与资源释放各有独立边界。各协议复用既有解析和规范化结果，不把心跳、metadata、空字段或纯停止原因当首内容。

性能结论继续限于§20.4实际冻结的Codex测量。此次跨类用例证明计时接线与所有权边界，没有重新测量八类p50/p95/p99或证明提速；进程硬阈值仍需按部署内存选择。结构拆分沿现有facade和私有模块进行，没有为缩短文件而重写Provider框架、账号池或数据库。

**实际readiness和独立门禁。** 完整本地检查后，以RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0、空EVIDENCE_FILE执行原scripts/release-readiness.sh，实际退出1、decision=not-ready。当前只读Router审计仍有四项：frontend/components/i18n/locale-provider.tsx、src/market_fx.rs含退役Market端点，src/models.rs缺Share Contract v8 reader constant，src/market_billing.rs缺保留的Market capability。未修改外仓或放宽审计。

实际缺失八项输入：TOKENSWITCH_CLIENT_TOKEN、SHARE_ID、TOKENSWITCH_SHARE_URL、ROUTER_BASE_URL、ROUTER_API_TOKEN、CLAUDE_PROVIDER_TOKEN、CODEX_PROVIDER_TOKEN、GEMINI_PROVIDER_TOKEN。该次readiness自身保留local-contracts-unverified；用户禁止部署测试，故保留deployment-not-tested。独立通过的本地全量验证不能改写该命令的结果。候选CN PAT、Compact/remote_compaction、未经验证身份或模型能力继续按各自门禁保持disabled/conditional；所有真实rail/operation仍live_pending。

**最终review结论。** 本轮可独立完成的八类离线增强、统一计时、当前主仓完整后端集成及整体review已完成，在本轮复核的协议/资源边界内没有待修复的离线问题。六组§20.9实际review修正及各类失败历史均保留，不能把本次全绿解释成从未失败。真实回执、外部Router合同与提交态证据仍分别待齐备；本次未提交、推送、调用子代理、执行外仓代码、做UI自动化或部署测试。


<a id="enhance-r5-20261109"></a>
## 21. 全账号类型源码对比与增强计划 R5（2026-11-09）

### 21.1 本轮结论、适用范围与证据等级

本轮研究目标是增强独立 Server 的订阅反代能力；交付物是本章计划，**没有实施以下待办，没有修改产品代码，没有调用真实账号，没有部署或推送**。目标快照为 `77d065c3e7713b2ed3345b51c00c11478e0077d8`。第 0～20 节保留历史，特别是第 19 节的“缺失”与第 20 节的测试成绩只能解释当时的实现；不得直接当作当前缺口或本轮验证成绩。

当前最值得投入的增量是：GitHub Copilot 的模型端点能力没有进入执行路径、Copilot 的默认语义优化过宽、Qoder 只读取 chat 场景目录、Kiro 图片缺少最终单图编码大小收敛、统一计时没有覆盖后加入的账号类型、Kimi 等独立缓存尚未统一纳入进程级驻留预算。Gemini 首次 Code Assist 开通与 Ollama effort 兼容还需按下文限定补证，不能仅凭另一个产品的实现宣称订阅权限已经成立。

Claude、Codex、Antigravity、Cursor、Grok，以及最新主仓中的 Buddy 和 Trae 已有大量成熟实现；本轮没有发现足以支持重写这些 driver 的证据。它们仍需要协议漂移与真实回执验证，但不能以“未做真实测试”倒推“代码没实现”。

采用以下分类，后续实施不得混用：

| 分类 | 本章含义 | 可以据此做什么 |
|---|---|---|
| `confirmed_code_gap` | 当前目标代码与相应合同/参考行为之间有可定位的窄差异 | 先加入本仓失败用例，再修复并独立 review |
| `conditional_protocol_gap` | 代码差异成立，但上游产品、权限、单位或 rail 的适用性尚未证明 | 先补协议证据；不能直接启用新模型/端点/计费 |
| `evidence_gap` | 能力已有实现，缺指定 rail 的真实或冻结协议证据 | 补验证，不重复实现能力 |
| `already_covered` | 已有源码、约束或测试覆盖 | 维持回归，不重新立项 |
| `not_adopted` | 参考行为违反本项目身份、语义或资源边界 | 明确不迁移 |

“参考项目支持”只是源码证据，不是官方协议承诺。离线函数实验也不是目标程序集成测试，更不等于真实账号成功。未复现的热路径影响、性能收益、上游收费和配额都不作确定断言。

### 21.2 研究规则与源码快照

已按目标 [AGENTS.md](AGENTS.md)、[架构](docs/architecture/overview.md)、[文档索引](docs/README.md)、[Provider 覆盖表](docs/provider/coverage.md)、Registry 与 requirements 交叉阅读；逐个遵循外仓对应目录推荐。所有参考仓均只读，不拉取、不安装依赖，不引入任何外仓作为构建、测试、发布、运行时或日常同步输入。有本地修改的参考仓以 `git show HEAD:<path>` 冻结提交态为准，本文路径链接只用于导航，复现时须使用下表提交而不是直接运行工作树。

| Provider 目录或范围 | 推荐/采用的主要参考 | 本地 HEAD（完整提交） | 研究边界 |
|---|---|---|---|
| Antigravity | CLIProxyAPI | `681ce41b6e44c45b15b79378b003909d6ba29e68` | 根及 Provider AGENTS 推荐 |
| Antigravity | Antigravity/Antigravity-Manager | `b601f5e7375343343922ccab5e50653bc3450c3b` | 补充统一 Gemini pipeline、签名与恢复 |
| Claude | CLIProxyAPI | 同上 | Claude AGENTS 推荐 |
| Codex | Codex/codex2api | `b6a827f9357a6cf1ac4c211854726d808406c44f` | 与 CLIProxyAPI 对照 WS、interrupt、续接 |
| Cursor；补充 Copilot、DeepSeek | OmniRoute | `443d66996d69d7ecf887fd61158404a3cca1b192` | Cursor 推荐；工作树 22 项变化，只读 HEAD |
| Grok | Grok/grok2api | `e2fd7ab481a30a1965bb61395d437154cf247c92` | 重点 CLI OAuth，与 Web SSO 分开 |
| Grok | sub2api | `ab99d56e9626e6cd731592dae8553c9758a0efa2` | 工作树 6 项变化，只读 HEAD |
| Kiro / Amazon Q | Kiro/kiro.rs | `7255d98280df1abd504cbeefc89575ae2aadd0ff` | Kiro AGENTS 推荐 |
| Qoder | Qoder/qoder2api-hub | `5caac09af0eaed301164e2255bceae47af8bfae6` | **采用当前推荐 Hub，不沿用旧章 TokenRouter 结论** |
| CodeBuddy / WorkBuddy | CodeBuddy/workbuddy2api-hub | `018d52bdddd71344665f2da1218bbefce8a9dfd5` | 主要协议证据 |
| CodeBuddy / WorkBuddy | cli2api | `36474d589a04f663127679ebb30d614690518907` | 工作树 2 项变化，只读 HEAD；补充原生工具/身份 |
| CodeBuddy / WorkBuddy | CodeBuddy/workbuddy-switch | `22b318c1f44b335c2222e444abcc2d0f74e160f7` | 账号与身份旁证，不迁移桌面能力 |
| Trae | Trae/trae2api-hub | `5ed619f314f75e3016392370d1b766467a5e92c1` | CN SOLO、CN raw、Intl raw 分开 |
| Ollama | Ollama/ollama | `b68b112bd8868d6278250d7d4bdfafa5cbf035c8` | 官方 OpenAI 协议转换；本地 runner 不等于 Cloud |
| Gemini / Kimi | CLIProxyAPI | 同上 | 无独立目录推荐；按协议相符程度选择并标明限制 |

9router、magpie 没有被本轮各 Provider 推荐为主要成熟实现，不能为凑项目数替代上述证据。TokenRouter 未用作本轮 Qoder 依据，也不把它的其他工作流门禁套到 Hub。本轮没有用户要求委派，未调用子代理。此前关于 muse.ai 的问题不属于本次增强范围：当前 Registry 没有 Muse 账号类型，本文不自动新增。

实施时必须先核对/更新 [PROTOCOL_EVIDENCE.md](PROTOCOL_EVIDENCE.md) 和覆盖表的**生成源**；不得手工篡改生成文件。固定单账号、单产品、单站点、单 rail；无账号池、跨账号重试、跨站点兜底。所有持久化经 `state.rs` 域方法，保留既有锁序与 domain/proxy/clients 依赖方向。

### 21.3 完整账号清单与非账号 Profile 边界

源码权威入口是 [accounts/managers.rs](src/domain/accounts/managers.rs) 的 `account_provider_types()` 与 `account_credential_ownership()`；前者共有 **23 种**，后者区分 18 个 ManagedAccount 与 5 个 MetadataOnly。App 能力以 [requirements](assets/contract/server-provider-requirements.json) 和 [Registry](assets/contract/provider-registry.json) 为准。下表“App”不是 wire endpoint 列表；三种 App 与四种 HTTP 入站不能混为一谈。

| # | 账号 ProviderType | 凭据所有权 | 已声明 App | 本轮重点/结论 |
|---|---|---|---|---|
| 1 | ClaudeOAuth | ManagedAccount | Claude | Claude 原生合同成熟；漂移验证 |
| 2 | CodexOAuth | ManagedAccount | Claude / Codex | Responses / WS 成熟；控制与恢复负例 |
| 3 | GrokOAuth | ManagedAccount | Claude / Codex / Gemini | CLI OAuth 与 Web 分离；媒体和 idle 证据 |
| 4 | GeminiCli | ManagedAccount | Claude / Gemini | Code Assist 项目发现/开通；计时 |
| 5 | GitHubCopilot | ManagedAccount | Claude / Codex / Gemini | 原生端点执行、模型和正文语义 |
| 6 | DeepSeekAccount | ManagedAccount（导入） | Claude | Web bearer + PoW；不是 DeepSeek API |
| 7 | KiroOAuth | ManagedAccount | Claude / Codex | 图片最终编码预算；IDC/social 身份 |
| 8 | AmazonQOAuth | ManagedAccount | Claude / Codex | 独立产品合同；不借 Kiro 凭据/端点 |
| 9 | KimiCode | ManagedAccount | Claude / Codex / Gemini | replay 驻留预算、计时、目录/文档漂移 |
| 10 | QoderCosy | ManagedAccount | Claude / Codex / Gemini | chat/app 场景目录与精确权限 |
| 11 | CodeBuddyOAuth | ManagedAccount | Claude / Codex / Gemini | 产品/站点/登录平台隔离；保持原生工具 |
| 12 | WorkBuddyOAuth | ManagedAccount | Claude / Codex / Gemini | 独立账号；用量与 billing 语义保留 |
| 13 | TraeSolo | ManagedAccount | Claude / Codex / Gemini | CN SOLO 原生工具；PKCE 已实现 |
| 14 | TraeRaw | ManagedAccount | Claude / Codex / Gemini | CN raw；工具模拟显式 opt-in |
| 15 | TraeIntl | ManagedAccount | Claude / Codex / Gemini | Intl raw；不可借 CN 模型发现 |
| 16 | CursorOAuth | ManagedAccount | Claude / Codex / Gemini | Connect/h2、工具续接已实现 |
| 17 | CursorApiKey | MetadataOnly | Claude / Codex / Gemini | key 属于 Provider；不得制造 OAuth refresh |
| 18 | AntigravityOAuth | ManagedAccount | Claude / Gemini | 原生 Gemini pipeline / 签名 replay |
| 19 | AgyOAuth | ManagedAccount | Claude / Gemini | 与 Antigravity 独立 identity rail 验证 |
| 20 | OllamaCloud | MetadataOnly | Claude / Codex | Cloud API key、effort 合同；非本地模型服务 |
| 21 | AwsBedrock | MetadataOnly | Claude | AK/SK/SigV4 或支持的 bearer；非订阅 OAuth |
| 22 | Nvidia | MetadataOnly | Claude / Codex | 静态密钥和通用协议，非账号自动刷新 |
| 23 | DeepSeekApi | MetadataOnly | Claude / Codex | 原生 API key，与 Web 订阅分离 |

另有 `Claude`、`ClaudeAuth`、`Codex`、`Gemini`、`OpenRouter` 五种 Provider-owned 类型，因此 requirements 的 28 类不能误数成 28 个托管订阅账号。

Registry 的 20 个 codingPlan Profile 是 **10 个区域/产品静态计划 × Claude/Codex**：Kimi、智谱 CN/Global、百炼 CN/Global、MiniMax CN/Global、火山引擎、小米 MiMo CN/SGP。它们复用经审查的 key 与协议，而不是漏实现的十套 OAuth。Claude Profile 用对应原生 Anthropic 协议；Codex Profile 中 Kimi/智谱/百炼用 Chat，MiniMax/火山/MiMo 用 Responses。实施验收应按 profileId 驱动，禁止凭品牌名统一 endpoint/region 或把付费 API key 自动换成订阅会话。

还有四个 hidden、create_allowed 的实验 Profile：`claude.grok_web_session`、`codex.grok_web_session`、`claude.perplexity_web_session`、`codex.perplexity_web_session`。见 [Web Session 合同](docs/provider/web-session.md)：专用加密 Cookie 槽、固定 origin、完整 scope 隔离、拒绝任意 redirect、严格网页终态；当前纯文本、完整缓冲后再输出，tools/images/续接/background 明确拒绝。它们不在上述账号 enum 中，也不能冒充 Grok CLI OAuth。扩大其 UI 可见性、低延迟流或工具能力属于另一个证据驱动项目，本轮不默认启用。

### 21.4 GitHub Copilot：最明确的执行层补强点

**已具备。** [copilot_device.rs](src/clients/oauth/copilot_device.rs) 已包含设备登录、内部 token、动态 API origin、GHES 校验；[copilot_models.rs](src/clients/oauth/copilot_models.rs) 的模型描述已有 `supported_endpoints`、tools/vision/reasoning、窗口与输出上限、策略筛选。缓存按账号、identity/token/internal-token generation、domain 与 API origin 隔离，有 5 分钟 TTL、24 小时 stale 边界与大小限制。不能把“无模型发现/无企业版支持”列为缺口。

**R5-CP-01，P0，confirmed_code_gap：目录能力未驱动端点/协议。** `copilot_models.rs:57` 已持有 supported_endpoints，但 proxy 执行未消费。当前 [adapters.rs](src/proxy/adapters.rs) 的 `runtime_upstream_format()` 将 `special.copilot` 固定为 OpenAiChat，endpoint 解析固定 `/chat/completions`。对照 OmniRoute HEAD 的 [github.ts](../proxy/OmniRoute/open-sse/executors/github.ts) 与 [ghe-copilot.ts](../proxy/OmniRoute/open-sse/executors/ghe-copilot.ts)，其按模型走 `/v1/messages`、`/responses` 或 Chat，并注明部分模型只支持 Responses。确定的是目标执行能力没有与目录联动；并未使用真实账号确认某一模型当前会返回何种错误。

实施设计：由控制面获取的**该账号精确 scope**模型描述生成不可变 RequestEndpointPlan（模型、端点、上游格式、origin、generation、能力来源）。优先使用实际 advertised endpoints；不能照搬参考里的 Claude/Codex 名称正则作为授权依据。原生 Messages 保留 thinking/tool/cache，原生 Responses 保留 encrypted reasoning/continuation。发送前复核 plan generation 与 origin；401 仅使用既有同账号刷新预算，重新校验能力，不在三种协议间试错重放。缺少/拒绝/过期描述时保守报错，或只使用有明确兼容证据的 legacy Chat 路由；stale 目录不能扩大授权。

验收：Responses-only、Messages-only、Chat-only、多端点、未知/空/策略拒绝描述；GHES `endpoints.api` 与 legacy proxy 不同；目录 generation 在等待与发包间变化；401 刷新后模型撤权；原生工具、reasoning、取消、终态与错误均不经过有损 Chat 中转。先增加本仓 fixture，不依赖 OmniRoute 执行。

**R5-CP-02，P0 测试优先，confirmed_code_gap（默认策略风险）。** [copilot_optimizer.rs](src/proxy/copilot_optimizer.rs) 默认开启 optimizer、tool_result_merging、strip_thinking 和 warmup_downgrade；`is_warmup_request()` 将“有 anthropic beta、非 compact、无工具”的广泛请求识别成 warmup，可能把模型改为 gpt-5-mini。它还会清理孤立结果、合并工具结果及剥离 thinking。[copilot_model_map.rs](src/proxy/copilot_model_map.rs) 存在同族版本 fallback 和 `[1m]` 降级选择。这些是可见策略，不只是 header 兼容。

须保留精确边界：目标已有 `copilot_preflight_cannot_override_authoritative_single_model` 测试，single-model 模式在 preflight 后重新施加权威模型，因此**不能宣称 single 模式一定被降级**。先为普通 passthrough、alias、带 beta 无工具的真实用户请求建立热路径失败用例，再调整实际生效的分支。建议把 header 兼容与正文优化分开；语义改变默认关闭，显式 opt-in 必须可审计且不越过 single-model 合同。模型解析仅接受精确/有证据的 alias，不默默换族内版本、窗口或 reasoning 能力。孤立工具结果应验证并明确拒绝，不能以静默删除“修好”用户历史。

负例：普通无工具问答不触发降级；仅 reasoning 的历史不被清空；多个并行 tool_result 保持 ID、顺序和内容；未知 alias/1m 不换模型；权威单模型保护继续通过；原生 Messages thinking 可完整透传。不能用减少错误率替代语义等价证明。

### 21.5 Qoder：当前 Hub 推荐与模型场景缺口

目标 [qoder_runtime.rs](src/proxy/qoder_runtime.rs) 及其 canonical/media/parameters 子模块已支持 COSY 结构化历史、图片、自定义工具、Responses 续接、压缩/签名、错误和 alias；Global OAuth/PAT 与 CN 身份边界不可混用。`4c86be6` 已完成一轮增强，不重新列“缺工具/缺图片/缺多轮”。

**R5-QD-01，P1，代码差异 confirmed，权限适用 conditional。** `parse_qoder_model_catalog()`（约 525 行）只接受 `chat` 数组。推荐 Hub 的 [qoder_catalog.py](../proxy/Qoder/qoder2api-hub/qoder_catalog.py) 中 `dialogue_models()` 合并 chat/app，按 key 去重、chat 优先，连 disabled 的 chat 也会阻止同 key app 覆盖，不混入 inline/assistant/quest/BYOK。仅存在于 app 场景的对话条目在目标目录中不可见。

离线抽取真实 `dialogue_models()` 已验证：chat 中 shared disabled，app 中 shared enabled 与 app-only enabled，quest 中 quest-only，结果保留 shared disabled、包含 app-only、排除 quest-only。该实验仅证明参考解析行为，**不证明 app-only 对目标当前账号/rail 可调用**。

实施：保留原始场景/source 与启用状态，精确 key 去重，chat deny 优先；先补 fresh 同站点同 rail 的目录 fixture 和请求形状证据。若无法证明 app 场景共享当前 COSY 对话入口，条目只 discovery-only/disabled，不加入可执行白名单。禁止用 frozen fallback catalog 自动开权限，禁止为了选新模型跨 CN/Global 或 OAuth/PAT。验收加入 app-only、重复 deny、缺 chat、空目录、未知场景、撤权和 catalog generation 竞争。

### 21.6 Kiro / Amazon Q：图片边界与身份合同

目标已有 social/IDC、region/profile ARN、IDE/CLI/AmazonQ 身份约束、EventStream CRC/长度校验、工具和缓存、metering/contextUsage 解析以及预算。参考 [Kiro/kiro.rs](../proxy/Kiro/kiro.rs) 的容错 decoder 会尝试跳过坏帧，不能迁移来削弱目标严格帧校验；参考将 context 使用率估算成 input tokens 的行为不能覆盖官方 usage。

**R5-KI-01，P1，最终编码收敛不足；上游阈值单位待冻结。** 目标 [kiro/image.rs](src/proxy/kiro/image.rs) 限 20 图、输入 8 MiB、总输出 20 MiB，并限制维度/像素；超过 400,000 **decoded bytes** 的图像做一次缩放/JPEG quality 85，再返回 base64，未对最终单图编码字段做闭环校验。小尺寸高熵 JPEG 仍可能很大，decoded bytes 和 base64 长度也不同。

参考 [image_resize.rs](../proxy/Kiro/kiro.rs/src/image_resize.rs) 以 base64 长度 400000 为预算，逐步降质量到 35、缩尺寸到最小 256；但到最小尺寸仍可退出，**参考也不能保证严格达标**。不得把 400000 单位直接认定为官方限制。

实施先建立精确单位/媒体类型 fixture，再做有限轮质量/尺寸收敛，最终超限明确拒绝。使用受限 blocking 执行，限制像素、编码次数、并发、总工作量与取消后的资源驻留；保留合法 GIF 的既有合同，不能默默把动画变静态。对当前已压缩但 base64 超限、高熵截图、EXIF 方向、极端长宽比、20 图总预算、取消、并发内存做独立测试。以最终 wire field 长度与可解码性验收，不以“调用了 resize”验收。

**R5-KI-02，研究项。** 目标 [kiro/endpoint.rs](src/proxy/kiro/endpoint.rs) 主要 q.region.amazonaws.com；参考 IDE 有 runtime.region.kiro.dev。先核对产品/region/凭据与错误回执，必要时增加显式 endpoint profile，不能自动换域、AmazonQ→Kiro fallback。端点新颖不等于目标旧端点失效。Amazon Q 单列授权与回归，不因共用 EventStream 就合并身份。

### 21.7 Gemini CLI：项目发现与首次开通分开

目标 [quota.rs](src/clients/oauth/quota.rs) 的 `load_gemini_v1internal_project_with_timeout()` 调用 loadCodeAssist 并提取项目/既有元数据；无 projectId 时 [adapters.rs](src/proxy/adapters.rs) 明确拒绝并提示刷新配额/导入。已有 v1internal 请求 envelope、streamGenerateContent、真实 retrieveUserQuota 模型发现与通用 thought signature 保留，不能描述为 Gemini 尚未实现。

**R5-GM-01，P1 研究门禁，conditional_protocol_gap。** 目标未见 onboardUser；参考 CLIProxyAPI 的 [internal/auth/antigravity/auth.go](../proxy/CLIProxyAPI/internal/auth/antigravity/auth.go) 有 load/onboard 与 eligible tier/poll 生命周期。然而这是 Antigravity 的直接源码证据，**不是 Gemini CLI 的客户端身份和 scope 可互换证明**；CLIProxyAPI 的 GeminiExecutor 是 API-key 原生 Gemini，不能拿它替代 Code Assist 订阅合同。

先冻结 Gemini CLI 精确 OAuth client/scope、loadCodeAssist 无项目及已有项目的响应、可选 tier 与 operation 轮询、拒绝权限/条款的错误形状。证据充分后才实现管理员显式发起的控制面 onboarding，具有有界 poll、取消、身份 generation 校验、项目绑定持久化。普通推理不自动同意条款、选择收费层或创建项目。已有项目复用路径维持不变；无法证明的状态保持明确不可用，不“猜 project”。Gemini API Interactions 等新 API 与订阅 entitlement 分开研究，不塞进此项。

### 21.8 Kimi Code：资源归属与兼容证据

目标 [kimi_device.rs](src/clients/oauth/kimi_device.rs)、[kimi.rs](src/proxy/kimi.rs)、[kimi_runtime.rs](src/proxy/kimi_runtime.rs) 已有设备登录/刷新、Kimi CLI 1.37.0 身份、authenticated catalog 与允许集交集、default/highspeed/K3、thinking.keep/effort、签名 Claude reasoning replay 与同账号 401 恢复。`output_config.effort` 已参与 thinking 决策，不新增重复翻译。

**R5-KM-01，P1，confirmed_code_gap（共享资源预算）。** Kimi replay 已有最多 1024 项、每项 8 MiB、总 64 MiB、512 blocks、1 小时 TTL，目录已有 64 项/2 MiB 上限。它不是无界缓存；差异是这些独立上限没有接入现有进程级 `ResidentMemoryBudget`/owner reservation，淘汰后仍被 Bytes/Arc 持有的存活内存也不能仅凭索引删除视为释放。Copilot 目录同样需纳入这个资源审计。

实施为 replay 内容、catalog、in-flight/singleflight 保留量建立真实所有者 reservation；从创建到最后引用释放计费，替换失败不保留过期授权。可选 replay 缓存无空间可放弃保留，推理本身是否失败按既有合同处理；不得把 capacity_rejected 计成账号/网络/鉴权故障。先覆盖 Kimi 与 Copilot，Ollama/Trae/DeepSeek 只有完成 owner audit 后才扩项，不能仅凭目录名宣称缺失。

**R5-KM-02，P2，证据/文档。** [kimi-code.md](docs/provider/kimi-code.md) 的模型说明需要与代码已有 highspeed 对齐。参考 CLIProxyAPI [kimi_executor.go](../proxy/CLIProxyAPI/internal/runtime/executor/kimi_executor.go) 的 schema 本地 $ref 处理和模型 alias 可加入差分 fixture；先确认目标通用 schema 层是否已覆盖，再立 wire 修改，不照抄 alias 硬编码放开未经目录授权的型号。验收含 schema 嵌套引用/循环/大小限制、思考签名跨 scope 禁止复用、refresh 后目录和 replay fencing。

### 21.9 Ollama Cloud：effort 的窄差异

目标 [ollama_cloud.rs](src/clients/ollama_cloud.rs) 与相应 domain cache 已有 API key、动态模型/用量、fresh/stale 来源区分、5 分钟 TTL/1 小时 stale/64 项限制；不是待新增 OAuth。参考官方 [openai.go](../proxy/Ollama/ollama/openai/openai.go) 的 OpenAI 转换；本地 GPU、下载、runner 生命周期和本地认证不是 Cloud 订阅反代应迁移内容。

**R5-OL-01，P2，confirmed normalization delta / Cloud 能力 conditional。** 目标 [transforms.rs](src/proxy/transforms.rs) `map_chat_reasoning_effort()` 支持 max/xhigh、high/medium/low、minimal 和显式 none/off/disabled，已有 xhigh 与关闭思考测试；官方 `thinkFromReasoningEffort()` 还接受 ultra→max，并对未知 effort 报错。目标没有 ultra 映射，未知值在该函数可变成 None。最终请求是否被更早验证拒绝，应通过全路径 fixture 核实，不能直接说所有请求均被静默吞掉。

实施先定义本仓入站枚举/alias 合同，再按精确模型能力转换或明确 unsupported；不能把官方本地协议支持等同 Cloud 任意模型都接受 max。OmniRoute Ollama Cloud 静态能力表仅作样例，不代替 authenticated catalog。测试 ultra/xhigh/minimal/none、未知值、gpt-oss 等受限 effort、tool_calls 与 length 终态、官方 usage 和中断，不用新估算替换真实 usage。

### 21.10 Antigravity / Agy：保留成熟 pipeline，按 rail 补证

目标入口：[providers/antigravity](src/proxy/providers/antigravity/mod.rs)、[wire.rs](src/proxy/providers/antigravity/wire.rs)、[replay](src/proxy/antigravity_replay.rs)、[retry](src/proxy/antigravity_retry.rs)、[transport](src/proxy/antigravity_transport.rs)、[模型发现](src/clients/oauth/antigravity_models.rs)。已具备双身份 rail、精确 catalog、签名 reasoning replay、grounding/citation、工具限制、同账号提交前恢复、请求及驻留预算。不能重复立项“缺 Gemini 转换/缺签名”。

CLIProxyAPI 的 `antigravity_executor_request/stream/execute/credits.go` 与 Manager 的 pipeline policy/inbound/auto_heal 提供分阶段处理和协议漂移样例；Manager 的 prompt 清洗、广泛 model-not-found 字符串恢复、账号切换不适合移植。CLIProxyAPI 在未知余额时乐观启用 paid credits、body 混淆，以及某些 EOF 下补终态的策略也不作为本项目默认。

**R5-AG-01，P2，evidence_gap。** 双 rail 分别补 grounding、签名工具循环、refresh 世代变化、cache 与终态差分。paid credits 必须显式选择且有官方回执，不因错误重试自动付费。目标 transport pooling 目前 opt-in（默认关闭、idle 30s、per-host 2）；只有同一账号隔离与压测证明收益后才调整，不能仅凭参考使用 HTTP/1 池就全局开启。无真实负载，不宣称降低 TTFT。

### 21.11 Claude：未确认新的主协议缺陷

目标 [claude_oauth.rs](src/proxy/claude_oauth.rs) 已有当前 beta 组装、CLI 身份、工具与缓存合同；CLI 版本由 [claude_cli.rs](src/domain/claude_cli.rs) 统一。刷新结果不确定、刷新锁和持久化 journal 已在 [refresh.rs](src/clients/oauth/refresh.rs)/[state.rs](src/state.rs) 实现，不能再次规划“补 durable refresh”。

参考 CLIProxyAPI 的 [claude_executor_request.go](../proxy/CLIProxyAPI/internal/runtime/executor/claude_executor_request.go)、[claude_executor_stream.go](../proxy/CLIProxyAPI/internal/runtime/executor/claude_executor_stream.go) 及 auth/claude transport。近期参考改动涉及 message_stop 后有界 drain/连接复用、保留 effort 与空白 reasoning。**R5-CL-01，P2，差分验证而非已确认 wire gap：** 为这些形状、cache eviction/diagnosis、tool alias、refusal、限流分类增加最小协议样例，只有失败后才修目标。message_stop 与 EOF 的关系必须遵循 Claude 自身合同，不能把其他上游的终态+EOF 规则机械推广。drain 必须有字节/时间/取消上限，不延长请求所有权或吞掉明确错误。

### 21.12 Codex：保留 Responses/WS 与不确定结果保护

目标 [codex-oauth.md](docs/provider/codex-oauth.md) 和 codex_*/responses_ws_* 已包含原生 Responses、WS continuation/interrupt、HTTP 合同、phase、compaction、Images、encrypted reasoning 与驻留预算。刷新已有 connect-safe 与部分响应 outcome_unknown 区分、稳定锁、receipt/journal 和重启恢复；不能自动重试可能已经轮换的 refresh token。

对照 CLIProxyAPI codex_executor/codex_websockets_* 和 codex2api [responses_ws_interrupt.go](../proxy/Codex/codex2api/proxy/responses_ws_interrupt.go)：后者展示连接绑定、lease、response_id 与 ack 超时，目标已有对应控制合同。**R5-CX-01，P2，evidence_gap：** 补 stale interrupt、错误 response_id、迟到 ack、回放上一连接帧、孤立 tool output、发送后断流、refresh 部分响应和重启恢复的差分负例。先核对既有测试避免复制同名用例。SIWC 等新身份与普通 Codex OAuth 分开评估，不以参考新增身份认定原 OAuth 失效；不扩大任意错误的 HTTP/WS fallback。

### 21.13 Cursor：能力诚实比文本猜工具更重要

目标 [Cursor 合同](docs/provider/cursor.md) 及 [cursor 模块](src/proxy/cursor) 已具备 OAuth/key 双 rail、protobuf/Connect h2、图片、required/named 工具、停驻连接、Responses 多轮和 generation fencing。参考 OmniRoute HEAD [cursor.ts](../proxy/OmniRoute/open-sse/executors/cursor.ts) 及 cursor/composer、builtinToolBridge 提供 AgentService/Run 和 composer 形状旁证。

目标对 max_tokens/stop/JSON 部分只可 prompt best-effort，对 hosted/background 等显式不支持；这些应在能力展示中说明，而非伪装 native guarantee。marker-only 且无 Exec/MCP 元数据的工具响应返回 501 是安全边界，不能照搬参考“从正文猜调用”后执行本地工具。

**R5-CU-01，P2，evidence_gap/研究：** 各 rail 真实工具循环、图片、取消/停驻释放、native usage 与估算标记；如要增加 composer marker 形状，先冻结真实结构化证据，不能执行远程 builtin。无幂等证据不做通用 transport/5xx replay。当前没有确认必须重写其工具桥或 h2 栈。

### 21.14 Grok：CLI、Web 与媒体操作拆开验收

目标已有 OAuth/JWKS、catalog、CLI headers、HTTP/SSE/WS、compaction/媒体以及同身份 replay/观察。参考 [grok2api CLI](../proxy/Grok/grok2api/backend/internal/infra/provider/cli/definition.go) 的 Responses/Chat/Messages/Compact/StoredResponses 与 sub2api 的 semantic idle 处理；Web SSO 不能当 CLI OAuth 的补充凭据。

**R5-GR-01，P2，evidence_gap：** 长 reasoning、只有控制帧、重复内容、下游背压和 semantic idle 分类做差分，分清收到字节与有效生成。视频等媒体 operation 单独记录鉴权、轮询、取消和预算证据，不以聊天成功代替。sub2api 的写出后允许 failover/同账号重试以及 Grok 参考中的 reasoning 降级/剥离 encrypted 内容不迁移；不能为“提高成功率”重放已经输出的业务内容。

### 21.15 CodeBuddy / WorkBuddy：产品/站点/平台不得混淆

目标 [codebuddy-oauth.md](docs/provider/codebuddy-oauth.md)、[workbuddy-oauth.md](docs/provider/workbuddy-oauth.md)、[codebuddy runtime](src/proxy/codebuddy_runtime.rs)、[OAuth 客户端](src/clients/oauth/codebuddy.rs) 已有 CodeBuddy/WorkBuddy 独立账号、站点、登录平台与 identity、实时 catalog/reasoning、原生工具历史、图片、namespaced custom tools。WorkBuddy paid/free billing、官方 usage、最多 3000 条且明确标记截断的扫描已实现；可选 CN 签到也已有控制面实现，不能再次列“缺额度/缺签到”。

推荐 Hub [wb_proxy.py](../proxy/CodeBuddy/workbuddy2api-hub/wb_proxy.py)、cli2api 与 workbuddy-switch 提供 desktop/CLI/VSCode 的更多协议样例，但目标固定已审查登录身份；不能一条请求自动交换三种 header 假装不同客户端。Hub 可选 uTLS 是兼容实验方向，不是默认关闭证书校验或绕过身份的理由。

**R5-BD-01，P2，evidence_gap：** 按产品×站点×登录平台冻结 model/reasoning、工具/图片、刷新与 quota 错误样例；header/device/TLS 变更必须以明确失败与最小差分证明必要。原生媒体生成等新 operation 单独授权和立项。

**参考反例已离线核验。** Hub `aggregate_stream()` 默认 finish=stop，EOF 未见 DONE 也可能成功；它还会过滤截断工具。抽取其真实聚合函数及 usage helper，以 partial content、无 finish_reason、无 DONE 输入，得到 stop。实验只替换 SSE framing 为直通并关闭无关 leaked-tool 修复，不是 Hub 全模块测试。目标严格终态与不吞截断工具的合同应保留；禁止复制这一“成功化”策略。

### 21.16 Trae：最新实现已超出参考，重点是验证

目标 [trae-solo.md](docs/provider/trae-solo.md)、[trae runtime](src/proxy/trae_runtime.rs)、[OAuth trae](src/clients/oauth/trae.rs) 已包含 CN SOLO、CN raw、Intl raw 独立 driver，四种 HTTP 入站、实时 canonical streaming、reasoning/cache usage、Responses 续接、严格终态和 EOF、资源预算。SOLO 原生工具，raw 的文本工具模拟显式 opt-in；raw 图片支持与 SOLO 明确拒绝是两个合同。CN/raw 有官方模型目录，Intl 暂无同等发现能力时明确报告，不能借 CN 结果填充。

`77d065c` 已修浏览器回调并加固 PKCE：强 state、固定 loopback authorize、手工远端回调、固定 token exchange、禁止 redirect、重放/取消隔离与 device key 保护。不能再把 Hub 旧登录方案写成目标待实现。

参考 [trae_client.py](../proxy/Trae/trae2api-hub/trae_client.py) 等的 SOLO 更偏缓冲/Chat，raw 文本工具与 EOF 补 stop 不能作为目标升级方向。**R5-TR-01，P2，evidence_gap：** 三条 rail 各自真实注册/登录/刷新/权限/模型与多轮终态；补本章 CORE 计时，其他改动由失败 fixture 触发。不得为对齐参考降低目标的流式、图片或回调安全能力。

### 21.17 DeepSeek、静态计划与实验 Web Profile

**DeepSeekAccount。** [deepseek-web.md](docs/provider/deepseek-web.md)、[deepseek runtime](src/proxy/deepseek_runtime.rs) 已有导入 bearer、固定 chat.deepseek.com、session/PoW、严格终态、带 nonce 的文本工具模拟；仅 Claude App，图片/密码登录/Cookie 自动刷新不在现合同。对照 OmniRoute HEAD [deepseek-web.ts](../proxy/OmniRoute/open-sse/executors/deepseek-web.ts) 的 session/PoW/thinking/search 形状。**R5-DS-01，P2，证据验证：** token 过期明确需重导入，PoW 预算与取消、session generation、模拟工具拒绝注入。扩展 App/native tools/登录方式是新特性，不能说当前受支持路径因此坏掉。

**AwsBedrock/Nvidia/DeepSeekApi 与 20 codingPlan。** **R5-ST-01，P2，合同矩阵：** 以 Registry 每个 Profile 的 app、fixed/custom origin、密钥槽、modelPolicy 和 driver 做本仓 fixture；Bedrock 验 SigV4 时间/region/service、EventStream 错误与静态凭据边界，Nvidia/DeepSeekApi 验 endpoint/model/tool/reasoning/usage，codingPlan 验每一地区的 Chat/Responses/Anthropic 路径与错误映射。只用相应协议公开证据，不从别的订阅 OAuth 推导权限。不扩展账号池或假 refresh，不让 MetadataOnly 账号复制 Provider 私密 key 成第二份权威。

**Grok/Perplexity Web Profile。** **R5-WS-01，P2，验证及显式研究：** 保留 encrypted Cookie、分片 family 上限、固定 origin、full scope 和网页专用终态；401/403 仅该 scope 需重导入。网页 buffering 的时延与无工具/续接是当前公开限制，不伪称 native low-latency streaming。若未来要流式，必须先在业务输出前确认错误/终态边界与取消预算，单独做设计，不自动 Cookie 轮换/Cloudflare 获取/跨 connection 恢复。

### 21.18 跨账号公共能力：观测覆盖与资源所有权

**R5-CORE-01，P1，confirmed_code_gap：计时白名单仍限旧类。** [request_timing.rs](src/proxy/request_timing.rs) 的 `TimingSlot::begin_for_provider()` 仅覆盖 Codex/Claude/Antigravity/Agy/Cursor 双 rail/Grok/Kiro/AmazonQ/Qoder/Buddy 双产品，其余 `_ => None`。因此 GeminiCli、KimiCode、三类 Trae、OllamaCloud、DeepSeekAccount 等没有进入这套 CORE-03 统一里程碑。目标仍有其他日志和通用统计，不能描述成完全没有 TTFT。

实施在 Registry/driver 边界统一定义低基数标签，覆盖实际可执行类型与必要实验 profile，不把账号 ID、模型自由文本、请求 URL 放指标 label。分别记录 admission、send、headers、首语义事件、body handoff、terminal、最后 owner release；keepalive/role-only 不等于有效 token，handoff 不等于真实 socket 写出。保持 observation-only，不顺便改超时、重试、cooldown。验收每个受支持入口只初始化一次、标签不跨绑定变更、取消/错误也释放所有权、指标无敏感内容。

**R5-CORE-02，P1，资源接线。** 与 KM-01 同一交付切片，先明确每种可长驻对象的 owner、条数/总字节/TTL、父预算、替换与失败语义。旧八类已经接入的预算不重建；小 catalog 的独立上限不是父进程上限的替代，也不能仅为“统一”把几十个 cache 全塞进一个锁。计入 payload 与索引估算，保留最后引用生命周期；记录 optional retention refused，不把它升级成账号失效。

**R5-EVID-01，P1，协议差分资产。** 从推荐实现提炼脱敏的最小输入/输出/错误形状，记录 source commit、product/site/rail、身份版本、适用 App、是否真实回执、期望终态和资源边界。fixture 入本仓维护，外仓不成为测试 oracle 或运行依赖。不把参考实现输出一律当 golden：目标已有更严格规则时写成负例。对每项 wire 修改先更新证据与 coverage 生成源，再更新架构/Provider 文档和 Web contract 能力展示；本章不是运行时权威。

### 21.19 分阶段执行清单、依赖与退出条件

以下均为**新计划，未实施**。P0 表示优先减少模型/请求语义错误，不表示已证实生产事故；P1 是已定位增强或证据门禁；P2 是按需验证、兼容和研究。每个任务独立最小提交和 review，失败时回滚该切片，不大改 Provider 框架。

| 阶段 | ID / 优先级 | 实施范围 | 依赖与退出条件 |
|---|---|---|---|
| A：冻结 | EVID-01 / P1 | 固定本章 commits，抽取本仓 fixture、核对协议证据与合同 | 每个 fixture 有来源/rail/等级；旧已实现项不重开；本仓可独立执行 |
| B1：语义 | CP-02 / P0 | 重现默认优化影响；分离 header 和语义策略，关掉无授权替换 | 普通无工具请求不换模型；single-model 防护不退化；tools/thinking 不丢失 |
| B2：原生路由 | CP-01 / P0 | exact-scope endpoint plan，Messages/Responses/Chat 原生执行 | 先 B1 + 原生端点 fixture；撤权/refresh/GHES/未知能力负例全部通过，无协议试错 |
| C1：目录 | QD-01 / P1 | chat/app 有来源合并、deny 优先、权限门禁 | 无权限证据只 discovery；不吸收 quest/BYOK；双站点/身份不串用 |
| C2：媒体 | KI-01 / P1 | 明确单位后最终图像预算收敛 | 高熵/超限/取消/并发用例通过，最终不能超已审查 field limit |
| C3：观测 | CORE-01 / P1 | 全执行 driver 的统一 timing | 所有声明入口观察覆盖；零 policy 副作用；不承诺未经测量的提速 |
| C4：资源 | KM-01 + CORE-02 / P1 | Kimi/Copilot 父预算和最后引用计费 | 淘汰/替换/取消/失效后预算守恒，无授权 stale 扩大和误 cooldown |
| D：受限协议 | GM-01 / P1 | Gemini CLI 精确 onboarding 研究后再实现 | 无正确 client/tier 证据不实现；管理员显式动作，取消/轮询/计费边界通过 |
| D：兼容 | OL-01 + KM-02 / P2 | effort/schema/文档差分 | 全路径失败用例成立才改 wire；不扩大未经目录授权模型 |
| E：逐类收口 | AG/CL/CX/CU/GR/BD/TR/DS/ST/WS-01 / P2 | 现有能力的差分与真实回执 | 逐 rail 结果，保留 pending；只有发现确定缺陷才产生额外修复 |
| E：独立研究 | KI-02 / 研究 | Kiro endpoint profile；其他新产品能力 | 无自动跨域 fallback，未验证保留 disabled/conditional |

不要把阶段 E 的所有真实凭据当作阶段 B/C 本地开发的阻塞条件；也不能因本地测试通过把 E 标成完成。可分别报告 `offline_complete` 与 `live_pending`。没有真实凭据的任务，本轮研究已可完成，其真实性验证状态仍未完成。

### 21.20 验收矩阵与执行方法

每个测试必须绑定完整 scope：Provider/Profile、App、产品、站点/region、credential rail、identity/token generation、模型/能力快照。共享模块测试不能代替产品绑定测试；同站点不同登录平台也不能互相代替。

| 维度 | 最低离线覆盖 | 需要真实/官方回执的部分 |
|---|---|---|
| 身份与授权 | 过期/撤权、401 单预算、refresh outcome_unknown、持久化重启、并发/删除/换绑 fencing | OAuth client/scope、GHES、地区/订阅 entitlement |
| 模型与端点 | deny 优先、未知/空/stale、generation 变化、精确 alias、单模型不被改写 | 当期可用目录、Messages/Responses/Chat 实际权限 |
| 流与非流 | 逐协议合法终态、截断/重复/迟到错误、聚合不造 stop、reasoning-only、usage/cache | 上游真实帧形状与连接收尾，不以代理自己输出作证 |
| 工具与多轮 | 并行/分片/空参/坏 JSON、named/required、自定义工具、ID 对应、续接跨 scope 拒绝 | 每条 rail 实际工具循环；文本模拟单独标注 |
| 媒体与资源 | 图像格式/大小/像素、CPU 与驻留预算、backpressure、取消、最后 owner 释放 | 视频/图片等独立操作权限及官方限制单位 |
| 错误与恢复 | 400/401/403/429/5xx、鉴权/配额/容量分类、提交前界限与无输出后重放 | 配额/计费含义、付费降级、真实限流窗口 |
| 观测与保护 | timing 标签覆盖、keepalive 不算语义、日志脱敏、header/redirect/SSRF 边界 | 实际部署 p50/p95/p99 与进程内存；无测量不报收益 |

实现任务的建议本地验证：先运行新增最小回归和受影响 driver 测试，再按目标 AGENTS 执行 Rust 格式（含 include 源）、cargo check/test、Provider/UI 矩阵审计、必要后端审计与本地 smoke。writer 证据文件变动须运行 phase0 证据生成与校验；证据哈希不能手改。真实输入不足的 release-readiness 仍可离线运行并保留 not-ready 原因，不能靠放宽门禁取得绿灯。**这些是后续实施命令，不是本轮已执行成绩。**

本轮实际验证仅包括源码/提交态/账号清单核对、Qoder 抽取函数实验、Buddy 聚合抽取函数实验，以及本章写入后的结构/链接/历史保留检查。Buddy 最初抽取实验因漏载 usage helper 失败，补载真实 helper 后才得到上文结果。未运行 Rust 全量、Go/Node 外仓测试、UI 自动化、部署、真实 OAuth 或推理；无网络上游回执。当前环境 Go 不可用、默认 Node 为 20，而 OmniRoute 要求较新 Node，这不影响只读研究，也不通过安装外仓依赖来掩盖差异。 写入后实际运行 `git diff --check` 通过、`node scripts/audit/audit-docs-index.mjs` 通过（55 files / 177 links）；另独立校验本章所有本地文件链接可解析、23 个账号名称齐全，且旧文档字节完整保留。以上检查不证明计划中的产品行为已实现。

### 21.21 不采纳项与交付后的状态

明确不采纳：账号池/跨产品站点轮换；有输出后重试或切换；未知余额自动付费；未经同意 onboarding；模型族/版本/窗口静默替换；删 reasoning/tool 历史；从正文猜工具并执行；EOF 造成功；跳过损坏 EventStream；用估算替代官方 usage；无证据复制 TLS 指纹、关闭证书校验；把桌面 UI、MCP、session manager 或外仓同步机制搬进 Server。

本轮研究交付完成的标志是：23 种账号全部纳入、静态 Profile 与隐藏 Web rail 没有遗漏、每个确定差异有源码锚点/边界/验收、条件能力明确门禁、保留历史且不重复实施旧项。**截至本章写入，R5 所有实现任务均为 planned；真实 rail/operation 仍按各自证据保持 live_pending。** 未来实施后应追加明确提交与实际命令结果，不能回写成“研究时就已通过”。


<a id="enhance-r5-implementation"></a>
## 22. R5 逐类实施记录（2026-11-09 起）

本章实施第 21 节计划，按反代类型串行推进；逐类实施和离线验收时工作树尚未提交，后续提交冻结见§22.21。用户授权自动选择推荐项，明确禁止 UI 自动化测试和部署测试；本轮遵守这两项限制。第 21 节是研究交付时点，不能以其中 planned 的历史叙述否定本章后续实际改动，也不能把尚未完成的其他类型提前标为完成。

### 22.1 总清单与当前顺序

| 范围 | 对应计划 | 当前状态 |
| --- | --- | --- |
| GitHub Copilot | CP-02、CP-01，关联 EVID-01 | offline_complete：专项、完整 Rust、Clippy、回环启动验证通过；父预算归公共资源切片 |
| Qoder | QD-01 | offline_complete：场景发现、权限与目录代次；真实 rail 仍 live_pending |
| Kiro / Amazon Q | KI-01、KI-02 | offline_complete：图片预算、资源 owner、双产品回环；KI-02 保持研究门禁，真实接受性 live_pending |
| Gemini CLI | GM-01 | offline_complete：精确身份与发现门禁、双 App 回归；onboarding 仍关闭，真实接受性 live_pending |
| Kimi Code | KM-01、KM-02，关联 CORE-02 | offline_complete：实际 owner 父预算、Chat schema 与 highspeed 文档；真实接受性 live_pending |
| Ollama Cloud | OL-01 | offline_complete：三入站 effort、严格终态与官方 usage；Cloud 真实接受性 live_pending |
| Antigravity / Agy | AG-01 | offline_complete：双 rail/双 App grounding、签名发布代次与终态；真实接受性 live_pending |
| Claude | CL-01 | offline_complete：native effort/空白 thinking、cache、两轮 opaque alias 与四路 refusal；真实接受性 live_pending |
| Codex | CX-01 | offline_complete：控制/断流负例、Codex 部分 refresh 与成对 journal 重启；真实接受性 live_pending |
| Cursor 双 rail | CU-01 | offline_complete：双 rail 工具/图片/生命周期与估算 usage 边界；真实接受性 live_pending |
| Grok CLI / 媒体 | GR-01 | offline_complete：控制帧 deadline、长 reasoning/重复内容与媒体独立证据；真实 operation live_pending |
| CodeBuddy / WorkBuddy | BD-01 | offline_complete：精确产品/站点/平台、目录/工具/图片/刷新/额度；真实四组回执live_pending |
| Trae 三 rail | TR-01 | offline_complete：三rail既有协议/登录/工具/图片/终态证据；计时归CORE-01，真实接受性live_pending |
| DeepSeek Web | DS-01 | offline_complete：PoW真实worker准入/取消、固定bearer与nonce工具；长期cache归CORE-02，真实接受性live_pending |
| 静态 Provider 与 20 codingPlan | ST-01 | offline_complete：26 Profile矩阵、Converse响应/资源与DeepSeek API路径；真实接受性live_pending |
| 隐藏 Web Session | WS-01 | offline_complete：Cookie UTF-8 panic 修复与四Profile既有边界复核；缓冲/无工具与原生续接限制保留，真实scope live_pending |
| 公共计时/资源/证据 | CORE-01、CORE-02、EVID-01 | offline_complete：全类型计时、DeepSeek/Trae/Web owner、35个CORE与247个R5显式锚点均在最新主仓全量通过；真实接受性live_pending |
| 整体 review | 全部切片 | offline_complete：最新主仓Rust4509通过/3忽略、Node2158通过、check/build/严格Clippy/静态审计及本地smoke10/10；readiness仍blocked，详见§22.20 |

### 22.2 Copilot：CP-02 默认语义保护

已实施：默认保留 header 兼容，关闭 thinking 剥离、工具结果合并和 warmup 模型替换；仅显式个别 opt-in 才保留旧正文策略。移除同族“最高版本”和 1m→普通窗口 fallback；精确模型策略继续在 preflight 后施加。Anthropic tool_result 验证 pending ID，不再把孤立输出改成正文；支持合法拆分的并行结果，拒绝重复/空 ID。

失败先行：新增五项回归在原实现上均失败，复现用户模型被换成 gpt-5-mini、thinking 与工具内容被改写、未知版本被换成目录内另一版本和孤立结果被接受。首次专项因大型 async 测试线程默认栈不足中止；以 `RUST_MIN_STACK=16777216` 重跑后得到 **54 通过 / 5 预期失败**。应用 CP-02 修正后同专项 **59/59 通过**。这只是测试线程栈设置，未改生产运行时配置。

### 22.3 Copilot：CP-01 原生端点与初次 review

已接入：控制面从 fresh 精确账号 catalog 生成 request plan；模型必须存在且被允许，只认 `/v1/messages`、`/responses`、`/chat/completions` 固定路径，优先下游原生协议。旧目录中明确存在但未声明端点的模型保持 legacy Chat；不从 stale、静态列表、名字正则或绝对 URL 扩权。

请求在协议转换前只做一次语义 preflight，权威模型和 header 元数据一并携带。仅修改请求内的 runtime view 来选择实际格式，Provider/Share/Registry 绑定和存储保持原权威。Messages 原生保留 thinking/signature 与工具/cache；Responses 原生保留 encrypted_content 与 previous_response_id。发送前复核模型最终正文、目录有效期、当前模型描述、账号 identity、两类 token generation、domain/origin 和 token 是否仍有效。原有同账号推理恢复不扩为端点试错。

首轮原生专项 **64/64 通过**，包括 opaque-model 的 native Messages/Responses 流/非流、仅短 token 出站、401 后目录撤权拒绝第二次推理，以及 plan 的失效/替换/撤权/世代竞争。`cargo check` 已通过一轮。

Review 新发现并继续修正两项：

1. 原目录 parser 先过滤再去重，可能隐藏重复 ID 的 deny/冲突；改为 deny/冲突优先且不 union 权限，绝对 URL/包含合法路径的恶意路径不再算合法端点。初版收紧使既有 API fixture 的“完整描述 + bare ID”丢失，专项出现 **65 通过 / 1 失败**；修正为 bare ID 不覆盖完整描述，但明确 deny/不同端点等矛盾仍使模型不可执行。
2. model discovery 原有一次 401 与 inference 原有一次 401 不能叠加成同一次用户调用的两次恢复。已为 inference discovery 传入共享剩余额度，并将 discovery 实际刷新计入既有 Auth attempt budget；刷新后目录再次 401 不再交换 token。新增“目录先 401、推理再 401”的 loopback 用例验证只发生一次 exchange、一次推理发送。

接续 review 另发现显式空/坏 `supported_endpoints` 会被当成旧目录缺省而启用 Chat。先加回归，原实现确实把 explicit/nested/duplicate 三个条目当成可调用；现在只有字段缺失才保留 legacy Chat，显式空数组、null、错误类型和未知路径均不可执行，重复 ID 的 deny 不能被另一条覆盖。

原生负例补齐 Messages/Responses 的错误、截断、下游取消；取消必须释放原上游且不重放，错误不能结算 completed。初次接续运行 **68 通过 / 2 失败**：一项是上述真实权限反例，另一项是测试误把错误后的 Anthropic `message_stop` 当成成功；后者已按既有协议改为同时检查错误事件和非 completed 结算，没有修改正确的生产终态逻辑。新增原生工具矩阵继续覆盖两种上游 × 四种 HTTP 入站 × 流/非流。

当前 Copilot 专项 **71/71 通过**；接续后端 Node 审计 **2135/2135 通过**，两类 Rust 格式、Provider coverage、Phase 0、静态 UI Provider 矩阵、文档索引及 diff 检查通过。`PROTOCOL_EVIDENCE.md`、coverage 生成源/生成文件、专用 Copilot 合同及文档索引已同步。已审查 state writer 影响（新增逻辑只编排现有状态方法与短期缓存，无新持久化 writer），通过生成脚本更新 Phase 0 inventory；接续 Phase 0 与 Copilot harness 单测共 **9/9 通过**。此 UI 矩阵是静态合同审计，不是用户禁止的 UI 自动化。

完整 `cargo test` 首轮库测试 **4228 通过、3 忽略**，API 集成 **137 通过、1 失败**：旧 Copilot TLS 回环夹具没有 `/models`，新增授权查询得到真实的夹具 404。补齐同短期 token 的目录响应，并断言同 scope 目录复用、未知模型在第二次推理前拒绝；新增断言初编因局部 `body_text` 名称遮蔽 helper 失败，改名后完整重跑 **4368 通过、0 失败、3 既有忽略**（4228 library + 138 API + 2 Router 合同）。`cargo check` 通过。生产/合同输入在专项和全量之间保持一致；API 夹具修正独立于生产实现。离线 readiness 使用 `RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0`，结果 failures=0、blocked/blocked_inputs，保留八项真实输入缺失、脚本内本地套件跳过及 deployment-not-tested，不把另行通过的测试改写成该命令已执行。

尚不把公共 parent memory 切片或其他反代类型标记完成；真实 github.com/GHES 接受性仍 `live_pending`，未调用真实凭据、执行 UI 自动化或部署测试。

收口：严格 `cargo clippy --all-targets -- -D warnings` 首轮只报告测试专用 model URL 将控制面方法增加为八个参数；加入仅 test 生效的 lint 标注后通过，不改变运行时正文或控制流。该 `state.rs` 注释/属性变动再次审查无 writer 变化，由生成器更新 Phase 0 并通过 6/6 测试。`cargo build` 通过；原 `scripts/smoke/smoke-local.sh` 因 `cargo run` 再编译超过固定 30 秒启动窗口而以连接拒绝失败。未改生产或放宽验收断言：在仓库外复制同一脚本，仅将启动行替换为刚构建的本仓二进制，health/version、HTTP fallback、setup、两种登录、auth me、token rotation、Provider/Share 创建全部通过。此结果明确记为**预构建二进制的等价本地启动 smoke**，不回写成原脚本通过，也不是 UI 自动化或部署测试。CP-01/CP-02 的离线实施和独立 review 已完成；其余类与公共资源切片继续按清单实施。

### 22.4 Qoder：QD-01 场景目录与精确推理权限（离线完成）

当前在做测试优先的增量：推荐 Hub 仅提供 chat/app 合并与 chat 优先的源码依据，不构成 app-only 的调用权限。12 组本仓 synthetic 夹具分别覆盖选择、禁用、空/缺失、未知场景、重复及坏类型，并绑定外部 committed source/file/symbol digest；来源和目标更严格的本地规则分别记录。原官方 CLI oracle 与旧 R4 观察不改写。

已补 parser、双站点目录 API 元数据及三 credential rail × 三 App 的发包门禁负例。修改生产代码前专项为 **161 通过 / 4 预期失败**；实现场景合并后 **165/165 通过**。additive `catalogEntries` 只提供发现观察，标准 `data` 仍仅含可执行 chat；app-only 不会通过配置或别名进入白名单。未知/坏场景、同场景重复及跨场景 deny 按夹具边界拒绝或保守保留。

接续 review 发现准备后的目录没有独立代次检查；新增发包回归在原实现上 **0 通过 / 1 预期失败**，明确复现同 scope 撤权替换后旧 payload 仍被发送。已用现有有界 single-flight owner 保存目录代次，并在发包和成功发布前复核 TTL/代次；未留存的当前目录仍有必要的小型代次 owner，不因可选 payload 缓存拒绝而失败，也能响应后续撤权。新 scope 仅可淘汰没有请求借用的可选目录缓存，保留最后 owner 计费。本类正在验证；165 项旧专项不能冒充最后修正后的成绩或整体 review。

独立场景 evidence/mutation 测试 3/3 通过；本次后端 Node 审计 **2138/2138 通过**，与之后的 Rust 代次修正分开记录。原官方 oracle、capability extension、reference-delta 三项审计通过，重新只读核对 Hub commit/tree/file hash 一致；不执行外仓代码。原 CLI oracle 与其历史计数均保持不变。

收口专项 **168/168 通过**，包含三 rail × 三 App 的场景发包门禁、prepared catalog 撤权/失效/过期、未缓存目录的有效与撤权路径、独立 scope、取消等待、满载时仅淘汰未借用 payload，以及最后 owner 计费释放。`cargo check` 和严格 `cargo clippy --all-targets -- -D warnings` 通过；cargo fmt 与全部 include 源单独格式、coverage、静态 UI Provider 矩阵、文档索引和 diff 检查通过。writer 行为复核无新增持久化写路径，由生成器更新 Phase 0；Phase 0/oracle/extension/场景证据专项共 **22/22 通过**。441 份构建/合同输入在最后专项、编译与 Clippy 间摘要保持 `19dd16158b3c7694f2327124bba582d2ef5398c1e61ca960ad922073d24a0b0e`。

本次不以旧 Copilot 全量 Rust/smoke 成绩代替变动后的整个工作树验证；完整集成与整体 review 留到全部类型实施后。同期另一用户会话提交 Buddy 修正 `0a6beab`，已保留，其提交不改变上述验证输入内容。QD-01 的实现与本类 review 离线完成；app-only 权限和三 rail 真实接受性仍 `live_pending`。本会话未执行真实凭据请求、UI 自动化、部署、提交或推送。下一类为 Kiro / Amazon Q。

### 22.5 Kiro / Amazon Q：KI-01 最终图片字段预算（离线完成）

按推荐 kiro.rs 冻结提交 `7255d98280df1abd504cbeefc89575ae2aadd0ff`、树和文件摘要，见独立补充合同 `assets/contract/kiro-image-budget.json`。400000 仅为最终 ASCII base64 字段含 padding 的本地保守字符预算，不宣称官方阈值。原实现的四项回归均失败（0/4）：两项最终字段实际达到 466860 与 5180184 字符；另复现 EXIF 方向丢失及超限 GIF 放行。参考也可能在最小尺寸退出时超限，其失败透传和超限退出均不迁移。

静态图使用有限质量/尺寸收敛，应用 EXIF 方向，最终字段超限明确拒绝；GIF 保留原字节与动画，超限拒绝。保留 20 图、输入/总输出及解码维度边界，新增每图 24 次、每请求 64 次编码和 256 Mi 像素工作量限制。生产转换使用两个无等待队列的 blocking 槽；准入/超时是本地错误，取消后许可与内存仍由实际 worker 持有。已处理字段在整个 body 接管前持续预约，缩放估算包含 RGBA32F 中间栅格；完成但未被接收的结果保持计费。图片处理后核对账号实例、身份/token generation、产品/区域身份与 Provider revision/runtime fingerprint。

实际回环验证独立 Kiro/Amazon Q × Claude Messages/Chat/Responses 的最终 `images[].source.bytes` 长度、可解码性、产品 origin 和 Bearer；负例覆盖本地图片错误零生成/零刷新/账号状态不变，以及旧账号/Provider 快照拒绝。取消、超时、并发槽、未接收结果和多图字段 owner 均有独立资源回归。原 reference-delta 及 wire fixture 的历史字段未改写；新合同明确映射异步调用链，独立 digest/mutation 审计冻结本地政策并阻止虚假 live 状态。

最终验证在 `/tmp/cc-r5-provider-scope` 的独立 R5 副本完成，基于 `0a6beab` 加本会话 Copilot/Qoder/Kiro 改动；该副本未带入另一会话尚在修改的计费增强。438 项 Rust/contract/build 输入的冻结清单为 `/tmp/cc-r5-kiro-scope-source.json`，聚合 SHA-256 `527c148fbb8caecddc568cbdc7e74c17ff4097d1315368a9ee146c7976172ccb`，验证前后无变化，主树四个 Kiro 实现/测试文件逐字一致。

- `cargo test --lib kiro`：262/262；同一已构建测试程序执行 `amazon_q`：14/14，两组重叠不相加。原排队的 Cargo Amazon Q 命令因争用共享构建锁主动停止，不声称该命令完成。
- `cargo check`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check` 和覆盖全部 include 源的 rustfmt 检查通过；后两项没有只检查主模块。
- 后端 Node 2141/2141；Phase 0、coverage/UI 静态矩阵、文档索引、新图片合同和历史 Kiro reference 审计通过。只读复核新参考源码 tree/SHA 与合同一致；未依赖外仓构建或测试。

较早中间版为 Kiro 260/260；混入同期计费改动的首个临时副本出现 writer 摘要失配、格式和 Clippy warning，未算入最终通过成绩。以上是本类离线结论，不代替最新整个主工作树的完整 Rust/smoke 或最终整体 review。KI-02 的新 `runtime.{region}.kiro.dev` 缺独立产品/region/credential 接受性证据，保持研究/不启用，不自动换域或以 Kiro 代替 Amazon Q。真实 rail/operation 继续 `live_pending`。未执行真实凭据调用、UI 自动化、部署、提交或推送。下一类为 Gemini CLI。

### 22.6 Gemini CLI：GM-01 项目发现与首次开通门禁（离线完成）

按 R5 冻结 CLIProxyAPI `681ce41b6e44c45b15b79378b003909d6ba29e68` 的 committed objects 核对（本地新 HEAD 未混入本项证据）。Antigravity OnboardUser 的客户端/metadata/tier 不能借给本仓可配置 Gemini OAuth client；API-key GeminiExecutor 也不提供订阅开通证据。新合同与 Provider 文档独立保存六组合成响应、client/scopes、双 App 范围及门禁。本轮不新增自动开通 API。实际 loader 的六组回归确认已有项目复用、缺项目、候选层级和 operation hint 只影响既有发现；Claude/Gemini 两 App 的实际 forwarder 在无项目时只发送一次 loadCodeAssist，不生成、不刷新、不 onboard/poll，也不改变 token、relogin 或认证失败计数。公开错误维持既有 502 映射，内部诊断记录缺少 projectId；没有为测试改变生产错误合同。

验证：Gemini 专项 180/180，加上不含 gemini 名称的 OAuth client 与项目 401 两项补充测试各 1/1；后端 Node 2143/2143，严格 Clippy、cargo fmt、全部 include 源 rustfmt、Phase 0、coverage、UI 静态矩阵及文档索引通过。首轮新测试公开错误断言、测试 Mutex 生命周期和夹具 HTTP builder 分别经修正；最后一次 Rust 复编译曾被 SIGKILL，降低本会话构建并发后重跑通过，失败不算通过。最终 441 个 Rust/contract/build 输入前后未变，摘要 `89e539d63aa4f89a2a91a2214ad93a2ed0cd07e43885b99aa4790da83722c728`；新合同和两个 Rust 测试文件与主树一致。成绩来自独立 R5 worktree，不代表含另一会话计费改动的主树已完成集成。GM-01 离线研究/合同完成，首次开通继续关闭；live_pending、无 UI 自动化、无部署/真实请求。

### 22.7 Kimi Code：KM-01 / KM-02 与 CORE-02（离线完成）

Kimi replay 采用复制后的 Bytes owner，目录采用共享不可变 Arc payload，Copilot inference plan 保留同一目录 owner；清索引、过期、换代或淘汰不早释外部快照计费。两个目录各自使用有界 singleflight，并分别预约登记、持锁与等待者。目录 HTTP/body 读取前预约 2 MiB，解析前按实际编码字节 ×256 +64 KiB 保守预约，Fetched 结果跨异步身份复核持有 payload 预约并移交缓存，覆盖发布前窗口。权威替换先撤旧目录，预算拒绝不能恢复 stale 授权；Copilot 必需发现/推理准入以本地 503 拒绝，Kimi 发现返回 capacity-unavailable。replay 与流式累积器是可选保留，拒绝不触发 refresh、relogin、cooldown 或跨绑定兜底。逻辑估值不是 RSS，较小硬父预算可能拒绝目录发现；沿用既有条数/字节/TTL 边界。

冻结 CLIProxyAPI `681ce41b6e44c45b15b79378b003909d6ba29e68` 的 Kimi executor 与 local-ref helper；仅在 Kimi Chat function parameters / legacy functions、通用桥接后做本地 JSON Pointer 展开，保留兄弟断言合取和字面实例数据。循环、远程、缺失和 reference scope 明确 400，拒绝以 typed hint 弱化。每 schema 输入/输出 256 KiB、8192 nodes、64 深度，每请求 schema 输出 1 MiB。Claude 原生 input_schema 不改；highspeed 文档已与已有允许集对齐，不扩大 alias 或 1m fallback。

旧实现的七项资源反例先全部失败。最终修正输入下 Kimi 50/50、Copilot 75/75、通用 flight 2/2 通过；三入站 Chat/Responses/Gemini 的流/非流 adapter 回归包含在 Kimi 专项内。Node 2144/2144、cargo check、严格 Clippy、cargo fmt、全部 include 源 rustfmt、Phase 0、coverage、UI 静态矩阵及文档索引通过。补充发布前窗口后的首次 Copilot 复跑为 74 通过/1 失败，原因是新夹具误用 `/messages`；仅修夹具为 `/v1/messages` 后重编译复跑通过，生产白名单没有放宽。最终 449 个 Rust/contract/build 输入前后未变，摘要 `792c832338fb019d81781fe9000a86e0591671ce8d877daf4b363df7e1daadec`。代码及证据已增量同步主仓并保留 `0584685` 计费提交；成绩来自基于 `0a6beab` 的独立 R5 worktree，不能代替最新主树整体集成。KM-01/KM-02 与 CORE-02 的本类资源切片 offline_complete，真实接受性 live_pending；无 UI 自动化、部署、真实请求或本会话提交/推送。

### 22.8 Ollama Cloud：OL-01 effort 与终态差分（离线完成）

冻结官方 Ollama `b68b112bd8868d6278250d7d4bdfafa5cbf035c8` 的 OpenAI 转换/测试及 server model-config 分支；tree、逐文件摘要、三条入站和本仓规则保存在 `assets/contract/r5-ollama-cloud.json`，审查摘要为 `ce8fb36718693f1ed5241ae46a72ab9b6c15419592dadbc74c79d5e621747804`。本地 Harmony 的 max→high 依赖真实模型配置与模板，不能按 gpt-oss 名称外推 Cloud。仅明确 OllamaCloud 的 Chat 上游启用源/输出规范化，通用 transforms.rs 与原 URL heuristic 没有本类差分。Claude Messages、Codex Responses/Chat 均处理 ultra/xhigh→max、minimal→low、显式 none/off/disabled；大小写/空白规范化，缺省或空字符串不注入 effort，未知/类型错误/坏容器/冲突本地 400。等价 alias 不视作冲突，保留带其他控制的 nested reasoning 与输出 effort 一致。

实际 forwarder 首先以两项失败用例复现 ultra 丢失与 extreme 到达上游。官方工具、length 和 usage 回归又发现原生 Chat 裸 EOF 可误记 completed；现三条 Cloud 路由均要求非空字符串 finish_reason 后的 [DONE]，缺失/非法终态、重复 [DONE] 和同批终态后数据均失败。Claude 合法终态等到 [DONE] 才发布，保留其前的官方 usage；其他 Provider 的可选 guard 默认关闭。保持固定模型、Provider-owned key 和既有动态目录/展示用量边界，unsupported 仅发送一次，不降 effort、不换模型、不跨绑定恢复。取消核对 client_cancelled 与真实上游 owner 释放，保留通用既有 HTTP/log 状态码合同，没有为专项测试统一改成 499。

失败历史保留：第一轮 Claude 凭据夹具误用了 OPENAI 字段，改为既有 ANTHROPIC_AUTH_TOKEN；后续截断暴露上述真实 EOF 缺陷。两处测试曾把取消强制断言 499、把 error 后的 message_stop 误当成功，均改为验证实际失败/取消标记与成功事件缺失。新增终态状态后两处内部测试构造遗漏字段导致编译失败，补齐；严格 Clippy 的 nonminimal_bool 仅等价改写表达式。没有放宽生产凭据、终态或错误规则来取得通过。

最终验证：专项 36 通过/1 真实账号测试忽略，共享 adapter 141、stream transforms 100、Chat compatibility 11、terminal detector 7 全部通过，均在最终写法重新编译后的同一测试二进制运行；严格 Clippy 通过。后端 Node 2145/2145，cargo fmt、全部 include 源 rustfmt、Phase 0、coverage、静态 UI 矩阵和 docs index 通过。452 个 Rust/contract/build 输入冻结摘要 `979a7d2069aa4291c78b3d2994b3e59a9c23b16c704a4f5f7af0a8f204892329`。代码已按本类 baseline 增量同步主仓并重生成证据，保留另一会话至 `cef2a7b` 的计费/WebSocket 等改动及 coverage executable mode；隔离 scope 成绩不能代替主仓最新集成成绩。真实模型/max 接受性仍 live_pending，未调用真实账号、UI 自动化或部署测试，未提交或推送。

### 22.9 Antigravity / Agy：AG-01 逐绑定差分（离线完成）

依据目录推荐，冻结 CLIProxyAPI `681ce41b6e44c45b15b79378b003909d6ba29e68` 与 Manager `b601f5e7375343343922ccab5e50653bc3450c3b` 的 committed objects；request/stream/execute/credits、terminal-disconnect 及 policy/inbound/auto_heal 的 tree/文件摘要与十组本仓合同保存于 `assets/contract/r5-antigravity.json`，审查摘要 `9e17c97b52a597541ee0e5ad65bd92dcc0657a0840dab534f5683ec9ac74cf2c`。只覆盖已登记的 Antigravity/Agy 两 OAuth rail、Claude/Gemini 两 App，不新增 Codex App 或互借账号、项目/目录/客户端身份。

四组实际 forwarder 回归分别覆盖两 rail × 两 App 的流/非流 late grounding 与官方 prompt/cache/candidates/thought/total usage、缺 Gemini finishReason 的 EOF/DONE 拒绝、token-refresh generation 晚到签名发布，以及普通 model-not-found/signature 文本错误不改 prompt/model、不追加生成或重放。签名发布同时有“不换代必须正常发布”的正对照和“换代拒绝晚到发布”的负对照，避免缓存从未启用而假通过。既有双 rail/双 App 多轮签名、并行工具 ID/参数、目录空结果/撤权/stale、客户端 A→B→A、重试代次与取消/预算回归继续保留，不重建旧缓存或成熟 pipeline。

本类没有确认新的生产 wire 缺陷，生产转发逻辑不改；唯一 forwarder 源差分是 cfg(test) include。Manager 的 prompt 清洗、广泛字符串 auto-heal、继续生成/输出拼接与换号不采纳；CLIProxyAPI 未知余额乐观启用 credits 的分支不采纳。paid credits 保持独立显式选择与官方接受回执门禁；pooling 默认关闭、idle 30s、per-host 2，没有真实压测或 TTFT 改善声明。状态修改仅在测试通过既有 state 域方法完成，无新持久化 writer；按 writer 源变动要求重生成并检查 Phase 0。

失败历史：首轮新增夹具漏了 header/module 导入导致编译失败，已修；首次可执行专项 149 通过/1 失败，失败是非流聚合在构造 Response 前返回错误、由外层 HTTP 负责日志时，单测错误地强求 forwarder 内已有 usage log。修正为明确要求错误状态且无成功标记；只有非流、Response 前明确失败时允许该层尚无日志，流式仍要求失败日志。没有为夹具改生产日志/错误合同。

最终验证：Antigravity 150/150、补充 Agy 5/5、grounding 4/4 与 late-grounding 1/1，Node 2146/2146；严格 Clippy、cargo fmt、全部 include 源 rustfmt、Phase 0、coverage、静态 UI 矩阵和 docs index 通过。454 个 Rust/contract/build 输入冻结摘要 `bb23bc70acc4f52c080a0c060d07ed22892030bed1db825fea139dfface1ed9e`。本类已按 baseline 精确增量同步主仓，保留其至 `267c9be` 的计费/Gemini/DeepSeek 等新提交及 coverage executable mode；隔离 scope 成绩不代表主仓最新集成成绩。两条 RUN_REAL=0 验收入口实际均返回 blocked_inputs/live_pending，未发真实请求。没有 UI 自动化、部署测试、提交或推送。

### 22.10 Claude：CL-01 原生形状与终态差分（离线完成）

冻结推荐 CLIProxyAPI `681ce41b6e44c45b15b79378b003909d6ba29e68` 的七个 committed source，tree/逐文件摘要与十组本仓合同保存于 `assets/contract/r5-claude-oauth.json`。正式 Registry Profile 为 `claude.official_oauth`，既有兼容矩阵另支持 Codex/Gemini 入口，不扩展 Bundle Surface、产品或 credential rail。

新增三组实际 forwarder 回归：native leading/mid-conversation effort 与空白 thinking 的 JSON/SSE 保真；Messages cache eviction/diagnostics 与两轮工具 alias 的协议名恢复、业务 input/result 不透明性；四路 JSON/SSE refusal 的终态映射、固定模型/凭据与无重放。既有 CountTokens beta、结构化限流、完整 message_delta/message_stop、取消真实 owner 与 durable refresh 测试按原合同复用。尚未发现生产 wire 缺口，既有 forwarder 仅新增 cfg(test) include。

参考 message_stop 后 deferred drain 有 64 KiB 字节上限，但无父 deadline 的 context 可以脱离取消，没有通用时间/取消上限。本轮不采纳，保留 native 完整终态后立即结束并释放真实 owner 的已验证行为；不复制 TLS 指纹或改变统一 CLI 身份、连接池、刷新与重试。真实接受性维持 live_pending。

首轮专项为 2 通过 / 1 失败：新模拟上游把规范化后空 tools 数组误当工具声明，构造了缺名称的调用，被生产校验正确拒绝。夹具现只在首个工具有实际名称时回传调用，未改生产校验；另补两轮无缓存形状时不出现 eviction/diagnostics beta 的反向断言，并校正夹具的现有 CountTokens 测试锚点。最终 Claude 过滤器 335/335、完整 Node 后端审计 2147/2147，通过结果不含真实上游或部署接受性。

最终冻结输入为隔离 scope `0a6beab` 加本轮差分的 456 项，摘要 `1bc05b70f025a67a5a6eac238425537f01a7ff31971e9a2df5d734a3fa717ce5`；审查后的 fixture 摘要 `4ed2f135deda06c891f655ca66662ddba48cc91c6cb5890904220115a2fed0b4`。同一快照下 Claude 过滤器 335/335、Node 后端审计 2147/2147、严格全目标 Clippy、fmt/全部 include rustfmt、Phase 0、coverage、静态 UI matrix 和 docs index 均通过；十组证据的全部测试锚点在同一 Rust 二进制中实际通过，测试/Clippy 前后输入未变。五个 `RUN_REAL=0` receipt 入口均实际返回 blocked_inputs/live_pending，未发真实请求。

已精确增量同步主仓并保留到 `267c9be` 的其他修改，包括独立 Codex tool-result 错误回归；主仓重生成 Phase 0 与 coverage，12 项 R5/Phase 0 Node 定向审计及静态检查通过。上述 335 项 Rust/完整 Node/Clippy 成绩属于隔离 scope，不能当作最新主仓完整集成成绩；最新主仓全套 Rust/backend、本地 smoke、离线 readiness 与整体 review 留待所有类别收口。无 UI 自动化、部署测试、真实凭据调用、提交或推送。

### 22.11 Codex：CX-01 控制、断流与刷新差分（离线完成）

冻结 CLIProxyAPI `681ce41b6e44c45b15b79378b003909d6ba29e68` 与 codex2api `b6a827f9357a6cf1ac4c211854726d808406c44f` 的八个 committed source，tree/逐文件摘要与十组本仓合同保存于 `assets/contract/r5-codex-oauth.json`，审查摘要 `7a3dca76e2d6d41a39b325bcc88f432c5e3ab5c4d64a15aa579c38fae056653d`。正式 Profile 为 `claude.openai_oauth` / `codex.openai_oauth`；既有 Gemini 兼容入口不等于新增 Bundle Surface 或共享其他身份权限。

WS stale/wrong-ID/duplicate interrupt、迟到/缺失 ACK、上一连接身份、孤立工具输出及 HTTP/WS 提交后断流均有既有负例，复用后不再新增同名测试。发现部分 refresh 响应夹具原本仅用 Claude，journal 重启夹具原本仅用 Gemini；已在两项现有测试加入明确 Codex 参数，并核对 outcome_unknown/immediate_relogin、零 endpoint fallback、加密落盘、旋转 token 字节和同 provider/auth generation。此项覆盖的是 post-validation 本地提交恢复，不宣称 JWT 或真实账号接受性。

状态 writer 的本类变化仅是现有测试参数，仍由域方法安排账号写入；生产 driver、refresh/journal 实现、WS控制、模型和 fallback 策略没有差分。不吸收 SIWC、跨 workspace/credential 重试或私有 commentary 签名，不把终态当 ACK，不延长原有 30 秒 ACK 期限或释放后仍借用旧 owner。

首次扩展两个 Provider 参数后的 refresh 过滤器为 185/185；后续 review 补齐 journal 的反向边界：相同与已被新凭据取代两种重启情形均按 Gemini/Codex 复用现有测试，旧 journal 不得覆盖更晚的 token generation。冻结前的测试锚点预检还纠正了一个误写的既有 interrupt 测试名称；未把该预检失败当生产 wire 缺陷。

最终冻结输入为隔离 scope `0a6beab` 加本轮差分的 457 项 Rust/contract 文件，摘要 `01c3ebd365e1d1e0e19f42831bed767e6561206b750df2aff07943ea68e71c4f`；fixture 摘要 `7a3dca76e2d6d41a39b325bcc88f432c5e3ab5c4d64a15aa579c38fae056653d`。journal 先通过 Gemini/Codex × 正常/新凭据取代四种内部情形；同一保存的测试二进制（SHA-256 `daf585e7527f22e16d2aac20798c35ce4af4e2905a388e5a5dc687bae06c0e55`）上 Codex 过滤器 516 passed / 1 ignored、previous_response 21/21、refresh 185/185，十组证据锚点全部实际通过。过滤器之间有重叠，不将其相加为独立测试总数；忽略项是可选 Linux loopback 性能测量，并非真实账号测试。

完整 Node 后端审计 2148/2148、严格全目标 Clippy、fmt/全部 include rustfmt、Phase 0、coverage、静态 UI matrix 和 docs index 均通过。隔离 worktree 的 `.git` 是文件，构建脚本监视的 `.git/HEAD`/`.git/index` 不存在，Cargo 复跑会再次重编译；本轮保存已通过 journal 的现有二进制，停止三个确认属于本会话私有 target 的重复构建进程，直接运行上述过滤器，未修改 build.rs 或终止其他会话进程。测试/Clippy 前后源输入摘要未变，未据此作性能收益断言。

已精确增量同步主仓并保留到 `267c9be` 的独立修改，主仓重生成 Phase 0/coverage，13 项 R5/Phase 0 Node 定向审计与静态检查通过。五个 `RUN_REAL=0` receipt 入口实际为 blocked_inputs/live_pending；无真实请求、UI 自动化、部署测试、提交或推送。上述 Rust/完整 Node/Clippy 成绩属于隔离 scope，最新主仓完整 Rust/backend、本地 smoke、离线 readiness 与整体 review 仍待所有类别收口。


### 22.12 Cursor：CU-01 双 rail 与能力边界复核（离线完成）

冻结推荐 OmniRoute `443d66996d69d7ecf887fd61158404a3cca1b192` 的七个 committed source；tree/逐文件摘要、六个正式实验 Profile 与十组既有本仓合同保存于 `assets/contract/r5-cursor.json`，审查摘要 `5580842e3f5a6b778efad9e4a1a4202a2d0e9897ca4d5de77edbc67d38228d31`。此次没有确认新的生产 wire 缺陷，仅补证据/文档，不重建 h2 或工具桥。

复用实际 loopback 覆盖 OAuth/key、四种入口的流/非流、结构化工具与显式 tool choice、图片、取消/first-output timeout、parked/resumed owner、TTL/容量淘汰、late tool result、credential/generation 和冷续接 claim 栅栏。marker-only 无 Exec/MCP 仍 501，不从文本猜可执行工具，不执行远程 builtin。max_tokens/stop/JSON 保持 prompt best-effort，hosted/background 明确拒绝；无同 rail 幂等证据，不加通用 transport/5xx replay。

TokenDelta 只提供部分输出信号，不证明完整官方计费。源码复核确认 usageEstimated=true、cacheUsageObserved=false，cache read/write 未知；emitter 测试验证 usage 输出，不能替代估算标记的源码审查或真实账单。沿用 CX-01 保存的相同 Rust/build 源测试二进制，Cursor 过滤器 372/372，十组全部测试锚点实际通过。此次增加资产后的 458 项摘要 `fd47e46d2401618873b68264af66fa1b59752b24efa90e9910f436cc47efb06b` 不冒充该二进制编译时的 457 项摘要；411 份 Rust/Cargo/build 输入逐份一致，无新 Rust 变更，未重复 Clippy。

R5/Phase 0 Node 定向 14/14、coverage、Phase 0、静态 UI matrix、docs index、Cursor reference-delta 及 diff 检查通过。首个 receipt 检查因临时 Python 子进程 PATH 不含 Node 而未启动；以当前 Node 路径重跑，两条 RUN_REAL=0 入口实际 blocked_inputs/live_pending，无真实请求。证据按 baseline 精确增量同步主仓并重生成 coverage；隔离二进制成绩不代表最新主仓完整集成。下一类 Grok，其他类别与最终全量集成/review 仍待完成，无 UI 自动化、部署测试、提交或推送。


### 22.13 Grok：GR-01 语义输出与媒体独立复核（离线完成）

冻结 grok2api `e2fd7ab481a30a1965bb61395d437154cf247c92` 的 CLI definition/fallback/video 与 sub2api `ab99d56e9626e6cd731592dae8553c9758a0efa2` 的 idle/helper 测试；tree/五份逐文件摘要和十组本仓合同见 `assets/contract/r5-grok.json`，审查摘要 `581f94554b1cb022c677d4c3d6bcd2c6475a25ff7010146c7d3e24661230756f`。sub2api 此 helper 实际按缺 upstream data 判 idle，设置 SafeToFailoverAfterWrite 并允许一次同账号 replay；其行为是本仓不采纳的反例，不能当相同 semantic deadline 或厂商幂等证据。

既有 Grok 299 项回归先通过。首语义 deadline 的 lifecycle-only 回归原来只绑定 Codex，现复用同一用例加入 Grok；新分片 loopback 用例让长 reasoning、重复文本与延迟 body demand 共存，核对字节原样、单次提交和最后 owner release。没有发现新的生产 wire 缺陷，Rust 差分均在 cfg(test) include/测试。既有四入口流/非流、quality/失败尾帧、HTTP/WS 取消及独立媒体权限、任务 identity generation、取消、预算与401单次恢复继续复用；延迟 body poll 不证明 socket 写入、远端消费或吞吐性能。

最终同一保存测试二进制 `cce73e31fae8243baaf601f7474ed6dba5cf2f4c24208b5ba9fbf079103bf06c` 上 Grok 300/300，扩展后的共享 deadline 用例1/1（内含Codex/Grok两种绑定），十组全部锚点实际通过。完整后端 Node2150/2150，严格全目标Clippy、fmt/全部include、Phase0、coverage、静态UI matrix、docs index/reference-delta/diff通过。460项Rust/contract/build输入摘要 `f553ac68e04c86379bd39eba1652343ee82d881ce7cefb48ca743ccea08e346b` 在测试/Clippy前后不变，本轮没有失败的可执行Rust轮次。writer审查确认只改测试，通过既有state域方法安装合成绑定，无新持久化写入口。

九个代码/证据文件已按baseline精确增量同步主仓，1074个无关文件不变；主仓重生成Phase0/coverage，15项R5/Phase0 Node和静态合同检查通过。inference/media/remote_compaction三条RUN_REAL=0入口实际blocked_inputs/live_pending，不以聊天成功代替媒体或remote_compaction，不借Web SSO。隔离scope成绩不代表最新主仓完整集成，最终全量Rust/backend、本地smoke、离线readiness与整体review继续待做。下一类CodeBuddy/WorkBuddy，无真实请求、UI自动化、部署测试、提交、推送或子代理。


### 22.14 CodeBuddy / WorkBuddy：BD-01 产品矩阵（离线完成）

按目录推荐冻结 Hub `018d52bdddd71344665f2da1218bbefce8a9dfd5`、cli2api `36474d589a04f663127679ebb30d614690518907` 与 workbuddy-switch `22b318c1f44b335c2222e444abcc2d0f74e160f7` 的十份 committed source，产品×站点×登录平台矩阵、六个Profile及十组本仓合同见 `assets/contract/r5-buddy.json`，审查摘要 `9e1f11a63803a5a9aba0ade07ffd5f2137891c16752f8387e2cdf342ccf243df`。CodeBuddy CN/Intl保持CLI；WorkBuddy CN/Intl分别workbuddy/workbuddy-ai。推理使用已审CLI2.142.0、refresh source=plugin；参考Hub的Desktop/VSCode/CLI可切换、CN source=workbuddy不构成改本仓身份的证据。

既有Buddy过滤器244/244，全部十组测试锚点实际通过；覆盖精确catalog默认reasoning、原生namespaced工具/图片/多轮、单账号轮换journal、站点/代次拒绝、paid/free与官方用量连续扫描、quota/auth错误和取消/预算。不再重复实现已有额度或签到。Hub的正常截断EOF补stop、工具截断过滤、WAF/系统提示清洗、跨身份恢复、uTLS和新原生媒体均不采纳。本类没有新生产wire缺口，Rust保持不变。

复用GR-01保存二进制且412份Rust/Cargo/build输入逐份一致，未因元数据重复Clippy。新增资产后的461项摘要 `277d6680f501044e5c21e125d96c8475dc56692c01c59facd2890590632b15d5` 是当前证据快照，不能冒充旧二进制编译时资产摘要。R5/Phase0 Node16/16、coverage/Phase0/静态UI/docs/reference-delta/diff通过；四个product×site的RUN_REAL=0 receipt入口实际blocked_inputs/live_pending，无真实调用。

九个元数据/文档文件按baseline精确增量同步主仓并重生成coverage，保留其他会话内容；主仓定向Node与静态合同通过。隔离244项成绩不代表最新主仓完整集成，真实原生登录与CLI推理联合接受性仍分四组待验。下一类Trae，CORE-01计时与最终全量集成/review仍待做；无UI自动化、部署测试、提交、推送或子代理。


### 22.15 Trae：TR-01 三 rail 协议证据（离线完成，计时归公共切片）

按Trae/AGENTS推荐冻结Hub `5ed619f314f75e3016392370d1b766467a5e92c1` 三份committed source；九个Profile、CN SOLO/CN raw/Intl raw的独立身份/能力和十组本仓合同见 `assets/contract/r5-trae.json`，审查摘要 `e49e8d1774c5d8430643db52386b928d3fc12cc9aa560898db8f25fb9a4ea9b9`。复用三rail四入口流/非流及两轮工具、reasoning/cache usage、raw图片/SOLO明确拒绝、唯一done+EOF、队列/idle/取消预算和postcommit不重放；现有官网callback/PKCE/state/固定兑换/签发client与设备key归属也有专门负例，不重复实施或倒退为参考旧登录。

本类未确认新生产wire缺口，Rust不变；不采纳参考SOLO缓冲、raw文本工具默认开启、EOF补stop或传输重开。Intl发现仍明确unsupported，不借CN目录；原生与文本模拟工具能力分别标注。统一计时由CORE-01独立实现，该项尚未在本类提前标完成。真实三rail的注册/登录/刷新/权限/模型与多轮接受性分别live_pending，没有专属真实receipt结果可冒充已验。

同GR-01保存二进制，Trae56/56、十组全部锚点通过；412份Rust/Cargo/build输入逐份一致。当前新增资产后的462项摘要 `627bdcf1a2a674604c6128a5158e82e515d8eb93396f964c6f5c4e5887f4e55f` 不冒充编译时资产；无新Rust，未重复Clippy。R5/Phase0 Node17/17与coverage/Phase0/静态UI/docs/diff通过，八个证据/文档文件精确增量同步主仓后重生成coverage并通过相同定向检查。隔离56项成绩不能替代主仓最终完整集成；下一类DeepSeek，无真实请求、UI自动化、部署测试、提交或推送。


### 22.16 DeepSeek：DS-01 PoW 真实 worker 所有权（离线完成）

冻结OmniRoute `443d66996d69d7ecf887fd61158404a3cca1b192` 的Web executor/stream-format/PoW wrapper，三份逐文件摘要与十组本仓合同见 `assets/contract/r5-deepseek.json`，审查摘要 `d08a5450f0db6fa71c26bff3df1d7ea4644b9f4c7ae311a0eef83018b284c047`。只覆盖正式Profile `claude.deepseek_account`、固定chat.deepseek.com与显式导入Web bearer；过期需重导入，不增加password/Cookie/API-key/自动刷新或其他App，nonce-bound文本工具不冒称native。

原DeepSeek过滤器22/22，但资源复核确认blocking PoW缺取消/工作deadline和独立并发准入。独立最小crate直接include本仓PoW文件，在原搜索循环增加只传递而不读取控制对象的测试接线后，取消和已过期deadline两个合法答案反例都返回42，形成2通过/2失败；不是编译失败或外仓测试。修复后该实际源码6/6，包括队列容量拒绝及请求取消后真实worker仍持permit的门控回归。

每进程最多2个PoW worker，100ms有界准入等待，单次本地deadline最多10秒并受原challenge expiry+30s skew窗口约束；开始、每64hash和header前检查取消/期限。blocking closure持许可到真正退出，future取消不早释或制造新CPU队列。该界限是协作检查，不是OS抢占或硬实时承诺；hash算法、答案/序列化、默认difficulty144000与最高1000000保持。typed容量错误经client/state/forwarder为固定本地503，在completion前返回，无auth/cooldown/身份切换；既有Provider test coarse outcome沿用upstream并明确503/local-capacity，未扩公共outcome枚举。

同一新完整Server二进制 `8e6740e6ee7e46c28a79fa68d2e5d1d163f82119bac18b4c2bcf7fb212837018` 上DeepSeek27/27、十组全部锚点通过。完整Node2153/2153，严格全目标Clippy、fmt/全部include、Phase0、coverage、静态UI/docs/diff均通过。463项Rust/contract/build输入摘要 `8d2386d99b0f3a533bb682b8e0f2eccc71501590ead621a6c2fb8adda229045a` 在完整编译/测试/Clippy前后未变。writer审查确认state只加错误variant/转换，无新增存储写、锁或持久化策略；生成器重建Phase0。为控制临时磁盘，仅清理本goal旧的Codex/Grok保存二进制，原SHA、源快照与通过日志保留；后续沿用本次新二进制。

首次主仓patch预检在三处错误映射拒绝，未应用：主仓已新增独立ValueQuota分支。已针对当前函数精确加入PowCapacity并保留ValueQuota及其他会话内容，适配patch增量同步12文件、1074无关文件不变；主仓重生成Phase0/coverage，18项R5/Phase0 Node、相关fmt和静态合同通过。scope成绩不代表最新主仓全量集成。长期DeepSeek session/index/flight父预算另归CORE-02，真实token/PoW/模型/工具接受性仍live_pending；下一类静态Provider/codingPlan，最终整体集成/review待做，无真实请求、UI自动化、部署测试、提交或推送。

### 22.17 静态 Provider 与 20 codingPlan：ST-01（离线完成）

`assets/contract/r5-static-profiles.json` 冻结26 Profile（Bedrock双凭据、Nvidia/DeepSeek API各双App、20 codingPlan）、14 family和5 driver，交叉核对真实Registry及Rust runtime origin；审查摘要 `f59bf17743333f6aa0373d64d46957335c413918b656beb252231241b9416377`。冻结OmniRoute `443d66996d69d7ecf887fd61158404a3cca1b192` / tree `8d1c312f61d115767c9478416cb039750eaf113a` 的Bedrock executor/config/SigV4及DeepSeek API配置，公开AWS/Smithy schema仅为协议证据。旧codingPlan来源baseline原pin保留，不冒称重新全面审计R5最新外仓。

两个实际adapter反例先0通过/2失败：原typed Bedrock直接输出Converse JSON，缺失终态/非法usage也未拒绝。现仅在两个明确Bedrock Profile转换Converse JSON/EventStream为Claude，保留工具对象、thinking/signature/redacted history及官方usage/cache；显式thinking/top_k和stop_sequence响应字段保真，冲突拒绝。合法context-window终态保留，malformed model/tool output失败关闭。typed Claude DeepSeek API修正为 `/anthropic/v1/messages`，Codex仍 `/v1/chat/completions`，均不借Web/OAuth身份。文档纠正Volcengine/Xiaomi Codex的既有Responses路由，不改变其生产driver。

严格CRC/事件状态要求messageStop、合法metadata usage和完整EOF后才产生成功delta/usage；异常、截断和未知内容不补成功。共享客户端错误收尾仍是error后关闭message_stop，该关闭帧不是成功；新回环断言据此检查明确错误及没有成功message_delta。最终HTTP回归发现429提前返回绕过脱敏，已在保留原限流观察之后固定本类客户端错误正文，并不携带旧Content-Encoding。单帧1MiB、header4KiB、128 block、单工具参数1MiB；framing/header map/JSON、完整工具参数解析及终态编码均提前准入，含stop_sequence转义/Vec增长。normalized Bytes随最后clone/slice计费，取消释放实际source/decoder；本地503不处罚Provider健康、不auth恢复或重放。仅复用Kiro纯framing，Kiro原16MiB/strict策略和默认header边界保持。

最终同一二进制 `19acb746aac7072c15f6b87d4002f846cc2890bf6a82e815cac71f019b7e5a74` 上Bedrock17/17、26 Profile×流/非流实际RuntimePlan矩阵1/1、完整Rust library4319通过/3 ignored，31个fixture锚点全部绿；包含Kiro wire13、adapters144、provider_ops30、runtime38、stream_transforms100、forwarder592。完整后端Node2155/2155，严格all-target Clippy、fmt及全部include源rustfmt、Phase0、coverage、codingPlan、UI静态矩阵、docs与diff检查通过。468项Rust/contract/build输入摘要 `e9951438003efcc31093e78970a5010ce7b32dca2175e398d733a385754ecc9a` 在最终编译/测试/Clippy前后不变。writer复核无新增直接存储写、锁顺序或持久化策略，Phase0由生成器更新；旧候选及被停止的Clippy不作为最终成绩。

成绩来自基于 `0a6beab` 的隔离scope，不代替最新主仓完整集成。AK/SK最终签名/共享响应测试与Bearer实际本地回环分开记录，不冒称真实AWS接受；26个Profile的地区/产品/凭据rail真实回执各自live_pending，MetadataOnly账号不复制Provider私钥。主仓同步及其证据检查随后记录；下一类隐藏Web Session，再做CORE-01/CORE-02/EVID-01及最新主仓全量集成/review。无真实请求、UI自动化、部署测试、提交、推送或子代理。

主仓结果：以 `9dd822c` 为基线，适配协议文档头部和已更新的用量错误分支后，19文件增量应用成功、1072个无关文件保持不变；保留ValueQuota、保守未知用量处理及既有Anthropic缓存清洗修复。主仓独立重生成Phase0/coverage，完整后端Node2155/2155、cargo fmt与全部include源rustfmt、R5/Phase0/coverage/codingPlan/UI静态矩阵/docs/diff检查均通过；验证期间除预期生成coverage外，全部纳入同步快照的主仓输入未漂移。最新主仓完整Rust/build/本地smoke/离线readiness仍归最后整体集成，不由隔离成绩替代；ST-01离线收口，下一类WS-01，26个真实scope继续live_pending。


### 22.18 隐藏 Web Session：WS-01（离线完成）

只读冻结 OmniRoute `443d66996d69d7ecf887fd61158404a3cca1b192` 的 Cookie helper、两类 executor/Perplexity protocol 与两份 registry，共六份 committed source；tree/逐文件 SHA-256 和九组23个本仓锚点见 `assets/contract/r5-web-sessions.json`。历史双源 `web-session-source-baseline.json` 字节与原HEAD相同，未覆盖旧pin或冒称最新全审。四个正式Profile仍hidden/experimental，Registry/runtime、provider-owned加密槽、16KiB/16pairs、Perplexity .0–.15、固定origin与full scope均保留。

确认并修复一项实际源码缺陷：`xx密钥=synthetic-value` 使旧Cookie前缀的第7字节切片panic。独立probe通过include!运行本仓实际domain文件，仅stub无关ProviderKey/AppKind；新增测试先得到运行0通过/1失败，再以安全get(..7)前缀检查修复，domain10/10。完整Server二进制随后验证两种网页协议×八个UTF-8位置均正常拒绝，合法Cookie行为继续由既有回归覆盖，不借Bearer、JSON导出或裸值自动规范化。

既有回环确认四Profile的Claude/Chat/Responses流与非流文本生命周期、Grok唯一modelResponse+EOF、Perplexity COMPLETED+end_of_stream+EOF、401/403精确scope失效及新代次显式重导入、取消不重放、Set-Cookie不持久化、不共享Account和estimated Share usage。上游完整缓冲后才生成下游流；纯文本、无工具/图片/previous_response_id/background/原生跨连接续接是当前公开限制。未启用逐token输出、Cookie轮换、clearance获取、跨connection恢复或新模型权限。

最终469个Rust/contract/build输入摘要 `745f813620603d0a8da10bf744afe105e0536b46ba933c580f5ffe7825174d9b`，测试二进制SHA-256 `1f4bd9e2edb66b5aa691bcb30c2e1196c51f2aed211f64cc8317e408d5566ece`。WS25/25且全部23锚点绿，完整Rust library4320通过/0失败/3忽略；完整后端Node2156/2156、严格all-target Clippy、cargo fmt、全部include源rustfmt、Phase0生成/检查、coverage、Web Session registry、UI静态矩阵、docs和diff通过。实际状态写入继续走state域方法，本类未新增writer。

成绩来自基于 `0a6beab` 的隔离scope，不替代最新主仓完整集成；九路径增量同步与主仓生成审计另记。四个真实scope均live_pending。下一类CORE-01/CORE-02/EVID-01，再做最新主仓全量Rust/build、本地smoke、离线readiness及整体review；无真实请求、UI自动化、部署测试、提交、推送或子代理。

主仓结果：以 `9dd822c` 为基线，九路径精确增量同步成功、1083个无关路径不变；主仓独立重生成Phase0/coverage，完整后端Node2156/2156、cargo fmt与全部include源rustfmt、R5/Phase0/Web Session registry/coverage/UI静态矩阵/docs/diff检查均通过。同步快照后的纳入主仓输入仅预期生成coverage变化。本类离线收口，完整Rust集成仍留最后公共切片后；真实四scope继续live_pending，下一类公共CORE-01/CORE-02/EVID-01。


### 22.19 公共计时、资源与差分证据：CORE-01 / CORE-02 / EVID-01（离线完成）

以下保留本切片的中间失败、修正与隔离候选成绩；最终最新主仓集成成绩和剩余真实验收边界统一见§22.20。

计时旧白名单的真实运行反例缺失15类标签；生产代码扩至Registry全部28类型，两个隐藏Web driver独立标签，总计30个低基数固定值。一次request Provider/surface不变，attempt独立；补实际通用四协议、Trae三rail、DeepSeek completion/normalized输出与Web缓冲/本地count的观察。keepalive、role-only、空delta不算首语义，HTTP handoff不冒充socket成功。无既有请求预算时仅附生命周期token，让传输/响应Bytes克隆和切片延续owner；不改变准入、恢复资格/次数、deadline、cooldown或usage。DeepSeek发送/headers通过state封装的客户观察回调，不包含session/PoW准备；Trae已有鉴权恢复各自记attempt。

DeepSeek/Trae原生产cache反例为0通过/2失败，二者驻留payload/index不在进程父账本。现使用共享不可变snapshot、父预留与独立64-flight：DeepSeek256条/30分钟；Trae128条/32MiB缓存，fresh8分钟/stale24小时。超过Trae可选缓存上限时返回仍接父预算的当前结果，不发布；父或flight拒绝是503而非失效账号。网页生产scope另在发网前预留session/auth槽，最多1024 scope/session id512字节；失效标记不因容量、TTL或降低父限额消失，随显式scope代际/删除释放，无生产task写入。旧八类与Kimi/Copilot预算保留；Gemini持久Account投影、Antigravity短期API复制与其已计费内部长期cache分别审查，没有为统一而重建。

`r5-shared-core.json` 冻结85个兼容Profile、1个custom recipe、28类型/30标签的Registry投影、资源常量和35个真实测试锚点；Node另核对当前Registry与源码常量，保留所有旧类fixture及source pins。此次没有新的厂商wire采纳，`implementationCommit=null`；真实operation仍live_pending。初次完整Server编译成功；首轮新增计时8/9通过，Gemini API Key夹具错误选择single，已按合同改passthrough；网页夹具原始Bytes仍存活导致过早owner断言，已显式释放，生产owner未放宽。Bedrock/Copilot原生/Ollama三专项通过，完整Node2156/2156通过（公共新fixture加入前的基线成绩）；资源生产模块抽取22/22通过，不能代替随后最终Server及最新主仓集成。最终Rust/Clippy/Node、静态审计、主仓同步与整体review仍待完成。


公共切片首轮全量实际为4343通过/4失败/3忽略（`/tmp/cc-r5-core-lib-v1.log`）：Gemini原生count尚未进入计时观察，Claude与GeminiCLI两项旧测试仍期待无标签；Copilot旧流式工具夹具拼接出`{"city":Paris"}`，Gemini严格转换正确拒绝。已修为原生count只读观察、更新两项覆盖断言、补合法JSON引号；未放宽协议校验。资源14/14及后端Node2158/2158先行通过。另将DeepSeek既有缓存session修复划出独立attempt，retry等待覆盖修复准备，completion headers只含实际发送等待；双stream/nonstream回环扩大为每scope两次请求/三次completion，保持同账号且不新增恢复。候选编译中一次移动后路径引用已改用固定timing surface；该编译失败与主动停止的过渡构建不计通过。修正后的最终全量及主仓集成仍在执行。


修正后完整Server library4347通过/0失败/3项既有忽略；新增计时12/12、资源14/14、旧统一计时6/6及Antigravity旧断言通过。35个公共CORE锚点及本轮R5资产247个显式Rust锚点全部在同一绿色全量日志出现；未显式列Rust锚点的场景资产仍由各类现有专项及Node合同验证，不把0锚点当独立覆盖证明。完整后端Node2158/2158、smoke脚本单元13/13、格式与Phase0/coverage/docs检查通过。

该全量候选472个Rust/contract/build输入摘要`47232c7de04933c8f6590f6e5d7e5048932858e057de2119d14fe1189541032c`，测试二进制`6cf87dcea005ebf30a34dc1b64ebe63f840afce65c1814eafac310747ec34401`。随后严格Clippy只指出Bedrock夹具的显式drop锁未被检查器识别；改成词法代码块，所有断言不变。此后源码摘要`b4f2ac35011ad523fdba14a74b849b2fd3ad05fad2b3ab5eb1ce93836736edcb`，严格all-target Clippy已通过，不能把之前保存二进制冒称由此新摘要构建；最新主仓完整重编译/全量将包含该词法修正。

最新主仓已有独立ValueQuota/资源计量改动，直接patch预检拒绝四文件，未部分应用。适配保留主仓所有额度准入、实际send/status标记、未知费用处理和协议修复；DeepSeek计量方法同时接观察回调，独立静态quota审计改为核对实际`completion_observed`且继续要求发网前准入。30路径精确增量补丁预检通过，应用与主仓完整成绩另记；所有真实operation保持live_pending。

<a id="enhance-r5-final-review"></a>
### 22.20 最新主仓集成与最终 R5 review（2026-11-10）

R5全部逐类离线实施、CORE-01 / CORE-02 / EVID-01及最新主仓整体验证完成，工作树未提交。集成基线为`9dd822cdb09d4c70880333280366674ee421fe38`；此前各类已同步的改动没有重放。CORE以30路径精确增量补丁适配主仓，同时核对1065个无关路径未被覆盖。独立会话的ValueQuota、资源计量、未知费用处理、资源协商和Anthropic cache改动保留；DeepSeek每次实际completion（含既有session修复）仍先额度准入并保留sent/status标记，新观察回调不决定计费、恢复、健康或终态。

整体review复核了Registry身份与能力权威、精确账号/产品/站点/rail/代次绑定、默认模型与tools/thinking语义、合法终态及输出后不重放、父预算与最后owner、Web失效标记及并发fencing、状态写入和依赖方向。外部仓库仍只提供提交态只读证据，fixture由本仓维护。KI-02和Gemini onboarding继续保持既定研究/启用门禁；Web缓冲、工具模拟和原生续接限制没有被静默扩大。计时只观察，handoff不代表socket完成；逻辑内存估值不等于RSS，也没有未经测量的性能收益结论。

主仓静态检查发现联合Kimi/Copilot父预算测试位于clients层却引用proxy。现将同名测试`r5_kimi_and_copilot_share_one_parent_and_capacity_is_not_auth_failure`完整移至`src/state/copilot_inference_tests.rs`，保留全部断言，只在state测试层构造两类fixture；scope也做相同迁移。此前Bedrock测试的MutexGuard已改成词法代码块，断言不变。这两项测试代码修正均进入下面最新主仓重新编译的全量，不借用旧scope二进制宣称通过；依赖方向、状态写入和锁边界检查通过，未发现尚未处理的离线阻断问题。

| 验证 | 最新主仓实际结果 | 证据 |
| --- | --- | --- |
| 完整`cargo test` | 4509通过、0失败、3项既有忽略；其中library4369、API集成138、其余fixture/lease合同各1 | `/tmp/cc-r5-main-rust-final-v2.log` |
| R5显式Rust锚点 | 247/247，其中公共CORE35/35；迁移后的联合预算测试在state层通过 | 同一绿色全量日志及`/tmp/cc-r5-anchors-check.py` |
| 完整后端Node | 2158通过、0失败、0跳过 | `/tmp/cc-r5-main-node-final-v2.log` |
| `cargo check`、严格all-target Clippy、server build | 全部通过；Clippy使用`-D warnings` | `/tmp/cc-r5-main-check-final.log`、`/tmp/cc-r5-main-clippy-final.log`、`/tmp/cc-r5-main-build-final.log` |
| Rust格式及静态审计 | `cargo fmt --check`与显式src/tests/include源rustfmt通过；Phase0生成/校验、coverage、Registry、UI静态矩阵、边界/证据/额度审计通过；docs索引59文件/186链接 | `/tmp/cc-r5-main-static-final-v2.log`；完整后端Node含writer合同回归 |
| smoke脚本单元 | 13/13通过 | 同一静态日志 |
| 本地smoke | 10/10通过；独立配置、回环端口，健康/版本/静态fallback/初始化/登录/令牌/Provider/Share管理；无推理或外部上游请求，自己的server进程已清理 | `/tmp/cc-r5-main-smoke-final.log` |
| 离线readiness | 实际`decision=blocked`、`verificationState=blocked_inputs`；0失败、2警告、9个外部阻断组、1个内部阻断组 | `/tmp/cc-r5-main-readiness.json`与同名`.log` |

三项忽略分别为需真实凭据的Ollama Cloud测试、可选10万次容量探针和可选Codex性能测量，均未计入通过数。部分场景资产没有显式Rust锚点，仍依赖各类专项及Node合同验证，不把0锚点当成独立覆盖证明。旧切片的失败、停止候选、scope全量与源码/二进制差异仍按§22.19保留。

本次480个Rust/contract/build输入摘要为`57cd0e6415e3858a16aa1cee2cd5f926394422016a88cfa42913651bcfa54885`；含src/assets/tests/scripts/web-dist、docs数据与构建/仓库约定的639个集成输入摘要为`6bb7d9f888d7888ce3733c3acc1cddb0aba48af7dab3dfa06c54810ad5fe36e8`。测试、check、Clippy、build及smoke前后核对输入一致。最新主仓library测试二进制摘要为`93a20f401e332724f218f0cd3e9aecc4bfefabd7b9851e9e92875bb08223ef63`；验证汇总见`/tmp/cc-r5-main-validation.json`，最终边界review见`/tmp/cc-r5-integrated-review.md`。

readiness严格按`RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0`离线运行。外部阻断包括8项缺失真实输入（Server token、Share ID/URL、Router URL/token、Claude/Codex/Gemini Provider token）和用户禁止的deployment-not-tested；内部`local-contracts-unverified`来自脚本没有自行执行测试，不能用独立通过的测试日志改写该门禁结果。proxy桥接、Router跨仓解耦与证据脱敏检查通过。全部真实rail/operation继续`live_pending`；本轮未运行真实OAuth/推理、UI自动化、前端测试或部署测试，未提交、推送，也未使用子代理。本次完成的是已授权的离线实施与最终review，真实上线验收仍需独立输入和回执。

### 22.21 R5 提交冻结（2026-11-10）

用户在上述离线交付后明确授权`commit push`。本次提交冻结全部R5生产实现、回归测试、协议证据、生成清单与Provider文档；§22.20及更早记录中的“未提交/未推送”描述属于各自验收时点，后续提交与远端位置以Git记录为准。

提交前复核480个Rust/contract/build输入和639个集成输入仍与§22.20相同，复用同一候选的Rust4509通过/3忽略、Node2158通过、本地smoke10/10及check/build/严格Clippy成绩；后续只补充本文的提交冻结说明。真实验收继续`live_pending`，readiness继续保留实际`blocked`及原阻断原因，UI自动化、前端测试、部署测试和真实上游请求仍未执行。

<a id="enhance-r6-20261127"></a>

## 23. 成熟反代源码对比与增强计划 R6（2026-11-27，仅规划）

完整研究与可执行计划见 [成熟反代源码对比与增强计划 R6](docs/provider/proxy-comparison-plan-2026-11-27.md)。目标基线为 `11bfa2f134db1afc9e6da4626cbf6e693a82dc6a`；已按各目录 `AGENTS.md` 核对 15 个参考仓，OpenCode Zen 以 `zen-gate` 为首选，官方 OpenCode 为交叉证据。外仓全部只读，3 个脏工作树按提交态排除修改。

本轮不会重新实施 R5，也不把已有 Zen/Kiro/Codex 增强、SQLite 和启动历史恢复列为缺失。优先修复已支持字段的语义一致性，条件能力先补协议证据；所有条目当前均为 planned。

| 顺序 | 条目 | 分类与退出条件 |
| --- | --- | --- |
| 1 | R6-ZEN-01：推理别名、聚合、首语义与续写一致性 | 确认局部分支不一致；先补正式路径失败用例，再窄修复 |
| 2 | R6-TR-01：显式关闭思考的语义 | 确认关闭被处理为省略；受审编码或发送前明确拒绝 |
| 3 | R6-TR-02：SOLO 返回方言 | 推荐项目与本仓解析合同不同；先独立取证，不以 EOF 兜底成功 |
| 4 | R6-TR-03 / 04：模型组 function 与受限内联图片 | 条件能力；须通过目录/身份/权限与媒体证据门禁 |
| 5 | R6-QD-01：新版目录与 CLI wire 分开演进 | 核对 thinking/context 字段和参考冲突，保持旧 oracle 与 chat 权限 |
| 6 | R6-OBS-01 / EVID-01：参数诊断与细粒度证据 | 复用既有日志/receipt，部分真实通过不能升级整个 driver |
| 7 | R6-CORE-01 / ZEN-02：职责拆分和资源实测 | 保持既有预算/终态边界；无测量不宣称性能收益或先换 transport |

当前固定账号/产品/站点/rail、Buddy 使用目录默认推理、Gemini CLI 退役等产品政策继续保留。逐项源码位置、完整提交、关键文件摘要、依赖、验收矩阵及不采纳项均在详细计划中。

本轮只修改计划和文档索引；没有产品实施、真实上游请求、UI 自动化、部署、commit 或 push。实际文档验证成绩见本轮交付回执，不复用历史测试数量。

<a id="enhance-r6f-20261127"></a>

### 23.1 五类供应商专项深入对比 R6F（2026-11-27，仅规划）

完整补充见 [五类供应商反代深度对比与增强计划 R6F](docs/provider/proxy-provider-focus-plan-2026-11-27.md)。沿同一 Server 基线，对 Claude、OpenAI/Codex、Grok、Antigravity/Agy 和 CodeBuddy/WorkBuddy 继续追踪正式准备、发包、缓存及转换路径；八个推荐参考仓按提交态复核。

| 建议顺序 | 条目 | 静态发现与后续验证 |
| --- | --- | --- |
| 1 | R6F-GR-01：Grok 按协议路径清洗 | 全树同名字段清理会触及工具 schema/default，非法密文标记还能删除整项工具；先补正式路径保真反例 |
| 2 | R6F-OA-01：Codex Responses WS 连接缓存身份 | key 在合入客户端协商头前生成；先验证启用闲置上游 WS 留存时，相同 session 改 beta 后复用的握手一致性 |
| 3 | R6F-BD-01：Buddy 目录世代 | 现有身份/token 围栏未覆盖 prepared catalog 同 scope 替换；验证 disabled/empty 撤权后的未发送请求 |
| 4 | R6F-AG-01：Gemini→Claude 响应 ID | 缺失/空 ID 回退不唯一或为空；验证每响应唯一、同流稳定及 grounding 配对 |

以上四项为静态确认缺口，尚未运行本轮产品失败用例。其余六项条件研究为 Claude Advisor opaque 历史归属、Antigravity args-only 续帧、Buddy 分层请求身份、Grok 完整客户端身份与模型级限流、Codex 响应裁剪协商；另有一项 Codex 传输/确定性错误反例补证，共 11 项，全部 planned。证据不足的条目允许保留当前边界后关闭，不为追平参考功能数强行实施。

Claude 空白 thinking/CCH/Advisor beta、Codex interrupt/图片修复/版本同步、Grok 动态 reasoning 目录与语义 deadline、Antigravity 双 rail 签名/grounding、Buddy 默认 effort/刷新/官方用量扫描均已有实现，不重复立项。不把 CLIProxyAPI 的中间字段当厂商字段，不混用 Grok Build 与 direct-XAI、Buddy 产品/站点/客户端身份或已退役 Gemini CLI。

本次仍仅更新研究文档与入口；没有代码、契约、生成资产、真实上游、UI 自动化、部署、commit 或 push。后续实施条件、正式路径反例、依赖/风险、分操作证据矩阵和关键文件摘要见 R6F。

<a id="enhance-r6-implementation-20261127"></a>

## 24. R6 / R6F 逐类实施（2026-11-27，离线完成）

本节保留逐类推进时的阶段记录，最终状态与冻结整仓验证以 §24.10 和 [整体 review](docs/provider/proxy-implementation-review-2026-11-27.md) 为准。条件研究退出不表示相关能力已启用，真实操作仍分别取证。

执行用户新授权：每次只处理一个供应商类别，完成代码、正式路径回归及该类 review 后才进入下一类；全部类别完成后再执行整体 review。旧研究的 21 项范围完整保留，条件能力须按计划取证和验证，不以参考项目的功能声明扩大权限或伪造真实通过。真实输入不足的操作仍独立 `live_pending`，不能用本地 fixture 代替；不执行 UI 自动化、部署测试、生产进程或账号设置变更，不自行 commit/push。

实施起点为 `f1e3e0dbb77fbe3d21c4ce52d12da05771db179f`，较研究基线新增的 Router 身份/恢复修改已提交并保留；工作区原有三个计划文档及索引修改保留。所有产品代码从当前实现重新核对，不重做 R5，也不引用历史测试数作为本轮成绩。

| 顺序 | 类别 | 完整条目范围 | 当前状态 |
| --- | --- | --- | --- |
| 1 | Grok | R6F-GR-01 / 02 / 03 | local_complete：GR-01 已修复；GR-02/03 复核后保持真实门禁，未启用新 wire |
| 2 | OpenAI / Codex | R6F-OA-01 / 02 / 03 | local_complete：最终握手缓存身份、受限响应裁剪及确定性错误补证 |
| 3 | CodeBuddy / WorkBuddy | R6F-BD-01 / 02 | local_complete：目录世代/发送围栏已修复；BD-02 保留受审身份，未启用新 wire |
| 4 | Antigravity / Agy | R6F-AG-01 / 02 | local_complete：每响应关联 ID、grounding 配对与缺名调用失败围栏 |
| 5 | Claude | R6F-CL-01 | local_complete：条件研究按无独立owner证据退出，保留opaque透传 |
| 6 | OpenCode Zen | R6-ZEN-01 / 02、R6-CORE-01 的推荐首个模块拆分 | local_complete：推理一致性、显式解码模块及含负向压力结果的资源基线 |
| 7 | Trae | R6-TR-01 / 02 / 03 / 04、OBS-01 的 Trae 部分 | local_complete：关闭语义/出站诊断已修复；三项条件能力保留证据门禁 |
| 8 | Qoder | R6-QD-01、R6-OBS-01 的 Qoder 部分；Trae 部分在上一类完成 | local_complete：原生关闭/预算语义与最终参数诊断；新目录保留证据门禁 |
| 9 | 公共证据与整体 review | R6-EVID-01；21 项逐项完成审计、冻结整仓集成与最终 review | local_complete：只读操作视图、21 项完成审计、全部 Rust 目标/后端/静态及本地 HTTP 验证；真实门禁保留 |

### 24.1 Grok：R6F-GR-01 / 02 / 03（离线完成）

已在当前源码确认 GR-01 全树清洗仍存在；另发现 WS 准备使用相同递归 helper 删除业务对象中的 `background` / `stream_options`，纳入同类语义边界修复。新增正式 HTTP 四入口×流/非流和 WS 三种 envelope 的独立合成反例，先在原生产实现验证失败，再修改清洗。运行与 review 结果随后追加，当前不宣称测试通过或该类完成。

原实现实际运行两项正式路径反例，0 通过 / 2 失败：HTTP 工具声明被删成空数组，WS 同时丢 reasoning/compaction。首次测试源码有一处括号错误，修正后才得到上述可执行红灯；编译错误不冒充产品失败证据。第一候选修复后的 Grok 专项为 307 通过 / 1 失败，两项原始反例已转绿；唯一失败为新测试误将既有 `protocol_incompatible` 的 422 写成 400，已修正。Review 又追到 web-search preview alias 在前置转换丢限制，现保留该控制直到最终 Grok 边界校验；补全原生/别名/延迟声明、无出站拒绝、客户端 opaque 拒绝单次提交等用例，最终专项仍在运行。

已冻结 [R6 Grok 证据](assets/contract/r6-grok.json)，包括七类 operation 身份矩阵和提交态来源。GR-02/03 推荐维持当前受审 wire，并以 `reviewed_gated_no_wire_delta` 记录真实门禁：不因参考 Build 1.0.60 更新当前身份，也不把 Build 错误文本当作 direct-XAI 模型级权限证明。新身份/group header/模型级 cooldown 未启用，真实接受性仍待独立回执；这不是新功能已接受的声明。GR-01 的正式路径修复继续验证中，尚未进入下一类。

最终候选：Grok 过滤 library 测试 310/310，同一二进制上的转换回归 128/128、协议兼容 5/5，七组 R6 锚点全部执行通过（计数有重叠，不相加冒充独立用例）。完整后端 Node 审计 2207/2207、严格 all-target Clippy、cargo fmt、显式全 src/include rustfmt、Phase 0、coverage、Grok reference delta、静态 UI matrix、docs index 与 diff 检查通过。新代码没有 state writer 或锁序变化，测试通过现有 state 域方法布置绑定；writer inventory 与 coverage 均经脚本生成。

493 项 Rust/Cargo/build 输入摘要 `713df000d3395d80600e6e528adcacac088bc9a33e079270be9dd165d20095d2` 在测试与 Clippy 前后未变；测试二进制摘要 `51e9a9b6cbf7fde838fb7872289d14185fa32f59ed945249563d35bbbcf71afd`。日志为 `/tmp/cc-r6-grok-final.log`、`/tmp/cc-r6-grok-node.log`、`/tmp/cc-r6-grok-clippy.log`，汇总 `/tmp/cc-r6-grok-validation.json`，逐边界 review `/tmp/cc-r6-grok-review.md`。本类离线修复/review 收口，未宣称最新全仓 Rust 集成、真实厂商接受、部署或性能收益；无 UI 自动化、部署测试、真实调用、提交或推送。下一类 OpenAI/Codex。

### 24.2 OpenAI / Codex：R6F-OA-01 / 02 / 03（离线完成）

从当前主仓重新核对 Codex Responses 专用闲置上游 WebSocket 缓存。这里的“连接池”只指 `ResponsesWebSocketPool`，与账号池无关；缓存关闭或未命中时不触发这次旧握手复用。

正式入口两项反例已经在未修复产品逻辑上确认失败（`/tmp/cc-r6-codex-red2.log`）：同一 session 从 feature-a 改成 feature-b，第二次实际上游握手仍为 feature-a；带已返回 response ID 改协商仍提交了新生成。首轮尝试的一个正文形状断言属于 fixture 错误，已修正并重新取得上述产品红灯，未把编译失败或 fixture 失败计作缺陷证明。

OA-01 将目标重建/401 与正式入口统一到最终握手边界，包括代理固定 WS beta；连接 key 显式隔离 Share/已认证用户和协商，大小写/顺序及重复头按实际 HeaderMap 的最后值归一化，逐轮诊断不碎片化复用。固定 32 项 ID 摘要只保护仍缓存的已知协商冲突，不引入远程续接或历史重放；摘要位于现有 socket owner，活动/缓存期间均计入父内存。保留 Grok 原有客户端头透传、全部 interrupt/活性/提交边界及缓存容量/TTL。

OA-02 仅 managed Responses 接入 tools / usage.attribution 的受限裁剪，拒绝宽 usage、未知项、超限和账号注入；空/省略不残留，HTTP/WS/同账号 401/WS→HTTP 保持规范值。正式工具生成与根 token 用量在流/非流及 WS 都保留。模型/search 与普通 OpenAI-compatible Provider 不接入该头。OA-03 的 JSON/SSE/WS/fallback 坏图错误 + overload 诊断组合均验证单次生成、不误恢复；既有行为通过，不声称新增坏图分类器或修复了一个未证明的旧重放 bug。

最后同一二进制验证：Codex 过滤器 **565 passed / 0 failed / 1 ignored**（包含本轮 12 项回归；忽略项为可选性能测量），共享路径 Grok **310/310**；过滤器有交叠，不相加。Node 20.20.2 后端审计 **2207/2207**、严格 all-target Clippy、cargo fmt、显式全部 src/include rustfmt、Phase 0/覆盖/UI 静态矩阵/文档索引与 Codex reference-delta 检查通过。495 项 Rust/Cargo/build 输入摘要 `b1a160fd0e37d7b8b43a7d63fc6c1da2eec91ad11ec4dfc9603fbc07144b71fc` 在验证后复核不变；测试二进制 SHA-256 `ee860c55be10ab0e7ccb7bfbebbfc5fe70c25522429b1bd03e9984fa7ea791b4`。证据为 `assets/contract/r6-codex-oauth.json`，日志 `/tmp/cc-r6-codex-final.log`、`/tmp/cc-r6-codex-shared-grok.log`、`/tmp/cc-r6-codex-node-final.log`、`/tmp/cc-r6-codex-clippy.log`，review `/tmp/cc-r6-codex-review.md`。本类 review 未发现未收口的本地问题。

夹具迭代失败（含账号写后丢失测试 endpoint 导致的默认地址连接超时）均已排除，最终正式入口强制核对回环 URL。所有真实 operation 仍 live_pending；未进行真实账号、UI 自动化或部署验收，未提交/推送。本类完成后下一类为 Buddy；其他 R6/R6F 条目、全仓集成和整体 review 仍未完成。


### 24.3 CodeBuddy / WorkBuddy：R6F-BD-01 / 02（离线完成）

BD-01 三项生产 facade 准备 → 同 scope 替换 → 正式 native send 反例在旧产品逻辑上均失败：空目录、工具撤权、默认推理改变各仍发送 1 POST（`/tmp/cc-r6-buddy-red1.log`，0/3）。修复后双产品×双站点×三 App 均为零旧生成；重新准备的当前默认值仍可正常发送。本轮 native-send 用例不冒充完整 Router ingress 验证。

目录世代与可选 payload cache 分离：复用有界 flight 及父内存 owner；prepared 快照带精确 scope 的世代 lease，权限变化/明确 invalidate 原子换代，空/禁用结果即使拒绝缓存也撤销旧授权。相同内容且旧快照仍存续时保留世代，Weak 只作比较，不多存一份目录正文；旧快照 TTL 不因刷新延长。缓存淘汰不撤权、不丢活跃快照的后续撤权通道，cache-only lease 可让出既有 128 项容量。新鲜准入检查原 8 分钟 TTL，transient-only stale 保持原最多 24 小时语义；失败管理刷新不凭空制造撤权事实。TTL 本身不撤销已准入响应，权威换代则沿既有 currentness/失败/已观察 usage 结算结束，不补成功、不重发。

state 域方法在身份复核前后检查 lease；正式发送在 HTTP client 准备后、原 Sent 标记前再次检查准入，不持 cache/state 锁等待网络。state 仅增加只读围栏，无存储 writer 绕过；Provider writer 清单通过生成脚本更新并检查。始终使用绑定目录默认推理，未新增账号/站点 fallback 或正文改写。

BD-02 复核后为 reviewed_gated_no_wire_delta：Hub `99fa0f5` 默认 CLI 2.168.2，logical-turn/root 同值；cli2api `ccd4744` CLI 2.176.0，conversation-request=session 且不发 root。缺同版本/产品/站点的独立证据消除冲突，保留已受审 2.142.0；不因 session 头稳定就声称历史存储或缓存/延迟收益。

最终同一二进制 Buddy **260/260**，含本轮 **6 项**；Node 20.20.2 后端审计 **2207/2207**、严格 all-target Clippy、cargo fmt、全部 src/include rustfmt、Phase 0/覆盖/UI 静态矩阵/文档索引与 Buddy reference-delta 均通过。496 项 Rust/Cargo/build 输入摘要 `add970b9db1e73689ea9b241d5a20b796658fbcf5c0bbf6fe60a16d0f180e313` 在验证后复核不变，binary SHA-256 `02436786bcb6f7a6661783def60476f61b96b7a185c11c8ae55683d61999cf6b`。证据 `assets/contract/r6-buddy.json`，日志 `/tmp/cc-r6-buddy-all1.log`、`/tmp/cc-r6-buddy-node.log`、`/tmp/cc-r6-buddy-clippy.log`，review `/tmp/cc-r6-buddy-review.md`。本类 review 未发现未收口本地问题，所有真实联合接受性仍 live_pending；未做 UI 自动化、部署或真实账号验收，未提交/推送。下一类为 Antigravity/Agy；全仓集成、整体 review 和其余 R6/R6F 项仍未完成。


### 24.4 Antigravity / Agy：R6F-AG-01 / 02（离线完成）

AG-01/02 三个正式 adapter/StreamEventTransformer 反例先在旧逻辑运行0/3：缺失ID的响应共用gemini，缺名参数续帧额外产生name=tool。首轮夹具缺trait import的编译错误不计产品红灯。现用已有rand/hex生成128位本地响应关联ID，合法camel/snake原字节保留；早期元数据可提供ID，流开始后身份固定。每次grounding use/result共用一个新ID，不改变上游函数ID或签名权限。

未知无名调用失败，已知未输出的显式ID可继承既定名称；错类型/同ID改名错误锁存，finish不能补出工具。合法名称tool、零参数、分片和签名保留。最终review补普通文本functionCall:null与终态后迟到args两个边界。没有slot/最近工具猜测、正文清洗、删历史或重放。

最终同一候选Gemini190、Antigravity166、Agy14、stream transforms103、transforms128通过（过滤器重叠，不累加），包含9项R6。后端Node2207/2207、严格all-target Clippy、cargo fmt、全部src/include rustfmt与相关静态合同通过。一次直接运行Agy未设置统一大栈环境而stack overflow，排除后重跑14/14；旧review前成绩不冒充最终版本。498项Rust/Cargo/build输入摘要`8a57679f01c001931df2d4c4d71ba3160f59cee28404fbe2356187969f9be5bc`、binary`d8514f17df8486637fc8a09a637fd63728957cb0c554e8895e4f0488a82055bf`，该观察快照在最终专项执行期间未变；首次freeze后同仓另有五份API/state文件并发变化，Provider源码无变化，不把此观察摘要冒充全仓精确编译证明，最终集成须独立冻结重建。

资产assets/contract/r6-antigravity.json；日志/tmp/cc-r6-ag-final-*.log、/tmp/cc-r6-ag-clippy-final.log；汇总/tmp/cc-r6-ag-validation.json，review/tmp/cc-r6-ag-review.md。无state writer变化，本类无未收口本地问题。两真实rail保持live_pending；无UI自动化、部署、真实账号验收、提交或推送。下一类Claude，其他类别及最终全仓集成/整体review仍待完成。


### 24.5 Claude：R6F-CL-01（离线研究完成，无新wire）

按Claude/AGENTS推荐复核CLIProxyAPI 47f18e4d已提交executor及Advisor helper。参考限制精确server-tool层级，unknown首次不删，JSON接受或SSE message_start后登记，已知foreign才删除；普通client tool名advisor不等于server Advisor。缺独立厂商请求/响应/续轮证据证明密文owner规则，按原计划明确退出条件关闭研究，reviewed_gated_no_wire_delta；保留当前透传，不新增猜测owner的cache或静默删历史。

资产assets/contract/r6-claude.json冻结完整来源并区分accepted_same_owner/known_foreign/unknown三状态。候选已知foreign应发网前可恢复冲突，unknown保留；必要时只记完整scope下ID摘要，不存密文、不以token刷新判换owner，CountTokens不登记推理归属。候选检测器未启用。既有Thread元数据隔离不能冒称保护客户端所有opaque块；六类真实operation分别live_pending。

现有Claude过滤器370/370，六组精确beta、CountTokens、业务opaque及Thread锚点均绿；/tmp/cc-r6-claude-existing.log。无Rust改动，不因研究元数据重复编译/Clippy，不把该过滤器冒充Advisorowner专项或真实通过。相关生成覆盖/Phase0/静态UI/docs/reference审计通过；review未发现本地需继续实施的已证实缺口。无UI自动化、部署、真实账号操作、提交或推送。下一类OpenCode Zen及其推荐模块拆分/资源测量；全仓集成与整体review仍待完成。


### 24.6 OpenCode Zen：ZEN-01 / ZEN-02 / CORE-01（离线完成）

四个正式forwarder反例先0/4：reasoning_text聚合丢失、终态后数据被接受、checkpoint未续写、首语义504；同red快照跳过R6后已有Zen94/94。现共享三别名选择器按既有content/text/reasoning优先级取非空白，空白独立片段保留，单帧只取一次，跨帧累计；精确delta规范不遍历工具JSON。新增工具opaque回归后正式5/5覆盖三个入口×流/非流、空/空白前缀、重复/冲突别名、跨帧空格、正文/工具、续写与deadline。非Zen完整Chat的原summary兼容不扩张。

CORE-01只把缓冲解码生命周期移到真正Rust模块，初次/续写均调用；对规范名称/引用路径/空白后的函数主体做相等核对，payload/header、budget/usage、terminal/取消/retained owner继续由既有corpus验证。未新建trait层、state writer或性能承诺。

仓内资源runner实际运行正常/独立cgroup high384MiB两轮，hardmax4GiB。正常12阶段完成；压力轮128MiB传输正文30秒typed504，原probe exit101且probePassed=false保留，high计数增加、OOM/max0。自然清理后无存活进程，不需要强制kill，两组临时cgroup均删除。数据/方法见assets/contract/r6-zen-resources.json；宿主含loopback fixture、共享页RSS和采样/无TLS限制明确，传输cap不冒充API最大准入。保留每请求Bun/default4；不新增RSS猜测准入或进程池。

最终Zen99/99（默认3项忽略），同binary转换103/103、128/128、timing11/11，原Bun专项显式2/2、正常资源probe显式1/1；过滤器重叠不累加。严格all-target Clippy、cargo fmt及全部src/include格式通过；runner语法和七个分类负控通过。主合同assets/contract/r6-opencode-zen.json；/tmp/cc-r6-zen-all-final.log、/tmp/cc-r6-zen-clippy-final.log及/tmp/cc-r6-zen-resources-final/results.json。binary `9a0f56407bfeb74b530be66373cce4d0e4f9032f1c71d6535927a7a6963fdb21`，编译前503项Rust摘要`c2743ad3420b28879a2896f449d2f378bebca2167dfe2c2462ef8f56fbd0c6aa`；Provider源码无漂移，API/state并发变更单列，最终整仓需独立冻结重建。首候选受并发API测试私有方法错误阻断，green2/3主动停止补断言，均不计通过。

研究/资源资产、覆盖/Phase0/静态UI/docs与diff检查通过；Phase0六项测试通过。完整后端Node审计留EVID-01最终主仓阶段，不借上类数量冒充本类新成绩。本类review无未解释正常路径失败，负向高压容量边界明确保留；真实操作仍live_pending。无UI自动化、部署测试、真实账号、提交或推送。下一类Trae，再Qoder/OBS/EVID及整体验证review。


### 24.7 Trae：TR-01 / 02 / 03 / 04 与 OBS-01（离线完成）

显式关闭和诊断两项正式路径反例在旧逻辑0/2；现三rail、四入口、流/非流对关闭零生成，不再把删除字段称作关闭。省略保持上游默认，开启/档位沿用既有映射；错误文档说明可省略控制接受默认。requested来自归一化控制，effective取最终prepared顶层SOLO/raw parameters，逐次恢复前清空；不把prepared当sent，不扩展Router字段或授权条件。原多轮工具fixture最后一轮改为省略思考，关闭反例由独立用例保留。

按Trae/AGENTS只读复核干净Hub f7b7578四份提交对象。推荐行式样本为mock，不是厂商独立录制；正式入口重放明确502且仅一次生成。TR-02缺同端点/function/client证据，TR-03缺绑定目录→function权限关系，TR-04依赖前两项及图片理解证据，均reviewed_gated_no_wire_delta；保持固定function、未知组零生成与SOLO图片拒绝，raw图片不变。此为原计划允许的研究退出，不宣称新能力已实施/真实通过。

最终Trae69/69，含六项R6和既有登录/刷新、四入口多轮工具、终态/计量/资源owner回归。严格all-target Clippy、cargo fmt、全部src/include rustfmt通过。504项Rust/Cargo/build输入摘要`89c4bf02f07e84399b93900f4388b802bd6a7798366b2e622dca4adb6c34d726`，binary`5434236495290332b09fbd5c046fef3aaa46773705f73dd710a6c607c1e3af19`，最终专项后源码集合与内容复核未变；green1候选失败与green2编译中断不计通过。资产assets/contract/r6-trae.json，日志/tmp/cc-r6-trae-green3.log、/tmp/cc-r6-trae-clippy-final.log；review/tmp/cc-r6-trae-review.md。本类无未收口本地问题，完整Node/整仓集成留最终EVID阶段；真实三rail均live_pending。无UI自动化、部署测试、真实账号、提交或推送。下一类Qoder/OBS，再EVID与整体review。


### 24.8 Qoder：QD-01 与 OBS-01（离线完成）

按目录首选复核Hub2b0981c9与cli2api ccd4744提交对象，嵌套目录和context字段与官方CLI1.1.32旧oracle存在证据冲突，QD-01保留reviewed_gated_no_wire_delta；不改chat优先/deny、app-only discovery、权限、旧high→max或context位置。

正式red3为1通过/4失败：Claude disabled实际开启、精确budget仍生成、失败准备和同账号恢复漏requested。red1是测试类型错误，red2是fixture未配置Provider固定模型而提前被auto权限拦截，均不算产品红灯。源控制在通用桥前规范：已审关闭发原none，坏类型/未知/冲突/精确budget在目录与生成前拒绝；Gemini动态-1原本通过，仅保留回归。review追加未知模型关闭围栏，新thinking_config不能授权关闭，省略控制仍可生成文本。

requested取规范控制，effective只读最终model_config；开关无档位与未知目录字符串不造值，声明默认与实际已发包/执行分开，恢复前清空effective。复用现有日志/Router字段，无新增授权、恢复、账号切换或state writer。

最终 Qoder **193/193**，含六项新正式路径回归；三份既有 Node oracle/目录/能力 mutation 套件 **16/16**，严格 all-target Clippy、cargo fmt、全部 src/include rustfmt 和四项 Qoder 静态门禁通过。505 项 Rust/Cargo/build 输入摘要 `451724fdee7fbd199b77d7bf05e1f2b4098ea3a8139e9a955fc0366572cb3d9c`，测试 binary `9ac6044e384a5ab158320ad16bb02e53f95443b05cdd7c3078ade607fb8a52be`，验证后集合/内容复核未变。首候选 192 是补未知模型关闭围栏前的历史成绩，不混充最终版本；早期夹具失败均排除。完整 Node/整仓集成及整体 review 仍归最终公共阶段。三条真实 rail 保持 live_pending；无 UI 自动化、部署测试、真实账号操作、提交或推送。

证据 assets/contract/r6-qoder.json；日志 /tmp/cc-r6-qoder-green2.log、/tmp/cc-r6-qoder-clippy-final.log、/tmp/cc-r6-qoder-node-contracts.log；逐项 review /tmp/cc-r6-qoder-review.md。本类无未收口本地问题。下一步 EVID-01 的操作级视图、21 项完成审计、当前主仓集成与整体 review；不得把八类 local_complete 当作全目标完成。

### 24.9 公共证据 EVID-01（离线完成）

扩展现有 conformance JSON 与同一审计入口，新增可选 operationEvidence，只读、不授予能力、不提升粗门禁。14条初始记录为9历史/5 fixture/live0；历史Zen管理矩阵与CLI聚合观察按实际能证明的scope拆开，缺失模型/客户端/源/绑定字段保留null。fixture引用实际通过的class资产/case/SHA，明确记录预期拒绝、截断、重复终态和未读取消；Trae资产仅补录已实际执行的既有终态case，不新增测试或改旧成绩。

完整scope查询包含Profile/driver revision、model/rail/transport/stream/client和源/二进制/绑定身份；公共receipt摘要逐项匹配既有脚本/合同版本与完整scope、日期、请求数、结果。真实私有验证继续由原harness负责，索引不读取私有文件、不运行harness、参考checkout或账号。合成receipt只验证索引可表达性，从未写入live条目；全部粗门禁保持原状。

九项独立性质测试通过，日志/tmp/cc-r6-evid-unit-final.log；包括省略兼容、历史/fixture不升真、跨版本/scope拒绝、错误结果/次数、schema/harness、来源/隐私/路径边界。早期shape fixture的operation与App选错均排除。这些性质也纳入最终后端审计；整体结果见 §24.10。未做UI自动化、部署、真实账号验收或自行commit/push。

### 24.10 21 项整体 review 与冻结源回执（离线完成）

R6 十项与 R6F 十一项均逐条对应实施/研究资产和 review 表，编号无遗漏；OBS 同时覆盖 Trae/Qoder。八项条件研究按原计划退出，继续保留受审身份、方言、权限和 opaque 边界，不宣称新 wire 或真实能力已开放。完整逐项结论见 [整体 review](docs/provider/proxy-implementation-review-2026-11-27.md)。

在完整隔离工作区验证 1225 个输入文件，源摘要 `c849d724464d44af770f40154bcf41eab4e526137555183b99e82069af034083`，基于 `73cf158f147d402abed66150dbd5ad77c49e033d`。同仓后续 Client 健康同步修改被保留，主工作区前进到 `848be22958ee1499d02ce374f571b0241b558dc3`；只有共享 state 中四个非 R6 健康/同步方法及对应生成清单与快照不同，R6 实现和 Buddy 围栏一致。该回执不扩大到其后修改。

Rust 按目标合计 **4870 通过 / 0 失败 / 6 忽略**：library 4727、API 140、Cursor fixture 1、lease payload 1、主程序 1、doc-tests 0。后端 Node **2216/2216**，smoke 脚本单测 **13/13**；cargo fmt、全部 src/include 格式、offline check/build、严格 all-target Clippy 和其余后端/静态门禁通过。三处已有 setup/心跳测试按现有异步控制面时序维护，保留原核心断言；未改这些模块的生产逻辑。library 实际执行 SHA 为 `04f66b5ae885c515ab09397fecf7b42d8709e20e21025f4ac768988d0db06788`。

共享构建目录被清理后，原 Cargo 命令在 library 成功后因缺少后续测试文件退出；剩余目标在独立缓存用相同源补齐，并分别记录 debug-info 2/0 的配置，未将原整段命令伪记为通过。隔离 worktree 的 Git 监听使 `cargo run` 重编译约 30 秒，最终 HTTP smoke 在仓外副本仅替换为预构建二进制启动，其余原 API 步骤不变；health、初始化、登录、Provider/Share 创建通过，临时配置和匹配进程均清理。具体方法、原失败尝试及构建限制在整体 review 中保留。

离线 readiness 实际为 `blocked_inputs`、本地失败 0；内嵌测试未运行、真实输入缺失与部署未执行仍独立记录。14 条操作视图仍是 9 历史 / 5 fixture / 0 live；Zen 压力 typed 504 / probe exit 101 仍是负向容量结果。最终汇总 `/tmp/cc-r6-final-validation.json`、逐项审计 `/tmp/cc-r6-final-requirement-audit-v9.json`。本轮离线实施与 review 完成，未进行 UI 自动化、部署测试或真实账号验收，未自行提交/推送。

<a id="enhance-r7-all-20261127"></a>

## 25. 全订阅账号与 Provider 源码对比及增强计划 R7（2026-11-27，仅规划）

### 25.1 结论与本轮边界

本轮以 **R6/R6F 完成后的当前工作树**重新逐类核对，不沿用 R5/R6 研究时点的缺口清单。已覆盖 requirements 的 **29 个 ProviderType / 61 个 App Surface**、账号中心登记的全部 **23 类账号**，并补充检查 OpenCode Zen、20 个 coding-plan Profile、4 个隐藏 Web Session Profile。这里的“覆盖”指完成源码比较，不表示这些组合都已真实调用通过。

最值得优先增强的是以下五处当前源码差异；均为静态代码结论，**本轮没有运行产品失败用例，也没有实施修复**：

| 优先级 / 编号 | 薄弱点 | 直接影响 | 判断 |
| --- | --- | --- | --- |
| P1 / R7-KI-01 | Kiro CLI / Amazon Q 的 `origin` 转换递归进入整个请求树 | 工具历史里的业务字段 `{"origin":"AI_EDITOR"}` 会被改成 `KIRO_CLI` / `CLI` | `confirmed_static_gap`；推荐 kiro.rs 也有相似广域字符串替换，不能照搬 |
| P1 / R7-KM-01 | Kimi 在转换后按优先级读取推理控制，缺少源请求冲突/类型检查 | Claude 的显式关闭可被另一 effort 字段覆盖；非字符串 effort 可被忽略；精确 budget 被离散化 | 前两项为 `confirmed_static_gap`；budget 是需明确兼容语义的设计差异 |
| P1 / R7-TR-01 | Trae 的 prepared runtime 只校验 Provider/账号/凭据代次 | 同 scope 的目录替换、撤权、失效不会使已准备请求失效 | `confirmed_static_gap`；范围限目录授予能力的 CN rail |
| P1 / R7-AQ-01 | Amazon Q 目录缓存未接入数量淘汰、常驻父预算和按 key 合并发现 | 多 Provider revision / token generation 可累积旧目录；冷缓存并发会重复分页请求 | `confirmed_structural_gap`；单响应/页数/模型数已有上限，不能说完全无界 |
| P2 / R7-WEB-01 | 隐藏 Web Session 分支没有接收现有 `RequestMemoryBudget` | 请求翻译、整段响应、解析结果及下游编码副本未计入该请求的生命周期预算 | `confirmed_structural_gap`；已有正文 cap 和 scope 常驻计费仍然有效 |

另有两项横向工作：**R7-DOC-01** 修正类型级旧说明与 typed Profile 真值的偏差；**R7-EVID-01** 沿现有操作证据视图补足各账号/rail 的验收记录。条件研究包括 Kimi 原生 Responses、DeepSeek API/Ollama 的可用端点、Gemini Interactions、Kimi `.ai` 地域身份及隐藏 Web 的真正增量流式；它们不与已确认缺陷混排，也不默认扩大产品范围。

本节为本次完整交付，§21–24 保留历史。R6 的 Grok 业务树清洗、Codex 最终握手缓存身份、Buddy 目录世代、Gemini 响应 ID/未知工具续帧、Zen 推理/decoder/资源实测、Trae/Qoder 显式关闭和诊断、操作证据视图等已完成项，均不重新立项。R6 历史测试成绩不作为本轮执行成绩。

### 25.2 基线、方法与参考仓快照

研究起点为 `2026-11-27T14:06:08Z`。Server HEAD 为 `848be22958ee1499d02ce374f571b0241b558dc3`；工作树包含此前 R6 的已修改及未跟踪实现。本轮读取的是这些**实际文件**，不能仅用 HEAD 代表代码状态。开始时计划文档 5231 行，SHA-256 为 `2b7c7d7640559b5094ceb718044276125b93af6de0617889a9a8c438fedef6e9`。

基线中 `src/**` 加 `Cargo.toml`、`Cargo.lock`、`build.rs` 共 **512 个文件**。以相对路径为 key、文件 SHA-256 为 value，执行 Python `json.dumps(mapping, sort_keys=True)` 后对 UTF-8 结果计算 SHA-256，得到 `be5c976516e8a4013b44562c59ed31cd9682bf8a1997568710101f0a9de5d121`。这只是研究输入标识，不是构建/测试回执。

研究遵循目录 `AGENTS.md` 的首选：Antigravity→CLIProxyAPI/Antigravity-Manager；Claude→CLIProxyAPI；Codex→CLIProxyAPI/codex2api；Cursor→OmniRoute；Grok→目录内 grok2api/sub2api；Kiro→kiro.rs；Qoder→qoder2api-hub；Buddy→workbuddy2api-hub、cli2api、workbuddy-switch；Trae→trae2api-hub；Zen→zen-gate（唯一首选，限 public/free lane）；Ollama→官方 ollama。没有独立 Gemini、GitHub Copilot、Kimi 推荐目录，故选本地 CLIProxyAPI/OmniRoute 的对应实现为**补充参考**，不虚构目录推荐。

外仓按冻结提交对象 `git show <sha>:<file>` / `git grep <sha> -- <path>` 读取；未跟踪文件及脏工作树差异不作协议事实。别名先解析实路径：Antigravity/Claude/Codex 的 CLIProxyAPI 是同一仓；Cursor/OmniRoute 是根 OmniRoute；Grok/sub2api 是根 sub2api，均只计一次。目录推荐不能代替协议正确性证明，注释中的“实测”仅代表参考项目声明。

| 参考仓（相对 `/data/projects/proxy`） | 冻结提交 | branch / 工作树 | 用途 |
| --- | --- | --- | --- |
| `CLIProxyAPI` | `47f18e4d82bd72f7d2b5ecf5ede93e4837a4625e` | main / clean | Antigravity / Claude / Codex 首选；Gemini / Copilot / Kimi 补充 |
| `Antigravity/Antigravity-Manager` | `148838519e12b2f27aec227a4e789e9bacde2f49` | main / clean | Antigravity 首选 |
| `Codex/codex2api` | `c6aecea48d43f625dd4f7d6838f3fd8b3f3d0d47` | main / clean | Codex 首选 |
| `OmniRoute` | `443d66996d69d7ecf887fd61158404a3cca1b192` | main / 21 modified / 1 untracked；仅提交态 | Cursor 首选；无专目录类型/静态 Provider 补充 |
| `Grok/grok2api` | `8535932b0783db2033657f36e2e1a84196c4e151` | main / clean | Grok 首选，Build rail |
| `Grok/sub2api` | `ab99d56e9626e6cd731592dae8553c9758a0efa2` | main / 6 modified / 0 untracked；仅提交态 | Grok 首选 |
| `Kiro/kiro.rs` | `c37fe5afe7ee3adba836abfcee9a97aba5ea54f9` | master / clean | Kiro 首选；Q 仅共享协议对照 |
| `Qoder/qoder2api-hub` | `2b0981c99166d681cdc8c9b38629c8c1b7306634` | main / clean | Qoder 首选 |
| `cli2api` | `ccd4744555060a9b78882f246263c7060d8cb6bb` | main / 0 modified / 2 untracked；仅提交态 | Qoder/Buddy 交叉协议 |
| `CodeBuddy/workbuddy2api-hub` | `99fa0f5707554d2d7520307d3e03cbf9779cd878` | main / clean | Buddy 首选 |
| `CodeBuddy/workbuddy-switch` | `22b318c1f44b335c2222e444abcc2d0f74e160f7` | main / clean | Buddy 身份/控制面首选 |
| `CodeBuddy/codebuddy2openai` | `8804ad6a774be236c32647a08980866557d9b3dd` | main / clean | Buddy 补充 Chat 入口 |
| `Trae/trae2api-hub` | `f7b75787680c7aded6b277aee05ddfc7fbac4ba8` | main / clean | Trae 首选 |
| `OpenCode/zen-gate` | `58fa1b7bd98662696ff92777c3c7e4957058b111` | master / clean | Zen public/free 唯一首选 |
| `Ollama/ollama` | `b68b112bd8868d6278250d7d4bdfafa5cbf035c8` | main / clean | Ollama 官方首选 |

上表共 15 个不同源码仓，其中 codebuddy2openai 只作补充交叉核对。根目录另一个 `grok2api@7762c6231c84b8e06d10bdee57c2c35500fc97f7` 与首选 `Grok/grok2api` **不是同一仓**，不替代推荐证据。仅登记但未采用的 magpie/new-api 不计入比较结果。没有拉取更新、安装/运行参考项目或使用其测试作为本仓依赖。

逐类沿同一检查链追踪：身份/登录/刷新 → 精确模型目录和控制 → 请求规范化 → 工具声明/调用/回执及多轮历史 → 流式与聚合 → 终态/取消/恢复 → usage/额度 → 缓存和内存所有权。判断分为：静态缺口、结构缺口、条件能力、证据缺口、已有覆盖、明确不采纳。未发现新主协议缺口的类别，保留该结论，不为每行制造实现任务。

以下是关键 Server 输入的独立校验值；函数和行号均对应本轮工作树，后续实施应先重新核对。

| Server 文件 | SHA-256 |
| --- | --- |
| `assets/contract/server-provider-requirements.json` | `8faad15a126f6f3ddaf8881b606497a6acd03de90b64a7b05bdca15baa38f788` |
| `assets/contract/provider-registry.json` | `9c44761d0c10ad2d55142e7c1ecd747ee52907afc1e2072ac92126c25285d053` |
| `assets/contract/provider-conformance-evidence.json` | `43ed1fcbb2c132205f9e712ce3c42772ffe1d34aaa4f3bee4481484564c81dfc` |
| `src/domain/accounts/managers.rs` | `7613944025fcd5a60cb80050c6bad78a4ca5c77943fb06056df0bbf2d35e977b` |
| `src/proxy/kiro/endpoint.rs` | `e739bb39b64aa94a8e525e0cac53b74b92f84877a1b773f56b12802c8b176af5` |
| `src/proxy/kiro.rs` | `b0ddbddfaadce720d804195181b185b2640b382db68ff3ea02915f6e748740e6` |
| `src/proxy/kimi.rs` | `af327d13a4f09701889129afb22162c4a0ed3f73643ad90b743f25a75c29cf91` |
| `src/proxy/adapters.rs` | `fe2a780ffb0a6280a9be20abc66648848b88ebba7d2d2a2076ecd6ac5b477dab` |
| `src/clients/oauth/amazon_q_runtime.rs` | `81a92406238d7c3c7b5fc28b2549d57f9071dc8350b0f142330eacf5952536e3` |
| `src/state.rs` | `0c93676a000b8ac5a845efe7da26af904a16a7b9010001e4def16d94d0f8ee06` |
| `src/proxy/trae_runtime.rs` | `ae0aed5c082b33e5b26e37094baad8d7931e94163698501382187db4cda377f4` |
| `src/proxy/forwarder.rs` | `abd8f88382f4bbe503993cf54ae9db77149724fb634456455b1110ea2435dd81` |
| `src/proxy/web_session.rs` | `284d1430cc6bddccf45e86cf001c64ca9131f312857265bd7acbc65605c35ae2` |
| `docs/provider/coverage.md` | `33882b85460a4423d1ef47df9e3b1f7eb5c64dabe3b45fa147bb5a01a7b40890` |

### 25.3 完整账号和 App 清单

`src/domain/accounts/managers.rs::account_provider_types`（1037 行）仍登记 23 类；但当前 `account_credential_ownership`（1180 行）已把退役 Gemini CLI 归入 MetadataOnly。因此精确计数是：**17 类 ManagedAccount（16 类 NativeOAuth 管理器 + 1 类 DeepSeek import-only）+ 6 类 MetadataOnly（5 类静态凭据兼容账号 + 1 类退役 Gemini CLI）**。旧 R5 的“18+5”不能代表当前状态。Zen 虽在 ownership helper 中为 MetadataOnly，却不在这 23 类账号枚举中，也没有 OAuth 账号绑定。

App 简写：C=Claude，O=Codex（含已声明的 Responses/Chat 路由），G=Gemini。下表 App 列严格取 requirements，不根据通用 adapter 的额外转换分支扩大产品承诺。ProviderType、Profile、driver、认证方式和真实验收是不同维度。

| ProviderType（全部 29 类） | 当前凭据归属 / 账号性质 | 已声明 App | 比较结论 / 计划去向 |
| --- | --- | --- | --- |
| `claude` | Provider API key | C | 官方 Anthropic 原生路径；25.4.2，维持回归/证据 |
| `claude_auth` | Provider bearer relay | C | 与 OAuth 分开；25.4.2，不套 OAuth 身份和刷新 |
| `claude_oauth` | ManagedAccount / native | C | 主链完整；25.4.2，旧 Advisor 研究继续门禁 |
| `codex` | Provider API key / compatible | O | 普通 OpenAI/自定义兼容身份；25.4.3 |
| `codex_oauth` | ManagedAccount / native | C、O | Responses HTTP/WS；25.4.3，已修复握手缓存 key |
| `gemini` | Provider API key | G | 官方 generateContent/countTokens；25.4.1，Interactions 仅条件研究 |
| `gemini_cli` | MetadataOnly / retired | 无 | 仅历史读取；不恢复登录、绑定、推理，不自动迁为 Agy |
| `openrouter` | Provider API key | C、O、G | 固定协议 Profile，25.4.14；公开目录不等于 key 有效 |
| `github_copilot` | ManagedAccount / native | C、O、G | 双阶段 token、动态端点、发送前目录复核已覆盖；25.4.4 |
| `deepseek_account` | ManagedAccount / import-only | C | Web bearer/session/PoW，非 DeepSeek API key；25.4.13 |
| `kiro_oauth` | ManagedAccount / native | C、O | IDE/CLI 分 rail；R7-KI-01，25.4.7 |
| `amazon_q_oauth` | ManagedAccount / native | C、O | 独立产品和 runtime region；R7-KI-01 / AQ-01 |
| `kimi_code` | ManagedAccount / native | C、O、G | Messages/Chat、设备身份、签名回放已覆盖；R7-KM-01 / NATIVE-01 |
| `qoder_cosy` | ManagedAccount / native，含受审导入 rail | C、O、G | 精确场景目录和 catalog epoch 已有；25.4.8，旧 wire 演进继续门禁 |
| `codebuddy_oauth` | ManagedAccount / native | C、O、G | 产品/站点/CLI 固定；25.4.9，目录默认推理政策保留 |
| `workbuddy_oauth` | ManagedAccount / native | C、O、G | 与 CodeBuddy 分开绑定/刷新/用量；25.4.9 |
| `opencode_zen` | Provider public/free lane；无 OAuth 账号 | C、O | 25.4.15；不加入账号池或 API-key lane |
| `trae_solo` | ManagedAccount / native，CN SOLO | C、O、G | 原生工具、固定 function；R7-TR-01，SOLO 图片仍拒绝 |
| `trae_raw_chat` | ManagedAccount / native，CN raw | C、O、G | 独立 model_list；R7-TR-01，提示词工具模拟默认关闭 |
| `trae_raw_chat_intl` | ManagedAccount / native，Intl raw | C、O、G | 明确模型名、独立鉴权/设备证明；无 CN 目录权限继承 |
| `cursor_oauth` | ManagedAccount / native，OAuth CLI | C、O、G | AgentService/h2；25.4.5，固定 rail |
| `cursor_apikey` | Provider secret；Account 仅 MetadataOnly | C、O、G | SDK rail/交换凭据；25.4.5，不从 Account 取静态密钥 |
| `antigravity_oauth` | ManagedAccount / native | C、G | IDE rail、project/签名/grounding；25.4.1 |
| `agy_oauth` | ManagedAccount / native | C、G | CLI rail，资格与 quota 单独建模；25.4.1 |
| `ollama_cloud` | Provider API key；Account 仅 MetadataOnly | C、O | 原生云 Chat，effort/严格终态已有；25.4.12 |
| `aws_bedrock` | Provider AKSK/session token 或 bearer；Account 仅 MetadataOnly | C | 两个 typed driver 均已实现；R7-DOC-01，25.4.14 |
| `nvidia` | Provider API key；Account 仅 MetadataOnly | C、O | NIM Chat 桥；25.4.14，不从模型名称猜工具权限 |
| `deepseek_api` | Provider API key；Account 仅 MetadataOnly | C、O | Claude Messages / Codex Chat 分协议；25.4.13，原生 Responses 仅条件研究 |
| `grok_oauth` | ManagedAccount / native | C、O、G | direct-XAI 与 Build、Cookie Web 分开；25.4.6 |

额外完整性边界：Registry 共 93 个 Profile、29 个 driver，不等于 93 种账号；20 个 coding-plan Profile 是 **10 个产品/地域静态计划 × C/O**，见 25.4.14。隐藏 Cookie Profile 是 `claude/codex.grok_web_session`、`claude/codex.perplexity_web_session`，见 25.4.16；它们不进入 OAuth 账号枚举。

### 25.4 逐类源码比较

#### 25.4.1 Antigravity、Agy 与 Gemini

**参考链**：CLIProxyAPI 的 `internal/runtime/executor/antigravity_executor_{request,execute,stream}.go`、`antigravity_reasoning_replay.go`，Antigravity-Manager 的 `src-tauri/src/proxy/mappers/gemini/{wrapper,streaming,collector}.rs`；官方 API key 补充参考 CLIProxyAPI 的 `gemini_executor.go`。前者把 project/模型选择、签名清理、reasoning replay、TOS/额度错误和最终请求组装分层；Manager 有统一 Gemini 包装/解包、流聚合和响应 ID 注入。其账号轮换、提示词 sanitizer 和通配模型 fallback 不适用于 Server 固定绑定。

**Server 链**：`src/proxy/providers/antigravity/{mod,wire}.rs`、`antigravity_replay.rs`、`antigravity_retry.rs`、`antigravity_transport.rs`、`gemini_semantics.rs`、`gemini_grounding.rs`，控制面是 `src/clients/oauth/{antigravity_models.rs,quota.rs,quota/agy.rs}`。已具有两条 rail 的客户端身份、精确账号/project、TOS 按服务封禁、Google RPC retry delay、同账号有限恢复、签名/历史 scope、grounding 配对、逐 candidate 终态与父预算。Agy 的资格/首开通与项目发现分开；退役 Gemini CLI 不参与。R6 缺失/空响应 ID 和未识别无名工具续帧问题已经收口。

**判断**：未确认新的主协议缺陷。Manager `streaming.rs:230–286` 会在异常 EOF 后合成 STOP/MAX_TOKENS 并附 gatewayInterrupted，Server 的严格失败合同应保留。args-only 增量不能因为 Manager 接受便猜最近工具。官方 `gemini` 是独立 API-key generateContent 路径；CLIProxyAPI `gemini_executor.go:62–80` 另有独立 Interactions executor，而 Server 当前没有对应公开路由，这是**可选协议扩展**，归 R7-GM-01，不能称作 Gemini 基础支持缺失。后续真实验收分别覆盖 IDE/Agy/官方 API key 的工具多轮、thinking 签名、grounding、countTokens、容量/TOS 和取消。

#### 25.4.2 Claude（API key、bearer relay、OAuth）

**参考链**：CLIProxyAPI 的 `claude_executor_request.go` 按模型/请求形状组装 beta、规范工具别名及 block binding；`claude_executor_stream.go:465/569` 对未到 message_stop 的流报错；`claude_thinking_replay.go`、`helps/claude_{tool_choice,web_search_results,ratelimit}.go` 分别处理历史与错误分类。不能把其 cloaking、未知 beta 放行政策和无限读超时照搬。

**Server 链**：`claude_oauth.rs::apply_forward_contract_inner`、`claude_client_detection.rs`、`claude_thread_profile.rs`、`claude_thread_alias.rs`、`providers/claude/mod.rs`、`anthropic_semantics.rs` 及 `account_headers.rs`。已有 Messages/count_tokens 分操作合同、原生/桥接客户端识别、CCH/空白 thinking、工具定义/选择/历史别名、签名保持、thread beta、Advisor beta、额度窗口和 Fable 容量池、严格块生命周期。Provider API key / `claude_auth` 不使用 OAuth refresh 和账号身份。

**判断**：未确认新的普通文本、工具、thinking、usage 或终态缺口。Advisor opaque 历史的 owner 规则仍缺独立证据；R6 已按门禁研究退出，不新建猜测归属缓存或清空历史。增强重点是 EVID-01 的原生 Claude Code 与桥接客户端分操作证据，以及 beta/模型升级时的小范围差分；现有“源码支持”不能扩大为全部高级 server tool 已真实通过。

#### 25.4.3 OpenAI / Codex（API key 与 OAuth）

**参考链**：CLIProxyAPI 的 `codex_executor_{request,stream,terminal}.go`、`codex_websockets_{connection,session,duplex}.go`；codex2api 的 `proxy/anthropic.go` 和 `proxy/codex_empty_incomplete.go`。参考覆盖 Responses HTTP/WS、压缩、turn 控制、thinking/工具历史、客户端身份及断链。codex2api `anthropic.go:1315` 将 incomplete 视为正常部分终态，但另有零输出 incomplete 改写政策；这类业务政策不直接并入 Server。

**Server 链**：`providers/codex/{mod,control}.rs`、`codex_http.rs`、`responses_transport.rs`、`response_semantics.rs`、`codex_request_policy.rs`、`codex_negotiation.rs` 和 `forwarder.rs`。已有原生 Responses、Claude bridge、WS/HTTP fallback、interrupt/取消、阶段/工具身份、previous_response 回放、模型与 service-tier 政策、图片 transport 选择、确定性错误不重放、核心 usage 保留。普通 `codex` 与 managed `codex_oauth` 的身份和恢复边界分开。

**术语校正**：旧文的“连接池 key”应精确读作 **Codex Responses 专用的闲置上游 WebSocket 缓存 key**。对应 `forwarder.rs::codex_websocket_cache_*` / `codex_negotiation.rs::websocket_cache_key`，不是账号池、数据库连接池，也不是所有 HTTP 请求的业务连接池；启用/命中该专用缓存才有闲置 socket 复用。当前源码默认最多留存 64 条，配置 `TOKENSWITCH_CODEX_WS_CACHE_MAX_CONNECTIONS=0` 可关闭留存；这不是本次对实际部署配置的观察。R6 已把 key 生成放到最终客户端协商头合并与出站身份定稿后，不再列作未修缺陷。

**判断**：未确认新的主协议缺口。继续保留“发送结果不确定不得透明重发”和合法 incomplete 语义。参考压缩策略需实测后才能更改；此前已测量的 WS/JSON 压缩收益不能推及新模型、机器或其他 Provider。裁剪协商目前仅接受受审 tools/usage.attribution，不允许屏蔽核心账本。

#### 25.4.4 GitHub Copilot

**参考链**：补充选择 CLIProxyAPI `internal/auth/copilot/{client,catalog}.go`、`copilot_executor.go`；OmniRoute `open-sse/executors/{github,ghe-copilot}.ts` 及 `services/githubCopilotModels.ts`。OmniRoute `github.ts:70–122` 仍有按 Claude/Codex 名称决定端点的防御规则；Server 不宜依靠名称代替当前账号目录的 supported_endpoints。

**Server 链**：`clients/oauth/{copilot_device,copilot_models}.rs`、`domain/accounts/copilot.rs`、`state.rs::prepare_copilot_inference_plan / ensure_copilot_inference_plan_current`（17363/17457 行附近）、`forwarder.rs` 的 native plan。已有 github.com/GHES device、长期 GitHub token 换短期 Copilot token、严格 origin、两层 token generation、目录成功空集、policy/picker 过滤、Messages/Responses/Chat 原生选择、发送前 descriptor/TTL/凭据复核、同账号最多一次合格 401 恢复和 quota snapshots。

**判断**：不能重复 R5 的“缺少原生 Messages/Responses”或 R6 Buddy 的撤权缺口。当前 Copilot 对同 key descriptor 变更也会拒绝已准备请求，值得作为 Trae 的仓内对照。剩余薄弱点是模型级 controls/工具/图片/缓存 usage 的**真实证据覆盖**；参考的截断工具列表、删除 reasoning、response_format 改提示词不是默认迁移目标。GitHub token 永不进入生成面，GHES 不能用公共静态目录兜底。

#### 25.4.5 Cursor OAuth 与 API key

**参考链**：OmniRoute `open-sse/executors/cursor.ts`、`cursor/builtinToolBridge.ts`、`utils/cursorAgentProtobuf.ts`、`services/cursorSessionManager.ts`、`cursorApiKeyAuth.ts`。核心是 AgentService/Run 双向 h2、request-context/MCP 回执、工具轮次停放与同流恢复；`cursorSessionManager.ts:17–26` 描述按 conversation_id 的内存会话和冷恢复。其文本解析工具、强制 tool-commit 提示、隐藏 builtin 兼容须单独审查，不能直接变成执行权限。

**Server 链**：`proxy/cursor/{profile,agent_driver,agent_proto,h2_client,session,response_state,tool_bridge,tool_resolver,image,memory,resident}.rs`。已分 OAuth CLI 与 API-key SDK rail、交换凭据/身份缓存、工具约束和内建工具映射、h2/KV/停放、冷恢复、完整 Responses 状态、取消和首语义计时、scope 与长期资源 owner。Profile 的 KV-after-terminal 等差异有明确策略；不因客户端 model alias 改变 Share 的 Provider。

**判断**：未确认新的主协议缺口。两 rail 的真实账号/交换/工具续轮和进程重启后冷恢复还需分别验收；多实例停放会话丢失不能靠跨账号回退解决。参考按 conversation_id 的简单 Map 不是比 Server 更强的租户隔离。保持声明工具和受审 RPC 映射，不从自然语言“像工具”猜调用。

#### 25.4.6 Grok OAuth、Build 与 Web 的分界

**参考链**：`Grok/grok2api` 的 `backend/internal/infra/provider/cli/{adapter,oauth}.go`、`conversation/{chat_request,chat_stream,messages_stream}.go`、`domain/model/upstream_profile.go`；sub2api 的 `grok_model_quota_block.go`、`grok_token_{provider,refresher}.go` 等。前者明确是 Grok Build CLI Responses，模型 profile 读取 reasoning 菜单/default/context/search；后者有 per-account/model 的软封禁，但其 key/TTL 及账号池语义不能直接套用。

**Server 链**：`providers/grok/mod.rs`、`grok.rs`、`grok_replay.rs`、`grok_timing.rs`、`clients/oauth/{grok_device,grok_models,grok_jwks}.rs`。已有 direct-XAI Responses、模型动态 reasoning、工具 schema/别名、严格终态/质量观察、搜索计量、HTTP/WS、媒体单独操作、同账号刷新和回放资源边界。R6 业务 payload 内的同名字段已停止递归清理。

**判断**：没有发现需要再次重做清洗的缺口。完整 Build 身份和同 rail 模型级限流仍属 R6 门禁研究，不能把 sub2api 的软封禁时长或 Build referrer 拼进 direct-XAI 请求。Grok Cookie Web 属隐藏 Provider-owned Profile，见 25.4.16，绝不能作为 OAuth 失败后的 fallback。模型名、图片/视频生成、编辑、轮询与下载必须分操作记证据，文本通过不授予媒体权限。

#### 25.4.7 Kiro 与 Amazon Q

**参考链**：kiro.rs 的 `src/kiro/endpoint/{cli,ide}.rs`、`auth/{idc,social}.rs`、`src/anthropic/{converter,stream,cache_metering}.rs` 与 `image_resize.rs`。endpoint 区分 IDE/CLI；图片预算和 EventStream 是共享参考。`endpoint/cli.rs:121–143` 的 origin 字符串全局替换也可触及业务 JSON；参考同样有风险。其本地 prompt-cache 模拟不代表上游真实节省 token。

**Server 链**：`proxy/kiro.rs::prepare_request_with_context`、`kiro/{endpoint,history,tool_bridge,image,model,client_features,wire/*}.rs`、`kiro_prompt_cache.rs`，控制面是 `clients/oauth/{kiro_runtime,amazon_q_runtime,kiro_device,amazon_q_device}.rs`。已有 Builder ID/IdC/Social/External IdP、独立 auth/runtime region、真实 profileArn 解析、Kiro API-key profileless、Amazon Q 的 CLI origin/target、严格 CRC/帧/终态、多轮工具/图片/思考、可选本地缓存估计、取消与 usage 标记。R5 最终图片字段预算已覆盖；不重复。

**新差异一**：工具历史在 `kiro.rs:1808–1818` 把 `tool_use.input` 作为 Value 放进 `assistantResponseMessage.toolUses[].input`；随后 `endpoint.rs:153–190` 对全树执行 replace_origin。只要业务 input 内有 `origin=AI_EDITOR`，合法业务数据也会变化。IDE 路径不执行该转换；受影响的是 Kiro CLI 和 AmazonQCli。详见 R7-KI-01。

**新差异二**：Amazon Q 的 `amazon_q_runtime.rs:107–120/212–269` 使用静态 HashMap，key 已包含 Provider revision/runtime、账号/token generations、region/profile，但旧 key 不随 TTL 从表中淘汰，也没有 count/总字节上限或 per-key discovery flight；`clear_account:333` 有定义，在已查调用路径中没有接入。反观同仓 `kiro_runtime/resident.rs:5–69` 已有父预算、lazy expiry、128 条上限和共享 payload。详见 R7-AQ-01。这不是 Amazon Q 协议可借 Kiro 登录/模型/额度替代的理由。

#### 25.4.8 Qoder

**参考链**：qoder2api-hub `qoder_proxy.py::merge_catalog / model_entry / normalize_reasoning_effort / reasoning_request`（2906/3377/3915/3961 行），cli2api `internal/providers/qoder/{direct,cosy,model_resolve}.go`。Hub 展示较新的嵌套 thinking/context 目录；cli2api `direct.go:530–568` 对 context 位置和 chat_context.extra.modelConfig 有不同规则；Server 已有官方 CLI 旧 oracle，三者不能无证据合并。

**Server 链**：`providers/qoder/mod.rs`、`qoder_runtime/{parameters,canonical,media,resident}.rs`、`qoder/{tool_state,text_tools}.rs` 和 `clients/oauth/qoder.rs`。已有账号/site/PAT/旧凭据边界、精确 chat 场景目录/deny、目录 epoch、源控制验证、受审 reasoning/context 编码、COSY、模型/工具身份、多轮历史、图片预算、流/非流与同账号恢复。`runtime_is_current` 既查身份也查 `catalog.is_current`，与 Trae 的缺口不同。

**判断**：R6 的关闭、精确 budget 拒绝、requested/effective 诊断已完成；不能再列为薄弱点。新版目录/CLI wire 仍是条件研究：需独立样本证明目录→权限→最终字段，不能使用 Hub 的静态回退、最近 effort 降档或未知模型透传扩大权限。此轮无新主协议缺陷；保留不同凭据/site 的 operation evidence 计划。

#### 25.4.9 CodeBuddy / WorkBuddy

**参考链**：workbuddy2api-hub `wb_proxy.py`（catalog/identity/open_upstream/aggregate_stream）；cli2api `internal/providers/workbuddy/{headers,payload,catalog,sse}.go`；workbuddy-switch `crates/wb-switch-core/src/modules/{oauth,credits,official_usage,codebuddy_cli}.rs`。codebuddy2openai 的 `converter.py` 仅交叉确认标准 Chat/native tools 入口。switch 的 OAuth token URL 固定发起 variant（`oauth.rs:30–54`）值得保留；hub/cli2api 对推理默认和身份头的不同实现须标明产品/站点。

**Server 链**：`domain/codebuddy.rs`、`clients/oauth/codebuddy.rs`、`proxy/codebuddy_runtime/{reasoning,images,prompt_compat,resident}.rs`、`providers/codebuddy/mod.rs`、`buddy_{wire,schema}.rs`。已有产品/site/client 独立绑定、稳定会话/逐请求身份、加密导入/刷新、精确目录、原生 Chat 工具、完整跨协议历史与媒体、官方用量连续扫描、usage/额度、同账号恢复与父预算。R6 catalog epoch/lease 在同 scope 替换或撤权后使旧 prepared 失效，并保留压力下撤权通道。

**判断**：目录默认推理是本项目政策，不是“忽略 effort”的待修缺陷。Hub `_normalize_effort_in_body:1273` 会重写客户端档位，`PRODUCT_CONFIG_CACHE:1312` 可偏好桌面产品缓存；Server 不应改成接受该策略或把桌面菜单当 CLI entitlement。不同产品/site 的完整身份尚缺独立一致证据，沿 R6 门禁保留，不只升级 UA/version 字符串。Hub 聚合的宽松 EOF、错误刷新一概重登录、按 UID 合并、提示词/WAF 改写、账号池/签到均不迁入；已有 WorkBuddy 签到合同不在本次扩展范围。

#### 25.4.10 Trae（三条 rail）

**参考链**：trae2api-hub `trae_client.py::build_chat_body / open_chat / iter_events / collect`（668/701/906 行附近）、`trae_catalog.py`、`trae_oauth.py`；目录 AGENTS 明确要求分清 SOLO、CN raw 和 Intl raw，不能以 SSE 外观或菜单 supportsVision 推定真实能力。Hub `collect:935` 在没有 finish_reason 时会依正文合成 stop/error，不采用。

**Server 链**：`domain/trae.rs`、`clients/oauth/trae/*`、`proxy/trae/{contract,controls,raw,media}.rs`、`trae_runtime.rs`、`forwarder.rs::send_trae_generation` 与 `forwarder/trae_support.rs`。已有三 rail 绑定、四入口、完整工具历史、严格终态、原生/显式模拟工具边界、raw 图片、Intl 设备证明、目录驱动 CN 模型、独立首语义 deadline、取消与多轮 Responses 状态。R6 显式关闭和参数诊断已完成；SOLO 返回方言/function/图片三类研究仍缺证据。

**新差异**：`TraeRuntimeCache::insert_catalog/invalidate_scope`（284/337 行）只更新索引；`PreparedTraeRuntime` 持有旧 Arc catalog。正式 `forwarder.rs::trae_runtime_is_current`（23060 行）调用 `state.rs::trae_runtime_generation_matches`（19349 行），只查账号实例/identity/token/Provider，并不比较目录/lease。它无法阻止同 scope 后续已知的 CN 模型撤权对旧 prepared 请求失效。详见 R7-TR-01；与已修 Buddy、已有 Qoder/Copilot 形成可操作对照。Intl raw 无权威目录，不套用“空目录=全部撤权”规则。

#### 25.4.11 Kimi Code（OAuth）

**参考链**：CLIProxyAPI `internal/auth/kimi/{kimi,token}.go`、`kimi_executor.go`、`kimi_thinking_replay.go`、`helps/kimi_responses.go`；OmniRoute `open-sse/executors/kimi.ts`、`services/tokenRefresh/providers/kimiCoding.ts`。参考已分 Messages/Chat/Responses，且 CLIProxyAPI 有 `.com/.ai` 两组 OAuth/API host。OmniRoute `kimi.ts:62–96` 本身也按优先级选 effort、可回落默认，不能直接当作严格验证器。

**Server 链**：`domain/kimi_cli.rs`、`clients/oauth/kimi_device.rs`、`proxy/{kimi,kimi_runtime}.rs` 及 `kimi/tool_schema.rs`。已有设备授权与慢轮询、账号稳定设备 identity、principal 绑定、刷新持久化、精确 allowlist/目录、K3 low/high/max、签名 thinking replay、同账号 401、预算化 `$ref` 展开和循环拒绝。schema 的 default/enum/examples 作为 literal 保存，强于无条件 flatten/drop `$ref`。

**新差异**：`kimi.rs::requested_thinking:169–216` 先取任一 effort 后才看 disabled；`normalize_anthropic_request:313` 会把该结果写为 enabled。原生 Claude 请求 `thinking.type=disabled` 同时 `output_config.effort=high` 因而被打开。非字符串 effort 被 `normalized_effort` 返回 None 而忽略。`adapters.rs::transform_body_for_upstream` 没有 Kimi 专用源校验，Chat/Responses/Gemini 桥接还可能在最终 Kimi normalizer 前丢失字段。R7-KM-01 先修这种语义不一致。`budget_effort:230` 是离散近似，不能宣传为精确 token budget。

**条件能力**：Server 的 Codex Responses 目前经 Chat，见 `docs/provider/kimi-code.md:46` 和 `adapters.rs`；CLIProxyAPI `kimi_executor.go:574–624/708` 已直接 POST `/coding/v1/responses`，可研究减少有损桥接（R7-NATIVE-01）。这只证明参考代码存在，不证明当前账号支持 endpoint 或所有 reasoning/custom tools。`.ai` 站点归 R7-KM-02，必须成套绑定登录/刷新/生成/目录/额度，不能失败后改 host。

#### 25.4.12 Ollama Cloud

**参考链**：官方 ollama 的 `openai/openai.go::thinkFromReasoningEffort`（536–557 行）、`openai/responses.go` 与 Chat/tool 转换；补充 OmniRoute `registry/ollama-cloud/index.ts` 显式使用云 `https://ollama.com/v1/chat/completions` / `/api/tags`。官方本地守护进程实现不自动证明云端功能。

**Server 链**：`proxy/ollama.rs::normalize_source / normalize_chat / ChatStreamTerminal`、`domain/providers/ollama_cloud.rs`、`src/clients/ollama_cloud.rs`、`forwarder/ollama_r5_tests.rs`。已有 Provider-owned key、模型/usage 视图、effort aliases（minimal→low，ultra/xhigh→max，none）、源冲突/坏类型拒绝、thinking/tool/history 桥和 finish_reason + [DONE] + EOF 严格收口。R5 已完成 effort 差分，不重复。

**判断**：未确认新的已支持 Chat 主协议缺陷。模型级 thinking 菜单需要逐模型证据，不能只因为官方接受字符串便认定所有云模型支持 max/关闭。Ollama 官方 Responses 可作为 R7-NATIVE-02 的低优先级候选，必须先证明相同云 origin/认证/模型支持；不把本地 Ollama 拉模型、硬件调度、进程管理迁入 Server。

#### 25.4.13 DeepSeek Web account 与 DeepSeek API

**参考链**：OmniRoute `open-sse/executors/deepseek-web.ts`、`deepseek-web/stream-format.ts`、`lib/deepseek-pow.ts` 展示 bearer/session/PoW/SSE；其 `acquireAccessToken`、fake Cookie 和提示词工具恢复不照搬。API 补充参考 `registry/deepseek/index.ts:5–18`，此提交以 Responses 为主、Messages 为 alternate。

**Server 链**：Web 使用 `accounts/managers.rs::validate_deepseek_account_input`、`proxy/{deepseek,deepseek_runtime}.rs` 和正式 `forwarder` 分支：仅导入 bearer，固定 origin、单账号 session scope、受限 PoW、nonce 工具配对、thinking/search、严格终态、同 scope 合格 session 重建、父预算。无密码登录/自动 refresh/图片/Codex/Gemini Web 承诺。API 使用独立静态 Profiles，Claude→Anthropic endpoint、Codex→Chat；静态 key 不从 Web account 物化。

**判断**：没有确认新的 Web 主协议缺陷；资源/会话不比参考的简单 Map 弱。API 原生 Responses 属可研究的能力差异（R7-NATIVE-02），需要同 origin/模型/认证证据及 encrypted reasoning/custom tools 负控，不能把 registry URL 修改视为完整适配。没有 refresh token 是 import-only 产品约束，不是漏写 OAuth。

#### 25.4.14 其他静态 Provider、Bedrock 和 coding plans

**参考链**：OmniRoute 的 `registry/{openrouter,nvidia,deepseek,kimi/coding-apikey,glm,bailian-coding-plan,minimax,volcengine,xiaomi-mimo-token-plan}` 及 `executors/bedrock.ts`。Bedrock `createClient:627–639` 明确使用 httpBearerAuth，Converse/ConverseStream 带单次 attempt；它不是 Server AKSK 签名的独立 oracle。NVIDIA registry 的工具/vision 声明、OpenRouter 的公开 models 与认证 key-info 区分，适合作证据采样线索，不能直接替换本仓菜单或 cooldown 范围。

**Server 链**：`domain/providers/{registry,runtime,static_auth,coding_plan}.rs`、`clients/coding_plan_quota.rs`、`proxy/adapters.rs`、`bedrock.rs` 和 `provider_ops/static_r5_tests.rs`。静态凭据拥有者是 Provider；固定 origin/auth carrier，模型/请求桥、usage 口径、终态、quota credential roles 分开。20 个 coding-plan Profile 已明确地区和套餐端点，不是 20 套新账号登录：

| 10 个静态计划（每项 C/O 两个 Profile） | 比较与保留边界 |
| --- | --- |
| Kimi Coding API key | 不与 `kimi_code` OAuth 设备/refresh/identity 混用 |
| 智谱 GLM CN / Global（2 项） | 固定两个地域 origin；quota 的单位/窗口不得按返回顺序猜 |
| 百炼 Coding Plan CN / Global（2 项） | 套餐专属域名/key，不转为通用 DashScope key |
| MiniMax CN / Global（2 项） | 固定地域；Anthropic 与 Responses 线格式分开，模型原始名字不擅自重写 |
| 火山 Coding Plan | 推理 key 与 OpenAPI 额度查询 AKSK 角色分开；不借 quota AKSK 生成 |
| 小米 MiMo Token Plan 默认 / SGP（2 项） | 不与普通 MiMo 账户 host 混用；地域明确，不在 401 后切站 |

**Bedrock 需校正的事实**：旧 `capability_for(AppKind::Claude, AwsBedrock)` 的类型级兼容分支仍返回 planned，但 typed `claude.aws_bedrock_aksk`→`aws.bedrock_sigv4` 与 `claude.aws_bedrock_api_key`→`http.bedrock_bearer` 的 Registry 均支持 forward/test/connectivity。`forwarder/bedrock_r5_tests.rs::bedrock_r5_bearer_actual_forwarder_normalizes_json_and_fragmented_eventstream` 已是现有正式路径 fixture；`adapters/bedrock_r5_tests.rs` 覆盖两 rail 的请求/响应合同。当前 `docs/provider/coverage.md:239` 仍概括“Runtime adapter capability remains planned”，应在 R7-DOC-01 分层改写，不能据旧 helper 得出“Bedrock 尚未实现”，也不能据 fixture 得出 AWS 已真实通过。

**判断**：静态轨道的 credential placement、SigV4/session token、Converse/EventStream、核心 usage 和 quota 整体已有实现，本轮未确认新的认证主链缺陷。OpenRouter 的 models 成功仅证明 discovery；Server 的 network inference test 使用模型生成探针，未发现把公开目录当作密钥验证的同类路径。NVIDIA 不采用参考注释的 live 声明替代本仓验收。按产品/地域补证（EVID-01），不新增账号池；新增 native endpoint 单独进条件研究。

#### 25.4.15 OpenCode Zen

**参考链**：唯一首选 zen-gate 的 `internal/lane/{catalog,client,stream,aggregate,effort,upstream}.go`。`stream.go` 有 Chat/Messages/Responses 统一 decoder、工具增量和 reasoning aliases；client 还有截流后续写策略。其 DSML 清洗会删除用户引用的控制串（`stream.go:41–48` 明确说明此取舍），不作为 Server 默认行为。

**Server 链**：`proxy/opencode_zen/{catalog,lane,controls,transport,stream,aggregate,validation,runtime}.rs`、`fetch.mjs` 和 `forwarder/opencode_zen_*`。已有 public/free lane 的目录/冷却/并发、版本固定的 Bun transport、CLI system profile、稳定工具别名、三协议 strict terminal、完整聚合与源控制、受限 continuation、首语义计时和资源 owner。R6 的 decoder 拆分、reasoning 统一及资源压力试验已完成；压力 typed 504 不是成功性能指标。

**判断**：没有确认新的主协议缺陷。保留当前每请求 Bun 的受审方式和并发上限；没有新测量不先改进程池，也不把其他参考的账号/channel fallback 引入。三地域/模型/客户端/stream/工具/续写要分开记录，历史 CLI 观察不能升级整个 driver。Zen 不存在待补的 OAuth 登录或 API-key forwarding 任务。

#### 25.4.16 隐藏 Grok / Perplexity Web Session

**参考链**：补充 OmniRoute `open-sse/executors/{grok-web,perplexity-web}.ts`，可看到上游读取时经 ReadableStream 逐步向下游 enqueue（如 perplexity-web:99–159）。这证明参考拥有增量输出代码，不证明其缺终态/取消/工具恢复语义适合本仓。

**Server 链**：`domain/providers/web_session.rs`、`proxy/{web_session,web_session_runtime}.rs` 及 `forwarder.rs::forward_web_session_metered`。已有独立加密 Cookie 槽、固定 HTTPS origin/无重定向/无自动 Cookie jar、401/403 显式重新导入、受审文本模型、严格 NDJSON/SSE 终态、请求/响应/帧 cap 和 scope 常驻预算；工具/图片/后台/续接均明确不承诺。

**新差异**：`forwarder.rs:2908/20621` 进入该分支时未传 `attempt_context.request_memory()`；`web_session.rs:333–365/952–1019` 整体读完、解析后再渲染全部下游数据，没有 normalized/response/output 的请求预算 owner。这是 R7-WEB-01 的资源边界缺口。`stream=true` 当前仍是整段收完后生成 SSE，属于已知缓冲设计；相对参考的首内容延迟和重复缓冲可改善，但真正增量改造归 **R7-WEB-02 条件能力**，不能只把 Bytes 切段就声称实时流式。不得为追平参考工具功能而开启 Cookie 账号绑定、自动登录、跨站 fallback 或文本猜工具。

### 25.5 可执行增强卡（全部未实施）

#### R7-KI-01：限制 Kiro/Amazon Q 的 origin 改写路径（P1）

证据：`kiro.rs::prepare_request_with_context` → 工具历史 Value 保留（1808 行）→ `endpoint::prepare` → `cli_body/replace_origin`（153/173 行）。kiro.rs 参考 `endpoint/cli.rs:122` 同样全局替换，是需要规避的参考风险；本项不声称它比 Server 更安全。

计划只修改已知协议路径：`conversationState.currentMessage.userInputMessage.origin` 和 `conversationState.history[*].userInputMessage.origin`。Kiro CLI 写 KIRO_CLI，Amazon Q 写 CLI，IDE 原规则保留；history.modelId 和 agentContinuationId 只按既有协议删除。不得扫描 toolUses.input、tool schema/default/examples、toolResults 或普通业务字符串。

先增加正式 forwarder 的截获请求反例，再作窄修。验收至少包括：

- Claude Messages、Codex Responses/Chat 的自定义工具往返，参数含多层对象/数组和 `origin=AI_EDITOR`，业务结构逐值相等；官方 origin 改为当前 rail 的值。
- schema 的同名字段/default/examples、工具回执文本中 JSON 和普通用户引文保持原样；IDE 不受影响。
- Kiro CLI / AmazonQCli 分别验证；同账号 401 后允许的唯一 replay 也保真。取消/截断不新增生成请求，不改 CRC/usage/终态规则。

退出：反例在旧生产路径失败，新实现通过，相关原有 Kiro/Amazon Q 回归通过；未完成这些前不能标 local_complete。无需真实账号才能证明此局部字节语义，但真实供应商验收仍单列。

#### R7-KM-01：Kimi 在通用桥之前校验源控制（P1）

最小静态反例：原生 Claude Kimi 请求同时含 `"thinking":{"type":"disabled"}` 和 `"output_config":{"effort":"high"}`。当前 requested_thinking 先返回 Enabled；这不需要假设厂商行为即可推导。另测数字/数组 effort、坏容器、多个不同 effort；不能以“没识别到”回到默认。

计划先得到一个 Kimi 专用规范控制结果，再进行 C/O/G 各桥转换；不要全局收紧所有 Provider，也不要在已丢字段的 Chat 对象上补救。相同别名允许合并，冲突与类型错误在任何目录或生成请求前明确 400；省略保持当前默认，合法 K3 low/high/max 与显式关闭不变。预算语义先审清：当前 budget→low/high/max 是近似映射，若保留需显式表达近似且记录 requested/effective；精确 budget 无受审 wire 支持时明确拒绝，不声称精确执行。

验收：C 原生、O Chat、O Responses、G 的源控制正负表；关闭+effort 冲突、0/正预算/动态 -1、未知档位、错误类型与嵌套容器、max_tokens 同义项冲突均覆盖适用入口。非法请求生成数为 0；仅合法请求验证实际最终 wire。签名 thinking、`keep=all`、context_management 与工具 `$ref` literal 不改变。requested/effective 复用既有诊断字段，prepared 不冒充已发/已执行。

退出：新的正式路径反例确实能复现，然后窄修并运行 Kimi 专项及相关桥接回归；若预算只能近似，文档和诊断必须可辨识，不以测试接受字段代替厂商执行证明。

#### R7-TR-01：Trae CN prepared 目录撤权围栏（P1）

计划把 CN SOLO/model-detail 与 CN raw/model-list 的目录语义快照绑定到 prepared 请求：同 scope 替换/disabled/成功空集/明确 invalidate 后撤销旧 lease，发送前验证身份及目录；从已修 Buddy/Qoder/Copilot 提取**行为要求**，按 Trae 的数据结构独立实现。可考虑 epoch/lease + descriptor 指纹；不能仅查缓存 key 或 TTL，不能无限保留撤权墓碑。

须区分四种情形：权威撤权；内容相同的重新发现；TTL/临时网络故障与现有 stale 兼容；可选索引因内存压力未留存。stale 的现行许可范围先冻结，不把“fresh”限制无声扩展到整个产品。**Intl raw 没有认证目录**，不能拿每次构造的空 catalog 误封正常明确模型请求。

验收：在正式准备与发包之间暂停，另一条同 scope 路径替换为 disabled/empty/能力变更或执行 invalidate，旧请求返回明确冲突且生成数 0；A→B→A 不复活旧 lease；重新取相同目录按规定可继续；缓存淘汰/可选留存失败不丢撤权通道。Provider/账号删重建、token/identity/region 漂移仍由原围栏拒绝。三 rail 与流/非流/工具续轮回归，Intl raw 的明确模型正常通过。

退出：证明旧生产路径可漏过目录替换，新实现阻断；内存/并发/取消和已有同账号恢复不倒退。除目录围栏外，不打开 R6 仍门禁的 SOLO 方言/function/图片能力。

#### R7-AQ-01：Amazon Q 目录缓存所有权和并发发现（P1）

现有 `MAX_RESPONSE_BYTES=2 MiB`、`MAX_PAGES=16`、`MAX_MODELS=1000` 约束应保留；它们不能限制 HashMap 的 key 总数和多份 Vec clone。计划借鉴本仓 Kiro resident 与通用 `ResidentFlights`：count/TTL/总字节或父预算、共享不可变 catalog payload、精确 key 的 single-flight、发现过程临时工作集计费、所有成功/错误/取消路径 owner 释放。

维护既有 account/auth/token/profile/runtime/Provider scope，不把别处 key 缩成 accountId；账号删除/凭据或 Profile 修改经 state 域方法失效。旧 token 响应即使完成也不能污染当前目录；容量拒绝属于本地资源错误，不写“令牌失效/需重登录”。目录缓存可选留存与正在服务请求的 snapshot owner 分开。

验收：大量不同 revision/generation 的正式发现有稳定数量/父预算上限和 lazy cleanup；同 key 并发冷启动只发一轮分页，不同 key 不合并；取消一个 waiter 不提前释放 leader 的 payload；最后一个 Arc owner 丢弃后父计费回零。真实 empty、401/403、429/5xx/stale、重复 nextToken、超页/超模型/超体积沿旧规则处理。分页逐次使用剩余 deadline，先验证当前外层预算是否已覆盖，避免无依据地重复加 timeout。

退出：资源/并发反例先失败、再修至通过；Amazon Q C/O 的正式发现→生成/刷新回归通过。Kiro profile ARN、IDE 域名或 catalog 不能作为 Q 的权限 fallback；真实 Q device/quota/推理验收仍独立。

#### R7-WEB-01：补齐隐藏 Web 分支的请求内存预算（P2）

将现有 `attempt_context.request_memory()` 传入 WebSessionForwardOptions 和 execute；翻译前解析、归一化 body、response buffer、解析文本、下游 JSON/SSE 编码及持有的副本分阶段预留，输出 Bytes 由实际最后 owner 持有计费。继续保持输入/响应/单帧 cap 和固定 Cookie rail，无需先实现实时流式。

验收：输入未超 body cap 但 translated/响应/下游工作集超单请求预算时得到稳定本地容量错误；上游最多原本那一次生成；错误不变成认证失败或重试。两个请求共享进程父预算，取消、解析失败、保留响应 clone 的最后释放正确。两供应商 × C/O × stream/非 stream 均覆盖适用分支，Cookie 不进入日志/计费快照，不修改显式 reimport 规则。

退出：证明预算小于 profile cap 时现路径未约束该副本，新路径按既有预算模型收口；缓冲/终态/usage 行为保持。此卡不授予工具、图片或真正实时能力。

#### R7-DOC-01：按 Profile/driver 修正能力叙述（P2）

先核对 Rust Registry、requirements、运行路径和现有 fixture，再改生成源/文档；明确区分旧类型 helper 的 planned、typed driver 已实现、fixture 已验证、live_pending。首个具体现例是 coverage 的 Bedrock 小节；账号统计也改用当前 17+6，并显式包含 retired 状态，避免读者重新规划已完成能力。

不改成熟度、不把 supported 写成 live_verified、不手工修改生成正文/哈希。若需要调整 coverage 生成脚本的静态说明，应做窄变更并运行 `--check`；不为统一措辞改动路由或提升 gate。退出为文档与 Registry/生成清单一致、链接/索引检查通过，原有历史段落按研究时点保留。

#### R7-EVID-01：按账号/rail/操作补足证据（P2；贯穿各阶段）

现有 `provider-conformance-evidence.json::operationEvidence` 已能表达完整 scope，当前 **14 条 = 9 条 historical + 5 条 fixture + 0 条 live**；这不是缺少“证据系统”。缺口是覆盖广度及真实 receipt，不能用加几条索引自动解决。

复用已有入口，按 25.7 的矩阵列出现有 case/receipt、缺失项及阻断输入。新增五个修复项的正式路径 fixture 运行后再登记准确 source/binary/版本/结果；未执行者保持待做，不能预先写 fixture_verified。真实验收使用既有官方 CLI/Router Share harness，不让参考 checkout、私有 Cookie/token 或原始正文进入公共资产。历史、fixture 和 live 分别展示，部分模型/rail 成功不提高整个 driver gate。

退出：每个已声明 Surface 和绑定 rail 均有“已有证据引用/待验收/明确不支持/条件门禁”之一，且不混淆网络生成测试、公开目录发现、quota 和真实客户端多轮。不要求为没有代码变化的每一行机械新建重复单测。

### 25.6 条件能力研究及旧门禁的处置

| 编号 / 优先级 | 相对能力差异与证据 | 先决条件 / 允许的退出 |
| --- | --- | --- |
| R7-NATIVE-01 / P2 | Kimi Codex 原生 Responses；CLIProxyAPI `kimi_executor.go:574/708` 已有直接请求，Server 当前转 Chat | 独立确认同站点/设备身份/账号/模型 endpoint；明确 reasoning/工具/usage/终态/续接支持表。只改 Codex 对应 rail，不在 404 后隐式切 Chat；不满足证据则保留 Chat 合同并记录研究退出 |
| R7-NATIVE-02 / P3 | DeepSeek API 的 Responses（OmniRoute registry）与 Ollama Responses（官方本地实现）分别研究 | 两者分别取证，不合成一个能力结论。先核对实际云端 origin/path/auth/模型；精确覆盖 Responses 生命周期、encrypted reasoning、custom tools、usage。Ollama 本地支持不能提升 Cloud gate；可按无云证据退出 |
| R7-GM-01 / P3 | Gemini Interactions executor 存在于 CLIProxyAPI，Server 目前只声明 Gemini generateContent 等 | 先证明用户场景与现有三 App 反代主线需要，再设计独立 Profile/driver/route/continuation 与资源边界；本轮不默认加入 requirements，更不恢复 GeminiCli。无明确场景可退出 |
| R7-KM-02 / P3 | CLIProxyAPI `auth/kimi/kimi.go:30–50` 有 `.ai` 站点；Server 固定 `.com` | 独立地域账户/租户和不可变站点身份；login/refresh/目录/quota/推理成套，JWT principal 和设备身份围栏，旧数据默认不得改站。不以 host suffix 猜迁移；无实际账号来源则退出 |
| R7-WEB-02 / P3 | Grok/Perplexity 隐藏 Web 的增量流式，相对 OmniRoute 可降低首内容等待和缓冲 | 依赖 WEB-01；先确认同 Cookie 协议的增量/快照替换/引用/终态语义。首语义计时必须来自上游已验证内容；提交后失败只能报流错误，不重放。取消/背压/usage 与 strict EOF 完整验收前保持当前缓冲设计 |

以下 **8 个 R6 条件研究**维持 §24 的研究退出结论，不作为本轮新实现承诺：Claude Advisor opaque owner；Buddy 分层完整身份；Grok Build 完整身份；Grok 模型级限流；Trae SOLO 返回方言；Trae 模型组→function/权限；Trae SOLO 受限图片；Qoder 新嵌套目录/CLI wire。Qoder 同卡的本地关闭/预算修复已经完成，研究部分仍保留旧 oracle 与受审字段，见 §24.8。Antigravity 的 R6F-AG-02 已是 `fixture_verified_conservative_rejection`，不列入这 8 项：未知无名续帧拒绝、确定显式 ID 才继承名称，不能退回猜最近工具。

重开研究必须带**新增的独立证据**和准确 rail/client/model；仅再次阅读同一提交、相同 mock 或引用另一份本仓文档，不构成新证据。研究退出可以是“保留当前边界”，不能把无 wire delta 写成新能力已实施。

### 25.7 后续验收矩阵与执行方式

以下均是**后续实施/真实验收计划**；本次没有运行这些产品测试或真实上游操作。以原有 fixture 资产和 harness 为基础补缺，不按供应商名字重新搭一套重复框架。

| 类别 / 必须分开的 scope | 最小正向验收 | 最小反例 / 不得混用的结果 |
| --- | --- | --- |
| Antigravity IDE / Agy CLI / Gemini API key | 文本流/聚合、thinking/工具续轮、grounding、countTokens、models/quota 各自适用项 | 签名跨 scope、无名续帧、TOS、429/RetryInfo、空/缺终态、project 资格、取消；不能借退役 Gemini CLI |
| Claude API key / bearer / OAuth，native / bridge | Messages、count_tokens、并行工具、signed thinking、缓存/usage、thread/模型版本 | beta 与 token 类型不匹配、空白/opaque 历史、usage 畸形、重复/缺 message_stop；Advisor 仍条件门禁 |
| Codex API key / OAuth，HTTP/SSE/WS/fallback | Responses/Chat 适用入口、阶段、interrupt、工具续轮、图片单独、协商头、合法 incomplete | 发送不确定、坏图、跨 Share/账号 previous ID、已完成 ID 重用、未知 exclude；fallback 不重放已发生成 |
| Copilot github.com / GHES，Messages/Responses/Chat | device→交换→models→quota→精确端点→多轮工具，各自真实 token | 旧短期 token、外部 origin、空/denied/过期/撤权目录、同 key descriptor 替换、重复 401；目录成功不替代生成 |
| Cursor OAuth CLI / API-key SDK | credential exchange、AgentService、request context/KV、原生工具回执/停放/冷恢复、图片 | tool_call_id/用户跨域、会话已被占用、非法 builtin、截断/取消、token 变化；一个 rail 通过不授予另一个 |
| Grok direct OAuth / Build研究 / Cookie Web | direct 文本/搜索及模型 reasoning；图片/视频生成/编辑/轮询/下载独立 | 业务字段 literal、不确定发送、限流范围、未知 Build 身份；媒体与 Cookie 成功均不能代替 OAuth 文本 |
| Kiro IDE / Kiro CLI / Amazon Q CLI，auth/runtime region | C/O 工具多轮、thinking、图片最终字段预算、EventStream、models/quota/refresh | origin 业务 JSON、profileArn/产品串用、CRC/EOF、stale、generation 变更、预算/缓存压力和取消 |
| Qoder PAT / 旧导入 rail，CN / Intl 适用站点 | 精确 chat 目录、原始模型 key、COSY、关闭/合法 effort/context、工具/图片/续轮 | app-only/disabled 模型、未知场景、目录撤权、精确预算、token/site 变化、缺终态；新版目录不自动升 wire |
| CodeBuddy / WorkBuddy × CN / Intl × 受审 CLI身份 | 登录/刷新、目录默认 effort、工具/图片/历史、官方用量窗口扫描、流/聚合 | 同 UID 跨产品、目录 A→B→A、空目录/撤权、并发恢复、扫描截断；不以桌面缓存/静态列表授权 |
| Trae SOLO / CN raw / Intl raw | 四入口、完整工具历史、CN 精确目录、raw 图片、Intl token/设备、取消 | CN prepared 撤权、Intl 无目录、关闭/精确预算、缺 done、SOLO 图片/function；不同 rail 不互为 fallback |
| Kimi OAuth / 静态 coding key 分开 | device/refresh、稳定设备、models/quota、K3 effort、thinking replay、schema、多轮工具 | 冲突/坏类型源控制、签名/账号/Share 跨域、未知模型；native Responses/.ai 新能力未取证前不计通过 |
| Ollama Cloud / 官方本地参考分开 | 云 key、tags、usage、Chat 思考/工具/图片适用模型、流/聚合 | effort冲突/未知值、无 finish_reason / [DONE]、tail、容量/取消；本地 Responses 不作为 Cloud 回执 |
| DeepSeek Web / API key | Web import/session/PoW/thinking/search/tools；API Messages/Chat 各自 | Web auth/session 重建边界、nonce/PoW/缺终态；API Responses 单独取证；密码/Cookie/另一 rail 不能兜底 |
| Bedrock AKSK/session token / bearer | 同 region/model 的 Converse/ConverseStream、thinking/tools/image/usage | 签名时间/region/session 过期、401/403/429、CRC/缺 stopReason、取消；构造 fixture 不替代 AWS 接受 |
| OpenRouter / NVIDIA / 10 个地域 coding plans | 各固定 origin/auth 的实际生成、模型/工具/usage；额度接口按 credential role 验证 | 公开 models 不证明 key 有效；地域/产品/key 混用、缺额度字段不能填零、异常终态、错误 role 不泄密 |
| Zen public/free，region/model/client/wire | 三 wire 对应流/聚合、别名、多轮工具、effort、续写、父预算 | 目录撤权/门禁、异常 EOF/工具参数、冷却/限流/取消；历史观察、压力负向和 live receipt 分开 |
| 隐藏 Grok / Perplexity Cookie × C/O | 原有文本缓冲、严格终态、预算及适用 count_tokens | Cookie 泄漏/跨 origin/重定向、预算耗尽、缺终态、取消；真正增量和工具不因 SSE 外观获得授权 |

每次实施先冻结当前 Server 输入及该类参考 commit，只对需要变化的生产路径补失败 fixture；针对该类修复运行 Rust 专项、受影响桥接/状态写入/资源审计及格式检查。涉及 `state.rs`、协议证据或生成清单时遵守 AGENTS 的 writer/coverage/Phase0 门禁。完成后再做当前冻结主仓集成，不复用本轮未执行的 Rust/Node 数量。

真实验收须记录 Profile/driver revision、账号绑定摘要、站点/地域/rail、upstream model、client/version、transport、stream、feature、源/二进制摘要、日期、实际生成次数、结果与 receipt。输入不足的操作保持 live_pending；不把一次模型成功提升到其他 rail，不把本地 fixtures 或外仓注释当真实通过。UI 自动化、部署、生产账号操作不属于当前规划授权。

### 25.8 实施顺序、依赖和完成判据

| 阶段 | 顺序与范围 | 进入下一阶段的条件 |
| --- | --- | --- |
| 0：重新冻结与证据定位 | 核对本节基线；定位现有 case；执行前更新/核对 PROTOCOL_EVIDENCE 与 coverage；EVID-01 建待验收映射 | 不覆盖现有 R6/其他修改；不把 planned 写成 fixture_verified |
| 1：请求语义 | KI-01 → KM-01；每类先正式路径红灯，再窄改、该类 review | 业务 JSON 不被重写；冲突/坏类型在生成前拒绝；原有多轮/签名/usage/恢复通过 |
| 2：目录与资源 | TR-01 → AQ-01 → WEB-01；每类独立收口 | 撤权不漏、stale/Intl 政策明确、缓存/flight/owner 有界、取消与局部容量错误分类正确 |
| 3：文档与横向证据 | DOC-01、EVID-01 汇总；仅复核受影响的全部入口 | Profile/driver/账号计数准确，现有证据不升格，完整矩阵无未分类组合 |
| 4：条件研究 | 按需求 NATIVE-01 优先，其余 P3；不与前三阶段捆绑上线 | 独立证据+正式路径 fixture+真实 gate，或明确记录无新 wire 的研究退出 |
| 5：整体验收 | 冻结最终主仓，运行所需集成/离线审计与真实输入齐备的操作 | 代码/证据/文档一致；未执行/失败/门禁保留；最终 review 无未解释回归 |

五个修复项相互独立，可按上述类别逐一 review；不要求为它们抽象一个全 Provider 框架。WEB-02 依赖 WEB-01；Kimi 原生 Responses 要复用 KM-01 的源控制，不能旁路；EVID-01 贯穿所有阶段。参考 repo 不进入构建、CI、运行时或常规同步，测试 fixture 由 Server 独立拥有。

实施完成的定义：每项都有旧生产路径可复现的反例/资源证据、窄实现、该类正式路径回归、取消/终态/usage/内存及绑定负控、对齐的文档和明确 live 状态。条件研究允许以证据不足退出；不能因“计划条目都读过”或测试数量增加就标能力完成。

### 25.9 明确不采纳项

- 账号池、账号/Provider/地域/产品/rail 自动 failover、未知模型静态并集、依据名称猜权限、401 后切另一个站点。
- EOF/已输出文本即合成成功，或提交后透明重放生成；把 role/心跳/部分二进制当首语义；把合法 incomplete 任意改成失败。
- 全树同名字段删除/改写、默认降档/升档、用户提示词/WAF 字串清洗、文本猜工具、未知工具自动授权；schema literal 必须保真。
- 无凭据的“真实通过”、公开模型目录验证 API key、以外仓测试数或作者实测注释替代本仓 operation receipt。
- 用官方本地 Ollama 证明 Cloud、用 Build 证明 Grok direct、用桌面产品配置证明 Buddy CLI、用 Kiro 证明 Amazon Q、用旧 GeminiCli 证明 Agy。
- 桌面/Tauri/UI/MCP/skills/session-manager 迁移、整仓同步、把外部 checkout 变成测试 oracle 或生产依赖；没有测量先改 WS/HTTP/Bun 传输架构。

### 25.10 本轮交付检查

本次只追加本节。研究输入、参考快照、全部账号矩阵、逐类比较、五个具体修复卡、文档/证据工作、条件研究、依赖/验收/不采纳项均已集中于此；没有改动 Provider 实现、契约 JSON、生成代码或参考仓。

本轮实际执行的文档检查：

- `node scripts/audit/audit-docs-index.mjs`：通过（68 文件 / 353 链接）。
- `node scripts/audit/audit-provider-coverage.mjs --check`：通过，已有资产/coverage 与生成源一致；这不否定 25.4.14 指出的旧生成说明需要后续修订。
- `git diff --check -- tokenswitch-client-enhance.md`：通过。
- 独立清单检查：29 个 ProviderType 的 61 个 App Surface 逐行与 requirements 一致；93 Profile / 29 driver / 20 coding-plan / 4 隐藏 Web Profile 数量一致；16 个逐类小节及 7 个行动卡无遗漏/重复。
- 与研究开始时 1229 个已跟踪/未跟踪、未忽略文件的 SHA-256 清单比较：仅本计划文档变化，原 5231 行前缀逐字节保留；512 个代码/构建输入不变，无新增或删除仓内文件。原有脏工作树和未跟踪 R6 文件均保留。

本轮未运行 Rust 编译/产品测试、参考项目测试、真实 OAuth/推理、UI 自动化、smoke/readiness、部署、commit 或 push。后续实施卡和真实验收矩阵全部保持待执行；上述结果只证明本次文档交付与研究范围，不证明五个缺口已修复。

<a id="enhance-r7-implementation-20261127"></a>

<a id="enhance-r7-implementation-20261127"></a>

## 26. R7 逐类实施与 review（2026-11-27，离线完成）

执行用户的新授权：按 §25 全部计划逐类落实，每类完成实现、相应验证和 review 后进入下一类；所有选择采用受审的推荐方案。禁止 UI 自动化与部署测试。不覆盖已有 R6 和其他未提交修改，不自行 commit/push。条件能力按原卡的证据要求研究，不能用参考实现存在或本地 fixture 冒充真实上游接受。

本轮起点 HEAD 为 `848be22958ee1499d02ce374f571b0241b558dc3`，研究后的工作树为实际基线；开始时 1229 个仓内非忽略文件的内容摘要保存在 `/tmp/cc-r7-implementation-start.json`，被本轮修改的原文件另存 `/tmp/cc-r7-start-files` 供差异核对。§25.10 是规划交付时点，不代表下列实施已完成。

| 类别与顺序 | 条目 / 范围 | 当前状态 |
| --- | --- | --- |
| 1. Kiro / Amazon Q（共用 CodeWhisperer 协议，身份仍独立） | KI-01 origin 保真；AQ-01 目录所有权/并发/失效 | 本地实现/review 完成：首轮专项 17；§26.4 凭据隔离 1、Q 29、Kiro 286、独立容量 1 均通过（重叠）；真实验收保持待做 |
| 2. Kimi | KM-01 源控制；NATIVE-01；KM-02 站点研究 | 本地实现与 review 完成：专项 8、Kimi 61、adapters 144、transforms 128、stream 103 均通过（重叠）；两个条件项按证据研究退出 |
| 3. Trae | TR-01 目录撤权；旧三项 SOLO 门禁复核 | 本地实现/review 完成：新专项 12、完整 Trae 81（重叠）通过；原三项 wire 门禁维持，真实验收待做 |
| 4. 隐藏 Grok/Perplexity Web Session | WEB-01 请求预算；WEB-02 增量流研究 | 本地实现/review 完成：新专项 10、Web 关键字回归 38（含管理员会话且与专项重叠）通过；WEB-02 按证据研究退出，四 Profile 仍 hidden / live_pending |
| 5. DeepSeek Web / API | NATIVE-02 的 API Responses 部分；既有 Web 边界 review | review 完成：DeepSeek 34 项通过；API Responses 缺独立接受回执和完整生命周期合同，按 reviewed_gated_no_wire_delta 退出 |
| 6. Ollama Cloud | NATIVE-02 的独立 Cloud 端点研究；现有 Chat review | review 完成：Ollama 36 通过 / 1 live 忽略；官方云透传为 daemon 签名 rail，未证明本项目 API key 接受性，条件项研究退出 |
| 7. Antigravity / Agy / Gemini | GM-01 需求与协议门禁；两条 OAuth rail 与官方 key 分开 review | review 完成：Antigravity 166、Gemini 192 通过（重叠）；Interactions 缺当前三 App 独立场景和匹配身份，条件项研究退出 |
| 8. Claude、Codex、Copilot、Cursor、Grok、Qoder、Buddy、Zen、其他静态计划 | 按 §25.4/25.7 逐类 review 已有实现/证据；无新反例不重写 | 逐类 review/回归完成，见 §26.10；无新协议反例，不重复实施旧计划或开放旧 gate |
| 9. 文档与证据 | DOC-01；EVID-01 全类型/Surface/rail 对账 | 完成：29 类型/61 Surface、93 Profile/29 driver/101 绑定均分类；23 账号=17+6；242 观察为 233 fixture/9 历史/0 live；最终整体检查通过 |
| 10. 整体 review | 当前冻结输入的全量后端/契约/资源验证及最终逐项完成性审计 | 离线完成：Rust 4918/7 默认忽略、Node 2217、后端 smoke 13、本地 API smoke 10/10；最终严格检查通过，readiness 保持 blocked_inputs，见 §26.12 |

### 26.1 Kiro / Amazon Q：反例阶段

已核对当前 `PROTOCOL_EVIDENCE.md`、coverage 与 §25 的提交态研究。新反例仅使用 Server 自己的 loopback fixture：三入口 × 流/非流 × IDE/Kiro CLI/Amazon Q CLI 截获正式请求，检查工具参数、schema literal、业务引文与协议 origin；另覆盖合格 401 的同账号单次恢复。Amazon Q 冷目录以并发调用统计实际上游查询数。此时尚未修改生产 origin 或目录缓存，不提前记录测试通过。

旧逻辑候选使用独立 `/tmp/cc-r7-target`、离线依赖和无 debug-info 的 dev/test profile 构建。有效红灯是 `/tmp/cc-r7-kiro-red3.log`：1 通过 / 5 失败。IDE 已跑通三入口 × 流/非流；Kiro CLI / Amazon Q 的普通与恢复四项都在第一个 Claude 非流场景捕获业务工具参数被改写，不能据此声称红灯已跑到其余组合。冷目录并发实际查询 8 次，期望 1 次。输入清单 `/tmp/cc-r7-kiro-red3-inputs.json`，候选二进制校验 `/tmp/cc-r7-kiro-red3-binary.sha256`。

早期 `/tmp/cc-r7-kiro-red.log` 的线程栈溢出，以及 red2 中 Axum Json extractor 不接受 AWS `application/x-amz-json-1.0` 导致的 415，均排除出产品失败证据。后者改为读取原始 Bytes 后解析，正式 forward future 装箱，测试栈明确设为 32 MiB。首次 check 的 Map `pointer_mut` 编译错误已修复，check2 编译通过。green1 主动停止、green2 的两个测试/实现编译错误同样不计产品成绩；green3 输入已重新冻结。当前没有真实账号调用或 UI/部署测试。

### 26.2 Kiro / Amazon Q：实现与逐项 review（本地完成）

KI-01 只改 `conversationState.currentMessage.userInputMessage.origin` 与直接历史 userInputMessage 的 origin；保留 CLI 既有 continuation/modelId 规则，工具参数、schema、结果及引文保持业务原文。IDE 不参与 CLI 转换；恢复再次使用同一窄转换。

AQ-01 使用共享不可变目录及独立父预算 owner，缓存、请求、flight 结果共享 payload；数量 128、可选目录总计 32 MiB、活跃发现 key 64，等待者单独计费。fresh 5 分钟 / stale 24 小时保持不变；保留 2 MiB/16 页/1000 模型边界，发现分页使用同一 deadline。父预算默认仍为观察模式，只有配置进程预算才启用总额硬拒绝，不宣称这些逻辑估算等同 RSS。可选缓存留存失败不拒绝已计费的当前结果；必需发现资源拒绝映射既有本地 503，不刷新或隔离账号。

同 key 的并发调用共享成功和失败；最后调用离开即清除完整结果，下一独立调用可重试。review 发现最后 lease Drop 与新 lease 加入的竞态后，用户计数与结果清理由同一把同步锁保护；索引锁内不等待网络。撤销先标记 active flight，再删除目录，完成中的旧结果不能重新发布。权威认证/格式失败删除同 scope stale，后续暂时故障不能复活它。

目录 scope 增加 Account incarnation；state 在发现/刷新后复核完整目录身份，账号删重建即使两种 generation 相同也必须拒绝旧结果。普通立即提交和 native refresh 成功/恢复提交均撤销 Amazon Q 旧发现；不改其他账号的协议。生产发现保留原来 401/403 可尝试同账号刷新一次的行为，生成恢复仍按既有合格 401 合同；没有借本卡悄然扩大生成重试。

新增资源/生命周期用例覆盖 count/字节独立淘汰、lazy expiry、可选留存拒绝、flight 上限、取消等待者、最后 payload owner 释放、并发失败共享后重试、精确 stale、认证/畸形撤权、重复分页/超页/超模型/超体积、共享分页 deadline、同 ID 重建下的 state 正式目录调用。独立进程容量反例以 `TOKENSWITCH_PROCESS_MEMORY_BUDGET_MB=1` 显式执行通过：正式 forwarder 返回标准本地 503，目录/生成/刷新网络数均 0，不标记需重登录。

最终候选新专项 **17 通过 / 1 默认忽略**；Kiro 关键字回归 **286/286**、Amazon Q **28 通过 / 1 默认忽略**；独立进程显式容量 **1/1**，这些过滤器重叠，不能相加为独立总数。三 rail 的三个生成入口 × 流/非流均已完整跑通，两条 CLI 的同账号恢复各覆盖六种组合。日志分别为 `/tmp/cc-r7-kiro-final-build.log`、`/tmp/cc-r7-kiro-regression.log`、`/tmp/cc-r7-amazon-q-regression.log`、`/tmp/cc-r7-kiro-final-capacity.log`。

501 项 Rust/Cargo 输入摘要 `2a7a5fdb68b938f0865b88d73f1b3d35be4aa2ffb331bf61bbf1b521a22281bd` 编译前后无漂移；二进制 SHA-256 `351731353f54d3bb98a40370751d6ec4b313d0779373a64e61b36dc32cdfdf6e`。这只标识本类别候选，不是所有类别完成后的整仓集成证据。严格 all-target Clippy、cargo fmt、全部 src/include rustfmt、Phase0 再生成/检查及 6 项测试、coverage、UI 类型矩阵静态检查通过。完整后端审计首轮 2215/2216，失败为独立测试文件的 HTTP 工厂边界；改用统一 direct-client 后重跑 **2216/2216**。追加本轮操作记录后，conformance 与对应操作证据测试另行通过。

`assets/contract/r7-kiro.json`、`assets/contract/r7-amazon-q.json` 记录真实执行的输入/二进制/日志摘要、测试场景及本地政策；操作视图新增 32 条对应 rail/入口/流式/恢复/容量/发现观察，现为 **46 条 = 9 historical + 37 fixture + 0 live**。已有粗粒度 gate、Registry/requirements 和 live_pending 不变。逐项 review 留存 `/tmp/cc-r7-kiro-review.md`；没有 UI 自动化、部署、真实账号、commit 或 push。

### 26.3 Kimi：源控制实现与条件能力研究（本地完成）

旧逻辑候选 `/tmp/cc-r7-kimi-red.log` 六项均失败，其中五项可作局部行为观察：关闭+effort 与数字 effort 被接受并发包；正预算被离散化后接受；准备后的 effective 诊断缺失；零预算在某桥接后仍留在最终 body。后两项分别是诊断缺口和本轮规范化政策差异。各循环在首个失败处停止，不声称旧逻辑已经走完所有入口/流式组合。恢复项的 415 来自 fixture 把 OAuth form 当作 JSON 提取，明确排除；fixture 已改为先识别 token 路径，其余读 Bytes 解析。输入 `/tmp/cc-r7-kimi-red-inputs.json`；旧候选二进制 `f392acf35825c26ea6c4e3d4e650d2b4c81a575e157003fc15826caba126c561`。

KM-01 的实现只作用于 `kimi_code`：在通用格式桥前取得 Kimi SourceControls，再把同一结果投影到桥接输出。所有 effort 容器/类型、关闭与启用冲突、重复档位和输出 token 同义项冲突都在生成前拒绝。K3 的 minimal/low、medium/high、xhigh/max 可以按既有 canonical 映射合并；其他模型不借 K3 的等价关系吞掉两个不同档位。合法单值仍按原模型的最终映射，省略保留既有默认。工具参数/schema/default/context/replay 业务树不递归检查或清洗。

采用卡片推荐的严格预算边界：正的精确 thinking token budget 没有受审 wire 支持，明确 400 并引导选择 effort；零预算是关闭，Gemini `-1` 是动态启用，其他负数或坏类型拒绝。Gemini 的驼峰/下划线 generationConfig/thinkingConfig/level/budget/output-token 字段先逐一校验，不能被通用桥按优先级丢弃。requested/effective 沿用现有诊断字段，有限枚举、每次准备先清 effective，只从最终 Kimi body 填实际准备值。诊断仅反序列化控制 envelope，跳过 messages/tools/history，避免为观察增加完整正文副本；不声称已经上游执行。

新正式 fixture 覆盖 C 原生、O Chat、O Responses、G × 流/非流的冲突/类型/预算/输出同义项、合法别名、关闭、缺省、schema literal、Gemini 动态/零预算、固定设备的同账号恢复和诊断；另测非 K3 不混用 K3 alias。当前候选输入已冻结到 `/tmp/cc-r7-kimi-green1-inputs.json`，产品绿灯和最终 review 尚待回执。首次 Clippy 的新模块可见性错误已修；第二次 Clippy 通过后又作了窄的模型等价关系/轻量诊断调整，须按最终源重新验证，不能提前引用为最终通过。

NATIVE-01 / KM-02 的本次研究沿用 §25 冻结的 CLIProxyAPI `47f18e4d82bd72f7d2b5ecf5ede93e4837a4625e`，实际重读 auth/kimi.go、token.go、kimi_executor.go、helps/kimi_responses.go 和其测试；逐文件 SHA 保存 `/tmp/cc-r7-kimi-research.json`，后续资产须保留该 provenance。

| 条件项 | 已确认的提交态实现 | 仍缺的独立证据 / 本轮处置 |
| --- | --- | --- |
| NATIVE-01 endpoint 与身份 | helper 按 `.com/.ai` 拼 `/coding/v1/responses`；executor 574/708 两条直接请求均携带 Kimi 身份和设备 ID | 没有同站点/账号/模型/固定设备的独立目录与推理回执；当前正式请求仍走已声明的 Chat bridge |
| NATIVE-01 lifecycle | 参考接受 completed/incomplete/done；有 usage、compaction capsule 和 function/custom-tool output 重排 | helper 测试证明本地转换，不能证明厂商终态、encrypted reasoning、previous response、custom tools 与提交后失败合同；不能照搬其跨消息重排或扩大 replay |
| KM-02 `.ai` | auth.kimi.ai / api.kimi.ai 的 device/token/API URL 成套存在；参考从 metadata、名称及 suffix 推测站点 | 当前 Server 只有固定 `.com` 账号来源，缺独立 `.ai` 账户、issuer/tenant 与多操作接受性证据；不采用 suffix/文件名猜迁移，不自动换站 |

两个条件项按原卡允许的 `reviewed_gated_no_wire_delta` 退出：已完成这一轮研究处置，未实现或宣传 native Responses / `.ai` 新能力。重开须带新的独立同 rail 证据，不以本次 fixture、同一参考提交或重复文档充当接受性。没有真实账号、UI 自动化、部署或 commit/push。

Kimi 最终新专项 **8/8**、Kimi 关键词回归 **61/61**、adapters **144/144**、transforms **128/128**、stream transforms **103/103**；过滤器重叠，不相加为独立总量。合法控制与恢复各完整走完 C Messages/O Chat/O Responses/G × 流/非流 × 八种控制，恢复每种仅两次生成/一次刷新，并保持同一账号设备。冲突/类型/精确预算及非 K3 反例均为零生成/刷新；Gemini 动态/零预算和源字段 alias 专项通过，schema/default 业务字段未被控制校验改变。日志 `/tmp/cc-r7-kimi-green1.log`、`kimi-regression.log`、`kimi-adapters.log`、`kimi-transforms.log`、`kimi-stream-transforms.log`（后四者同 `/tmp/cc-r7-` 前缀）。

503 项 Rust/Cargo 输入摘要 `e59f505eb92b413f2679e24695338c2add297c577d5b43f166ad737dc12dad30` 在编译前后无漂移；同一候选 binary `e4b8b18391377c6ea3babc4a79858d9e52989f3c74993a22b430362cff06d9c8`。最终源严格 all-target Clippy 通过；完整后端审计 **2216/2216**，新增操作记录后对应审计 **9/9** 及 conformance、coverage、Phase0、UI 类型静态矩阵、docs index、diff whitespace 均通过。最终源 cargo fmt 与全部 src/include rustfmt 均通过；没有使用历史格式结果替代。

`assets/contract/r7-kimi.json` 保存 KM-01 场景、参考对象哈希、实际执行日志摘要和两个条件研究退出；操作视图新增 54 条后为 **100 条 = 9 historical + 91 fixture + 0 live**，没有提高任何粗粒度 gate 或宣称真实厂商接受。逐项 review `/tmp/cc-r7-kimi-review.md`。当前只是第二类别完成，其他类别和整体集成仍待落实。

### 26.4 Amazon Q 凭据 key 补审（本地完成）

Kimi 类别完成后的缓存复审发现，AQ key 除 auth/token generation 外还应包含实际 Bearer 指纹：同 generation 的实际凭据替换，不应依赖失效回调是否已经执行来隔离目录。新增 SHA-256 固定长度指纹；不保存明文 token，不改变认证/分页 wire、TTL、缓存数量或身份选择。原 state 失效和最终完整身份围栏仍保留。

新增正式 discovery fixture 在不调用 clear 的情况下，用相同账号、incarnation、两个 generation 和 Provider scope，依次用不同凭据读取两个目录，再回到旧凭据；必须两次 HTTP、互不复用目录，旧凭据只能取回自己的 Arc，最后 owner 回零。这是本轮补审新增的回归，不冒充最初 red3 已执行过的场景；旧 key 缺字段的判断来自已核对源码。当前输入 `/tmp/cc-r7-aq-identity-inputs.json` 已冻结，补审 green/专项/格式与证据尚待回执。

补审新用例 **1/1**、Amazon Q **29 通过 / 1 默认忽略**、Kiro **286/286**、独立父预算容量 **1/1**；过滤器重叠。最终源严格 all-target Clippy、cargo fmt 和全部 src/include rustfmt 通过。503 项 Rust/Cargo 摘要 `9434ed2bb0eaf887c20a0d53d57ac3eed60da35a9f2724cad1fac9403de577cf` 编译验证后未漂移，binary `a259a43a5ea07043ef13f7a33e0abec99d3ddea29514afc4e74f0c838f3ef7c0`；日志均为 `/tmp/cc-r7-aq-identity-{build,regression,kiro,capacity,clippy}.log`。独立资产 `assets/contract/r7-amazon-q-identity.json` 保留这次后续发现与执行，不覆盖首轮历史快照。操作证据新增一条 discovery 观察后为 **101 = 9 historical + 92 fixture + 0 live**；generationRequests=0，不把两次目录请求写成生成。state 没有新增 writer，既有失效和最终身份复核保留；没有 UI 自动化、部署、真实账号或提交推送。

### 26.5 Trae CN prepared 目录围栏（本地完成）

已按 Trae/AGENTS 首选及 §25 冻结的 Hub `f7b75787680c7aded6b277aee05ddfc7fbac4ba8` 核对既有边界，不运行参考仓。新 Server fixture 直接使用正式 state.prepare_trae_runtime → 同 scope 目录操作 → 正式 send_trae_generation。旧生产路径 **2 通过 / 4 失败**：empty、capability、invalidate、A→B→A 均在首个 CN SOLO/Claude 场景实际发出一次生成，期望零；这些失败短路，不声称已经走完 CN raw 或其他 App。equal 重新发现与 Intl 无认证目录的正向用例走完各自矩阵。日志 `/tmp/cc-r7-trae-red.log`，输入 `/tmp/cc-r7-trae-red-inputs.json`，旧 binary 摘要 `/tmp/cc-r7-trae-red-binary.sha256`。本类原文件备份 `/tmp/cc-r7-trae-start-files`，保留此前 Kiro/Q/Kimi 与 R6 的所有改动。

实现为独立 epoch owner + 弱 payload 比较：可选 payload cache 仍为 128/32 MiB，发现 flights 64，撤权 scope index 另限 256；只在真正活跃的 snapshot 存在时保留其撤权通道。显式失效、内容替换与空集撤销旧 epoch，A→B→A 新建 owner，不能复活旧 flag。内容相同则共享原 data/epoch，新的 snapshot 有自己的发现时间，原 prepared 的 TTL 不被改写。缓存淘汰不是授权撤销，弱比较不保留第二份完整目录；最后 payload/epoch owner 才释放各自父计费，稀疏索引按访问懒清。

fresh prepared 仍按自身 8 分钟时限，只有既有 transient fallback 创建的 stale snapshot 才按原发现时间最多 24 小时许可；不把整个产品强制为 fresh-only。CN 在 payload 准备前及真正 mark_sent/network poll 前检查同一 lease；catalog 变化不触发新生成重试。已发请求继续走既有身份/终态/取消/usage 处理，不因新增目录检查抹掉已观察用量。Intl 改用独立且计费的语法快照，不参与 CN 目录 epoch/授权；仍须明确模型和原身份围栏。权威成功但目录格式解析失败时，state 显式撤销该 scope 后返回原非重试错误。

新增资源/生命周期回归覆盖可选 payload 淘汰和超上限留存拒绝后的撤权、相同目录再发现与各自 TTL、stale 硬到期、256 scope 硬边界及 owner 释放、父预算已满时相同 data 复用与不同替换失败后的撤权、取消未缓存 snapshot 后 payload/index 释放。首次 check 通过；state writer 行为已复审，Phase0 清单再生成/检查及六项测试通过，数量仍为 19 writers。505 项 Rust/Cargo 当前候选 `/tmp/cc-r7-trae-green1-inputs.json` 已冻结，新专项与完整 Trae 回归/最终 review 尚待结果。

首个 green 候选 **10 通过 / 2 失败**；两项资源 fixture 缺 `display_config` 而被解析器过滤，后续已补全并断言 capabilities 存在，排除为产品失败。最终 green2 **12/12**，其中六个正式准备/发送用例完整走完两条 CN rail × 三 App 以及 Intl 的三 App 正向矩阵；四个撤权场景均零生成。disabled 的目录过滤由既有 `trae_catalog_keeps_visible_models_and_authoritative_empty` 与新 empty prepared 围栏联合覆盖，不虚构另一次 disabled HTTP 观察。完整 Trae **81/81** 包括四入口 × 流/非流 × 三 rail、两轮工具、图片边界、队列/idle/取消、同身份恢复、usage 及 R6 三项否定门禁；新旧过滤器重叠。

最终源 strict all-target Clippy、cargo fmt 与全 src/include rustfmt 通过；完整 Node 后端审计 **2216/2216**、Phase0 再生成/检查及 **6/6** 通过，追加观察后的操作证据审计 **9/9** 和 conformance 单独通过。505 项 Rust/Cargo 摘要 `c36cc58ad46883c48f34a184ed6ca75cd209d1555847d458fd5fba64bf735983` 编译/验证后无漂移，binary `289a771ca4050c00a0e360f2749ce64ae1b71c534b6ef478c9484a2f82abeda8`。日志 `/tmp/cc-r7-trae-{green2,regression,clippy-final,node1,phase0,operation-evidence}.log`。

`assets/contract/r7-trae.json` 保存首轮有效红灯、fixture 纠正、最终输入/二进制/日志摘要及本地策略。操作视图新增 **33** 条 native prepared-send 观察，共 **134 = 9 historical + 125 fixture + 0 live**；stream 未独立观察者保持 null，不拿原生 SSE 外观猜下游 stream。R6 三个 SOLO wire 条件仍无新增独立材料，按 §25.6 原研究退出保留，不重新打开新方言、function 映射或图片。逐项 review `/tmp/cc-r7-trae-review.md`；无 UI 自动化、部署、真实账号、commit/push。接下来进入第四类别，整体集成仍待所有类别完成。


### 26.6 隐藏 Grok / Perplexity Web Session：请求预算与增量流研究（本地完成）

**有效反例**：旧正式转发路径 0 通过 / 3 失败，分别为源解析工作集、响应工作集及返回 Bytes 的 owner。每个循环只到首个 Grok/Claude/非流式就失败，不能把红灯扩大为已走完其余矩阵。首个 no-run 编译漏传两个原单测参数，另一候选在内嵌 JSON 夹具 review 时停止编译；两者均不列入产品红灯或执行通过数。

**实现**：按 committed RuntimePlan 的真实 Driver 在 Claude/Codex pinned 与 Share 入口解压前启用预算，保留原类型规则；不把所有普通 Claude API-key Provider 扩进预算范围。解析合并为一次，prepared canonical request/selection 和诊断副本持有预留；翻译前按工作集预留，序列化先精确计数，出站 Bytes 的 owner 交给 reqwest/计时生命周期。严格 reader 在复制前计费当前 transport chunk 与增长后的 Vec，保留 first-byte/idle/total 和原 body/frame/content-type 上限。

Perplexity 的 retained accumulator 在稀疏 `/chunks/4096` 展开前计费 Vec；double-encoded FINAL JSON 的外层/内层分别扫描结构并预留，不能借“字符串中的标点不计结构”的通用估算漏过再次解析。未知 diff 字段沿原规则忽略，不新增权限。最终 JSON/SSE 先在已预留工作集内构造原协议 Values，计算精确 wire 长度后直接写一个 Vec；所有 clone/slice 到最后 owner 释放才归还计费。逻辑估算不是 RSS；进程父预算仍默认仅观察，配置后才硬限制。

本地容量统一为既有 503 / `tokenswitch_request_memory_exhausted`、`memory_capacity` / InternalError，不计 Provider 健康失败、不失效凭据、不触发重导入或重试。native dispatch 处明确记录 Sent；输入/翻译拒绝为零生成，响应/输出容量最多该次原始生成。401/403 的独立显式重导入策略保持。四 Profile 仍纯文本、hidden/experimental；`count_tokens` 本地估算且零上游，buffered stream 和 estimated usage 未扩大。

**最终验证**：新增 **10/10**；Web 关键字回归 **38/38**，该过滤器包含管理员会话测试且与专项重叠，不相加。矩阵覆盖两供应商 × Messages/Chat/Responses × 流/非流；另有 pinned/Share 压缩输入、两个请求共父预算、非终态响应已持有后取消、解析错误、翻译容量、本地 count_tokens、响应 clone/slice 最后释放，以及严格终态已验证后才输出容量拒绝。稀疏/内嵌 JSON 在预算充足时用同一有效协议成功，避免拿坏帧冒充资源反例。容量后同凭据的新独立请求成功，不重试原生成。

507 项 Rust/Cargo/build.rs 输入摘要 `c2c325c28fe909f444027ff21fda95e3d58cc1b378f5604b0579f76c67f8bce4`；测试二进制 `b8a9620fa5aae9d3daf96aeb354c21207ec49b5afc61d37b30dd983041535d21`。严格 all-target Clippy、cargo fmt、全部 src/include rustfmt、Phase0 检查及 6 项测试通过；后端 Node **2217/2217** 在新增操作索引前通过，登记后操作证据 9 项与 conformance 再通过。当前索引 **242 = 9 historical + 233 fixture + 0 live**，新增 108 条只记录实际 App/Surface/stream/生成数，不提升 11 个原粗粒度 driver 门禁。资产 `assets/contract/r7-web-claude.json`、`r7-web-codex.json`；日志 `/tmp/cc-r7-web-{red,green3,regression,node2,clippy,operation-evidence}.log`；review `/tmp/cc-r7-web-review.md`。

**WEB-02 研究退出**：重新读取 OmniRoute `443d66996d69d7ecf887fd61158404a3cca1b192` 的 Grok executor、Perplexity executor/protocol，逐文件 hash 存资产。Grok token 与最终 fullMessage 需要独立一致性规则；Perplexity 按最长重建长度切 delta，没有证明前缀不被最终快照替换，且参考允许无 COMPLETED 的 EOF 回退。start/enqueue 循环没有建立本仓要求的有界 demand/取消/strict EOF 合同，也无匹配 Cookie/账号/模型的独立接受回执。因此按原卡允许规则 `reviewed_gated_no_wire_delta`，保留严格缓冲；不以切 Bytes 声称真正增量流。历史来源检查器的 `--check-sources` 要求当前 HEAD 等于旧 pin，因 OmniRoute HEAD 已前进而失败；未改参考仓，独立从两个冻结提交读出的 **10 个 Git 对象 hash 全部一致**，不能将该对象检查写成旧 checkout 检查器通过。


### 26.7 DeepSeek Web / API：逐类 review 与 Responses 研究（完成，无 wire 变更）

冻结 OmniRoute `443d66996d69d7ecf887fd61158404a3cca1b192` 的 DeepSeek registry、Base/DefaultExecutor/dispatch、Web executor 及 URL/Headers、reasoning policy 测试，逐文件 hash 保存 `/tmp/cc-r7-deepseek-research.json`，最终并入条件研究资产。registry 确有 `https://api.deepseek.com/responses` + Bearer 与独立 Anthropic `x-api-key` 路径，DefaultExecutor 的回归断言也覆盖相同 URL/headers；这只证明参考路由代码，不是匹配本站 API key/模型的接受回执。参考对非 OpenAI Responses 去除 opaque reasoning 字段的测试不能证明本仓 encrypted reasoning/续接可保真；完整 terminal/incomplete/usage/custom tools/续接身份合同仍缺。因此 NATIVE-02 的 **DeepSeek API 子项独立 `reviewed_gated_no_wire_delta`**，保留 Claude `/anthropic/v1/messages`、Codex Chat bridge，不做 404 后切端点，不从 Web account 借凭据。

Web 链重审 `accounts/managers.rs`、`deepseek.rs`、`deepseek_runtime.rs` 及正式 forwarder：仅导入 bearer，Claude-only；固定网页 origin，受限 PoW、30 分钟 session、256 scope / 64 flight 及父预算，nonce/工具 allowlist、strict terminal、合格同 scope session 重建与 401 无重建政策保持。参考密码/自动 refresh/fake Cookie 不是本仓漏实现的 OAuth 能力。未发现新的已支持路径反例，不重写现有执行器。

当前同一二进制 DeepSeek 过滤 **34/34** 通过，日志 `/tmp/cc-r7-deepseek-review.log`；包含 Web/静态 API 相关回归，不表示原生 Responses 已测或 live 通过。测试二进制与输入摘要沿 §26.6，条件研究不提升任何 Profile/driver 门禁。


### 26.8 Ollama Cloud：Chat review 与独立 Responses 云证据（完成，无 wire 变更）

冻结官方 Ollama `b68b112bd8868d6278250d7d4bdfafa5cbf035c8` 的 routes、cloud_proxy、其测试、Responses 与 effort 源码，另核对 OmniRoute `443d6699` 的 Cloud registry；hash 保存 `/tmp/cc-r7-ollama-research.json`，最终并入条件研究资产。本次重读确认不应简单写成“只有本地实现”：`server/routes.go:1925` 确有 `/v1/responses` 的 `:cloud` passthrough，`cloud_proxy.go:180–215/372–385` 可保留路径转到 `https://ollama.com:443`，但会用 daemon 的 `auth.Sign` challenge 覆盖 Authorization。这个签名身份与本项目 Provider-owned API Key/Bearer 不是同一 rail，没有匹配当前 key/模型及完整生命周期的独立接受性证据。

本地 Responses 还明确 `PreviousResponseID=nil` / 不存响应（1329/1354 行），所谓 native `encrypted_content` 按明文处理（57–61 行），不能当作 opaque reasoning/续接合同的 oracle。OmniRoute Cloud registry 独立声明 Chat `/v1/chat/completions` 与 tags，不能填补 API-key Responses 的终态/incomplete/custom tools/usage 合同。因此 NATIVE-02 的 **Ollama Cloud 子项独立 `reviewed_gated_no_wire_delta`**；不因 DeepSeek 的 endpoint 或本地 daemon 的成功而升 gate。

重审当前 `ollama.rs`、`domain/providers/ollama_cloud.rs`、clients 与正式 forwarder 夹具：固定云 key 所有权、模型/profile/usage 各 section 状态、明确模型、effort 规范和冲突校验、thinking/tool/history 与 `finish_reason + [DONE] + EOF` 保持。无新反例，不重写既有 Chat 执行器，不引入 daemon 身份、本地硬件/拉模型或云本地 fallback。当前同一二进制 Ollama 过滤 **36 通过 / 1 忽略**；忽略项为明确需要 `OLLAMA_API_KEY` 的真实 usage 测试，未执行且不算通过。日志 `/tmp/cc-r7-ollama-review.log`，来源/二进制沿 §26.6；Cloud Responses 未实施，真实模型/权限仍 live_pending。


### 26.9 Antigravity / Agy / Gemini：逐类 review 与 Interactions 研究（完成，无 wire 变更）

GM-01 重新读取 CLIProxyAPI `47f18e4d82bd72f7d2b5ecf5ede93e4837a4625e` 的 Gemini executor、Interactions sanitization、continuation state 与两工具轮次 fixture；hash 保存 `/tmp/cc-r7-gemini-research.json`。这是真实存在的独立 provider/executor：`gemini-interactions` 通过 `x-goog-api-key` 访问 `v1beta/interactions`，另有 `previous_interaction_id` / `environment_id`、revision、tool input ID 与签名规则。参考 loopback 回归可证明转换和 continuation 代码，不能替代匹配订阅身份/模型的接受性。

当前 Server 三 App Router/requirements 只承诺已列的 Messages/Responses/Chat、Gemini generate/stream/countTokens 等；未找到当前 App 消费 Interactions 环境/资源生命周期的独立需求。它也不是现有 Antigravity IDE/Agy CLI OAuth rail 的同义名。若未来进入，应独立设计 Profile/driver/route/修订、Share/principal/账号代次绑定的 continuation、环境资源生命周期及父预算，而非把 previous interaction ID 写进普通 Gemini 历史。按原卡无明确场景允许退出的条件，**GM-01 为 `reviewed_gated_no_wire_delta`**；不新增 requirements，不恢复退役 GeminiCli，不以同厂商共享凭据或签名。

现有 IDE/Agy 两 rail 及官方 Gemini key 分别复核 endpoint/client/project/version、catalog/quota、signed thinking/工具/grounding、countTokens、usage、TOS/429/terminal、首语义与取消 owner。R6 的实际响应 ID、仅确定 ID 才继承工具名及未知无名续帧拒绝保持；没有新独立证据，不反向开放启发式补名。当前同一二进制 Antigravity 关键字 **166/166**、Gemini 关键字 **192/192** 通过，后者也含其他供应商的 Gemini 桥接，两过滤器重叠；不能算作新 Interactions 夹具或真实通过。日志 `/tmp/cc-r7-{antigravity,gemini}-review.log`，本类别不改 wire 或可见性。


### 26.10 其余供应商与静态轨道：逐类 review（本地完成，无新增 wire）

本轮以 §25 已冻结参考与当前实际源码复核，不用同一参考提交重新打开 R6 已退出的研究。各类当前源文件 hash、既有资产引用、实际过滤器/日志 hash 与限制保存在 `assets/contract/r7-existing-provider-review.json`；使用的 Rust/Cargo/build.rs 输入与二进制同 §26.6。下列都是实际回归成绩，过滤器会包含其他供应商桥接或同模块用例，**不可相加为独立总数**，也不表示列内每个模型/地域/账号都已真实调用。

| 类别与独立 rail | 当前复核及保留边界 | 实际回归 |
| --- | --- | --- |
| Claude API key / bearer / OAuth，native/bridge | Messages/count_tokens、最终 CCH/beta、thinking/工具/缓存 usage、thread 与 strict terminal 均已有；API key/bearer 不借 OAuth refresh。Advisor opaque owner 维持原研究退出 | `claude` 370 通过 |
| OpenAI API key / Codex OAuth，HTTP/SSE/WS/fallback | 客户端协商与最终身份完成后才生成闲置 WS cache key；发送不确定不重放、合法 incomplete、interrupt ACK/已完成 ID/账本围栏保持。这是专用 WS 复用，不能泛称业务 HTTP“连接池” | `codex` 565 通过 / 1 opt-in loopback measurement 忽略 |
| Copilot github.com / GHES | 目录 supported_endpoints 和完整 descriptor、TTL、实际短期 token/双代次/origin 发送前复核；长期 GitHub token 不送推理，不依模型名称猜端点 | `copilot` 76 通过 |
| Cursor OAuth CLI / API-key SDK | 分开交换身份与 Driver policy、h2/KV/停放与同流工具续轮、冷恢复、image/取消/owner；自然语言标记不授予 builtin/工具权限 | `cursor` 373 通过 |
| Grok direct OAuth、媒体、Build gated | 仅直接已知协议 item 的 ID 清理，业务 schema/arguments/results opaque；搜索/媒体/任务代次/严格终态与发送不确定政策保持。Cookie Web 独立于该 rail；Build 完整身份和模型级 cooldown 研究不重开 | `grok` 313 通过 |
| Qoder PAT / legacy import，CN/Intl | 精确模型 key/scenario/目录 lease，源 controls 与关闭/精确预算拒绝、四入口/工具历史保持；新版嵌套目录/CLI wire 维持原 oracle/gate | `qoder` 193 通过 |
| CodeBuddy / WorkBuddy × CN/Intl | product/site/login-platform/受审 CLI 身份、目录 epoch 的 A→B→A 围栏、pre-Sent 与已发送 usage 区分、同凭据恢复、官方 quota 扫描完整性保持；完整身份扩展缺新证据仍 gated | `codebuddy` 224，`workbuddy` 19 通过；显著重叠 |
| Zen public/free | 三协议 decoder、reasoning/source controls、目录/冷却/并发、父预算、受限续写和逐 owner；保持独立每请求 Bun，不凭参考先改进程复用 | `opencode_zen` 99 通过 / 3 默认忽略；另显式 pinned Bun 合同 2/2 通过 |
| Bedrock AKSK/session token / bearer | 两个 typed Claude driver 已有请求/响应与 SigV4/Converse/EventStream 合同，bearer 正式 loopback 及 owner/CRC/terminal/cancel 回归保持；AWS 实际权限待验收 | `bedrock` 27 通过；与静态合同重叠 |
| 26 个静态 Profile、20 个 coding-plan Profile | 固定 origin、认证 carrier、模型/route、地域/产品不混用；额度凭据角色不能作生成 key。Kimi key 与 OAuth、百炼 CN/Global、智谱 CN/Global、MiniMax CN/Global、火山、MiMo 默认/SGP 分开 | `static_` 37，`coding_plan` 29 通过 |
| OpenRouter / NVIDIA | 公开目录不等于 key validation/生成权限，推理探针/额度 key-info 与 catalog 角色分开；不根据外部注释或名字推定工具/vision | 各关键字 3 通过 |
| retired GeminiCli / legacy reader | 只读 metadata/tombstone 不授予登录、绑定或推理；Interactions 不恢复退役账号 | `retired` 17 通过 |

Zen 两项显式 Bun 合同使用现有本地 binary：版本 `1.4.4`、SHA `10702245766b225e70bbf6235fd6b47214fd94b4760d00ffaed8ab0df57ac235` 与 frozen runtime 一致；只验证 loopback 增量/未读取消及 metadata/429/header deadline，不运行真实上游。第三项 R6 压力 probe 没有重跑，历史 typed 504/probe exit 101 继续作为负向容量结果，不能声称当前吞吐或延迟已测。日志 `/tmp/cc-r7-zen-bun-review.log`。当前没有新能力或粗粒度成熟度升级。

8 个旧条件门禁（Advisor、Buddy 身份、Grok Build、Grok 模型限流、Trae 方言/function/图片、Qoder 新目录/CLI wire）没有新增独立证据，维持 §24/25.6 退出。Antigravity 的未知无名续帧是已实现保守拒绝，不退回猜名；其他既有方案不因“全部计划”而重复实现。


### 26.11 DOC-01 / EVID-01：全类型、Surface 与 rail 对账（完成）

`assets/contract/r7-scope-review.json` 是只读范围索引，不是新门禁或真实 receipt validator。它按当前 requirements / Registry / account helper 与 conformance hash 精确展开 **29 ProviderType / 61 个必需 App Surface、93 Profile / 29 driver / 101 Profile-driver 绑定**，列出每个 Profile 的声明操作、credential ownership、creation/visibility、原 coarse operation 状态和已登记的 scoped observation IDs；空 observation 集合明确为待验收，不自动填 fixture。自定义目的地、既有 legacy recipe、退役 reader 都单独分类，没有把声明支持等同于本次运行或厂商接受。

其中 23 个已登记账号是 **17 ManagedAccount + 6 MetadataOnly**；ownership helper 虽还列 Zen 为 MetadataOnly，但 Zen 不在 account_provider_types 这 23 项中，也无 OAuth 绑定。retired GeminiCli 的两个 existing-only Profile 不进入必需推理 Surface。`claude_auth` 有既有 bearer 兼容路径及明确 adapter fixture，没有同名 typed Profile；索引指向 `claude.legacy_compat`/显式 auth 合同，而不是凭空新增 Profile。20 个 coding-plan Profile 按各自产品/地域/推理与额度 credential roles 原样登记，4 个隐藏 Web Profile 继续 pure text/buffered/hidden/experimental。

每类 rail 的最低真实验收义务单列于该资产：API key/bearer/OAuth、native/bridge、Copilot 公共/GHES、Cursor CLI/SDK、Kiro IDE/CLI/Q、Buddy 产品×站点、Trae 三轨、Grok 文本/媒体/Web、Ollama 云 key/daemon 签名、DeepSeek Web/API、Bedrock 两种认证、各地域 Coding Plan 及 Zen region/model/wire 均不互相代替。未知实际账号/模型/客户端版本保持待验收；不把公开目录或 quota 成功当作生成成功。

`assets/contract/r7-conditional-research.json` 汇总 **6 个独立研究退出**：Kimi Responses、Kimi .ai、DeepSeek API Responses、Ollama Cloud Responses、Gemini Interactions、Web 真增量；全部依原卡规则 `reviewed_gated_no_wire_delta`，保留范围/来源 hash/缺失证据和当前合同。NATIVE-02 的两供应商分别取证、分别判断。没有为缺明确场景或匹配身份的候选添加新 driver、requirements、运行时 fallback。

DOC-01 已修改 coverage 生成源并再生成：Bedrock 两个 typed Claude driver 的实现/fixture/live 层次纠正，Codex/Gemini 没声明的组合不再笼统写 planned；账号数量和 Zen/retired 边界明确。R6“14 条观察”改为标明历史快照，当前总数从既有 conformance view 动态展示：**242 = 9 historical + 233 fixture + 0 live**。新增 108 条 Web 记录沿用原严格 validator；当最初 rail 标签触发 `cookie` 私密词禁令时改为公开 `web-session` 标识，未放宽校验。

所有 Rust 源、原 11 个粗粒度 gate、Registry 与 requirements 不因对账而改动。操作证据 9 项、coarse conformance、coverage `--check`、静态 UI 矩阵与 docs index 已在最终候选通过，见 §26.12。fixture 的三段旧候选来源摘要保持各自历史时点，不冒充后续整树构建；真实订阅/设备/OAuth/Router grant/模型权限仍为既有 live_pending 外部队列。


<a id="enhance-r7-final-review-20261127"></a>

### 26.12 当前整树集成与最终 review（离线完成）

**完成判定**：本次授权的 5 个确认修复 KI-01、KM-01、TR-01、AQ-01、WEB-01 已实现并逐类验证/review；AQ 另补实际 Bearer digest 的目录隔离。DOC-01 和 EVID-01 已对齐全部类型、Surface、Profile、driver 与 rail。6 个独立条件扩展（NATIVE-02 分两供应商）逐项有冻结来源、明确缺失证据和原卡允许的 `reviewed_gated_no_wire_delta` 退出。8 个旧门禁未凭同一参考重开；没有遗留必做的本地实现卡，也没有把研究退出说成新能力上线。

**冻结候选**：当前 HEAD `848be22958ee1499d02ce374f571b0241b558dc3` 的实际 dirty/untracked 工作树，1248 个非忽略常规文件摘要 `6f0b813368d6cf43400fca287f3f10c67aa5967ca0326777a6e7f69db64c0167`，清单 `/tmp/cc-r7-final-candidate.json`。全验证期间文件内容与 HEAD 无漂移，包含既有 R6 与本轮各类改动。验证完毕只回填本计划及 PROTOCOL_EVIDENCE 的结果说明，不修改构建监控的 src/assets/Cargo/web-dist 或测试断言。最终汇总 `/tmp/cc-r7-final-validation.json`，不是将 HEAD 提交当作整个工作树。

| 最终验证 | 实际结果 / 边界 |
| --- | --- |
| 完整 Rust：`cargo test --offline -- --test-threads=4` | **4918 通过 / 0 失败 / 7 默认忽略**：lib 4775、main 1、API contract 140、Cursor fixture 1、lease payload 1；doc-tests 0。不累加此前类别过滤数 |
| 首次完整运行与复验 | 原默认并发 lib 为 4774 通过 / 1 失败 / 7 忽略，失败是 Codex EOF 用例整个本地 fixture 的 500 ms 外层截止 `Elapsed`。同一最终二进制独跑 **3/3** 通过，4 线程完整重跑通过；产品代码和断言未改。保留首轮日志，不声称首轮全绿或把此测试当性能结果 |
| 默认忽略项的独立执行 | 当前最终二进制下 Amazon Q 1 MiB 父预算 **1/1**，pinned Bun 传输合同 **2/2** 显式通过；默认统计仍写 7 ignored。其余真实 Ollama usage、Codex measurement、Zen 压力和 100000-attempt SQLite 实验未运行 |
| 后端 Node 审计 | **2217/2217**；另后端 smoke fixture **13/13**。为 Server 自有本地夹具，不调用真实账号或执行参考仓测试 |
| 本地 API smoke | **10/10**：启动/health/version、静态 fallback、离线 setup、登录/API token、Provider/Share 创建。只用临时目录与本地端口；Router 固定 localhost:9 / allowOffline，故预期连接拒绝不是实际 Router 验收 |
| 严格构建/静态门禁 | 当前候选 strict all-target Clippy、cargo fmt、全部 src/include rustfmt 通过；142 项后端/语法/JSON/领域写入/Provider/文档静态检查通过，Phase0 6 通过。静态 UI matrix 只读校验，不执行 UI 自动化 |
| 操作与来源证据 | 11 个粗粒度 gate 未提升；242 操作记录=9 historical+233 fixture+0 live；三类新增资产、其余 review 与六项研究退出保持各自来源/二进制快照。旧 Web checkout HEAD 检查的失败与冻结 10 对象 hash 一致分别记录，不伪称检查器通过 |
| 离线 readiness | 实际 `status=blocked` / `verificationState=blocked_inputs`，本地 failures=0。`RUN_TESTS=0` 使其内嵌 local-contract gate 未执行，真实 Router/Share/Provider/OAuth 输入缺失，部署未执行；单独完整测试通过不改写该脚本原始结果 |

最终 Rust test binary SHA-256：`8ae138a72a80c9325d3b7fdf615e7447dc15173bd6d84e7bf15e18007baa4638`；本地 smoke server binary：`810faf56900e07160ffb054aba5b0d66445b36d805bc87d306bd03324a2c1370`。`build.rs` 监控整个 assets/contract 并注入 build time，最终汇总资产变化触发重新构建，故不能把 §26.6 的旧候选二进制 hash 冒充本次整树结果；两者分别保留。最终日志前缀 `/tmp/cc-r7-final-`，包括 `cargo-test-initial`、`cargo-test-threads4`、`clippy`、`node-audits`、`node-smoke-tests`、`api-smoke`、`static`、`phase0`、`readiness`。

**最终 review**：Registry/requirements 未增加未经证明的能力，Provider/Account/product/site 固定绑定保持；proxy 热路径经 state 控制面域方法，不新增直接 clients/api 依赖或跨 store 写入。原始工具业务字段、签名历史、使用量和已发送请求边界保真；缓存可选留存与 active owner 分开，撤权/失效、取消、父预算和最后 Bytes owner 有相应正式路径证据。预算是逻辑估算，不是 RSS 或吞吐测量。所有原 R6 dirty/untracked 与已有工作保留，未 reset、commit 或 push。

本轮**本地增强与整体 review 完成**；真实订阅账号、设备/刷新、模型 entitlement、Router/Share grant 及独立操作 receipt 仍在现有 live_pending 队列，未被本轮本地结果升格。遵守用户约束：不做 UI 自动化、部署测试或真实账号调用。readiness 未到发布就绪不等同于这些本地规划卡未处理，也不作为放开条件协议的理由。

<a id="enhance-r8-20261129"></a>

## 27. 全订阅账号反代对比与增强计划 R8（2026-11-29，仅规划）

### 27.1 先修哪条路径

以下排序对应提交 `d8224a4` 的研究基线。含交接改动的工作树优先级见[第 27.7 节](#enhance-r8-current-plan)。

优先修共享 Chat → Responses 桥。在同一个本地 Ollama Cloud 转发入口，模拟上游第二次使用工具索引 0 后，下游先宣布 `call_a`，最后却把两份参数拼给 `call_b`。另一个请求因长度上限截断，返回的响应是 `incomplete`，内部工具项却是 `completed`。客户端可能据此关联错工具结果，或把未收齐的参数交给工具。两项可以在本地独立验收，修复也能覆盖实际复用同一桥的其他 Provider。[协议分派与流状态](src/proxy/stream_transforms.rs#L163) · [Ollama 正式转发夹具](src/proxy/forwarder/ollama_r5_tests.rs#L315)

| 顺序 | 对象 | 应改变的可观察行为 | 验收入口 |
| --- | --- | --- | --- |
| P1・1 | 工具身份 | 相同 index、不同显式 call ID 各有独立输出项和参数 | Ollama Cloud → Codex Responses，然后用实际走 Chat 桥的 Buddy 账号复核 |
| P1・2 | 工具终态 | `length` 或失败时，半截参数不会发布为已完成调用 | Chat → Responses，覆盖 SSE、非流式 JSON |
| P1・3 | Buddy 刷新回执 | 明确失败的业务信封不会登记为成功轮换 | CodeBuddy、WorkBuddy 各自的 refresh 与 identity validation |
| P1・4 | Antigravity / Agy 回放 | 完整、唯一可配对的平行回执拆在相邻消息中时，仍能恢复同轮签名 | 原生 Gemini 形状与 Claude 转译后的 v1internal 请求 |
| P2・5 | Chat 桥的用量 | 后一帧只带输出计数时，保留先前报告的输入和缓存计数 | Chat → Responses、Messages，核对客户端和账本 |
| P2・6 | Codex 订阅错误 | 在首次业务输出前正确表达明确的余额耗尽。保持绑定和发送次数 | 原生 Responses HTTP/SSE，WS 同语义对照 |
| P2・7 | Kimi 套餐额度 | 能识别的比例窗口保留周期、分母口径与重置时间。无可识别窗口时表达未知 | Provider-owned Coding Plan 与 managed OAuth 的各自额度入口 |

第 1、2 项共用工具状态机，适合先后落地。第 3、4 项在各自的账号或回放模块内独立验收。第 7 项把可复现的解析差异与特定地域实际返回哪种套餐格式分开验收。每项的输入、对照与通过标准见 §27.4。§26 已修的 Kiro/Amazon Q 业务字段、Amazon Q 目录、Kimi 源推理控制、Trae 目录撤权和隐藏 Web 请求预算继续作回归基线。

<a id="enhance-r8-reference-set"></a>

### 27.2 调研对象、版本与证据

Server 取干净的 `d8224a4b124828675989ff817c68df329ae27ba5`。逐一进入 `/data/projects/proxy` 下的供应商目录，读取 Antigravity、Claude、Codex、Cursor、Grok、Kiro、Qoder、CodeBuddy、Trae、OpenCode 的目录级 `AGENTS.md`。Ollama 直接使用该目录内的官方仓。Gemini、GitHub Copilot、Kimi、Amazon Q、DeepSeek 没有同名推荐目录，按实际协议选取下列补充来源。Amazon Q 的专属目录与凭据规则用 Server 自身的实现和对照夹具核实。

下表计 **18 个不同源码仓**。§25 登记的 15 个中有 4 个前移，表中提交数为旧提交至本地 HEAD 的 `git rev-list --count`，其余 11 个复核原提交。最后 3 个补充仓用于解释客户端、地域或模型差异。同一仓的目录软链只计一次。Grok 使用 `Grok/grok2api`。OmniRoute、sub2api、cli2api 的本地未提交内容不参与协议判断。CodeBuddy 指引另列的 `workbuddy-cliproxy` 在当前目录没有检出，最小 Chat、产品身份、登录和用量分别有下列已检出来源。[§25 历史快照](#enhance-r7-all-20261127)

| 本地目录 | 提交 | 较 §25 的变化 | 核对的提交态源码（节选） |
| --- | --- | --- | --- |
| `CLIProxyAPI` | `dbe641f286a4` | 17 个提交 | [Gemini 并行回执](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/translator/gemini/gemini/gemini_gemini_request.go)、[Claude 流](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/runtime/executor/claude_executor_stream.go)、[Codex 错误](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/runtime/executor/codex_executor_terminal.go) |
| `Antigravity/Antigravity-Manager` | `148838519e12` | 同 §25 | [请求包装](https://github.com/lbjlaq/Antigravity-Manager/blob/148838519e12b2f27aec227a4e789e9bacde2f49/src-tauri/src/proxy/mappers/gemini/wrapper.rs)、[流终态](https://github.com/lbjlaq/Antigravity-Manager/blob/148838519e12b2f27aec227a4e789e9bacde2f49/src-tauri/src/proxy/mappers/gemini/streaming.rs) |
| `Codex/codex2api` | `e2fa4a031b83` | 37 个提交 | [Chat 桥反例](https://github.com/james-6-23/codex2api/blob/e2fa4a031b83f3b8931b3b55f89e794a804469ff/proxy/grok_chat_stream_regression_test.go)、[用量反例](https://github.com/james-6-23/codex2api/blob/e2fa4a031b83f3b8931b3b55f89e794a804469ff/proxy/bridge_stream_usage_test.go)、[Claude 刷新](https://github.com/james-6-23/codex2api/blob/e2fa4a031b83f3b8931b3b55f89e794a804469ff/auth/claude_account.go) |
| `Cursor/OmniRoute` | `443d66996d69` | 同 §25 | [Cursor 执行器](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/executors/cursor.ts)、[API key 交换](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/services/cursorApiKeyAuth.ts)、[Copilot 目录](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/services/githubCopilotModels.ts) |
| `Grok/grok2api` | `8535932b0783` | 同 §25 | [语义超时](https://github.com/chenyme/grok2api/blob/8535932b0783db2033657f36e2e1a84196c4e151/backend/internal/infra/provider/cli/semantic_streamidle.go)、[Build 压缩](https://github.com/chenyme/grok2api/blob/8535932b0783db2033657f36e2e1a84196c4e151/backend/internal/infra/provider/cli/responses_compaction.go) |
| `Grok/sub2api` | `ab99d56e9626` | 同 §25 | [xAI 配额](https://github.com/Wei-Shaw/sub2api/blob/ab99d56e9626e6cd731592dae8553c9758a0efa2/backend/internal/pkg/xai/quota.go)、[团队限流](https://github.com/Wei-Shaw/sub2api/blob/ab99d56e9626e6cd731592dae8553c9758a0efa2/backend/internal/service/grok_team_rate_limit.go) |
| `Kiro/kiro.rs` | `c37fe5afe7ee` | 同 §25 | [CLI 请求](https://github.com/ZyphrZero/kiro.rs/blob/c37fe5afe7ee3adba836abfcee9a97aba5ea54f9/src/kiro/endpoint/cli.rs)、[IDE 请求](https://github.com/ZyphrZero/kiro.rs/blob/c37fe5afe7ee3adba836abfcee9a97aba5ea54f9/src/kiro/endpoint/ide.rs)、[缓存计量](https://github.com/ZyphrZero/kiro.rs/blob/c37fe5afe7ee3adba836abfcee9a97aba5ea54f9/src/anthropic/cache_metering.rs) |
| `Qoder/qoder2api-hub` | `2b0981c99166` | 同 §25 | [目录](https://github.com/shuishuipingan/qoder2api-hub/blob/2b0981c99166d681cdc8c9b38629c8c1b7306634/qoder_catalog.py)、[场景、工具与推理](https://github.com/shuishuipingan/qoder2api-hub/blob/2b0981c99166d681cdc8c9b38629c8c1b7306634/qoder_proxy.py) |
| `CodeBuddy/cli2api` | `6ed548cbd182` | 35 个提交 | [产品控制面](https://github.com/caigee-cmd/cli2api/blob/6ed548cbd182feaec892a9a1628e30ccd1cebc8a/internal/providers/workbuddy/client.go)、[工具身份](https://github.com/caigee-cmd/cli2api/blob/6ed548cbd182feaec892a9a1628e30ccd1cebc8a/internal/gateway/compat_stream.go)、[Trae 目录版本](https://github.com/caigee-cmd/cli2api/blob/6ed548cbd182feaec892a9a1628e30ccd1cebc8a/internal/providers/trae/credential.go) |
| `CodeBuddy/workbuddy2api-hub` | `6cca3752ecdd` | 21 个提交 | [出站身份](https://github.com/niyouqianma/workbuddy2api-hub/blob/6cca3752ecddc7acd3eb5563b80e3da8f39a5386/wb_identity.py)、[流聚合](https://github.com/niyouqianma/workbuddy2api-hub/blob/6cca3752ecddc7acd3eb5563b80e3da8f39a5386/wb_proxy.py)、[新增 embedding](https://github.com/niyouqianma/workbuddy2api-hub/blob/6cca3752ecddc7acd3eb5563b80e3da8f39a5386/wb_embeddings.py) |
| `CodeBuddy/workbuddy-switch` | `22b318c1f44b` | 同 §25 | [双站登录](https://github.com/changexbc/workbuddy-switch/blob/22b318c1f44b335c2222e444abcc2d0f74e160f7/crates/wb-switch-core/src/modules/variant.rs)、[用量扫描](https://github.com/changexbc/workbuddy-switch/blob/22b318c1f44b335c2222e444abcc2d0f74e160f7/crates/wb-switch-core/src/modules/official_usage.rs) |
| `CodeBuddy/codebuddy2openai` | `8804ad6a774b` | 同 §25 | [最小 Chat 和聚合](https://github.com/HanHan666666/codebuddy2openai/blob/8804ad6a774be236c32647a08980866557d9b3dd/converter.py) |
| `Trae/trae2api-hub` | `f7b75787680c` | 同 §25 | [raw 与事件收集](https://github.com/shuishuipingan/trae2api-hub/blob/f7b75787680c7aded6b277aee05ddfc7fbac4ba8/trae_client.py)、[场景目录](https://github.com/shuishuipingan/trae2api-hub/blob/f7b75787680c7aded6b277aee05ddfc7fbac4ba8/trae_catalog.py) |
| `OpenCode/zen-gate` | `58fa1b7bd986` | 同 §25 | [公开模型](https://github.com/LAGcomcom/zen-gate/blob/58fa1b7bd98662696ff92777c3c7e4957058b111/internal/lane/catalog.go)、[三种流的解码](https://github.com/LAGcomcom/zen-gate/blob/58fa1b7bd98662696ff92777c3c7e4957058b111/internal/lane/stream.go) |
| `Ollama/ollama` | `b68b112bd886` | 同 §25 | [effort 映射](https://github.com/ollama/ollama/blob/b68b112bd8868d6278250d7d4bdfafa5cbf035c8/openai/openai.go)、[daemon 与 Cloud 路由](https://github.com/ollama/ollama/blob/b68b112bd8868d6278250d7d4bdfafa5cbf035c8/server/routes.go) |
| `OpenCode/opencode` | `cd0d037d68f3` | 补充 | [Chat 与 reasoning 解码](https://github.com/anomalyco/opencode/blob/cd0d037d68f389230c6452f846b3a43635cf2bf9/packages/ai/src/protocols/openai-chat.ts) |
| `tokenswitch` | `9964217e6a22` | 补充 | Kimi 套餐额度 `src-tauri/src/services/coding_plan.rs`、OAuth 地域 `src-tauri/src/services/kimi_oauth/mod.rs`、Claude 模型规则 `src-tauri/src/proxy/thinking_optimizer.rs`（[来源登记](SOURCE_PROVENANCE.json)） |
| `magpie` | `de0d0831724d` | 补充 | [Kimi 工具 schema](https://github.com/yetone/magpie/blob/de0d0831724d269aab12fb78ec48f85f00be18df/internal/gateway/kimi_schema.go)、[Copilot 套餐与 SKU](https://github.com/yetone/magpie/blob/de0d0831724d269aab12fb78ec48f85f00be18df/internal/provider/copilot_entitlement.go) |

<a id="enhance-r8-provider-matrix-20261129"></a>

### 27.3 逐类结论

账号中心登记 **23 类**，其中 17 类由 Server 管理凭据（16 类原生 OAuth 管理器、1 类 DeepSeek 仅导入），6 类仅保留元数据（5 类静态凭据兼容项及已退役的 Gemini CLI）。产品要求共 **29 个 ProviderType、61 个 App 组合**，分布为 Claude 26、Codex 20、Gemini 15。下表 C/O/G 指这三种**客户端 App**。某 App 下的 Chat、Responses、Messages 或 count_tokens 各有自己的路由合同。Registry 另有 **93 个 Profile、29 个 Driver**，多个 Profile 可以共用同一条实现。[账号枚举与凭据归属](src/domain/accounts/managers.rs#L1037) · [App 要求](assets/contract/server-provider-requirements.json) · [注册表](assets/contract/provider-registry.json)

6 个仅存元数据的账号类型是 `cursor_apikey`、`ollama_cloud`、`aws_bedrock`、`nvidia`、`deepseek_api` 和退役的 `gemini_cli`。另有 6 个 ProviderType 处于账号清单之外，其中 `claude`、`claude_auth`、`codex`、`gemini` 和 `openrouter` 使用 Provider 自有凭据，`opencode_zen` 使用公开免费通道。[凭据归属](src/domain/accounts/managers.rs#L1180) · [账号与 Profile 口径](docs/provider/coverage.md#L11)

| ProviderType / 声明的 App | 参考项目与 Server 的实际差异 | 本轮判断与保持回归的场景 |
| --- | --- | --- |
| `antigravity_oauth`、`agy_oauth` / CG | CLIProxyAPI 会把分散的平行工具结果按调用组整理。Manager 在异常 EOF 时可以合成有诊断的终态。Server 区分 IDE 与 Agy 的账号/project、资格、签名作用域和候选终态。补回缺失模型轮时只比较一条结果消息。 | 第 4 项。保留按 candidate 判终态、grounding 与签名归属。带模型轮和省略模型轮应分开测。[请求排列](src/proxy/providers/antigravity/wire.rs#L1137) · [签名回放](src/proxy/antigravity_replay.rs#L510) |
| `gemini` / G，`gemini_cli` / 无 | 官方 API key 走 generateContent、streamGenerateContent、countTokens。旧 CLI 账号是只读兼容项。CLIProxyAPI 为 Go SDK 单列提交后的流错误编码，Server 的 HTTP 错误已有 Google RPC 映射，v1internal 另有流终态检查。 | 对照不同消费者的错误解码，见 §27.5。此检查只涉及现有路由。Interactions 的条件独立记录。[路由适配](src/proxy/adapters.rs) · [API 错误](src/api/error.rs#L204) · [流终态](src/proxy/gemini_semantics.rs) |
| `claude_oauth`、`claude`、`claude_auth` / C | CLIProxyAPI 校验 Messages 流结束并还原工具名。codex2api 将后台刷新和临时错误退避分开。Server 的 OAuth 原生客户端、桥接客户端、Messages/count_tokens 各有协商策略，API key 和 bearer relay 各用自己的凭据。 | 保留签名历史、额度窗口作用域和 `message_stop`。Fable 5.2 的无 thinking 工具轮单列兼容性研究，见 §27.5。[OAuth 请求合同](src/proxy/claude_oauth.rs#L144) · [消息块生命周期](src/proxy/anthropic_semantics.rs) |
| `codex_oauth` / CO，`codex` / O | CLIProxyAPI 对启动阶段的账单错误按结构化 code 分类。codex2api 将同一模型的工具增量与截断终态分别验证。Server 的订阅路径有原生 Responses HTTP/WS、interrupt、发送结果不确定时的保护。普通 API key 走独立 Profile。 | 第 6 项。“连接池”指 `ResponsesWebSocketPool`，缓存 Codex Responses 完成一轮后可复用的上游 WebSocket。仅在 Codex 模式且有 session ID 时生成键，先合并协商头，再计算有效握手头的摘要。R6 已有协商选项变化时隔离连接的回归。[缓存定义](src/proxy/forwarder.rs#L685) · [握手与取键顺序](src/proxy/forwarder.rs#L13756) · [复用回归](src/proxy/forwarder/codex_r6_tests.rs#L397) |
| `github_copilot` / COG | CLIProxyAPI 先交换短期 token，再读每账号目录。OmniRoute 的 GHES 实现区分 API 与补全主机。magpie 还区分 plan 与 access SKU。Server 在发送前复核同一凭据代次、目录、模型和 supported_endpoints。 | 保留 public/GHES、目录更新期间的已准备请求、长短 token 的职责分离。只把明确选用 Chat 上游的模型列入共享桥回归，套餐名或模型前缀不能决定端点。[参考目录解析](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/auth/copilot/catalog.go) · [Server 目录与端点](src/clients/oauth/copilot_models.rs) · [发送前检查](src/state.rs#L17488) |
| `cursor_oauth`、`cursor_apikey` / COG | OmniRoute 把 API key 交换和进行中的交换合并，AgentService 另管取消。Server 的 CLI OAuth 与 SDK key 分开准备凭据，h2 会话、KV 和工具往返绑定具体账号或 Provider 密钥。 | 现有并发冷续接和取消已有针对性夹具。换 key、换账号、首轮与续轮分别验收。当前差分未要求重写 h2 驱动。[AgentService 驱动](src/proxy/cursor/agent_driver.rs) · [传输终态](src/proxy/cursor/h2_client.rs) |
| `grok_oauth` / COG | grok2api 的 Build 把有效生成增量与心跳分开计时，并有会话绑定的压缩。sub2api 按 team/model 保存限流。Server 的 direct xAI 有自己的 Responses、模型目录、媒体、搜索用量和回放。 | direct xAI 收到作用域未知的 429 时按绑定账号冷却。若要细化到单模型，先取得同一通道能区分 team/model 的结构化字段。Build 的压缩与 Web 会话各自验收。codex2api 的 Grok Chat 反例只用于第 1、2 项的共享翻译器。[direct 数据面](src/proxy/grok.rs) · [七类操作和限流对照](assets/contract/r6-grok.json) · [回放边界](src/proxy/providers/grok/mod.rs) |
| `kiro_oauth` / CO | kiro.rs 分 IDE/CLI、EventStream 和本地缓存估算。Server 的 origin 改写已限定为协议字段。业务工具对象、事件 CRC、终止事件和缓存计量各有检查。 | 保留工具业务字段原样、坏 CRC 失败和独立的估算标记。两端点用不同夹具。[端点准备](src/proxy/kiro/endpoint.rs#L152) · [EventStream](src/proxy/kiro.rs) |
| `amazon_q_oauth` / CO | 可与 kiro.rs 对照共享事件和工具形状。Amazon Q 的模型发现、凭据和运行区域由本项目独立实现。分页、同 key 冷发现合并和同 ID 重建账号的隔离已在 R7 落地。 | 保留并发只取一次目录、换凭据重新取、过期目录不能授予新权限。Kiro 成功不能代替 Q 的验收。[Q 目录](src/clients/oauth/amazon_q_runtime.rs#L206) · [产品绑定](src/proxy/providers/kiro/mod.rs) |
| `qoder_cosy` / COG | qoder2api-hub 可合并目录快照、映射 effort、处理破碎工具片段。Server 按站点、场景、精确模型与目录版本授权，Global PAT 的 job token 与 Global/CN OAuth 的刷新分开。 | 保留目录撤权、未知模型、工具参数中断和单次同绑定恢复用例。参考 Hub 的文本恢复与 effort 降级不能证明对应模型支持这些 wire 参数。[COSY 合同](docs/provider/qoder-cosy.md) · [目录有效性](src/proxy/qoder_runtime/resident.rs#L266) |
| `codebuddy_oauth`、`workbuddy_oauth` / COG | Hub 有桌面/CLI/VSCode 三种出站身份，cli2api 对刷新回执检查根业务码，workbuddy-switch 补双站原生登录及 3000 条边界的用量扫描。Server 已按产品、站点、凭据代次绑定，目录替换会撤销旧请求的发送资格。 | 第 3 项。保留 Server 的目录默认 effort、严格 SSE 终态和用量完整性。Hub 新增 embedding/MCP 等功能不构成当前推理入口的缺口。[登录与刷新](src/clients/oauth/codebuddy.rs) · [推理决策](src/proxy/codebuddy_runtime/reasoning.rs) · [目录生命周期](src/proxy/codebuddy_runtime/resident.rs) |
| `trae_solo`、`trae_raw_chat`、`trae_raw_chat_intl` / COG | trae2api-hub 的 CN SOLO 提供结构化工具，raw 通道的工具、图片和国际鉴权另有实现。cli2api 新改的是 CN 目录版本码。Server 的 CN 值已是 `20260811`，且两种 CN prepared 请求都有撤权检查。Intl raw 用明确模型名。 | 保留 CN 同内容重取/变更/撤权和 Intl 对照。参考提交所称模型数量是其观察。当前账号权限以自己的目录为准。[版本与身份](src/domain/trae.rs) · [目录撤权](src/proxy/trae_runtime/lease.rs#L38) · [三通道合同](docs/provider/trae-solo.md) |
| `kimi_code` / COG | CLIProxyAPI 有独立 Messages/Chat/Responses，tokenswitch 的设备登录分别记录两地环境。Server 在桥接前校验推理控制，工具 schema 的本地引用有预算限制，签名回放按会话绑定。当前 OAuth 使用 `.com`。 | 第 7 项对照额度读取。原生 Responses、`.ai` 登录与工具 enum 的条件证据见 §27.5。静态套餐 key 另见下文。[地域与设备](src/domain/kimi_cli.rs) · [工具 schema](src/proxy/kimi/tool_schema.rs) · [账号额度](src/clients/oauth/quota.rs) |
| `ollama_cloud` / CO | 官方 daemon 支持 Chat effort 和 Responses 云转发，OmniRoute 的 Cloud Profile 是 API key + Chat。Server 当前通过固定云 Chat 处理工具、effort 与严格终态。 | 第 1、2、5 项已走 Server 的 Ollama Cloud 转发器做回环。原生云 Responses 的签名/凭据证据须另行匹配。[终态检查](src/proxy/ollama.rs) · [固定云账号用量](src/clients/ollama_cloud.rs) |
| `deepseek_account` / C，`deepseek_api` / CO | OmniRoute 有 Web 会话和流分片解析，另有静态 API 的 Responses 配置。Server 的 Web 是仅导入 bearer 的固定账号，执行有界挑战、会话与严格终态。静态 key 按 App 分 Messages/Chat。 | 保留 Web 中断、重复终态及同绑定会话重建。静态 API 的 Responses URL 只能支持端点研究。[Web 数据面](src/proxy/deepseek.rs) · [会话作用域](src/proxy/deepseek_runtime.rs) · [静态 Profile](assets/contract/provider-registry.json) |
| `openrouter` / COG，`nvidia` / CO | OmniRoute 的注册表列出公共模型、Chat 地址和能力提示。Server 由 Provider 持有 key，分别处理发现、生成探测和额度。NVIDIA 的账号兼容项只存元数据。 | 保留“目录可读但 key 无生成权限”、能力未知模型的负对照。共享桥回归仅选实际协商为 Chat 的 Profile。[静态认证](src/domain/providers/static_auth.rs) · [静态 Profile 用例](src/proxy/provider_ops/static_r5_tests.rs) |
| `aws_bedrock` / C | OmniRoute 的 Converse/ConverseStream 使用 bearer。Server 的 typed Profile 分 bearer 与 SigV4（可带 session token），已有分片 EventStream 转换。 | 保留 bearer 正式转发正例和 AKSK 独立签名/错误检查。原有类型级 legacy 说明不影响 typed driver 判定。[Bedrock 转换](src/proxy/bedrock.rs) · [转发夹具](src/proxy/forwarder/bedrock_r5_tests.rs) |
| `opencode_zen` / CO | zen-gate 对公开通道建模并解三种 wire。官方 OpenCode 客户端可交叉检查 reasoning 字段。Server 使用公开免费模型目录、Bun transport、有界并发与语义终态。 | 保留精确免费模型、工具别名、usage 尾帧和取消。codex2api 新增的 OpenCode Go/Zen channel 使用另一类配置，单独的付费 key 渠道无需并入本行。[目录](src/proxy/opencode_zen/catalog.rs) · [流解码](src/proxy/opencode_zen/stream.rs) |

还有两组 Profile 未单独注册为订阅账号，也纳入了对照。

- **20 个静态 Coding Plan Profile**，由 10 个产品/地域组合各提供 C/O 两个入口。Kimi Coding 走 Provider key。智谱 GLM、百炼和 MiniMax 各分 CN/Global。火山将推理 key 和查询额度的 AKSK 分开。小米 MiMo Token Plan 分默认站和 SGP。对照 OmniRoute 同名注册项与 Server 的固定 origin、凭据槽、quota adapter、stream terminal。Kimi 的两个当前 Profile 虽标记 `global`，manifest 的推理与额度 origin 都固定在 `api.kimi.com`，不能凭标签把既有 key 改送 `.ai`。[套餐逐 Profile 合同](assets/contract/coding-plan-registry-manifest.json) · [额度适配](src/clients/coding_plan_quota.rs#L148)
- **4 个隐藏 Web Session Profile**，Grok、Perplexity 各有 C/O 两个入口。OmniRoute 的 Web executor 会在读取期间向消费者发送增量。Server 目前完整读取并校验 NDJSON/SSE 后编码，下游 `stream=true` 的首内容时间受上游完成时间影响。R7 已给请求和最后一个输出 Bytes owner 计费。真正增量仍需处理 Perplexity 替换快照、引用、严格终态、背压和取消。保持与 direct Grok OAuth 独立。[Web Session 数据面](src/proxy/web_session.rs) · [既有条件研究](assets/contract/r7-conditional-research.json)

<a id="enhance-r8-acceptance-20261129"></a>

### 27.4 七项增强的反例与验收

**1 · 平行工具调用的身份（P1）。** cli2api 的 `callIsDifferent` 和 `TestStreamSameToolTwiceStaysSeparate` 给出同名工具、不同调用 ID 的例子。Server 的 `ChatResponsesState::tool_delta` 按上游 index 取已有状态，覆盖 `call_id` 并继续追加参数。首次宣布后 `item_id` 已经固定。回环连续给出 `(0, call_a, lookup, {"v":1})`、`(0, call_b, lookup, {"v":2})`，下游只宣布了 `call_a`，终态却是 `id=fc_call_a, call_id=call_b`，参数为 `{"v":1}{"v":2}`。这是输出身份与数据的实际错配。[桥状态机](src/proxy/stream_transforms.rs#L4850) · [cli2api 对照用例](https://github.com/caigee-cmd/cli2api/blob/6ed548cbd182feaec892a9a1628e30ccd1cebc8a/internal/gateway/toolargs_stream_test.go)

建议让已确认的调用 ID 贯穿 `added → delta → done → output`。不同显式 ID 各分配一个下游 output_index。只有唯一归属时才接纳没有 ID 的续片。验收同名双调用、不同名但复用 index、普通多 index 交错、缺 ID 的歧义续片，以及合法同 ID 分片。逐个比较 item ID、call ID、工具名与最终 JSON 对象。歧义时应有明确错误。普通声明工具和自由文本 custom tool 的输入格式各自保持，工具状态占用继续计入请求预算。

**2 · 截断时的工具项终态（P1）。** `ChatResponsesState::finish_stream` 先 `finalize_tools`，随后才判 `length` 或 `content_filter`。`canonicalize_arguments` 遇到无效 JSON 会保留原串。回环仅送参数 `{` 再报 `length`，外层得到 `response.incomplete`，同时收到了 `response.function_call_arguments.done` 和标为 `completed` 的工具项。JSON 入口的工具转换也固定传入 `"completed"`。同一半截参数在 JSON 转换函数实测得到外层 `incomplete`、工具项 `completed`。原有 Ollama 测试已分别覆盖完整工具和纯文本 length。需要把工具与截断放进**同一**用例。codex2api 的 `TestChatBridgeIncompleteTerminal` 正好覆盖这个组合。[SSE 转换](src/proxy/stream_transforms.rs#L4927) · [JSON 转换](src/proxy/transforms.rs#L4152) · [参考截断用例](https://github.com/james-6-23/codex2api/blob/e2fa4a031b83f3b8931b3b55f89e794a804469ff/proxy/grok_chat_stream_regression_test.go)

建议先判响应终态，再结束仍在进行的调用。验收半截参数随后 `length` 的 SSE/JSON，保留已有文本、usage、截断原因和可表达的部分参数。客户端不应收到这次调用成功完成的信号。另测正常 `tool_calls` + 完整 JSON、异常 EOF、过滤终止及已独立结束的前一项。预期作用于 Chat 输入的桥。原生 Codex 合法 `response.incomplete` 的语义保持现状。

**3 · Buddy 的刷新成功判定（P1）。** cli2api 在解码 refresh 后要求根 `Code == 0` 才读取新 token。Server 的 `recursive_business_code` 先处理 ≥1000 的代码，再搜索若干子字段，最后只保留根 `0`。根 `7` 可消失。临时回环用 CodeBuddy Intl 的 refresh 返回 HTTP 200、`code=7` 以及形似完整轮换回执的数据，后续身份验证返回原 UID/企业。`refresh_codebuddy_account` 返回成功，调用回执钩子 1 次，累计 3 个上游请求。`code=0` 是同样次数的成功对照。`12153` 则在首次请求后拒绝、回执 0 次。目录读取层也会对 `7` 返回 Ok，但后续 `parse_buddy_model_catalog` 会拒绝该根码，因此这里没有认定目录授予了模型权限。[刷新回执判定](src/clients/oauth/codebuddy.rs#L794) · [业务码读取](src/clients/oauth/codebuddy.rs#L1900) · [目录二次校验](src/proxy/codebuddy_runtime.rs#L440) · [参考刷新](https://github.com/caigee-cmd/cli2api/blob/6ed548cbd182feaec892a9a1628e30ccd1cebc8a/internal/providers/workbuddy/client.go)

建议按操作解码业务信封，refresh 明确失败时，在登记成功回执之前退出。保留已支持的无根 code、直接返回 token 的轮换格式，以及 `code=0/data.error.code=12153` 的撤销识别。现代 billing 支持的成功码由 billing 自己判定。验收产品×站点、未知小整数/负数、明确撤权、超时与已发送后回执不明。合法轮换仍须先登记再验身份。含糊响应沿既有不确定结果路径处理。检查凭据代次、回执次数和上游调用次数，普通业务错误不得擅自把整个账号置为需重登。

**4 · Antigravity / Agy 分散回执的签名回放（P1）。** 在相同前史和同一已捕获的签名轮中，两个带明确 ID 的结果放在一个 `user.parts` 时 `apply_replay.applied=true`，只把它们拆成相邻两条 user 消息就得到 `false`。真的只交回一个结果同样为 `false`。定位到 `apply_replay` 每次只传 `contents[index]`，而 `response_matches_calls` 要求该条消息覆盖全部调用。已有 `preserve_function_response_adjacency` 会在请求中出现模型调用轮时合并后续结果。缺模型轮的缓存恢复发生在另一步。CLIProxyAPI 的 `groupGeminiFunctionResponses` 及 split/excess/snake_case 用例提供分组对照。[回放](src/proxy/antigravity_replay.rs#L510) · [恢复后的 wire 校验](src/proxy/providers/antigravity/mod.rs#L435) · [参考分组用例](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/translator/gemini/gemini/gemini_gemini_request_test.go)

建议在同一历史哈希位置比较一段连续、仅含工具结果的消息，按明确 ID 或原有唯一匹配规则凑齐整组后恢复一次。验收同组/分组等价、并行同名不同 ID、乱序、缺一条、重复/矛盾 ID、夹有普通用户消息、凭据代次或会话变化。恢复后比较原始签名、调用参数、每条工具输出与顺序。缺件、歧义或越过用户正文时保持原有保守行为。原生 Gemini API key 没有这一项 OAuth 签名缓存。

**5 · 分帧用量在 Chat 桥中丢失（P2）。** Ollama Cloud → Responses 回环先送 `prompt_tokens=8, cached_tokens=2`，后送 `completion_tokens=3, total_tokens=11`。下游最终为 `input=0, cached=0, output=3, total=11`。`ChatResponsesState` 和 `ChatAnthropicState` 碰到 usage 就整体替换。账本读取器 `merge_usage` 与 Gemini/Anthropic 的若干桥已经按字段合并。codex2api 对 Gemini/Messages 有稀疏计数用例，可借鉴其“字段是否上报”的断言。它自己的 Chat 入口也有整包赋值，不能直接移植。[Chat 流状态](src/proxy/stream_transforms.rs#L4724) · [账本读取器](src/proxy/streaming.rs#L1220) · [参考用量用例](https://github.com/james-6-23/codex2api/blob/e2fa4a031b83f3b8931b3b55f89e794a804469ff/proxy/bridge_stream_usage_test.go)

建议在两处 Chat 桥复用已有的字段合并语义，保留嵌套 cache/reasoning details。累计快照取后报字段，忽略缺失字段，显式报告 0 时覆盖旧值。验收上述样本输出 8/2/3/11，并补嵌套部分更新、重复终帧、显式零、空/空值帧与取消。比较客户端终态与账本各自的计数口径。该反例直接观测的是客户端输出，账本是否分歧需另断言。对于允许合法 usage 尾帧的上游，终态应按其现有协议边界发布，不能无限等待。

**6 · Codex 启动阶段的余额错误（P2）。** CLIProxyAPI 在 `codexTerminalFailureStatus` 显式识别 `insufficient_quota` 和 `credit_balance_exhausted`。Server 先解析 Responses failure 的 code，再由 `is_openai_rate_limit_failure` 判断，后者只匹配 `rate_limit` 或 `usage_limit`。现有 `usage_limit_reached`、余额耗尽、服务端容量不足和 model rate limit 四种原因需要不同的客户端处理。回环使用只携带响应 ID 的 `response.created` 启动，六组错误都带相同的 `resets_in_seconds=3`。模拟上游记录了每组的请求次数。[错误解析](src/proxy/response_semantics.rs#L678) · [转发判定](src/proxy/forwarder.rs#L20399) · [配额证据作用域](src/proxy/providers/codex/mod.rs#L213)

| 模拟上游在启动帧后送出的事件 | `usage_limit_reached` | `insufficient_quota` 或 `credit_balance_exhausted` |
| --- | --- | --- |
| `type=error`，随后正常 EOF | 返回 HTTP 429、`tokenswitch_rate_limited` | 返回 HTTP 200/SSE，下游收到原 code 的 `error` 和 `response.failed` |
| 直接 `type=response.failed` | 返回 HTTP 200/SSE，失败事件保留原 code | 同样返回 HTTP 200/SSE，失败事件保留原 code |

六个组合都向客户端交付了失败，每组只发送一次上游请求。差异在于客户端是在 HTTP 状态上读到 429，还是必须消费 SSE 才能读到失败及原始原因。

建议在 HTTP 启动帧仍可缓冲时，把两种明确的余额耗尽原因统一映射到 429，并保留可读取的结构化原因。已向下游提交响应时，保留原 code，以失败终态结束当前流。验收两个明确 code、`usage_limit_reached`、临时 429、容量 503，以及仅在正文中出现同一字符串的负对照。HTTP/WS 各核实调用一次、无透明重放。长期账单余额与短暂拥塞分别记录，账号或 Share 的 cooldown 沿现有作用域证据判定。

**7 · Kimi 只有比例窗口的额度回包（P2）。** tokenswitch 的 `4590893ba` 为 Coding Plan 新增 `usages.limit_5h/limit_7d/limit_month_total/limit_month_code`，每个条目读取 `used_ratio` 和独立的 `reset_time`，已有计数窗口优先。以含 `limit_5h.used_ratio=0.25` 和 `limit_month_code.used_ratio=0.4` 的同一对象喂给 Server 两个解析器，静态套餐提示无受支持窗口，OAuth 解析器返回 `success=true`、0 个 tier。换为旧格式 `five_hour.utilization=25` 并给出合法重置时刻，两者都读出 1 个窗口。这证明两个 reader 对这类形状的行为。参考回包来自静态套餐研究，各站点 OAuth 实际采用的格式仍须按身份确认。[套餐解析](src/domain/providers/coding_plan.rs#L691) · [OAuth 额度解析](src/clients/oauth/quota.rs#L1926) · 参考提交 `4590893bae30841895557d1b8ad24f781e6cb0c0`（[来源登记](SOURCE_PROVENANCE.json)）

建议先在静态套餐识别可明确解释的比例字段，每月总量和每月编程量各有自己的窗口。已有同一窗口的权威计数优先，零比例可以是有效观测，缺失、坏数值和错误时间不能冒充用尽或重置。验收 0.25→25%、数字字符串、旧新字段同现、两个同周期不同含义的月窗，以及无可识别窗口。OAuth 单独给出“请求成功、额度未知”的结果，保留已有有效观测。只有取得匹配的回包证据才把对应新格式列为该账号的已支持额度。此项无需变更已有 Profile 的目的地或开通 `.ai`。

<a id="enhance-r8-compat-checks"></a>

### 27.5 兼容性研究与能力边界

| 候选 | 两侧代码能证明什么 | 下一步与判据 |
| --- | --- | --- |
| Claude Fable 5.2 的无 thinking 工具轮 | tokenswitch 的 `4eba7b37b` 为 Fable 5.2 增加精确的模型例外，保留 adaptive。用成对且 ID 相同的 `function_call/function_call_output`、无签名 thinking 去调用 Server 的 `openai_responses_to_claude_oauth`，5.2 和 5.1 两个输入都因缺少签名块被拒绝。适配器把这个函数放在 Codex App → Anthropic Messages 分支。当前 `claude.official_oauth` 只声明 Claude App。 | 先在已声明的 Claude Messages 入口复核同一历史，区分“上游本轮确实没生成 thinking”和“历史的签名内容被删”。已有签名必须原样保留。同名旧快照、坏配对和伪造签名作负控。比较证据支持后才收窄模型例外。Advisor 历史的归属问题仍独立。[分派条件](src/proxy/adapters.rs#L1344) · [本仓历史判断](src/proxy/transforms.rs#L5449) · 参考模型差分 `4eba7b37bc67839843765523690e6636c52fd2da`（[来源登记](SOURCE_PROVENANCE.json)） |
| Kimi 的无类型 enum/const | magpie 记录工具定义中 `items: {"enum":["text","icon"]}` 被 Moonshot 风格 schema 拒绝，并为确定类型补声明。Server 的 Kimi Chat 优先解决本地引用、展开预算以及 enum/const 中字面值的保真。 | 对一个明确的 Kimi Chat 模型做源输入与最终 body 对照，先限定于声明里的 schema 节点。空 enum、混合类型、null、显式 type、嵌套 default/examples、普通工具参数和别家的 Profile 都是负控。上游接受性尚未由本仓确认。[Kimi schema](src/proxy/kimi/tool_schema.rs#L235) · [参考用例](https://github.com/yetone/magpie/blob/de0d0831724d269aab12fb78ec48f85f00be18df/internal/gateway/kimi_schema_test.go) |
| Gemini 已提交 SSE 的错误 | CLIProxyAPI 的 `249ea68d7` 为特定 Go SDK 解析方式写出单行 Google APIError JSON。Server 的 HTTP 错误包装与已发送首个内容后的流错误是两条路径。 | 对同样的首段文本 + 错误，分别用普通 SSE 消费者与目标 SDK 检查 code/status、终止和重试次数。确认目标客户端确有损失，再选兼容编码。未确证前不更换全局 framing。[本仓 HTTP 错误](src/api/error.rs#L204) · [参考编码与 SDK 测试](https://github.com/router-for-me/CLIProxyAPI/commit/249ea68d71857bcdbca41f65d5d9bc4ed9db96ee) |

R7 的六项能力研究仍按各自条件结案。本次补充的 Kimi 资料覆盖地域与额度控制面，订阅账号的登录、刷新和推理仍需按同一地域分别取证。

| 能力 | 本次复核后的判断 |
| --- | --- |
| Kimi 原生 Responses | CLIProxyAPI 有直接请求和独立流实现。当前 Server 的 Codex App 已有 Chat 桥。原生化需针对同账号、设备、模型核验工具回执、截断、usage 及续接。 |
| Kimi `.ai` 订阅地域 | CLIProxyAPI 和 tokenswitch 都把登录/API 地址按站点配对。tokenswitch 的静态套餐 Global quota 修复属另一种凭据用途。保留现有 `.com` 绑定，后续用显式选择的地域贯穿设备登录、刷新、目录、推理及额度。 |
| DeepSeek API 原生 Responses | OmniRoute 的静态端点配置未覆盖加密 reasoning、工具、多轮和中断语义。已有 DeepSeek Web 导入账号另有合同。 |
| Ollama Cloud 原生 Responses | ollama 的 daemon 路由有 cloud passthrough。Server 当前的直接 Cloud key 需要独立的同 origin、模型和身份凭据证据。第 1、2、5 项可在现有 Chat 桥验收。 |
| Gemini Interactions | CLIProxyAPI 有独立 executor。实际产品用例、公开入口、会话归属和操作级接受性仍需明确。退役 Gemini CLI 的兼容读取继续独立。 |
| 隐藏 Web 真正增量流 | 参考实现有逐段 enqueue。应先证明替换快照、引用修改、上游错误、慢消费者及取消均能保持现有语义，再测第一条可消费内容的时间。 |

条件研究的历史证据、六个退出原因及其原始范围见 [R7 条件研究](assets/contract/r7-conditional-research.json)。

### 27.6 实施次序与验收记录

1. **先修工具身份，再修完成状态。** 两项都先冻结本节中的坏输出。先从 `codex.ollama_cloud` 的 Responses 转发夹具验收，再用 `codex.codebuddy_oauth` 或 `codex.workbuddy_oauth` 的 CodexResponses → 上游 Chat 夹具复核。Copilot 可用目录明确选择 Chat 的模型作交叉检查。成功、长度截断、未知身份与过滤失败分别断言事件顺序和最终 JSON。同一次调用在客户端只结束一次。[Buddy 转发夹具](src/proxy/forwarder/codebuddy_http_tests.rs#L919)
2. **修复 Buddy 刷新和 Antigravity 回放。** 两者相互独立。Buddy 写入仍走 Server 状态域和既有回执流程，按账号、产品、站点和代次核对。Antigravity 在当前请求与已属实的缓存 scope 内比较结果，保留并发 CAS、内存预算以及用户正文边界。
3. **补计数与错误映射，再补额度窗口。** 稀疏流用量要同时过 Responses、Messages 和现有计量回归。Codex 先固定 `error` 与 `response.failed` 的不同交付方式。Kimi 的静态套餐及账号读数各做一组，分别核对旧 schema、未知、显式零、新窗口和时间单位。
4. **随每项验收登记证据。** 现有操作索引的 242 条按操作分为 forward 232、test 8、discovery 2。按证据类型分为历史 9、本地 fixture 233、live 0。两条 discovery 都是 Amazon Q，生成请求次数均为 0。按 `scope.providerType` 分组只有 10 类有条目，Claude OAuth、Codex OAuth、Antigravity/Agy、Buddy、Cursor、Grok、Copilot 等已有专属测试的类型仍缺这里的精确操作行。新回环在对应 Provider/Profile/driver、App/operation、上游协议、stream 和结果下登记，避免把同一共享桥案例复制为多个供应商实测。单独保留登录、刷新、目录、推理、额度各自缺少的证据。[操作级证据](assets/contract/provider-conformance-evidence.json) · [逐类型义务](assets/contract/r7-scope-review.json)

**复核方法。** 将 Server 上述提交导出至临时目录，仅在副本的测试模块中加入观察输入，使用锁定依赖离线运行。Chat 的四个 SSE 场景调用现有 `install_ollama_r5_provider → r5_timing_forward → forward_with_attempt`，唯一上游为 loopback。Buddy 使用模拟控制面，Antigravity、Claude、Kimi 的纯函数观察在上文各自标明。复核时每次只改变一个因素，可选择调用 ID、结束原因、usage 分帧、结果分条、刷新根业务码或额度字段形状。诊断用例检查的是现版行为。未来修复应以各项列出的新断言验收。

**本轮实际检查。** 在临时副本分三次执行 10 个诊断函数，含同输入不同事件信封的重复对照。另选 20 个既有 Rust 回归用例，20/20 通过，覆盖账号代次、签名作用域、目录撤权、终态、分片和计量等基线。Kimi 的第一组旧格式控制值超过允许的重置时间窗口，静态套餐解析器按合同拒绝。仅把时间调到观测后 1 小时后，静态和 OAuth 的正对照才都读到 1 个窗口。仓内 `node scripts/audit/audit-provider-coverage.mjs --check`、`node scripts/audit/audit-provider-conformance-evidence.mjs --check` 均通过。推荐仓与补充仓的源码链接均核验到本地 Git 对象。上述观测均为本地源码或模拟上游，未产生厂商实账号回执。§26 的全量测试成绩属于 R7；本轮交付为此计划文档。


<a id="enhance-r8-current-plan"></a>

### 27.7 当前工作树复核与增强次序（2026-11-29）

第 27.3 节给出全部 **23 类账号、29 个 ProviderType、61 个 App 组合**的源码对照，其中 17 类账号由 Server 管理凭据。逐一核对第 27.2 节的 18 个本地参考仓后，各仓 HEAD 仍对应表中提交。Gemini、Copilot、Kimi 等没有同名推荐目录的类型按实际协议交叉取证。下面将第 27.4 节在提交 `d8224a4` 上发现的问题，追到含交接改动的工作树。复核开始时 7 个 Rust 文件已有差异，可用 `git diff -- src | git hash-object --stdin` 识别该快照（`b5c763906f2acfeb91d7653a0cdc8f3cf293cd5d`）。本次诊断只在临时副本调整测试输入。[逐类型与 App 对照](#enhance-r8-provider-matrix-20261129) · [18 个参考仓与提交](#enhance-r8-reference-set) · [账号与 Profile 口径](docs/provider/coverage.md#L11)

#### 工具调用与用量必须按下游协议验收

从 Ollama Cloud 的正式转发夹具，以及目录明确选择 `/chat/completions` 的 Copilot 模型发起请求。模拟上游先发正文，再发同名工具 `call_a` 和 `call_b`，参数分别为 `{"v":1}`、`{"v":2}`。改变第二个调用的 index 就能区分两组行为。用量另做纯文本对照，只改变输出计数位于终止帧还是随后合法的 usage 帧。每个组合只发送一次生成请求。[Ollama 转发夹具](src/proxy/forwarder/ollama_r5_tests.rs#L752) · [Copilot 模型、目录与四入口夹具](src/proxy/forwarder/r5_timing_tests.rs#L664)

| 本地实际入口 | 两次都用 index 0 | 仅把第二次改为 index 1 | 结束原因之后才报告 `output=3` |
| --- | --- | --- | --- |
| Ollama Cloud、Copilot → Responses | 两个输出项各保留 ID 和参数 | 同样得到两个调用 | 两者的最终用量均为输入 8、缓存 2、输出 3、总计 11 |
| Ollama Cloud → Messages | 客户端只收到 `call_a` 的 `tool_use`，两段参数均发往同一个块 | 两个块各自得到一个完整 JSON 对象 | 非缓存输入 6、缓存读取 2、输出 3 |
| Copilot Chat → Messages | 同样只收到 `call_a`，结束原因仍为 `tool_use` | 两个块、两个 ID | 客户端终态输出 0，账本记录 3。将输出计数移到结束原因所在帧，客户端和账本都为 3 |
| Copilot Chat → Gemini | HTTP 200 已交付首段正文，随后收到带 502 的流错误。两个 JSON 对象被拼到一起，工具参数解析失败 | 客户端得到两个 `functionCall` 及 `STOP` | 纯文本成功对照报告输入 8、缓存 2、输出 3、总计 11 |

**P1，补齐 Messages 和经它转换的 Gemini 工具身份。** 工作树的 Responses 状态机已能区分同索引的不同显式调用 ID。§28.1 的 Ollama Messages 回归输入是纯文本，只断言稀疏用量。Messages 仍以整数索引定位已打开或待输出的工具块。Gemini 的 Chat 输入也会经过这套待输出状态。cli2api 的同名同索引双调用测试和 codex2api 对串行输出 Anthropic 工具块的测试，分别提供了身份和输出顺序的对照。建议在 Messages 的两条分支采用一致的身份判断，保留文本和工具块顺序、单次终止及请求内存计量。验收包括同 ID 合法续片、不同 ID 复用索引、两个不同索引交错、多个候选后的匿名续片。逐个解析客户端收到的参数，要求可唯一配对的每个调用都有独立 ID 和正确业务值。再加入“正文 + 半截参数 + length”，Messages 应保留正文与 `max_tokens`，且客户端不会将半截参数作为可执行调用。此项直接影响的是上表的 Chat 上游。[Messages 工具状态](src/proxy/stream_transforms.rs#L3466) · [Gemini 转换入口](src/proxy/stream_transforms.rs#L2905) · [cli2api 身份用例](https://github.com/caigee-cmd/cli2api/blob/6ed548cbd182feaec892a9a1628e30ccd1cebc8a/internal/gateway/toolargs_stream_test.go) · [codex2api 的 Messages 用例](https://github.com/james-6-23/codex2api/blob/e2fa4a031b83f3b8931b3b55f89e794a804469ff/proxy/grok_chat_stream_regression_test.go)

**P2，调整 Copilot Chat → Messages 的终态时机。** 工作树已有逐字段合并用量的逻辑。此处先发布了唯一的 `message_delta` 和 `message_stop`，合法尾帧随后到达，合并逻辑已经没有发布机会。OpenCode 的 Chat 客户端分别保存 `finishReason` 与 `usage`，在流收尾时交付最终计量。建议在这条允许 usage 尾帧的路径，保留现有首正文时机，按协议终点或既有超时结束。验收同帧、尾帧、显式零、缺尾帧、异常 EOF 和取消。对比客户端与账本时分别检查原始输入 8 与扣除缓存后的输入 6。目录选择原生 Messages 或 Responses 的模型另作正常转发对照。[Server 创建转换器](src/proxy/stream_transforms.rs#L125) · [Messages 收尾](src/proxy/stream_transforms.rs#L3958) · [OpenCode 的 Chat 解码](https://github.com/anomalyco/opencode/blob/cd0d037d68f389230c6452f846b3a43635cf2bf9/packages/ai/src/protocols/openai-chat.ts)

#### CodeBuddy / WorkBuddy 的两条验收路径

- **刷新回执。** 两个产品 × CN/Intl 均经过 `refresh_codebuddy_account`。在 HTTP 200 下，根业务码 7、−2、200 即使附带完整 token 也只发 1 次请求，成功回执钩子为 0。无根 code 的直接 token 与字符串 `"0"` 是正对照，各登记 1 次、含身份校验共 3 次请求。嵌套 12153 走撤权分类，已经发出请求但读不全响应走轮换结果未知。交接改动已覆盖第 27.4 节第 3 项的刷新判定。后续保留这些控制面断言，账单、目录的成功码仍按各操作解释。[回执登记顺序](src/clients/oauth/codebuddy.rs#L821) · [两产品两站点用例](src/clients/oauth/codebuddy.rs#L3229) · [cli2api 的 refresh](https://github.com/caigee-cmd/cli2api/blob/6ed548cbd182feaec892a9a1628e30ccd1cebc8a/internal/providers/workbuddy/client.go)
- **工具转发。** 正式路径先经 Buddy 的 SSE 解码及工具校验，再进流式翻译或非流式聚合。工作树现有用例的数据帧使用响应 ID `chatcmpl_buddy`，结束帧使用 `chatcmpl-codebuddy-fixture`，严格聚合器先返回 `changed id across chunks`。在临时副本中只统一这个**响应 ID**，保留两个不同的**工具调用 ID**，两个产品 × 两站点 × SSE/JSON × 正常结束或 `length` 的 16 个组合均通过。每个组合生成 1 次。这里的 `length` 输入仍有两份完整参数。再把参数真正截为 `{`，8 个组合均在当前模拟首批数据中返回 502 `invalid_tool_json`。下一步把稳定响应 ID 的正例纳入仓内回归，同时留存响应 ID 改变与半截参数的负例。按“完整参数但整轮受限”和“参数本身不完整”分别验收。[工作树的模拟上游](src/proxy/forwarder/codebuddy_http_tests.rs#L486) · [产品与站点转发用例](src/proxy/forwarder/buddy_codex_tests.rs#L355) · [解码器最终校验](src/proxy/codebuddy.rs#L423) · [工具身份与参数校验](src/proxy/codebuddy/tool_contract.rs#L84)

#### Claude 的工具续轮和 Kimi 的额度写入

**Claude Fable 5.2 的影响集中在 Codex 自定义 Anthropic 转换。** 在原生 `claude.official_oauth` Messages 入口构造只有工具调用、没有 thinking 块的 assistant 历史，再提交同 ID 的工具结果。Fable 5.2 和 5.1 均向模拟上游发送 1 次，最终请求保留成对 ID 与 `thinking.type=adaptive`。换成注册表允许的 `codex.custom_http + http.anthropic_messages`，用 Responses 的 `function_call/function_call_output` 表达相同历史，两个模型都在本地返回 400，发送 0 次。去掉工具历史时，自定义入口的两个模型均发送 1 次并保留 adaptive。参考 tokenswitch 的修复仅给 Fable 5.2 的这一情形增加模型例外，作者记录了其目标 Messages 上游的接受结果。[Server 分派](src/proxy/adapters.rs#L1344) · [历史判断](src/proxy/transforms.rs#L7273) · 参考提交与模型匹配条件 `4eba7b37bc67839843765523690e6636c52fd2da`（[来源登记](SOURCE_PROVENANCE.json)）

建议将这项列为 **P2 的定向兼容增强**。以允许该模型的 Anthropic 目标复核无 thinking 的完整历史，再按精确 5.2 型号收窄本地拒绝条件。验收 5.2 有/无 thinking 的合法续轮、ID 不匹配、5.1、与 `fable-5-2` 共享字符串前缀的带日期旧快照。有签名的块逐字透传，另以已有 thinking 块丢失签名作为负例。这里实测的是两种客户端输入到 Server 出站的行为，目标厂商对指定账号、模型的接受性仍待验证。

**Kimi 的问题会写入账号状态。** 用同一 managed OAuth 测试账号，依次向实际额度刷新入口返回三份 HTTP 200 回包，每次经 `commit_account_quota_refresh_update` 提交。第一次给 `usage={limit:100,used:25}`，得到 1 个窗口、25%。第二次仅给 `usages.limit_5h.used_ratio=0.4`，得到 0 个窗口、旧百分比 25%，成功刷新时间和下次刷新时间都向前推进 1 秒。第三次恢复计数格式并报告 42，回到 1 个窗口、42%。成因是额度对象被整体替换，而百分比只在本次有计算值时覆盖。能力观察虽已标为未知，账号可见的窗口、百分比和新鲜度仍不一致。建议分别保存本次查询状态与最后一次可解释额度，覆盖同一账号重启读取、并发换代和新旧窗口并存。静态套餐的比例规则参照 tokenswitch，OAuth 按本站点的独立证据启用。[Kimi 刷新与能力观察](src/clients/oauth/quota.rs#L1872) · [额度写入](src/domain/accounts/store.rs#L1534) · [状态域提交](src/state.rs#L15338) · 参考比例窗口 `4590893bae30841895557d1b8ad24f781e6cb0c0`（[来源登记](SOURCE_PROVENANCE.json)）

#### 排期及验收入口

| 顺序 | 工作与优先级 | 交付时必须能观察到的结果 |
| --- | --- | --- |
| 1 | **P1，共享 Chat 工具身份**。以 Ollama 和选中 Chat 端点的 Copilot 跑 Messages，再跑 Copilot 的 Gemini 入口。把 Buddy 正向用例各帧的响应 ID 统一 | 两个调用 ID 各自贯穿参数增量和下一轮工具回执。无法唯一归属的续片在原绑定内给出明确失败。已有 Responses 正例和 Buddy 严格核验继续通过 |
| 2，可与 1 并行 | **P1，Antigravity IDE / Agy 签名回放**。只收集历史中连续且仅含工具结果的消息，沿用调用身份与作用域检查 | 同一缓存前史下，同组结果合写/分写均恢复一次原签名。少一条、重复 ID、夹有正文、切换账号代次均不恢复。已包含模型轮的请求另测。[回放匹配](src/proxy/antigravity_replay.rs#L510) |
| 3 | **P2，Copilot 的 usage 尾帧、Codex 的余额错误**。前者核对客户端与账本，后者在原生 HTTP 和 WS 分别观察提交时机 | Copilot 的同帧/尾帧输出都为 3。Codex 在可返回 HTTP 状态的启动阶段识别两种明确余额耗尽码，保留结构化原因。验证 `error`、`response.failed`、已提交后的失败、容量 503 和临时限流，每个样本核对一次上游发送。[Codex 六组基线对照](#enhance-r8-acceptance-20261129) |
| 4 | **P2，Kimi 查询额度后的状态**。分别处理静态套餐和 managed OAuth，沿用各自凭据与站点 | 静态窗口正确显示比例、周期和 reset。OAuth 只有可解释观测才更新该额度的成功时间。连续执行“有效→未知→有效”并读取持久化后的窗口与百分比 |
| 5 | **P2，Claude Fable 5.2 的 Codex 自定义入口**。Gemini 已提交流的错误格式和 Kimi 工具 schema 另作客户端兼容性核查 | Claude 核对原始请求、最终 body 与发送次数。Gemini 检查目标 SDK 解得的 error code/status。Kimi 只对同地域同模型的工具声明比较有/无显式 type。已有签名、工具参数中的业务 JSON 需保持原值。[三项对照输入](#enhance-r8-compat-checks) |

**其余供应商如何验收。** 逐类实现、参考源码与 App 映射均在第 27.2～27.3 节。以下场景决定何时值得再改生产路径。

| 账号或 Provider | 对照后保留的实现与下一次验收条件 |
| --- | --- |
| Cursor OAuth / SDK key、Qoder COSY | OmniRoute 的 Cursor 在同一 h2 会话回送工具结果，也有基于历史的冷续接。Server 已覆盖借错会话与取消。Qoder Hub 从目录快照推导场景和 effort，Server 保留 Global OAuth、Global PAT、CN OAuth 的目录撤权与单次同绑定恢复。下一次改动用“准备请求后换身份/撤模型”核对旧请求的发送次数。[Cursor 冷续接](src/proxy/cursor/agent_driver.rs#L5766) · [Qoder 目录失效](src/proxy/qoder_runtime/resident.rs#L266) |
| Grok OAuth、隐藏 Grok Web | grok2api 的 Build 将心跳与生成增量分开计时，sub2api 的团队/模型限流带有对应作用域。direct xAI 收到没有作用域的 429 时保留绑定账号的处理。只有 direct 渠道给出可归属到具体模型的结构化证据，才细化冷却范围。Web 的缓冲、替换和取消单独评估。[direct 限流依据](assets/contract/r6-grok.json) · [隐藏 Web 条件](assets/contract/r7-conditional-research.json) |
| Kiro、Amazon Q、Trae 三通道 | Kiro 的 IDE/CLI 两端点分别检查协议层的 `origin`、工具业务字段原值、事件 CRC 和终止事件。Amazon Q 独立核验目录分页、身份代次与拒绝后的旧目录。Trae SOLO、CN raw、Intl raw 逐一按工具/媒体能力和模型来源验收。CN 目录撤权需挡住已准备、尚未发出的请求，Intl raw 使用显式模型名。[Kiro 端点](src/proxy/kiro/endpoint.rs#L152) · [Amazon Q 目录](src/clients/oauth/amazon_q_runtime.rs#L206) · [Trae 目录租约](src/proxy/trae_runtime/lease.rs#L38) |
| Gemini API key、退役 Gemini CLI、OpenCode Zen | Gemini 用现有 generate/stream/count 入口验收，CLI 的兼容读取保留在账号清单。Zen 依 zen-gate 的公开免费通道分别解码三种上游协议，关注合法用量尾帧与断流。免费模型的成功结果只登记到对应的公开通道。[账号归属](src/domain/accounts/managers.rs#L1180) · [Zen 流的结束与计量](src/proxy/opencode_zen/stream.rs#L940) |
| DeepSeek 导入账号与静态 key、Bedrock、NVIDIA、OpenRouter、其余静态套餐 | DeepSeek Web 的会话应限定在同一账号和凭据代次。静态 Chat/Messages 按具体 Profile 验收。Bedrock 分 bearer/SigV4。OpenRouter 的公共目录可读，凭据有效性另查受鉴权的接口。保留 20 个 Coding Plan Profile 的区域、推理凭据与额度凭据分工，隐藏 Perplexity 的快照替换另测。[DeepSeek 会话](src/proxy/deepseek_runtime.rs#L233) · [静态 Profile 回归](src/proxy/provider_ops/static_r5_tests.rs) · [套餐清单](assets/contract/coding-plan-registry-manifest.json) |

**操作级证据也有缺口。** 在 17 类 managed 账号中，操作索引有精确类型记录的为 Kiro、Amazon Q、Kimi、Qoder 和三条 Trae，共 7 类。其余 10 类是 Antigravity、Agy、Claude OAuth、Codex OAuth、Copilot、Cursor OAuth、Grok OAuth、DeepSeek 导入账号、CodeBuddy、WorkBuddy。这些类型已有各自的测试，应在相应改动验收时，登记确实跑过的 Profile、模型/端点、操作、流模式和结果。全索引 242 条中有 233 条本地夹具、9 条历史记录、0 条真实操作回执。模型列表和其他客户端入口的成功均不能外推为当前账号的生成权限。[操作记录](assets/contract/provider-conformance-evidence.json) · [逐类义务](assets/contract/r7-scope-review.json)

**验证范围。** 本轮独立运行了从当前工作树选出的 26 个回归，26 个通过。Buddy 原样工具夹具另行重跑，复现上述响应 ID 错配。临时副本中的 5 个诊断函数覆盖 Ollama/Copilot 的 25 个流式协议组合、Buddy 的 16 个完整参数与 8 个残缺参数组合、Claude 的 8 个入口/模型/历史组合，以及同一 Kimi 账号的 3 次连续额度刷新。诊断函数包含对现有错误输出的观察。两项仓内审计 `node scripts/audit/audit-provider-coverage.mjs --check` 和 `node scripts/audit/audit-provider-conformance-evidence.mjs --check` 均通过。全部网络观察均来自本地模拟上游。真实订阅授权、模型接受性、额度格式和发布状态沿用各操作的独立证据。

<a id="enhance-r8-implementation"></a>

## 28. R8 逐类实施与整体验证

从 `d8224a4b124828675989ff817c68df329ae27ba5` 及第 27 节计划开始。以本仓实际转发入口、账号控制面和本地模拟上游验收，按每次运行的真实 Profile、操作及凭据归属登记结果。§27 的反例及源码行号记录该基线。六项 R7 条件能力的独立结论见 §27.5。后续工作树的回归结果与待办见[第 29 节](#enhance-current-comparison)。

### 28.1 Ollama Cloud 与共享 Chat 转换

已将同索引双调用、长度截断和稀疏用量的模拟上游接入 `codex.ollama_cloud` 正式转发夹具。验收同时读取下游事件、最终输出、上游请求计数和本地用量记录。

第 1、2 项在 Ollama → Responses 的工具用例已通过，第 5 项在 Responses 与 Messages 的稀疏用量用例已通过。以不同调用 ID 区分复用的 index，匿名续片在归属不明时返回结构化失败，索引及参数均计入请求预算。截断或失败可保留工具部分输出，同时抑制工具完成事件。JSON 中各 choice 分别判定工具终态。两条 Chat 桥逐字段合并用量，显式零覆盖先前计数。转发回环确认 Responses 的输入/缓存/输出/总计为 8/2/3/11，Messages 与账本的非缓存输入均为 6。每个场景只发送一次生成请求。

基线用例在同索引双调用时实际只发出一组 added、item done、arguments done，修复后二组身份和参数分别匹配。6 个新增用例与 18 个既有定向回归通过。首轮诊断遇到测试线程栈上限，按仓库的测试栈设置复验得到上述基线失败；实现中修正了测试里将 SSE 的 `[DONE]` 当作 JSON 读取的断言。官方 daemon 的 Cloud Responses 仍使用独立的签名通道，直接 Cloud API key 的原生 Responses 仍按 §27.5 的证据范围处理。

### 28.2 CodeBuddy 与 WorkBuddy

交接时已加入刷新回执与两产品工具转发的用例。当前工作树的两项刷新回归通过。工具转发用例原样运行时，模拟上游的响应 ID 在终止帧改变，首个聚合场景返回 502。在研究副本统一响应 ID 后，两产品、两站点各自的流式和非流式结果见第 27.7 节。[本轮输入、对照与待办](#enhance-r8-current-plan)

<a id="enhance-current-comparison"></a>

## 29. 全订阅账号工作树复核与下一轮增强计划（2026-11-29）

**优先处理客户端会据此执行工具或判定成功的差异。** Ollama Cloud 的模拟上游已发出 `finish_reason=stop` 后再发工具，Server 仍向 Responses 和 Messages 客户端交付了该调用。另一份流触发了下游 `response.failed`，本地用量日志却记为 `completed / 200`。这两条都在现有正式转发路径复现，且各只发送一次生成请求。Antigravity 的两轮请求还暴露了签名位置的差异。排期和验收条件见本节末表。[转发结束时记录状态](src/proxy/forwarder.rs#L32095) · [Chat 转换器](src/proxy/stream_transforms.rs) · [实施顺序](#enhance-current-order)

**研究基线。** Server HEAD 为 `d8224a4b1248`。复核对象包含交接时已有的 22 个 Rust 文件改动，研究开始和结束均以 `git diff -- src | git hash-object --stdin` 核对快照 `6d8a550b296b1a835f92bc6a1f8b2e4d722322a0`。§27.1～27.6 对应提交态，§27.7 对应更早的 7 文件快照，§28 记录了部分交接进度。下文的本地通过均限定到具体工作树、入口与操作。

逐一进入 Antigravity、Claude、Codex、Cursor、Grok、Kiro、Qoder、CodeBuddy、Trae 和 OpenCode 目录，按各自 `AGENTS.md` 选择参考。Ollama 使用子目录内的官方仓。Gemini、Copilot、Kimi 等按协议补查 CLIProxyAPI、OpenCode 客户端、tokenswitch 和 magpie。18 个不同仓的本地 HEAD 与 §27.2 相同，软链合并计数，OmniRoute、sub2api、cli2api 均取 Git 提交对象。CodeBuddy 指引提及的 workbuddy-cliproxy 未在目录检出。账号清单有 23 类，其中 16 类为原生 OAuth、DeepSeek Web 为导入管理、6 类仅存元数据。产品要求有 29 个 ProviderType、61 个 App 组合，注册表有 93 个 Profile、29 个 Driver。[推荐来源、提交和文件](#enhance-r8-reference-set) · [账号清单](src/domain/accounts/managers.rs#L1037) · [凭据归属](docs/provider/coverage.md#L11) · [各 App 要求](assets/contract/server-provider-requirements.json)

<a id="enhance-current-chat"></a>

### 29.1 同一条 Chat 流经不同入口的结果

在 `codex.ollama_cloud` 的 Responses 和 `claude.ollama_cloud` 的 Messages 入口各跑 5 个流。请求声明 `read` 和 `read_file`，上游先发正文，调用 ID 固定，工具参数为 `{"x":1}`。每次只改变表中一项，尾部均有合法用量和 `[DONE]`。下游 HTTP 均已提交 200，10 次回环各发出一次生成请求。[Ollama 正式转发夹具](src/proxy/forwarder/ollama_r5_tests.rs) · [两种转换器的分派](src/proxy/stream_transforms.rs#L107)

| 上游输入 | 客户端收到的 Responses | 客户端收到的 Messages | 影响 |
| --- | --- | --- | --- |
| 完整名称 `read_file` 在首个工具帧中 | 加入和结束的调用同名，`response.completed` | 一个 `read_file` 块，`tool_use` 收尾 | 正对照 |
| 工具名分两帧 `read`、`_file`，参数相应分段 | 先发布 `read`，随后 `response.failed / tool_name_conflict` | 完整的 `read_file` | 一个合法声明正好是另一个的前缀。先发布会把调用绑定到错误名称 |
| 有调用 ID 和完整参数，全程缺工具名 | `response.failed / tool_identity_missing` | 发出名为 `tool` 的 `tool_use` 并正常收尾 | 消费者收到了请求中未声明的工具 |
| 先发 `finish_reason=stop`，随后新增工具，再发用量 | 发布并完成该调用，`response.completed` | 发布该调用，结束原因为 `tool_use` | 客户端可能执行出现在生成终点之后的动作 |
| 首帧响应 ID 为 `chatcmpl_one`，结束帧改为 `chatcmpl_two` | 创建的 ID 为 `resp_one`，成功终态为 `resp_two` | 以 `message_stop` 收尾 | Responses 的两端无法用同一 ID 关联。这里变的是整次响应 ID，工具调用 ID 始终相同 |

工具名分片和全程缺名这两个产生 `response.failed` 的样本在本地用量日志里均为 `stream_status=completed, status_code=200`。转换器用普通事件向量返回语义失败，转发器仍可按上游 Chat 的正常结束路径结算。修复需分别观察已提交的 HTTP 状态、下游唯一终态、日志结果和已经产生的用量。仅修改输出 JSON 会保留这处错账。[转换器返回失败帧](src/proxy/stream_transforms.rs#L5007) · [转发器选择结算状态](src/proxy/forwarder.rs#L32095) · [用量更新](src/proxy/usage.rs#L389)

codex2api 用请求声明的工具名识别前缀，在 `read_file` 唯一确定后才发名称和已缓冲的参数。OpenCode 客户端会拒绝 stop 后新增的工具增量。Server 的 Buddy 解码器已经分别处理结束后的业务数据与合法用量尾帧，可作为同仓对照。建议只在已经确认工具身份时发布，保留先到的正文、原始参数、单次收尾和请求内存预算。集成验收还要覆盖重复发送同一完整名称、两个不同声明的真实冲突、匿名续片，以及正常的零用量尾帧。[codex2api 名称判断](https://github.com/james-6-23/codex2api/blob/e2fa4a031b83f3b8931b3b55f89e794a804469ff/proxy/grok_protocol.go#L918) · [分片反例](https://github.com/james-6-23/codex2api/blob/e2fa4a031b83f3b8931b3b55f89e794a804469ff/proxy/grok_chat_stream_regression_test.go#L28) · [OpenCode 对终态后工具的检查](https://github.com/anomalyco/opencode/blob/cd0d037d68f389230c6452f846b3a43635cf2bf9/packages/ai/src/protocols/openai-chat.ts#L1165) · [Buddy 尾帧检查](src/proxy/codebuddy.rs#L612)

<a id="enhance-current-two-turn"></a>

### 29.2 Antigravity 回放与 Gemini 客户端错误

**决定签名位置的是客户端是否保留模型轮。** 第一次生成返回一个带签名的思考片段，随后同轮依次发出 `call-a`、`call-b` 两个同名工具。第二次请求固定账号、模型、Share、会话和工具参数。对 IDE/Agy × Gemini/Claude × 有无原模型轮 × 回执合写/分写跑了 16 个组合。每组恰有两次生成，上游最终都收到两个配对正确的回执。只改变回执分条方式，结果一致。只改变模型轮是否存在，签名位置随之改变。[两轮正式转发夹具](src/proxy/forwarder.rs#L41739) · [回执匹配](src/proxy/antigravity_replay.rs#L989)

| 第二次请求的历史 | 发往上游的模型轮 | 首个 functionCall | 第二个 functionCall |
| --- | --- | --- | --- |
| 客户端保留无签名的模型调用轮，回执合写或分写 | 两个调用 | 带原签名 | 无签名 |
| 客户端省略模型调用轮，回执合写或分写 | 一个带原签名的空 thought 部件，随后两个调用 | 无签名 | 无签名 |

`patch_model_content` 会把已省略的前置签名补到首个匹配调用，`minimal_model_content` 重建时则生成独立的空 thought 部件。两条路径都只保留一份原签名，但工作树的两轮断言和 CLIProxyAPI 对并行组首个 functionCall 的位置要求均指向第一种投影。这里已证实本地出站差异，尚无厂商拒绝第二种投影的回执。建议优先让两条路径对这份前史生成相同的首调用签名，保留有独立签名的第二个调用、已有合法思考部件及引用不匹配时的拒绝条件。[补现有模型轮](src/proxy/antigravity_replay.rs#L852) · [重建模型轮](src/proxy/antigravity_replay.rs#L1117) · [Server 冻结合同](assets/contract/antigravity-r4-wire-delta.json) · [CLIProxyAPI 的组首校验](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/signature/gemini_validation.go#L230)

**Gemini 已提交的流错误。** 给 Agy 的 Gemini 入口一个输出 `hello` 后直接 EOF 的本地上游。Server 已经返回 HTTP 200，实际响应体包含文本帧和 Google RPC 错误。将这段原样响应交给 Google Go SDK `google.golang.org/genai v1.79.1` 的 `GenerateContentStream`，消费者得到一个文本 chunk，随后 `errors.As` 读到 `APIError{Code:502, Status:"UNAVAILABLE"}`。对照的旧信封用字符串 `error.code`、数字 `error.status` 并追加 `[DONE]`，同一 SDK 未识别出该 APIError。两种输入各只请求一次各自的回环服务。CLIProxyAPI 也在客户端解码层验收首个业务帧前后两种错误时机。[Server 错误帧](src/proxy/forwarder.rs#L33717) · [HTTP 错误映射](src/api/error.rs#L201) · [CLIProxyAPI 的 SDK 回归](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/sdk/api/handlers/gemini/gemini_handlers_stream_error_test.go)

工作树仍有 3 个跨入口回归按小写内部码在整段正文中做字符串匹配。实际 Gemini 流分别发出 403 `PERMISSION_DENIED`（服务资格）、502 `UNAVAILABLE`（无候选终态的 EOF）、503 `UNAVAILABLE`（Buddy 请求内存耗尽）。对应的 `error.details[0].reason` 是大写机器码。下一步应按下游协议解析唯一错误帧，分别断言数值 code、status、reason、已输出正文和无成功终态，同时保留原有的脱敏、用量结算、请求次数及账号状态断言。SDK 的 502 解码已有实测，403 和 503 在本轮核对的是 Server 输出。[服务资格用例](src/proxy/forwarder/antigravity_native_tests.rs#L55) · [EOF 用例](src/proxy/forwarder/antigravity_r5_tests.rs#L136) · [内存耗尽用例](src/proxy/forwarder/codebuddy_http_tests.rs#L1752)

<a id="enhance-current-buddy-kimi"></a>

### 29.3 Buddy 的工具分片与 Kimi 的计量

**CodeBuddy 和 WorkBuddy 在工具名分片时有可复现的 SSE/JSON 差异。** 通过两产品各自的绑定账号，在 CN、Intl 的 Codex Responses 入口分别请求流式和非流式。模型目录、响应 ID、调用 ID、工具声明和请求数据保持相同。每个产品、站点和输出模式的组合均测三种上游输入，共 24 次生成，每个请求只生成一次。较早 §28.2 中的响应 ID 错配已经有独立负例，工作树的同索引双调用用例也已通过。[实际产品与站点转发](src/proxy/forwarder/buddy_codex_tests.rs#L355) · [解码及工具合同](src/proxy/codebuddy/tool_contract.rs#L38)

| 同一个调用的上游输入 | 两产品两站点的 JSON 聚合 | 两产品两站点的 SSE |
| --- | --- | --- |
| 一帧给出完整 `lookup`、完整参数 | 正常完成，工具和参数正确 | 同样正常完成 |
| 声明 `look`、`lookup`，工具名分两帧给出 `look` 和 `up`，参数也按增量给出 | 正常完成，`lookup` 得到 `{"q":"one"}` | 先宣布 `look`，随后 `response.failed / tool_name_conflict` |
| 首帧给出参数前缀，次帧给出包含该前缀的完整对象 | HTTP 502，`invalid_tool_json` | 首正文已发出，随后 `response.failed` |

第二行给出了共享 Responses 工具名修复在 Buddy 的直接验收入口。第三行是另一类输入，cli2api 的夹具明确支持累积参数。Server 当前按增量拼接并严格校验 JSON。将它列为条件研究，先确认对应产品、站点和生成身份确实使用快照格式，再决定是否在该解码器处理，保留严格的业务参数校验。刷新控制面另有两产品双站点的根业务码、撤权及结果未知回归。[cli2api 累积参数用例](https://github.com/caigee-cmd/cli2api/blob/6ed548cbd182feaec892a9a1628e30ccd1cebc8a/internal/gateway/toolargs_stream_test.go#L36) · [Buddy 转发与回执基线](#enhance-r8-current-plan)

**Kimi 的套餐额度与单次推理用量走两条路径。** managed OAuth 实际额度刷新回环依次收到有效 25%、仅含比例的未知信封、只有分母的未知信封。两次未知均保留原窗口、百分比和成功时间。从同一状态目录重新加载后仍读到原额度，随后有效的 42% 才推进时间，旧版本写入被拒绝。静态 Coding Plan 已有按 5 小时、7 天及两种月度范围解析比例窗口的独立用例。这两项列入回归。[账号刷新、重载与写入竞争](src/proxy/forwarder/kimi_r7_tests.rs#L392) · [静态比例窗口](src/domain/providers/coding_plan.rs#L1625) · [OAuth 未知读数处理](src/clients/oauth/quota.rs#L1910)

同一 `kimi_code` 模拟 Chat 上游返回 8 个输入、2 个缓存读取、3 个输出、合计 11。在 Responses、Gemini 和原生 Chat 三个请求入口分别测试仅顶层、仅 `choices[0].usage`、两处相同，共 9 次生成。顶层存在时三种入口和账本均读到 8/2/3/11。仅 choice 中有值时，原生 Chat 保留嵌套计数，Responses 和 Gemini 的转换结果四项都是 0，三个入口的账本四项都是缺失。OpenCode 的解析器优先读顶层再取 choice。其 Moonshot 目录下 17 个记录文件的 25 次交互均指向 `api.moonshot.ai`，每次先在 choice 给出计数，随后根字段给出同值。现有记录支持“同报只计一次”这一验收，`api.kimi.com` 订阅仅报 choice 的发生率和适用模型仍待本站点证据。[OpenCode 计量读取](https://github.com/anomalyco/opencode/blob/cd0d037d68f389230c6452f846b3a43635cf2bf9/packages/ai/src/protocols/openai-chat.ts#L1132) · [Moonshot K3 录制样本](https://github.com/anomalyco/opencode/blob/cd0d037d68f389230c6452f846b3a43635cf2bf9/packages/ai/test/fixtures/recordings/moonshot-chat/k3-streams-text-with-default-effort.json) · [Server 的 Kimi 地域和入口](docs/provider/kimi-code.md#L42) · [流用量合并](src/proxy/stream_transforms.rs#L3425)

<a id="enhance-current-inventory"></a>

### 29.4 全类型处置表

表中账号 ID 与 Rust 账号清单一致。另列的 Provider 凭据、公开免费通道及静态套餐分别按实际 Driver 判断。各行的 App 映射、18 个参考仓完整提交和源码入口可在 §27 查阅。[逐类型 App 矩阵](#enhance-r8-provider-matrix-20261129) · [参考仓冻结点](#enhance-r8-reference-set)

| 账号或入口 | 推荐实现与当前 Server 的对照 | 下一步验收 |
| --- | --- | --- |
| Antigravity IDE `antigravity_oauth`、CLI `agy_oauth` | CLIProxyAPI 按原调用分组回执，Manager 单独处理签名部件。Server 按账号、会话、前史和调用身份回放。分条回执的配对已有本地覆盖，最终签名位置见 §29.2 | 两种账号各走 Gemini、Claude，比较第二次请求的每个 part、回执和一次性签名归属。[回放](src/proxy/antigravity_replay.rs#L510) |
| Claude `claude_oauth`，另有 `claude` API key 和 `claude_auth` relay | CLIProxyAPI 在缺 `message_stop` 时返回流失败。tokenswitch 针对 Fable 5.2 特判已配对、无 thinking 的工具续轮。Server 的定向改动影响 `codex.custom_http` → Anthropic。原生 OAuth Messages 已能转发该历史 | 自定义入口的 5.2 正例发送一次，5.1、前缀相似的旧日期型号、错误回执 ID 各发零次。原生 Messages、count_tokens 与签名完整性独立保留。[定向回环](src/proxy/forwarder/claude_thinking_history_tests.rs#L334) · [原生终态](src/proxy/anthropic_semantics.rs) |
| Codex `codex_oauth`，另有 `codex` 静态 key | CLIProxyAPI 区分余额、用量窗口和临时容量错误。Server 对 `insufficient_quota`、`credit_balance_exhausted` 已通过 HTTP/SSE 和 WS 回环。首正文前 HTTP 为 429，保留机器码，无推测的重试间隔。正文后发 `response.failed` | 8 个 HTTP 组合和 4 个 WS 组合各发一次生成。继续回归同会话握手协商。代码中的“连接池”专指 `ResponsesWebSocketPool` 保存可复用的上游 WS，键包含最终协商头的摘要，仅对有 session ID 的 Codex 模式启用。[余额用例](src/proxy/forwarder/codex_r6_tests.rs#L891) · [WS 定义](src/proxy/forwarder.rs#L685) · [合并头与构建键](src/proxy/forwarder.rs#L13760) |
| Gemini `gemini` API key，退役账号 `gemini_cli` | 原生 key 的 generate、stream、count 与 Agy 的 v1internal 上游分开。CLIProxyAPI 和 Go SDK 提供客户端错误解码对照 | 验收首帧前 HTTP 错误和首正文后 RPC 终态，分别记录原生 key 与桥接入口。旧 CLI 保留读取历史配置。[SDK 对照](#enhance-current-two-turn) |
| GitHub Copilot `github_copilot` | OmniRoute 与 CLIProxyAPI 交换短期 token 后读模型目录。Server 根据绑定账号的 `supported_endpoints` 选择 Chat、Responses 或 Messages，发送前重查模型权限。仅目录选 Chat 的回环证明同索引双工具与尾帧用量能到达 Messages 和 Gemini | 复用 §29.1 的后终态及分名反例前先确认模型选中 Chat。原生端点继续用 token 换代、目录撤权和一次 401 预算验收。[目录和端点](docs/provider/copilot.md) · [两客户端回环](src/proxy/forwarder/r5_timing_tests.rs#L789) |
| Cursor `cursor_oauth`、`cursor_apikey` | OmniRoute 分 SDK key 交换、活跃 h2 会话及冷续接。Server 的 OAuth 账号和 Provider 自有 SDK key 有各自的绑定，进行中的工具回复与会话关联 | 已回归并发冷续接只开一次、取消关闭 h2 两端。后续按凭据切换或取消时正在等待的工具结果验收。[会话驱动](src/proxy/cursor/agent_driver.rs) · [传输](src/proxy/cursor/h2_client.rs) |
| Grok `grok_oauth` | grok2api 的 Build 通道按生成事件更新空闲计时，sub2api 以 team 和 model 记录限流。Server direct xAI 有自己的 Responses、媒体、重放与限流范围，已覆盖握手更新及 Retry-After 日期 | 保留 direct 下无范围 429 的绑定账号冷却。若同渠道样本能区分模型或团队，再用同账号两模型验证作用域。Build 压缩与隐藏 Web 计时独立验收。[direct 限流](assets/contract/r6-grok.json) · [计时参考](https://github.com/chenyme/grok2api/blob/8535932b0783db2033657f36e2e1a84196c4e151/backend/internal/infra/provider/cli/semantic_streamidle.go) |
| Kiro `kiro_oauth`、Amazon Q `amazon_q_oauth` | kiro.rs 明确区分 CLI、IDE 的请求 origin。Server 已把改写限定在协议层，工具参数或回执中同名字段保留原值。Q 的账号、区域、分页目录及发送资格有独立路径 | CLI/IDE 分测 origin 和事件终态。Q 另测同代不同凭据隔离、两 App 正式转发及固定账号刷新。[Kiro 请求](src/proxy/kiro/endpoint.rs#L152) · [Q 目录](src/clients/oauth/amazon_q_runtime.rs) |
| Qoder `qoder_cosy` | qoder2api-hub 合并实时目录和本机快照，再按场景决定默认 effort。Server 分 Global OAuth、Global PAT、CN OAuth，并把目录有效期、模型与凭据作用域带入准备和发送 | 保留目录撤权和不完整工具参数的负例，PAT 的 job token 与 OAuth 刷新分别验收。冻结的 CLI 终态样本已通过。[COSY 合同](docs/provider/qoder-cosy.md) · [目录失效](src/proxy/qoder_runtime/resident.rs#L266) |
| `codebuddy_oauth`、`workbuddy_oauth` | workbuddy2api-hub 有桌面/CLI/VSCode 出站身份，cli2api 提供 CLI 推理和工具分片，workbuddy-switch 提供 WorkBuddy 双站原生登录/用量，codebuddy2openai 提供最小 Chat 对照。Server 的刷新结果、产品、站点、目录凭据代次和严格终态分别核验 | 两产品 × CN/Intl × 流式/聚合按 §29.3 跟踪。刷新 HTTP 200 带失败业务码、已发出但响应丢失，以及目录换代时的请求次数分别列账。[Buddy 工具校验](src/proxy/codebuddy/tool_contract.rs) · [刷新回执](src/clients/oauth/codebuddy.rs) |
| Trae `trae_solo`、`trae_raw_chat`、`trae_raw_chat_intl` | trae2api-hub 的 SOLO 有结构化工具，raw_chat 有独立通道。Server 的 CN SOLO/CN raw 会在发送前复核目录版本，Intl raw 有显式模型约束 | 三条通道的四个客户端请求入口已有计时回环。继续按区域验证撤权后零发送、工具/媒体与终止事件。SOLO 聚合耗时与首内容时机分别记录。[请求合同](docs/provider/trae-solo.md) · [目录版本](src/proxy/trae_runtime/lease.rs) |
| Ollama `ollama_cloud` | 官方 daemon 的 Cloud 路由和直接 Cloud API key 身份不同。Server 两个 Cloud Profile 均使用 Chat Driver，Responses 和 Messages 共享这条上游，能直接比较同一输入 | 当前优先项见 §29.1。已有同索引双调用、长度截断和稀疏计量正例保留。直接 key 的原生 Responses 另需端点与凭据证据。[正式转发回环](src/proxy/forwarder/ollama_r5_tests.rs) |
| Kimi `kimi_code`，另有静态 Kimi Coding | Server 按客户端选择 Messages/Chat。与 tokenswitch 对照额度窗口，与 magpie 对照 K3 的枚举工具声明。本地 K3 Chat 回环显示有/无显式 scalar type 的等价声明得到相同工具 body | 当前增量是 choice 层计量的条件项，见 §29.3。保留同账号重启、旧额度版本和 K3 工具声明用例，实际站点、套餐和模型接受性单独取证。[正式入口用例](src/proxy/forwarder/kimi_r7_tests.rs#L482) |
| DeepSeek `deepseek_account`、`deepseek_api` | OmniRoute 的 Web 事件解码与 Server 的导入账号通道可对照。Server 将 Web 会话限定到账号、凭据代次和 Share，静态 key 用独立 Messages/Chat Profile | Web 复用与凭据换代分别验收。静态 key 以选中的协议和模型验证生成。[会话作用域](src/proxy/deepseek_runtime.rs#L233) · [静态契约](src/proxy/provider_ops/static_r5_tests.rs) |
| Bedrock `aws_bedrock`、NVIDIA `nvidia`，另有 `openrouter` | OmniRoute 提供 Bedrock bearer 及 NVIDIA/OpenRouter 的 Chat 参考。Server 的 Bedrock 分 bearer/SigV4，NVIDIA 和 OpenRouter 依据具体 Profile 选协议 | 保留 Bedrock 的分片 EventStream、签名唯一性和错误用例，静态 Profile 分开测列表、凭据及生成。§29.1 的新反例需在相应 Chat Driver 上重现后再归到具体 Provider。[Bedrock 转发](src/proxy/forwarder/bedrock_r5_tests.rs) · [注册表](assets/contract/provider-registry.json) |
| OpenCode Zen `opencode_zen`、其余静态套餐及隐藏 Web | zen-gate 的公开免费目录有三种上游协议。Server 已有免费模型筛选、用量尾帧与干净 EOF 的回归。全部 20 个 Coding Plan Profile 保持产品/地域和推理、额度凭据分工。4 个隐藏 Web Profile 的 Grok/Perplexity 使用整段校验 | Zen 以具体免费模型和协议验收。隐藏通道的增量输出须处理替换快照、取消和回压，再测首内容时间。静态套餐按 manifest 的固定 origin 分别验证。[Zen 解码](src/proxy/opencode_zen/stream.rs) · [套餐清单](assets/contract/coding-plan-registry-manifest.json) · [Web 数据面](src/proxy/web_session.rs) |

<a id="enhance-current-order"></a>

### 29.5 建议排期与完成条件

| 顺序 | 计划与前置条件 | 可观察的完成条件 |
| --- | --- | --- |
| 1 · P1 | 将 Chat `finish_reason` 与合法用量尾帧分开处理，统一转换失败和转发结算。先用 Ollama，再用目录明确选 Chat 的 Copilot | stop 后的工具不会获得可执行完成事件，合法尾帧照常计数。正文已交付时全程只有一个下游失败终态，用量日志反映失败，保留实际计数，生成一次。完整工具和 length 正对照继续通过 |
| 2 · P1 | 在具有声明表的请求中延迟歧义名称的发布。明确工具身份失败时返回该协议可识别的错误。Buddy 分别跑专用解码器、SSE 与 JSON 聚合 | 完整名、分片名、合法重复名、同名不同 ID、缺名和真实冲突均有用例。可唯一解析的调用从宣布到回执始终使用相同 ID、全名和参数。缺名样本无虚构工具，已交付正文仍可读，每组生成一次 |
| 3 · P1，可独立进行 | 让 Antigravity 重建省略模型轮时的签名落在原组首个匹配的调用，核对回执分条时的消息边界 | 两种账号 × 两种客户端的最终 v1internal 请求均符合独立的部件顺序、签名位置与唯一性断言。覆盖调用专有签名、前置签名、重复/缺失 ID、夹入正文、改变账号代次。没有匹配的历史时保持原绑定 |
| 4 · P2 | 在 Chat 响应首个非空 ID 确定后校验后续显式 ID | 无 ID 的用量尾帧仍能结算。显式 ID 冲突时，客户端收到一个归属明确的失败终态，账本也记录失败 |
| 5 · P2，可立即验收 | 将 3 个 Gemini 跨入口回归换成结构化协议断言 | 403/502/503 各只有一帧错误，可由目标 SDK 识别，各自原有的计量与脱敏断言继续成立 |
| 6 · 条件 P2 | 为 Kimi 同站点、同模型的 choice 层计量补充证据，核验缺失、显式零、顶层与 choice 相同或冲突 | 8/2/3/11 在客户端与账本对齐。同一次用量只计一次，无可识别计数时保留未知 |
| 7 · 条件 P2 | 为 Buddy 的累积参数补充产品、站点与生成身份样本，再决定是否解释为快照 | 对已证实的快照和标准增量能还原同一业务对象，真正截断或无法唯一确定的参数应明确失败，测试同时检查 SSE 与 JSON |

以下命令可在上述工作树中复跑 4 个已知失败用例。验证源码差异时，先固定快照，再分别检查下游响应和最终上游请求。

```bash
RUST_MIN_STACK=67108864 cargo test --locked --lib -- --exact --test-threads=1 \
  proxy::forwarder::tests::antigravity_r4_two_turn_final_wire_preserves_preceding_signature \
  proxy::forwarder::tests::antigravity_native_tos_is_scoped_redacted_and_blocks_without_auth_invalidation \
  proxy::forwarder::tests::antigravity_r5_both_rails_and_apps_reject_eof_or_done_without_gemini_terminal \
  proxy::forwarder::codebuddy_http_tests::codebuddy_stream_bridge_memory_exhaustion_emits_one_redacted_terminal
```

**验证口径。** 本轮独立复跑 32 个现有定向控制用例，32 个通过。另取交接整库日志中的 4 个失败用例在工作树二进制上复跑，4 个均复现，其中 3 个涉及 Gemini 错误断言，1 个涉及签名投影。交接整库日志为 4789 通过、4 失败、7 忽略，对应当时的 4800 个库测试。上述定向结果与该次整库运行分别计数。临时源码副本只增改诊断夹具，分别观察 Ollama 的 10 个协议组合、Buddy 的 24 个组合、Antigravity 的 16 个两轮组合、Kimi 的 9 个计量组合，并用当前 Agy 转发器产生的实际 SSE 做 SDK 对照。所有上游观测仅使用本地回环，SDK 版本固定。仓内 `audit-provider-coverage.mjs --check` 和 `audit-provider-conformance-evidence.mjs --check` 均通过。操作索引有 233 条本地夹具、9 条历史记录、0 条真实操作回执。后续仅为实际运行的 Provider、客户端、操作和流模式登记证据。[操作索引](assets/contract/provider-conformance-evidence.json) · [逐类义务](assets/contract/r7-scope-review.json)

<a id="enhance-r8-final-review"></a>

## 30. R8 逐类实施与整体复核（2026-11-29）

研究基线、推荐仓提交及各类账号的 App 和凭据归属见 §27、§29。本节接续 `b2f6838` 的计划和交接时的实现，记录本仓实际入口产生的结果。下文一次生成指一次向本地模拟推理上游发送请求。账号刷新、目录读取、HTTP 响应头和已经提交的 SSE 终态分别计数。[推荐仓版本](#enhance-r8-reference-set) · [全账号处置表](#enhance-current-inventory)

### 30.1 生成、重放与用量

| 路径 | 实施与验收结果 |
| --- | --- |
| Antigravity IDE、Agy CLI | 第二轮请求允许相邻的纯工具回执分条提交。按原历史、调用身份和账号代次匹配完整集合，重建省略的模型轮时把紧邻思考部件的签名移到首个匹配的无签名调用。原调用自己的签名保留。两种账号 × Gemini/Claude × 保留/省略模型轮 × 回执合写/分写比较最终 v1internal 请求，单组两次生成。缺回执、重复 ID、夹入正文和换代沿用隔离回归。[回放实现](src/proxy/antigravity_replay.rs) · [两轮转发断言](src/proxy/forwarder.rs) |
| Gemini 错误 | 客户端已收到正文后，错误以单条 Google RPC SSE 结束。用 Go SDK `google.golang.org/genai v1.79.1` 离线重放三份本仓回环输出，403 为 `PERMISSION_DENIED`，502、503 为 `UNAVAILABLE`。每次得到一个可分类的 APIError、一次请求及错误以前的正文。前两种保留 `TOKENSWITCH_STREAM_ERROR`，内存拒绝保留 `TOKENSWITCH_REQUEST_MEMORY_EXHAUSTED`。Rust 回归同时核对脱敏、账号状态和调用次数。[服务拒绝](src/proxy/forwarder/antigravity_native_tests.rs) · [缺终态](src/proxy/forwarder/antigravity_r5_tests.rs) · [内存错误](src/proxy/forwarder/codebuddy_http_tests.rs) |
| Ollama Cloud | 从正式 Responses、Messages 入口分别发送完整名、正好等于另一声明前缀的短名、分片、重复名、缺名、冲突、stop 后新增调用和响应 ID 改变。每种既测整批字节又测跨网络块，共 32 个组合，各生成一次。有效调用从宣布到收尾使用同一 ID、全名和参数。失败保留正文，只交付一个失败终态，账本记 502；合法尾部用量仍为 8 个输入、2 个缓存读取、3 个输出、总计 11。另测同索引双 ID、匿名歧义、length 截断和显式零。[正式转发](src/proxy/forwarder/ollama_r5_tests.rs) · [Chat 转换](src/proxy/stream_transforms.rs) |
| GitHub Copilot | 使用绑定账号、目录选中 Chat 的 `gpt-5.5`，分别从 Messages、Responses、Gemini 发送分名、冲突、缺名、终止后新增调用和 ID 漂移，共 15 个组合。每组生成一次。另有同索引双工具和 length 对照。Responses 协议的响应 ID 在发布后固定，未提供 ID 的用量尾帧可补计量。目录选中原生 Messages/Responses 的既有测试继续按自身端点验收。[目录与转发回环](src/proxy/forwarder/r5_timing_tests.rs) |
| Claude | 原生 OAuth Messages 继续支持已有的配对工具历史。Codex 自定义 Anthropic 入口识别 Fable 5.2 在上一轮主动省略 thinking 的合法情况。5.2 的正确配对生成一次，5.1、相似日期的旧型号、错误回执 ID 均在发送前拒绝。已有 thinking 的签名逐字保留，丢失的签名不能用模型例外补回。[模型与签名条件](src/proxy/transforms.rs) · [最终出站请求](src/proxy/forwarder/claude_thinking_history_tests.rs) |
| OpenAI / Codex | `insufficient_quota`、`credit_balance_exhausted` 在 HTTP/SSE 首正文前返回 429 并保留机器码，首正文后以失败终态结束。WS 使用相同余额分类。两种错误信封覆盖 8 个 HTTP 和 4 个 WS 组合，每组一次生成。余额本身不提供重置时刻。§29 所说的连接复用特指有 session ID 的上游 Responses WebSocket，复核时分别检查最终握手条件相同和变化的会话。[余额与同会话握手](src/proxy/forwarder/codex_r6_tests.rs) · [WS 池及握手键](src/proxy/forwarder.rs) |
| CodeBuddy、WorkBuddy | 两个产品分别使用 CN/Intl 的绑定目录和生成身份。正式 Responses 入口对完整名、分名、重复名、缺名、冲突及累积参数各跑 SSE 和聚合 JSON，共 48 个组合，每个请求一次生成。合法两片 `look`、`up` 返回 `lookup`。缺名、冲突和错误参数在专用解码器拒绝。回归另覆盖同索引不同 ID、响应 ID 变化、完整但 length 的工具及真正截断的参数。控制面独立检查 HTTP 200 携带失败业务码、已撤权、刷新结果未知，失败回执不会登记为成功。[工具校验](src/proxy/codebuddy/tool_contract.rs) · [数据面回环](src/proxy/forwarder/buddy_codex_tests.rs) · [刷新回执](src/clients/oauth/codebuddy.rs) |
| Kimi Code 及静态 Kimi Coding | 静态套餐解析比例、计数优先级、零比例及四种窗口。managed OAuth 遇到未知或只有分母的额度时保留上次有效窗口与成功时间，重启可读，新观测才推进成功时间。K3 Chat 工具声明仅在标量类型可由 enum/const 推出时补 type。推理计量另测 7 种形态 × Responses、Gemini、原生 Chat 共 21 组，涵盖两处同报、冲突、显式零和未知。协议转换保留未知，原生 Chat 保留上游嵌套数据，账本只结算可识别的根级用量。[管理账号与推理回环](src/proxy/forwarder/kimi_r7_tests.rs) · [静态套餐](src/domain/providers/coding_plan.rs) · [工具声明](src/proxy/kimi/tool_schema.rs) |

### 30.2 条件项与其余订阅类型

- **Kimi choice 层计量。** OpenCode 在读取计量时允许从 choice 取值。17 个 Moonshot 录制文件中 25 次交互都指向 `api.moonshot.ai`，且后续顶层报告同值。CLIProxyAPI 的 Kimi 流夹具也提供顶层计数。现有材料不足以给 `api.kimi.com` 的订阅 K3 启用仅 choice 计费；同站点、同模型可核验的单报样本仍是启用条件。当前相同或冲突的双报只按顶层计一次，均无可识别根级计数时 Responses 返回 null，Gemini 省略 usageMetadata。[原始对照及样本链接](#enhance-current-buddy-kimi) · [Server 回归](src/proxy/forwarder/kimi_r7_tests.rs)
- **Buddy 累积参数。** cli2api 的 `TestStreamHandlesCumulativeArguments` 是通用网关夹具。Hub 与 codebuddy2openai 在所查聚合路径按增量拼接，workbuddy-switch 的登录和用量资料也无法证明某一生成身份使用累积参数。两个产品在两站点均保留严格 JSON 校验。只有能区分该产品、站点和生成身份的上游样本，才足以把对应参数解释为快照。[原始对照及样本链接](#enhance-current-buddy-kimi) · [本仓双路径](src/proxy/forwarder/buddy_codex_tests.rs)
- **Cursor、Grok、Kiro/Amazon Q、Qoder、Trae。** Cursor 分 OAuth CLI 与 SDK key 检查 h2 活动会话、冷续接与取消。Grok direct 保留有明确身份范围的限流和 Responses 工具语义，Build 与隐藏 Web 独立。Kiro 分 CLI 与 IDE 检查 origin；Amazon Q 另查区域、账号及目录世代。Qoder 分 Global OAuth/PAT 与 CN OAuth 检查目录和工具终态。Trae 的 SOLO、CN raw、Intl raw 分别检查目录/显式模型、终态及首内容计时。各类实际回归与推荐仓按 §29.4 对照。[逐类矩阵](#enhance-current-inventory) · [操作范围](assets/contract/r7-scope-review.json)
- **DeepSeek、静态凭据及额外 Profile。** DeepSeek 导入账号覆盖固定身份的会话复用与 401，API key 的 Messages/Chat 独立。Bedrock 检查两种凭据、签名与分片 EventStream，NVIDIA、OpenRouter 按 Profile 检查生成及目录。Gemini 原生 key 保留 generate/stream/count，退役 Gemini CLI 保留旧配置读取。OpenCode Zen 以实际选中的免费模型和协议验收。20 个静态套餐和 4 个隐藏 Web Profile 仍按原地域、凭据用途和通道约束运行。[各 Profile 的处置](#enhance-current-inventory) · [条件能力清单](#enhance-r8-compat-checks)

<a id="enhance-r9-plan"></a>

## 31. 全订阅账号反代对比与下一轮增强计划 R9（2026-11-29，仅规划）

### 31.1 范围和研究基线

当前优先处理上游失败被显示为完成、缓存命中被记作普通输入这两类问题。Ollama Cloud / OpenRouter、Antigravity / Agy 与公开 Gemini key 在各自入口有可重复的终态反例。Qoder 在三条凭据通道均会丢失已报告的缓存命中。Copilot 已按模型选端点，但目录明确限制的推理档位和工具仍能被发往上游。Codex 的容量错误和 Zen 的截断日志各有独立的验收项。Kimi 的原分帧反例在现有工作树上已经通过。[当前排期](#enhance-r9-order) · [工作树复测](#enhance-r9-recheck) · [逐类源码](#enhance-r9-inventory)

两次研究均取 `main@b2f683812702` 及当时未提交的源码。用 `git diff -- src | git hash-object --stdin` 标识差异，§31.2 的首轮输入为 `73b5ecd8661bb0f6e4df69ccc848e7fe93e6a373`，§31.4 的排期按 §31.5 复测的 `88d1ee0967ba2371e9fc2a2fb3b723d82bac5802` 制定。Rust 账号清单登记 **23 类账号**，其中 16 类原生 OAuth、1 类 DeepSeek 仅导入、6 类仅存元数据（5 类静态凭据兼容记录及已退役的 Gemini CLI）。产品要求有 **29 个 ProviderType、61 个 ProviderType/App 组合**。注册表有 93 个 Profile、29 个 Driver。App 组合按 ProviderType 计算，Profile 还区分认证方式、地域与上游协议。[账号清单](src/domain/accounts/managers.rs#L1037) · [凭据归属](docs/provider/coverage.md#L11) · [产品要求](assets/contract/server-provider-requirements.json) · [注册表](assets/contract/provider-registry.json)

账号清单之外的六个 ProviderType 为 `claude`、`claude_auth`、`codex`、`gemini`、`openrouter` 和 `opencode_zen`。另对照了 10 个静态套餐产品与地域组合的 20 个 Profile，以及 Grok Web、Perplexity Web 的 4 个隐藏 Profile。§31.3 将这些入口与相关订阅放在一起，§27.3 列出每类支持的 App。[完整 App 矩阵](#enhance-r8-provider-matrix-20261129) · [套餐清单](assets/contract/coding-plan-registry-manifest.json) · [账号归属与隐藏 Profile](assets/contract/r7-scope-review.json)

逐目录读取了 Antigravity、Claude、Codex、Cursor、Grok、Kiro、Qoder、CodeBuddy、Trae、OpenCode 的 `AGENTS.md`，Ollama 进入其官方子仓。Gemini、GitHub Copilot、Kimi、Amazon Q 和静态类型按实际 Driver 补读。**18 个不同参考仓**的本地 HEAD 逐一核对，与 §27.2 一致。OmniRoute、sub2api、cli2api 有本地改动，引用的是 Git 提交对象。Grok 取 `Grok/grok2api`，OpenCode 的免费网关取 `zen-gate`，官方 `opencode/packages/ai` 用于核实消费者如何解释流。Buddy 指引另列的 `workbuddy-cliproxy` 未在当前目录检出，四个已检出的实现分别覆盖网关、产品身份、原生登录/额度及最小 Chat。[参考仓提交、推荐关系及源码链接](#enhance-r8-reference-set)

**验证口径。** 在工作树的临时副本中，仅在两份现有测试文件末尾追加研究夹具。6 个诊断用例执行 **193 组独立回环**，其中 Antigravity/Agy 100、共享 Chat 40、Codex HTTP/WS 36、Kimi 9、Zen 8。每组在读完下游后核对了一次上游生成（181 个 HTTP 请求、12 个 WS 轮次）。失败和截断输入有意包含在统计中。另复跑 **31 个现有定向回归，31 个通过**，包括交接提及的 Copilot 三个客户端、Buddy 两产品双站及 Kimi K3 三入口。覆盖清单和 conformance evidence 的 `--check` 均通过。这些观察来自本地回环，真实订阅的接受性、错误发生频率及计费以厂商回执验证。[交接用例和已实现行为](#enhance-r8-final-review) · [本次输入与观察值](#enhance-r9-findings)

<a id="enhance-r9-findings"></a>

### 31.2 首轮回环记录

以下数值保留首轮输入和对照。Kimi 的 8 / 11 差异只在该快照复现。当前树用同样的顺序、入口和计数重新测量，结果列在 §31.5。[当前工作树结果](#enhance-r9-recheck)

**Kimi K3 的顶层计数会随到达次序改变。** 使用同一绑定账号和模型，先发正文和 `finish_reason=stop`，再发 `choices: []` 的根级 `usage`，最后发 `[DONE]`。设 A 只含 `prompt_tokens=8`、`prompt_tokens_details.cached_tokens=2`，B 只含 `completion_tokens=3`、显式 `total_tokens=11`。每种输入分别走实际 Responses、Gemini、原生 Chat，9 次各生成一次。下表按“总输入 / 缓存读取 / 输出 / 总量”排列。原生 Chat 如实交付一帧或两帧，表中账本指三个入口各自写下的数值。[K3 转发夹具入口](src/proxy/forwarder/kimi_r7_tests.rs#L524) · [稀疏字段的参考用例](https://github.com/james-6-23/codex2api/blob/e2fa4a031b83f3b8931b3b55f89e794a804469ff/proxy/bridge_stream_usage_test.go)

| 顶层用量帧 | Responses 最终 usage | Gemini 最终 usageMetadata | 三个入口的账本 |
| --- | --- | --- | --- |
| 一帧同时含 A、B | 8 / 2 / 3 / 11 | 8 / 2 / 3 / 11 | 8 / 2 / 3 / 11 |
| A → B | 8 / 2 / 3 / 11 | **8 / 2 / 0 / 8** | 8 / 2 / 3 / 11 |
| B → A | 8 / 2 / 3 / 11 | **0 / 0 / 3 / 3** | **8 / 2 / 3 / 8** |

首轮快照中的 Gemini 桥在第一个仅含用量的尾帧就结束了生成。账本则先在单帧内推算 total，再把推算值交给跨帧合并器，后来的 A 因而覆盖了 B 明报的 11。当前工作树已将明报和推算分开，并在 Kimi 的 Gemini 桥等待剩余尾帧。真实订阅拆帧的频率仍未知。choice-only 计量与套餐额度沿用 §30 的证据口径。[当前账本解析](src/domain/usage/store.rs#L1730) · [跨帧合并](src/proxy/streaming.rs#L1226) · [当前三个入口的回归结果](#enhance-r9-recheck)

**Chat 上游明示错误时，三个转换入口会交付成功。** 用相同 Chat 数据测试 Ollama Cloud 的 Responses、Messages、原生 Chat 和 `gemini.openrouter` 的 Gemini 入口。每个入口各测 SSE 与 JSON。输入为 `stop`、`length`、`content_filter`、`error` 和 `network_error` 共 40 次。上游有正文、仅在 choice 上报告结束原因，SSE 有合法用量尾帧和 `[DONE]`。OpenCode 对两个错误值分别产生供应商错误和上游内部错误，并将陌生值保留为 unknown。这是该 Chat 方言的兼容证据，具体订阅型号报出该值的概率未经实网测量。[OpenCode 解析](https://github.com/anomalyco/opencode/blob/cd0d037d68f389230c6452f846b3a43635cf2bf9/packages/ai/src/protocols/openai-chat.ts#L929) · [客户端测试及未知值对照](https://github.com/anomalyco/opencode/blob/cd0d037d68f389230c6452f846b3a43635cf2bf9/packages/ai/test/provider/openai-compatible-chat.test.ts#L595)

| 客户端和实际 Profile | 上游 `error` 或 `network_error` | `length` 对照 |
| --- | --- | --- |
| Responses / `codex.ollama_cloud` | SSE 为 `response.completed`，JSON 为 `status=completed` | 两种均为 incomplete |
| Messages / `claude.ollama_cloud` | 两种均为 `end_turn` | 两种均为 `max_tokens` |
| Gemini / `gemini.openrouter` | 两种均为 `STOP` | 两种均为 `MAX_TOKENS` |
| 原生 Chat / `codex.ollama_cloud` | 两种均保留原错误值，流式日志为 completed | 原样传递 `length`，流式日志也为 completed |

两种错误的 16 个组合均返回 HTTP 200、各一次生成，8 个流式日志均为 `completed / 200`。已观测总用量均为 10。JSON 记录的 HTTP 状态是 200，通用非流式日志没有 `stream_status`。建议统一解析已知错误原因，流式在首个正文前按 HTTP 错误响应，正文已提交后保留它并输出一个符合目标协议的失败终态。JSON、原生 Chat 的原始信号、日志、用量各自断言。以 `stop`、`length`、`content_filter` 及陌生值作对照，避免将正常拒绝或未来方言统一归为传输失败。[Responses 流的默认完成分支](src/proxy/stream_transforms.rs#L5243) · [JSON 状态映射](src/proxy/transforms.rs#L5107) · [Messages 映射](src/proxy/transforms.rs#L7570) · [Cloud 检查 finish 与 DONE](src/proxy/ollama.rs#L16)

**Antigravity 与 Agy 的错误候选带前文时被当成正常回答。** IDE/CLI × Gemini/Claude × 流式/聚合 × 有无前文 × 5 种终止原因，共 80 次生成。每次一个候选，固定 index。有前文时先发一帧 `text`，再发终态与 7 个输入、3 个输出、总计 10。这 80 组的前文和终态位于同一上游 HTTP 数据块。[双通道正式转发夹具](src/proxy/forwarder/antigravity_native_tests.rs#L9) · [本地终态判定](src/proxy/gemini_semantics.rs#L79)

| 候选终止原因 | 有前文（每个原因 8 组） | 无前文（每个原因 8 组） |
| --- | --- | --- |
| `STOP` | HTTP 200。Gemini 保留 STOP，Messages 为 end_turn | HTTP 502，空输出对照 |
| `MALFORMED_FUNCTION_CALL` | HTTP 502 | HTTP 502 |
| `TOO_MANY_TOOL_CALLS`、`MISSING_THOUGHT_SIGNATURE`、`NO_IMAGE` | **24 组全为 HTTP 200**。Gemini 保留原值。Messages 转成 `stop_sequence`，12 个流式日志均为 completed | **24 组全为 HTTP 502** |

另做 **20 次有同步点的流式回环**。上游先发正文并暂停，测试客户端实际读到 `prefix-r9-gated` 才放行末帧。IDE/Agy × Gemini/Claude 的 HTTP 头此时均已提交 200。上述三个异常原因的 12 组仍被记为 `completed / 200`，Claude 客户端收到 `stop_sequence` 和 `message_stop`，Gemini 客户端收到原异常值。对照的 4 组 `MALFORMED_FUNCTION_CALL` 在同样时刻分别发出 Messages error 或 Google RPC 502/UNAVAILABLE，日志为 `transform_error / 502`。4 组 STOP 正常结束。20 组均保留 7/3/10 的用量，读完响应时各只有一次生成。

OpenCode 对这三个值有明确的 InvalidProviderOutput 分支。CLIProxyAPI 对裸 candidates 和 v1internal 包装的 `NO_IMAGE` 都有未完成断言。Manager 的流读取另行观察是否出现 finishReason 和图像部件。Server 目前只在三种其他异常值上直接报错，前文足以满足剩余分支的“已有输出”条件。建议让已知生成错误优先于“发出过正文”，保留内容过滤、长度截断与正常 STOP 独立分类。验收同时检查两种账号、两种客户端、零次自动重放、唯一终态和先前用量。这里只验证对已收到错误的处理，图片能力和签名回放各有独立的验收。[OpenCode 原因表](https://github.com/anomalyco/opencode/blob/cd0d037d68f389230c6452f846b3a43635cf2bf9/packages/ai/src/protocols/gemini.ts#L550) · [CLIProxyAPI 包装与裸候选用例](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/sdk/cliproxy/auth/issue7739_completion_flags_test.go#L97) · [Messages 兜底映射](src/proxy/transforms.rs#L7627)

**Codex 的容量错误会随 SSE 信封改变分类。** 上游 HTTP 始终为 200，先发 `response.created`，可选一帧正文，再发 `type=error` 或 `response.failed`。只在 `turn_rate_limit_exceeded` 样本同时给 `type=rate_limit_error`，两个模型容量码只给 code 和中性消息 `busy`。6 种码 × 两种信封 × 有无正文共 24 次 HTTP 生成。另在原生 WS 用两种信封逐码对照 12 轮。CLIProxyAPI 对逐轮和模型临时容量有独立的结构化判断，也有普通错误正文恰含同一字串的负例。[参考分类](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/runtime/executor/codex_executor_terminal.go#L368) · [参考 HTTP/WS 对照](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/runtime/executor/codex_turn_rate_limit_issue7017_test.go#L112) · [Server 原生入口夹具](src/proxy/forwarder/codex_r6_tests.rs#L891)

| 机器码 | 正文前的 `type=error` | 正文前的 `response.failed` | 已有正文时的流式日志 |
| --- | --- | --- | --- |
| `turn_rate_limit_exceeded` | HTTP 429，`tokenswitch_rate_limited`，本地默认 60 秒 | HTTP 200 + 失败事件，日志 429 | 429 |
| `model_at_capacity`、`model_is_at_capacity` | HTTP 200 + 失败事件，日志 502 | 同左 | 502 |
| `usage_limit_reached` | HTTP 429，通用限流码，默认 60 秒 | HTTP 200 + 失败事件，日志 429 | 429 |
| `insufficient_quota` | HTTP 429，原机器码，无重置时间 | 与左列一致 | 429 |
| `server_error`，仅正文提到逐轮容量码 | HTTP 200 + 失败事件，日志 502 | 同左 | 502 |

12 个 WS 轮次均把相应机器码交给了客户端。WS 夹具使用独立的测试消息，检验的是机器码、信封与发送次数。首个生成片段前，同为逐轮限流的两种 HTTP 信封给调用者不同的重试信息。Server 的通用判断查找 `rate_limit`、`usage_limit` 和已知余额码。两个容量码都不匹配。计划按已知结构化码识别临时容量，把上下游明确提供的等待时刻与本地退避区分开。两种信封共用首业务前的处理，已提交后的原始原因与既有正文保留。验收加入明确 Retry-After、无时间、账号窗口已耗尽、已有 `server_is_overloaded` 策略和仅消息含容量字串的负例。分别检查账号及模型作用域。本组模拟没有提供重置时间，也没有测定真实账号的冷却范围。[Server 错误判定](src/proxy/forwarder.rs#L20414) · [凭据与模型范围](src/proxy/providers/codex/mod.rs#L26) · [余额码分支](src/proxy/providers/codex/mod.rs#L124)

**OpenCode Zen 的客户端看见截断，日志仍记完成。** 在合成免费目录中选 `union-alpha` 的 Messages 上游，从 Codex Responses 发起请求。4 种 stop reason 分别跑 SSE 和聚合 JSON。`end_turn` 的客户端和日志均完成。`max_tokens`、`pause_turn` 两处都显示 incomplete。`model_context_window_exceeded` 的客户端为 `response.incomplete` 或 `status=incomplete`，**两次日志均为 completed**。8 次各一次生成，均保留 7 个输入、3 个输出。OpenCode 的 Messages 客户端把上下文耗尽归类为 length。zen-gate 可用来核实收到 stop reason 的位置。它的简化映射同样没有这个值。Server 的通用 Anthropic 转换和计时已识别此值，Zen 的流读取器和聚合判定各有一处独立枚举。[OpenCode 客户端断言](https://github.com/anomalyco/opencode/blob/cd0d037d68f389230c6452f846b3a43635cf2bf9/packages/ai/test/provider/anthropic-messages.test.ts#L1873) · [zen-gate 解码](https://github.com/LAGcomcom/zen-gate/blob/58fa1b7bd98662696ff92777c3c7e4957058b111/internal/lane/stream.go#L424) · [Server 流式标记](src/proxy/opencode_zen/stream.rs#L396) · [聚合标记](src/proxy/forwarder/opencode_zen_support.rs#L919) · [通用截断语义](src/proxy/transforms.rs#L7656)

<a id="enhance-r9-inventory"></a>

### 31.3 逐类取舍

按账号管理器登记顺序核对后，把共用同一类协议的账号放在同一行。每行说明推荐实现的适用范围和 Server 的下一步。账号目录外的入口单列在表末。逐 App 的允许组合及每个参考仓的提交路径沿用[§27.2 的版本表](#enhance-r8-reference-set)和[§27.3 的 App 矩阵](#enhance-r8-provider-matrix-20261129)。

| 账号或入口 | 推荐实现与 Server 当前差异 | 本轮处置与验收入口 |
| --- | --- | --- |
| Antigravity IDE `antigravity_oauth`、Agy CLI `agy_oauth` | Manager 分别观察生成部件、函数调用、签名及结束原因。CLIProxyAPI 对包装在 `response` 中的候选也区分完成和截断。Server 在两次生成间能按原调用 ID 恢复并行工具轮的签名，但判读本轮生成成功与否另走 `GeminiTerminal`。 | 优先修 §31.2 的异常终止。两种身份各验 Gemini 原生和 Claude Messages。既有两轮回放用例保留两次生成、首个调用签名和第二个回执的独立断言。[Manager 流读取](https://github.com/lbjlaq/Antigravity-Manager/blob/148838519e12b2f27aec227a4e789e9bacde2f49/src-tauri/src/proxy/mappers/gemini/streaming.rs) · [Server 候选终态](src/proxy/gemini_semantics.rs) · [回放](src/proxy/antigravity_replay.rs) |
| Claude `claude_oauth`，另有 `claude` API key、`claude_auth` 自定义 bearer | CLIProxyAPI 在 EOF 缺少 `message_stop` 时报告错误并保留先前收到的用量。Server 的原生 OAuth 分类消息块与错误。tokenswitch 的 Fable 5.2 规则针对已配对的无 thinking 工具续轮，工作树已在自定义 Codex → Messages 入口限定模型和历史。 | 保留流中断、已提交后取消、只发一次的用例。把 Messages 的 `model_context_window_exceeded` 用作 Zen 截断的同协议对照。Claude OAuth、count_tokens、API key 的认证各自验收。[CLIProxyAPI 截断用例](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/runtime/executor/claude_executor_stream_truncation_test.go) · [Claude 原生语义](src/proxy/anthropic_semantics.rs) · [Fable 出站断言](src/proxy/forwarder/claude_thinking_history_tests.rs) |
| OpenAI / Codex `codex_oauth`，另有 `codex` API key | CLIProxyAPI 分逐轮容量、账号用量窗口、余额耗尽。codex2api 的翻译器另测分帧用量和截断工具项。Server 已有余额错误、同账号恢复及协商头变化的回归。 | 当前缺口是相同容量码在两种错误信封下的处理。此前所称“连接池”专指 `ResponsesWebSocketPool` 缓存可复用的**上游 Responses WebSocket 会话连接**。在 Codex WS 模式且提供 session ID 时才取键，最终握手头已合并再计算摘要，并带 Provider 和请求作用域。“合并协商头前取键”属于历史快照。[连接的存取](src/proxy/forwarder.rs#L685) · [现行取键顺序](src/proxy/forwarder.rs#L13763) · [同会话复用回归](src/proxy/forwarder/codex_r6_tests.rs#L405) |
| Gemini `gemini` API key、历史账号 `gemini_cli` | 公开 key 走 generate、stream 和 count。CLIProxyAPI 的公开 Gemini 回归要求部分正文后无 finishReason 的 EOF 失败，OpenCode 的消费者为异常候选保留不同原因。Server 的原生同格式 SSE 直接转发字节，v1internal 才装配候选终态检查。 | 公开 key 的 16 组独立回环见 §31.5。给原生生成补语义观测和缺终态处理，保留 count 的独立返回。退役 CLI 只处理历史读取、删除和执行拒绝。两条隐藏 existing-only Google OAuth Profile 按旧配置验收。[参考公开 Gemini 反例](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/runtime/executor/gemini_missing_terminal_upstream_repro_test.go#L22) · [流入口](src/proxy/stream_transforms.rs#L125) · [旧账号合同](docs/provider/gemini-cli.md) |
| GitHub Copilot `github_copilot` | CLIProxyAPI 以账号目录的 `reasoning_effort` 数组或布尔值构造模型能力。OmniRoute 提供端点发现对照，magpie 区分 plan 与 access SKU。Server 已按绑定账号的目录、代次及入口选择 Chat、Responses 或 Messages，发送前还会重验同一描述。 | §31.5 的 8 次原生 Responses 调用显示具体档位和明确工具禁用未参与发送判定。把已声明能力纳入现有描述和发包前检查，沿用当前端点选择、旧目录缺字段行为、GHES 域隔离及撤权回归。[参考账号能力](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/auth/copilot/catalog.go#L295) · [Server 目录](src/clients/oauth/copilot_models.rs#L313) · [发包前复核](src/state.rs#L17487) |
| Cursor `cursor_oauth`、`cursor_apikey` | OmniRoute 合并同一 SDK key 的并发交换，将可在原 h2 连接回答的工具与需要整段历史冷续接的调用分开。Server 的挂起会话和待交付工具 ID 都有所有者与过期时间。SDK key 由 Provider 持有。 | 保留同一工具 ID 跨作用域时拒绝选择、取消后 h2 双向关闭、冷续接失败不消耗未提交调用的回归。两种凭据分别验证续接。[参考执行器](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/executors/cursor.ts) · [会话](src/proxy/cursor/session.rs) · [h2 生命周期](src/proxy/cursor/lifecycle_tests.rs) |
| Grok `grok_oauth` | grok2api 的 Build 只让有意义的生成增量刷新空闲计时。sub2api 在确有 team 和 model 时记录该组合的限流。Server 的 direct xAI 有独立身份、HTTP/WS、媒体和压缩范围，已有未知 429 与不透明推理历史的回归。 | direct 上只在取得同通道的结构化作用域证据后细分冷却。对照为同账号、两个模型、明确作用域与未知作用域两种回执。记录实际发送次数及 Retry-After。Build 的计时和隐藏 Web 的首字节分别量测。[Build 计时](https://github.com/chenyme/grok2api/blob/8535932b0783db2033657f36e2e1a84196c4e151/backend/internal/infra/provider/cli/semantic_streamidle.go) · [team/model 范围](https://github.com/Wei-Shaw/sub2api/blob/ab99d56e9626e6cd731592dae8553c9758a0efa2/backend/internal/service/grok_team_rate_limit.go) · [direct 正式转发](src/proxy/forwarder/grok_r6_tests.rs) |
| Kiro `kiro_oauth`、Amazon Q `amazon_q_oauth` | kiro.rs 为 CLI/IDE 分别设置 origin 与 profileArn，还能从只有 stopReason 的 metadataEvent 辨认限长和内容过滤。Server 已区分拒答、截断、tokenUsage 和按事件累加的 credit，用量估算另有来源。Amazon Q 的模型目录还受区域、凭据代次及分页生命周期约束。 | 既有 CLI/IDE 用例验证协议 origin 与工具业务字段保持独立，Q 的分页沿用同一截止时间。后续用只有 stopReason 的 EventStream、合法 CRC、损坏 CRC 和只含额度的 meteringEvent 回归协议及日志。真实权限按产品与区域验收。[参考元数据](https://github.com/ZyphrZero/kiro.rs/blob/c37fe5afe7ee3adba836abfcee9a97aba5ea54f9/src/kiro/model/events/metadata.rs#L96) · [Server 终止原因](src/proxy/kiro/response.rs#L18) · [两种产品的转发](src/proxy/forwarder/kiro_r7_tests.rs) · [Q 分页目录](src/clients/oauth/amazon_q_runtime.rs) |
| Qoder `qoder_cosy` | qoder2api-hub 把 chat/app 场景用于候选模型选择，也按上游模型返回的不同字段归一缓存命中。Server 已用场景、精确模型、凭据和目录代次约束生成。Global OAuth、CN OAuth 与 Global PAT/job token 共用响应解码。 | §31.5 的 84 组回环确认相同缓存读数会随字段位置和聚合方式丢失。修复 COSY 的用量规范化与跨帧聚合。三通道撤权、参数校验及同场景 reasoning 的现有用例可作对照。[参考场景](https://github.com/shuishuipingan/qoder2api-hub/blob/2b0981c99166d681cdc8c9b38629c8c1b7306634/qoder_catalog.py#L1662) · [参考计量](https://github.com/shuishuipingan/qoder2api-hub/blob/2b0981c99166d681cdc8c9b38629c8c1b7306634/qoder_proxy.py#L3614) · [Server 用量解析](src/proxy/qoder.rs#L1127) · [三通道转发夹具](src/proxy/forwarder/qoder_http_tests.rs) |
| CodeBuddy `codebuddy_oauth`、WorkBuddy `workbuddy_oauth` | Hub 有 desktop、CLI、VSCode 的生成身份。cli2api 的刷新及 Chat 主要走 CLI。workbuddy-switch 补 WorkBuddy 两站原生 OAuth 和用量扫描。codebuddy2openai 的最小聚合按增量拼参数。Server 按产品、站点和凭据代次绑定目录与生成，刷新还校验 HTTP 200 中的业务结果。 | 两产品 × CN/Intl × SSE/JSON 的分名、缺名、冲突均有正式入口断言。累积参数目前仅有通用夹具，继续严格校验完整 JSON。若获得明确产品、站点、生成身份的快照样本，先对同一工具同时跑增量正例、累积正例、损坏负例。[参考通用夹具](https://github.com/caigee-cmd/cli2api/blob/6ed548cbd182feaec892a9a1628e30ccd1cebc8a/internal/gateway/toolargs_stream_test.go#L36) · [Server 双产品转发](src/proxy/forwarder/buddy_codex_tests.rs#L468) · [刷新和用量扫描](src/clients/oauth/codebuddy.rs) |
| Trae `trae_solo`、`trae_raw_chat`、`trae_raw_chat_intl` | trae2api-hub 区分 SOLO 工具与 raw 通道，其非流式收集器在有正文、无 finish 时可补 stop。cli2api 给出 CN 目录的版本依据。Server 要求唯一的合法终态，CN 的准备结果受目录变更约束，Intl raw 校验显式模型。 | 保留缺 done、重复 done、结束后新业务数据三个负例。CN 两通道回归撤权后零发送，Intl 独立测显式模型及实际出站参数。记录首个正文与终态的时间差。[Hub 聚合](https://github.com/shuishuipingan/trae2api-hub/blob/f7b75787680c7aded6b277aee05ddfc7fbac4ba8/trae_client.py#L904) · [三通道合同](docs/provider/trae-solo.md) · [目录失效用例](src/proxy/forwarder/trae_r7_tests.rs) |
| Ollama Cloud `ollama_cloud` | 官方 daemon 将工具和结束原因转换为 Chat 分片。Server 的 Claude、Codex 两个云 Profile 以 Provider key 发送 Chat。一个受控上游可复用到 Messages、Responses 和原生 Chat，观察协议翻译造成的差别。 | 用 §31.2 的结束原因矩阵验收。保留同索引不同调用、长度截断、合法尾部用量及取消。直接 Cloud key 能否使用原生 Responses 仍需对应端点证据。[官方 Chat 编码](https://github.com/ollama/ollama/blob/b68b112bd8868d6278250d7d4bdfafa5cbf035c8/openai/openai.go#L308) · [Server 的 Chat 终态](src/proxy/ollama.rs) · [实际转发](src/proxy/forwarder/ollama_r5_tests.rs) |
| Kimi Code `kimi_code`，另有静态 Kimi Coding | CLIProxyAPI 提供 Kimi 执行器和首选 choice 已有 finish 时有无 DONE 的对照。tokenswitch 补充订阅额度与地域，magpie 补充工具 schema。Server 的 OAuth 账号按 App 使用 Messages 或 Chat，静态套餐单独使用 Provider key。 | 当前三个 Chat 数据面入口的单帧、正序及逆序均记 8 / 2 / 3 / 11，保留为回归。K3 仅 choice 上报的计量仍需订阅站点及同模型样本。静态套餐额度与推理 token 分别验收。[Server K3 用例](src/proxy/forwarder/kimi_r7_tests.rs#L524) · [参考终态测试](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/runtime/executor/kimi_executor_stream_test.go#L537) · [App 与端点](docs/provider/kimi-code.md#L40) · [当前读数](#enhance-r9-recheck) |
| DeepSeek `deepseek_account`、`deepseek_api` | OmniRoute 有独立的 Web 分片解码器。Server 的 Web 账号仅导入，会话跟随凭据和 Share。另有 Provider key 的 Messages/Chat Profile。 | 复用、失效、401 后固定身份重建和流中断分别验收。API key 的生成与连接可用性由对应 Profile 单独测试。[Web 解码](src/proxy/deepseek.rs) · [会话失效](src/proxy/deepseek_runtime.rs) · [静态 Profile 控制](src/proxy/provider_ops/static_r5_tests.rs) |
| Bedrock `aws_bedrock`、NVIDIA `nvidia`，另有 OpenRouter `openrouter` | OmniRoute 的 Bedrock 使用 bearer，Server 同时有 SigV4，需保留 session token、Converse/ConverseStream 的分帧及取消。NVIDIA 两个 Profile 使用 Chat。OpenRouter 的 Claude、Codex、Gemini 分别固定 Messages、Responses、Chat。 | §31.2 的 OpenRouter 结果限定到 `gemini.openrouter`。其余两个 Profile 用各自的错误信封做对照。NVIDIA 使用同形状夹具前先验证实际 Driver。Bedrock 留在自身的 EventStream 合同。[驱动绑定](assets/contract/provider-registry.json) · [Bedrock 流取消](src/proxy/forwarder/bedrock_r5_tests.rs) · [静态转发入口](src/proxy/forwarder/r5_timing_tests.rs#L129) |
| OpenCode Zen `opencode_zen`、静态套餐和隐藏 Web | zen-gate 按免费目录选择通道，在 Messages `message_delta` 读取结束原因。Server 有自己的目录、模型选路、用量日志。10 个静态套餐产品/地域组合各有 Claude 和 Codex 两个 Profile。隐藏 Web 的 Grok、Perplexity 两类各有两个 Profile。OmniRoute 能在读取中发布增量，Server 先读全并验证。 | Zen 见 §31.2。静态套餐按 manifest 的实际 origin 回归推理 key 与额度凭据的分工，覆盖 Kimi、智谱 CN/Global、百炼 CN/Global、MiniMax CN/Global、火山、小米默认站/SGP。隐藏 Web 真增量是独立性能项，先用上游发首段后暂停的夹具量测首内容、替换快照、取消和终态。[Zen 选路](src/proxy/opencode_zen/catalog.rs) · [套餐清单](assets/contract/coding-plan-registry-manifest.json) · [Web 读取与编码](src/proxy/web_session.rs#L434) |

<a id="enhance-r9-order"></a>

### 31.4 实施顺序与验收

| 顺序 | 优先级与影响 | 建议改动 | 可以关闭该项的条件 |
| --- | --- | --- | --- |
| 1 | P1 · Ollama Cloud、OpenRouter 的 Chat 错误会显示为完成 | 在流式、聚合和原生 Chat 日志共用的结束原因判断中识别 `error`、`network_error`。 | 在已测的四个入口分别注入首段前、客户端读到正文后的错误。JSON 和 SSE 的转换结果都能表达失败。后者保留正文、只发布一次失败终态，账本保留已报用量，每次只生成一次。另测 stop、length、content_filter 及未知值。 |
| 2 | P1 · Qoder 三种凭据的缓存读取会记入普通输入 | 在 COSY 解码处认可有依据的缓存字段，聚合时按已报告字段合并明细。流式账本用 Chat 的含缓存输入口径计算新输入。 | 用 §31.5 的 7 种输入覆盖三条凭据通道。标准位和三个别名均得总输入 8、新输入 6、缓存读 2、输出 3、总量 11。分帧与单帧、SSE 与 JSON 一致。显式零和缺报可区分，冲突、越界及重复帧有确定结果。另补原生 Chat 与 Claude、Gemini SSE。 |
| 3 | P1 · Antigravity IDE、Agy CLI 会接受已出错的候选 | 在两条 v1internal 通道共用的终态检查中先识别异常原因，再按客户端协议发送终态。 | IDE/CLI × Gemini/Messages × SSE/聚合均测有无前文。对已读到正文的场景用同步点放行异常末帧，只发布一个协议失败终态，保留用量，零重放。STOP、MAX_TOKENS、正常过滤和合法仅工具输出分别作对照。 |
| 4 | P1 · 公开 Gemini key 的缺终态 EOF 会记为完成 | 将候选原因分类用于原生 generate/stream 的结果观测，单独处理正文后流中断。原生客户端能读取上游给出的具体原因。 | §31.5 的八种输入分别走公开端点。正常 STOP、长度截断与过滤可区分，已知生成错误和缺终态可诊断。另测多候选仍有一项未结束、仅 promptFeedback 的合法拒答，以及 countTokens 成功。首段后中断保留已交付内容与用量，只有一次上游请求。 |
| 5 | P1 · Codex 同一容量错误给出不同的重试信息 | 让 `error` 和 `response.failed` 共用结构化错误分类，同时区分逐轮、模型容量、账号窗口和余额。 | HTTP/SSE 与 WS 都核对机器码、明确的 Retry-After 或窗口重置时刻。记录缺时间时的本地退避来源。已发正文后只结束当前轮。补测账号余额与超量、普通错误消息含容量字符串、已有过载策略，每例核对作用域和发送次数。 |
| 6 | P2 · Copilot 发出目录明确不支持的请求 | 扩展现有账号模型描述，保存具体推理档位和显式禁用。根据当前选定端点的实际出站请求校验工具和推理要求，目录变化沿用发包前的重新核验。 | 在 Responses、Messages、Chat 各自公布其支持的组合。`["low"]` 收到显式 high、禁用工具却要求工具时，本地返回可识别的能力错误，生成零次。已允许的请求原样生成一次。旧目录缺字段、显式 false、合法无请求档位及发包前目录收窄分别验证。 |
| 7 | P2 · Zen 客户端与日志对上下文截断的判断不同 | 在 Messages 流解析和 JSON 聚合复用已有的 Anthropic 截断分类。 | 同一免费目录模型报 `model_context_window_exceeded` 时，Responses SSE、JSON、日志与计时均为 incomplete，用量只计一次。保留 end_turn、max_tokens 与 pause_turn 的不同语义。 |

第 3 项的原因分类可以供第 4 项复用，两个上游的终态验证及客户端输出要分别验收。第 2 项先在 Qoder 收敛字段和计量口径，再用 Kimi、Anthropic 缓存和 Gemini 思考 token 的既有对照检查公共计量代码。第 5、6 项分别在原有 Codex 错误处理、Copilot 目录及发送边界内完成。每项都把最小反例固化在本仓，核对客户端输出、日志和模拟上游收到的生成次数。[现有转发用例](src/proxy/forwarder/r5_timing_tests.rs) · [分账号验收入口](#enhance-r9-inventory)

**有条件再研究的能力。** Buddy 的累积工具参数需要产品、站点及生成身份一致的样本。Kimi choice-only 计量需要订阅站点同模型的单报样本。Grok 的 team/model 冷却范围和直接 Ollama Cloud key 的原生 Responses 各需对应通道的回执。隐藏 Web 的真增量先用上游发首段后暂停的本地夹具量测首内容、快照替换、断线及取消。目录、客户端解码和真实账号生成分别留证。[条件研究](#enhance-current-buddy-kimi) · [各类型的适用范围](#enhance-r9-inventory)

<a id="enhance-r9-recheck"></a>

### 31.5 当前工作树的复测与新增差距

在 §31.1 标识的当前源码副本上，只给测试上游加入可控目录、响应和计数器，使用本地临时端口走 Server 的实际转发入口。重新运行首轮的 193 个组合，又独立运行公开 Gemini key 16 个、Qoder 84 个、Copilot 8 个。合计 **301 个组合，289 次 HTTP 生成、12 次 WS 生成**，每个组合各一次。表中的生成次数只统计发往推理端点的请求。另在工作树测试二进制复跑 32 个现有定向用例，32 个通过。两项仓内审计 `audit-provider-coverage.mjs --check` 和 `audit-provider-conformance-evidence.mjs --check` 均通过。操作证据索引仍是 233 个本地夹具记录、9 条历史记录、0 条真实操作回执。下列诊断组合只存在于研究副本，输入与预期列在文中，实施时可据此补入本仓。厂商实际发生频率仍需对应账号回执。[入口与既有夹具](src/proxy/forwarder/r5_timing_tests.rs) · [操作证据](assets/contract/provider-conformance-evidence.json)

**Kimi 分帧计量移出待修清单。** 复用 §31.2 的 A（输入 8、缓存命中 2）与 B（输出 3、明报 total 11）。合在一帧、A→B、B→A 经 Responses、Gemini、原生 Chat 的 9 次生成，账本均为 **8 / 2 / 3 / 11**。两个转换入口的最后一帧也给出完整数值，原生 Chat 仍按上游次序交付各片。当前代码先合并上游明报的计数，再在需要时推算 total，Kimi → Gemini 会等候剩余用量帧。32 个定向用例中包含 K3 常规转发用例，其 10 种输入 × 3 个入口另检查重复、冲突、显式零、缺报和每次的发送数。这些分帧用例都以 `[DONE]` 结束。无 finish 的 EOF、正常 finish 后的 EOF、客户端先取消分别作为边界回归。[账本取值](src/domain/usage/store.rs#L1730) · [跨帧合并](src/proxy/streaming.rs#L1226) · [Gemini 终态策略](src/proxy/stream_transforms.rs#L203) · [K3 转发断言](src/proxy/forwarder/kimi_r7_tests.rs#L524)

**Qoder 的缓存字段在进入账本前就可能丢失。** 推荐的 qoder2api-hub 为三种模型方言提供了输入样本。用其提交态的 `normalize_usage_for_client` 读取下列四种位置，值为 2 时均可取得标准缓存读数。Server 的 `canonical_qoder_usage` 只复制两个 details 对象，聚合器的 `merge_qoder_usage` 从末次传入的对象重建明细。流式入口另外使用默认计量累加器。[Hub 的字段处理](https://github.com/shuishuipingan/qoder2api-hub/blob/2b0981c99166d681cdc8c9b38629c8c1b7306634/qoder_proxy.py#L3614) · [Hub 的逐模型对照](https://github.com/shuishuipingan/qoder2api-hub/blob/2b0981c99166d681cdc8c9b38629c8c1b7306634/tests/_test_usage_frame_order.py#L163) · [Server 的解析与聚合](src/proxy/qoder.rs#L1127) · [流式账本入口](src/proxy/forwarder.rs#L25141)

固定总输入 8、输出 3、总量 11。对 Global OAuth、CN OAuth、Global PAT/job token 分别运行 Responses SSE、Responses JSON、Messages JSON、Gemini JSON。下列各行在三条凭据通道的观察一致。

| COSY 上游报告的位置 | 下游看到的缓存读数 | Server 日志的新输入 / 缓存读 |
| --- | --- | --- |
| 终帧 `prompt_tokens_details.cached_tokens=2` | 四个入口均为 2 | 6 / 2 |
| 终帧 `cached_tokens=2` 或 `prompt_cache_hit_tokens=2`，分别发送 | Responses 与 Gemini 为 0，Messages 省略 | 8 / 未知 |
| 终帧 `completion_tokens_details.cached_tokens=2`，同时报 `reasoning_tokens=1` | 输入缓存同上。Responses 仍有输出 details，Gemini 仍有 1 个思考 token | 8 / 未知 |
| 首帧报输入 8 及标准缓存 2，终帧重复输入 8 并报输出和总量，省略 details | Responses SSE 为 2，其余三个 JSON 入口为 0 或省略 | SSE 为 **8 / 2**，JSON 为 **8 / 未知** |
| 标准位显式为 0、完全没有缓存字段，分别发送 | Responses 和 Gemini 两例均显示 0，Messages 分别为 0 和省略 | 分别为 8 / 0、8 / 未知 |

三种别名各有 12 次对照，36 次都使 2 个缓存 token 落入普通输入。分帧时，SSE 客户端读到了缓存 2，账本却同时记录总输入 8、新输入 8、缓存读 2。应在 Qoder 统一这两处读数，保留显式零与推理明细。建议标准位优先，对互相冲突的别名单独断言，并验证同一快照重复到达只结算一次。[COSY 转发夹具](src/proxy/forwarder/qoder_http_tests.rs#L311) · [聚合明细](src/proxy/qoder.rs#L1163) · [输入计量口径](src/proxy/streaming.rs#L1226)

**Copilot 的端点选择已生效，单项能力仍会丢失。** 各组使用独立测试状态，固定公开站点、模型名和目录声明的 `/responses` 端点。依次改变 `capabilities.supports.reasoning_effort` 或 `capabilities.supports.tool_calls`，由回环上游记录实际收到的请求。8 个组合均返回 200，各生成一次。下表中的 200 由模拟上游返回，真实订阅的接受性单独验收。[正式目录解析](src/clients/oauth/copilot_models.rs#L313) · [按账号绑定的推理计划](src/state.rs#L17453) · [原生入口夹具](src/proxy/forwarder/copilot_native_tests.rs#L37)

| 目录与请求 | 当前出站结果 |
| --- | --- |
| `reasoning_effort=["low"]`，分别请求 low、high 或不请求档位 | 分别发送 low、high 或省略。三次读到的 `supports_reasoning` 均为未知 |
| `["high"]`、`false`、缺字段，均请求 high | 三次都发送 high，上述三种声明投影为同一个未知值 |
| `tool_calls=false`、`tool_calls=true`，均声明一个工具 | 描述保留了 false / true，两次都向上游发出一个工具 |

CLIProxyAPI 的账号目录能表达具体档位及默认值，且按端点计算可用集合。Server 现有发包前检查比较模型描述。如果目录唯一变化是 `["high"]` 收窄到 `["low"]`，按两个解析结果的字段，当前描述无法表达该变化。发包前实时替换目录属于后续验收用例。建议把显式限制纳入已有比较，并给要求被禁用能力的请求返回字段级错误。对缺字段的旧目录保持现有兼容行为。OpenCode 的 `packages/server` 则提供了客户端错误合同的参照，其 generate handler 保留模型能力、非法字段、上游状态和可选重试时间。Zen 免费模型的数据面另参照 zen-gate。[CLIProxyAPI 账号档位](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/auth/copilot/catalog.go#L295) · [参考出站测试](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/runtime/executor/copilot_executor_test.go#L391) · [Server 描述重验](src/state.rs#L17487) · [OpenCode Server 错误合同](https://github.com/anomalyco/opencode/blob/cd0d037d68f389230c6452f846b3a43635cf2bf9/packages/server/src/handlers/generate.ts#L96)

**公开 Gemini key 需要独立于 Antigravity 验收。** 将 `gemini.google_api_key` 绑定到公开格式的 generateContent / streamGenerateContent 测试端点。单个候选包含正文和 7 / 3 / 10 的用量，并分别给出 STOP、MAX_TOKENS、SAFETY、MALFORMED_FUNCTION_CALL、TOO_MANY_TOOL_CALLS、MISSING_THOUGHT_SIGNATURE、NO_IMAGE 或省略 finishReason。每种各跑一次 JSON 与 SSE。16 次 HTTP 均为 200，客户端能读到上游提供的原值。8 个 SSE 日志**全部为 completed**，包括仅有正文、随后正常 EOF 的输入。JSON 日志记 HTTP 200，通用非流式路径没有 stream_status。本组候选与终态在同一上游数据块，未测公开端点的跨块提交时机。[同格式透传](src/proxy/stream_transforms.rs#L255) · [CLIProxyAPI 公开端点 EOF 对照](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/runtime/executor/gemini_missing_terminal_upstream_repro_test.go#L22) · [OpenCode 的候选原因](https://github.com/anomalyco/opencode/blob/cd0d037d68f389230c6452f846b3a43635cf2bf9/packages/ai/src/protocols/gemini.ts#L550)

**首轮其余四项仍可复现。** 共享 Chat 的 40 组中，两个错误值的 16 个组合仍在转换入口给出成功终态或在原生 Chat 流日志记为 completed。Antigravity/Agy 的 100 组含 20 个客户端读到正文才放行末帧的同步用例，其中三种异常原因的 12 个同步用例均记 completed。Codex 的 24 次 HTTP 与 12 次 WS 确认逐轮限流在首正文前随信封给出 HTTP 429 或 HTTP 200 加失败事件。模型临时容量仍记 502。Zen 的 8 次生成中，上下文耗尽的两次客户端均报 incomplete、日志均记 completed。原始信封、正常对照和逐项输出见 §31.2。[首轮输入及输出矩阵](#enhance-r9-findings) · [当前修复顺序](#enhance-r9-order)

<a id="enhance-r9-implementation"></a>

## 32. R9 逐类实施与整体复核（2026-11-29）

§31.5 记录修复前可重放的输入。以下验收从各自正式的转发入口进入，使用本地模拟上游，分别观察协议输出、用量和实际生成次数。23 类账号及额外的 Provider key、Zen、静态套餐和隐藏 Web 的逐项参考来源见 §31.3。第 32 节按 §31.4 的七项排期记录代码改动。[逐类源码与取舍](#enhance-r9-inventory) · [修复前回环](#enhance-r9-recheck)

| 入口 | 实施决定 | 本仓验收 |
| --- | --- | --- |
| Ollama Cloud 的 Responses、Messages、原生 Chat，OpenRouter 的 Gemini | 在 Chat choice 上识别 `error`、`network_error`。首段仍由网关持有时可以返回 HTTP 502。客户端已读正文后保留原 HTTP 状态和前文。Responses 发布一次 failed，Messages 发布 error，Gemini 发 Google RPC 错误，原生 Chat 保留 finish_reason。用量可在结束原因和 DONE 之间到达。 | 每种错误分别在首段及客户端读到正文后触发，并与 stop、length、content_filter 和陌生原因对照。每次生成一次。 [转发与读取屏障](src/proxy/forwarder/ollama_r5_tests.rs) |
| Qoder Global OAuth、CN OAuth、Global PAT | COSY 将标准输入明细、顶层 cached_tokens、prompt_cache_hit_tokens、输出明细 cached_tokens 依次归一到输入缓存读数。标准位的显式零优先。按字段合并稀疏明细，保留 reasoning_tokens。缓存超过已报输入时报协议错误。 | 同一 8 输入、2 缓存、3 输出的样本走四种客户端协议 × 两种交付方式 × 三种凭据。入账 6 新输入、2 缓存读、3 输出、11 总量。另测缺报、显式零、冲突字段、重复帧和越界。 [COSY 解码](src/proxy/qoder.rs) · [端到端断言](src/proxy/forwarder/qoder_http_tests.rs) |
| Antigravity IDE、Agy CLI | v1internal 共用终态检查新增 TOO_MANY_TOOL_CALLS、MISSING_THOUGHT_SIGNATURE、NO_IMAGE。已交付过正文也要报告异常。首段或聚合时已观测的用量随错误写入账本。 | 两种身份、Gemini/Messages、SSE/聚合、有无前文分别检查。读取屏障验收已交付正文、唯一失败末帧、7/3/10 用量及一次上游生成。STOP、MAX_TOKENS、过滤、仅工具输出单独验证。 [候选分类](src/proxy/gemini_semantics.rs) · [两条身份的正式入口](src/proxy/forwarder/antigravity_native_tests.rs) |
| 公开 Gemini API key | 原生生成按候选 index 汇总到 EOF。保留原生 finishReason，区分正常、MAX_TOKENS、合法拒答、已知生成错误及缺少终态。countTokens 按独立动作处理。 | JSON 和 SSE 分别测八个基线输入。另测未结束的第二候选、仅 promptFeedback、countTokens，以及上游等待读到前文后才发送结尾。 [终态观测](src/proxy/terminal_detector.rs) · [公开端点回环](src/proxy/forwarder/r5_timing_tests.rs) |
| Codex HTTP/SSE 与原生 Responses WebSocket | 以结构化码区分逐轮限流、模型容量、账号窗口和余额耗尽。逐轮限流只结束本轮，单模型容量在指定 Share/模型上计冷却，账号窗口按重置时间处理。余额错误保留原码。期限可取自上游窗口、Retry-After 或本地默认。 | 两种错误信封各测首正文前及已有正文，检查机器码、等待时间、账号状态及生成次数。WebSocket 逐轮检查实际发包和错误帧。既有过载策略及普通错误消息作对照。 [Codex 分类](src/proxy/providers/codex/mod.rs) · [HTTP/WS 回环](src/proxy/forwarder/codex_r6_tests.rs) |
| GitHub Copilot | 账号目录保存离散的 reasoning_effort 档位，旧目录的缺字段维持兼容。按实际选定端点的最终请求检查工具、推理和具体档位。有效描述参与发送前的目录复核和常驻内存计费。 | 三个端点分别覆盖 low、越档 high、显式禁用、缺字段、禁用工具和允许工具。不兼容请求返回字段级错误，推理端点接收零次。目录收窄单独检查。 [目录解析](src/clients/oauth/copilot_models.rs) · [正式发送测试](src/proxy/forwarder/copilot_native_tests.rs) · [目录重验](src/state/copilot_inference_tests.rs) |
| OpenCode Zen 免费模型的 Messages 上游 | 流读取与 JSON 聚合共用 Anthropic 的截断原因分类。model_context_window_exceeded 与 max_tokens 在 Responses 中带长度原因。pause_turn 保留空的 incomplete_details。 | 同一免费模型分别返回四种 stop_reason，对照 SSE、JSON、日志、计时、输入 7、输出 3 及一次生成。 [Zen 流读取](src/proxy/opencode_zen/stream.rs) · [验收夹具](src/proxy/forwarder/opencode_zen_tests.rs) |

**其余订阅与条件项。** Claude、Cursor、Grok direct、Kiro/Amazon Q、Trae 各站点、CodeBuddy/WorkBuddy 双产品、Kimi、DeepSeek 以及附属静态 Profile 沿用 §31.3 的入口与既有回归。Kimi 的顶层用量乱序在本轮基线即已通过。Buddy 累积工具参数、Kimi choice-only 计量、Grok 团队与模型冷却范围、直接 Ollama Cloud key 的原生 Responses 均待同产品、站点和模型的真实样本。隐藏 Grok/Perplexity Web 的本地研究用读取屏障检查首段暂存、最终快照替换、缺终态及取消，保留现有严格缓冲行为。[条件清单](#enhance-r9-order) · [Web 读取与取消夹具](src/proxy/forwarder/web_r7_tests.rs)

Codex 文中的连接复用指上游 `ResponsesWebSocketPool` 缓存已握手的 Responses WebSocket。普通 HTTP 转发走 HTTP 客户端。该 WS 路径已经先合并协商头再生成复用键，继续使用已有回归。[Codex 逐类比较](#enhance-r9-inventory)

<a id="enhance-subscriptions-20261129"></a>

## 33. 全订阅账号与推荐反代的差异及增强计划（2026-11-29，仅规划）

优先修复两处会改变客户端决策的行为。Gemini 把三种无正文的合法过滤结果记成网关故障，Codex 在一个账号窗口同时给出两种重置时间时会提前允许重试。随后处理 Copilot 已声明的请求限制。Buddy 的缓存计量有可复现的字段差异，启用别名仍需确定对应订阅模型的计量口径。

### 33.1 对照范围与基线

- **Server 快照。** 基于 `main@b2f683812702` 及研究开始时的工作树，`git diff -- src | git hash-object --stdin` 为 `cc172e5989bb41b6739fe483078a5d458142182a`。第 31 节记录 R9 修复前的反例，第 32 节记录同一工作树随后的实现。本节的诊断在该源码的临时副本上执行。[R9 实施](#enhance-r9-implementation) · [协议证据](PROTOCOL_EVIDENCE.md)
- **覆盖分母。** 账号管理器列出 23 类，含 16 类原生 OAuth、1 类仅导入的 DeepSeek、5 类 Provider 持有静态凭据的兼容账号和已退役的 Gemini CLI。产品要求有 29 个 ProviderType、61 个 App 组合（Claude 26、Codex 20、Gemini 15），Registry 有 93 个 Profile、29 个 Driver。9 个隐藏 Profile 包含 Claude/Gemini 的 2 个旧 Google OAuth、Grok/Perplexity Web 的 4 个入口、三种 App 各 1 个旧配置兼容入口。账号清单之外还逐项核对 `claude`、`claude_auth`、`codex`、`gemini`、`openrouter`、`opencode_zen`。[账号枚举及归属](src/domain/accounts/managers.rs#L1037) · [产品要求](assets/contract/server-provider-requirements.json) · [Registry](assets/contract/provider-registry.json)
- **参考仓。** 逐目录核对 Antigravity、Claude、Codex、Cursor、Grok、Kiro、Qoder、CodeBuddy、Trae、OpenCode 的 AGENTS.md，以及 Ollama 目录下的官方源码。Gemini、Copilot、Kimi、Amazon Q、DeepSeek 按实际协议补选资料。§27.2 的 18 个仓仍在表列提交，本轮另查 `9router@eb712ca821f0`，去重共 **19 个**。引用均以本地提交对象为准。CodeBuddy 指引列出的补充插件 `workbuddy-cliproxy` 在此工作区没有检出，CLI 身份、最小直连、原生登录及额度分别查了现有四个推荐仓。[本地路径与版本](#enhance-r8-reference-set) · [补查的 9router](https://github.com/decolua/9router/blob/eb712ca821f0ba6bc41043fbd14494c5af5daba5/open-sse/providers/registry/ollama.js)
- **静态套餐逐文件核对。** 将本仓基线登记的每个文件与两个参考仓当前提交的 blob 比较 SHA-256。OmniRoute 的 14 份全部一致，9router 的 6 份有 5 份一致。唯一变化是 `ollama.js` 新增 `webFetch` 与 `/api/web_fetch`，原有 Chat 路由、认证和模型列表保持相同。20 个套餐 Profile 继续按各自地域、推理与额度端点验收。[固定来源清单](assets/contract/coding-plan-source-baseline.json) · [9router 改动](https://github.com/decolua/9router/compare/90b52e06ffd666b7929554211474d01588f6b1f8...eb712ca821f0ba6bc41043fbd14494c5af5daba5)
- **验证范围。** 5 个临时诊断用例通过实际转发入口完成 **209 组**独立操作，201 次 HTTP 生成、8 次 WS 生成。另复跑本仓 26 个定向用例，覆盖四个 Chat 入口、正文交付后的错误、Qoder 的 168 组回环、公开 key 的 `countTokens` 返回 `totalTokens=7`，以及 §33.3 的其他通道。Hub 自带的 7 个缓存别名断言通过。覆盖审计和操作证据审计通过，仓内登记 233 条夹具、9 条历史证据、0 条真实操作回执。各表的 HTTP 200 来自回环上游。[公开 key 夹具](src/proxy/forwarder/r5_timing_tests.rs#L933) · [Chat 四入口](src/proxy/forwarder/ollama_r5_tests.rs#L1279) · [操作证据](assets/contract/provider-conformance-evidence.json)

<a id="enhance-subscriptions-20261129-findings"></a>

### 33.2 可复现的差异

**Gemini、Antigravity IDE、Agy CLI 会把部分无正文的过滤结果记为 502。** OpenCode 用空 parts 测试 `LANGUAGE`、`IMAGE_PROHIBITED_CONTENT`、`IMAGE_RECITATION`，保留原始原因并分类为 content-filter。Server 的 Gemini → Messages 映射已把这三项列作拒答，前面的候选终态检查却只将另外六种原因识别为拒答。没有正文时，候选可以同时满足“有 finishReason”和“未就绪”。[参考客户端的空内容测试](https://github.com/anomalyco/opencode/blob/cd0d037d68f389230c6452f846b3a43635cf2bf9/packages/ai/test/provider/gemini.test.ts#L1852) · [Server 候选检查](src/proxy/gemini_semantics.rs#L120) · [Messages 映射](src/proxy/transforms.rs#L7653)

使用同一个候选 index，固定用量 7 输入、3 输出。对照三种原因和 `SAFETY`，分别给正文或省略正文。公开 Gemini 原生、IDE 的 Gemini 与 Messages、Agy 的 Gemini 与 Messages 共五条路径，各跑 SSE 和 JSON，共 **80 次**。公开 JSON/SSE 的终态和可选正文在同一候选内。v1internal 使用包裹在 `response` 中的候选，含正文时先发正文帧。

| 输入 | 实际结果 |
| --- | --- |
| 三种过滤原因，均无正文，30 次 | IDE/Agy 的 24 次均为 HTTP 502。公开 key 的 3 次 JSON 为 HTTP 502，3 次 SSE 交付原始 finishReason 后又出现 `UNAVAILABLE`，HTTP 200、日志 502。30 次均保留总量 10。 |
| 同三种过滤原因，均有正文，30 次 | 全部 HTTP 200。Gemini 保留原始原因，Claude Messages 给出 `refusal`。 |
| `SAFETY` 对照，有无正文各 10 次 | 全部 HTTP 200，日志状态码 200，各生成一次。 |

**Codex 账号窗口可能提前 299 秒解禁。** CLIProxyAPI 专门测试了“绝对重置时刻在五分钟后，相对秒数为 1”。参考实现先取有效且在未来的 `resets_at`，过期后回退到相对值。Server 的 `window_reset_from_value` 先返回正的 `resets_in_seconds`。在本地模拟上游注入 `usage_limit_reached`，每行分别经 HTTP/SSE 和原生 WS 注入 `error`、`response.failed` 两种信封，共 **16 次**。HTTP 侧在首个业务片段前读取转发入口返回的错误状态、等待秒数和账号存储，WS 侧读取客户端收到的实际错误帧。[参考优先级断言](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/runtime/executor/codex_executor_retry_test.go#L116) · [Server 时间选择](src/proxy/providers/codex/mod.rs#L615) · [HTTP/WS 夹具](src/proxy/forwarder/codex_r6_tests.rs#L1113)

| 错误携带的时间字段，T 为上游回包时刻 | HTTP 429 的等待秒数 / 本地账号剩余冷却 | WS 错误帧的 retry_after |
| --- | --- | --- |
| 仅 `resets_at=T+300s` | 300 / 300 | 300 |
| 仅 `resets_in_seconds=77` | 77 / 77 | 77 |
| `resets_at=T+300s`，`resets_in_seconds=1` | **1 / 1** | **1** |
| `resets_at=T−30s`，`resets_in_seconds=77` | 77 / 77 | 77 |

**GitHub Copilot 会发送目录已明确排除的请求。** Server 的目录描述保存 `supports_vision` 和总输出上限，发送前检查工具和推理要求。CLIProxyAPI 对账号目录分别建模文本/图像和非流式输出限制，Messages 请求的显式预算超限时在发包前返回 400。视觉一项以账号目录声明及 Server 实际发送为证。参考项目的模态投影只证明其建模方式。[参考目录](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/auth/copilot/catalog.go#L268) · [参考 Messages 上限](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/runtime/executor/copilot_executor_test.go#L347) · [Server 目录](src/clients/oauth/copilot_models.rs#L317) · [最终请求校验](src/state.rs#L2061)

- **图像，12 次。** 模拟账号一次只公布一个端点。Chat 的 `image_url`、Responses 的 `input_image`、Messages 的 `image` 分别带同一段一像素 PNG。三个端点在 `vision=false` 时都收到完整图像并各生成一次。其余九次是显式 true 带图、缺字段带图和 false 纯文本，均各生成一次。
- **Messages 预算，5 次。** 目录给出 `max_output_tokens=32`、`max_non_streaming_output_tokens=8`。非流式预算 7、8、**9** 均原样发给上游。流式预算 9 和缺专属上限的非流式预算 9 也均成功发送。检查的是实际出站 `stream` 值与 `max_tokens`，每组生成一次。

**CodeBuddy 与 WorkBuddy 对 Hub 合成样本中一个字段的归属不同。** 推荐 Hub 的模型兼容测试把 `completion_tokens_details.cached_tokens` 作为输入缓存命中的备用位置。Server 的 Buddy 解码从顶层及两种输入 details 取数，输出详情中的这个值不会增加输入缓存。Qoder 对同名字段有单独的协议依据。第 34.4 节结合官方 CLI 和历史回执给出本项取舍。[Hub 字段优先级](https://github.com/niyouqianma/workbuddy2api-hub/blob/6cca3752ecddc7acd3eb5563b80e3da8f39a5386/wb_proxy.py#L1928) · [Hub 七个对照](https://github.com/niyouqianma/workbuddy2api-hub/blob/6cca3752ecddc7acd3eb5563b80e3da8f39a5386/tests/_test_usage_cache_aliases.py) · [Server Buddy 归一化](src/proxy/codebuddy.rs#L1373) · [实际回执与账本](#enhance-subscriptions-buddy-usage)

两种产品 × CN/Intl × Messages/Responses/Gemini × SSE/JSON，每种用量写法各 24 次，共 **96 次**。固定总输入 8、输出 3、总量 11，另带 `reasoning_tokens=1`。每次都只生成一次。真实套餐是否采用该别名，仍需按产品、站点、模型核对。

| 同一 Chat 上游的用量写法 | 三类客户端读到的输入缓存 | Server 账本的新输入 / 缓存读 |
| --- | --- | --- |
| `prompt_tokens_details.cached_tokens=2` | 均为 2 | 6 / 2 |
| 仅 `completion_tokens_details.cached_tokens=2` | Messages 缺字段，Responses 与 Gemini 为 0 | **8 / 未知** |
| 标准位显式为 0 | 均为 0 | 8 / 0 |
| 无缓存字段 | Messages 缺字段，Responses 与 Gemini 为 0 | 8 / 未知 |

<a id="enhance-subscriptions-20261129-coverage"></a>

### 33.3 全部账号的对照结果

表中 App 使用产品名。§27.3 列出了每个账号允许的 App，§27.2 给出了各推荐仓的提交与文件。[App 矩阵](#enhance-r8-provider-matrix-20261129) · [推荐仓版本](#enhance-r8-reference-set)

| 账号、凭据与通道 | 参考实现与 Server 实际行为 | 下一步及关闭条件 |
| --- | --- | --- |
| Claude OAuth `claude_oauth`，另含 `claude` API key、`claude_auth` bearer | CLIProxyAPI 在完整 `message_stop` 后关闭上游读取，缺该帧则报告截断。Server 的原生 Messages 检查内容块、`message_delta` 和终态。复跑时，上游延迟 HTTP EOF，客户端已完成、上游 body 已释放。 | 后续改公共流读取时保留“缺 stop”和“已有 stop、对端未关”这对回归。原生 OAuth、静态认证、count_tokens 分开验收。[参考终态测试](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/runtime/executor/claude_executor_stream_terminal_test.go#L233) · [Server 终态检查](src/proxy/anthropic_semantics.rs) |
| OpenAI/Codex OAuth `codex_oauth`，另含 `codex` API key | CLIProxyAPI 给账号用量窗口定义了双时间字段的优先级。codex2api 的桥接测试补充了稀疏用量的对照。Server 已能区分余额、账号窗口、单轮限流与模型容量。 | 修 §33.2 的账号窗口期限。历史文中的“连接池”特指 `ResponsesWebSocketPool`，缓存带 session ID 的 Codex **上游 Responses WebSocket**。当前顺序是合并客户端协商头、完成身份清理、计算复用键。普通 HTTP 使用 HTTP 客户端。[WS 准备与取键](src/proxy/forwarder.rs#L13877) · [Codex HTTP/WS 回归](src/proxy/forwarder/codex_r6_tests.rs) |
| Antigravity IDE `antigravity_oauth`、Agy CLI `agy_oauth` | Manager 和 CLIProxyAPI 可对照 v1internal 的候选、工具回执及签名。Server 给两种身份分别绑定账号和项目，候选判定共用 `GeminiTerminal`。工具历史重建和本轮生成终态有独立回归。 | 修 §33.2 的无正文过滤候选。两种身份各验 Gemini 与 Claude，保留并行工具的签名、已交付正文、截断和失败各自的预期。[候选检查](src/proxy/gemini_semantics.rs) · [回放](src/proxy/antigravity_replay.rs) |
| 公开 Gemini key `gemini`、退役 `gemini_cli` | CLIProxyAPI 为公开端点的缺 finishReason EOF 设反例。OpenCode 客户端逐个分类过滤原因。Server 按请求动作区分生成与计数，公开 key 的 JSON、SSE 和已读首段后的失败已有回归。 | 与 IDE/CLI 共用过滤原因定义，各自验证原生输出。旧账号保留读取与删除，两条 existing-only Google OAuth Profile 单独验证旧配置。[公开回环](src/proxy/forwarder/r5_timing_tests.rs) · [旧账号合同](docs/provider/gemini-cli.md) |
| GitHub Copilot `github_copilot` | CLIProxyAPI 建模账号目录中的输入模态和输出上限。OmniRoute 校验可路由的端点，magpie 区分订阅方案与 access SKU。Server 已在发包前重验账号目录、端点、工具和推理档位，视觉与非流式预算实测见 §33.2。 | 按最终 Chat、Responses、Messages 请求分别验收。目录更新后须使用同一账号的新能力判断，记录实际生成次数。[目录描述](src/clients/oauth/copilot_models.rs) · [发送前检查](src/state.rs#L2061) |
| Cursor `cursor_oauth`、`cursor_apikey` | OmniRoute 把相同 SDK key 的并发交换合为一次，工具续接区分原 h2 会话和历史重建。Server 给挂起的调用 ID 绑定作用域与时限，SDK key 归 Provider 持有。已有 h2 回环验证取消和首输出超时会关闭收发两端。 | 保留 OAuth 与 SDK key 各自的热续接、冷续接和双向关闭。跨作用域重名 ID、两个并发回执应只允许原归属成功领取一次。[参考交换实现](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/services/cursorApiKeyAuth.ts#L150) · [领取与过期](src/proxy/cursor/session.rs) · [h2 验收](src/proxy/cursor/lifecycle_tests.rs) |
| Grok OAuth `grok_oauth` | grok2api 在 Build 通道用正文、工具和推理增量计算空闲时间，计时排除下游背压。sub2api 的限流键需要 team 和 model。Server 的 direct xAI 能保留不透明推理历史。收到通用 429 或 Build 文案时各发送一次。隐藏 Web 另走 Cookie 通道。 | 若取得 direct 通道带明确范围的回执，再用同账号两模型验证冷却及重置。对性能单测分别注入心跳、有效增量和下游停读，区分上游停滞与客户端变慢。[Build 计时](https://github.com/chenyme/grok2api/blob/8535932b0783db2033657f36e2e1a84196c4e151/backend/internal/infra/provider/cli/semantic_streamidle.go#L39) · [direct 错误回环](src/proxy/forwarder/grok_r6_tests.rs) |
| Kiro `kiro_oauth`、Amazon Q `amazon_q_oauth` | kiro.rs 从仅含 stopReason 的 metadataEvent 辨认拒答或截断，tokenUsage 是快照，meteringEvent 单独计 credit。Server 支持 CLI/IDE 不同 origin、EventStream CRC、结束原因及独立用量。Amazon Q 的目录还受账号、地域与分页期限约束。 | 保留 Kiro CLI/IDE 和 Q 的业务字段往返、过滤后无正文、损坏 CRC 和取消。Q 的跨区域权限需同账号异区域的目录及实际请求分别验证。[元数据](https://github.com/ZyphrZero/kiro.rs/blob/c37fe5afe7ee3adba836abfcee9a97aba5ea54f9/src/kiro/model/events/metadata.rs) · [Server 停止原因](src/proxy/kiro/response.rs) · [Q 目录](src/clients/oauth/amazon_q_runtime.rs) |
| Qoder `qoder_cosy` | qoder2api-hub 以 chat 场景优先、app 场景补充目录，也提供多种缓存计量字段。Server 在 COSY 层归一、合并稀疏帧。三种凭据、四入口、两种交付方式及七组输入的 168 例已复验。 | 保留正确读数 6 新输入、2 缓存读及显式零、未知、越界的区分。验收目录撤权时沿用原绑定，生成次数为零。[三凭据正式入口](src/proxy/forwarder/qoder_http_tests.rs#L4164) · [COSY 解码](src/proxy/qoder.rs) |
| CodeBuddy `codebuddy_oauth`、WorkBuddy `workbuddy_oauth` | Hub 给出 desktop、CLI、VSCode 三种生成身份。cli2api 补 CLI 生成与目录，workbuddy-switch 补两站原生登录和额度扫描，codebuddy2openai 补最小 Chat 请求。Server 分开绑定产品、站点、账号代次与生成身份。 | §33.2 的计量差异可用现有双产品、双站用例验收。累积工具参数仍需带产品、站点和调用身份的样本，再与正确增量、重复片段、损坏 JSON 对照。[Server 产品合同](docs/provider/codebuddy-oauth.md) · [WorkBuddy 合同](docs/provider/workbuddy-oauth.md) · [工具回环](src/proxy/forwarder/buddy_codex_tests.rs) |
| Trae `trae_solo`、`trae_raw_chat`、`trae_raw_chat_intl` | trae2api-hub 区分国内 SOLO 和两站 raw。其收集器在有正文、缺 finish 时补 stop。Server 要求合法 done 与 EOF，国内目录撤权后在发包前终止，国际 raw 保留独立的显式模型路径。 | 国内两通道验撤权零发送，国际 raw 验模型、图片与实际出站参数。三通道的工具多轮、重复 done、断流和取消分别留回归。[Hub 的 EOF 行为](https://github.com/shuishuipingan/trae2api-hub/blob/f7b75787680c7aded6b277aee05ddfc7fbac4ba8/trae_client.py#L931) · [Server 三通道](docs/provider/trae-solo.md) |
| Ollama Cloud `ollama_cloud` | 官方 daemon 将工具调用和 DoneReason 映射到 Chat 分片。Server 的两个 Cloud Profile 用 Provider key 走 Chat。Responses、Messages 和原生 Chat 已有工具身份、错误、晚到用量与取消回归。 | 保留错误发生在正文前与客户端读到正文后的对照。直接 Cloud key 的原生 Responses 需要同端点的接受性样本。[官方 Chat 编码](https://github.com/ollama/ollama/blob/b68b112bd8868d6278250d7d4bdfafa5cbf035c8/openai/openai.go#L310) · [Cloud 回环](src/proxy/forwarder/ollama_r5_tests.rs) |
| Kimi Code `kimi_code`，另有静态 Kimi Coding | CLIProxyAPI 有 finish 与 DONE 分离的流样本，tokenswitch 补地域及套餐窗口，magpie 补工具 schema。Server 的 OAuth Claude 入口走 Messages，K3 有 Chat 桥。顶层稀疏用量按显式字段合并。静态套餐使用 Provider key。 | 保留 K3 输入 8、缓存 2、输出 3、总量 11 的乱序尾帧、显式零与缺报对照。仅在 choice 层上报计量要取得 Kimi Code 同模型样本，套餐额度另行验收。[App 及端点](docs/provider/kimi-code.md) · [K3 回环](src/proxy/forwarder/kimi_r7_tests.rs) |
| DeepSeek `deepseek_account`、`deepseek_api` | OmniRoute 分开解析 Web 的推理和正文。Server 的 Web 账号只接受导入。会话复用绑定凭据与 Share，复跑的已有会话 401 用例只结束本请求。API key 归 Provider，Messages/Chat 各有固定 Profile。 | 固定账号下对照正常复用、过期和显式 401，核对创建与生成次数。静态 key 走自己的路由测试。[Web 合同](docs/provider/deepseek-web.md) · [会话缓存](src/proxy/deepseek_runtime.rs) |
| Bedrock `aws_bedrock`、NVIDIA `nvidia`，另含 OpenRouter `openrouter` | Bedrock 的 bearer 与 SigV4 各有 Profile，ConverseStream 需要完整的 EventStream 帧。NVIDIA 两个 Profile 使用 Chat，OpenRouter 在 Claude/Codex/Gemini 下分别使用 Messages/Responses/Chat。 | 保留 Bedrock 分片 CRC 及附 session token 的签名对照。OpenRouter 的 Gemini 入口与 Ollama 共测过 Chat 错误，另外两个 App 以实际协议的终态验收。[静态绑定](assets/contract/provider-registry.json) · [Bedrock 回环](src/proxy/forwarder/bedrock_r5_tests.rs) |
| OpenCode Zen `opencode_zen`、静态套餐与隐藏 Profile | zen-gate 按免费目录选协议，在 Messages 的 message_delta 读取结束原因。Server 在免费通道将上下文截断同步到客户端和账本。10 个套餐产品/地域组合各有 Claude、Codex Profile。隐藏 Grok 与 Perplexity Web 各有两个 App，先验证最终快照才交付。 | 保留 Zen 截断、暂停和正常结束的对照。按真实 origin 验 Kimi Coding、智谱/百炼/MiniMax 各两站、火山和小米默认站/SGP 的推理与额度凭据。隐藏 Web 分别量测首段等待、最终替换和取消。[Zen 验收](src/proxy/forwarder/opencode_zen_tests.rs) · [套餐合同](assets/contract/coding-plan-registry-manifest.json) · [Web 验收](src/proxy/forwarder/web_r7_tests.rs) |

<a id="enhance-subscriptions-20261129-order"></a>

### 33.4 实施顺序与验收

| 顺序 | 限定的改动范围 | 关闭条件 |
| --- | --- | --- |
| 1 · P1　Gemini 过滤终态 | 在现有 Gemini 语义模块集中定义内容过滤原因，供候选就绪判断和下游协议映射共用。保留候选 index、原生原因和已报告用量。 | 重放 §33.2 的 80 组。无正文的三种合法过滤在公开 key、IDE、Agy 均能结束。原生 Gemini 客户端保留原因，Messages 返回 refusal，日志记录该请求已正常交付过滤结果。每次生成一次、计量一次。另加多候选、仅 promptFeedback、未知原因、缺 finishReason 的 EOF、已读正文后的真正生成错误及 countTokens。OpenCode 还列出 `MODEL_ARMOR`，其空候选单列补测。`IMAGE_OTHER` 保留为未知原因对照。 |
| 2 · P1　Codex 账号窗口 | 对已识别的账号窗口，优先取合法且在未来的绝对时刻，其次取正的相对等待，再沿用已有 header 和本地退避。计算一次供 HTTP 返回值、账号存储与 WS 提示共同使用，继续执行现有时长上界。 | 以固定时钟重放 §33.2 的四行和两种信封。未来 300 秒与相对 1 秒同现时，三处都得到同一截止时间，允许网络读取产生的取整差。补测只有过期绝对值、毫秒/秒时间戳、无提示、Retry-After、模型容量、单轮限流及余额耗尽。核对已交付正文后只结束当前轮、账号冷却范围及一次生成。 |
| 3 · P2　Copilot 目录与实际请求 | 在现有发包前能力检查中识别选定端点的真实图像项。给绑定账号的模型描述增加可选的 `max_non_streaming_output_tokens`，在实际出站 Messages 且非流式时使用。复用目录变更复核与常驻内存计量。 | 明确 `vision=false` 带图时，三端点均返回指向输入字段的兼容性错误、零次生成。纯文本、允许图像及旧目录缺字段照常转发。非流式预算为 8 时，显式 9 被本地拒绝、7 和 8 原样发送，流式 9 与未声明专属上限分别作对照。补测工具回执里嵌图、仅含“image”字样的文本，以及目录从允许收窄到禁用。 |
| 4 · P2　Buddy 输入缓存的备用字段 | 先固定单一产品、站点、生成身份和模型的脱敏 usage 样本，确认输出 details 中的 cached_tokens 属于输入缓存。样本确认后，在 Buddy 解码内增加有界的备用读取，保留原生显式计数、零值与 reasoning 明细。 | 同一语义下重放 96 组。别名单报 2 的 24 组应记总输入 8、新输入 6、缓存读 2、输出 3、总量 11。缺报继续为未知。再验标准位与别名冲突、超过总输入、跨帧补报、重复终帧和原生 Chat。以产品及模型注明适用范围。此前保留为已复现的兼容差异。 |

第 1、2 项可分别落地。第 3 项依赖 Copilot 已有的账号目录和发包前重验。第 4 项的本地表现已经量出，尚缺的输入是订阅上游对该字段含义的证据。实施时可直接从现有转发夹具替换终态、目录或计量载荷，分别断言客户端结果、账本、实际生成次数。临时研究用例的样本、变量和值已列在 §33.2。[诊断输入及控制组](#enhance-subscriptions-20261129-findings) · [已有逐类入口](#enhance-subscriptions-20261129-coverage)

<a id="enhance-subscriptions-implementation"></a>

## 34. 订阅反代的逐项验证（2026-11-29）

第 33 节保留修复前的 209 次诊断与逐类比较。本节沿同一工作树的正式转发入口复核第 33.4 节的验收条件。[研究范围](#enhance-subscriptions-20261129-coverage) · [修复前的输入和测量](#enhance-subscriptions-20261129-findings)

### 34.1 Gemini、Antigravity IDE 与 Agy CLI

公开 key 和两种 Google 订阅身份的候选终态判断，与 Gemini 转 Claude Messages 的结束原因映射，现在共用 10 个已识别的过滤原因。空候选的 `LANGUAGE`、`IMAGE_PROHIBITED_CONTENT`、`IMAGE_RECITATION` 和 `MODEL_ARMOR` 均可正常结束。Gemini 客户端收到原始原因，Messages 客户端收到 `refusal`。含正文的过滤保留正文。`IMAGE_OTHER` 有正文时保留其原生原因，空候选仍报缺少可交付结果。缺终态的 EOF 和生成错误也各有单独断言。[过滤原因](src/proxy/gemini_semantics.rs) · [Messages 映射](src/proxy/transforms.rs)

四个正式转发回归均通过。公开 key 验 JSON、SSE、候选 index、用量和 countTokens，两种订阅身份分别验 Gemini 与 Messages、流与非流、已有正文与空候选。另有两条流式反例先让客户端读到正文，再由上游送失败或截断，核对交付后的错误、账本状态和生成次数。Antigravity 源码对照审计的 6 个用例通过。[公开 key 回环](src/proxy/forwarder/r5_timing_tests.rs) · [两种身份回环](src/proxy/forwarder/antigravity_native_tests.rs)

### 34.2 OpenAI/Codex 的账号重置窗口

Server 按毫秒保存已经解析的账号重置时刻。上游同时给出 `resets_at` 和 `resets_in_seconds` 时，取未来的绝对时刻。绝对时刻已过期则取正的相对秒数。两者缺失时依次使用已耗尽的额度窗口头、Retry-After 提示和原有默认冷却。计算结果沿用已有时长上界，并在客户端需要秒数时向上取整。流式预读、聚合和晚到的错误使用已经解码的错误事件，账号写入仍受绑定的账号代次保护。[上游优先级用例](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/runtime/executor/codex_executor_retry_test.go#L116) · [期限和作用域](src/proxy/providers/codex/mod.rs) · [错误事件](src/proxy/response_semantics.rs)

共验证 **72 次本地转发**。六组输入（仅绝对、仅相对、两者冲突、绝对过期、只有等待提示、均缺报）× 两种常见错误信封 × 五条路径（HTTP 429、分片 SSE、非流式聚合、原生 WS、WS 转 HTTP）共 60 次。另有四次先送正文再限流。未来 300 秒与相对 1 秒冲突时，账号写入精确的绝对时刻，客户端提示按秒向上取整。过期绝对值配 77 秒时采用 77 秒。流式 HTTP 已交付的正文仍可读取，随后收到失败事件。[正式 HTTP/WS 回环](src/proxy/forwarder/codex_r6_tests.rs#L1113) · [账号记录和转发](src/proxy/forwarder.rs)

整体复核增加了最后 8 次。参考项目还有 `type=error, body.error` 的包装。旧回传逻辑为账号写入正确时间后，漏改了这个包装里的客户端等待提示。现在，包装错误和直接在事件顶层给出 code 的错误，分别通过原生 WS 与 WS 转 HTTP 在正文前后重放。原有的秒、毫秒及内嵌 HTTP 头与账号截止时刻一致。72 组均只生成一次。另验余额耗尽、单轮限流、模型容量与 Share 模型冷却。普通 HTTP 429、Codex 搜索和图像入口的错误分支共用账号窗口的 `Retry-After` 写入，经各自的响应头白名单返回。原生 HTTP 429 的断言读取这个响应头，响应正文保留上游给出的两个时间字段。[参考包装](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/runtime/executor/codex_executor_retry_test.go#L27) · [WS 回传](src/proxy/providers/codex/mod.rs#L322) · [HTTP 搜索](src/proxy/forwarder.rs#L2076) · [HTTP 图像](src/proxy/forwarder.rs#L10762)

### 34.3 GitHub Copilot 的视觉和输出预算

按绑定账号目录选定端点后，Server 在实际出站 JSON 中定位图像。Chat 检查消息中的 `image_url`，Responses 检查消息或工具输出中的 `input_image`，Messages 检查消息或工具回执中的 `image`。目录明确声明 `vision=false` 时，返回含具体 JSON 路径的兼容性错误。相同的词出现在用户文本或工具 schema 中时，请求可正常发送。模型目录的新可选字段参与描述相等性、发包前的目录重验和模型查询 API 投影。常驻预算原本通过 `size_of::<CopilotModelDescriptor>()` 计结构体空间，覆盖新增的定长字段。[端点与图像位置](src/domain/accounts/copilot.rs) · [发送前验证](src/state.rs) · [目录解析](src/clients/oauth/copilot_models.rs) · [常驻预算](src/clients/oauth/copilot_models/resident.rs)

18 次视觉回环覆盖三端点的允许、禁用、缺字段、文本与工具回执。另有 10 次预算回环。非流式 Messages 的目录上限为 8 时，7、8 原样发送，显式 9 本地拒绝。流式 9 和省略专属上限的非流式 9 各发送一次。Chat、Responses、Gemini 转 Messages 的桥在源请求省略预算时，使用上限以内的默认值。旧目录继续保留缺报语义。目录在准备与发送之间收窄视觉或输出上限时，旧计划失效。[正式转发回环](src/proxy/forwarder/copilot_native_tests.rs) · [目录替换对照](src/state/copilot_inference_tests.rs) · [参考预算规则](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/runtime/executor/copilot_executor_test.go#L347)

<a id="enhance-subscriptions-buddy-usage"></a>

### 34.4 CodeBuddy 与 WorkBuddy 的缓存归属

**对当前受审 CLI 保留输入侧缓存字段。** 比较 Hub 的归一化代码后，又按本仓协议文档找到 2026-08-31 的历史脱敏原始回执。以下三条均来自 CodeBuddy 国际站 `www.codebuddy.ai`，生成身份 `CLI/2.142.0 CodeBuddy/2.142.0`，请求及响应模型均为 `default-model`。表中只摘录用量数字。三条里的 `prompt_cache_hit_tokens` 都等于输入详情里的缓存数，`prompt_cache_miss_tokens` 则等于新输入。[历史采集范围和证据出处](docs/provider/codebuddy-oauth.md#0-证据来源与置信度标注)

| 回执 | 总输入 | 输入详情缓存命中 | 新输入 | 总输出 | 其中推理 | 输出详情 cached_tokens |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 0005 | 22,799 | 3,840 | 18,959 | 4 | 0 | 0 |
| 0010 | 22,824 | 3,840 | 18,984 | 43 | 25 | 0 |
| 0012 | 22,882 | 22,784 | 98 | 49 | 13 | 0 |

取这三条回执的用量字段，分别通过 Chat Completions、Responses、Claude Messages 和 Gemini 的正式转发入口重放，每个入口各验流式与非流式。**24 次本地回环**均返回 HTTP 200，每次上游夹具收到一次生成，账本增加一条记录。三组总量分别为 22,803、22,867、22,931。第三组在四种入口均记原始输入 22,882、新输入 98、缓存读 22,784、总输出 49。Gemini 客户端收到 36 个候选输出 token 和 13 个思考 token。[四入口回放与账本断言](src/proxy/forwarder/codebuddy_http_tests.rs#L3563) · [各协议用量断言](src/proxy/forwarder/codebuddy_http_tests.rs#L1107)

同版本官方 npm 包 `@tencent-ai/codebuddy-code@2.142.0` 的归档 SHA-1 为 `ab1aec41aee65032d931687500ac2d2282766e40`。`dist-server/types/node/utils/usage-utils.d.ts` 说明网关会给部分字段补零，列出 `prompt_tokens_details.cached_tokens` 和 `prompt_cache_hit_tokens` 作为输入命中来源。`dist/codebuddy.js` 将输入详情映射到 `inputTokensDetails.cached_tokens`，从输出详情提取 `reasoning_tokens`。对应的类型声明在两个 details 对象中都允许 `cached_tokens`。解析位置和历史回执共同支持输入、输出分别计量。[官方版本归档](https://registry.npmjs.org/@tencent-ai/codebuddy-code/-/codebuddy-code-2.142.0.tgz)

Hub 的 `fa7ab31` 为输出详情别名提供了手工构造的单报输入。其定价夹具有 496 条已归一记录，其中 479 条缓存数为正，地点字段为 Intl 484 条、CN 11 条、缺报 1 条。这些行保存最终缓存数，无法反查它来自哪个原始 details 对象。cli2api 的生成解析读取输入详情，workbuddy-switch 的用量解析将输入缓存和输出推理分开。本轮因此关闭第 33.4 节针对当前 CLI 的备用字段提案。若将来出现特定产品、站点、生成身份及模型的正值单报回执，再按该组合核对热前缀与冷前缀的输入计量。WorkBuddy 两站以及 CodeBuddy 国内站保留独立的证据状态。[Hub 的改动及测试](https://github.com/niyouqianma/workbuddy2api-hub/commit/fa7ab31) · [Hub 定价样本](https://github.com/niyouqianma/workbuddy2api-hub/blob/6cca3752ecddc7acd3eb5563b80e3da8f39a5386/tests/fixtures/pricing_tooltip/usage_sample.jsonl) · [Server 缓存归一化](src/proxy/codebuddy.rs)

<a id="enhance-subscriptions-final-review"></a>

### 34.5 整体复核和后续取证

复核从各自的正式入口追到可观察结果。Gemini 核对结束原因、正文和用量日志。Codex 核对 HTTP/WS 的等待提示、账号身份代次和实际生成次数。Copilot 核对绑定账号的目录版本、协议转换后的最终请求以及被拒后的上游生成数。Buddy 用同一组历史数字对账四种客户端视图。其余账号的已有能力、参考差异和复测入口见第 33.3 节。[账号和通道对照](#enhance-subscriptions-20261129-coverage) · [协议证据](PROTOCOL_EVIDENCE.md)

以下结果来自包含 R8、R9 和本节改动的 Server 工作树。HEAD 为 `b2f683812702`，`git diff -- src | git hash-object --stdin` 为 `43fc670eade1578a7b7e63af318fff56ad9ec6b2`。

| 验证对象 | 最终结果 |
| --- | --- |
| Rust 全量后端测试 | `cargo test --locked -- --test-threads=4` 共 **4,959 通过、0 失败、7 默认忽略**。其中库 4,816、主程序 1、API 合同 140、Cursor 夹具 1、租约载荷合同 1。文档测试 0。 |
| 默认忽略项中的本地合同 | 用同一测试二进制另跑 Amazon Q 的 1 MiB 父内存预算 1 项，以及经清单 SHA-256 校验的 Bun 转发传输 2 项，均通过。上表保留默认运行的原始计数。 |
| 编译与静态检查 | `cargo check --locked`、`cargo build --locked`、全目标 Clippy（警告视为错误）、`cargo fmt --check`、明确列出 504 个 Rust 源文件的格式检查和 `git diff --check` 均通过。 |
| Node 后端与本地服务 | 后端审计 **2,218/2,218**，smoke 脚本夹具 **13/13**。本机回环启动的服务完成 **10/10** 项 HTTP 检查，覆盖健康、版本、根路径、初始化、登录、令牌轮换、创建 Provider 与 Share。 |
| Provider 与操作证据 | 覆盖矩阵、Provider 合同、写入证据和文档索引通过。操作索引登记 **233 条夹具、9 条历史、0 条 live**。本轮 Buddy 的 24 次回放使用已有历史用量数字。[操作索引](assets/contract/provider-conformance-evidence.json) · [Provider 覆盖](docs/provider/coverage.md) |

离线发布检查以 `RUN_TESTS=0 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=0` 执行，结果为 `decision=blocked`、`verificationState=blocked_inputs`、`failures=0`。脚本记录 8 项真实输入缺失、部署验收未运行，内嵌测试显式跳过。本轮验收范围为本地后端、回环和静态契约，真实订阅操作继续按供应商、账号和模型分别标为 `live_pending`。[发布检查](scripts/release-readiness.sh)

Grok direct 的后续对照可采集同账号两个模型的 429 和成功回执，核对上游声明的限流范围与另一模型的实际可用性。Kimi K3 需要仅在 choice 内报告 usage 的同模型原始尾帧，才能决定是否扩展用量合并。Ollama Cloud 直连 key 的原生 Responses 支持需要该端点的订阅回执。Buddy 其余站点的取证条件见第 34.4 节。[Grok 对照](src/proxy/forwarder/grok_r6_tests.rs) · [Kimi 对照](src/proxy/forwarder/kimi_r7_tests.rs) · [Ollama 对照](src/proxy/forwarder/ollama_r5_tests.rs) · [Buddy 证据范围](#enhance-subscriptions-buddy-usage)

<a id="enhance-all-accounts-review-4d8e53c"></a>

## 35. 全部订阅账号的源码复核与增强计划（2026-11-29）

优先处理 Qoder。同一份上游回执，经 Responses 返回时会把合法的长度截断交付成错误，经流式返回时还可能改变账本总数。其次是多个供应商对合法 SSE 行尾的处理。Copilot 有两处独立的请求准入问题，Grok direct 有一处会让已耗尽窗口过早解除冷却的问题。各项的输入、影响范围和验收条件如下。[回环结果](#enhance-all-accounts-probes-4d8e53c) · [逐类对照](#enhance-all-accounts-matrix-4d8e53c) · [实施顺序](#enhance-all-accounts-order-4d8e53c)

### 35.1 基线与可追溯范围

Server 取 `main@4d8e53c332bab2de10faccb726e92c854a4b5566`。复核了研究开始时已有的六个工作树文件的差异，诊断从该提交的独立副本构建，只向副本的测试模块加入合成输入。下文 Server 源码行号以该提交为准。§34 的 Gemini 空候选过滤、Codex 账号冷却、Copilot 视觉和 Messages 非流式专用上限已随 `e4e1099` 合入。`4d8e53c` 另已实现 Codex 共享周桶与 Share `accountReset` 的重置券对账，本轮复跑了含历史窗口的 JSON/SQLite 对照。这些结果分别作为回归基线。[§34 实施记录](#enhance-subscriptions-implementation) · [Codex 周桶来源](src/domain/sharing/quota_cycle_source.rs#L593) · [历史对账测试](src/state/account_reset/reconciliation.rs#L521)

账号管理器登记 **23 类**，其中 16 类原生 OAuth、1 类仅导入账号、5 类静态凭据兼容账号、1 类退役账号。产品要求有 **29 个 ProviderType、61 个 App 组合**（Claude 26、Codex 20、Gemini 15）。Registry 有 **40 个 Family、93 个 Profile**（84 可见、9 隐藏）和 **29 个 Driver**。下表覆盖账号外的六个 ProviderType、静态套餐、隐藏和历史 Profile。每种客户端入口仍需服从对应 Profile 的协议和模型合同。[账号登记](src/domain/accounts/managers.rs#L1037) · [凭据归属与 App 矩阵](docs/provider/coverage.md#L11) · [产品要求](assets/contract/server-provider-requirements.json) · [Registry](assets/contract/provider-registry.json)

按 Antigravity、Claude、Codex、Cursor、Grok、Kiro、Qoder、CodeBuddy、Trae、OpenCode 目录的 `AGENTS.md` 选择实现。Ollama 查该目录的官方仓。Gemini、Copilot、Kimi、Amazon Q、DeepSeek 等按其实际上游协议补查。共读取 **19 个去重仓库**的本地提交对象，软链指向的同一仓只计一次。CodeBuddy 指引另列的 `workbuddy-cliproxy` 当前未检出，该项只采用其余四个已检出推荐仓的证据。§27.2 和 §33.1 给出完整目录，以下四个仓的 HEAD 相对 §33 前移，其余 15 个沿用原提交。[18 仓目录与版本](#enhance-r8-reference-set) · [§33 的补充来源](#enhance-subscriptions-20261129) · [第 19 个仓的 Ollama 注册](https://github.com/decolua/9router/blob/eb712ca821f0ba6bc41043fbd14494c5af5daba5/open-sse/providers/registry/ollama.js)

| 参考仓 | 上次 → 本次 HEAD | 本次核实的变化及适用范围 |
| --- | --- | --- |
| Codex/codex2api | `e2fa4a031b83` → `c54bbd946898`，7 个提交 | 新增 Claude 自动模式的 beta、请求 `safeguards` 与响应 `safeguard_results` 的 JSON/SSE 对照。Server 已按操作和正文选择协商头，可直接借用反例核对 Messages 和 count_tokens 的区别。[参考测试](https://github.com/james-6-23/codex2api/blob/c54bbd94689810a0df01678bef31eb6fd36058be/proxy/claude_auto_mode_test.go#L19) · [Server 协商](src/proxy/claude_oauth.rs#L1950) |
| tokenswitch | `9964217e6a22` → `e716d8d831e4`，22 个提交 | 收窄 Copilot 探针识别。另记录 MiMo 在结束项丢工具身份、MiniMax 在结束项之后才交付参数，两种时序对目标套餐的意义见 §35.4。[探针形状](#enhance-all-accounts-desktop-reference) · [外仓的两种 Responses 时序](#enhance-all-accounts-desktop-reference) |
| CodeBuddy/workbuddy2api-hub | `6cca3752ecdd` → `157a16cb74b3`，16 个提交 | 检查 CodeArts、统计和推理改动后，Hub 聚合器仍以 `stop` 初始化，缓存 helper 仍允许输出详情作别名。新增内容未给出可改变 §34.4 结论的同产品、站点和身份用量回执。[当前聚合器](https://github.com/niyouqianma/workbuddy2api-hub/blob/157a16cb74b3e358ef059f47e98745f59b5de6ef/wb_proxy.py#L20530) · [缓存选择](https://github.com/niyouqianma/workbuddy2api-hub/blob/157a16cb74b3e358ef059f47e98745f59b5de6ef/wb_proxy.py#L1937) · [历史用量核对](#enhance-subscriptions-buddy-usage) |
| magpie | `de0d0831724d` → `069cbe3421e0`，195 个提交 | Qoder 插件用有类型的错误信封表示安全拒答，可作为拒答不可静默变为成功的对照。该测试覆盖插件层 HTTP 406。Kimi 工具 schema、Copilot 的 plan/SKU 分别在自己的适配层建模。[Qoder 插件反例](https://github.com/yetone/magpie/blob/069cbe3421e08009aa12d166f45870cf7bea2f54/internal/gateway/plugin_content_filter_test.go#L14) · [Kimi schema](https://github.com/yetone/magpie/blob/069cbe3421e08009aa12d166f45870cf7bea2f54/internal/gateway/kimi_schema.go) · [Copilot 权益](https://github.com/yetone/magpie/blob/069cbe3421e08009aa12d166f45870cf7bea2f54/internal/provider/copilot_entitlement.go) |

<a id="enhance-all-accounts-desktop-reference"></a>

桌面 tokenswitch 的研究快照可在本地 `/data/projects/proxy/tokenswitch` 按提交读取。Copilot 识别见 `e716d8d831e4:src-tauri/src/proxy/copilot_optimizer.rs` 第 148 行，Kimi 地域见同一提交的 `src-tauri/src/services/kimi_oauth/mod.rs` 第 36 行。MiMo 与 MiniMax 的结束项时序见 `9c2a2b9dbfe0:src-tauri/src/proxy/providers/responses_late_arguments.rs` 第 3 行及该文件内测试。[仓库来源登记](SOURCE_PROVENANCE.json)

<a id="enhance-all-accounts-probes-4d8e53c"></a>

### 35.2 回环实测与原因

本轮共 **304 组本地正式转发入口回环**。主矩阵 289 组，含 Qoder 192、SSE 行尾 56、Copilot 31、Grok 10。另用 8 组改变 Qoder 用量字段来定位根因，用 7 组显式指定 Copilot Profile 和模型策略来排除旧配置的影响。304 组中每组上游生成端点均只收到一次请求。检查的是客户端返回体、实际出站请求和可取得的请求日志或账号冷却。模拟上游在本机监听，只替换网络和凭据输入。下列字面量可用于在所链接的既有夹具中重建样本。

另复跑 **25 个仓内定向回归**，含 Cursor h2 取消、Kiro/Amazon Q 来源隔离、Buddy 国际 CLI 历史回执、Trae 目录撤权和静态 Provider 四入口等，均通过。操作证据审计仍为 233 条夹具、9 条历史、0 条 live。[Qoder 夹具](src/proxy/forwarder/qoder_http_tests.rs) · [Copilot 夹具](src/proxy/forwarder/copilot_native_tests.rs) · [Grok 夹具](src/proxy/forwarder/grok_r6_tests.rs) · [操作证据索引](assets/contract/provider-conformance-evidence.json)

#### Qoder 的 Responses 续接、结束原因和用量

矩阵为全球 OAuth、国内 OAuth、PAT × Chat、Responses、Messages、Gemini × SSE、JSON × 8 种样本。每个样本在三套凭据中结果一致。上游使用 COSY 的 `statusCode="OK"` 信封，`body` 为内层 JSON 字符串。五种 Messages 形状均含开始、内容块增量和结束、`message_delta`、`message_stop`，在同一段可见正文前放一个可识别的推理片段。另外三种是 Chat 形状，显式给 `stop`、`length` 或 `content_filter`。

直接运行 Hub 该提交的 `chat_to_response` 和 `stream_anthropic_events`。普通完成、长度、过滤三个输入分别得到 `completed`、`incomplete/max_output_tokens`、`incomplete/content_filter`，推理输入得到 `thinking_delta.thinking`。这四个本地转换对照独立于 Server 的回环计数。COSY 线上各形状的出现频率仍未知。[Hub 的 thinking 编码](https://github.com/shuishuipingan/qoder2api-hub/blob/2b0981c99166d681cdc8c9b38629c8c1b7306634/qoder_anthropic.py#L693) · [Hub 的 Responses 结束原因](https://github.com/shuishuipingan/qoder2api-hub/blob/2b0981c99166d681cdc8c9b38629c8c1b7306634/qoder_proxy.py#L10884) · [Server 的 COSY 解码](src/proxy/qoder.rs#L753)

| 只改变的输入 | 实际客户端结果与账本 |
| --- | --- |
| `end_turn`，推理从 `delta.text` 移至 `delta.thinking` | 前者 24/24 能读到推理和正文，后者 24/24 只保留正文。解码器识别 `thinking_delta`，却统一从 `text` 取值。 |
| Messages 的 `refusal` 或 `model_context_window_exceeded` | 48/48 都变为普通完成，Chat 为 `stop`、Messages 为 `end_turn`、Gemini 为 `STOP`、Responses 为 `completed`。映射表未识别二者，随后 `message_stop` 为有正文的回答补了 `stop`。Chat 输入的 `content_filter/length` 在前三种客户端则能保留各自的过滤或截断。 |
| Messages 的 `max_tokens`，或 Chat 的 `length/content_filter`，客户端为 Responses | 三种输入共 18 次。9 次 JSON 返回 HTTP 502，账本总数缺失。长度反例的错误为 `Qoder Responses output has no matching completed identity`。9 次 SSE 的 HTTP 已为 200，结束事件为 `response.failed`，日志状态 502。SSE 的两种长度输入记 `upstream_error`，Chat 过滤记 `provider_failed`。相同输入在其他三个入口均交付过滤或长度原因。普通 `end_turn/stop` 在 Responses 可正常完成。 |
| 同笔分段用量，首帧 `input_tokens=8, output_tokens=0`，尾帧仅 `output_tokens=3` | 仅取普通 `end_turn + delta.text` 即有 12 对同输入比较。全部 JSON 账本为 11，全部 SSE 账本为 **8**。Chat 形状一次给全 `8/3/11` 的普通完成对照，两种模式都记 11。 |

全球 OAuth 的 Chat 入口另跑 8 个单变量对照。首帧给 8 输入和显式 0 输出、尾帧只给输出 3 时，SSE 日志分项确为 8 输入、3 输出，总数仍为 8。省略首帧的输出 0，或在尾帧重报输入 8，两种模式总数都变为 11。尾帧显式声明上游总数 15，两种模式都保留 15。对账应当区分“上游给出的总数”和“本地从阶段性分项推算的总数”。

- **Responses 续接。** JSON 写续接别名前要求输出 `status=completed`，SSE 发布前只寻找 `response.completed`。合法长度截断已经转换出 `incomplete`，却在这一步被拒。过滤另有一层差异，共用的 Chat → Responses 转换明确将 `content_filter` 编为 `failed`，SSE 对此还有专门测试。修复应在 Qoder 出口选择其结束策略。[别名发布条件](src/proxy/forwarder.rs#L23781) · [SSE 别名准备](src/proxy/forwarder.rs#L23860) · [共用转换](src/proxy/stream_transforms.rs#L5305)
- **字段和原因。** COSY 的 Messages 兼容投影在进入四种出口之前就已丢失标准推理字段、拒答与上下文超限原因。Chat、Messages、Gemini 收到原生 Chat 原因时可以正确表达相应结果。[结束原因回退](src/proxy/qoder.rs#L538) · [字段读取](src/proxy/qoder.rs#L782) · [原因映射](src/proxy/qoder.rs#L1076) · [参考映射](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/translator/claude/openai/chat-completions/claude_openai_response.go#L444)
- **稀疏用量。** JSON 聚合器在合并后用输入、输出校准总数。流式路径把首帧 `8+0` 推导的 8 当作 `total_tokens` 发给观察器，只有输出数的后续帧无法替换它。`with_derived_total` 仅在总数缺失时计算。[用量归一](src/proxy/qoder.rs#L1145) · [JSON 合并](src/proxy/qoder.rs#L1207) · [流式计量合并](src/proxy/streaming.rs#L1234) · [总数推导](src/domain/usage/store.rs#L1676)

#### 同一条 SSE 只更改行结束符

SSE 规范允许 CR、LF、CRLF。这里用同一模型、正文、终态与用量，依次只替换为 LF、CRLF、裸 CR 或混合空行 `\n\r\n`。六条静态路径各 4 次。Antigravity IDE/Agy CLI 各经 Gemini、Messages，流式和非流式各 4 次，后者的上游仍发 SSE。三种非裸 CR 的对照共 42 次，均有正文，日志总数分别为 2（静态）和 10（订阅）。余下 14 个裸 CR 样本如下。[SSE 行结束符规范](https://html.spec.whatwg.org/multipage/server-sent-events.html#parsing-an-event-stream) · [OpenCode 的传输解帧](https://github.com/anomalyco/opencode/blob/cd0d037d68f389230c6452f846b3a43635cf2bf9/packages/ai/src/route/framing.ts#L38) · [静态入口夹具](src/proxy/forwarder/r5_timing_tests.rs) · [订阅入口夹具](src/proxy/forwarder/antigravity_native_tests.rs)

| 裸 CR 的路径 | 实际结果 |
| --- | --- |
| IDE/Agy × 两个 App × 两种交付，共 8 次 | 全部返回 502，无正文。在本次入口调用结束时，8 次均未观察到请求日志行。 |
| OpenAI API key → Chat、OpenRouter → Gemini、NVIDIA → Messages，各 1 次 | HTTP 已为 200，客户端读到错误帧，没有正文。日志 502、`transform_error`，用量未知。 |
| 原生 Anthropic key → Messages、OpenAI key → Responses，各 1 次 | 均交付正文，客户端和日志均为 200，账本总量却从对照的 2 变为未知。 |
| 公开 Gemini key → Gemini，1 次 | 正文、终态、日志及总量 2 均正确，可用作阴性对照。 |

Server 已有支持跨网络块 CR/LF/CRLF 的有界 `SseEventDecoder`。公共转换器和终态探测器另找 `\n\n` 或 `\r\n\r\n`，原始用量解码及 v1internal 聚合又按 LF 扫描。可复用按行判定的逻辑，保留原生透传字节、各供应商对 `[DONE]`/EOF 的不同要求和事件预算。以上矩阵圈定实际失败路径，其他同 Driver 的 Profile 需另测。[已有解帧器与逐字节分片测试](src/proxy/sse_transport.rs#L215) · [转换器](src/proxy/stream_transforms.rs#L430) · [终态探测](src/proxy/terminal_detector.rs#L378) · [用量解码](src/proxy/streaming.rs#L275) · [v1internal 聚合入口](src/proxy/forwarder.rs#L30342)

#### GitHub Copilot 的实际出站模型与预算

`warmupDowngrade` 默认关闭。开启后，Server 只按 beta 头、非 compact 和没有工具判为预热。无固定模型覆盖时，普通提问 `Please explain the result` 在 `max_tokens=64` 和 `1` 两次均发给夹具目录中允许的预热模型。真正的单 token `.` 和带 ephemeral 标记的单块 `Hi` 也走预热。关闭开关、去 beta 或显式固定原模型的三个对照均使用原模型，7 次各生成一次。固定为可见的 `claude.github_copilot` 再跑这 7 组，六组显式 `modelMapping.mode=passthrough`，一组显式 `single`，实际出站模型逐项一致。参考实现还检查单条消息、输出量和探针的具体文本形状。[参考识别与反例](#enhance-all-accounts-desktop-reference) · [Server 识别](src/proxy/copilot_optimizer.rs#L357) · [最终模型选择](src/proxy/adapters.rs#L4335)

同账号目录只声明 `capabilities.limits.max_output_tokens=8`，省略非流式专用上限。用原生 Chat 的 `max_tokens/max_completion_tokens`、Messages 的 `max_tokens`、Responses 的 `max_output_tokens`，分别请求 7、8、9，并各测流式和非流式。24 次均将原值发出，含 8 次超限。目录已保存通用上限，发送前只使用了 Messages 的非流式专用上限。CLIProxyAPI 还用通用上限约束自动补出的预算。本计划对显式超限建议本地 400，该建议来自 Server 自身的账号目录合同。[Server 目录解析](src/clients/oauth/copilot_models.rs#L411) · [发送前检查](src/state.rs#L2055) · [参考目录](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/auth/copilot/catalog.go#L266) · [参考默认预算](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/runtime/executor/helps/copilot.go#L27)

#### Grok direct 的 429 冷却

10 个合成 429 经 Responses 入口各生成一次，读取**绑定账号实际保存的** `rate_limited_until`。token 已耗尽，重置时刻约为 T+300 秒时，epoch 秒、毫秒分别产生约 299–300 秒。相对 `300`、`5m`、RFC3339 三种写法均落到约 60 秒。并列给出 requests 在 T+5、tokens 在 T+300，若仅 tokens 耗尽或两项均耗尽，Server 都选约 5 秒。只耗尽 requests 时同为约 5 秒。显式 `Retry-After: 77` 得约 77 秒，无时间头回落约 60 秒。绝对秒的取整会使实测略小于整秒数。[参考按维度解析](https://github.com/Wei-Shaw/sub2api/blob/ab99d56e9626e6cd731592dae8553c9758a0efa2/backend/internal/pkg/xai/quota.go#L165) · [Server 时间解析](src/proxy/grok.rs#L4391) · [写账号前的限幅](src/proxy/forwarder.rs#L20754)

Server 的 reset 解析只取能转成未来 epoch 的整数，多个窗口直接取最早时刻，未纳入相应 `remaining`。sub2api 的 requests/tokens 各存剩余量和重置时间，另有依赖明确 team 和 model 的调度逻辑。前者可改善同一账号此次 429 的期限。后者需要同一 direct 账号跨模型对照才能判断，Build 通道的行为也需单列。目前没有这几种头在生产 direct 回包中出现频率的证据。[参考时间格式](https://github.com/Wei-Shaw/sub2api/blob/ab99d56e9626e6cd731592dae8553c9758a0efa2/backend/internal/pkg/xai/quota.go#L192) · [团队限流的作用域](https://github.com/Wei-Shaw/sub2api/blob/ab99d56e9626e6cd731592dae8553c9758a0efa2/backend/internal/service/grok_team_rate_limit.go#L58)

<a id="enhance-all-accounts-matrix-4d8e53c"></a>

### 35.3 逐类源码对照与处置

| 账号及相关 Profile | 推荐仓对照、Server 的能力与需要处理的差距 |
| --- | --- |
| Antigravity IDE `antigravity_oauth`、Agy CLI `agy_oauth` | CLIProxyAPI 会把分散的并发工具回执对齐前一轮调用，Antigravity-Manager 处理工具回执签名，并能在部分缺终态流上合成结束。Server 分别绑定 IDE/CLI 账号、项目和身份代次，逐候选校验结束，按作用域重放签名。两条订阅通道均实测需要修 SSE 行尾。用缺终态、并发工具回执、刷新后迟到签名复核改动。[CLIProxyAPI 的并发回执](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/translator/gemini/gemini/gemini_gemini_request.go#L161) · [Manager 流处理](https://github.com/lbjlaq/Antigravity-Manager/blob/148838519e12b2f27aec227a4e789e9bacde2f49/src-tauri/src/proxy/mappers/gemini/streaming.rs#L230) · [Server 签名回放](src/proxy/antigravity_replay.rs) |
| Claude 订阅 `claude_oauth`，静态 key `claude`、bearer `claude_auth` | CLIProxyAPI 对缺 `message_stop` 的流报错。Server 已检查块生命周期、`message_delta` 和 `message_stop`，本轮复跑了结束后对端迟迟不关连接及缺少 delta 两个对照。API key 原生流的裸 CR 用量缺失已复现。OAuth 的协商和 count_tokens、静态 key 和自定义 bearer 各验所属操作。[参考流结束](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/runtime/executor/claude_executor_stream.go#L465) · [Server 消息生命周期](src/proxy/anthropic_semantics.rs) · [原生时序回归](src/proxy/forwarder/claude_timing_tests.rs) |
| OpenAI/Codex 订阅 `codex_oauth`、静态 key `codex` | CLIProxyAPI 提供账号窗口双时间字段反例，codex2api 补充跨协议流尾用量。Server 的 OAuth HTTP/WS 等待和重置券周桶已有回归。`ResponsesWebSocketPool` 特指有 session ID 时按身份及最终握手条件复用的**上游 Responses WebSocket**，本轮复跑协商变化隔离。裸 CR 问题实际命中静态 key 的 Responses 原生计量和 Responses → Chat 桥。两类身份分别验收。[窗口对照](https://github.com/router-for-me/CLIProxyAPI/blob/dbe641f286a489ecb39e3c041c554371e6add864/internal/runtime/executor/codex_executor_retry_test.go#L116) · [流尾用量](https://github.com/james-6-23/codex2api/blob/c54bbd94689810a0df01678bef31eb6fd36058be/proxy/bridge_stream_usage_test.go) · [Server WS 缓存](src/proxy/forwarder.rs#L685) · [握手条件回归](src/proxy/forwarder/codex_r6_tests.rs#L507) |
| Gemini 公开 key `gemini`、退役 `gemini_cli`、两个旧 Google OAuth Profile | OpenCode 的 Gemini 夹具区分有无 parts 的过滤候选。Server 公开 key 使用 generateContent、streamGenerateContent、countTokens，裸 CR 原生对照通过。旧 CLI 只有历史读取/删除，`claude.google_oauth`、`gemini.google_oauth` 为 existing-only。分别以原有记录验证读兼容和绑定限制。[参考候选夹具](https://github.com/anomalyco/opencode/blob/cd0d037d68f389230c6452f846b3a43635cf2bf9/packages/ai/test/provider/gemini.test.ts#L1857) · [Server 候选终态](src/proxy/gemini_semantics.rs) · [退役合同](docs/provider/gemini-cli.md) |
| GitHub Copilot `github_copilot` | CLIProxyAPI 依当前账号目录选端点，tokenswitch 精确识别启动探针，magpie 区分套餐名和权益 SKU。Server 发送前已复核短期 token、模型、端点、视觉等。新计划分别收紧探针识别和通用输出上限，同时覆盖 public/GHES 的目录隔离、旧目录撤权零生成。[账号目录](src/clients/oauth/copilot_models.rs) · [协议与撤权回环](src/proxy/forwarder/copilot_native_tests.rs) |
| Cursor `cursor_oauth`、`cursor_apikey` | OmniRoute 合并同一 SDK key 的并发换票，按活跃 h2 会话恢复工具调用，否则开新流。Server 将挂起工具 ID 绑定到原作用域并限制领取，OAuth 与 Provider 持有的 SDK key 分别管理。本轮取消与首段超时均关闭 h2 双端。保留热续接、冷重建、同名工具并发和凭据代次切换对照。[参考 h2 续接](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/executors/cursor.ts#L1335) · [按 key 合并换票](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/services/cursorApiKeyAuth.ts#L150) · [Server 会话](src/proxy/cursor/session.rs) · [h2 验收](src/proxy/cursor/lifecycle_tests.rs) |
| Grok OAuth `grok_oauth` | grok2api 的 Build 通道用语义增量推进空闲计时，排除下游背压。sub2api 分开两个限流维度。Server 在 direct 绑定账号执行，现有错误用例验证单次发送及模型权限隔离。优先改 §35.2 的时间解释。Build 空闲计时若重开，分别注入仅心跳、持续增量、下游慢读。隐藏 Web 使用另一条驱动。[参考 Build 计时](https://github.com/chenyme/grok2api/blob/8535932b0783db2033657f36e2e1a84196c4e151/backend/internal/infra/provider/cli/semantic_streamidle.go#L39) · [direct 错误回环](src/proxy/forwarder/grok_r6_tests.rs) |
| Kiro `kiro_oauth` | kiro.rs 区分 CLI/IDE origin、profileArn，从 metadata 的 stopReason 和 tokenUsage 取得结果。Server 解析 EventStream、CRC、用量与 credit。本轮两种 origin 的业务载荷均通过原用例。保留拒答、长度截断、重复累计快照、损坏 CRC 的分项验收。[参考 metadata](https://github.com/ZyphrZero/kiro.rs/blob/c37fe5afe7ee3adba836abfcee9a97aba5ea54f9/src/kiro/model/events/metadata.rs) · [Server 响应处理](src/proxy/kiro/response.rs) |
| Amazon Q `amazon_q_oauth` | 可与 kiro.rs 对照底层帧和来源，Q 的账号目录、区域、分页和撤权以自身实现核实。Q origin 的业务载荷、权威空目录及发现边界回归通过。跨区域准入需同账号两个区域的目录和实际生成分别成立。[参考 IDE 请求](https://github.com/ZyphrZero/kiro.rs/blob/c37fe5afe7ee3adba836abfcee9a97aba5ea54f9/src/kiro/endpoint/ide.rs) · [Q 专属发现](src/clients/oauth/amazon_q_runtime.rs) |
| Qoder `qoder_cosy` | qoder2api-hub 把长度和过滤投影为可辨认的 Responses 结束原因，magpie 插件另保留类型化拒答。Server 已具备三种凭据、目录撤权、有界续接和缓存别名。§35.2 的反例分别落在 COSY 解码、流式/非流式计量和续接发布，实施应保留原有单次使用、Share/用户隔离和成功工具回执。[参考拒答编码](https://github.com/shuishuipingan/qoder2api-hub/blob/2b0981c99166d681cdc8c9b38629c8c1b7306634/qoder_anthropic_web.py#L445) · [Server 续接](src/proxy/qoder_runtime.rs) · [多凭据回环](src/proxy/forwarder/qoder_http_tests.rs) |
| CodeBuddy `codebuddy_oauth`、WorkBuddy `workbuddy_oauth` | Hub 分 desktop、CLI、VSCode 的出站身份，cli2api 补 CLI 推理与目录，codebuddy2openai 可核对最小 Chat，workbuddy-switch 给出双站控制面和历史用量截断/边界去重。Server 已按产品、站点验证刷新信封，轮换凭据先落入恢复记录，历史用量扫描可标不完整。本轮复跑了刷新、截断分页和国际 CodeBuddy CLI 的四入口历史回执。其余产品/站点用各自原始回单判断缓存与累积工具参数。[cli2api 推理](https://github.com/caigee-cmd/cli2api/blob/6ed548cbd182feaec892a9a1628e30ccd1cebc8a/internal/providers/workbuddy/client.go) · [最小直连](https://github.com/HanHan666666/codebuddy2openai/blob/8804ad6a774be236c32647a08980866557d9b3dd/converter.py#L357) · [官方用量扫描](https://github.com/changexbc/workbuddy-switch/blob/22b318c1f44b335c2222e444abcc2d0f74e160f7/crates/wb-switch-core/src/modules/official_usage.rs#L403) · [Server 控制面](src/clients/oauth/codebuddy.rs) · [历史回执](src/proxy/forwarder/codebuddy_http_tests.rs#L3563) |
| Trae 国内 SOLO `trae_solo`、国内 raw `trae_raw_chat`、国际 raw `trae_raw_chat_intl` | trae2api-hub 区分 SOLO 与两站 raw，其 SOLO 图片用例依赖本机桩，聚合器可在部分缺 finish 时补 stop。Server 分开国内两个目录，国际 raw 需显式模型，严格校验终态。国内撤权与 SOLO 图片边界的现有回归通过。SOLO 图片需同账号、模型、`solo_work_lite` 的直接回执，国际 raw 保留独立鉴权和媒体验收。[Hub 图片夹具](https://github.com/shuishuipingan/trae2api-hub/blob/f7b75787680c7aded6b277aee05ddfc7fbac4ba8/test_issue_solo_images.py#L33) · [Hub 聚合](https://github.com/shuishuipingan/trae2api-hub/blob/f7b75787680c7aded6b277aee05ddfc7fbac4ba8/trae_client.py#L935) · [Server 发送前复核](src/proxy/forwarder/trae_r7_tests.rs) |
| Ollama Cloud `ollama_cloud` | 官方 daemon 注册 Chat/Responses，对工具调用仅在特定 DoneReason 下改写终态。9router 将 `/api/chat` 和 `/api/web_fetch` 分开。Server 的两个 Cloud Profile 使用 Provider key 走 Chat 桥，既有全入口工具/长度及用量回归通过。若评估 Cloud 原生 Responses，须固定直连 Cloud origin/key/模型，核对工具续轮及终态。[官方路由](https://github.com/ollama/ollama/blob/b68b112bd8868d6278250d7d4bdfafa5cbf035c8/server/routes.go#L1920) · [官方结束块](https://github.com/ollama/ollama/blob/b68b112bd8868d6278250d7d4bdfafa5cbf035c8/openai/openai.go#L380) · [Server Cloud 回归](src/proxy/forwarder/ollama_r5_tests.rs) |
| Kimi Code `kimi_code` | tokenswitch 将 `.com`、`.ai` 的授权与 API 域成对配置，magpie 有工具 schema 对照。Server 固定 `.com` 及设备身份，Claude 用 Messages/count_tokens，Codex 和 Gemini 经 Chat。K3 的稀疏顶层用量、缺报和显式零回归通过。地域、原生 Responses、只在 choice 报 usage 分别需要同地域端点、同模型输入输出证据。静态 Kimi 套餐另走 Provider key。[参考地域配置](#enhance-all-accounts-desktop-reference) · [Server 端点与模型](docs/provider/kimi-code.md) · [K3 用量回归](src/proxy/forwarder/kimi_r7_tests.rs) |
| DeepSeek 网页 `deepseek_account`、静态 key `deepseek_api` | OmniRoute 的 Web 解码拆分推理和正文。Server 的账号只接受导入，Web 会话缓存绑定凭据与 Share。已有会话返回 401 的回归保持单次生成。静态 key 的 Messages/Chat 分开走 Provider 绑定。验证网页会话生命周期时，另记创建、复用和生成次数。[参考 Web 解码](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/executors/deepseek-web/stream-format.ts) · [Server Web 会话](src/proxy/deepseek_runtime.rs) · [Web 合同](docs/provider/deepseek-web.md) |
| Bedrock `aws_bedrock`、NVIDIA `nvidia`、OpenRouter `openrouter` | OmniRoute 的 Bedrock 按 ConverseStream 的 messageStop 解码。Server 分 bearer/SigV4、CRC、guardrail 和 stop_sequence，此次复跑了上下文与停止序列用例。NVIDIA 两个 Profile 均走 Chat。OpenRouter 的 Claude/Codex/Gemini 各走 Messages/Responses/Chat，裸 CR 实际击中 NVIDIA → Messages、OpenRouter → Gemini。按实际协议回归。[参考 Bedrock](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/executors/bedrock.ts#L584) · [Server Bedrock](src/proxy/bedrock.rs) · [静态 Profile](assets/contract/provider-registry.json) |
| OpenCode Zen `opencode_zen` | zen-gate 按免费目录分流，并分别检查 Messages 和 Responses 的结束事件。Server 在公开免费通道使用有界目录、严格聚合及限定作用域的续接，无 OAuth 账号。本轮复跑终态等待干净 EOF 与帧容量的用例。共用传输层变动时保留免费模型选择、暂停及取消的回归。[参考目录](https://github.com/LAGcomcom/zen-gate/blob/58fa1b7bd98662696ff92777c3c7e4957058b111/internal/lane/catalog.go#L52) · [参考流结束](https://github.com/LAGcomcom/zen-gate/blob/58fa1b7bd98662696ff92777c3c7e4957058b111/internal/lane/stream.go#L422) · [Server 流处理](src/proxy/opencode_zen/stream.rs) |
| 20 个静态套餐 Profile | 10 个产品/区域各有 Claude、Codex。Claude 均为 Messages。Codex 的 Kimi、智谱国内/国际、百炼国内/国际走 Chat。MiniMax 国内/国际、火山北京、小米 MiMo 默认站/新加坡走 Responses。OmniRoute、9router 用于核对 origin、目录及额度。Server 在发包前锁定 origin/模型。MiniMax 与 MiMo 的新增参考样本单列研究，其余按所在区域的协议、额度来源或 `unavailable` 验收。[产品/区域表](docs/provider/api-key-coding-plans.md#L15) · [固定来源清单](assets/contract/coding-plan-source-baseline.json) · [Server 发包检查](src/proxy/provider_ops.rs#L750) |
| 隐藏 Web 与历史 Profile | Grok Web、Perplexity Web 各有 Claude/Codex 两个隐藏且可创建的 Profile。OmniRoute 的 Perplexity 协议允许替换已有文本，Server 先收齐并解析上游快照再渲染 SSE，首段延迟值得量测。其余五个隐藏项为上列两个旧 Google OAuth、三个 App 各自的 `legacy_compat`，限制为既有记录。分别核对创建策略和历史读取。[参考替换操作](https://github.com/diegosouzapw/OmniRoute/blob/443d66996d69d7ecf887fd61158404a3cca1b192/open-sse/executors/perplexity-web/protocol.ts#L136) · [Server 快照读取](src/proxy/web_session.rs#L434) · [撤回文本回归](src/proxy/forwarder/web_r7_tests.rs) |

<a id="enhance-all-accounts-order-4d8e53c"></a>

### 35.4 建议实施顺序与验收

前四项有直接的数据完整性或可用性影响，列 P1。后面三项分别依赖启用可选功能、目录声明、429 窗口组合，列 P2。表内的预期值用于将来实施后的验收。

| 顺序 | 改动边界 | 验收条件 |
| --- | --- | --- |
| 1 · P1 Qoder Responses 交付和续接 | 在 Qoder 出口先判断合法终态，再决定是否发布 `previous_response_id`。对长度/过滤按 Qoder 合同返回 `incomplete` 和相应原因。仅完成且身份匹配的工具轮可发布续接，重复终态、错 ID、坏包沿用错误路径。 | 三种凭据 × JSON/SSE。长度/过滤分别得到 `max_output_tokens/content_filter`，保留已交付正文、已观察用量。首片即结束与正文后结束各测。用不完整响应 ID 发续轮应本地拒绝、零新增生成。完整工具轮可续一次。实际 HTTP/协议错误仍报错。 |
| 2 · P1 Qoder 流式计量 | 让早期推导总数与上游显式总数可区分。可复用 Qoder 的累计归一逻辑，合并分项后统一产出日志和客户端用量。 | 四入口、三凭据、两种模式对齐。`8+0` 后单报输出 3 均记 11，一次性 `8/3/11` 结果相同。检查权威总数、显式零、缺报、重复累计帧、缓存读写及矛盾/溢出。按实际口径核对 Share 与请求日志各计一次。 |
| 3 · P1 Qoder 的 Messages 兼容输入 | 对已支持的 `thinking_delta` 读取标准 `thinking` 并兼容已有 `text`，为冲突值规定可诊断的处理。明确映射拒答与上下文截断，保留显式原因直到客户端完成转换。第 1 项提供 Responses 出口。 | 重放 §35.2 的 192 组矩阵。推理与正文各交付一次，拒答到 Chat/Messages/Gemini 分别为 `content_filter/refusal/SAFETY`，上下文截断进入长度类别。未知显式原因、半个工具调用、缺终态均不得发布正常续接。 |
| 4 · P1 SSE 行结束符 | 先修 v1internal 解包、公共协议桥，再统一原生终态和用量观察的行边界。复用有界按行解码，分别保留各路径的 terminal、EOF 与字节透传合同。 | §35.2 的 56 组全部交付原正文和唯一终态、记录总量 2 或 10。追加 CRLF 跨块、最后一个 CR、混合行尾、多行 data、UTF-8 拆包、注释、晚到用量、超预算、缺 stop、取消及下游慢读。验证原生传出字节、单次生成、日志与 Share 计量。 |
| 5 · P2 Copilot 预热模型 | 将启用了降级的候选限于已知单条用户探针，校验 beta、无工具、非 compact、`max_tokens=1` 和内容形状。复用固定模型和同账号目录复核。 | 普通句子在 1/64/常规 token 预算均使用原模型。`.` 和单块 ephemeral `Hi` 才按配置降级。普通 `Hi`、多轮、带工具、不带 beta、禁用开关、固定模型及预热模型被撤权分别验出站模型或零发送。 |
| 6 · P2 Copilot 通用输出上限 | 读取最终目标模型当前目录的正数上限，非流式 Messages 取通用与专用的有效较小值。显式超限本地 400。仅补出的默认预算可收窄，同时校验转换后的请求。缺失上限沿用当前合同。 | 重跑三原生端点和四个字段组合。上限 8 时 7/8 发送一次、9 发送零次。另测两上限先后变小、桥接源字段、缺省预算和已准备请求遇目录更新。核对生成计数与请求字段。 |
| 7 · P2 Grok direct 冷却 | 优先使用有效 `Retry-After`，其余解析 requests/tokens 各自的剩余量和 reset，按已耗尽窗口的最晚恢复时刻处理。有明确耗尽维度却缺其有效期限时，优先用有效通用 reset，其次用 60 秒兜底，同时保留其他明确耗尽维度更晚的期限。没有可判定的耗尽维度时，沿用现有有效 reset/默认值的兼容逻辑。过滤过期、负数和溢出值，保留 1 秒至 8 天限幅及账号身份代次检查。 | §35.2 的 10 个输入全部保留原 429、各一次发送。单独 tokens 耗尽或双耗尽约 300 秒，单独 requests 耗尽约 5 秒，显式 77 秒优先，无有效时间约 60 秒。追加过期值、坏值、无 remaining、刷新换代和边界。新读取不得缩短同一身份更晚的已知限制。 |

**留待同端点证据的事项**

- **静态 MiMo 与 MiniMax。** 分别固定对应区域、模型、Codex Responses Profile，采同轮流式和非流式，记录 `output_item.added`、参数增量、`arguments.done`、`output_item.done`、`response.completed` 的顺序与 item ID。用两个同名并发工具、缺 ID、冲突非空字段、正常顺序作对照。若目标端点同样丢身份或延迟参数，只在已证实的 Profile 中按非空 item ID 关联，限制保留内存和等待时间。先核对已有参数增量保留逻辑。官方 OpenAI 原生/订阅作为字节透明的阴性对照。[参考时序与工具 ID](#enhance-all-accounts-desktop-reference) · [Server 已保留非空参数](src/proxy/stream_transforms.rs#L1214) · [套餐范围](docs/provider/api-key-coding-plans.md)
- **隐藏 Grok/Perplexity Web。** 用“稳定文字、暂停、补充”和“临时文字、替换、终态”两条输入，测首段可见时间、峰值保留量和取消后释放。只有能证明某段已稳定，才适合提前交付。可被后续补丁替换的部分继续等待。两个 Web 协议独立量测。[Server 快照与交付](src/proxy/web_session.rs#L434) · [既有替换回归](src/proxy/forwarder/web_r7_tests.rs)
- **权限与产品扩展。** Kimi 的地域/原生 Responses、Ollama Cloud 原生 Responses、Trae SOLO 图片、Buddy 其他站点的缓存字段、Grok team/model 限流，分别用 §35.3 指定的账号、站点、模型、操作收集脱敏回执。每项均记录实际发包与返回，不用目录可见、相邻产品成功或本地桩代替对应的真实操作。[逐类取证条件](#enhance-all-accounts-matrix-4d8e53c) · [项目操作证据](PROTOCOL_EVIDENCE.md)

实施时按第 1–7 项分别运行正式转发入口及表内阴性对照，记录请求模型、实际模型、结束原因、生成次数和可观察用量。公共解析器变更再覆盖本节其余 Profile，以及取消、超限和刷新换代。Provider 覆盖和操作证据审计本轮通过。本节交付为研究与计划，真实订阅接受性仍按单项操作登记。

<a id="enhance-subscriptions-20261130"></a>

## 36. 七项订阅反代增强的实施与整体复核（2026-11-30）

本轮从 Server `4d8e53c` 的工作树实施 §35.4，对照 §35.1 列出的 19 个本地参考提交。§35.2 的 304 组是定位问题的修复前记录。下表列出进入仓内回归的修复后输入和可检查的结果。交付时 17 个参考仓仍在同一提交，另外两个仓的新提交见 §36.1。[修复前诊断](#enhance-all-accounts-probes-4d8e53c) · [推荐仓与账号矩阵](#enhance-all-accounts-matrix-4d8e53c) · [参考仓增量](#enhance-subscriptions-20261130-reference-refresh)

| 计划项 | 实现与验收 |
| --- | --- |
| 1 · Qoder Responses 的交付与续接 | 全球 OAuth、国内 OAuth 和 PAT 的长度、过滤结果分别交付 `incomplete/max_output_tokens` 和 `incomplete/content_filter`，保留已生成的正文和用量。首个业务帧即结束另有 12 组 JSON/SSE 回环，三种凭据的续轮均在本地返回 409，每种输入只触发一次上游生成。完成轮沿用身份、工具参数与续接的作用域检查。[正式入口](src/proxy/forwarder/qoder_http_tests.rs) |
| 2 · Qoder 计量 | 一次请求保留累计输入、输出、缓存计数和上游显式总数。首帧 8 输入、0 输出，尾帧单报 3 输出时，日志和 Share 均为一次请求、11 tokens。重复累计帧保持总数，显式 15 可以保留，显式零、缺报和溢出分别测试。[归一与聚合](src/proxy/qoder.rs) |
| 3 · Qoder Messages 输入 | `thinking_delta.thinking` 与旧 `text` 均可读取，两个非空值冲突或显式未知结束原因会报错。192 组矩阵覆盖三种凭据、Chat/Responses/Messages/Gemini、JSON/SSE 与八种上游形状。拒答经另外三个出口分别显示为 Chat 的 `content_filter`、Messages 的 `refusal`、Gemini 的 `SAFETY`。上下文或输出超限归入长度类别。[COSY 合同](docs/provider/qoder-cosy.md) |
| 4 · SSE 行结束符 | 从上游字节到语义准入、v1internal 解包、协议桥、终态与计量均能辨认 LF、CRLF、CR 和混合行尾。24 组静态路径与 32 组 IDE/Agy 回环覆盖 §35.2 的全部 56 个输入。每次一次生成、一个合法终态，请求与 Share 总量分别为 2 和 10。原生 Claude 比对完整字节，按字节切分的 UTF-8、多行 data、注释和最后一个 CR 另有回归。[静态与逐字节夹具](src/proxy/forwarder/r5_timing_tests.rs) · [两条订阅通道](src/proxy/forwarder/antigravity_native_tests.rs) |
| 5 · GitHub Copilot 预热 | 对启用降级的账号，仅已知的一条用户探针可改用预热模型。普通句子、普通 Hi、多轮、带工具、缺 beta 或较大预算沿用请求模型。旧配置与显式 Profile 各 12 组，读取实际发出的模型，含固定映射和预热模型无权调用时零发送。[探针识别](src/proxy/copilot_optimizer.rs) · [真实转发入口夹具](src/proxy/forwarder/copilot_native_tests.rs) |
| 6 · GitHub Copilot 输出上限 | 最终模型按当前账号目录约束 Chat 的两个预算字段、Responses 与 Messages 各自的预算字段。非流式 Messages 取两个有效上限的较小值，仅桥接自动补的预算可收窄。24 组原生边界用例以 8 为上限，检查 7、8 和 9 的流式、非流式发送次数与原始字段。桥接字段、目录缺限、限额顺序和准备后目录变化单独验证。[准入合同](docs/provider/copilot.md) · [目录代次测试](src/state/copilot_inference_tests.rs) |
| 7 · Grok direct 冷却 | 10 组上游 429 读取绑定账号的实际 `rate_limited_until`。仅 tokens 或两个窗口均耗尽选约 300 秒，仅 requests 耗尽选约 5 秒，有效 Retry-After 77 优先，缺失期限使用通用 reset 或 60 秒。检查相对秒、时长、绝对秒/毫秒、RFC3339、过期、溢出、无 remaining 和限幅。既有写入在同一账号锁内核对身份代次并保留更晚的限制。[回环与边界](src/proxy/forwarder/grok_r6_tests.rs) · [账号写入](src/domain/accounts/store.rs) |

<a id="enhance-subscriptions-20261130-evidence"></a>

### 36.1 有条件的能力与下一次取证

| 账号或 Profile | 本轮复核与继续条件 |
| --- | --- |
| 隐藏 Grok Web、Perplexity Web | 同一段 7,168 字节临时正文，等待服务端已保留该段后再暂停 40 ms。分别发送保留前缀并补充的终态、完全替换的终态、截断，或在暂停中取消。两种协议的两种成功输入在暂停期间均未交付正文，Grok NDJSON 的 modelResponse 以及 Perplexity 的最终快照决定客户端文字。每种输入一次生成，取消后请求预算归零。追加/替换两次本机观测的客户端首段时间为 Grok 54/49 ms、Perplexity 52/50 ms，相应请求预算高水位为 140,271/75,804 和 196,511/116,896 字节。时间含人为暂停，内存取应用的请求预算计数。相同前缀能产生两种不同的最终文本，继续等权威终态。[量测与反例](src/proxy/forwarder/web_r7_tests.rs) · [快照读取](src/proxy/web_session.rs) |
| MiMo 与 MiniMax 的 Codex Responses | 核对 China/Singapore 的两个 MiMo Token Plan origin 和 China/Global 的两个 MiniMax origin，路径均为 `/v1/responses`。在临时 Rust harness 中直接编译参考提交的两个源码文件，其参数修复模块 17 个原有测试全部通过，覆盖并发调用、空 item ID、保留非空身份、结束项后的参数和正常顺序。Server 已保留先前非空参数，并有并发工具回归。现有四个目标 Profile 均为 `live_pending`。取得同 region、origin、model 的流与非流回执后，按 item ID 分析时序，再决定是否在该 Profile 增加缓冲。[各 Profile 的固定来源](assets/contract/coding-plan-registry-manifest.json) · [参考提交与路径](#enhance-all-accounts-desktop-reference) · [Server 工具投影](src/proxy/stream_transforms.rs) |
| Kimi Code、Ollama Cloud | Kimi 区域域名与设备授权必须成对取证，原生 Responses 还需同模型独立请求。Ollama 本地 daemon 的云端分支采用 challenge 签名，Cloud key 直连的 Responses 仍需要该端点回执。保留各自已验证的客户端桥接、模型与计量边界。[条件研究](assets/contract/r7-conditional-research.json) · [Cloud 账本与工具回归](src/proxy/forwarder/ollama_r5_tests.rs) |
| Trae、CodeBuddy/WorkBuddy、Grok | Trae SOLO 图片需该通道实际接收并理解输入。Buddy 现有国际站官方 CLI 三条历史回执支持将缓存命中归于输入，其他产品、站点和出站身份需要各自回执。Grok 的 team/model 调度需同一 direct 账号跨模型的限流与成功对照，并独立确认 Build。当前均沿用原能力边界。[Trae](assets/contract/r6-trae.json) · [Buddy 历史回执](#enhance-subscriptions-buddy-usage) · [Grok 操作矩阵](assets/contract/r6-grok.json) |
| 其余账号和公开入口 | Claude OAuth/key/bearer、Codex OAuth/key、Gemini key、Cursor 两类凭据、Kiro/Amazon Q、DeepSeek Web/API、Bedrock、Zen 及其他静态套餐继续走各自的推理、取消、终态和身份合同。退役 Gemini CLI 及旧 Profile 维持其数据可读范围。逐类源码、对照仓、保留条件见 §35.3，覆盖检查按 23 类账号、29 个 ProviderType 和 61 个 App 组合对账。[逐类对照](#enhance-all-accounts-matrix-4d8e53c) · [生成的覆盖矩阵](docs/provider/coverage.md) |

<a id="enhance-subscriptions-20261130-reference-refresh"></a>

**交付时的参考仓增量**

- 桌面 tokenswitch 从 `e716d8d831e4` 前移 23 个提交至 `f625bd493df3`。其 `src-tauri/src/live/project/agy.rs` 第 47 行起将第三方网关和模型投影到本机 CLI 配置，`src-tauri/src/services/subscription_agy.rs` 的 `get_agy_subscription_quota` 在网关启用时跳过本机 `/usage`。Server 的 Agy 按绑定账号读取 `retrieveUserQuotaSummary`，模型目录独立查询。此次增量也未修改 §35 使用的 Copilot 预热识别、工具参数时序或 Kimi OAuth 地域实现。[快照归属](SOURCE_PROVENANCE.json) · [Server 的 Agy 项目与额度](docs/provider/antigravity-oauth.md)
- magpie 从 `069cbe3421e0` 前移 38 个提交至 `8826770d4be9`。新增的 `StreamOff` 针对中继端点只响应非流式请求的情况，发送一次整包请求，收到成功响应后再构造客户端事件。一个订阅端点若出现同类挂起，应先在同账号、模型和端点取得流与非流对照，并测首段延迟、峰值内存和取消。[参考转换](https://github.com/yetone/magpie/blob/8826770d4be96a5f6529d04666706cd40361a2e0/internal/gateway/stream_off.go#L29) · [参考回归](https://github.com/yetone/magpie/blob/8826770d4be96a5f6529d04666706cd40361a2e0/internal/gateway/stream_off_test.go#L116) · [Server 流式回环](src/proxy/forwarder/r5_timing_tests.rs)
- 同一 magpie 增量区分插件报告的工具步骤估算和实际可结算用量，也区分 WorkBuddy 套餐重置与跨周期有效的附加 credits。Server 的 Cursor 已标记本地估算 `usageEstimated`，缓存读写作为未知。WorkBuddy 已分别记录官方请求 credits 和资源包失效时间。若评估某一站点的额外积分归属，应对齐该账号重置前后的套餐余量、逐批次失效时间与官方请求明细。[估算与实测混合的对照](https://github.com/yetone/magpie/blob/8826770d4be96a5f6529d04666706cd40361a2e0/internal/gateway/estimated_usage_test.go#L50) · [跨周期额度样本](https://github.com/yetone/magpie/blob/8826770d4be96a5f6529d04666706cd40361a2e0/internal/provider/pace_outlasts_test.go#L18) · [Cursor 用量](docs/provider/cursor.md#L93) · [WorkBuddy 额度](docs/provider/workbuddy-oauth.md#L35)

<a id="enhance-subscriptions-20261130-checks"></a>

### 36.2 整体 review 与验证范围

已核对 Qoder 只有完整且身份匹配的响应能发布续接，其他 Driver 保留原有 Chat 过滤映射。公共解帧按完整事件处理 UTF-8，透传字节和工具补丁的暂存纳入请求内存预算。Copilot 在源字段与最终协议分别验预算，再次检查目录和认证身份。Grok 的新 reset 选择仅在 direct OAuth 429 生效。各供应商的恢复路径、已取消请求和 Share 计量与已有负例一起回归。[Qoder 续接](src/proxy/forwarder/qoder_http_tests.rs) · [传输边界](src/proxy/sse_transport.rs) · [Copilot 目录](src/state/copilot_inference_tests.rs) · [Grok 限流](src/proxy/grok.rs)

复核时单独让上游保持连接。字段分别以 LF、CRLF 结束，再发送一个 CR 作为空行，修正前两种输入都要等下一块数据才交付。现在空行的 CR 即可派发事件，迟到的 LF 可按原字节转出，下一帧单独计算大小。Chat 原始帧恰好达到大小上限时须等一个字节或 EOF，以判定可选的 LF 会不会超限。Gemini 正式入口的回环等到客户端看见首段才允许上游发送尾段，另核对异常终态与实际用量。[增量解码](src/proxy/sse_transport.rs) · [Chat 原始帧](src/proxy/openai_chat_compat.rs) · [Gemini 分段回环](src/proxy/forwarder/r5_timing_tests.rs)

| 验证对象 | 本地结果 |
| --- | --- |
| `4d8e53c` 加本轮反代改动的隔离副本 | Rust **4,983 通过、0 失败、7 忽略**。含库 4,840 项、main 1 项、API 合同 140 项、其余两个集成各 1 项。严格 Clippy 通过。一次并行构建中，内核因内存不足终止 rustc。最终结果来自错峰重跑，使用 `-j1`、关闭增量编译及 64 MiB Rust 线程栈。隔离副本的 `src/` 差分 Git blob ID 为 `06ab5679afd14bbabfb1194d50269048547d94c5`。[转发回归](src/proxy/forwarder/r5_timing_tests.rs) · [Qoder 三类凭据矩阵](src/proxy/forwarder/qoder_http_tests.rs) |
| 含并行 Share 金额与 SQLite 修改的实际工作树 | `cargo test -j1 --offline --locked --no-fail-fast -- --test-threads=4` 共 **4,980 通过、5 失败、7 忽略**。库测试 4,837 通过，5 个失败均在库内。main 1 项、API 合同 140 项、Cursor 夹具与租约合同各 1 项通过。[API 合同](tests/api_contract.rs) · [Cursor 夹具](tests/cursor_fixtures.rs) · [租约合同](tests/us04_lease_payload_contract.rs) |
| 实际工作树的后端审计 | 2,218 项 Node 审计、13 项 smoke 脚本单测通过。另复核 Phase 0 的 19 个 writer 并通过 6 项专项测试。`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check` 及覆盖 `include!` 文件的 rustfmt 通过。§35–36 的 44 个去重外仓源码链接已按本机 Git 提交对象、文件和行号核对。[Provider 覆盖](docs/provider/coverage.md) · [写入清单](assets/contract/provider-writer-inventory.json) |
| 实际工作树的本地服务 | 预编译服务后在独立临时配置和 127.0.0.1 端口启动。健康、版本、Web 根路径、离线初始化、密码登录、当前身份、API token 轮换及登录、创建 Provider 和创建 Share 共 **10/10** 通过。根路径返回 HTTP 200，脚本退出后确认端口关闭、配置目录清理。[本地 HTTP smoke](scripts/smoke/smoke-local.sh) |

五个失败分别为 DeepSeek 缓存会话恢复的额度准入返回 `429 value_quota_busy`，历史写入夹具期望 SQLite schema 10、实际为 11，中断请求的迟到完成回执未触发结算，重置券争议账本的 2,000 万 picos 仍在待定金额中，以及试用额度的第二笔结算后镜像为 4,000 万 picos、期望 3,000 万。[DeepSeek 额度准入](src/proxy/forwarder/value_quota_tests.rs) · [历史写入](src/repository/server_sqlite/history_tests.rs) · [金额账本](src/repository/server_sqlite/value_quota.rs) · [试用额度](src/state/share_value_quota.rs)

在实际工作树的临时副本中仅反向移除本轮反代 Rust 差分，保留其他并行改动。用单线程独立运行上述五个测试，**5/5 复现**，每个测试的错误消息和断言值与实际工作树一致。重新应用差分后，`src/`、`tests/` 和 Cargo 构建文件共 554 个输入逐字节还原。验证期间并行额度提交 `5a00c12` 进入本地分支，实际工作树的这批输入保持同一摘要。全仓这五项仍待额度结算与迁移工作处理。[账本回归](src/repository/server_sqlite/value_quota.rs) · [Share 准入回归](src/proxy/forwarder/value_quota_tests.rs)

离线发布检查在实际仓和隔离副本均得到 `decision=blocked`、`verificationState=blocked_inputs`、`failures=0`。8 项真实输入缺失，部署检查关闭，脚本因 `RUN_TESTS=0` 将内嵌测试标为跳过。本地后端回归独立执行。操作证据索引仍为 **233 条夹具、9 条历史、0 条 live**，订阅可用性按账号、站点、模型和操作保留 `live_pending`。[发布检查](scripts/release-readiness.sh) · [操作证据](assets/contract/provider-conformance-evidence.json)
