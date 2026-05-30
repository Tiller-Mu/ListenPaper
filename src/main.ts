import { invoke } from "@tauri-apps/api/core";
import { confirm, open } from "@tauri-apps/plugin-dialog";
import { createIcons, icons } from "lucide";
import MarkdownIt from "markdown-it";
import type Token from "markdown-it/lib/token.mjs";
import "./styles.css";

type SynthesisStatus = "idle" | "queued" | "synthesizing" | "success" | "failed";

type TtsEngineKind = "edgeTts" | "azureSpeech" | "xfyun" | "piper";

type TtsEngineConfig = {
  id: string;
  displayName: string;
  kind: TtsEngineKind;
  enabled: boolean;
  endpoint?: string | null;
  apiKey?: string | null;
  apiSecret?: string | null;
  appId?: string | null;
};

type TtsSettings = {
  engineId: string;
  voiceId: string;
  rate: number;
  volume: number;
  pitch: number;
  previewText: string;
  engines: TtsEngineConfig[];
};

type AppSettings = {
  workspaceDir: string;
  keepLeadingNumber: boolean;
  prependChapterTitle: boolean;
  tts: TtsSettings;
};

type ProjectSummary = {
  projectDir: string;
  projectName: string;
  sourceFileName: string;
  sourcePath: string;
  updatedAt: string;
};

type ChapterDraft = {
  id: string;
  title: string;
  content: string;
  collapsed: boolean;
  audioPath?: string | null;
  status: SynthesisStatus;
  updatedAt: string;
};

type ChaptersDraft = {
  sourcePath: string;
  sourceFileName: string;
  projectName: string;
  sourceMarkdownHash: string;
  keepLeadingNumber: boolean;
  updatedAt: string;
  chapters: ChapterDraft[];
};

type ProjectDraft = {
  summary: ProjectSummary;
  markdown: string;
  draft: ChaptersDraft;
};

type PanelRatios = [number, number, number];
type MarkdownMode = "preview" | "source";

type VoiceOption = {
  id: string;
  name: string;
  locale: string;
  gender?: string | null;
};

type AudioPreview = {
  audioBytes: number[];
  audioFormat: string;
  extension: string;
};

type MarkdownRenderEnv = {
  extractedParagraphKeys?: Set<string>;
};

type AppState = {
  settings: AppSettings | null;
  projects: ProjectSummary[];
  activeProject: ProjectDraft | null;
  voices: VoiceOption[];
  loading: boolean;
  synthesizingAll: boolean;
  settingsOpen: boolean;
  historyCollapsed: boolean;
  markdownMode: MarkdownMode;
  message: string;
  error: string;
};

const appRoot = document.querySelector<HTMLDivElement>("#app");
const PANEL_RATIOS_STORAGE_KEY = "listenpaper.workspacePanelRatios";
const HISTORY_COLLAPSED_STORAGE_KEY = "listenpaper.historyCollapsed";
const DEFAULT_PANEL_RATIOS: PanelRatios = [0.3, 1, 1];
const PANEL_MIN_WIDTHS = [170, 300, 320] as const;
const HISTORY_COLLAPSED_WIDTH = 52;
const markdownRenderer = new MarkdownIt({
  breaks: true,
  html: false,
  linkify: true,
});
markdownRenderer.block.ruler.disable(["code"]);
markdownRenderer.renderer.rules.image = (tokens, index, options, _env, self) => {
  const token = tokens[index];
  const src = token.attrGet("src") ?? "";
  const alt = self.renderInlineAsText(token.children ?? [], options, _env);
  const label = alt || src || "图片";
  const href = src ? ` <code>${escapeHtml(src)}</code>` : "";

  return `<span class="markdown-image-placeholder">[图片: ${escapeHtml(label)}]${href}</span>`;
};
const defaultParagraphOpen = markdownRenderer.renderer.rules.paragraph_open;
markdownRenderer.renderer.rules.paragraph_open = (tokens, index, options, env, self) => {
  const inline = tokens[index + 1];
  if (inline?.type === "inline") {
    decorateMarkdownToken(tokens[index], inline.content, env);
  }

  return defaultParagraphOpen
    ? defaultParagraphOpen(tokens, index, options, env, self)
    : self.renderToken(tokens, index, options);
};
const defaultListItemOpen = markdownRenderer.renderer.rules.list_item_open;
markdownRenderer.renderer.rules.list_item_open = (tokens, index, options, env, self) => {
  const inline = findFirstInlineInListItem(tokens, index);
  if (inline) {
    decorateMarkdownToken(tokens[index], inline.content, env);
  }

  return defaultListItemOpen
    ? defaultListItemOpen(tokens, index, options, env, self)
    : self.renderToken(tokens, index, options);
};
const defaultRenderInline = markdownRenderer.renderer.renderInline.bind(markdownRenderer.renderer);
markdownRenderer.renderer.renderInline = (tokens, options, env) => {
  const extractedKeys = (env as MarkdownRenderEnv).extractedParagraphKeys;
  if (!extractedKeys) {
    return defaultRenderInline(tokens, options, env);
  }

  let output = "";
  let lineTokens: Token[] = [];
  let lineText = "";
  const lineSegments: { tokens: Token[]; text: string; breakToken?: Token }[] = [];

  const flushLine = (breakToken?: Token) => {
    if (lineTokens.length === 0 && !breakToken) return;
    lineSegments.push({ tokens: lineTokens, text: lineText, breakToken });
    lineTokens = [];
    lineText = "";
  };

  for (const token of tokens) {
    if (token.type === "softbreak" || token.type === "hardbreak") {
      flushLine(token);
      continue;
    }

    lineTokens.push(token);
    lineText += inlineTokenText(token);
  }

  flushLine();
  const highlightedIndexes = highlightedLineTextIndexes(
    lineSegments.map((segment) => segment.text),
    extractedKeys,
  );

  lineSegments.forEach((segment, index) => {
    if (segment.tokens.length > 0) {
      const key = paragraphMatchKey(segment.text);
      const html = defaultRenderInline(segment.tokens, options, env);
      if (key) {
        const className = highlightedIndexes.has(index) || extractedKeys.has(key) ? "markdown-line markdown-extracted" : "markdown-line";
        output += `<span class="${className}" data-paragraph-key="${escapeAttribute(key)}">${html}</span>`;
      } else {
        output += html;
      }
    }

    if (segment.breakToken) {
      output += defaultRenderInline([segment.breakToken], options, env);
    }
  });

  return output;
};

markdownRenderer.renderer.rules.code_block = (tokens, index, _options, env) => {
  const extractedKeys = (env as MarkdownRenderEnv).extractedParagraphKeys ?? new Set<string>();
  return `<pre><code>${renderHighlightedMarkdownSource(tokens[index].content, extractedKeys)}</code></pre>\n`;
};

markdownRenderer.renderer.rules.fence = (tokens, index, _options, env) => {
  const token = tokens[index];
  const extractedKeys = (env as MarkdownRenderEnv).extractedParagraphKeys ?? new Set<string>();
  const info = token.info ? ` class="language-${escapeAttribute(token.info.trim().split(/\s+/g)[0])}"` : "";
  return `<pre><code${info}>${renderHighlightedMarkdownSource(token.content, extractedKeys)}</code></pre>\n`;
};

if (!appRoot) {
  throw new Error("App root element was not found.");
}

const state: AppState = {
  settings: null,
  projects: [],
  activeProject: null,
  voices: [],
  loading: false,
  synthesizingAll: false,
  settingsOpen: false,
  historyCollapsed: loadHistoryCollapsed(),
  markdownMode: "preview",
  message: "准备就绪",
  error: "",
};

