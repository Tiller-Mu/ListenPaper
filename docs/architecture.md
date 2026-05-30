# ListenPaper 架构设计

## 1. 架构目标

ListenPaper 第一版采用 Tauri + Rust + Web 前端架构。Rust 后端负责文件系统、文档转换、Markdown 解析、草稿保存、Edge TTS 合成等能力；前端负责工作台界面、章节编辑、设置管理、进度展示和用户交互。

设计目标：

- 绿色软件优先：默认项目产物落在应用可执行文件所在目录的 `data/` 下，`settings.json` 放在可执行文件同级目录。
- 本地日志优先：运行日志落在应用可执行文件所在目录的 `logs/` 下，并按本地日期拆分，同时同步输出到控制台。
- 单文件流程优先：一次只处理一个 DOCX 或 PDF。
- 草稿优先：自动解析只生成初稿，最终内容以用户编辑的 `chapters.json` 为准。
- 引擎可扩展：第一版只实现 Edge TTS，但保留 Azure、讯飞等引擎配置和接口扩展点。
- 不引入数据库：历史记录启动时扫描工作区项目目录。

## 2. 总体分层

```text
Web UI
  页面、状态、编辑器、设置、进度展示
        |
Tauri Commands
  前后端 API 边界、参数校验、错误转换
        |
Application Services
  导入文档、生成草稿、保存草稿、合成章节、扫描历史
        |
Domain
  Project、Chapter、Settings、TtsEngine、SynthesisTask
        |
Infrastructure
  文件系统、DOCX/PDF 转换库、Markdown 解析、Edge TTS、音频写入
```

前端不直接操作本地文件系统，也不自己解析文档。所有影响本地数据的行为都通过 Tauri command 进入 Rust 后端。

## 3. 后端模块规划

建议 Rust 侧模块结构：

```text
src-tauri/src/
  lib.rs
  commands.rs
  error.rs
  domain/
    mod.rs
    project.rs
    chapter.rs
    settings.rs
    tts.rs
  services/
    mod.rs
    project_service.rs
    draft_service.rs
    synthesis_service.rs
    settings_service.rs
  infra/
    mod.rs
    fs_store.rs
    docx_converter.rs
    pdf_converter.rs
    markdown_parser.rs
    edge_tts.rs
    audio_writer.rs
```

### 3.1 commands.rs

Tauri command 统一放在 `commands.rs`，只做薄封装：

- 接收前端参数。
- 调用 service。
- 把内部错误转成前端可展示错误。
- 不写复杂业务逻辑。

### 3.2 domain

领域模型放稳定数据结构：

- `ProjectSummary`
- `ProjectDraft`
- `ChapterDraft`
- `AppSettings`
- `TtsEngineConfig`
- `VoiceOption`
- `SynthesisStatus`

这些结构需要 `serde::Serialize` / `serde::Deserialize`，用于 Tauri 返回和 JSON 文件读写。

### 3.3 services

服务层承载用例流程：

- `ProjectService`
  - 扫描历史项目。
  - 导入原始文件。
  - 创建无原始文件的空白 Markdown 项目。
  - 创建项目目录。
  - 读取项目 Markdown 和草稿。
  - 删除当前工作区下的有效项目目录。

- `DraftService`
  - 从 Markdown 生成章节草稿。
  - 保存用户编辑后的草稿。
  - 自动分析当前 Markdown 并重建章节草稿。

- `SynthesisService`
  - 根据章节草稿生成音频。
  - 单章合成。
  - 全部合成。
  - 更新章节音频路径和状态。

- `SettingsService`
  - 读写 `settings.json`。
  - 默认设置初始化。
  - 音色和引擎配置读取。

### 3.4 infra

基础设施层包装第三方库和系统能力：

- `fs_store.rs`：工作区目录、项目目录、文件读写、文件名清洗。
- `docx_converter.rs`：基于 `office_oxide` 转 Markdown。
- `pdf_converter.rs`：基于 LiteParse + vendored PDFium 提取文字版 PDF 文本，OCR 默认关闭。
- `markdown_parser.rs`：基于 `pulldown-cmark` 解析 Markdown 标题/段落，业务层做英文段落过滤和开头序号处理。
- `edge_tts.rs`：基于 `msedge-tts` 获取音色和合成音频。
- `audio_writer.rs`：音频字节写入、重名处理、扩展名处理。

