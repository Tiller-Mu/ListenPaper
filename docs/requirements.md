# ListenPaper 需求文档

## 1. 产品定位

ListenPaper 是一个桌面端英文语音稿生成工具。它面向论文、报告、教材等文档场景，将用户选择的 DOCX 或文字版 PDF 转换为 Markdown，再从 Markdown 中按章节提取英文段落，允许用户二次编辑后按章节批量合成音频文件。

核心链路：

```text
导入 DOCX/PDF -> 转 Markdown -> 按标题解析章节 -> 提取英文段落 -> 编辑章节草稿 -> 合成音频
```

## 2. MVP 范围

### 2.1 支持格式

- 支持 DOCX。
- 支持文字版 PDF。
- 暂不支持扫描版 PDF OCR。
- 暂不支持批量自动处理多个文档。

### 2.2 文档转换

- 用户选择一个 DOCX 或 PDF 文件。
- 应用在本地工作区创建一个独立项目目录。
- 原始文件复制到项目目录中保存。
- 转换库输出的 Markdown 保存为 `document.md`，不把章节提取专用的清洗结果反写到该文件。
- 用户也可以新建空白 Markdown 项目，输入标题后创建空的 `document.md`，项目目录名同样使用 `yymmdd_标题` 格式。
- 左栏展示 Markdown 内容。
- Markdown 源码模式可编辑，编辑内容自动保存到当前项目的 `document.md`。
- Markdown 预览/源码切换只影响 Markdown 面板，不刷新右侧章节面板；切换时必须保留右侧章节滚动位置，并按比例恢复 Markdown 面板自身滚动位置。
- 左栏历史记录通过扫描本地工作区项目目录得到。
- 历史记录不维护独立索引文件或数据库；每次启动扫描工作区目录。

### 2.3 转换技术选型

DOCX 转 Markdown：

- 第一选择：`office_oxide` Rust crate。
- 选择理由：用 `D:\测试目录\文档\中考一模CD.docx` 实测后，它能输出标准 Markdown 标题和列表，且无 HTML 标签、Word 项目符号残留。
- 第一版图片可以跳过，只保留文本和标题结构。
- 如果后续发现特定 DOCX 的标题样式识别不稳定，再补轻量 Markdown 归一化规则。

PDF 转 Markdown：

- 第一选择：LiteParse + PDFium。
- 选择理由：对当前文字版 PDF 样本，LiteParse 的文本输出不会把正文误判成 Markdown 表格，能较好保留 `C 篇 / D 篇` 标题和圈号句子。
- PDFium 构建和运行文件固定放在 `lib/pdfium/`，避免依赖用户系统安装或被忽略的构建缓存。
- 构建时把 `lib/pdfium/bin/pdfium.dll` 复制到当前 profile 的可执行文件同级目录，符合绿色便携版结构。
- PDF 的标题层级通常不可靠，自动解析只生成草稿；最终章节以用户手动确认为准。
- OCR 默认关闭，第一版只支持文字版 PDF。

参考：

- `office_oxide` docs.rs: https://docs.rs/office_oxide/latest/office_oxide/
- LiteParse: https://github.com/run-llama/liteparse

### 2.4 Markdown 分组

- 只按 Markdown 标题分组。
- 支持标题层级：`#`、`##`、`###`。
- Markdown 结构解析使用 Rust crate `pulldown-cmark`，不手写标题、段落、加粗、列表等 Markdown 语法解析。
- 标题下方直到下一个同级或更高级标题之间的段落归入当前章节。
- 没有标题的段落归入 `Untitled`。
- 自动分组只是草稿，最终以用户在右栏确认和编辑的章节为准。

### 2.5 英文段落判定

段落保留规则：

