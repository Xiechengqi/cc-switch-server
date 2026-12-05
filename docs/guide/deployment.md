# tokenswitch-client 部署说明

`tokenswitch-client` 目标是单 binary + config dir 长期运行。

## GitHub Release 通道

Release CI 使用共享的 AMD64/ARM64 musl 构建流程，并为每个 binary 同时发布 `.sha256`：

- `main` 每次 push 触发 `Publish latest server release`，只更新可变的 `latest` tag/Release。并发发布会串行化，发布前再次确认 Commit 仍是 `main` HEAD，避免旧任务把 `latest` 倒退。
- `Publish immutable server commit release` 只可手动触发，输入 `main` 历史中的 7-40 位 Commit ID。工作流解析完整 SHA，以前 7 位作为 tag、Release 名称与下载版本；已有 tag/Release、7 位前缀冲突或资产不完整都会失败，绝不覆盖已有 Commit Release，也不会修改 `latest`。

Router 可以继续用默认 `latest` 安装，也可以在 Settings 中选择已手动发布的 7 位 Commit Release。Commit Release 是新安装时的兼容性 pin，不改变本 Server 管理端的一键自升级策略；自升级仍从 GitHub `latest` 获取目标版本。

## 本地验证

静态受限场景（不编译、不部署、不启动服务）：

```bash
scripts/static-checks.sh
```

完整本地验证：

```bash
node scripts/audit/audit-provider-coverage.mjs --check
node scripts/audit/audit-ui-provider-matrix.mjs --check
node scripts/audit/audit-proxy-bridge-contract.mjs --check
cargo check --all-targets
cargo clippy --all-targets -- -D warnings
scripts/audit/validate-local.sh
scripts/smoke/smoke-local.sh
MODE=binary scripts/smoke/deployment-smoke.sh
RUN_TESTS=1 RUN_REAL=0 RUN_DEPLOYMENT_TESTS=1 scripts/release-readiness.sh
```

`RUN_TESTS=0` 仅用于负向审计：脚本会记录 `local-contracts-unverified`，输出 `decision=blocked` 并以状态码 `1` 退出；不得将其作为本地合同或发布验收通过证据。

`validate-local.sh` 固定执行：

```bash
export RUST_MIN_STACK="${RUST_MIN_STACK:-67108864}"
cargo fmt --check
cargo check
node scripts/audit/audit-provider-coverage.mjs --check
node scripts/audit/audit-ui-provider-matrix.mjs --check
node scripts/audit/audit-proxy-bridge-contract.mjs --check
cargo test
```

## CLI 运维命令

`tokenswitch-client` 无子命令时默认启动 HTTP server；也可以显式使用 `serve`：

```bash
tokenswitch-client serve --host 0.0.0.0 --port 15721
```

部署前或排障时优先使用只读命令：

```bash
tokenswitch-client config path
tokenswitch-client config print
tokenswitch-client config validate
tokenswitch-client doctor
```

`config print` 只输出脱敏摘要。`config validate` 和 `doctor` 不启动 HTTP server、router 注册、SSH tunnel 或后台监听器。需要同时检查端口可绑定时使用：

```bash
tokenswitch-client doctor --check-port
```

## 远程关闭与 resume

Router 首页 Client 卡片的「运维」菜单提供「重启」和「关闭」：

- **重启**：权限与「升级」相同（未出租时为 Client 所有者，出租期间为租户）。Client 按当前部署方式（systemd / OpenRC / 容器 / 独立进程）重启自身；已下载未生效的升级会随本次重启生效。
- **关闭**：只有已验证的 Client 所有者和 Router 所有者可用，出租中的 Client 任何人都不能关闭（Client 端以 `workspace_leased` 拒绝）。Client 处理完进行中的请求后退出，并保持停止：systemd 单元会 `disable`，OpenRC 服务移出 default runlevel。

关闭时 Client 在数据目录写入 `shutdown-latch.json`，记录发起人角色、原因和启动方式。只要该文件存在，任何方式拉起的进程（Docker 重启策略、守护脚本、主机重启）都只会驻留等待，不监听端口、不建隧道、不访问 Router。重新启动：