let saveTimer: number | undefined;
let markdownSaveTimer: number | undefined;
let draftDirty = false;
let markdownDirty = false;
let previewUrl: string | undefined;
let previewAudio: HTMLAudioElement | undefined;
let chapterAudioUrl: string | undefined;
let chapterAudio: HTMLAudioElement | undefined;
let playingChapterId: string | undefined;
let panelRatios = loadPanelRatios();
const app = appRoot;

bootstrap();

async function bootstrap() {
  await runTask(async () => {
    state.settings = await invoke<AppSettings>("get_app_settings");
    state.projects = await invoke<ProjectSummary[]>("scan_projects");
  }, "初始化完成");
  render();
  void loadVoices();
}

async function loadVoices() {
  try {
    state.voices = await invoke<VoiceOption[]>("list_edge_voices");
    ensureSupportedVoiceSelected();
    render();
  } catch (error) {
    state.message = "音色列表暂不可用";
    recordFrontendError("loadVoices", error);
    render();
  }
}

function render() {
  app.innerHTML = `
    <div class="app-shell">
      <header class="topbar">
        <div>
          <p class="eyebrow">ListenPaper</p>
          <h1>${escapeHtml(activeTitle())}</h1>
        </div>
        <div class="topbar-actions">
          <button class="icon-button" data-action="import" title="导入文件" aria-label="导入文件">
            <i data-lucide="file-plus-2"></i>
          </button>
          <button class="icon-button" data-action="refresh" title="刷新历史" aria-label="刷新历史">
            <i data-lucide="refresh-cw"></i>
          </button>
          <button class="icon-button" data-action="toggle-settings" title="系统设置" aria-label="系统设置">
            <i data-lucide="settings"></i>
          </button>
        </div>
      </header>

      <main class="workspace ${state.historyCollapsed ? "history-collapsed" : ""}" style="${workspaceGridStyle()}">
        <section class="panel history-panel ${state.historyCollapsed ? "is-collapsed" : ""}" data-panel="history">
          <div class="panel-header">
            <button class="icon-button subtle" data-action="toggle-history" title="${state.historyCollapsed ? "展开历史" : "收起历史"}" aria-label="${state.historyCollapsed ? "展开历史" : "收起历史"}" aria-expanded="${!state.historyCollapsed}">
              <i data-lucide="${state.historyCollapsed ? "panel-left-open" : "panel-left-close"}"></i>
            </button>
            <h2>历史</h2>
            <span>${state.projects.length}</span>
          </div>
          <div class="history-list">
            ${state.projects.map(renderHistoryItem).join("") || `<p class="empty">暂无记录</p>`}
          </div>
        </section>

        <div class="column-resizer" data-resizer-index="0" role="separator" aria-orientation="vertical" title="拖动调整栏宽"></div>

        <section class="panel markdown-panel" data-panel="markdown">
          <div class="panel-header">
            <h2>Markdown</h2>
            <div class="markdown-header-actions">
              <div class="segmented-control" role="tablist" aria-label="Markdown 显示模式">
                <button class="segment-button ${state.markdownMode === "preview" ? "is-active" : ""}" data-action="set-markdown-mode" data-mode="preview" role="tab" aria-selected="${state.markdownMode === "preview"}">预览</button>
                <button class="segment-button ${state.markdownMode === "source" ? "is-active" : ""}" data-action="set-markdown-mode" data-mode="source" role="tab" aria-selected="${state.markdownMode === "source"}">源码</button>
              </div>
              <button class="text-button" data-action="new-blank-document" ${state.synthesizingAll ? "disabled" : ""}>
                <i data-lucide="file-plus-2"></i>
                <span>新建空白</span>
              </button>
              <button class="text-button" data-action="analyze-markdown" ${disableWithoutProjectOrBusy()}>
                <i data-lucide="wand-sparkles"></i>
                <span>自动分析</span>
              </button>
            </div>
          </div>
          <div class="markdown-content-host">
            ${renderMarkdownContent()}
          </div>
        </section>

        <div class="column-resizer" data-resizer-index="1" role="separator" aria-orientation="vertical" title="拖动调整栏宽"></div>

        <section class="main-pane" data-panel="chapters">
          <div class="panel-header sticky-header">
            <div>
              <h2>章节</h2>
              <p>${escapeHtml(state.activeProject?.summary.sourceFileName ?? "未选择文件")}</p>
            </div>
            <div class="chapter-toolbar">
              <button class="text-button" data-action="add-chapter" ${disableWithoutProject()}>
                <i data-lucide="plus"></i>
                <span>新增</span>
              </button>
              <button class="text-button primary" data-action="synthesize-all" ${disableWithoutProjectOrBusy()}>
                <i data-lucide="play"></i>
                <span>全部合成</span>
              </button>
            </div>
          </div>
          <div class="chapter-list">
            ${state.activeProject ? renderChapters(state.activeProject.draft.chapters) : renderEmptyWorkspace()}
          </div>
        </section>
      </main>

      ${state.settingsOpen ? renderSettingsPanel() : ""}

      <footer class="statusbar">
        <span class="status-message status-text">${escapeHtml(state.error || state.message)}</span>
        <span class="status-right">${renderStatusRight()}</span>
      </footer>
    </div>
  `;

  bindDomEvents();
  bindWorkspaceResizeEvents();
  createIcons({ icons });
  adjustChapterTextareas();
}

function ensureSupportedVoiceSelected() {
  if (!state.settings || state.voices.length === 0) return;
  const selectedExists = state.voices.some((voice) => voice.id === state.settings?.tts.voiceId);
  if (!selectedExists) {
    state.settings.tts.voiceId = state.voices[0].id;
  }
}

function renderHistoryItem(project: ProjectSummary) {
  const active = state.activeProject?.summary.projectDir === project.projectDir;
  const reextractButton = hasProjectSource(project)
    ? `
      <button class="history-action history-reextract" data-reextract-project-dir="${escapeAttribute(project.projectDir)}" title="重新提取正文" aria-label="重新提取正文 ${escapeAttribute(project.projectName)}" ${state.synthesizingAll ? "disabled" : ""}>
        <i data-lucide="refresh-cw"></i>
      </button>
    `
    : "";
  return `
    <article class="history-item ${active ? "is-active" : ""}" data-project-dir="${escapeAttribute(project.projectDir)}" role="button" tabindex="0">
      <div class="history-copy">
        <strong>${escapeHtml(project.projectName)}</strong>
        <span>${escapeHtml(project.sourceFileName)}</span>
      </div>
      ${reextractButton}
      <button class="history-delete" data-delete-project-dir="${escapeAttribute(project.projectDir)}" title="删除项目" aria-label="删除项目 ${escapeAttribute(project.projectName)}">
        <i data-lucide="x"></i>
      </button>
    </article>
  `;
}

function renderChapters(chapters: ChapterDraft[]) {
  if (chapters.length === 0) {
    return `<p class="empty">暂无英文段落</p>`;
  }

  const duplicateKeys = duplicateParagraphKeySet(chapters);
  return chapters
    .map(
      (chapter, index) => `
        <article class="chapter-card ${chapterHasDuplicateParagraph(chapter, duplicateKeys) ? "has-duplicate" : ""}" data-chapter-id="${escapeAttribute(chapter.id)}">
          <div class="chapter-title-row">
            <button class="icon-button subtle" data-action="toggle-chapter" title="折叠" aria-label="折叠">
              <i data-lucide="${chapter.collapsed ? "chevron-right" : "chevron-down"}"></i>
            </button>
            <input data-field="title" value="${escapeAttribute(chapter.title)}" aria-label="章节名" />
            <button class="icon-button subtle" data-action="move-up" title="上移" aria-label="上移" ${index === 0 ? "disabled" : ""}>
              <i data-lucide="arrow-up"></i>
            </button>
            <button class="icon-button subtle" data-action="move-down" title="下移" aria-label="下移" ${index === chapters.length - 1 ? "disabled" : ""}>
              <i data-lucide="arrow-down"></i>
            </button>
            <button class="icon-button danger" data-action="delete-chapter" title="删除" aria-label="删除">
              <i data-lucide="trash-2"></i>
            </button>
          </div>
          ${
            chapter.collapsed
              ? ""
              : `<textarea class="chapter-content-input" data-field="content" aria-label="章节内容">${escapeHtml(chapter.content)}</textarea>`
          }
          <footer class="chapter-footer">
            ${renderChapterStatusControl(chapter)}
            <span class="audio-path">${escapeHtml(chapter.audioPath ?? "")}</span>
            <button class="text-button" data-action="synthesize-chapter" ${state.synthesizingAll ? "disabled" : ""}>
              <i data-lucide="volume-2"></i>
              <span>单章合成</span>
            </button>
          </footer>
        </article>
      `,
    )
    .join("");
}