- 空段落排除。
- 非空白字符中必须至少包含一个英文字母。
- 非空白字符中 ASCII 字符数量不能少于 40，避免 `主句：Recent studies suggest that...` 这类短分析片段进入右侧章节。
- 非空白字符中 ASCII 字符占比需要超过 75%。
- 中文字符数量不能超过 2 个，且段首和段尾的有效文本字符不能同时是中文，避免把被中文说明夹住的英文短语误判为英文段落。
- Markdown 段落中的 CR、LF 或 CRLF 换行会拆成独立候选行，适配 DOCX 中一行原句、一行翻译或分析的结构。
- 候选行会先清理行内 Markdown 强调符，再剥离开头数字编号和短中文标签，例如 `**29. 原文：English...**` 会按 `English...` 判断。
- 剥离标签后仍按统一英文规则判断；中文过多或过短的分析片段不会进入右侧章节。
- 不再维护复杂字符白名单；PDF/DOCX 中的公式、英文标点、圈号编号和少量排版符号，主要通过 ASCII 占比规则自然兼容。
- 上述清洗只作用于章节提取候选文本，不改变 `document.md` 和左侧源码展示。

系统设置中提供：

- `保留段落开头数字序号`

示例：

```text
1. This is an English paragraph.
```

设置开启时保留原文：

```text
1. This is an English paragraph.
```

圈号等图案编号在设置开启时保留为普通文本编号，便于语音合成朗读：

```text
❶ This is an English paragraph.
```

右侧章节输出：

```text
1. This is an English paragraph.
```

设置关闭时去掉开头序号：

```text
This is an English paragraph.
```

中文包住英文时不作为英文段落：

```text
中文说明 Accepting yourself means getting clear about your patterns 中文结尾
```

短中文标签加英文主体时可以作为英文段落，最终章节正文会去掉标签：

```text
原文：Accepting yourself means getting clear about how you typically think, feel, and behave.
```

## 3. 项目目录规范

应用维护一个本地工作区目录。默认工作区就是应用可执行文件所在目录的 `data/`，符合绿色软件的便携目录结构。`data/` 只放项目产物；`settings.json` 放在应用可执行文件同级目录。不在外部目录写配置或索引文件。每个导入文档生成一个项目目录，目录名使用导入日期前缀 `yymmdd_` 加用户选择文件名去掉扩展名后的名称。

示例：

```text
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
        002_Method.mp3
```

简化表示：

```text
data/
  260530_Transformer/
    original/
      Transformer.pdf
    document.md
    chapters.json
    audio/
      001_Introduction.mp3
      002_Method.mp3
```

如果项目目录重名，自动追加序号：

```text
260530_Transformer/
260530_Transformer_2/
260530_Transformer_3/
```

历史扫描时优先按项目目录或项目名中的 `yymmdd_` 日期前缀倒排；没有日期前缀的旧项目排在有日期前缀的项目之后，并继续按更新时间排序。

## 4. 本地数据文件

### 4.1 历史记录

历史记录不单独保存配置文件、索引文件或数据库。应用启动时扫描工作区目录，并根据以下文件判断一个项目是否有效：

```text
original/
document.md
chapters.json
audio/
```

原始文件地址、章节草稿、音频路径等项目状态保存在 `chapters.json` 中，避免额外维护 `meta.json`。

历史项目支持在左栏卡片右侧点击重新提取按钮，从原始 DOCX/PDF 或项目 `original/` 副本重新生成 `document.md`，并基于新的 Markdown 重建待合成章节草稿。重新提取会覆盖当前 Markdown 和章节草稿，界面必须给出确认。新建空白 Markdown 项目没有原始文件，不显示重新提取正文入口。

历史项目支持在左栏卡片右侧点击叉号删除。删除前必须弹出二次确认对话框；确认后删除对应项目目录及其 `original/`、`document.md`、`chapters.json`、`audio/` 等内容。删除动作必须限制在当前工作区一级有效项目目录内，不允许删除工作区根目录、嵌套目录或工作区外路径。

### 4.2 chapters.json

`chapters.json` 保存用户编辑后的草稿状态，不只是自动解析结果。

