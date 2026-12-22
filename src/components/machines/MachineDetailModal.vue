<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import ModalShell from '../layout/ModalShell.vue'
import SyncLogPanel from '../nodes/SyncLogPanel.vue'
import Segmented from '../ui/Segmented.vue'
import UsageBar from './UsageBar.vue'
import type { MachineUpgrade, MachineView, NodeView, SyncErrorReport, SyncLogView } from '../../shared/api/models'
import { formatBytes, formatRate, formatTimeAgo, formatUptime } from '../../shared/utils/format'
import { cpuUsage, diskUsage, memUsage, swapUsage } from '../../shared/utils/machineMetrics'
import { canUpgrade, isUpgrading } from '../../shared/utils/upgrade'
import { useAuth } from '../../composables/useAuth'

/** 按钮级权限 */
const { hasPermission: can } = useAuth()

const props = defineProps<{
    open: boolean
    machine: MachineView | null
    nodes: NodeView[]
    logs: SyncLogView[]
    upgrade: MachineUpgrade | null
    traffic: {
        upBps: number
        downBps: number
        windowSec: number
        source?: 'nic' | 'proxy'
        series: { up: number; down: number }[]
    } | null
}>()

const emit = defineEmits<{
    (e: 'close'): void
    (e: 'sync', machine: MachineView): void
    (e: 'connect', machine: MachineView): void
    (e: 'forceReport', machine: MachineView): void
    (e: 'upgrade', machine: MachineView): void
    (e: 'edit', machine: MachineView): void
    (e: 'delete', machine: MachineView): void
}>()

// 概览 / 日志
const tab = ref<'overview' | 'logs'>('overview')
watch(
    () => props.machine?.machine_id,
    () => {
        tab.value = 'overview'
    },
)

const VIRT_LABEL: Record<string, string> = {
    none: '物理机',
    vm: '虚拟机',
    vmware: 'VMware',
    virtualbox: 'VirtualBox',
    hyperv: 'Hyper-V',
    xen: 'Xen',
    parallels: 'Parallels',
    docker: 'Docker',
    podman: 'Podman',
    openvz: 'OpenVZ',
}

function virtualizationLabel(v: string | null): string | null {
    return v && (VIRT_LABEL[v] ?? v.toUpperCase())
}

const subtitle = computed(() => {
    const m = props.machine
    if (!m) return ''
    const parts = [m.machine_id]
    if (m.os_name) parts.push(m.os_name)
    else if (m.os || m.arch) parts.push(`${m.os ?? '-'}/${m.arch ?? '-'}`)
    if (m.arch && m.os_name) parts.push(m.arch)
    const virt = virtualizationLabel(m.virtualization)
    if (virt) parts.push(virt)
    return parts.join(' · ')
})

const usages = computed(() => {
    const m = props.machine
    if (!m) return []
    return [
        { label: 'CPU', ...cpuUsage(m) },
        { label: '内存', ...memUsage(m) },
        { label: '硬盘', ...diskUsage(m) },
        { label: 'Swap', ...swapUsage(m) },
    ]
})

/** 主机信息：标签 + 值，空值统一显示为 — */
const hostRows = computed(() => {
    const m = props.machine
    if (!m) return []
    const sockets = [
        m.tcp_conns !== null && `TCP ${m.tcp_conns}`,
        m.udp_conns !== null && `UDP ${m.udp_conns}`,
        m.processes !== null && `${m.processes} 进程`,
    ].filter(Boolean)
    const uptime = (secs: number | null) => (secs === null ? null : formatUptime(secs))
    const rows: [string, string | null][] = [
        ['处理器', [m.cpu_model, m.cpu_cores && `${m.cpu_cores} 核`].filter(Boolean).join(' · ')],
        ['操作系统', m.os_name ?? ([m.os, m.arch].filter(Boolean).join(' / ') || null)],
        ['内核版本', m.kernel_version],
        ['虚拟化', virtualizationLabel(m.virtualization)],
        ['拥塞控制', m.tcp_cc],
        ['Agent 版本', m.agent_version && `v${m.agent_version}`],
        ['IPv4', m.ipv4],
        ['IPv6', m.ipv6],
        ['连接来源', m.remote_addr],
        ['连接与进程', sockets.join(' · ')],
        ['系统运行', uptime(m.host_uptime_secs)],
        ['Agent 运行', uptime(m.uptime_secs)],
        [
            '网卡累计',
            m.net_total_tx_bytes === null && m.net_total_rx_bytes === null
                ? null
                : `↑ ${formatBytes(m.net_total_tx_bytes ?? 0)}  ↓ ${formatBytes(m.net_total_rx_bytes ?? 0)}`,
        ],
        ['最后上报', formatTimeAgo(m.last_seen_at)],
    ]
    return rows.map(([label, value]) => ({ label, value: value || '—' }))
})

