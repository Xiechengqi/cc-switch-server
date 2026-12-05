# Antigravity 网页一次性码与反代状态

个人 Antigravity 订阅的两个内置推理驱动已退役。Agy 官方网页的一次性码用于认证中心的账号登录与刷新。[退役决策](../architecture/overview.md#45-antigravity-oauth-退役决策)

## 远程 Web 认证

打开本地或 Router Client 的管理 Web，在 **设置 → 认证中心 → Antigravity** 生成授权链接。点击或复制链接，在浏览器完成 Google 授权后，把官方网页显示的一次性码粘回原管理页，点击 **添加账号**。Server 使用 PKCE 换码，查到 Google 账号身份并取得可刷新的凭据后加密保存。五分钟内可提交授权码。换码失败后可重新生成链接。

授权与换码固定使用 `https://antigravity.google/oauth-callback`，管理页接收授权码本身。只有 Server 发往 Google token 端点的换码和刷新请求携带 Client Secret。账号保存签发时的 Client ID。若后续版本更换 Client ID，使用旧注册的账号需要重新授权。[真实验收步骤](../acceptance/real-acceptance-runbook.md#agy-网页一次性码专项)

## 发行与自建

发布方在仓库 **Settings → Secrets and variables → Actions** 添加 `TOKENSWITCH_BUNDLED_AGY_CLIENT_ID` 和 `TOKENSWITCH_BUNDLED_AGY_CLIENT_SECRET`，填写支持固定回调的同一组 OAuth 注册。`latest` 和按提交发行都在 Rust 编译时读取这两项。拿到二进制或镜像的人可提取内置凭据。轮换凭据后需要重新构建发行包。

本地 Cargo 构建可以在编译环境中提供同名变量。缺少任一项时，Server 会在生成 Agy 授权链接前提示本次构建缺少 OAuth 注册。[Docker 构建](../guide/deployment.md#docker)

## 推理与历史数据

- 供应商向导与可调度目录不提供这两个推理驱动。只有通过当前网页授权新建、并与本发行包同一客户端绑定的账号支持刷新。
- 从旧数据目录启动或恢复备份时，保留账号 ID、加密凭据、Provider 的 Family/Profile、Share 绑定和历史用量归属。仅包含这两类绑定的 Share 保留原容量池标识；重启与恢复备份时不会重新分配。旧供应商详情可查看配置与引用。旧 Share 不会自动改绑，调用它不会使用缓存模型或已有 token 访问上游。
- 需要清理时，先移除引用该供应商的 Share 绑定，再删除 Provider 或供应商组合，最后删除账号。管理接口 `GET /api/accounts` 提供脱敏账号，`GET /api/accounts/:id/delete-preview` 列出阻止删除的引用，`DELETE /api/accounts/:id` 执行显式删除。移除 Share 的最后一个绑定会删除该 Share。历史用量仍归属原 ID。
- 继续提供 Gemini 格式 API 时，可单独创建 Google Gemini API Key 或显式配置 Custom HTTP，并手动绑定自己的 Share。两类上游使用各自的凭据。


退役前的协议、授权流程、参考项目及 R4–R6 记录保存在固定提交。[退役前实现说明](https://github.com/Xiechengqi/tokenswitch-client/blob/8aef7c25e69cceeb803778f6bf34ab8098a3c63e/docs/provider/antigravity-oauth.md) · [退役前协议证据](https://github.com/Xiechengqi/tokenswitch-client/blob/8aef7c25e69cceeb803778f6bf34ab8098a3c63e/PROTOCOL_EVIDENCE.md)