```bash
tokenswitch-client resume              # 清除闩锁并按原方式启动
tokenswitch-client resume --no-start   # 只清除闩锁，自行启动
tokenswitch-client --config-dir /path/to/data resume
```

未指定 `--config-dir` 时，`resume` 依次查找默认数据目录、`/var/lib/tokenswitch-client` 和 `/data/tokenswitch-client`。systemd / OpenRC 会被重新启用并重启；容器内会结束驻留进程，由重启策略重新拉起，否则需手动 `docker start`。

## CLI 初始化

服务未启动 HTTP 时，可直接写 `server.json`：

```bash
tokenswitch-client init \
  --owner-email owner@example.com \
  --router-url https://sgptokenswitch.cc \
  --password-stdin
```

远程 HTTP 初始化（无需鉴权）：

```bash
scripts/bootstrap/server-init-http.sh
```

本机 CLI 初始化：

```bash
scripts/bootstrap/server-init-local.sh
```

服务启动后若尚未 setup，日志会打印浏览器、curl bootstrap、CLI init 三种方式的完整示例命令。

## systemd

参考 `deploy/tokenswitch-client.service`。生产环境建议显式设置：

- `--host 0.0.0.0`
- `--port 15721`
- `--config-dir /var/lib/tokenswitch-client`
- `--web-dist-dir /opt/tokenswitch-client/web-dist`

常用命令：

```bash
sudo install -m 0755 target/release/tokenswitch-client /usr/local/bin/tokenswitch-client
sudo install -m 0644 deploy/tokenswitch-client.service /etc/systemd/system/tokenswitch-client.service
sudo systemctl daemon-reload
sudo systemctl enable --now tokenswitch-client
sudo journalctl -u tokenswitch-client -f
```

升级和回滚：

1. 停止服务：`sudo systemctl stop tokenswitch-client`
2. 备份旧 binary：`sudo cp /usr/local/bin/tokenswitch-client /usr/local/bin/tokenswitch-client.bak`
3. 安装新 binary 并启动：`sudo install -m 0755 target/release/tokenswitch-client /usr/local/bin/tokenswitch-client && sudo systemctl start tokenswitch-client`
4. 如需回滚：`sudo cp /usr/local/bin/tokenswitch-client.bak /usr/local/bin/tokenswitch-client && sudo systemctl restart tokenswitch-client`

Web 管理端的一键升级使用同文件系统 staging 和持久 rollback：

- staging：`/usr/local/bin/.tokenswitch-client.new`
- rollback：`/usr/local/bin/tokenswitch-client.bak`
- 任务状态：`<config-dir>/upgrade-state.json`

release binary 和 checksum 下载请求使用目标 commit 作为 cache key。下载后必须通过 release `.sha256`、`--help`、staged binary `version --json` commit 校验和 `doctor --startup-contracts-only` 只读启动契约预检，全部成功后才允许停止当前服务，避免 mutable `latest` CDN 返回上一版资产或带有不完整 Provider/Web Session registry 的 binary 进入替换阶段。该 doctor 模式只读取并验证 embedded registry 与既有 config/providers/accounts/shares/usage/tunnels，重建内存 runtime index；不检查目录可写性、不绑定端口、不写回状态。

在 cgroup v2 有限内存环境中，staged binary 预检前还要求 memory limit 至少 96 MiB、working-set headroom 至少 32 MiB；不满足时以 `resource_preflight_failed` 在旧进程仍运行时拒绝升级。Client 在核算前 best-effort 释放已经完成 `fsync` 与 checksum 的 staged binary 文件页，并按 `memory.current - memory.stat:inactive_file` 计算 working set，避免把可回收的下载/checksum 页缓存误报为 `0 MiB` 余量；失败诊断同时列出 limit、current 与 inactive_file。历史 `memory.events` 中存在 `oom_kill` 只产生 warning。systemd 部署通过独立 transient helper 原子替换 binary，重启后检查 `/version` 的 commit；`activating` 视为启动中，只有明确的 `failed`/`inactive`/`dead` 或 replacement 子进程已退出才提前失败，其他情况等待健康检查 deadline。检查失败会恢复 rollback。standalone 模式只终止当前 PID，不使用进程名全局 kill。容器内默认禁用一键升级，必须发布并部署新 image。