## 4. 前端模块规划

建议前端结构：

```text
src/
  main.ts
  app/
    App.ts
    state.ts
    commands.ts
  components/
    HistoryPane.ts
    MarkdownPane.ts
    ChapterPane.ts
    ChapterEditor.ts
    SettingsPanel.ts
    SynthesisProgress.ts
  styles/
    base.css
    layout.css
    components.css
  types/
    project.ts
    settings.ts
    tts.ts
```

第一版可以不用复杂框架。如果界面状态开始变复杂，再考虑 Vue、React 或 Svelte。当前项目已经是 Vite + TypeScript，建议先用轻量组件函数和集中状态对象，避免一开始引入过多框架成本。

前端状态建议分成：

- `settings`：当前设置。
- `projects`：扫描到的历史项目摘要。
- `activeProject`：当前打开项目。
- `markdown`：当前 Markdown 文本。
- `draft`：当前章节草稿。
- `synthesis`：合成进度和错误。

Markdown 预览和源码高亮使用与章节提取一致的候选规范化 key，只在 key 完全相等时高亮已进入右侧章节的内容，不做包含匹配。前端按 CR、LF 或 CRLF 拆分展示文本；源码高亮中普通换行不打断候选段，空行、新编号或短中文标签会开启新的候选段，命中右侧章节后整组源码行一起高亮。右侧章节内容编辑时实时重新计算高亮和重复段落提示。源码模式通过高亮层叠在可编辑文本框下方实现提示，不改变用户正在编辑的源码文本。

Markdown 源码模式使用可编辑文本框。编辑内容先更新前端 `markdown` 状态，再通过防抖写回项目 `document.md`；触发自动分析、打开其他项目或导入/新建项目前，会先刷新当前项目的待保存 Markdown。

Markdown 预览/源码切换只替换 Markdown 内容宿主节点，不走整页 `render()`，避免重建右侧章节面板导致章节滚动位置变化。切换前记录 Markdown 当前滚动比例，切换后恢复到新视图的相近位置；源码视图恢复滚动后同步高亮层滚动位置。前端预览禁用 CommonMark 的缩进代码块规则，避免手工粘贴文本因 4 空格缩进被当成代码块，仍保留 fenced code block。

章节标题加入正文是草稿生成阶段的行为。设置开启后，导入、重新提取或 Markdown 自动分析会在写入 `chapters.json` 前把章节标题加到对应章节正文开头，并补齐句号；合成入口只读取草稿正文，不再临时拼接标题，避免音频内容和右侧草稿显示不一致。

## 5. Tauri Command API

第一版建议暴露这些命令：

```text
get_app_settings() -> AppSettings
save_app_settings(settings) -> AppSettings

scan_projects() -> Vec<ProjectSummary>
import_document(source_path) -> ProjectDraft
create_blank_project(title) -> ProjectDraft
open_project(project_dir) -> ProjectDraft
delete_project(project_dir) -> ()
reextract_project(project_dir, keep_leading_number, prepend_chapter_title) -> ProjectDraft

regenerate_draft(project_dir, keep_leading_number, prepend_chapter_title) -> ProjectDraft
save_draft(project_dir, draft) -> ProjectDraft
save_markdown(project_dir, markdown) -> ()

list_edge_voices() -> Vec<VoiceOption>
preview_voice(text, voice_id, settings) -> AudioPreview
synthesize_chapter(project_dir, chapter_id) -> ChapterDraft
read_chapter_audio(project_dir, chapter_id) -> AudioPreview
synthesize_all(project_dir) -> ProjectDraft
```

如果合成时间较长，`synthesize_all` 不适合只靠一次 command 返回。更稳的方式是：

```text
start_synthesis(project_dir, chapter_ids) -> TaskId
cancel_synthesis(task_id) -> ()
```

然后后端通过 Tauri event 推送：

