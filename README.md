<h1 align="center">tokenswitch-client</h1>

<p align="center"><strong>一个无桌面依赖的 code-agent token server，为 Claude、Codex、Gemini 及 tokenswitch 供应商提供 Web 管理、反代转发和 share/router 联通能力。</strong></p>

<p align="center">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-async-000000?style=flat-square&logo=rust">
  <img alt="Apps" src="https://img.shields.io/badge/Claude%20%2F%20Codex%20%2F%20Gemini-proxy-2563eb?style=flat-square">
  <img alt="Runtime" src="https://img.shields.io/badge/runtime-binary%20%2B%20web-16a34a?style=flat-square">
  <img alt="Storage" src="https://img.shields.io/badge/storage-JSON-0f766e?style=flat-square">
</p>

<p align="center">
  官网 <a href="https://tokenswitch.org"><strong>tokenswitch.org</strong></a> ·
  系统文档 <a href="https://docs.tokenswitch.org"><strong>docs.tokenswitch.org</strong></a> ·
  Router <a href="https://github.com/Xiechengqi/tokenswitch-router"><strong>tokenswitch-router</strong></a>
</p>

`tokenswitch-client` 是独立维护的 server 产品，不是桌面仓库的运行模式或整仓 fork。当前产品需求、API、运行时契约和 Web UI 均由本仓库维护，构建与运行不读取外部源码。历史改编工作的来源和 MIT 归属见 [`SOURCE_PROVENANCE.json`](SOURCE_PROVENANCE.json) 与 [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)。

当前仓库只维护 server 运行路径：HTTP API、静态 Web UI、本地 JSON store、反代转发、router/share tunnel 和真实验收脚本。不迁移 Tauri window/tray/updater/deeplink、Claude Desktop profile 写入、MCP、skills、session manager 和桌面安装资产。

## 在系统中的位置

Token 路由交易系统有三个角色、两个运行时组件：**Client**（本仓库 `tokenswitch-client`）、**Router** 与 **Client / Share Market**（后两者同为 `tokenswitch-router` 进程）。

管理面链路：

```text
browser / operator
  -> tokenswitch-client :15721
  -> Web UI / control plane / health
```

数据面链路：

```text
Claude / Codex / Gemini client
  -> Router Share URL / signed Gateway route
  -> tokenswitch-router
  -> signed ingress over SSH reverse tunnel
  -> tokenswitch-client Share binding
  -> provider adapter / bound account
  -> upstream provider or OAuth backend
```

`:15721` **不对外提供推理 API**。完整架构见 [`docs/architecture/overview.md`](docs/architecture/overview.md)。

## 特性

- **管理面**：setup、password / API token 登录和 router 邮箱验证码登录；Web UI 覆盖 provider、account、share、usage、router、backup、diagnostics。
- **多协议反代**：Claude Messages、Codex Chat Completions / Responses（双向互转）、Gemini `/v1beta/*`、OpenAI-compatible `/v1/models`；已接入 OpenRouter、Ollama、Nvidia、DeepSeek、SubRouter、OpenCode Go 等 preset。
- **Server-native OAuth**：Claude / Codex（Device + CLI PKCE）/ Gemini / Antigravity / Cursor / Copilot / Kiro / Grok / Kimi / Qoder 的登录、刷新、profile 与 quota，全部在 Server 侧完成，无桌面依赖。
- **显式绑定，不做故障转移**：Managed OAuth Provider Bundle 必须显式绑定账号；请求不按占用、quota、cooldown、并发或错误切换账号，首个 401 只在原账号强刷并重放一次。
- **Router 集成**：installation register、client tunnel、share tunnel、share batch sync、Router Share request log sync、pending share edit pull/ack/事件监听；ingress 新鲜度采用非对称窗口（≤30s 前签发、≤5s 未来）。
- **用量计量**：记录完整 request lifecycle、Provider Bundle/Surface、Share/用户、实际上游模型、重试、延迟与 Token 观测状态，通过 Server-native REST 提供聚合、筛选、明细和 cursor 分页。不计算 Provider 账单或操作钱包。显式协商 Share v10 后，可用 Router 冻结价目执行纯 USD 等值配额；必须使用已提交的 SQLite 权威库，缺价／缺用量拒绝金额模式。详见 [金额额度边界](docs/share/value-quotas.md)。
- **持久化安全**：JSON 写入使用 temp file fsync + atomic rename + 父目录 fsync；凭据以 XChaCha20-Poly1305 加密；`/api/backup` 支持创建、列出、恢复，恢复前自动 pre-restore 快照。
- **可观测**：`/web-api/events` 认证 SSE 推送 Usage/Share/tunnel 事件；`/metrics` 暴露 Prometheus 指标；`version --json` 与 `/version` 输出版本、commit、build time、target、profile、rustc 和 dirty 状态。

