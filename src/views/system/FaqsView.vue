<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue'
import ModalShell from '../../components/layout/ModalShell.vue'
import ModuleHeader from '../../components/layout/ModuleHeader.vue'
import SubPageTabs from '../../components/layout/SubPageTabs.vue'
import FormField from '../../components/ui/FormField.vue'
import RowActions from '../../components/ui/RowActions.vue'
import Segmented from '../../components/ui/Segmented.vue'
import ToggleRow from '../../components/ui/ToggleRow.vue'
import { useAuth } from '../../composables/useAuth'
import { useConfirm } from '../../composables/useConfirm'
import { useToast } from '../../composables/useToast'
import { useI18n } from '../../i18n'
import type { FaqView, SaveFaqReq } from '../../shared/api/models'
import { faqApi } from '../../shared/api/modules/faqs'
import { formatTimeAgo } from '../../shared/utils/format'

/** 问题管理：首页「常见问题」的内容和顺序 */
const { hasPermission: can } = useAuth()
const { t } = useI18n()
const { pushToast } = useToast()
const { confirm } = useConfirm()

const faqs = ref<FaqView[]>([])
const loading = ref(true)
const busy = ref(false)

async function reload() {
    try {
        faqs.value = await faqApi.list()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        loading.value = false
    }
}
onMounted(() => void reload())

/** 执行一次改动，成功后提示并刷新列表 */
async function run(action: () => Promise<unknown>, done: string): Promise<boolean> {
    if (busy.value) return false
    busy.value = true
    try {
        await action()
        pushToast('success', done)
        await reload()
        return true
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
        return false
    } finally {
        busy.value = false
    }
}

const toReq = ({ question, answer, question_en, answer_en, enabled }: FaqView): SaveFaqReq => ({
    question,
    answer,
    question_en,
    answer_en,
    enabled,
})

function toggle(f: FaqView) {
    void run(() => faqApi.update(f.id, { ...toReq(f), enabled: !f.enabled }), f.enabled ? '已隐藏' : '已显示')
}

function move(index: number, delta: number) {
    const ids = faqs.value.map((f) => f.id)
    ids.splice(index + delta, 0, ...ids.splice(index, 1))
    void run(() => faqApi.reorder(ids), '已调整顺序')
}

async function remove(f: FaqView) {
    const ok = await confirm({
        title: `删除「${f.question}」？`,
        action: '删除',
        danger: true,
    })
    if (!ok) return
    void run(() => faqApi.remove(f.id), '已删除')
}

// ---- 编辑弹窗 ----
const LANGS = [
    { value: 'zh' as const, label: '中文' },
    { value: 'en' as const, label: 'English' },
]
const modalOpen = ref(false)
const editingId = ref<number | null>(null)
const lang = ref<'zh' | 'en'>('zh')
const form = reactive<SaveFaqReq>({ question: '', answer: '', question_en: '', answer_en: '', enabled: true })

function openEditor(f?: FaqView) {
    editingId.value = f?.id ?? null
    lang.value = 'zh'
    Object.assign(form, f ? toReq(f) : { question: '', answer: '', question_en: '', answer_en: '', enabled: true })
    modalOpen.value = true
}

async function save() {
    if (!form.question.trim() || !form.answer.trim()) {
        lang.value = 'zh'
        pushToast('warning', '请填写中文的问题和回答')
        return
    }
    const id = editingId.value
    const ok = await run(() => (id === null ? faqApi.create(form) : faqApi.update(id, form)), '已保存')
    if (ok) modalOpen.value = false
}
</script>