```text
synthesis://started
synthesis://chapter-progress
synthesis://chapter-finished
synthesis://chapter-failed
synthesis://finished
```

MVP 可以先做同步 command，等真实合成耗时确认后再改成任务事件。

## 6. 核心数据结构

### 6.1 ProjectSummary

```json
{
  "projectDir": "D:\\ListenPaper\\data\\260530_Transformer",
  "projectName": "260530_Transformer",
  "sourceFileName": "Transformer.pdf",
  "sourcePath": "D:\\papers\\Transformer.pdf",
  "updatedAt": "2026-05-30T12:30:00+08:00"
}
```

### 6.2 ProjectDraft

```json
{
  "summary": {},
  "markdown": "# Introduction\n\n...",
  "draft": {}
}
```

### 6.3 ChaptersDraft

```json
{
  "sourcePath": "D:\\papers\\Transformer.pdf",
  "sourceFileName": "Transformer.pdf",
  "projectName": "260530_Transformer",
  "sourceMarkdownHash": "sha256",
  "keepLeadingNumber": false,
  "chapters": [
    {
      "id": "uuid",
      "title": "Introduction",
      "content": "This paper presents...",
      "collapsed": false,
      "audioPath": "audio/001_Introduction.mp3",
      "status": "idle",
      "updatedAt": "2026-05-30T12:30:00+08:00"
    }
  ]
}
```

`status` 主要服务前端展示，落盘时可以保留最近状态，但应用启动后应把 `running`、`queued` 等中间态恢复为 `idle` 或 `failed`。

## 7. 本地目录与扫描

工作区示例：

```text
app-data/
应用目录/
  settings.json
  data/
    260530_Transformer/
      original/
        Transformer.pdf
      document.md
      chapters.json
      audio/
        001_Introduction.mp3
  logs/
    2026-05-30.log
```

扫描规则：

- 读取工作区一级子目录。
- 子目录同时存在 `document.md` 和 `chapters.json` 才认为是项目。
- `original/` 缺失时项目仍可展示，但提示原始文件缺失。
- `audio/` 缺失时自动创建。
- 历史列表优先按项目目录或项目名中的 `yymmdd_` 日期前缀倒排；旧项目没有日期前缀时按更新时间排序。
- 无效目录忽略，不报错打断启动。

删除规则：

- 前端历史卡片整体点击打开项目，卡片右侧重新提取按钮触发原始文件重转 Markdown，叉号触发删除确认。
- 删除前使用原生确认对话框，确认按钮显示为“删除”。
- 后端删除前先读取当前工作区设置，并对工作区目录和目标项目目录做 canonicalize。
- 目标目录必须是当前工作区的一级子目录，且同时存在 `document.md` 和 `chapters.json`。
- 不允许删除工作区根目录、嵌套目录或工作区外路径。
- 删除动作写入 `project.delete.start` 和 `project.delete.success` 日志；失败由 command 错误收口写入错误日志。

重新提取规则：

- 前端历史卡片右侧重新提取按钮需要二次确认。
- `sourcePath` 为空的手工 Markdown 项目没有原始文件，不显示重新提取按钮。
- 后端重新提取前先校验目标是当前工作区一级有效项目目录。
- 优先使用 `chapters.json` 中保存的原始文件路径；如果原始路径不存在，则使用项目 `original/` 下的同名副本。
- 重新转换生成新的 `document.md`，再基于新的 Markdown 重建 `chapters.json`。
- 重新提取写入 `project.reextract.start` 和 `project.reextract.success` 日志；失败由 command 错误收口写入错误日志。

导入规则：

- 文件扩展名只接受 `.docx`、`.pdf`。
- 项目目录名来自 `yymmdd_` 加文件 stem，做 Windows 文件名清洗。
- 重名目录自动追加 `_2`、`_3`。
- 原始文件复制到 `original/`。
- 转换生成 `document.md`。
- 解析生成初始 `chapters.json`。

空白 Markdown 项目规则：