const runningNodes = computed(() => props.nodes.filter((n) => n.runtime_status === 'running').length)
const sortedNodes = computed(() =>
    [...props.nodes].sort((a, b) => b.total_down + b.total_up - (a.total_down + a.total_up)),
)

const series = computed(() => props.traffic?.series ?? [])
const hasSeries = computed(() => series.value.length >= 2)
const peak = computed(() => Math.max(1, ...series.value.map((p) => Math.max(p.up, p.down))))

function sparkPath(key: 'up' | 'down'): string {
    const points = series.value
    if (points.length < 2) return ''
    const w = 100
    const h = 28
    return points
        .map((p, i) => {
            const x = (i / (points.length - 1)) * w
            const y = h - (p[key] / peak.value) * (h - 4) - 2
            return `${i === 0 ? 'M' : 'L'}${x.toFixed(2)},${y.toFixed(2)}`
        })
        .join(' ')
}

const upPath = computed(() => sparkPath('up'))
const downPath = computed(() => sparkPath('down'))
const area = (path: string) => (path ? `${path} L100,28 L0,28 Z` : '')

const rateHint = computed(() => {
    const t = props.traffic
    if (!props.machine?.online) return '机器离线，上线后恢复采集'
    if (t?.source === 'nic') return '宿主机网卡'
    return t && t.windowSec > 0 ? `代理流量，近 ${Math.round(t.windowSec)} 秒平均` : '采样中'
})

function syncErrorTitle(e: SyncErrorReport): string {
    switch (e.kind) {
        case 'sync_nodes':
            return `sync_nodes #${e.revision ?? '?'} 被拒绝`
        case 'update_users':
            return `节点 #${e.node_id ?? '?'} 的用户更新失败`
        case 'update_routing':
            return '路由更新失败'
        default:
            return e.kind
    }
}
</script>

