# ListenPaper

## 变更记录

### 2026-05-30

- 历史项目卡片增加右侧叉号删除入口，删除前使用原生确认对话框；后端只允许删除当前工作区一级有效项目目录，并写入删除日志。
- PDF 解析切换为 LiteParse + vendored PDFium，关闭 OCR，仅处理文字版 PDF。
- PDFium 构建和运行文件固定放在 `lib/pdfium/`，构建时复制 `pdfium.dll` 到目标可执行文件同级目录。
- 本地日志继续写入 `logs/YYYY-MM-DD.log`，同时同步输出到控制台。
