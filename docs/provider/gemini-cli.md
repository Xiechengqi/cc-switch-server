# Gemini CLI 退役兼容

状态：权威。`gemini_cli` 已退役。需要使用 Antigravity 时，可在供应商向导创建 **Antigravity OAuth** 并绑定官方网页一次性码账号。[Antigravity OAuth](antigravity-oauth.md)

旧账号、Provider 类型和隐藏的 `claude.google_oauth` / `gemini.google_oauth` Profile 保留只读识别，避免历史存储加载失败。旧记录可以查看和删除，但不能新建、导入登录、刷新 token/额度、发现模型或执行推理；后台也不会调度旧轨道。旧凭据不会自动转成 Agy 凭据。

旧记录没有内置迁移目标。需要继续提供 Gemini 接口时，可用独立凭据配置 Google Gemini API Key 或 Custom HTTP 并显式绑定。旧账号和用量继续归属于原记录。

普通 Gemini API Key 和显式配置的 Gemini Native Custom HTTP 继续支持 Gemini 生成、流式响应和 `countTokens`。

`assets/contract/r5-gemini-cli.json` 及 PROTOCOL_EVIDENCE.md 的 GM-01 条目是历史冻结证据，不代表当前支持面，也不改写为 Agy 的真实验收结果。
