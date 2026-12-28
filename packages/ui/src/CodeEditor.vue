<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import * as monaco from 'monaco-editor'
import EditorWorker from 'monaco-editor/editor/editor.worker?worker'
import JsonWorker from 'monaco-editor/language/json/json.worker?worker'

/**
 * 编辑器直接使用 Monaco（VS Code 同款内核），查找/替换、折叠、括号配对、
 * 右键菜单、多光标等全部由 Monaco 自带。
 */
type MonacoWorkerEnvironment = {
    getWorker: (workerId: string, label: string) => Worker
}
;(self as unknown as { MonacoEnvironment: MonacoWorkerEnvironment }).MonacoEnvironment = {
    getWorker(_workerId: string, label: string) {
        if (label === 'json') return new JsonWorker()
        return new EditorWorker()
    },
}

const props = withDefaults(
    defineProps<{
        modelValue: string
        language?: 'json' | 'yaml' | 'plain'
        readonly?: boolean
        minHeight?: string
    }>(),
    {
        language: 'yaml',
        readonly: false,
        minHeight: '380px',
    },
)

const emit = defineEmits<{
    (e: 'update:modelValue', v: string): void
}>()

const host = ref<HTMLElement | null>(null)
let editor: monaco.editor.IStandaloneCodeEditor | null = null
let themeObserver: MutationObserver | null = null

function langId(lang: 'json' | 'yaml' | 'plain') {
    if (lang === 'json') return 'json'
    if (lang === 'yaml') return 'yaml'
    return 'plaintext'
}

function cssVar(name: string, fallback: string) {
    const value = getComputedStyle(document.documentElement).getPropertyValue(name).trim()
    return /^#[0-9a-fA-F]{6}$/.test(value) ? value : fallback
}

/** #RRGGBB + alpha → #RRGGBBAA */
function alpha(hex: string, a: string) {
    return `${hex}${a}`
}

/**
 * 用项目主题变量生成 Monaco 主题，深浅色共用一套 token 配色，
 * 切换 data-theme 时重新定义并应用。
 */
function applyEditorTheme() {
    const dark = document.documentElement.getAttribute('data-theme') !== 'thorn-light'
    const base100 = cssVar('--color-base-100', dark ? '#1a1e25' : '#ffffff')
    const base200 = cssVar('--color-base-200', dark ? '#12151b' : '#f4f6f9')
    const base300 = cssVar('--color-base-300', dark ? '#2c333d' : '#e2e7ee')
    const content = cssVar('--color-base-content', dark ? '#e2e7ee' : '#182029')
    const primary = cssVar('--color-primary', '#3b82f6')
    const success = cssVar('--color-success', '#22c55e')
    const warning = cssVar('--color-warning', '#f59e0b')
    const error = cssVar('--color-error', '#ef4444')
    const comment = dark ? '#7b8798' : '#8a94a3'

    monaco.editor.defineTheme('thorn-editor', {
        base: dark ? 'vs-dark' : 'vs',
        inherit: true,
        rules: [
            { token: 'comment', foreground: comment.replace('#', ''), fontStyle: 'italic' },
            { token: 'string', foreground: success.replace('#', '') },
            { token: 'string.key.json', foreground: primary.replace('#', '') },
            { token: 'string.value.json', foreground: success.replace('#', '') },
            { token: 'number', foreground: warning.replace('#', '') },
            { token: 'keyword', foreground: primary.replace('#', '') },
            { token: 'type', foreground: primary.replace('#', '') },
            { token: 'tag', foreground: primary.replace('#', '') },
            { token: 'attribute.name', foreground: primary.replace('#', '') },
            { token: 'delimiter', foreground: comment.replace('#', '') },
            { token: 'operator', foreground: comment.replace('#', '') },
        ],
        colors: {
            'editor.background': base100,
            'editor.foreground': content,
            'editorGutter.background': base200,
            'editorLineNumber.foreground': alpha(content, '59'),
            'editorLineNumber.activeForeground': alpha(content, 'B3'),
            'editor.lineHighlightBackground': alpha(content, '0D'),
            'editor.lineHighlightBorder': '#00000000',
            'editor.selectionBackground': alpha(primary, '44'),
            'editor.inactiveSelectionBackground': alpha(primary, '26'),
            'editor.selectionHighlightBackground': alpha(primary, '22'),
            'editorCursor.foreground': primary,
            'editorIndentGuide.background1': alpha(content, '1A'),
            'editorIndentGuide.activeBackground1': alpha(content, '33'),
            'editorBracketMatch.background': alpha(primary, '26'),
            'editorBracketMatch.border': alpha(primary, '66'),
            'editor.findMatchBackground': alpha(warning, '55'),
            'editor.findMatchBorder': warning,
            'editor.findMatchHighlightBackground': alpha(warning, '2E'),
            'editorWidget.background': base100,
            'editorWidget.foreground': content,
            'editorWidget.border': base300,
            'editorHoverWidget.background': base100,
            'editorHoverWidget.border': base300,
            'input.background': base200,
            'input.foreground': content,
            'input.border': base300,
            'inputOption.activeBackground': alpha(primary, '33'),
            'inputOption.activeBorder': primary,
            'inputOption.activeForeground': content,
            focusBorder: primary,
            'menu.background': base100,
            'menu.foreground': content,
            'menu.border': base300,
            'menu.selectionBackground': alpha(primary, '26'),
            'list.hoverBackground': alpha(content, '14'),
            'scrollbarSlider.background': alpha(content, '1F'),
            'scrollbarSlider.hoverBackground': alpha(content, '33'),
            'scrollbarSlider.activeBackground': alpha(content, '4D'),
            'editorOverviewRuler.border': '#00000000',
            'editorError.foreground': error,
            'editorWarning.foreground': warning,
        },
    })
    monaco.editor.setTheme('thorn-editor')
}