function renderChapterStatusControl(chapter: ChapterDraft) {
  if (chapter.audioPath) {
    const playing = playingChapterId === chapter.id;
    return `
      <button class="status-play-button" data-action="play-chapter-audio" title="${playing ? "停止播放" : "播放音频"}" aria-label="${playing ? "停止播放" : "播放音频"}" ${state.synthesizingAll ? "disabled" : ""}>
        <i data-lucide="${playing ? "square" : "play"}"></i>
        <span>${playing ? "停止" : "播放"}</span>
      </button>
    `;
  }

  return `<span class="status-pill ${chapter.status}">${statusLabel(chapter.status)}</span>`;
}

function renderEmptyWorkspace() {
  return `
    <div class="empty-workspace">
      <i data-lucide="file-text"></i>
      <p>请选择或导入文件</p>
    </div>
  `;
}

function renderSettingsPanel() {
  const settings = state.settings;
  if (!settings) return "";

  return `
    <aside class="settings-panel">
      <div class="panel-header">
        <h2>设置</h2>
        <button class="icon-button subtle" data-action="toggle-settings" title="关闭" aria-label="关闭">
          <i data-lucide="x"></i>
        </button>
      </div>

      <label>
        <span>工作区</span>
        <div class="inline-input">
          <input class="readonly-path" data-settings="workspaceDir" value="${escapeAttribute(settings.workspaceDir)}" readonly />
          <button class="icon-button subtle" data-action="pick-workspace" title="选择目录" aria-label="选择目录">
            <i data-lucide="folder-open"></i>
          </button>
        </div>
      </label>

      <label class="switch-row">
        <input type="checkbox" data-settings="keepLeadingNumber" ${settings.keepLeadingNumber ? "checked" : ""} />
        <span>保留段落开头数字序号</span>
      </label>

      <label class="switch-row">
        <input type="checkbox" data-settings="prependChapterTitle" ${settings.prependChapterTitle ? "checked" : ""} />
        <span>生成草稿时把章节标题加入正文开头</span>
      </label>

      <label>
        <span>音色</span>
        <select data-settings="voiceId">
          ${renderVoiceOptions(settings.tts.voiceId)}
        </select>
      </label>

      <label>
        <span>语速 ${settings.tts.rate}</span>
        <input type="range" min="-100" max="100" step="5" data-settings="rate" value="${settings.tts.rate}" />
      </label>

      <label>
        <span>音量 ${settings.tts.volume}</span>
        <input type="range" min="-100" max="100" step="5" data-settings="volume" value="${settings.tts.volume}" />
      </label>

      <label>
        <span>音调 ${settings.tts.pitch}</span>
        <input type="range" min="-100" max="100" step="5" data-settings="pitch" value="${settings.tts.pitch}" />
      </label>

      <label>
        <span>试听文本</span>
        <textarea class="preview-text" data-settings="previewText">${escapeHtml(settings.tts.previewText)}</textarea>
      </label>

      <div class="settings-actions">
        <button class="text-button" data-action="preview-voice">
          <i data-lucide="${previewAudio ? "square" : "headphones"}"></i>
          <span>${previewAudio ? "停止" : "试听"}</span>
        </button>
        <button class="text-button primary" data-action="save-settings">
          <i data-lucide="save"></i>
          <span>保存</span>
        </button>
      </div>
    </aside>
  `;
}

function renderVoiceOptions(selected: string) {
  const voices = state.voices.length
    ? state.voices
    : [{ id: selected, name: selected, locale: "en-US", gender: null }];

  return voices
    .map(
      (voice) => `
        <option value="${escapeAttribute(voice.id)}" ${voice.id === selected ? "selected" : ""}>
          ${escapeHtml(`${voice.name} (${voice.locale})`)}
        </option>
      `,
    )
    .join("");
}

function bindDomEvents() {
  app.querySelectorAll<HTMLElement>("[data-action]").forEach((element) => {
    element.addEventListener("click", (event) => {
      event.preventDefault();
      const action = (element as HTMLElement).dataset.action ?? "";
      void handleAction(action, element).catch((error) => {
        recordFrontendError(`action.${action}`, error);
        render();
      });
    });
  });

  app.querySelectorAll<HTMLElement>("[data-project-dir]").forEach((item) => {
    item.addEventListener("click", () => {
      void openProject(item.dataset.projectDir ?? "").catch((error) => {
        recordFrontendError("openProject", error);
        render();
      });
    });
    item.addEventListener("keydown", (event) => {
      if (event.target !== item) return;
      if (event.key !== "Enter" && event.key !== " ") return;
      event.preventDefault();
      void openProject(item.dataset.projectDir ?? "").catch((error) => {
        recordFrontendError("openProject", error);
        render();
      });
    });
  });

  app.querySelectorAll<HTMLButtonElement>("[data-delete-project-dir]").forEach((button) => {
    button.addEventListener("click", (event) => {
      event.preventDefault();
      event.stopPropagation();
      void deleteHistoryProject(button.dataset.deleteProjectDir ?? "").catch((error) => {
        recordFrontendError("deleteProject", error);
        render();
      });
    });
  });

  app.querySelectorAll<HTMLButtonElement>("[data-reextract-project-dir]").forEach((button) => {
    button.addEventListener("click", (event) => {
      event.preventDefault();
      event.stopPropagation();
      void reextractHistoryProject(button.dataset.reextractProjectDir ?? "").catch((error) => {
        recordFrontendError("reextractProject", error);
        render();
      });
    });
  });

  app.querySelectorAll<HTMLInputElement | HTMLTextAreaElement>("[data-field]").forEach((field) => {
    field.addEventListener("input", () => {
      if (field instanceof HTMLTextAreaElement && field.dataset.field === "content") {
        adjustTextareaHeight(field);
      }
      updateChapterFromField(field);
    });
  });

  bindMarkdownSourceEvents();

  app.querySelectorAll<HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement>("[data-settings]").forEach((field) => {
    field.addEventListener("input", () => updateSettingsFromField(field));
    field.addEventListener("change", () => updateSettingsFromField(field));
  });
}

function bindMarkdownSourceEvents() {
  app.querySelectorAll<HTMLTextAreaElement>("[data-markdown-source]").forEach((field) => {
    field.addEventListener("input", () => updateMarkdownSourceFromField(field));
    field.addEventListener("scroll", () => syncMarkdownSourceScroll(field));
  });
}

function adjustChapterTextareas() {
  app.querySelectorAll<HTMLTextAreaElement>("textarea[data-field='content']").forEach(adjustTextareaHeight);
}

function adjustTextareaHeight(textarea: HTMLTextAreaElement) {
  textarea.style.height = "auto";
  const borderHeight = textarea.offsetHeight - textarea.clientHeight;
  textarea.style.height = `${textarea.scrollHeight + borderHeight}px`;
}

