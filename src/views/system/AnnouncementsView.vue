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
import type { AnnouncementView, SaveAnnouncementReq } from '../../shared/api/models'
import { announcementApi } from '../../shared/api/modules/announcements'
import { formatTimeAgo } from '../../shared/utils/format'

/** 公告管理：发布到首页和用户中心的公告 */
const { hasPermission: can } = useAuth()
const { t } = useI18n()
const { pushToast } = useToast()
const { confirm } = useConfirm()

const AUDIENCES = [
    { value: 'all' as const, label: '所有人' },
    { value: 'users' as const, label: '登录用户' },
]
const DISPLAYS = [
    { value: 'popup' as const, label: '弹窗' },
    { value: 'banner' as const, label: '顶部横幅' },
    { value: 'list' as const, label: '仅公告列表' },
]
const labelOf = (options: { value: string; label: string }[], value: string) =>
    options.find((o) => o.value === value)?.label ?? value

const announcements = ref<AnnouncementView[]>([])
const loading = ref(true)
const busy = ref(false)

async function reload() {
    try {
        announcements.value = await announcementApi.list()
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

const blank = (): SaveAnnouncementReq => ({
    title: '',
    body: '',
    title_en: '',
    body_en: '',
    audience: 'all',
    display: 'popup',
    enabled: true,
})
const toReq = (a: AnnouncementView): SaveAnnouncementReq => ({
    title: a.title,
    body: a.body,
    title_en: a.title_en,
    body_en: a.body_en,
    audience: a.audience,
    display: a.display,
    enabled: a.enabled,
})

function toggle(a: AnnouncementView) {
    void run(
        () => announcementApi.update(a.id, { ...toReq(a), enabled: !a.enabled }),
        a.enabled ? '公告已下线' : '公告已发布',
    )
}

async function republish(a: AnnouncementView) {
    const ok = await confirm({
        title: `重新推送「${a.title}」？`,
        body: '看过的人也会再看到一次。',
        action: '重新推送',
    })
    if (!ok) return
    void run(() => announcementApi.update(a.id, { ...toReq(a), republish: true }), '已重新推送')
}

async function remove(a: AnnouncementView) {
    const ok = await confirm({
        title: `删除公告「${a.title}」？`,
        action: '删除',
        danger: true,
    })
    if (!ok) return
    void run(() => announcementApi.remove(a.id), '已删除')
}

// ---- 编辑弹窗 ----
const LANGS = [
    { value: 'zh' as const, label: '中文' },
    { value: 'en' as const, label: 'English' },
]
const modalOpen = ref(false)
const editingId = ref<number | null>(null)
const lang = ref<'zh' | 'en'>('zh')
const form = reactive<SaveAnnouncementReq>(blank())

function openEditor(a?: AnnouncementView) {
    editingId.value = a?.id ?? null
    lang.value = 'zh'
    Object.assign(form, a ? toReq(a) : blank())
    modalOpen.value = true
}

async function save() {
    if (!form.title.trim() || !form.body.trim()) {
        lang.value = 'zh'
        pushToast('warning', '请填写中文的标题和内容')
        return
    }
    const id = editingId.value
    const ok = await run(
        () => (id === null ? announcementApi.create(form) : announcementApi.update(id, form)),
        id === null && form.enabled ? '公告已发布' : '已保存',
    )
    if (ok) modalOpen.value = false
}
</script>

<template>
    <div class="flex min-h-full flex-col">
        <ModuleHeader :title="t('nav.announcements')">
            <template #actions>
                <button
                    v-if="can('announcements:create')"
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
                    新增公告
                </button>
            </template>
        </ModuleHeader>
        <SubPageTabs module="system" />

        <main class="page-shell flex flex-1 flex-col pt-4 pb-5">
            <section class="panel overflow-hidden">
                <div v-if="announcements.length === 0" class="py-12 text-center text-[13px] text-base-content/55">
                    {{ loading ? '加载中…' : '还没有公告' }}
                </div>
                <table v-else class="table table-sm w-full table-fixed text-[13px]">
                    <thead>
                        <tr class="border-b border-base-300/60 text-[12px] text-base-content/60">
                            <th>公告</th>
                            <th class="hidden w-28 sm:table-cell">可见范围</th>
                            <th class="hidden w-28 sm:table-cell">展示方式</th>
                            <th class="w-24">状态</th>
                            <th class="hidden w-32 md:table-cell">发布时间</th>
                            <th class="w-16 text-right">操作</th>
                        </tr>
                    </thead>
                    <tbody>
                        <tr v-for="a in announcements" :key="a.id" class="border-b border-base-300/40">
                            <td>
                                <div class="truncate font-medium">{{ a.title }}</div>
                                <div class="sub mt-0.5 truncate text-[12px]">{{ a.body }}</div>
                            </td>
                            <td class="hidden sm:table-cell">{{ labelOf(AUDIENCES, a.audience) }}</td>
                            <td class="hidden sm:table-cell">{{ labelOf(DISPLAYS, a.display) }}</td>
                            <td>
                                <span
                                    class="rounded-full px-2 py-0.5 text-[12px] font-medium whitespace-nowrap"
                                    :class="
                                        a.enabled
                                            ? 'bg-success/10 text-success'
                                            : 'bg-base-content/[0.07] text-base-content/55'
                                    ">
                                    {{ a.enabled ? '已发布' : a.published_at ? '已下线' : '草稿' }}
                                </span>
                            </td>
                            <td class="sub num hidden text-[12px] md:table-cell">
                                {{ a.published_at ? formatTimeAgo(a.published_at) : '—' }}
                            </td>
                            <td class="text-right">
                                <RowActions
                                    :items="[
                                        {
                                            label: '编辑',
                                            hidden: !can('announcements:update'),
                                            onSelect: () => openEditor(a),
                                        },
                                        {
                                            label: '重新推送',
                                            hidden: !can('announcements:update') || !a.enabled,
                                            onSelect: () => republish(a),
                                        },
                                        {
                                            label: a.enabled ? '下线' : '发布',
                                            hidden: !can('announcements:update'),
                                            onSelect: () => toggle(a),
                                        },
                                        {
                                            label: '删除',
                                            danger: true,
                                            hidden: !can('announcements:delete'),
                                            onSelect: () => remove(a),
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
            :title="editingId === null ? '新增公告' : '编辑公告'"
            width="max-w-xl"
            @close="modalOpen = false">
            <template #head-actions>
                <Segmented v-model="lang" :options="LANGS" size="xs" label="语言" />
            </template>
            <form id="notice-form" class="flex flex-col gap-3.5" @submit.prevent="save">
                <template v-if="lang === 'zh'">
                    <FormField label="标题" for="notice-title" required>
                        <input
                            id="notice-title"
                            v-model="form.title"
                            type="text"
                            maxlength="100"
                            class="input input-sm w-full"
                            data-autofocus />
                    </FormField>
                    <FormField label="内容" for="notice-body" required>
                        <textarea
                            id="notice-body"
                            v-model="form.body"
                            rows="7"
                            maxlength="5000"
                            class="textarea textarea-sm w-full text-[13px] leading-relaxed" />
                    </FormField>
                </template>
                <template v-else>
                    <FormField label="标题（英文）" for="notice-title-en">
                        <input
                            id="notice-title-en"
                            v-model="form.title_en"
                            type="text"
                            maxlength="100"
                            class="input input-sm w-full"
                            placeholder="留空则显示中文" />
                    </FormField>
                    <FormField label="内容（英文）" for="notice-body-en">
                        <textarea
                            id="notice-body-en"
                            v-model="form.body_en"
                            rows="7"
                            maxlength="5000"
                            class="textarea textarea-sm w-full text-[13px] leading-relaxed"
                            placeholder="留空则显示中文" />
                    </FormField>
                </template>
                <div class="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
                    <FormField label="可见范围">
                        <Segmented v-model="form.audience" :options="AUDIENCES" block label="可见范围" />
                    </FormField>
                    <FormField label="展示方式">
                        <Segmented v-model="form.display" :options="DISPLAYS" block label="展示方式" />
                    </FormField>
                </div>
                <ToggleRow v-model="form.enabled" label="发布" />
            </form>
            <template #footer>
                <button type="button" class="btn btn-ghost btn-sm h-8 min-h-8" @click="modalOpen = false">取消</button>
                <button type="submit" form="notice-form" class="btn btn-primary btn-sm h-8 min-h-8" :disabled="busy">
                    <span v-if="busy" class="loading loading-spinner loading-xs" />
                    保存
                </button>
            </template>
        </ModalShell>
    </div>
</template>