普通重启与升级替换分开执行：systemd 部署通过延迟 transient unit 调用 `systemctl restart --no-block`；standalone/nohup 部署启动独立 helper，终止当前 PID 后从 `/proc/self/exe` 对应的实际 binary 路径恢复原启动参数。替代进程将 stdout/stderr 写入 `<config-dir>/log/server.log`，不依赖 `/usr/local/bin` 或 `/var/log` 权限；helper 自身输出写入 `<config-dir>/log/restart-helper.log`。管理页同时以 PID 和 `processInstanceId` 判断重启完成。

replacement helper 会把最后一次本机 `/version` probe 的连接、HTTP、JSON 或 commit mismatch 原因和 rollback 结果写入任务日志，并持久化 `failureCode`、`stage`、可选 `exitCode` 与最多 4096 字节的单行 `diagnostic`。Client Tunnel 在进程替换期间可能短暂返回 Router 404/503；Web 会持续按原 task ID 恢复 status，只有 replacement commit 通过校验才 reload，回滚则显示 failed 和 helper 诊断。Router 对同一目标 commit 在两个不同 installation 上出现 `startup_contract_preflight_failed` 或 `replacement_exited` 时打开 rollout circuit，拒绝继续批量重试；下载、网络、checksum、资源余量和单纯健康检查超时不会触发这个确定性熔断。

Client Tunnel 下所有非登录类 `/web-api/*` 都由 Router 先做 owner/admin 鉴权。SSE 使用带 `Authorization` 的 fetch stream，不允许把 access token 放入 query string。

Client/share SSH tunnel 通过签名的 `/v1/tunnels/lease/renew` 在原连接上续期。正常 lease 到期不会重建 SSH 或短暂删除 public route；续期网络错误和 Router 5xx 会保留当前连接并重试，只有身份、lease 或 route 归属等终态拒绝才回退到重新申请 lease。部署时应先升级 Router，再升级 Server；Server 遇到尚未支持续期接口的旧 Router 会按终态错误回退到旧的重连流程。

## Docker

示例：

```bash
docker build -t tokenswitch-client .
docker run -d --name tokenswitch-client \
  -p 15721:15721 \
  -v tokenswitch-client-data:/data/tokenswitch-client \
  tokenswitch-client
```