function renderMarkdownContent() {
  const markdown = state.activeProject?.markdown ?? "";
  if (state.markdownMode === "source" && state.activeProject) {
    const extractedKeys = extractedParagraphKeySet();
    return `
      <div class="markdown-source-shell">
        <pre class="markdown-source markdown-source-highlight" aria-hidden="true">${renderHighlightedMarkdownSource(markdown, extractedKeys)}</pre>
        <textarea class="markdown-source markdown-source-editor" data-markdown-source spellcheck="false" placeholder="在这里粘贴或编辑 Markdown 文本">${escapeHtml(markdown)}</textarea>
      </div>
    `;
  }

  if (!markdown.trim()) {
    return `<div class="markdown-empty">暂无 Markdown</div>`;
  }

  const extractedKeys = extractedParagraphKeySet();
  return `<div class="markdown-preview">${markdownRenderer.render(markdown, { extractedParagraphKeys: extractedKeys })}</div>`;
}

function decorateMarkdownToken(token: Token, text: string, env: unknown) {
  const key = paragraphMatchKey(text);
  if (!key) return;

  token.attrSet("data-paragraph-key", key);
  const extractedKeys = (env as MarkdownRenderEnv).extractedParagraphKeys;
  if (extractedKeys?.has(key)) {
    token.attrJoin("class", "markdown-extracted");
  }
}

function findFirstInlineInListItem(tokens: Token[], listItemOpenIndex: number) {
  const listItemLevel = tokens[listItemOpenIndex].level;
  for (let index = listItemOpenIndex + 1; index < tokens.length; index += 1) {
    const token = tokens[index];
    if (token.type === "list_item_close" && token.level === listItemLevel) {
      return null;
    }
    if (token.type === "inline" && token.content.trim()) {
      return token;
    }
  }

  return null;
}

function inlineTokenText(token: Token): string {
  if (token.children) {
    return token.children.map(inlineTokenText).join("");
  }
  if (token.type === "text" || token.type === "code_inline" || token.type === "html_inline") {
    return token.content;
  }
  if (token.type === "softbreak" || token.type === "hardbreak") {
    return "\n";
  }
  return "";
}

function extractedParagraphKeySet() {
  const keys = new Set<string>();
  for (const chapter of state.activeProject?.draft.chapters ?? []) {
    for (const key of paragraphKeysFromText(chapter.content)) {
      keys.add(key);
    }
  }
  return keys;
}

function duplicateParagraphKeySet(chapters: ChapterDraft[]) {
  const counts = new Map<string, number>();
  for (const chapter of chapters) {
    for (const key of paragraphKeysFromText(chapter.content)) {
      counts.set(key, (counts.get(key) ?? 0) + 1);
    }
  }

  return new Set([...counts].filter(([, count]) => count > 1).map(([key]) => key));
}

function chapterHasDuplicateParagraph(chapter: ChapterDraft, duplicateKeys: Set<string>) {
  return paragraphKeysFromText(chapter.content).some((key) => duplicateKeys.has(key));
}

function paragraphKeysFromText(text: string) {
  const keys = new Set<string>();
  for (const block of text.split(/(?:\r\n|\r|\n)\s*(?:\r\n|\r|\n)/g)) {
    addParagraphKey(keys, block);
    for (const line of splitLogicalLines(block)) {
      addParagraphKey(keys, line);
    }
  }
  return [...keys];
}

function addParagraphKey(keys: Set<string>, text: string) {
  const key = paragraphMatchKey(text);
  if (key) {
    keys.add(key);
  }
}

