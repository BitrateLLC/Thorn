<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useToast } from '../../composables/useToast'
import type { MailLogPage } from '../../shared/api/models'
import { mailApi } from '../../shared/api/modules/mail'
import { formatClock, formatDay } from '../../shared/utils/format'
import TablePagination from '../common/TablePagination.vue'
import Select from '../ui/Select.vue'
import { fullTime, LOG_STATUS, MAIL_KINDS } from './labels'

/** 发送日志：面板发出的每一封邮件，campaign 只看某一次群发的 */
const props = defineProps<{ campaign: { id: number; subject: string } | null }>()
const emit = defineEmits<{ clearCampaign: [] }>()

const { pushToast } = useToast()

// 下拉框的选项值不能为空，用 all 表示不筛选
const kind = ref('all')
const status = ref('all')
const search = ref('')
const pageIndex = ref(0)
const pageSize = ref(20)
const page = ref<MailLogPage>({ items: [], total: 0 })
const loading = ref(true)

const KINDS = [
    { value: 'all', label: '全部类型' },
    ...Object.entries(MAIL_KINDS).map(([value, label]) => ({ value, label })),
]
const STATUSES = [
    { value: 'all', label: '全部状态' },
    ...Object.entries(LOG_STATUS).map(([value, { label }]) => ({ value, label })),
]
const pageCount = computed(() => Math.max(1, Math.ceil(page.value.total / pageSize.value)))

let latest = 0
async function reload() {
    const mine = ++latest
    try {
        const next = await mailApi.log({
            kind: kind.value === 'all' ? '' : kind.value,
            status: status.value === 'all' ? '' : status.value,
            campaign_id: props.campaign?.id ?? null,
            q: search.value.trim(),
            page: pageIndex.value + 1,
            page_size: pageSize.value,
        })
        if (mine === latest) page.value = next
    } catch (err) {
        if (mine === latest) pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        if (mine === latest) loading.value = false
    }
}
onMounted(() => void reload())

/** 筛选变了从第一页看起 */
function refilter() {
    pageIndex.value = 0
    void reload()
}
watch([kind, status, pageSize, () => props.campaign?.id], refilter)
let typing: number | undefined
watch(search, () => {
    window.clearTimeout(typing)
    typing = window.setTimeout(refilter, 300)
})
onBeforeUnmount(() => window.clearTimeout(typing))

function turn(by: number) {
    pageIndex.value += by
    void reload()
}
</script>

<template>
    <div class="flex flex-col gap-3">
        <div class="flex flex-wrap items-center gap-2">
            <input
                v-model="search"
                type="search"
                class="input input-sm w-full sm:w-60"
                placeholder="搜索收件地址 / 主题"
                aria-label="搜索收件地址或主题" />
            <Select v-model="kind" :options="KINDS" class="w-32" aria-label="类型" />
            <Select v-model="status" :options="STATUSES" class="w-28" aria-label="状态" />
            <button
                v-if="campaign"
                type="button"
                class="flex h-8 max-w-full items-center gap-1.5 rounded-md bg-primary/10 px-2.5 text-[12.5px]"
                title="查看全部"
                @click="emit('clearCampaign')">
                <span class="truncate">{{ campaign.subject }}</span>
                <span aria-hidden="true">×</span>
            </button>
        </div>
        <section class="panel overflow-hidden">
            <div v-if="page.items.length === 0" class="py-12 text-center text-[13px] text-base-content/55">
                {{ loading ? '加载中…' : '没有邮件' }}
            </div>
            <table v-else class="table table-sm w-full table-fixed text-[13px]">
                <thead>
                    <tr class="border-b border-base-300/60 text-[12px] text-base-content/60">
                        <th class="hidden w-36 md:table-cell">时间</th>
                        <th class="hidden w-28 sm:table-cell">类型</th>
                        <th class="w-40 sm:w-56">收件人</th>
                        <th>主题</th>
                        <th class="w-20 sm:w-24">状态</th>
                    </tr>
                </thead>
                <tbody>
                    <tr v-for="m in page.items" :key="m.id" class="border-b border-base-300/40">
                        <td class="num hidden whitespace-nowrap md:table-cell" :title="fullTime(m.updated_at)">
                            <span class="text-base-content/55">{{ formatDay(m.updated_at) }}</span>
                            <span class="ml-2">{{ formatClock(m.updated_at) }}</span>
                        </td>
                        <td class="hidden sm:table-cell">{{ MAIL_KINDS[m.kind] ?? m.kind }}</td>
                        <td>
                            <div class="num truncate" :title="m.recipient">{{ m.recipient }}</div>
                            <div v-if="m.username" class="sub truncate text-[12px]">{{ m.username }}</div>
                        </td>
                        <td>
                            <div class="truncate" :title="m.subject">{{ m.subject }}</div>
                            <div
                                v-if="m.error"
                                class="mt-0.5 text-[12px] break-words"
                                :class="m.status === 'failed' ? 'text-error' : 'text-base-content/55'">
                                {{ m.error }}
                            </div>
                        </td>
                        <td>
                            <span
                                class="rounded-full px-2 py-0.5 text-[12px] font-medium whitespace-nowrap"
                                :class="LOG_STATUS[m.status].tone">
                                {{ LOG_STATUS[m.status].label }}
                            </span>
                        </td>
                    </tr>
                </tbody>
            </table>
            <TablePagination
                v-if="page.total > 0"
                :total="page.total"
                :page-index="pageIndex"
                :page-count="pageCount"
                :page-size="pageSize"
                :can-prev="pageIndex > 0"
                :can-next="pageIndex + 1 < pageCount"
                :page-sizes="[20, 50, 100]"
                @update:page-size="pageSize = $event"
                @prev="turn(-1)"
                @next="turn(1)" />
        </section>
    </div>
</template>
