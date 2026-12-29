<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import type { IdcAdminInstanceView, IdcJobView } from '@thorn/api/models'
import { idcApi } from '@thorn/api/idc'
import { formatBytes, formatClock, formatDay, formatTimeAgo, formatUptime } from '@thorn/shared/utils/format'
import { formatPrice } from '@thorn/shared/utils/price'
import { TONE_CLASS, jobText, sizeText, trafficLimit, type Tone } from '@thorn/shared/utils/server'
import ModalShell from '@thorn/ui/ModalShell.vue'
import UsageBar from '@thorn/ui/UsageBar.vue'
import StateTag from '@thorn/shared/servers/StateTag.vue'

/** 一台云主机的全部信息和操作记录 */
const props = defineProps<{ server: IdcAdminInstanceView | null }>()
const emit = defineEmits<{ (e: 'close'): void }>()

const jobs = ref<IdcJobView[]>([])
watch(
    // 换了一台，或者这台有了新操作、操作有了结果
    () => [props.server?.id, props.server?.job?.id, props.server?.job?.state],
    async ([id], before) => {
        if (id !== before?.[0]) jobs.value = []
        if (!id) return
        try {
            const list = await idcApi.jobs(String(id))
            if (props.server?.id === id) jobs.value = list
        } catch {
            // 下次有变化时再读
        }
    },
)

const when = (secs: number) => `${formatDay(secs)} ${formatClock(secs)}`
const facts = computed(() => {
    const s = props.server
    if (!s) return []
    return [
        { label: '用户', value: s.username },
        { label: '产品', value: s.product_name },
        { label: '配置', value: sizeText(s) },
        { label: '带宽', value: s.rate_mbps ? `${s.rate_mbps} Mbps${s.throttled ? '（已限速）' : ''}` : '不限速' },
        { label: '系统', value: `${s.image_name}（${s.login}）` },
        {
            label: 'IP',
            value:
                s.addresses
                    .map((a) => [a.address, a.nat && `${a.nat.ip}:${a.nat.first}-${a.nat.last}`, a.rdns].filter(Boolean).join('  '))
                    .join('\n') || '—',
        },
        { label: '位置', value: [s.cluster_name, s.node, s.vmid && `VMID ${s.vmid}`].filter(Boolean).join(' · ') },
        { label: '续费价格', value: `${formatPrice(s.price_cents, s.currency)} / 月` },
        { label: '到期', value: s.expires_at === null ? '永久' : when(s.expires_at) },
        { label: '创建', value: when(s.created_at) },
        { label: '已运行', value: s.running ? formatUptime(s.uptime_secs) : '—' },
        { label: '最近上报', value: s.seen_at ? formatTimeAgo(s.seen_at) : '—' },
        { label: '编号', value: s.id },
        { label: '快照', value: s.snapshots.map((x) => x.name).join('、') || '—' },
        { label: '备份', value: `${s.backups.length} / ${s.backup_limit}` },
        { label: '自动续费', value: s.auto_renew ? '开' : '关' },
    ]
})

const limit = computed(() => (props.server ? trafficLimit(props.server) : null))

const JOB_TONE: Record<IdcJobView['state'], { label: string; tone: Tone }> = {
    open: { label: '执行中', tone: 'warning' },
    succeeded: { label: '成功', tone: 'success' },
    failed: { label: '失败', tone: 'error' },
}
</script>

<template>
    <ModalShell
        :open="server !== null"
        :title="server?.name ?? ''"
        width="max-w-3xl"
        body-class="p-5"
        @close="emit('close')">
        <template #head-actions><StateTag v-if="server" :server="server" /></template>
        <template v-if="server">
            <p v-if="server.note" class="mb-4 rounded-md bg-error/10 px-3.5 py-2.5 text-[12.5px] text-error">
                {{ server.note }}
            </p>
            <dl class="grid grid-cols-1 gap-x-8 gap-y-2.5 text-[13px] sm:grid-cols-2">
                <div v-for="f in facts" :key="f.label" class="flex gap-3">
                    <dt class="w-16 shrink-0 text-base-content/50">{{ f.label }}</dt>
                    <dd class="num min-w-0 break-all whitespace-pre-line">{{ f.value }}</dd>
                </div>
            </dl>

            <div class="mt-5 grid grid-cols-1 gap-x-8 gap-y-4 border-t border-base-300/60 pt-5 sm:grid-cols-3">
                <UsageBar label="CPU" :detail="`${server.cores} 核`" :pct="server.cpu === null ? null : server.cpu * 100" />
                <UsageBar
                    label="内存"
                    :detail="formatBytes(server.memory_mb * 1024 ** 2)"
                    :pct="server.memory_used === null ? null : (server.memory_used / (server.memory_mb * 1024 ** 2)) * 100" />
                <UsageBar
                    label="本月流量"
                    :detail="`${formatBytes(server.traffic_used)} / ${limit ? `${limit} GB` : '不限'}`"
                    :pct="limit ? Math.min(100, (server.traffic_used / (limit * 1024 ** 3)) * 100) : null" />
            </div>

            <h3 class="mt-6 mb-1 text-[13px] font-semibold">操作记录</h3>
            <ul class="divide-y divide-base-300/50 text-[13px]">
                <li v-for="j in jobs" :key="j.id" class="py-2.5">
                    <div class="flex items-center gap-3">
                        <span class="w-20 font-medium">{{ jobText(j.kind) }}</span>
                        <span
                            class="rounded-full px-2 py-0.5 text-[12px] font-medium"
                            :class="TONE_CLASS[JOB_TONE[j.state].tone]">
                            {{ JOB_TONE[j.state].label }}
                        </span>
                        <span class="text-base-content/55">{{ j.actor || '系统' }}</span>
                        <span class="num ml-auto text-[12px] text-base-content/50">{{ when(j.created_at) }}</span>
                    </div>
                    <p v-if="j.error" class="mt-1 text-[12.5px] break-words text-error">{{ j.error }}</p>
                </li>
            </ul>
        </template>
    </ModalShell>
</template>
