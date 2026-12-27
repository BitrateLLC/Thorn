<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { useAuth } from '../../composables/useAuth'
import { useConfirm } from '../../composables/useConfirm'
import { useToast } from '../../composables/useToast'
import type {
    MailAudienceOptions,
    MailCampaign,
    MailCampaignAction,
    MailTemplates,
    SaveMailCampaignReq,
} from '../../shared/api/models'
import { mailApi } from '../../shared/api/modules/mail'
import { formatTimeAgo } from '../../shared/utils/format'
import RowActions from '../ui/RowActions.vue'
import CampaignEditor from './CampaignEditor.vue'
import { audienceLabel, CAMPAIGN_STATUS, fullTime } from './labels'

/** 群发邮件：列表、进度和发送控制 */
const emit = defineEmits<{ showLog: [campaign: MailCampaign] }>()

const { hasPermission: can } = useAuth()
const { pushToast } = useToast()
const { confirm } = useConfirm()

const campaigns = ref<MailCampaign[]>([])
const templates = ref<MailTemplates>({ system: [], custom: [], variables: [] })
const options = ref<MailAudienceOptions>({ plans: [], groups: [] })
const loading = ref(true)
const busy = ref(false)

const fail = (err: unknown) => pushToast('error', err instanceof Error ? err.message : String(err))

let timer: number | undefined
let gone = false
/** 有邮件在发送时每隔几秒刷新一次进度 */
async function reload() {
    window.clearTimeout(timer)
    try {
        campaigns.value = await mailApi.campaigns()
    } catch (err) {
        fail(err)
    } finally {
        loading.value = false
    }
    if (!gone && campaigns.value.some((c) => c.status === 'sending')) {
        timer = window.setTimeout(() => void reload(), 3000)
    }
}
onMounted(async () => {
    void reload()
    try {
        ;[templates.value, options.value] = await Promise.all([mailApi.templates(), mailApi.audienceOptions()])
    } catch (err) {
        fail(err)
    }
})
onBeforeUnmount(() => {
    gone = true
    window.clearTimeout(timer)
})

async function run(action: () => Promise<unknown>, done: string) {
    if (busy.value) return
    busy.value = true
    try {
        await action()
        pushToast('success', done)
    } catch (err) {
        fail(err)
    } finally {
        busy.value = false
        await reload()
    }
}

const DONE: Record<MailCampaignAction, string> = {
    send: '已开始发送',
    pause: '已暂停',
    resume: '继续发送',
    retry: '正在重发失败的邮件',
}
const act = (c: MailCampaign, action: MailCampaignAction) => run(() => mailApi.act(c.id, action), DONE[action])

function duration(minutes: number): string {
    if (minutes < 1) return '1 分钟以内'
    if (minutes < 60) return `约 ${Math.ceil(minutes)} 分钟`
    return `约 ${(minutes / 60).toFixed(1)} 小时`
}

/** 发出去就收不回来了，先核对人数 */
async function send(c: MailCampaign) {
    let count: number
    try {
        count = (await mailApi.countAudience(c.audience)).count
    } catch (err) {
        fail(err)
        return
    }
    if (count === 0) {
        pushToast('warning', '没有符合条件的收件人')
        return
    }
    const ok = await confirm({
        title: `发送给 ${count} 人？`,
        details: [
            { label: '主题', value: c.subject },
            { label: '收件人', value: audienceLabel(c.audience, options.value) },
            { label: '预计用时', value: duration(count / c.per_minute) },
        ],
        action: '发送',
    })
    if (ok) await act(c, 'send')
}

async function remove(c: MailCampaign) {
    const left = c.progress.total - c.progress.sent - c.progress.failed - c.progress.skipped
    const ok = await confirm({
        title: `删除「${c.subject}」？`,
        body: c.status === 'paused' && left > 0 ? `还没发出的 ${left} 封不会再发送。` : undefined,
        action: '删除',
        danger: true,
    })
    if (ok) await run(() => mailApi.removeCampaign(c.id), '已删除')
}

// ---- 编辑弹窗 ----
const editorOpen = ref(false)
const editing = ref<MailCampaign | null>(null)
const start = ref<Partial<SaveMailCampaignReq>>({})

function open(campaign: MailCampaign | null, from: Partial<SaveMailCampaignReq> = {}) {
    editing.value = campaign
    start.value = from
    editorOpen.value = true
}
function copy(c: MailCampaign) {
    open(null, {
        subject: c.subject,
        body: c.body,
        format: c.format,
        audience: c.audience,
        per_minute: c.per_minute,
    })
}

async function save(req: SaveMailCampaignReq, thenSend: boolean) {
    if (busy.value) return
    busy.value = true
    let saved: MailCampaign
    try {
        saved = editing.value
            ? await mailApi.updateCampaign(editing.value.id, req)
            : await mailApi.createCampaign(req)
    } catch (err) {
        fail(err)
        return
    } finally {
        busy.value = false
    }
    editorOpen.value = false
    if (!thenSend) pushToast('success', '已存为草稿')
    await reload()
    if (thenSend) await send(saved)
}