function paragraphMatchKey(text: string) {
  return stripLeadingCjkLabel(
    stripLeadingParagraphMarker(
      decodeBasicEntities(stripHtmlTags(text))
        .replace(/\*\*/g, "")
        .replace(/__/g, "")
        .replace(/[`*_~]/g, "")
        .trim(),
    ),
  )
    .normalize("NFKC")
    .split(/\s+/g)
    .join(" ")
    .toLocaleLowerCase();
}

function stripLeadingParagraphMarker(text: string) {
  const withoutCircled = text
    .replace(/^[❶-❿①-⑳⓫-⓴㉑-㉟]\s*/u, "")
    .replace(/^\(\d+\)\s*/, "")
    .trimStart();

  const plainNumber = withoutCircled.match(/^\d+[.)\-、．）－]\s*/u);
  if (!plainNumber) return withoutCircled;

  const rest = withoutCircled.slice(plainNumber[0].length).trimStart();
  return /^[A-Za-z\u3400-\u4DBF\u4E00-\u9FFF\uF900-\uFAFF]/u.test(rest) ? rest : withoutCircled;
}

function stripLeadingCjkLabel(text: string) {
  const trimmed = text.replace(/^[•·-]\s*/, "").trimStart();
  const separatorIndex = trimmed.search(/[:：]/u);
  if (separatorIndex < 0) return trimmed;

  const label = trimmed.slice(0, separatorIndex).trim();
  const rest = trimmed.slice(separatorIndex + 1).trimStart();
  if (label.length > 0 && label.length <= 8 && /[\u3400-\u4DBF\u4E00-\u9FFF\uF900-\uFAFF]/u.test(label) && rest) {
    return rest;
  }

  return trimmed;
}

function splitLogicalLines(text: string) {
  return text.split(/\r\n|\r|\n/g);
}

function renderHighlightedMarkdownSource(markdown: string, extractedKeys: Set<string>) {
  const sourceParts = splitSourceLines(markdown);
  const highlightedPartIndexes = highlightedSourcePartIndexes(sourceParts, extractedKeys);

  return sourceParts
    .map((part, index) => {
      if (isLineBreak(part) || !part.trim()) return escapeHtml(part);
      const key = paragraphMatchKey(part);
      const extracted = highlightedPartIndexes.has(index) || Boolean(key && extractedKeys.has(key));
      const className = extracted ? "markdown-source-block is-extracted" : "markdown-source-block";
      const keyAttribute = key ? ` data-paragraph-key="${escapeAttribute(key)}"` : "";
      return `<span class="${className}"${keyAttribute}>${escapeHtml(part)}</span>`;
    })
    .join("");
}

function highlightedSourcePartIndexes(parts: string[], extractedKeys: Set<string>) {
  const highlighted = new Set<number>();
  let group: { indexes: number[]; texts: string[] } | null = null;

  const flush = () => {
    if (!group) return;
    const key = paragraphMatchKey(group.texts.join(" "));
    if (key && extractedKeys.has(key)) {
      group.indexes.forEach((index) => highlighted.add(index));
    }
    group = null;
  };

  parts.forEach((part, index) => {
    if (isLineBreak(part)) return;

    const candidate = sourceLineCandidate(part);
    if (!candidate) {
      flush();
      return;
    }

    if (candidate.startsNew) {
      flush();
    }

    group ??= { indexes: [], texts: [] };
    group.indexes.push(index);
    group.texts.push(candidate.text);
  });

  flush();
  return highlighted;
}

function highlightedLineTextIndexes(lines: string[], extractedKeys: Set<string>) {
  return highlightedCandidateGroupIndexes(
    lines.map((line) => sourceLineCandidate(line)),
    extractedKeys,
  );
}

function highlightedCandidateGroupIndexes(
  candidates: Array<ReturnType<typeof sourceLineCandidate>>,
  extractedKeys: Set<string>,
) {
  const highlighted = new Set<number>();
  let group: { indexes: number[]; texts: string[] } | null = null;

  const flush = () => {
    if (!group) return;
    const key = paragraphMatchKey(group.texts.join(" "));
    if (key && extractedKeys.has(key)) {
      group.indexes.forEach((index) => highlighted.add(index));
    }
    group = null;
  };

  candidates.forEach((candidate, index) => {
    if (!candidate) {
      flush();
      return;
    }

    if (candidate.startsNew) {
      flush();
    }

    group ??= { indexes: [], texts: [] };
    group.indexes.push(index);
    group.texts.push(candidate.text);
  });

  flush();
  return highlighted;
}

function sourceLineCandidate(line: string) {
  const cleaned = decodeBasicEntities(stripHtmlTags(line))
    .replace(/\*\*/g, "")
    .replace(/__/g, "")
    .replace(/[`*_~]/g, "")
    .trim();
  const withoutMarker = stripLeadingParagraphMarker(cleaned);
  const text = stripLeadingCjkLabel(withoutMarker).trim();
  if (!text) return null;

  return {
    startsNew:
      hasLeadingSourceListMarker(cleaned) ||
      startsWithSourceParagraphMarker(cleaned) ||
      hasLeadingCjkLabel(withoutMarker),
    text,
  };
}

function hasLeadingSourceListMarker(text: string) {
  return /^\s*(?:[•·]|-\s|o\s)/u.test(text);
}

function startsWithSourceParagraphMarker(text: string) {
  return /^\s*(?:[❶-❿①-⑳⓫-⓴㉑-㉟]|\(\d+\)\s*|\d+[.)\-、．）－]\s*)/u.test(text);
}

function hasLeadingCjkLabel(text: string) {
  const trimmed = text.replace(/^[•·-]\s*/, "").trimStart();
  const separatorIndex = trimmed.search(/[:：]/u);
  if (separatorIndex < 0) return false;

  const label = trimmed.slice(0, separatorIndex).trim();
  const rest = trimmed.slice(separatorIndex + 1).trimStart();
  return label.length > 0 && label.length <= 8 && /[\u3400-\u4DBF\u4E00-\u9FFF\uF900-\uFAFF]/u.test(label) && Boolean(rest);
}

function splitSourceLines(text: string) {
  return text.split(/(\r\n|\r|\n)/g);
}

function isLineBreak(text: string) {
  return text === "\r\n" || text === "\r" || text === "\n";
}

function refreshDuplicateChapterHighlights() {
  const chapters = state.activeProject?.draft.chapters ?? [];
  const duplicateKeys = duplicateParagraphKeySet(chapters);
  app.querySelectorAll<HTMLElement>(".chapter-card[data-chapter-id]").forEach((card) => {
    const chapter = chapters.find((item) => item.id === card.dataset.chapterId);
    card.classList.toggle("has-duplicate", Boolean(chapter && chapterHasDuplicateParagraph(chapter, duplicateKeys)));
  });
}

function refreshLiveParagraphAnalysis() {
  refreshMarkdownHighlightViews();
  refreshDuplicateChapterHighlights();
}

function refreshMarkdownHighlightViews() {
  const extractedKeys = extractedParagraphKeySet();
  refreshMarkdownSourceHighlight(extractedKeys);
  refreshMarkdownPreviewHighlight(extractedKeys);
}

function refreshMarkdownPreviewHighlight(extractedKeys: Set<string>) {
  const preview = app.querySelector<HTMLElement>(".markdown-preview");
  if (!preview || !state.activeProject) return;

  preview.innerHTML = markdownRenderer.render(state.activeProject.markdown, {
    extractedParagraphKeys: extractedKeys,
  });
}

function refreshMarkdownSourceHighlight(extractedKeys = extractedParagraphKeySet()) {
  const field = app.querySelector<HTMLTextAreaElement>("[data-markdown-source]");
  if (field) {
    updateMarkdownSourceHighlight(field, extractedKeys);
  }
}

function bindWorkspaceResizeEvents() {
  app.querySelectorAll<HTMLElement>("[data-resizer-index]").forEach((resizer) => {
    resizer.addEventListener("pointerdown", (event) => {
      startPanelResize(event, Number(resizer.dataset.resizerIndex));
    });
  });
}

function startPanelResize(event: PointerEvent, index: number) {
  if (index !== 0 && index !== 1) return;
  if (state.historyCollapsed && index === 0) return;

  const workspace = app.querySelector<HTMLElement>(".workspace");
  const panels = Array.from(app.querySelectorAll<HTMLElement>("[data-panel]"));
  if (!workspace || panels.length !== 3) return;

  event.preventDefault();
  const resizer = event.currentTarget as HTMLElement;
  const startX = event.clientX;
  const startWidths = panels.map((panel) => panel.getBoundingClientRect().width) as PanelRatios;
  const pairTotal = startWidths[index] + startWidths[index + 1];
  const minLeft = PANEL_MIN_WIDTHS[index];
  const minRight = PANEL_MIN_WIDTHS[index + 1];

  resizer.classList.add("is-dragging");
  document.body.classList.add("is-resizing");
  resizer.setPointerCapture(event.pointerId);

  const handlePointerMove = (moveEvent: PointerEvent) => {
    moveEvent.preventDefault();
    const delta = moveEvent.clientX - startX;
    const leftWidth = clamp(startWidths[index] + delta, minLeft, Math.max(minLeft, pairTotal - minRight));
    const nextWidths = [...startWidths] as PanelRatios;
    nextWidths[index] = leftWidth;
    nextWidths[index + 1] = Math.max(minRight, pairTotal - leftWidth);
    panelRatios = widthsToRatios(nextWidths);
    applyWorkspaceGrid(workspace);
  };

  const finishResize = () => {
    resizer.classList.remove("is-dragging");
    document.body.classList.remove("is-resizing");
    savePanelRatios();
    document.removeEventListener("pointermove", handlePointerMove);
    document.removeEventListener("pointerup", finishResize);
    document.removeEventListener("pointercancel", finishResize);
  };

  document.addEventListener("pointermove", handlePointerMove);
  document.addEventListener("pointerup", finishResize, { once: true });
  document.addEventListener("pointercancel", finishResize, { once: true });
}

async function handleAction(action: string, element: HTMLElement) {
  switch (action) {
    case "import":
      return importFile();
    case "refresh":
      return refreshProjects();
    case "toggle-settings":
      state.settingsOpen = !state.settingsOpen;
      render();
      return;
    case "toggle-history":
      toggleHistoryPanel();
      return;
    case "pick-workspace":
      return pickWorkspace();
    case "save-settings":
      return saveSettings();
    case "preview-voice":
      return previewVoice();
    case "new-blank-document":
      return createBlankDocument();
    case "analyze-markdown":
      return analyzeMarkdown();
    case "set-markdown-mode":
      setMarkdownMode(element.dataset.mode);
      return;
    case "add-chapter":
      addChapter();
      return;
    case "synthesize-all":
      return synthesizeAll();
    case "toggle-chapter":
    case "delete-chapter":
    case "move-up":
    case "move-down":
    case "play-chapter-audio":
    case "synthesize-chapter":
      return handleChapterAction(action, element);
  }
}

function setMarkdownMode(mode: string | undefined) {
  if (mode !== "preview" && mode !== "source") return;
  if (state.markdownMode === mode) return;
  const scrollRatio = currentMarkdownScrollRatio();
  state.markdownMode = mode;
  renderMarkdownPanelMode(scrollRatio);
}

function renderMarkdownPanelMode(scrollRatio?: number) {
  app.querySelectorAll<HTMLButtonElement>("[data-action='set-markdown-mode']").forEach((button) => {
    const active = button.dataset.mode === state.markdownMode;
    button.classList.toggle("is-active", active);
    button.setAttribute("aria-selected", String(active));
  });

  const host = app.querySelector<HTMLElement>(".markdown-content-host");
  if (!host) {
    render();
    return;
  }

  host.innerHTML = renderMarkdownContent();
  bindMarkdownSourceEvents();
  restoreMarkdownScrollRatio(scrollRatio);
}

function currentMarkdownScrollRatio() {
  const scroller = currentMarkdownScroller();
  if (!scroller) return undefined;

  const scrollableHeight = scroller.scrollHeight - scroller.clientHeight;
  if (scrollableHeight <= 0) return 0;
  return scroller.scrollTop / scrollableHeight;
}

function restoreMarkdownScrollRatio(scrollRatio: number | undefined) {
  if (scrollRatio === undefined) return;

  requestAnimationFrame(() => {
    const scroller = currentMarkdownScroller();
    if (!scroller) return;

    const scrollableHeight = scroller.scrollHeight - scroller.clientHeight;
    scroller.scrollTop = Math.max(0, scrollableHeight) * scrollRatio;

    if (scroller instanceof HTMLTextAreaElement) {
      syncMarkdownSourceScroll(scroller);
    }
  });
}

function currentMarkdownScroller() {
  return app.querySelector<HTMLElement>(".markdown-preview, .markdown-source-editor, .markdown-empty");
}

function toggleHistoryPanel() {
  state.historyCollapsed = !state.historyCollapsed;
  saveHistoryCollapsed();
  render();
}

async function importFile() {
  const selected = await open({
    multiple: false,
    directory: false,
    filters: [{ name: "Document", extensions: ["pdf", "docx"] }],
  });

  if (typeof selected !== "string") return;

  await runTask(async () => {
    await flushActiveProjectSaves();
    stopChapterAudio();
    await syncSettingsBeforeProjectScan();
    state.activeProject = await invoke<ProjectDraft>("import_document", {
      sourcePath: selected,
    });
    state.projects = await invoke<ProjectSummary[]>("scan_projects");
  }, "导入完成");
  render();
}

async function refreshProjects(message = "历史已刷新") {
  await runTask(async () => {
    await syncSettingsBeforeProjectScan();
    state.projects = await invoke<ProjectSummary[]>("scan_projects");
  }, message);
  render();
}

async function syncSettingsBeforeProjectScan() {
  if (!state.settings) return;
  state.settings = await invoke<AppSettings>("save_app_settings", {
    settings: state.settings,
  });
}

async function openProject(projectDir: string) {
  await runTask(async () => {
    await flushActiveProjectSaves();
    stopChapterAudio();
    state.activeProject = await invoke<ProjectDraft>("open_project", { projectDir });
  }, "项目已打开");
  render();
}

async function createBlankDocument() {
  if (!state.settings) return;

  const title = window.prompt("请输入空白文档标题");
  const normalizedTitle = title?.trim();
  if (!normalizedTitle) return;

  await runTask(async () => {
    await flushActiveProjectSaves();
    stopChapterAudio();
    await syncSettingsBeforeProjectScan();
    state.activeProject = await invoke<ProjectDraft>("create_blank_project", {
      title: normalizedTitle,
    });
    state.projects = await invoke<ProjectSummary[]>("scan_projects");
    state.markdownMode = "source";
    draftDirty = false;
    markdownDirty = false;
  }, "空白文档已创建");
  render();
}

async function deleteHistoryProject(projectDir: string) {
  if (!projectDir) return;

  const project = state.projects.find((item) => item.projectDir === projectDir);
  const projectName = project?.projectName ?? projectDir;
  const confirmed = await confirm(
    `确定删除项目“${projectName}”？\n\n将删除该项目目录及其中的 Markdown、章节草稿、原文件副本和音频文件，无法撤销。`,
    {
      title: "删除项目",
      kind: "warning",
      okLabel: "删除",
      cancelLabel: "取消",
    },
  );
  if (!confirmed) return;

  await runTask(async () => {
    await syncSettingsBeforeProjectScan();
    const deletingActiveProject = state.activeProject?.summary.projectDir === projectDir;
    if (deletingActiveProject) {
      stopChapterAudio();
      window.clearTimeout(saveTimer);
      saveTimer = undefined;
      window.clearTimeout(markdownSaveTimer);
      markdownSaveTimer = undefined;
      draftDirty = false;
      markdownDirty = false;
    }
    await invoke("delete_project", { projectDir });
    if (deletingActiveProject) {
      state.activeProject = null;
    }
    state.projects = await invoke<ProjectSummary[]>("scan_projects");
  }, "项目已删除");
  render();
}

async function reextractHistoryProject(projectDir: string) {
  if (!projectDir || !state.settings) return;

  const project = state.projects.find((item) => item.projectDir === projectDir);
  const projectName = project?.projectName ?? projectDir;
  const keepLeadingNumber = state.settings.keepLeadingNumber;
  const prependChapterTitle = state.settings.prependChapterTitle;
  const confirmed = await confirm(
    `确定重新提取项目“${projectName}”？\n\n将从原始 PDF/DOCX 重新生成 Markdown，并覆盖当前待合成章节草稿，无法撤销。`,
    {
      title: "重新提取正文",
      kind: "warning",
      okLabel: "重新提取",
      cancelLabel: "取消",
    },
  );
  if (!confirmed) return;

  await runTask(async () => {
    await syncSettingsBeforeProjectScan();
    const reextractingActiveProject = state.activeProject?.summary.projectDir === projectDir;
    if (reextractingActiveProject) {
      stopChapterAudio();
      window.clearTimeout(saveTimer);
      saveTimer = undefined;
      window.clearTimeout(markdownSaveTimer);
      markdownSaveTimer = undefined;
      draftDirty = false;
      markdownDirty = false;
    }
    const updatedProject = await invoke<ProjectDraft>("reextract_project", {
      projectDir,
      keepLeadingNumber,
      prependChapterTitle,
    });
    if (reextractingActiveProject) {
      state.activeProject = updatedProject;
    }
    state.projects = await invoke<ProjectSummary[]>("scan_projects");
  }, "正文已重新提取");
  render();
}

async function pickWorkspace() {
  const defaultPath = state.settings?.workspaceDir.trim();
  const selected = await open({
    multiple: false,
    directory: true,
    ...(defaultPath ? { defaultPath } : {}),
  });

  if (!state.settings || typeof selected !== "string") return;
  state.settings.workspaceDir = selected;
  render();
  await refreshProjects("工作区已更新");
}

async function saveSettings() {
  if (!state.settings) return;
  await runTask(async () => {
    await syncSettingsBeforeProjectScan();
    state.projects = await invoke<ProjectSummary[]>("scan_projects");
  }, "设置已保存");
  state.settingsOpen = false;
  render();
}

async function previewVoice() {
  if (!state.settings) return;
  if (previewAudio) {
    stopPreviewAudio();
    state.message = "试听已停止";
    state.error = "";
    render();
    return;
  }

  await runTask(async () => {
    const preview = await invoke<AudioPreview>("preview_voice", {
      text: state.settings?.tts.previewText,
      voiceId: state.settings?.tts.voiceId,
      settings: state.settings?.tts,
    });
    playPreview(preview);
  }, "试听完成");
  render();
}

async function analyzeMarkdown() {
  if (!state.activeProject || !state.settings) return;
  const projectDir = state.activeProject.summary.projectDir;
  const keepLeadingNumber = state.settings.keepLeadingNumber;
  const prependChapterTitle = state.settings.prependChapterTitle;
  const confirmed = await confirm("自动分析会覆盖当前待合成章节草稿。", {
    title: "自动分析 Markdown",
    kind: "warning",
    okLabel: "自动分析",
    cancelLabel: "取消",
  });
  if (!confirmed) return;

  await runTask(async () => {
    await saveMarkdownNow();
    window.clearTimeout(saveTimer);
    saveTimer = undefined;
    draftDirty = false;
    state.activeProject = await invoke<ProjectDraft>("regenerate_draft", {
      projectDir,
      keepLeadingNumber,
      prependChapterTitle,
    });
  }, "章节已自动分析");
  render();
}

function addChapter() {
  const project = state.activeProject;
  if (!project) return;
  project.draft.chapters.push({
    id: crypto.randomUUID(),
    title: "New Chapter",
    content: "",
    collapsed: false,
    audioPath: null,
    status: "idle",
    updatedAt: new Date().toISOString(),
  });
  render();
  scheduleDraftSave();
}

async function handleChapterAction(action: string, element: HTMLElement) {
  const card = element.closest<HTMLElement>("[data-chapter-id]");
  const project = state.activeProject;
  if (!card || !project) return;
  const id = card.dataset.chapterId ?? "";
  const index = project.draft.chapters.findIndex((chapter) => chapter.id === id);
  if (index < 0) return;

  if (action === "toggle-chapter") {
    project.draft.chapters[index].collapsed = !project.draft.chapters[index].collapsed;
    render();
    scheduleDraftSave();
  }

  if (action === "delete-chapter") {
    project.draft.chapters.splice(index, 1);
    render();
    scheduleDraftSave();
  }

  if (action === "move-up" && index > 0) {
    swapChapters(index, index - 1);
  }

  if (action === "move-down" && index < project.draft.chapters.length - 1) {
    swapChapters(index, index + 1);
  }

  if (action === "play-chapter-audio") {
    await toggleChapterAudio(id);
  }

  if (action === "synthesize-chapter") {
    await synthesizeChapter(id);
  }
}

function swapChapters(left: number, right: number) {
  const chapters = state.activeProject?.draft.chapters;
  if (!chapters) return;
  [chapters[left], chapters[right]] = [chapters[right], chapters[left]];
  render();
  scheduleDraftSave();
}

async function synthesizeAll() {
  const project = state.activeProject;
  if (!project) return;

  try {
    await saveDraftNow();
    state.synthesizingAll = true;
    render();

    for (const chapter of [...project.draft.chapters]) {
      await synthesizeChapter(chapter.id, false);
    }

    state.message = "全部合成完成";
  } catch (error) {
    recordFrontendError("synthesizeAll", error);
  } finally {
    state.synthesizingAll = false;
    render();
  }
}

async function synthesizeChapter(chapterId: string, rerender = true) {
  if (!state.activeProject || !state.settings) return;

  try {
    if (playingChapterId === chapterId) {
      stopChapterAudio();
    }
    await saveDraftNow();

    const chapter = state.activeProject.draft.chapters.find((item) => item.id === chapterId);
    if (chapter) chapter.status = "synthesizing";
    render();

    const updated = await invoke<ChapterDraft>("synthesize_chapter", {
      projectDir: state.activeProject.summary.projectDir,
      chapterId,
      settings: state.settings.tts,
    });
    const index = state.activeProject.draft.chapters.findIndex((item) => item.id === chapterId);
    if (index >= 0) {
      state.activeProject.draft.chapters[index] = updated;
    }
    state.message = "合成完成";
    state.error = "";
  } catch (error) {
    const failed = state.activeProject.draft.chapters.find((item) => item.id === chapterId);
    if (failed) failed.status = "failed";
    recordFrontendError("synthesizeChapter", error);
  }

  if (rerender) render();
}

async function toggleChapterAudio(chapterId: string) {
  const project = state.activeProject;
  if (!project) return;

  if (playingChapterId === chapterId && chapterAudio) {
    stopChapterAudio();
    render();
    return;
  }

  stopChapterAudio();

  try {
    state.loading = true;
    state.error = "";
    render();
    const preview = await invoke<AudioPreview>("read_chapter_audio", {
      projectDir: project.summary.projectDir,
      chapterId,
    });
    playChapterAudio(chapterId, preview);
    state.message = "音频播放中";
  } catch (error) {
    recordFrontendError("chapterAudio.play", error);
  } finally {
    state.loading = false;
    render();
  }
}

function playChapterAudio(chapterId: string, preview: AudioPreview) {
  stopChapterAudio();

  const blob = new Blob([new Uint8Array(preview.audioBytes)], {
    type: preview.audioFormat,
  });
  chapterAudioUrl = URL.createObjectURL(blob);
  const objectUrl = chapterAudioUrl;
  const audio = new Audio(objectUrl);
  chapterAudio = audio;
  playingChapterId = chapterId;
  audio.addEventListener("ended", () => {
    if (chapterAudio === audio) {
      chapterAudio = undefined;
      playingChapterId = undefined;
    }
    if (chapterAudioUrl === objectUrl) {
      URL.revokeObjectURL(chapterAudioUrl);
      chapterAudioUrl = undefined;
    }
    render();
  });
  void audio.play().catch((error) => {
    stopChapterAudio();
    recordFrontendError("chapterAudio.playback", error);
    render();
  });
}

function stopChapterAudio() {
  if (chapterAudio) {
    chapterAudio.pause();
    chapterAudio.currentTime = 0;
    chapterAudio = undefined;
  }

  playingChapterId = undefined;

  if (chapterAudioUrl) {
    URL.revokeObjectURL(chapterAudioUrl);
    chapterAudioUrl = undefined;
  }
}

function updateChapterFromField(field: HTMLInputElement | HTMLTextAreaElement) {
  const project = state.activeProject;
  const card = field.closest<HTMLElement>("[data-chapter-id]");
  if (!project || !card) return;
  const chapter = project.draft.chapters.find((item) => item.id === card.dataset.chapterId);
  if (!chapter) return;

  if (field.dataset.field === "title") {
    chapter.title = field.value;
  } else if (field.dataset.field === "content") {
    chapter.content = field.value;
    refreshLiveParagraphAnalysis();
  }

  chapter.status = chapter.audioPath ? "idle" : chapter.status;
  chapter.updatedAt = new Date().toISOString();
  scheduleDraftSave();
}

function updateMarkdownSourceFromField(field: HTMLTextAreaElement) {
  const project = state.activeProject;
  if (!project) return;
  project.markdown = field.value;
  updateMarkdownSourceHighlight(field);
  scheduleMarkdownSave();
}

function updateMarkdownSourceHighlight(field: HTMLTextAreaElement, extractedKeys = extractedParagraphKeySet()) {
  const highlight = markdownSourceHighlightFor(field);
  if (!highlight) return;
  highlight.innerHTML = renderHighlightedMarkdownSource(field.value, extractedKeys);
  syncMarkdownSourceScroll(field);
}

function syncMarkdownSourceScroll(field: HTMLTextAreaElement) {
  const highlight = markdownSourceHighlightFor(field);
  if (!highlight) return;
  highlight.scrollTop = field.scrollTop;
  highlight.scrollLeft = field.scrollLeft;
}

function markdownSourceHighlightFor(field: HTMLTextAreaElement) {
  return field
    .closest<HTMLElement>(".markdown-source-shell")
    ?.querySelector<HTMLElement>(".markdown-source-highlight");
}

function updateSettingsFromField(field: HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement) {
  const settings = state.settings;
  if (!settings) return;
  const key = field.dataset.settings;

  if (key === "workspaceDir" && field instanceof HTMLInputElement) {
    settings.workspaceDir = field.value;
  }
  if (key === "keepLeadingNumber" && field instanceof HTMLInputElement) {
    settings.keepLeadingNumber = field.checked;
  }
  if (key === "prependChapterTitle" && field instanceof HTMLInputElement) {
    settings.prependChapterTitle = field.checked;
  }
  if (key === "voiceId") {
    settings.tts.voiceId = field.value;
  }
  if (key === "rate" || key === "volume" || key === "pitch") {
    settings.tts[key] = Number(field.value);
  }
  if (key === "previewText") {
    settings.tts.previewText = field.value;
  }
}

function scheduleDraftSave() {
  draftDirty = true;
  window.clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => {
    void saveDraftNow().catch((error) => {
      recordFrontendError("draft.autosave", error);
      render();
    });
  }, 700);
}