```json
{
  "sourcePath": "D:\\papers\\Transformer.pdf",
  "sourceFileName": "Transformer.pdf",
  "projectName": "260530_Transformer",
  "sourceMarkdownHash": "sha256",
  "keepLeadingNumber": false,
  "chapters": [
    {
      "id": "generated-id",
      "title": "Introduction",
      "content": "This paper presents...",
      "collapsed": false,
      "audioPath": "audio/001_Introduction.mp3",
      "updatedAt": "2026-05-30T12:30:00+08:00"
    }
  ]
}
```

原则：

- 自动解析 Markdown 会生成初始章节草稿。
- 用户编辑后自动保存草稿。
- Markdown 自动分析需要用户显式触发。
- 自动分析只读取当前 `document.md` 并重建章节草稿，不重新转换原始文件。
- 自动分析触发前必须先保存源码模式中的当前 Markdown 文本。
- 对手工粘贴或无原始文件的 Markdown，自动分析只在提取链路中去掉行首缩进并合并连续英文换行，避免 4 空格缩进被 CommonMark 当成代码块；该清洗不反写 `document.md`。
- 如果设置开启“生成草稿时把章节标题加入正文开头”，导入、重新提取或自动分析生成 `chapters.json` 时，会把章节标题写入对应章节正文开头，并保证标题末尾有句号；该行为直接改变草稿正文，不在合成入口临时拼接。
- 自动分析会覆盖当前章节草稿，界面必须给出确认。

### 4.3 settings.json

应用设置可以直接保存为明文 JSON。第一版不做系统密钥存储。

默认保存位置：

```text
应用目录/
  settings.json
```

运行日志保存位置：

```text
应用目录/
  logs/
    2026-05-30.log
```

日志按本地日期生成，记录启动、导入、扫描、项目重新提取、项目删除、设置保存、Markdown 自动分析、语音试听、章节合成、前端错误、后端错误和 panic。日志不写入系统 AppData 或其他外部目录，并同步输出到控制台。

设置内容包括：

- 工作区目录。
- 是否保留段落开头数字序号。
- 是否在生成草稿时把章节标题加入正文开头，默认关闭。
- 当前 TTS 引擎。
- Edge TTS 默认音色。
- 语速、音量、音调。
- 后续预留 Azure、讯飞等引擎配置字段。

## 5. 界面需求

### 5.1 左栏

- 文件导入入口。
- 历史项目列表。
- 历史项目卡片点击打开；卡片右侧按钮用于重新提取正文和删除项目。
- 当前项目原始文件路径。
- Markdown 预览。
- Markdown 预览和源码中的候选行会按统一规范化 key 与右侧章节内容严格匹配，高亮已进入右侧章节的行，不做包含匹配。
- Markdown 源码可编辑并自动保存。
- Markdown 预览/源码切换不应重建右侧章节面板，避免用户正在编辑或查看的章节滚动位置变化。
- Markdown 预览/源码切换时保留 Markdown 面板当前滚动比例；源码模式恢复滚动后同步高亮层滚动位置。
- Markdown 预览用于文档阅读，不把 4 空格缩进解析成代码块，避免手工粘贴文本被错误折叠为代码块；仍支持 ``` fenced code block。
- Markdown 面板提供新建空白文档入口，输入标题后创建项目并切换到源码模式。
- Markdown 自动分析入口，用于从当前 Markdown 重新生成待合成章节。

### 5.2 右栏

- 展示待合成章节列表。
- 每个章节可折叠。
- 章节标题可重命名。
- 章节正文可编辑，编辑框按真实内容高度自动展开，不出现内部滚动条。
- 右侧章节中重复段落用红色高亮提示。
- 支持新建章节。
- 支持删除章节。
- 支持调整章节顺序。
- 支持单章合成。
- 支持全部合成。
- 展示每章合成状态：未合成、等待中、合成中、成功、失败。
- 已有音频文件的章节在状态位显示播放/停止按钮，点击后播放或停止该章节音频。

### 5.3 系统设置

- 应用工作区目录。
- 是否保留段落开头数字序号。
- 默认合成引擎。
- 生成草稿时把章节标题加入正文开头。
- 默认音色。
- 语速。
- 音量。
- 音调。
- 试听文本。
- 试听按钮。
- 试听按钮播放中显示为停止，再次点击停止当前试听。
- 保存设置后关闭设置面板。
- 支持配置多个合成引擎。

### 5.4 状态栏

- 左侧显示当前操作消息或错误。
- 右侧默认显示 `Copyright@Tiller.Msk@gmail.com`。
- 有导入、保存、自动分析、试听或合成等处理进度时，右侧显示进度条；处理结束后恢复版权文字。

## 6. 语音合成

### 6.1 输出规则

- 点击“合成英文”后，按右栏最终章节草稿逐章合成。
- 章节标题作为音频文件名来源。
- 文件名需要过滤 Windows 非法字符：`\ / : * ? " < > |`。
- 文件名为空时使用 `chapter`。
- 文件名重名时追加序号。
- 文件名前建议加章节序号，保证播放顺序稳定。
- 第一版优先输出 Edge TTS 返回的格式；如果是 MP3 就保存 MP3，如果后续引擎只方便输出 WAV，也允许保存 WAV。