## Code Agent 反代支持

`tokenswitch-client` 聚焦 **Claude Code / Codex CLI / Gemini 格式 API（Agy CLI 方向）** 三类客户端入口。下表路径全部相对于同一个 Router Share URL。

| Code Agent | 反代入口 | 状态 | 说明 |
| --- | --- | --- | --- |
| **Claude Code** | `POST /v1/messages` | ✅ Native | Anthropic Messages 原生转发；支持 Claude/Codex/Gemini/OpenRouter 等跨协议 adapter |
| **Codex CLI** | `POST /v1/responses`、`GET /v1/responses` (WebSocket)、`POST /v1/chat/completions`、`POST /v1/images/generations`、`POST /v1/images/edits` | ✅ Native | Responses/Chat 互转；Device + CLI OAuth；Images/Responses Cloudflare 心跳与持久化 capability URL；有界 WS cache 与提交前 HTTP/SSE fallback |
| **Gemini 格式 API** | `POST /v1beta/*` | ✅ Native | Gemini Generative API 与 `GET /v1beta/models`；Agy CLI 客户端的真实接受性仍待独立验收 |
| **OpenAI-compatible** | `GET /v1/models`、`GET /models` | ✅ Native | 模型列表与 OpenAI-compatible 探测 |
| **Antigravity IDE** | 经 provider 预设映射到 Claude/Gemini 接口 | 🧪 Experimental | OAuth、模型、tier/search contract 已接入；无独立 `/antigravity/v1*` 路由组，待真实验收 |
| **Cursor** | 作为 Claude/Codex/Gemini 上游桥（非 IDE MITM） | 🧪 Experimental | OAuth CLI / API Key SDK 双 rail；固定单凭据、官方 endpoint discovery，待分轨真实验收 |
| **GitHub Copilot** | 作为 Claude/Codex/Gemini 上游桥 | 🧪 Experimental | token exchange、model/quota 与三 Surface bridge 已 fixture-verified，github.com/GHES 待真实验收 |
| **Kiro** | 作为 Claude/Codex 上游桥 | 🧪 Experimental | CodeWhisperer、profile/region、model/quota、EventStream 已 fixture-verified，待真实验收 |
| **DeepSeek Account** | 作为 Claude 上游桥 | ⚠️ Planned | 账密协议桥与 PoW 已接线；Codex/Gemini 路径仍为 skeleton |
| **Qoder / COSY** | 作为 Claude/Codex/Gemini 上游桥（非 IDE MITM） | 🧪 Experimental | Global/CN、Device/PAT、COSY 签名与三协议 bridge 已 fixture-verified，真实验收待完成 |
| **Cline / OpenCode / Trae / Windsurf / Zed** | — | ❌ 不支持 | server 产品边界不覆盖这些 IDE 专属 MITM 或插件生态 |

能力分级：`✅ Native` = 静态 adapter contract 已覆盖且属主线验收对象；`🧪 Experimental` = 完整合同已接线但仍缺对应真实账号/区域验收；`⚠️ Planned` = 转发/签名仅部分接线；`⚠️ Fallback` = skeleton 或 manual import 路径；`❌` = 未实现。详见 [`docs/provider/regression-matrix.md`](docs/provider/regression-matrix.md)。

> **产品边界**：不依赖 Tauri 桌面运行时，**不提供 Claude Code 热切换**（需重启 CLI 使 provider 变更生效）；提供 Server-native OAuth、share/router 隧道、Web 管理面、remote usage 同步与多租户 share binding。

### 供应商 × App 能力矩阵（摘要）

| 供应商类型 | Claude | Codex | Gemini | 能力 |
| --- | :---: | :---: | :---: | --- |
| Claude API / Auth / OAuth | ✅ | — | — | Native |
| Codex / OpenAI OAuth | ✅ | ✅ | — | Native |
| Gemini API Key | ✅ | ✅ | ✅ | Native |
| OpenRouter / Ollama / Nvidia / DeepSeek API | ✅ | ✅ | ✅ | Native |
| Antigravity / Agy OAuth | 🧪 | — | 🧪 | Experimental（经预设映射，live-unverified） |
| Cursor OAuth / API Key | 🧪 | 🧪 | 🧪 | Experimental（CLI/SDK 分轨、官方 endpoint discovery，live-unverified） |
| AWS Bedrock | ⚠️ | ⚠️ | ⚠️ | Planned（SigV4 合同已生成） |
| GitHub Copilot | 🧪 | 🧪 | 🧪 | Experimental（三 Surface fixture-verified，live-unverified） |
| Kiro OAuth | 🧪 | 🧪 | — | Experimental（Claude/Codex fixture-verified，live-unverified） |
| DeepSeek Account | ⚠️ | — | — | Planned（仅 Claude） |
| Kimi Code | ✅ | ✅ | ✅ | Native contract（固定账号，live-unverified） |
| Qoder OAuth | 🧪 | 🧪 | 🧪 | Experimental（固定账号与三 Surface contract，live-unverified） |

