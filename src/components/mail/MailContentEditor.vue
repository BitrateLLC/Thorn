<script setup lang="ts">
import { computed, nextTick, ref } from 'vue'
import { siteName } from '../../composables/useSite'
import type { MailContent, MailFormat, MailVariable } from '../../shared/api/models'
import FormField from '../ui/FormField.vue'
import Segmented from '../ui/Segmented.vue'

/** 邮件的主题和正文：点变量插到光标处，预览时用示例内容代入 */
const props = defineProps<{ variables: MailVariable[]; readonly?: boolean }>()
const content = defineModel<MailContent>({ required: true })

const FORMATS = [
    { value: 'text' as MailFormat, label: '纯文本' },
    { value: 'html' as MailFormat, label: 'HTML' },
]
const MODES = [
    { value: 'edit' as const, label: '编辑' },
    { value: 'preview' as const, label: '预览' },
]
const mode = ref<'edit' | 'preview'>(props.readonly ? 'preview' : 'edit')

const subjectEl = ref<HTMLInputElement | null>(null)
const bodyEl = ref<HTMLTextAreaElement | null>(null)
const lastField = ref<'subject' | 'body'>('body')

async function insert(name: string) {
    const field = lastField.value
    const el = field === 'subject' ? subjectEl.value : bodyEl.value
    if (!el) return
    const text = content.value[field]
    const start = el.selectionStart ?? text.length
    const end = el.selectionEnd ?? start
    const mark = `{{${name}}}`
    content.value = { ...content.value, [field]: text.slice(0, start) + mark + text.slice(end) }
    await nextTick()
    el.focus()
    el.setSelectionRange(start + mark.length, start + mark.length)
}

const escapeHtml = (s: string) =>
    s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`).replace(/\n/g, '<br>')

function fill(text: string, escape: (s: string) => string = (s) => s): string {
    return text.replace(/\{\{([^{}]*)\}\}/g, (_, raw: string) => {
        const v = props.variables.find((x) => x.name === raw.trim())
        return v ? escape(v.name === 'site' ? siteName.value : v.sample) : ''
    })
}
const previewSubject = computed(() => fill(content.value.subject))
const previewBody = computed(() =>
    content.value.format === 'html' ? fill(content.value.body, escapeHtml) : fill(content.value.body),
)
</script>

<template>
    <div class="flex flex-col gap-3.5">
        <FormField label="主题" for="mail-subject" :required="!readonly">
            <input
                v-if="mode === 'edit'"
                id="mail-subject"
                ref="subjectEl"
                v-model="content.subject"
                type="text"
                maxlength="200"
                class="input input-sm w-full"
                @focus="lastField = 'subject'" />
            <div v-else class="flex h-8 items-center truncate text-[13px] font-medium">{{ previewSubject }}</div>
        </FormField>
        <FormField label="正文" for="mail-body" :required="!readonly">
            <template v-if="!readonly" #aside>
                <div class="flex items-center gap-2">
                    <Segmented v-model="content.format" :options="FORMATS" size="xs" label="格式" />
                    <Segmented v-model="mode" :options="MODES" size="xs" label="编辑或预览" />
                </div>
            </template>
            <textarea
                v-if="mode === 'edit'"
                id="mail-body"
                ref="bodyEl"
                v-model="content.body"
                maxlength="100000"
                spellcheck="false"
                class="textarea textarea-sm h-80 w-full text-[13px] leading-relaxed"
                :class="content.format === 'html' && 'num'"
                @focus="lastField = 'body'" />
            <!-- 沙箱里不能跑脚本，也碰不到面板 -->
            <iframe
                v-else-if="content.format === 'html'"
                sandbox=""
                title="邮件预览"
                class="h-80 w-full rounded-md border border-base-300 bg-white"
                :srcdoc="previewBody" />
            <pre
                v-else
                class="h-80 w-full overflow-auto rounded-md border border-base-300 p-3 font-sans text-[13px] leading-relaxed whitespace-pre-wrap"
                >{{ previewBody }}</pre
            >
        </FormField>
        <div v-if="mode === 'edit'" class="-mt-1.5 flex flex-wrap gap-1.5" role="group" aria-label="插入变量">
            <button
                v-for="v in variables"
                :key="v.name"
                type="button"
                class="rounded-md bg-base-content/[0.06] px-2 py-1 text-[12px] text-base-content/75 transition-colors hover:bg-base-content/[0.12] hover:text-base-content"
                :title="`{{${v.name}}}`"
                @mousedown.prevent
                @click="insert(v.name)">
                + {{ v.label }}
            </button>
        </div>
    </div>
</template>