<template>
    <div class="flex min-h-full flex-col">
        <ModuleHeader :title="t('nav.faqs')">
            <template #actions>
                <button
                    v-if="can('faqs:create')"
                    type="button"
                    class="btn btn-primary btn-sm h-9 min-h-9 px-3.5 text-[13.5px]"
                    @click="openEditor()">
                    <svg
                        viewBox="0 0 24 24"
                        class="h-3.5 w-3.5"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="2"
                        stroke-linecap="round"
                        aria-hidden="true">
                        <path d="M12 5v14M5 12h14" />
                    </svg>
                    新增问题
                </button>
            </template>
        </ModuleHeader>
        <SubPageTabs module="system" />

        <main class="page-shell flex flex-1 flex-col pt-4 pb-5">
            <section class="panel overflow-hidden">
                <div v-if="faqs.length === 0" class="py-12 text-center text-[13px] text-base-content/55">
                    {{ loading ? '加载中…' : '还没有问题，首页不会显示「常见问题」' }}
                </div>
                <table v-else class="table table-sm w-full table-fixed text-[13px]">
                    <thead>
                        <tr class="border-b border-base-300/60 text-[12px] text-base-content/60">
                            <th>问题</th>
                            <th class="w-24">状态</th>
                            <th class="hidden w-32 sm:table-cell">更新时间</th>
                            <th class="w-16 text-right">操作</th>
                        </tr>
                    </thead>
                    <tbody>
                        <tr v-for="(f, i) in faqs" :key="f.id" class="border-b border-base-300/40">
                            <td>
                                <div class="truncate font-medium">{{ f.question }}</div>
                                <div class="sub mt-0.5 truncate text-[12px]">{{ f.answer }}</div>
                            </td>
                            <td>
                                <span
                                    class="rounded-full px-2 py-0.5 text-[12px] font-medium whitespace-nowrap"
                                    :class="
                                        f.enabled
                                            ? 'bg-success/10 text-success'
                                            : 'bg-base-content/[0.07] text-base-content/55'
                                    ">
                                    {{ f.enabled ? '显示中' : '已隐藏' }}
                                </span>
                            </td>
                            <td class="sub num hidden text-[12px] sm:table-cell">{{ formatTimeAgo(f.updated_at) }}</td>
                            <td class="text-right">
                                <RowActions
                                    :items="[
                                        { label: '编辑', hidden: !can('faqs:update'), onSelect: () => openEditor(f) },
                                        {
                                            label: '上移',
                                            hidden: !can('faqs:update') || i === 0,
                                            onSelect: () => move(i, -1),
                                        },
                                        {
                                            label: '下移',
                                            hidden: !can('faqs:update') || i === faqs.length - 1,
                                            onSelect: () => move(i, 1),
                                        },
                                        {
                                            label: f.enabled ? '隐藏' : '显示',
                                            hidden: !can('faqs:update'),
                                            onSelect: () => toggle(f),
                                        },
                                        {
                                            label: '删除',
                                            danger: true,
                                            hidden: !can('faqs:delete'),
                                            onSelect: () => remove(f),
                                        },
                                    ]" />
                            </td>
                        </tr>
                    </tbody>
                </table>
            </section>
        </main>

        <ModalShell
            :open="modalOpen"
            :title="editingId === null ? '新增问题' : '编辑问题'"
            width="max-w-xl"
            @close="modalOpen = false">
            <template #head-actions>
                <Segmented v-model="lang" :options="LANGS" size="xs" label="语言" />
            </template>
            <form id="faq-form" class="flex flex-col gap-3.5" @submit.prevent="save">
                <template v-if="lang === 'zh'">
                    <FormField label="问题" for="faq-q" required>
                        <input
                            id="faq-q"
                            v-model="form.question"
                            type="text"
                            maxlength="200"
                            class="input input-sm w-full"
                            data-autofocus />
                    </FormField>
                    <FormField label="回答" for="faq-a" required>
                        <textarea
                            id="faq-a"
                            v-model="form.answer"
                            rows="6"
                            maxlength="5000"
                            class="textarea textarea-sm w-full text-[13px] leading-relaxed" />
                    </FormField>
                </template>
                <template v-else>
                    <FormField label="问题（英文）" for="faq-q-en">
                        <input
                            id="faq-q-en"
                            v-model="form.question_en"
                            type="text"
                            maxlength="200"
                            class="input input-sm w-full"
                            placeholder="留空则显示中文" />
                    </FormField>
                    <FormField label="回答（英文）" for="faq-a-en">
                        <textarea
                            id="faq-a-en"
                            v-model="form.answer_en"
                            rows="6"
                            maxlength="5000"
                            class="textarea textarea-sm w-full text-[13px] leading-relaxed"
                            placeholder="留空则显示中文" />
                    </FormField>
                </template>
                <ToggleRow v-model="form.enabled" label="在首页显示" />
            </form>
            <template #footer>
                <button type="button" class="btn btn-ghost btn-sm h-8 min-h-8" @click="modalOpen = false">取消</button>
                <button type="submit" form="faq-form" class="btn btn-primary btn-sm h-8 min-h-8" :disabled="busy">
                    <span v-if="busy" class="loading loading-spinner loading-xs" />
                    保存
                </button>
            </template>
        </ModalShell>
    </div>
</template>
