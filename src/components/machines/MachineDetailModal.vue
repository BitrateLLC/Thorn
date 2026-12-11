<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import ModalShell from '../layout/ModalShell.vue'
import SyncLogPanel from '../nodes/SyncLogPanel.vue'
import type { MachineView, NodeView, SyncErrorReport, SyncLogView } from '../../shared/api/models'
import { formatBytes, formatRate, formatTimeAgo, formatUptime } from '../../shared/utils/format'

const props = defineProps<{
    open: boolean
    machine: MachineView | null
    nodes: NodeView[]
    logs: SyncLogView[]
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

const subtitle = computed(() => {
    const m = props.machine
    if (!m) return ''
    const parts = [m.machine_id]
    if (m.os_name) parts.push(m.os_name)
    else if (m.os || m.arch) parts.push(`${m.os ?? '-'}/${m.arch ?? '-'}`)
    if (m.arch && m.os_name) parts.push(m.arch)
    if (m.virtualization) parts.push(m.virtualization.toUpperCase())
    return parts.join(' · ')
})

const cpuPct = computed(() => {
    const v = props.machine?.cpu_percent ?? props.machine?.cpu_pct
    if (v === null || v === undefined) return null
    return Math.max(0, Math.min(100, v))
})

const loadText = computed(() => {
    const m = props.machine
    if (!m) return '-'
    if (m.load_1m === null && m.load_5m === null && m.load_15m === null) return '-'
    const f = (v: number | null) => (v === null ? '-' : v.toFixed(2))
    return `${f(m.load_1m)} / ${f(m.load_5m)} / ${f(m.load_15m)}`
})

const memSummary = computed(() => {
    const m = props.machine
    if (!m) return '-'
    const total =
        m.mem_total_bytes !== null && m.mem_total_bytes > 0
            ? m.mem_total_bytes
            : m.mem_total_kb
              ? m.mem_total_kb * 1024
              : null
    const used =
        m.mem_used_bytes !== null
            ? m.mem_used_bytes
            : m.mem_total_kb && m.mem_avail_kb !== null
              ? Math.max(0, m.mem_total_kb - m.mem_avail_kb) * 1024
              : null
    if (!total || used === null) return '-'
    const pct = Math.min(100, Math.round((used / total) * 100))
    return `${formatBytes(used)} / ${formatBytes(total)} (${pct}%)`
})

const swapSummary = computed(() => {
    const m = props.machine
    if (!m || m.swap_total_bytes === null) return '-'
    if (m.swap_total_bytes === 0) return '未启用'
    if (m.swap_used_bytes === null) return '-'
    const pct = Math.min(100, Math.round((m.swap_used_bytes / m.swap_total_bytes) * 100))
    return `${formatBytes(m.swap_used_bytes)} / ${formatBytes(m.swap_total_bytes)} (${pct}%)`
})

const diskSummary = computed(() => {
    const m = props.machine
    if (!m) return '-'
    const total =
        m.disk_total_bytes !== null && m.disk_total_bytes > 0
            ? m.disk_total_bytes
            : m.disk_total_kb
              ? m.disk_total_kb * 1024
              : null
    const used =
        m.disk_used_bytes !== null
            ? m.disk_used_bytes
            : m.disk_used_kb !== null && m.disk_used_kb !== undefined
              ? m.disk_used_kb * 1024
              : null
    if (!total || used === null) return '-'
    const pct = Math.min(100, Math.round((used / total) * 100))
    return `${formatBytes(used)} / ${formatBytes(total)} (${pct}%)`
})

const cpuSummary = computed(() => {
    const m = props.machine
    if (!m) return '-'
    if (m.cpu_model && m.cpu_cores) return `${m.cpu_model} (${m.cpu_cores} 核)`
    if (m.cpu_model) return m.cpu_model
    if (m.cpu_cores) return `${m.cpu_cores} 核`
    return '-'
})

const sockSummary = computed(() => {
    const m = props.machine
    if (!m) return '-'
    const parts: string[] = []
    if (m.tcp_conns !== null) parts.push(`TCP ${m.tcp_conns}`)
    if (m.udp_conns !== null) parts.push(`UDP ${m.udp_conns}`)
    if (m.processes !== null) parts.push(`${m.processes} 进程`)
    return parts.length > 0 ? parts.join(' · ') : '-'
})

const nicTrafficSummary = computed(() => {
    const m = props.machine
    if (!m || (m.net_total_tx_bytes === null && m.net_total_rx_bytes === null)) return null
    return `↑ ${formatBytes(m.net_total_tx_bytes ?? 0)} · ↓ ${formatBytes(m.net_total_rx_bytes ?? 0)}`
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
        :width="tab === 'logs' ? 'max-w-3xl' : 'max-w-2xl'"
        body-class="px-4 py-3.5 flex flex-col gap-4"
        @close="emit('close')">
        <template #head-actions>
            <div class="flex rounded-md bg-base-200/80 p-0.5">
                <button
                    v-for="t in [
                        { key: 'overview', label: '概览' },
                        { key: 'logs', label: '日志' },
                    ]"
                    :key="t.key"
                    type="button"
                    class="rounded-[5px] px-2 py-0.5 text-[11px] transition-colors"
                    :class="
                        tab === t.key
                            ? 'bg-base-300/80 text-base-content'
                            : 'text-base-content/55 hover:text-base-content'
                    "
                    @click="tab = t.key as 'overview' | 'logs'">
                    {{ t.label }}
                </button>
            </div>
            <span
                v-if="machine"
                class="flex items-center gap-1.5 rounded-md bg-base-300/50 px-2 py-1 text-[11px]"
                :class="machine.online ? 'text-success' : 'text-error'">
                <span class="dot" :class="machine.online ? 'dot-live' : 'dot-error'" />
                {{ machine.online ? '在线' : '离线' }}
            </span>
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
                    <li v-for="(e, i) in machine.sync_errors" :key="i" class="text-[12.5px]">
                        <span class="num text-base-content/80">{{ syncErrorTitle(e) }}</span>
                        <span class="sub ml-1.5">{{ formatTimeAgo(e.at) }}</span>
                        <div class="num mt-0.5 break-all text-[11.5px] text-error/90">{{ e.error }}</div>
                    </li>
                </ul>
            </section>

            <!-- 速度 -->
            <section>
                <div class="mb-2 flex items-baseline justify-between gap-2">
                    <span class="micro">当前速度</span>
                    <span class="num text-[11px]" :class="!machine.online ? 'text-error/80' : 'text-base-content/60'">
                        {{
                            !machine.online
                                ? '机器离线'
                                : traffic?.source === 'nic'
                                  ? '宿主机网卡实时速率'
                                  : traffic && traffic.windowSec > 0
                                    ? `近 ${Math.round(traffic.windowSec)}s 平均`
                                    : '采样中'
                        }}
                    </span>
                </div>

                <div class="rounded-lg bg-base-200/60 px-4 py-3.5">
                    <div class="flex flex-wrap items-baseline gap-x-8 gap-y-2">
                        <div>
                            <div
                                class="readout text-[24px] font-semibold leading-none"
                                :class="machine.online ? 'text-accent' : 'text-base-content/40'">
                                <span class="mr-1 text-[13px] opacity-70">↑</span>
                                {{ machine.online ? formatRate(traffic?.upBps ?? 0) : '-' }}
                            </div>
                            <div class="sub mt-1.5">上行</div>
                        </div>
                        <div>
                            <div
                                class="readout text-[24px] font-semibold leading-none"
                                :class="machine.online ? 'text-secondary' : 'text-base-content/40'">
                                <span class="mr-1 text-[13px] opacity-70">↓</span>
                                {{ machine.online ? formatRate(traffic?.downBps ?? 0) : '-' }}
                            </div>
                            <div class="sub mt-1.5">下行</div>
                        </div>
                    </div>

                    <div class="mt-3 border-t border-base-300/50 pt-2.5">
                        <p v-if="!machine.online" class="sub">机器当前离线，上线后自动恢复实时速率采集。</p>
                        <div v-else-if="hasSeries" class="flex flex-col gap-1.5">
                            <svg viewBox="0 0 100 28" preserveAspectRatio="none" class="h-8 w-full" aria-hidden="true">
                                <path
                                    :d="upPath"
                                    fill="none"
                                    stroke="currentColor"
                                    stroke-width="1.4"
                                    vector-effect="non-scaling-stroke"
                                    class="text-accent" />
                                <path
                                    :d="downPath"
                                    fill="none"
                                    stroke="currentColor"
                                    stroke-width="1.4"
                                    vector-effect="non-scaling-stroke"
                                    class="text-secondary" />
                            </svg>
                            <div class="flex items-center gap-4 text-[11px] text-base-content/60">
                                <span class="flex items-center gap-1.5">
                                    <span class="dot bg-accent" />
                                    上行
                                </span>
                                <span class="flex items-center gap-1.5">
                                    <span class="dot bg-secondary" />
                                    下行
                                </span>
                                <span class="ml-auto num">峰值 {{ formatRate(peak) }}</span>
                            </div>
                        </div>
                        <p v-else class="sub">
                            {{
                                traffic?.source === 'nic'
                                    ? '已收到首帧网卡速率，等待下一次 Agent 上报（约 15 秒）后绘制实时曲线。'
                                    : '网速由 Agent 上报的累计流量差分得出，等下一次上报（约 15 秒）后显示曲线。'
                            }}
                        </p>
                    </div>
                </div>
            </section>

            <!-- 累计 -->
            <section class="grid grid-cols-2 gap-x-6 gap-y-3 sm:grid-cols-4">
                <div>
                    <div class="micro">代理累计上行</div>
                    <div class="num mt-1 text-[15px] font-semibold text-accent">
                        {{ formatBytes(machine.total_up) }}
                    </div>
                </div>
                <div>
                    <div class="micro">代理累计下行</div>
                    <div class="num mt-1 text-[15px] font-semibold text-secondary">
                        {{ formatBytes(machine.total_down) }}
                    </div>
                </div>
                <div>
                    <div class="micro">活跃连接</div>
                    <div class="num mt-1 text-[15px] font-semibold">{{ machine.active_conns }}</div>
                </div>
                <div>
                    <div class="micro">节点</div>
                    <div class="num mt-1 text-[15px] font-semibold">
                        {{ runningNodes }}
                        <span class="text-base-content/60">/{{ machine.enabled_node_count }} 运行</span>
                    </div>
                </div>
            </section>

            <!-- 宿主机配置与网络 -->
            <section>
                <div class="mb-2 flex items-center gap-2.5">
                    <span class="micro">宿主机与网络</span>
                    <span class="h-px flex-1 bg-base-300/60" />
                </div>
                <div class="grid grid-cols-2 gap-x-6 gap-y-3 sm:grid-cols-3">
                    <div class="col-span-2">
                        <div class="micro">CPU 型号</div>
                        <div class="num mt-1 truncate text-[12.5px]" :title="cpuSummary">{{ cpuSummary }}</div>
                    </div>
                    <div>
                        <div class="micro">虚拟化 / 拥塞控制</div>
                        <div class="num mt-1 flex items-center gap-1.5 text-[12.5px]">
                            <span>{{ machine.virtualization ?? '-' }}</span>
                            <span class="text-base-content/35">/</span>
                            <span
                                :class="
                                    machine.tcp_cc?.toLowerCase().includes('bbr') ? 'text-success font-medium' : ''
                                ">
                                {{ machine.tcp_cc ?? '-' }}
                            </span>
                        </div>
                    </div>
                    <div>
                        <div class="micro">操作系统</div>
                        <div class="mt-1 truncate text-[12.5px]" :title="machine.os_name ?? machine.os ?? ''">
                            {{ machine.os_name ?? (machine.os ? `${machine.os}/${machine.arch ?? '-'}` : '-') }}
                        </div>
                    </div>
                    <div>
                        <div class="micro">内核版本</div>
                        <div class="num mt-1 truncate text-[12.5px]" :title="machine.kernel_version ?? ''">
                            {{ machine.kernel_version ?? '-' }}
                        </div>
                    </div>
                    <div>
                        <div class="micro">Agent 版本</div>
                        <div class="num mt-1 text-[12.5px]">
                            {{ machine.agent_version ? `v${machine.agent_version}` : '-' }}
                        </div>
                    </div>
                    <div>
                        <div class="micro">IPv4</div>
                        <div class="num mt-1 truncate text-[12.5px]" :title="machine.ipv4 ?? ''">
                            {{ machine.ipv4 ?? '-' }}
                        </div>
                    </div>
                    <div>
                        <div class="micro">IPv6</div>
                        <div class="num mt-1 truncate text-[12.5px]" :title="machine.ipv6 ?? ''">
                            {{ machine.ipv6 ?? '-' }}
                        </div>
                    </div>
                    <div>
                        <div class="micro">远端连接</div>
                        <div class="num mt-1 truncate text-[12.5px]" :title="machine.remote_addr ?? ''">
                            {{ machine.remote_addr ?? '-' }}
                        </div>
                    </div>
                </div>
            </section>

            <!-- 实时系统指标 -->
            <section>
                <div class="mb-2 flex items-center gap-2.5">
                    <span class="micro">系统指标</span>
                    <span class="h-px flex-1 bg-base-300/60" />
                </div>
                <div class="grid grid-cols-2 gap-x-6 gap-y-3 sm:grid-cols-3">
                    <div>
                        <div class="micro">CPU / 负载 (1·5·15m)</div>
                        <div class="num mt-1 truncate text-[12.5px]" :title="loadText">
                            {{ cpuPct !== null ? `${cpuPct.toFixed(1)}% · ` : '' }}{{ loadText }}
                        </div>
                    </div>
                    <div>
                        <div class="micro">内存</div>
                        <div class="num mt-1 truncate text-[12.5px]" :title="memSummary">{{ memSummary }}</div>
                    </div>
                    <div>
                        <div class="micro">Swap</div>
                        <div class="num mt-1 truncate text-[12.5px]" :title="swapSummary">{{ swapSummary }}</div>
                    </div>
                    <div>
                        <div class="micro">磁盘</div>
                        <div class="num mt-1 truncate text-[12.5px]" :title="diskSummary">{{ diskSummary }}</div>
                    </div>
                    <div>
                        <div class="micro">连接与进程</div>
                        <div class="num mt-1 truncate text-[12.5px]" :title="sockSummary">{{ sockSummary }}</div>
                    </div>
                    <div>
                        <div class="micro">系统 / Agent 运行</div>
                        <div class="num mt-1 truncate text-[12.5px]">
                            {{ machine.host_uptime_secs !== null ? formatUptime(machine.host_uptime_secs) : '-' }}
                            <span class="text-base-content/40">/</span>
                            {{ machine.uptime_secs !== null ? formatUptime(machine.uptime_secs) : '-' }}
                        </div>
                    </div>
                    <div v-if="nicTrafficSummary" class="col-span-2">
                        <div class="micro">宿主机网卡累计流量</div>
                        <div class="num mt-1 text-[12.5px]">{{ nicTrafficSummary }}</div>
                    </div>
                    <div>
                        <div class="micro">最后上报</div>
                        <div class="mt-1 text-[12.5px]">{{ formatTimeAgo(machine.last_seen_at) }}</div>
                    </div>
                </div>
                <p v-if="machine.remark" class="sub mt-3">{{ machine.remark }}</p>
            </section>

            <!-- 节点 -->
            <section v-if="sortedNodes.length > 0">
                <div class="mb-2 flex items-center gap-2.5">
                    <span class="micro">节点流量</span>
                    <span class="h-px flex-1 bg-base-300/60" />
                    <span class="num text-[11px] text-base-content/60">{{ sortedNodes.length }}</span>
                </div>
                <div class="flex flex-col">
                    <div
                        v-for="n in sortedNodes"
                        :key="n.id"
                        class="flex items-center gap-3 border-b border-base-300/40 py-2 last:border-0">
                        <span
                            class="dot shrink-0"
                            :class="
                                n.runtime_status === 'running'
                                    ? 'dot-live'
                                    : n.runtime_status === 'error'
                                      ? 'dot-error'
                                      : ''
                            " />
                        <span class="min-w-0 flex-1 truncate text-[12.5px]">{{ n.name }}</span>
                        <span class="num w-24 shrink-0 truncate text-right text-[11px] text-base-content/60">
                            {{ n.listen }}:{{ n.port }}
                        </span>
                        <span class="num w-20 shrink-0 text-right text-[11px] text-accent">
                            ↑ {{ formatBytes(n.total_up) }}
                        </span>
                        <span class="num w-20 shrink-0 text-right text-[11px] text-secondary">
                            ↓ {{ formatBytes(n.total_down) }}
                        </span>
                    </div>
                </div>
            </section>
        </template>

        <div v-if="machine && tab === 'logs'" class="-mx-4 -my-3.5">
            <SyncLogPanel :logs="logs" :show-machine="false" />
        </div>

        <template #footer>
            <button
                v-if="machine"
                class="btn btn-ghost btn-sm h-8 min-h-8 px-2.5 text-[12px] font-normal text-error hover:bg-error/10"
                @click="emit('delete', machine)">
                删除机器
            </button>
            <div class="ml-auto flex items-center gap-1.5">
                <template v-if="machine">
                    <button
                        class="btn btn-ghost btn-sm h-8 min-h-8 px-2.5 text-[12px] font-normal text-base-content/70"
                        @click="emit('connect', machine)">
                        接入配置
                    </button>
                    <button
                        class="btn btn-ghost btn-sm h-8 min-h-8 px-2.5 text-[12px] font-normal text-base-content/70"
                        :disabled="!machine.online"
                        @click="emit('forceReport', machine)">
                        立即上报
                    </button>
                    <button
                        class="btn btn-ghost btn-sm h-8 min-h-8 px-2.5 text-[12px] font-normal text-base-content/70"
                        @click="emit('edit', machine)">
                        编辑
                    </button>
                </template>
                <button class="btn btn-ghost btn-sm h-8 min-h-8 px-3 text-[12px] font-normal" @click="emit('close')">
                    关闭
                </button>
                <button
                    v-if="machine"
                    class="btn btn-primary btn-sm h-8 min-h-8 px-3.5 text-[12px]"
                    @click="emit('sync', machine)">
                    立即下发
                </button>
            </div>
        </template>
    </ModalShell>
</template>
