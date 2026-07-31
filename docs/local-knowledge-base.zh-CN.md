# FastNote 本地知识库

## 支持范围

- Windows 10/11 x64。
- PDF、DOCX、PPTX、TXT、Markdown、HTML、CSV、JSON，以及 PNG/JPG/WebP/TIFF/BMP 图片。
- 单文件默认上限 200 MB；目录导入会忽略隐藏目录、`.git`、`node_modules`、`target`、`dist` 和虚拟环境。
- 单文件会复制到 FastNote 托管目录；目录保持原地引用并定期增量扫描。

## 模型配置

在“设置 > 服务商”中配置服务地址和 API Key。API Key 保存到 Windows Credential Manager，数据库和前端仅保留凭据引用与掩码前缀。

在“设置 > 默认模型”中分别选择对话、视觉、嵌入向量和重排模型。知识库可覆盖嵌入向量与重排模型。首次启用远程文档处理前，需要在知识库中明确确认文档片段会发送给所选服务商。

## 索引与检索

业务数据保存在 `workspace.sqlite`，可重建的 FTS5/sqlite-vec 索引保存在 `knowledge-index.sqlite`。文档更新使用 SHA-256 识别，新版本追加索引并将旧 chunk 标记为非活动状态，不物理删除数据库记录。

查询会并行召回关键词和向量结果，使用 RRF 合并后调用重排模型。回答只允许引用后端提供的稳定来源编号；无有效证据时会明确拒答。

## 解析引擎

`knowledge-engine` 使用 JSON Lines RPC，解析结果先写入本地缓存清单。DOCX/PPTX 可直接解析；旧 DOC/PPT 需要 LibreOffice。正式 OCR/Docling 构建需要 Python 3.11 或 3.12，并安装 `knowledge-engine/requirements.txt`。OCR 模型属于外部模型资产，应在首次使用时下载并校验供应方发布的 SHA-256 后再启用。