- 从 Markdown 面板创建，用户必须输入标题。
- 项目目录名来自 `yymmdd_` 加标题，做 Windows 文件名清洗。
- `document.md` 初始为空，创建后前端切换到源码模式供用户粘贴或编辑文本。
- `chapters.json` 中 `sourcePath` 为空，`sourceFileName` 保存标题，用于历史和界面展示。
- 后续点击自动分析时，先保存当前 `document.md`，再按普通 Markdown 项目重建章节草稿。
- 手工 Markdown 只在提取链路中去掉行首缩进并合并连续英文换行，避免粘贴文本因 4 空格缩进被 CommonMark 解析成代码块；源码文件保持用户输入原样。

## 8. 文档转换流程

```text
import_document
  -> detect file type
  -> create project dir
  -> copy original file
  -> convert to markdown
  -> write document.md
  -> prepare extraction-only markdown
  -> parse extraction markdown to chapters
  -> write chapters.json
  -> return ProjectDraft
```

DOCX：

- 使用 `office_oxide`。
- 第一版跳过图片。
- 重点保留标题、段落、列表文本。

PDF：

- 使用 LiteParse + PDFium。
- PDFium 构建和运行文件放在 `lib/pdfium/`，由 Cargo 配置显式指定 include/lib 目录。
- 构建时把 `lib/pdfium/bin/pdfium.dll` 复制到当前 profile 的可执行文件同级目录。
- 使用 Text 输出，不启用 OCR。
- PDF 标题层级通常不可靠，自动解析只作为草稿，最终章节以用户确认和编辑为准。

## 9. Markdown 解析策略

解析只认 `#`、`##`、`###` 标题。

处理步骤：

```text
read markdown lines
  -> identify heading
  -> collect paragraph lines until blank line or next heading
  -> filter english-like paragraphs
  -> strip leading number marker if setting disabled
  -> join paragraphs per heading
```

英文段落规则：

- 空段落排除。
- 非空白字符中至少包含一个 ASCII 英文字母。
- 非空白字符中 ASCII 字符数量不少于 40。
- 非空白字符中 ASCII 字符占比超过 75% 才保留。
- 中文字符数量超过 2 个时排除。
- 计算 ASCII 占比时不依赖复杂字符白名单，避免 PDF 提取出的圈号、排版符号或公式符号导致整段被误排除。
- 段首和段尾的有效文本字符不能同时是中文；`中文 English 中文` 这类被中文夹住的片段排除。
- Markdown 段落内部的 CR、LF 或 CRLF 换行会拆成独立候选行，避免 DOCX 中原句、翻译和分析被拼成同一候选段落。
- 每个候选行先清理行内 Markdown 强调符，再剥离开头数字编号和短中文标签，剥离后的文本继续走统一英文判定。
- 不为某个固定标签维护白名单或黑名单；中文过多、ASCII 比例不足或长度过短的候选行自然排除。
- DOCX/PDF 的提取前清洗只存在于章节解析链路，不写回 `document.md`；左侧源码展示转换库输出。

开头数字序号处理：

- 可移除 `1. `、`1) `、`1- `、`(1) ` 这类前缀。
- 可移除常见圈号数字前缀，例如 `❶`、`①`、`⓫`、`㉑`。
- 设置为保留段首编号时，普通数字编号保留为 `数字. `，圈号数字编号先转成 `数字. `，避免图案符号进入右侧章节正文影响 TTS。
- 不处理正文中间数字。
- 不处理可能改变含义的复杂编号，避免误删正文。

## 10. TTS 架构

统一接口：

```rust
trait TtsEngine {
    fn id(&self) -> &'static str;
    async fn list_voices(&self) -> Result<Vec<VoiceOption>>;
    async fn synthesize(&self, input: SynthesisInput) -> Result<SynthesisOutput>;
}
```

第一版实现：

```text
EdgeTtsEngine
  -> msedge-tts
  -> audio bytes
  -> audio_writer
  -> chapters.json audioPath
```

章节音频播放不直接开放本地文件协议。前端点击播放按钮后，通过 `read_chapter_audio` 读取当前工作区有效项目下的章节音频字节，后端校验音频路径必须位于项目 `audio/` 目录内，再由前端创建临时 Blob URL 播放。