完整 provider 类型与 preset 覆盖见 [`docs/provider/coverage.md`](docs/provider/coverage.md)；运行时矩阵可通过 `GET /api/provider-matrix` 获取。

旧 `gemini_cli` OAuth 已退役，只保留历史数据读取，不再创建、导入、登录、刷新或推理；使用 Agy 需显式创建 `agy_oauth` 账号并重新绑定，不自动迁移旧凭据。Antigravity/Agy 增强优先 Gemini 原生 API，保留已有 Claude 兼容，不新增 OpenAI 入口，见 [当前合同](docs/provider/antigravity-oauth.md)。

## 快速开始

```bash
cargo run -- --host 0.0.0.0 --port 15721
# 打开 http://127.0.0.1:15721 完成 setup
```

完整初始化方式（Web / API / CLI）、远程 OpenAI CLI OAuth、常用命令与本地验证步骤见 [`docs/guide/getting-started.md`](docs/guide/getting-started.md)。

提交前的最小验证：

```bash
cargo fmt -- --check
cargo check --all-targets
cargo clippy --all-targets -- -D warnings
RUST_MIN_STACK=67108864 cargo test
scripts/static-checks.sh
```

## 部署

```bash
cargo build --release
sudo install -m 0755 target/release/tokenswitch-client /usr/local/bin/tokenswitch-client
```

systemd unit 位于 `deploy/tokenswitch-client.service`，默认使用 `/var/lib/tokenswitch-client` 作为配置目录。`main` push 自动更新双架构 `latest` Release；需要 Router 固定安装版本时，可手动执行 Commit Release workflow，以 Commit 前 7 位发布不可变 Release。Docker、完整 GitHub Actions 发布流程与生产注意事项见 [`docs/guide/deployment.md`](docs/guide/deployment.md)。

## 配置

默认配置目录为 `~/.tokenswitch-client`，可用 `--config-dir` / `TOKENSWITCH_CLIENT_CONFIG_DIR` 覆盖。常用参数：

| 领域 | 配置 |
| --- | --- |
| 监听地址 | `--host` / `TOKENSWITCH_CLIENT_HOST`，默认 `127.0.0.1` |
| 监听端口 | `--port` / `TOKENSWITCH_CLIENT_PORT`，默认 `15721` |
| 配置目录 | `--config-dir` / `TOKENSWITCH_CLIENT_CONFIG_DIR` |
| 日志级别 | `--log-level` / `TOKENSWITCH_CLIENT_LOG`，默认 `info` |

**全部**配置项、环境变量和 Provider 存储格式迁移见 [`docs/guide/configuration.md`](docs/guide/configuration.md)；数据文件布局与加密方式见 [`docs/architecture/storage.md`](docs/architecture/storage.md)。

数据目录中的文件可能包含 token、secret 或账号信息，**不能提交到 git**。

## Router 联调

setup 时填入 Router API base 即可完成 `register → owner bind → client tunnel claim`。完整联调步骤、验收重点、相关 API 与排障见 [`docs/guide/router-integration.md`](docs/guide/router-integration.md)。

## API 入口

常用健康与管理入口：`GET /health`、`GET /ready`、`GET /metrics`、`GET /version`、`GET /api/setup/status`、`POST /api/setup/bootstrap`、`POST /api/auth/login`、`GET /api/providers`、`GET /api/accounts`、`GET /api/shares`、`GET /api/router/tunnels`、`GET /api/backup`、`GET /web-api/events`、`GET /web-api/usage/*`。

Usage 查询使用 `[fromMs, toMs)`，明细范围最多 32 天；趋势接口单次最多返回 2,000 个时间桶。

Router Share URL 下的反代入口：`POST /v1/messages`、`POST /v1/chat/completions`、`POST /v1/responses`、`POST /v1beta/*`。

完整接口以 `src/api/mod.rs` 的 `app_router()` 定义为准。

## 文档

全部文档的索引、权威性标记与状态见 **[`docs/README.md`](docs/README.md)**。

常用入口：

- [架构总览](docs/architecture/overview.md) · [Router 契约](docs/architecture/router-contract.md) · [存储](docs/architecture/storage.md)
- [快速开始](docs/guide/getting-started.md) · [配置参考](docs/guide/configuration.md) · [部署](docs/guide/deployment.md)
- [Provider 覆盖](docs/provider/coverage.md) · [回归矩阵](docs/provider/regression-matrix.md)
- [Share 访问策略](docs/share/access-policy.md)
- [协议证据策略](PROTOCOL_EVIDENCE.md) · [第三方声明](THIRD_PARTY_NOTICES.md) · [开发约定](AGENTS.md)