function scheduleMarkdownSave() {
  markdownDirty = true;
  window.clearTimeout(markdownSaveTimer);
  markdownSaveTimer = window.setTimeout(() => {
    void saveMarkdownNow().catch((error) => {
      recordFrontendError("markdown.autosave", error);
      render();
    });
  }, 700);
}

async function flushActiveProjectSaves() {
  await saveMarkdownNow();
  await saveDraftNow();
}

async function saveDraftNow() {
  const project = state.activeProject;
  if (!project) return;
  window.clearTimeout(saveTimer);
  saveTimer = undefined;
  if (!draftDirty) return;

  const currentMarkdown = project.markdown;
  const updatedProject = await invoke<ProjectDraft>("save_draft", {
    projectDir: project.summary.projectDir,
    draft: project.draft,
  });
  updatedProject.markdown = currentMarkdown;
  state.activeProject = updatedProject;
  draftDirty = false;
}

async function saveMarkdownNow() {
  const project = state.activeProject;
  if (!project) return;
  window.clearTimeout(markdownSaveTimer);
  markdownSaveTimer = undefined;
  if (!markdownDirty) return;

  await invoke("save_markdown", {
    projectDir: project.summary.projectDir,
    markdown: project.markdown,
  });
  markdownDirty = false;
}

async function runTask(task: () => Promise<void>, successMessage: string) {
  state.loading = true;
  state.error = "";
  render();

  try {
    await task();
    state.message = successMessage;
    state.error = "";
  } catch (error) {
    recordFrontendError(`task.${successMessage}`, error);
  } finally {
    state.loading = false;
  }
}