预留实现：

```text
AzureSpeechEngine
XfyunEngine
PiperEngine
```

配置结构先允许存在，但 UI 可以标记为“暂未实现”。

## 11. 音频输出策略

文件命名：

```text
{index:03}_{safe_chapter_title}.{ext}
```

示例：

```text
001_Introduction.mp3
002_Method.wav
```

规则：

- 章节名过滤 Windows 非法字符。
- 空标题使用 `chapter`。
- 同名文件追加序号。
- 第一版保存引擎返回格式，不强制转码。
- 如果长文本必须分片，保存到章节子目录：

```text
audio/
  001_Introduction/
    part_001.mp3
    part_002.mp3
```

后续再考虑合并为单文件。

## 12. 错误处理

后端统一错误类型建议：

```text
AppError
  InvalidInput
  UnsupportedFileType
  Io
  Convert
  Parse
  Settings
  Tts
```

前端展示原则：

- 导入失败：显示原因，不创建半成品历史；如果已创建目录，后端尽量清理。
- 转换失败：保留原始文件目录可选，但项目不进入历史。
- 草稿保存失败：提示用户重试。
- 单章合成失败：只标记该章失败。
- 全部合成失败：成功章节保留，失败章节可重试。

## 13. 并发与任务

MVP 可以限制一次只运行一个合成任务。

建议规则：

- 正在合成时禁用导入、重新提取、自动分析和删除章节。
- 允许取消合成，取消后未完成章节保持 `idle` 或 `failed`。
- 保存草稿使用防抖，前端 500ms 到 1000ms 调用一次 `save_draft`。
- 合成前先强制保存当前草稿，保证 Rust 后端读取的是最新版本。

## 14. 实现阶段

### 阶段一：项目与设置

- 实现 `settings.json` 读写。
- 实现工作区初始化。
- 实现历史扫描。
- 实现项目目录创建和文件名清洗。

### 阶段二：导入与草稿

- 接入 DOCX 转 Markdown。
- 接入 PDF 转 Markdown。
- 实现 Markdown 章节解析。
- 生成并保存 `chapters.json`。
- 前端展示左栏 Markdown 和右栏章节草稿。

### 阶段三：编辑体验

- 自动保存草稿。
- 新建、删除、重命名章节。
- 折叠、展开、调整顺序。
- 重新提取正文和 Markdown 自动分析确认流程。
- Markdown 源码编辑和空白文档创建。
- 左侧 Markdown 候选行高亮与右侧重复段落提示。
- 章节正文编辑框按内容高度自动展开。

### 阶段四：Edge TTS

- 获取 Edge 音色列表。
- 设置默认音色。
- 试听。
- 单章合成。
- 全部合成。
- 写入音频路径并更新草稿。

### 阶段五：质量补强

- 长文本分片策略。
- 合成任务事件推送。
- 更好的错误提示。
- Azure、讯飞配置 UI 预留。
- 根据真实样本文档调整解析规则。

## 15. 测试策略

Rust 单元测试：

- 文件名清洗。
- 工作区扫描。
- Markdown 标题分组。
- 英文段落过滤。
- 开头数字序号移除。
- `chapters.json` 读写兼容。

集成测试：

- DOCX 示例转 Markdown。
- PDF 示例转 Markdown。
- 导入后目录结构完整。
- 重新打开项目能恢复草稿。

手工冒烟：

- 导入 DOCX。
- 导入文字版 PDF。
- 修改章节并自动保存。
- 重启应用后历史和草稿存在。
- Edge TTS 试听。
- 单章合成。
- 全部合成。

## 16. 关键取舍

- 不上数据库：减少复杂度，历史扫描目录即可满足 MVP。
- 不强制 MP3：降低音频转码和合并成本。
- 不做 OCR：保持 PDF 范围清晰，LiteParse 的 OCR 开关默认关闭。
- 不先接 Azure/讯飞：先用 Edge TTS 验证英文合成效果和产品链路。
- 不让前端处理文件：所有本地副作用集中在 Rust，减少状态不一致。