需要把 Agy 换码凭据编入镜像的发布方可将已获分发许可的凭据存放在构建上下文外的文件中。BuildKit 将它挂载到 Rust 构建步骤，文件摘要使密钥轮换后的镜像重新编译。凭据可从发行二进制恢复。[Agy 发布配置](../provider/antigravity-oauth.md#发布与部署)

```bash
agy_secret_file=/path/to/distributable-agy-secret
docker buildx build --load -t tokenswitch-client \
  --secret "id=agy_client_secret,src=$agy_secret_file" \
  --build-arg "AGY_BUNDLE_SHA256=$(sha256sum < "$agy_secret_file" | cut -d' ' -f1)" .
```

容器健康检查应访问宿主暴露的 `/health`，或在编排系统里配置 HTTP healthcheck：

```yaml
healthcheck:
  test: ["CMD", "curl", "-fsS", "http://127.0.0.1:15721/health"]
  interval: 30s
  timeout: 5s
  retries: 3
```

## Client/Router Share 联调

在 server 已启动并登录拿到 bearer token 后：

```bash
TOKENSWITCH_CLIENT_TOKEN=... \
SERVER_URL=http://127.0.0.1:15721 \
SHARE_ID=share-id \
scripts/smoke/router-share-smoke.sh
```

脚本只通过 Server/Router HTTP API 探测，不修改 Router、Server 或其他仓库代码。

## TLS/反代

建议外层使用 Caddy/Nginx/Cloudflare Tunnel 终止 TLS，再反代到 `127.0.0.1:15721` 或内网地址。`router` tunnel 暴露的 public URL 与本机管理入口可以并存，但生产管理入口必须使用强密码和最小暴露面。

Codex OAuth 的普通 Responses SSE 和 Images 穿过 Nginx/Cloudflare 时，反代必须流式透传源站 Body并关闭响应缓冲。Nginx 至少应对这些路径设置 `proxy_buffering off`、`proxy_cache off`，并让 `proxy_read_timeout` 高于 Server 的上游 idle timeout；不要依赖把超时设得很短来发现断流。Cloudflare Worker 不能调用 `.text()`、`.json()` 或 `.arrayBuffer()`，必须直接返回上游 `ReadableStream`，并确认约 15 秒一次的 SSE comment/JSON 空白能立即 flush。普通文本 keepalive 只在首个业务或终态事件已提交后启动，不会掩盖首包前真实错误，也不会延长 Server 对上游的 first-event/idle deadline。Server 会固定 Responses 下游的 `Content-Type`、`Cache-Control: no-store, no-cache, must-revalidate, no-transform`、`X-Accel-Buffering: no` 与 `X-Content-Type-Options: nosniff`，中间层不得覆盖或重新压缩/聚合这些小帧。

`TOKENSWITCH_OUTBOUND_HTTP2_KEEPALIVE_ENABLED=1` 只适合在已确认 OpenAI 出站协商 HTTP/2、且真实长链路存在中间网络静默回收时灰度启用。协议级 PING 默认关闭，不能用来放宽 `STREAM_FIRST_BYTE_TIMEOUT_MS`、`STREAM_IDLE_TIMEOUT_MS` 或终态检查；HTTP/1.1 链路也不会从该开关获益。启用前后都应通过同一 Share 做超过 60 秒的真实流，并观察 transport/protocol error 指标。

Capability URL 的 host 固定来自 Router 签名 Share context，不从源站 Host 或 forwarded header 推导。Capability 文件默认持久化到 `<config-dir>/image-capabilities`；多副本应把 `TOKENSWITCH_IMAGE_STORE_DIR` 指向同一个支持跨进程文件锁、atomic rename 和目录同步的挂载目录，让 `/v1/images/files/<token>` 的 Router 鉴权 GET/HEAD 可落到任一副本。不能共享该目录时才配置生成与下载的粘性回源。Cloudflare/WAF 上传规则需允许 48 MiB Codex Images HTTP envelope。Images 响应和 capability 文件都必须保持 `no-store`；详细约束和 524 验收见 [`../provider/codex-oauth.md`](../provider/codex-oauth.md#cloudflare-proxy)。

## OAuth/代理桥接运维

`/api/accounts/capabilities` 的 `loginFlows` 是 OAuth 登录方式的权威能力列表；旧客户端可继续读取由它派生的 `supportsStartLogin` 和 `supportsCallback`。Claude OAuth 支持 browser/CLI manual callback，OpenAI OAuth 还支持 device code。该接口只描述 Server 已实现的控制面能力，不代表真实账号、上游配额或 Router callback 已完成验收。

跨协议 reasoning envelope 使用 accounts 根密钥经 HKDF 派生的独立 HMAC-SHA256 key。轮换 `accounts.key` 或 `TOKENSWITCH_CLIENT_ACCOUNTS_ENCRYPTION_KEY` 会同时改变该验证 key；旧请求历史中的 Server envelope 将按 fail-closed 处理，不能把这一行为改成接受未认证 opaque 内容。tool schema、tool-result media、reasoning、Anthropic 请求合法化、stream lifecycle 和 Responses 失败语义的可执行基线位于 `assets/contract/proxy-bridge-protocol.json` 与 `tests/fixtures/proxy_bridge/`。

Responses JSON、SSE、WebSocket 和 WS→HTTP fallback 共享下游提交边界。`response.created` 等 lifecycle 事件不会提交响应、不会记录首 token，也不会延长 `STREAM_FIRST_BYTE_TIMEOUT_MS`；首个业务或终态事件之后才切换到 `STREAM_IDLE_TIMEOUT_MS`。Provider-origin 失败仅可在提交前 failover，client validation 失败原样返回，`response.incomplete` 按有效部分终态处理。

事故回滚只设置 `TOKENSWITCH_PROXY_SEMANTIC_GUARD_ENABLED=0` 并重启服务；默认值为开启。回滚会关闭普通 Responses 的语义分类/提交门禁，但不会关闭 HMAC reasoning envelope 验证。包含 `image_generation` tool 的 Responses 图片传输仍强制执行最小 lifecycle/terminal 检查：它已经用心跳提交 wire `200`，因此必须继续把 `response.failed`、`response.incomplete` 和客户端取消写成真实终态，不能由该事故开关回滚。观察 `/metrics`：

- `tokenswitch_proxy_semantic_guard_total{surface,observation}`：`lifecycle`、`business`、`success_terminal`、`incomplete_terminal`、`client_failure`、`provider_failure`、`protocol_error`。
- `tokenswitch_responses_sse_transport_total{surface,observation}`：canonical event、comment/control/text/event/JSON liveness、`[DONE]` 与 protocol error 的有界分类；labels 不含模型、账号、Share 或 response id。
- `tokenswitch_reasoning_bridge_total{direction,outcome}`：reasoning envelope encode/decode 成功、过大、MAC 或 envelope 校验失败。

真实 Claude/OpenAI OAuth、ChatGPT upstream、Router callback、Market 和 Share grant 仍按 `docs/acceptance/real-acceptance-runbook.md` 提供输入后执行；离线 fixture、mock 和 readiness 不能标记这些项目真实通过。

## 数据目录

配置目录包含：

- `server.json`
- `providers.json`
- `accounts.json`
- `accounts.key`
- `shares.json`
- `usage/`（manifest、最近 32 天请求明细、按日 journal 和长期 rollup）
- `tunnels.json`

这些文件使用原子写入方式保存。`accounts.json` 中的账号 token 以及 S2 `providers.json` 中的 Provider credential slot 共用一个根密钥，但通过 HKDF 派生为不同用途的密钥。根密钥默认保存在 `accounts.key`；也可以用 `TOKENSWITCH_CLIENT_ACCOUNTS_ENCRYPTION_KEY` 提供 32 字节 base64 密钥，环境变量优先于文件。备份时直接备份整个 config dir，不能只备份 JSON 而漏掉匹配的 `accounts.key` 或部署环境密钥。

### Provider S1 → S2

新安装首次提交 Provider 时直接使用 S2。已存在的未迁移 `providers.json` 保持 S1；启动时只建立内存兼容视图，不会静默改盘。先执行只读预检：

```bash
sudo -u tokenswitch-client tokenswitch-client \
  --config-dir /var/lib/tokenswitch-client \
  config migrate-provider-store
```

确认 JSON 报告中 `sourceFormat=s1`、`canApply=true`、`blockedCount=0`、`runtimePlanParity=true`，然后停止服务执行写操作：

```bash
sudo systemctl stop tokenswitch-client
sudo -u tokenswitch-client tokenswitch-client --config-dir /var/lib/tokenswitch-client \
  config migrate-provider-store --apply
sudo systemctl start tokenswitch-client
```

写操作会获取数据目录进程锁；服务仍运行时必须失败。切换后的 S1 快照位于 `provider-migrations/s1-to-s2/`。回滚和显式清理同样必须停服：

```bash
sudo -u tokenswitch-client tokenswitch-client --config-dir /var/lib/tokenswitch-client \
  config migrate-provider-store --rollback
sudo -u tokenswitch-client tokenswitch-client --config-dir /var/lib/tokenswitch-client \
  config migrate-provider-store --cleanup-snapshot
```

在至少两个稳定 bridge release 且不少于 14 天的观察窗口完成前，不清理降级快照，也不删除 S1/name/URL reader 或旧 Provider compatibility endpoint。当前门禁记录在 `assets/contract/provider-compatibility-window.json`。

S2 只降低 `providers.json` 或不含根密钥的单个快照泄露风险。Provider 列表和详情接口保持脱敏，但已登录的 Server 管理员可在供应商编辑页查看或复制单个已分类凭据。攻击者若取得管理员会话、完整数据目录、`accounts.key`、环境根密钥或 Server OS 用户权限，仍可获得 Provider 和 Account 凭据。

备份恢复：

1. `sudo systemctl stop tokenswitch-client`
2. `sudo tar czf tokenswitch-client-config.tgz -C /var/lib tokenswitch-client`
3. 恢复时解压到同一路径并确认权限属于服务用户。
4. `sudo systemctl start tokenswitch-client`
5. 登录 Web 或调用 `/api/router/diagnostics` 检查 router/share/tunnel 状态。