function playPreview(preview: AudioPreview) {
  stopPreviewAudio();

  const blob = new Blob([new Uint8Array(preview.audioBytes)], {
    type: preview.audioFormat,
  });
  previewUrl = URL.createObjectURL(blob);
  const objectUrl = previewUrl;
  const audio = new Audio(previewUrl);
  previewAudio = audio;
  audio.addEventListener("ended", () => {
    if (previewAudio === audio) {
      previewAudio = undefined;
    }
    if (previewUrl === objectUrl) {
      URL.revokeObjectURL(previewUrl);
      previewUrl = undefined;
    }
    render();
  });
  void audio.play().catch((error) => {
    stopPreviewAudio();
    recordFrontendError("preview.play", error);
    render();
  });
}

function stopPreviewAudio() {
  if (previewAudio) {
    previewAudio.pause();
    previewAudio.currentTime = 0;
    previewAudio = undefined;
  }

  if (previewUrl) {
    URL.revokeObjectURL(previewUrl);
    previewUrl = undefined;
  }
}

function activeTitle() {
  return state.activeProject?.summary.projectName ?? "工作台";
}

function renderStatusRight() {
  return hasActiveProgress()
    ? `<span class="spinner" aria-label="处理中"></span>`
    : `<span class="copyright status-text">Copyright@Tiller.Msk@gmail.com</span>`;
}