defineExpose({ create: () => open(null), createFrom: (from: Partial<SaveMailCampaignReq>) => open(null, from) })
</script>

<template>
    <section class="panel overflow-hidden">
        <div v-if="campaigns.length === 0" class="py-12 text-center text-[13px] text-base-content/55">
            {{ loading ? '加载中…' : '还没有群发邮件' }}
        </div>
        <table v-else class="table table-sm w-full table-fixed text-[13px]">
            <thead>
                <tr class="border-b border-base-300/60 text-[12px] text-base-content/60">
                    <th>主题</th>
                    <th class="hidden w-44 lg:table-cell">收件人</th>
                    <th class="w-28 sm:w-44">进度</th>
                    <th class="w-20 sm:w-24">状态</th>
                    <th class="hidden w-28 md:table-cell">时间</th>
                    <th class="w-14 text-right">操作</th>
                </tr>
            </thead>
            <tbody>
                <tr v-for="c in campaigns" :key="c.id" class="border-b border-base-300/40">
                    <td>
                        <button
                            type="button"
                            class="block max-w-full truncate text-left font-medium hover:underline"
                            @click="open(c)">
                            {{ c.subject }}
                        </button>
                        <div
                            v-if="c.last_error"
                            class="mt-0.5 truncate text-[12px] text-error"
                            :title="c.last_error">
                            {{ c.last_error }}
                        </div>
                    </td>
                    <td class="hidden truncate lg:table-cell" :title="audienceLabel(c.audience, options)">
                        {{ audienceLabel(c.audience, options) }}
                    </td>
                    <td>
                        <span v-if="c.status === 'draft'" class="text-base-content/45">—</span>
                        <template v-else>
                            <div class="num text-[12.5px]">
                                {{ c.progress.sent }} / {{ c.progress.total }}
                                <span v-if="c.progress.failed" class="ml-1.5 text-error">
                                    失败 {{ c.progress.failed }}
                                </span>
                            </div>
                            <div class="mt-1 flex h-1 w-full overflow-hidden rounded-full bg-base-content/10">
                                <span
                                    class="bg-success transition-[width]"
                                    :style="{ width: `${(c.progress.sent / Math.max(1, c.progress.total)) * 100}%` }" />
                                <span
                                    class="bg-error transition-[width]"
                                    :style="{
                                        width: `${(c.progress.failed / Math.max(1, c.progress.total)) * 100}%`,
                                    }" />
                            </div>
                        </template>
                    </td>
                    <td>
                        <span
                            class="rounded-full px-2 py-0.5 text-[12px] font-medium whitespace-nowrap"
                            :class="CAMPAIGN_STATUS[c.status].tone">
                            {{ CAMPAIGN_STATUS[c.status].label }}
                        </span>
                    </td>
                    <td
                        class="sub num hidden text-[12px] md:table-cell"
                        :title="fullTime(c.finished_at ?? c.started_at ?? c.created_at)">
                        {{ formatTimeAgo(c.finished_at ?? c.started_at ?? c.created_at) }}
                    </td>
                    <td class="text-right">
                        <RowActions
                            :items="[
                                {
                                    label: '发送',
                                    hidden: c.status !== 'draft' || !can('mail:update'),
                                    onSelect: () => send(c),
                                },
                                {
                                    label: '编辑',
                                    hidden: c.status !== 'draft' || !can('mail:update'),
                                    onSelect: () => open(c),
                                },
                                {
                                    label: '暂停',
                                    hidden: c.status !== 'sending' || !can('mail:update'),
                                    onSelect: () => act(c, 'pause'),
                                },
                                {
                                    label: '继续发送',
                                    hidden:
                                        c.status !== 'paused' ||
                                        c.progress.sent + c.progress.failed + c.progress.skipped >=
                                            c.progress.total ||
                                        !can('mail:update'),
                                    onSelect: () => act(c, 'resume'),
                                },
                                {
                                    label: '重发失败的',
                                    hidden:
                                        !['paused', 'done'].includes(c.status) ||
                                        c.progress.failed === 0 ||
                                        !can('mail:update'),
                                    onSelect: () => act(c, 'retry'),
                                },
                                {
                                    label: '发送日志',
                                    hidden: c.status === 'draft',
                                    onSelect: () => emit('showLog', c),
                                },
                                { label: '复制', hidden: !can('mail:create'), onSelect: () => copy(c) },
                                {
                                    label: '删除',
                                    danger: true,
                                    hidden: c.status === 'sending' || !can('mail:delete'),
                                    onSelect: () => remove(c),
                                },
                            ]" />
                    </td>
                </tr>
            </tbody>
        </table>
    </section>

    <CampaignEditor
        :open="editorOpen"
        :campaign="editing"
        :start="start"
        :templates="templates"
        :options="options"
        :busy="busy"
        @close="editorOpen = false"
        @save="save" />
</template>