示例：

```text
001_Introduction.mp3
002_Related_Work.mp3
003_Result.wav
```

### 6.2 长文本处理

- 合成引擎通常有单次字符数限制。
- 长章节需要按句子或段落分片合成。
- 第一版优先尝试整章合成。
- 如果引擎限制导致必须分片，先保存分片文件或单章目录，不强制第一版做音频合并。
- 后续再评估纯 Rust 合并、FFmpeg、或引擎直接输出整章。
- 合成失败时保留已成功章节，不回滚整批任务。
- 失败章节可单独重试。

### 6.3 引擎优先级

第一版建议按以下顺序支持：

1. Edge TTS：免费、轻量、适合 MVP 验证；桌面端直接用 Rust 调用，不走 Python 外部进程。缺点是非官方公开云 API。
2. Azure Speech：英文效果好、官方 API、适合正式使用。
3. 讯飞在线语音合成：国内账号生态友好，适合作为国内备选。
4. Piper：离线免费，适合作为后续本地备选。

代码层面需要抽象统一合成接口，避免把某一个引擎写死。

### 6.4 Edge TTS 技术选型

- 第一选择：`msedge-tts` Rust crate。
- 选择理由：它封装 MSEdge Read Aloud API，支持获取微软音色列表，并能合成文本为音频字节。
- 实现方式：Tauri Rust 后端直接调用该 crate，再把音频字节写入项目 `audio/` 目录。
- 不使用 Python `edge-tts` 命令行，避免桌面端打包 Python 运行时。

参考：

- `msedge-tts` docs.rs: https://docs.rs/msedge-tts/latest/msedge_tts/

## 7. 配置

- 第一版不做复杂安全管理。
- 配置直接写入明文 `settings.json`。
- Azure 与讯飞先只预留配置结构，不实现实际调用。
- 历史记录不写独立配置或索引文件，只扫描工作区项目目录。

## 8. 非目标

MVP 暂不处理：

- OCR。
- 多文件批量自动处理。
- 在线账号同步。
- 云端历史记录。
- 文档编辑器级 Markdown 双向同步。
- 复杂公式朗读优化。

## 9. 已确认技术决策

- DOCX 转 Markdown：优先使用 Rust crate `office_oxide`。
- PDF 转 Markdown：优先使用 LiteParse + vendored PDFium，关闭 OCR。
- Edge TTS：桌面端 Rust 后端直接调用，不走外部 Python 进程。
- Azure 与讯飞：第一版只预留配置字段，不实现实际合成。
- 音频输出：优先保存引擎直接返回的音频格式，不强制 MP3。
- 音频合并：第一版不强制实现；整章失败时再考虑分片文件或后续合并方案。
- 配置：第一版可明文保存。
- 历史记录：启动时扫描工作区目录，不维护独立历史配置文件。
