# Antigravity 网页一次性码与反代状态

Antigravity OAuth 支持将一次性码授权的账号用于 Claude 和 Gemini。新建供应商时选择 **Antigravity OAuth**，在配置页生成 Google 授权链接并粘贴一次性码。已有账号可直接选择。[架构](../architecture/overview.md#45-antigravity-oauth)

## 远程 Web 认证

打开本地或 Router Client 的管理 Web，在 **设置 → 认证中心 → Antigravity** 生成授权链接。点击或复制链接，在浏览器完成 Google 授权后，把官方网页显示的一次性码粘回原管理页，点击 **添加账号**。Server 使用 PKCE 换码，查到 Google 账号身份并取得可刷新的凭据后加密保存。五分钟内可提交授权码。换码失败后可重新生成链接。

授权与换码固定使用 `https://antigravity.google/oauth-callback`，管理页接收授权码本身。只有 Server 发往 Google token 端点的换码和刷新请求携带 Client Secret。账号保存签发时的 Client ID。若后续版本更换 Client ID，使用旧注册的账号需要重新授权。[真实验收步骤](../acceptance/real-acceptance-runbook.md#agy-网页一次性码专项)

## 发行与自建

发布方在仓库 **Settings → Secrets and variables → Actions** 添加 `TOKENSWITCH_BUNDLED_AGY_CLIENT_ID` 和 `TOKENSWITCH_BUNDLED_AGY_CLIENT_SECRET`，填写支持固定回调的同一组 OAuth 注册。`latest` 和按提交发行都在 Rust 编译时读取这两项。拿到二进制或镜像的人可提取内置凭据。轮换凭据后需要重新构建发行包。

本地 Cargo 构建可以在编译环境中提供同名变量。缺少任一项时，Server 会在生成 Agy 授权链接前提示本次构建缺少 OAuth 注册。[Docker 构建](../guide/deployment.md#docker)

## 推理与历史数据

- 新版供应商沿用绑定账号的 Google 项目。Gemini Share 的签名目录使用 `gemini.antigravity_oauth` 与 `special.antigravity_oauth`。
- 历史供应商、Share 和本机授权记录供查阅，原标识及用量归属保留。需要恢复推理时，新建 Antigravity OAuth 供应商并绑定一次性码账号。
- 需要清理时，先移除引用该供应商的 Share 绑定，再删除 Provider 或供应商组合，最后删除账号。管理接口 `GET /api/accounts` 提供脱敏账号，`GET /api/accounts/:id/delete-preview` 列出阻止删除的引用，`DELETE /api/accounts/:id` 执行显式删除。移除 Share 的最后一个绑定会删除该 Share。历史用量仍归属原 ID。


退役前的协议、授权流程、参考项目及 R4–R6 记录保存在固定提交。[退役前实现说明](https://github.com/Xiechengqi/tokenswitch-client/blob/8aef7c25e69cceeb803778f6bf34ab8098a3c63e/docs/provider/antigravity-oauth.md) · [退役前协议证据](https://github.com/Xiechengqi/tokenswitch-client/blob/8aef7c25e69cceeb803778f6bf34ab8098a3c63e/PROTOCOL_EVIDENCE.md)
