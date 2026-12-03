# Cursor OAuth 与 Cursor API Key（已退役）

`cursor_oauth` 和 `cursor_apikey` 仅用于读取既有配置、备份、用量与账本。Claude、Codex 和历史 Gemini Profile ID 保留。运行时没有 Cursor 登录、导入、刷新、模型发现或 AgentService 转发入口。

在供应商列表打开 **迁移预览**，核对各接口原先保存的模型和引用它们的 Share。选择 **新建 Grok Build 供应商**，使用自己的 Grok OAuth 账号授权，在账号目录中确认模型，先暂停旧 Share，再显式换绑。多协议 Share 的全部接口必须使用同一凭据来源，可单独新建 Grok Share 并保留旧 Share 的历史记录。旧 fast 选择器可核对 `grok-composer-2.5-fast`。普通 Composer、Agent、Ask 和 Plan 需要另选模型。旧额度周期和用量归属于原账号，工具续轮需要新会话。解除引用后可删除旧供应商。

退役前的协议、夹具和接入说明保存在最后一个支持 Cursor 的版本中。[历史实现和验收记录](https://github.com/Xiechengqi/tokenswitch-client/blob/da751ef7033235ffe4e46277f0a5309f6ff685a0/docs/provider/cursor.md) · [Grok OAuth](grok-oauth.md)