function hasActiveProgress() {
  return (
    state.loading ||
    state.synthesizingAll ||
    Boolean(state.activeProject?.draft.chapters.some((chapter) => chapter.status === "synthesizing" || chapter.status === "queued"))
  );
}

function hasProjectSource(project: ProjectSummary) {
  return project.sourcePath.trim().length > 0;
}

function disableWithoutProject() {
  return state.activeProject ? "" : "disabled";
}

function disableWithoutProjectOrBusy() {
  return state.activeProject && !state.synthesizingAll ? "" : "disabled";
}

function workspaceGridStyle() {
  return `grid-template-columns: ${workspaceGridTemplate()}`;
}

function workspaceGridTemplate() {
  const [history, markdown, chapters] = panelRatios.map(formatRatio);
  if (state.historyCollapsed) {
    return `${HISTORY_COLLAPSED_WIDTH}px 0 minmax(${PANEL_MIN_WIDTHS[1]}px, ${markdown}fr) 8px minmax(${PANEL_MIN_WIDTHS[2]}px, ${chapters}fr)`;
  }

  return `minmax(${PANEL_MIN_WIDTHS[0]}px, ${history}fr) 8px minmax(${PANEL_MIN_WIDTHS[1]}px, ${markdown}fr) 8px minmax(${PANEL_MIN_WIDTHS[2]}px, ${chapters}fr)`;
}

function applyWorkspaceGrid(workspace: HTMLElement) {
  workspace.style.gridTemplateColumns = workspaceGridTemplate();
}

function loadPanelRatios(): PanelRatios {
  try {
    const raw = localStorage.getItem(PANEL_RATIOS_STORAGE_KEY);
    if (!raw) return DEFAULT_PANEL_RATIOS;
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed) || parsed.length !== 3) return DEFAULT_PANEL_RATIOS;
    const ratios = parsed.map(Number);
    if (ratios.some((value) => !Number.isFinite(value) || value <= 0)) {
      return DEFAULT_PANEL_RATIOS;
    }
    return ratios as PanelRatios;
  } catch {
    return DEFAULT_PANEL_RATIOS;
  }
}

function savePanelRatios() {
  try {
    localStorage.setItem(
      PANEL_RATIOS_STORAGE_KEY,
      JSON.stringify(panelRatios.map((ratio) => Number(ratio.toFixed(4)))),
    );
  } catch {
    state.message = "栏宽已调整";
  }
}

function loadHistoryCollapsed() {
  try {
    return localStorage.getItem(HISTORY_COLLAPSED_STORAGE_KEY) === "true";
  } catch {
    return false;
  }
}

function saveHistoryCollapsed() {
  try {
    localStorage.setItem(HISTORY_COLLAPSED_STORAGE_KEY, String(state.historyCollapsed));
  } catch {
    state.message = state.historyCollapsed ? "历史已收起" : "历史已展开";
  }
}

function widthsToRatios(widths: PanelRatios): PanelRatios {
  const totalWidth = widths.reduce((sum, width) => sum + width, 0);
  const totalRatio = DEFAULT_PANEL_RATIOS.reduce((sum, ratio) => sum + ratio, 0);
  if (totalWidth <= 0) return DEFAULT_PANEL_RATIOS;

  return widths.map((width) => Math.max(0.1, (width / totalWidth) * totalRatio)) as PanelRatios;
}

function formatRatio(value: number) {
  return Number(value.toFixed(4)).toString();
}

function clamp(value: number, min: number, max: number) {
  return Math.min(Math.max(value, min), max);
}

function statusLabel(status: SynthesisStatus) {
  const labels: Record<SynthesisStatus, string> = {
    idle: "! 未合成",
    queued: "等待中",
    synthesizing: "合成中",
    success: "成功",
    failed: "失败",
  };
  return labels[status] ?? status;
}

function stringifyError(error: unknown) {
  if (error instanceof Error) return error.message;
  return String(error);
}

function recordFrontendError(action: string, error: unknown) {
  const message = stringifyError(error);
  state.error = message;
  void logFrontendEvent("error", action, message);
}

async function logFrontendEvent(level: "error" | "warn" | "info", action: string, message: string) {
  try {
    await invoke("log_frontend_event", { level, action, message });
  } catch (logError) {
    console.error("前端日志写入失败", logError, { level, action, message });
  }
}

function stripHtmlTags(value: string) {
  return value.replace(/<[^>]*>/g, "");
}

function decodeBasicEntities(value: string) {
  return value
    .replace(/&nbsp;/g, " ")
    .replace(/&amp;/g, "&")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, "\"")
    .replace(/&#039;/g, "'")
    .replace(/&#39;/g, "'")
    .replace(/&apos;/g, "'");
}

function escapeHtml(value: string) {
  return value
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#039;");
}

function escapeAttribute(value: string) {
  return escapeHtml(value);
}