<template>
    <ModalShell
        :open="open"
        :title="machine?.name ?? '机器详情'"
        :subtitle="subtitle"
        width="max-w-3xl h-[min(85vh,820px)]"
        body-class="px-5 py-4.5 flex flex-col gap-5"
        @close="emit('close')">
        <template #head-actions>
            <span
                v-if="machine"
                class="mr-1 flex items-center gap-2 text-[13px] font-medium whitespace-nowrap"
                :class="machine.online ? 'text-success' : 'text-error'">
                <span class="dot" :class="machine.online ? 'dot-live' : 'dot-error'" />
                {{ machine.online ? '在线' : '离线' }}
            </span>
            <Segmented
                v-model="tab"
                label="详情视图"
                :options="[
                    { value: 'overview', label: '概览' },
                    { value: 'logs', label: '日志' },
                ]" />
        </template>

        <template v-if="machine && tab === 'overview'">
            <!-- Agent 未能应用的指令 -->
            <section
                v-if="machine.sync_errors.length > 0"
                class="rounded-md border border-error/30 bg-error/5 px-3 py-2.5">
                <div class="mb-1.5 flex items-baseline justify-between gap-2">
                    <span class="micro text-error">下发失败</span>
                    <span class="sub">Agent 仍在运行上一次成功的配置；修正后重新下发即可清除</span>
                </div>
                <ul class="flex flex-col gap-1.5">
                    <li v-for="(e, i) in machine.sync_errors" :key="i" class="text-[14px]">
                        <span class="num text-base-content/80">{{ syncErrorTitle(e) }}</span>
                        <span class="sub ml-1.5">{{ formatTimeAgo(e.at) }}</span>
                        <div class="num mt-0.5 break-all text-[13px] text-error/90">{{ e.error }}</div>
                    </li>
                </ul>
            </section>

            <!-- 资源 -->
            <section class="grid grid-cols-1 gap-x-10 gap-y-4 sm:grid-cols-2" :class="!machine.online && 'opacity-50'">
                <UsageBar v-for="u in usages" :key="u.label" :label="u.label" :detail="u.detail" :pct="u.pct" />
            </section>

            <!-- 实时速率 -->
            <section class="shrink-0 overflow-hidden rounded-lg border border-base-300">
                <div class="flex flex-wrap items-end gap-x-9 gap-y-2 px-4 pt-3.5">
                    <div
                        v-for="r in [
                            { label: '上行', arrow: '↑', tone: 'text-accent', bps: traffic?.upBps },
                            { label: '下行', arrow: '↓', tone: 'text-primary', bps: traffic?.downBps },
                        ]"
                        :key="r.label">
                        <div class="text-[13px] text-base-content/60">
                            <span :class="r.tone">{{ r.arrow }}</span>
                            {{ r.label }}
                        </div>
                        <div class="num mt-0.5 text-[22px] leading-tight font-semibold tracking-tight">
                            {{ machine.online ? formatRate(r.bps ?? 0) : '—' }}
                        </div>
                    </div>
                    <div class="num ml-auto text-right text-[12.5px] leading-relaxed text-base-content/60">
                        <div>{{ rateHint }}</div>
                        <div v-if="machine.online && hasSeries">峰值 {{ formatRate(peak) }}</div>
                    </div>
                </div>
                <svg
                    v-if="machine.online && hasSeries"
                    viewBox="0 0 100 28"
                    preserveAspectRatio="none"
                    class="mt-3 block h-16 w-full"
                    aria-hidden="true">
                    <g
                        v-for="l in [
                            { key: 'down', path: downPath, tone: 'text-primary' },
                            { key: 'up', path: upPath, tone: 'text-accent' },
                        ]"
                        :key="l.key"
                        :class="l.tone">
                        <path :d="area(l.path)" fill="currentColor" opacity="0.08" />
                        <path
                            :d="l.path"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="1.5"
                            vector-effect="non-scaling-stroke" />
                    </g>
                </svg>
                <p v-else class="px-4 pt-2 pb-3.5 text-[13px] text-base-content/60">
                    {{ machine.online ? '等待下一次上报（约 15 秒）后显示曲线。' : '当前没有实时数据。' }}
                </p>

                <dl class="grid grid-cols-2 border-t border-base-300 bg-base-200/50 sm:grid-cols-4">
                    <div
                        v-for="s in [
                            { label: '代理上行', value: formatBytes(machine.total_up) },
                            { label: '代理下行', value: formatBytes(machine.total_down) },
                            { label: '活跃连接', value: String(machine.active_conns) },
                            { label: '运行节点', value: `${runningNodes} / ${machine.enabled_node_count}` },
                        ]"
                        :key="s.label"
                        class="px-4 py-3">
                        <dt class="text-[12.5px] text-base-content/60">{{ s.label }}</dt>
                        <dd class="num mt-0.5 text-[15px] font-semibold">{{ s.value }}</dd>
                    </div>
                </dl>
            </section>

            <!-- 节点 -->
            <section v-if="sortedNodes.length > 0">
                <h3 class="text-[14px] font-semibold">
                    节点
                    <span class="num ml-1 font-normal text-base-content/55">{{ sortedNodes.length }}</span>
                </h3>
                <ul class="mt-1 divide-y divide-base-300/60">
                    <li v-for="n in sortedNodes" :key="n.id" class="flex flex-wrap items-center gap-x-3 gap-y-1 py-2.5">
                        <span
                            class="dot"
                            :class="
                                n.runtime_status === 'running'
                                    ? 'dot-live'
                                    : n.runtime_status === 'error'
                                      ? 'dot-error'
                                      : ''
                            " />
                        <span class="min-w-[70%] flex-1 truncate text-[14px] sm:min-w-0" :title="n.name">
                            {{ n.name }}
                        </span>
                        <span class="num text-[13px] text-base-content/60">{{ n.protocol }} · {{ n.port }}</span>
                        <span class="num flex gap-3 text-[13px] sm:w-48 sm:justify-end">
                            <span>
                                <span class="text-accent">↑</span>
                                {{ formatBytes(n.total_up) }}
                            </span>
                            <span>
                                <span class="text-primary">↓</span>
                                {{ formatBytes(n.total_down) }}
                            </span>
                        </span>
                    </li>
                </ul>
            </section>

            <!-- 主机信息 -->
            <section>
                <h3 class="text-[14px] font-semibold">主机信息</h3>
                <dl class="mt-1 grid grid-cols-1 gap-x-10 sm:grid-cols-2">
                    <div
                        v-for="r in hostRows"
                        :key="r.label"
                        class="flex items-baseline gap-4 border-b border-base-300/60 py-2">
                        <dt class="w-20 shrink-0 text-[13px] text-base-content/60">{{ r.label }}</dt>
                        <dd class="num min-w-0 flex-1 truncate text-[13.5px]" :title="r.value">{{ r.value }}</dd>
                    </div>
                </dl>
                <p v-if="machine.remark" class="mt-3 text-[13px] leading-relaxed text-base-content/70">
                    {{ machine.remark }}
                </p>
            </section>
        </template>

        <div v-if="machine && tab === 'logs'" class="-mx-5 -my-4.5">
            <SyncLogPanel :logs="logs" :show-machine="false" />
        </div>

        <template #footer>
            <button
                v-if="machine && can('machines:delete')"
                class="btn btn-ghost btn-sm h-8 min-h-8 px-2.5 text-[13px] font-normal text-error hover:bg-error/10"
                @click="emit('delete', machine)">
                删除机器
            </button>
            <div class="ml-auto flex flex-wrap items-center justify-end gap-1">
                <template v-if="machine">
                    <button
                        class="btn btn-ghost btn-sm h-8 min-h-8 px-2.5 text-[13px] font-normal text-base-content/70"
                        @click="emit('connect', machine)">
                        接入配置
                    </button>
                    <button
                        v-if="can('machines:update')"
                        class="btn btn-ghost btn-sm h-8 min-h-8 px-2.5 text-[13px] font-normal text-base-content/70"
                        :disabled="!machine.online"
                        @click="emit('forceReport', machine)">
                        立即上报
                    </button>
                    <button
                        v-if="can('machines:update') && (canUpgrade(machine, upgrade) || isUpgrading(upgrade))"
                        class="btn btn-ghost btn-sm h-8 min-h-8 px-2.5 text-[13px] font-normal text-primary"
                        :disabled="isUpgrading(upgrade)"
                        @click="emit('upgrade', machine)">
                        {{ isUpgrading(upgrade) ? '升级中' : '升级 Rose' }}
                    </button>
                    <button
                        v-if="can('machines:update')"
                        class="btn btn-ghost btn-sm h-8 min-h-8 px-2.5 text-[13px] font-normal text-base-content/70"
                        @click="emit('edit', machine)">
                        编辑
                    </button>
                </template>
                <button class="btn btn-ghost btn-sm h-8 min-h-8 px-3 text-[13px] font-normal" @click="emit('close')">
                    关闭
                </button>
                <button
                    v-if="machine && can('machines:update')"
                    class="btn btn-primary btn-sm h-8 min-h-8 px-3.5 text-[13px]"
                    @click="emit('sync', machine)">
                    立即下发
                </button>
            </div>
        </template>
    </ModalShell>
</template>
