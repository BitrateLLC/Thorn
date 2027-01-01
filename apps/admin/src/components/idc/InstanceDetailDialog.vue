<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import type { IdcAdminInstanceView, IdcDrift, IdcJobView } from '@thorn/api/models'
import { idcApi } from '@thorn/api/idc'
import { formatBytes, formatClock, formatDay, formatTimeAgo, formatUptime } from '@thorn/shared/utils/format'
import { formatPrice } from '@thorn/shared/utils/price'
import { useAuth } from '@thorn/shared/useAuth'
import JobProgress from '@thorn/shared/servers/JobProgress.vue'
import { TONE_CLASS, diskState, diskText, jobText, sizeText, trafficLimit, type Tone } from '@thorn/shared/utils/server'
import ModalShell from '@thorn/ui/ModalShell.vue'
import UsageBar from '@thorn/ui/UsageBar.vue'
import StateTag from '@thorn/shared/servers/StateTag.vue'

/** 一台云主机的全部信息和操作记录 */
const props = defineProps<{
    server: IdcAdminInstanceView | null
    busy: boolean
    run: (action: () => Promise<unknown>, done: string) => Promise<boolean>
}>()
const emit = defineEmits<{ (e: 'close'): void }>()

const { hasPermission: can } = useAuth()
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
        { label: '带宽', value: s.rate_mbps ? `${s.rate_mbps} Mbps${s.throttled || s.slowed ? '（已限速）' : ''}` : '不限速' },
        { label: '系统', value: `${s.image_name}（${s.login}）` },
        {
            label: 'IP',
            value:
                s.addresses
                    .map((a) => [a.address, a.nat && `${a.nat.ip}:${a.nat.first}-${a.nat.last}`, a.rdns].filter(Boolean).join('  '))
                    .join('\n') || '—',
        },
        { label: '私有网络', value: s.private_ip ?? '—' },
        { label: '位置', value: [s.cluster_name, s.node, s.vmid && `VMID ${s.vmid}`].filter(Boolean).join(' · ') },
        {
            label: '价格',
            value:
                s.hourly_cents === null
                    ? `${formatPrice(s.monthly_cents, s.currency)} / 月`
                    : `${formatPrice(s.hourly_cents, s.currency)} / 小时（转包月 ${formatPrice(s.monthly_cents, s.currency)}）`,
        },
        { label: s.hourly_cents === null ? '到期' : '已付到', value: s.expires_at === null ? '永久' : when(s.expires_at) },
        { label: '创建', value: when(s.created_at) },
        { label: '已运行', value: s.running ? formatUptime(s.uptime_secs) : '—' },
        { label: '最近上报', value: s.seen_at ? formatTimeAgo(s.seen_at) : '—' },
        { label: '编号', value: s.id },
        {
            label: '数据盘',
            value:
                s.disks
                    .map((d) => [diskText(d.gb), d.id, diskState(d)].filter(Boolean).join('  '))
                    .join('\n') || '—',
        },
        { label: '快照', value: s.snapshots.map((x) => x.name).join('、') || '—' },
        { label: '备份', value: `${s.backups.length} / ${s.backup_limit}` },
        { label: '自动续费', value: s.auto_renew ? '开' : '关' },
        ...(s.ha || s.can_ha ? [{ label: '自动恢复', value: s.ha ? '开' : '关' }] : []),
    ]
})

const abuseText = (a: NonNullable<IdcAdminInstanceView['abuse']>) =>
    `${[a.cpu && 'CPU', a.traffic && '上行带宽'].filter(Boolean).join('、')} 占用过高，从 ${when(a.since)} 起${a.slowed ? '，已限速' : ''}`

const limit = computed(() => (props.server ? trafficLimit(props.server) : null))