onMounted(() => {
    if (!host.value) return
    applyEditorTheme()

    editor = monaco.editor.create(host.value, {
        value: props.modelValue,
        language: langId(props.language),
        theme: 'thorn-editor',
        readOnly: props.readonly,
        automaticLayout: true,
        fontFamily: "'JetBrains Mono', 'Cascadia Mono', Consolas, monospace",
        fontSize: 12.5,
        lineHeight: 20,
        tabSize: 2,
        minimap: { enabled: false },
        folding: true,
        glyphMargin: false,
        lineNumbersMinChars: 3,
        lineDecorationsWidth: 8,
        renderLineHighlight: 'all',
        scrollBeyondLastLine: false,
        smoothScrolling: true,
        cursorBlinking: 'smooth',
        overviewRulerBorder: false,
        overviewRulerLanes: 0,
        padding: { top: 8, bottom: 8 },
        scrollbar: {
            verticalScrollbarSize: 10,
            horizontalScrollbarSize: 10,
            useShadows: false,
        },
        contextmenu: true,
        fixedOverflowWidgets: true,
    })

    editor.onDidChangeModelContent(() => {
        if (!editor) return
        const value = editor.getValue()
        if (value !== props.modelValue) emit('update:modelValue', value)
    })

    themeObserver = new MutationObserver(() => applyEditorTheme())
    themeObserver.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] })
})

watch(
    () => props.modelValue,
    (next) => {
        if (editor && next !== editor.getValue()) editor.setValue(next)
    },
)

watch(
    () => props.language,
    (next) => {
        const model = editor?.getModel()
        if (model) monaco.editor.setModelLanguage(model, langId(next))
    },
)

watch(
    () => props.readonly,
    (next) => editor?.updateOptions({ readOnly: next }),
)

onBeforeUnmount(() => {
    themeObserver?.disconnect()
    themeObserver = null
    editor?.dispose()
    editor = null
})
</script>

<template>
    <!-- 编辑器绝对定位，不会撑高外框；父级用 flex-1 就能让它占满剩余高度 -->
    <div class="relative overflow-hidden rounded-lg border border-base-300" :style="{ minHeight }">
        <div ref="host" class="absolute inset-0" />
    </div>
</template>