const PART: Record<IdcDrift['part'], string> = {
    cores: 'CPU（核）',
    memory: '内存（MB）',
    disk: '硬盘（GB）',
    network: '网络',
    addresses: '允许的 IP',
    private: '私有网络',
    limits: '性能限制',
    firewall: '防火墙',
    data_disks: '数据盘',
}
const check = (s: IdcAdminInstanceView) => props.run(() => idcApi.check(s.id), '已核对')
const repair = (s: IdcAdminInstanceView) => props.run(() => idcApi.repair(s.id), '正在改回面板的配置')

const CANCELLED = { label: '已取消', tone: 'muted' as Tone }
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
            <p v-if="server.abuse" class="mb-4 rounded-md bg-warning/10 px-3.5 py-2.5 text-[12.5px] text-warning">
                {{ abuseText(server.abuse) }}
            </p>
            <JobProgress class="mb-4" :server="server" :cancel="idcApi.cancel" />
            <section v-if="server.drift.length" class="mb-4 rounded-md bg-warning/10 px-3.5 py-3 text-[12.5px]">
                <div class="flex flex-wrap items-center gap-x-3 gap-y-1.5">
                    <h3 class="font-semibold text-warning">PVE 里的配置和面板不一致</h3>
                    <button
                        v-if="can('idc:update') && server.drift.some((d) => d.repairable)"
                        type="button"
                        class="act ml-auto !text-primary"
                        :disabled="busy || server.job?.state === 'open'"
                        @click="repair(server)">
                        改回面板的配置
                    </button>
                </div>
                <dl class="mt-2 flex flex-col gap-2">
                    <div v-for="(d, i) in server.drift" :key="i">
                        <dt class="font-medium">
                            {{ PART[d.part] }}
                            <span v-if="!d.repairable" class="font-normal text-base-content/55">（要手动处理）</span>
                        </dt>
                        <dd class="num break-words text-base-content/70">面板：{{ d.wanted || '无' }}</dd>
                        <dd class="num break-words text-base-content/70">PVE：{{ d.found || '无' }}</dd>
                    </div>
                </dl>
            </section>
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
                <UsageBar
                    v-for="f in server.filesystems"
                    :key="f.mount"
                    :label="f.mount"
                    :detail="`${formatBytes(f.used)} / ${formatBytes(f.total)}`"
                    :pct="f.total ? Math.min(100, (f.used / f.total) * 100) : null" />
            </div>
            <p v-if="server.can_compare" class="mt-4 flex items-center gap-3 text-[12.5px] text-base-content/55">
                {{ server.checked_at ? `${formatTimeAgo(server.checked_at)}和 PVE 核对过配置` : '还没有和 PVE 核对过配置' }}
                <button
                    v-if="can('idc:update')"
                    type="button"
                    class="act !text-primary"
                    :disabled="busy || server.status !== 'active' || server.job?.state === 'open'"
                    @click="check(server)">
                    马上核对
                </button>
            </p>

            <h3 class="mt-6 mb-1 text-[13px] font-semibold">操作记录</h3>
            <ul class="divide-y divide-base-300/50 text-[13px]">
                <li v-for="j in jobs" :key="j.id" class="py-2.5">
                    <div class="flex items-center gap-3">
                        <span class="w-20 font-medium">{{ jobText(j.kind) }}</span>
                        <span
                            class="rounded-full px-2 py-0.5 text-[12px] font-medium"
                            :class="TONE_CLASS[(j.cancelled ? CANCELLED : JOB_TONE[j.state]).tone]">
                            {{ (j.cancelled ? CANCELLED : JOB_TONE[j.state]).label }}
                        </span>
                        <span class="text-base-content/55">{{ j.actor || '系统' }}</span>
                        <span class="num ml-auto text-[12px] text-base-content/50">{{ when(j.created_at) }}</span>
                    </div>
                    <p v-if="j.error && !j.cancelled" class="mt-1 text-[12.5px] break-words text-error">{{ j.error }}</p>
                </li>
            </ul>
        </template>
    </ModalShell>
</template>
