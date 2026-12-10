<script setup lang="ts">
import { computed } from 'vue'
import type { MachineView } from '../../shared/api/models'
import { formatBytes, formatRate } from '../../shared/utils/format'
import OsIcon from './OsIcon.vue'
import RegionFlag from './RegionFlag.vue'

const props = defineProps<{
    machine: MachineView
    rate: { upBps: number; downBps: number } | null
    selected: boolean
    busy: boolean
}>()

const emit = defineEmits<{
    (e: 'select', machine: MachineView): void
    (e: 'open', machine: MachineView): void
    (e: 'edit', machine: MachineView): void
    (e: 'connect', machine: MachineView): void
    (e: 'sync', machine: MachineView): void
    (e: 'forceReport', machine: MachineView): void
    (e: 'delete', machine: MachineView): void
}>()

const cpuPct = computed(() => {
    const v = props.machine.cpu_percent ?? props.machine.cpu_pct
    if (v === null || v === undefined) return null
    return Math.max(0, Math.min(100, v))
})

const memTotalBytes = computed(() => {
    const m = props.machine
    if (m.mem_total_bytes !== null && m.mem_total_bytes > 0) return m.mem_total_bytes
    if (m.mem_total_kb !== null && m.mem_total_kb > 0) return m.mem_total_kb * 1024
    return null
})

const memUsedBytes = computed(() => {
    const m = props.machine
    if (m.mem_used_bytes !== null) return m.mem_used_bytes
    if (m.mem_total_kb !== null && m.mem_avail_kb !== null) {
        return Math.max(0, m.mem_total_kb - m.mem_avail_kb) * 1024
    }
    return null
})

const memPct = computed(() => {
    if (!memTotalBytes.value || memUsedBytes.value === null) return null
    return Math.min(100, Math.round((memUsedBytes.value / memTotalBytes.value) * 100))
})

const diskTotalBytes = computed(() => {
    const m = props.machine
    if (m.disk_total_bytes !== null && m.disk_total_bytes > 0) return m.disk_total_bytes
    if (m.disk_total_kb !== null && m.disk_total_kb !== undefined && m.disk_total_kb > 0) return m.disk_total_kb * 1024
    return null
})

const diskUsedBytes = computed(() => {
    const m = props.machine
    if (m.disk_used_bytes !== null) return m.disk_used_bytes
    if (m.disk_used_kb !== null && m.disk_used_kb !== undefined) return m.disk_used_kb * 1024
    return null
})

const diskPct = computed(() => {
    if (!diskTotalBytes.value || diskUsedBytes.value === null) return null
    return Math.min(100, Math.round((diskUsedBytes.value / diskTotalBytes.value) * 100))
})

const trafficTotal = computed(() => props.machine.total_up + props.machine.total_down)

const cpuDetail = computed(() => {
    const m = props.machine
    const f = (v: number | null | undefined) => (v === null || v === undefined ? '—' : v.toFixed(2))
    if (m.load_1m === null && m.load_5m === null && m.load_15m === null) {
        return m.cpu_cores ? `${m.cpu_cores} 核` : '—'
    }
    return `${f(m.load_1m)}, ${f(m.load_5m)}, ${f(m.load_15m)}`
})

const memDetail = computed(() =>
    memUsedBytes.value !== null && memTotalBytes.value
        ? `${formatBytes(memUsedBytes.value)} / ${formatBytes(memTotalBytes.value)}`
        : '—',
)

const diskDetail = computed(() =>
    diskUsedBytes.value !== null && diskTotalBytes.value
        ? `${formatBytes(diskUsedBytes.value)} / ${formatBytes(diskTotalBytes.value)}`
        : '—',
)

const trafficLimit = computed(() => props.machine.traffic_limit_bytes ?? null)
const trafficPct = computed(() => {
    const limit = trafficLimit.value
    if (!limit) return null
    return Math.min(100, (trafficTotal.value / limit) * 100)
})
const trafficMain = computed(() => (trafficPct.value !== null ? `${trafficPct.value.toFixed(1)}%` : '∞'))
const trafficDetail = computed(() =>
    trafficLimit.value
        ? `${formatBytes(trafficTotal.value)} / ${formatBytes(trafficLimit.value)}`
        : `${formatBytes(trafficTotal.value)} / 不限`,
)

/** 到期剩余天数；已到期返回 0，接口没给返回 null */
const daysLeft = computed(() => {
    const at = props.machine.expires_at
    if (!at) return null
    const diff = at - Date.now() / 1000
    if (diff <= 0) return 0
    return Math.ceil(diff / 86400)
})

const isExpired = computed(() => daysLeft.value !== null && daysLeft.value <= 0)

const expiryText = computed(() => {
    if (daysLeft.value === null) return '剩余—'
    if (isExpired.value) return '已过期'
    return `剩余${daysLeft.value}天`
})

const expiryClass = computed(() => {
    if (isExpired.value) return 'text-error'
    if (daysLeft.value !== null && daysLeft.value <= 7) return 'text-warning'
    return 'text-[color:var(--card-fg)]'
})

function pct(v: number | null) {
    return `${v ?? 0}%`
}

/** 按使用程度给进度条配色：<60 荧光绿，60~85 橙，≥85 红 */
function barColor(v: number | null) {
    if (v !== null && v >= 85) return '#ff4d4f'
    if (v !== null && v >= 60) return '#ff9f1a'
    return '#00e676'
}

const touchOnly = typeof window !== 'undefined' && window.matchMedia('(hover: none)').matches

function handleClick() {
    if (touchOnly) emit('open', props.machine)
    else emit('select', props.machine)
}
</script>

<template>
    <div
        class="glass-card group relative flex cursor-pointer flex-col rounded-lg p-5 pl-5 transition-colors"
        :class="
            selected
                ? 'border-primary/60 bg-primary/[0.05] shadow-[0_2px_10px_-3px_rgba(59,130,246,0.35)]'
                : 'hover:border-primary/35 hover:shadow-[0_2px_10px_-3px_rgba(0,0,0,0.15)]'
        "
        title="双击查看机器详情"
        @click="handleClick"
        @dblclick="emit('open', machine)">
        <span
            v-if="selected"
            class="absolute top-4 bottom-4 left-0 w-[3px] rounded-full bg-primary"
            aria-hidden="true" />

        <!-- 名称 + revision -->
        <div class="flex items-center gap-1.5">
            <span class="dot shrink-0" :class="machine.online ? 'dot-live' : 'dot-error'" />
            <span class="min-w-0 truncate text-[13px] font-semibold text-[color:var(--card-fg)]">
                {{ machine.name }}
            </span>
            <span class="ml-auto flex shrink-0 items-center gap-1.5">
                <RegionFlag :code="machine.region" />
                <OsIcon :os="machine.os" :os-name="machine.os_name" :arch="machine.arch" />
                <span
                    class="num text-[11px]"
                    :class="
                        machine.sync_status === 'failed'
                            ? 'text-error'
                            : machine.sync_status === 'pending'
                              ? 'text-warning'
                              : 'text-[color:var(--card-fg-soft)]'
                    "
                    :title="
                        machine.sync_status === 'failed'
                            ? `下发失败：${machine.sync_errors.map((e) => e.error).join('；')}`
                            : undefined
                    ">
                    {{
                        (machine.sync_status === 'failed' ? '✕ ' : '') +
                        (machine.online && machine.applied_revision !== machine.desired_revision
                            ? `#${machine.applied_revision}→#${machine.desired_revision}`
                            : `#${machine.applied_revision}`)
                    }}
                </span>
            </span>
        </div>

        <!-- CPU / 内存 / 硬盘 / 流量 -->
        <div class="mt-4 grid grid-cols-2 gap-3">
            <div class="tile min-w-0 px-3 py-3">
                <div class="flex items-center gap-1.5">
                    <svg
                        viewBox="0 0 24 24"
                        class="h-3 w-3 shrink-0 text-primary"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.8"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        aria-hidden="true">
                        <rect x="7" y="7" width="10" height="10" rx="2" />
                        <path
                            d="M10.5 3.5v3M13.5 3.5v3M10.5 17.5v3M13.5 17.5v3M3.5 10.5h3M3.5 13.5h3M17.5 10.5h3M17.5 13.5h3" />
                    </svg>
                    <span class="shrink-0 text-[11px] text-[color:var(--card-fg)]">CPU</span>
                    <span class="num ml-auto min-w-0 truncate text-[11.5px] font-semibold text-[color:var(--card-fg)]">
                        {{ cpuPct !== null ? `${cpuPct.toFixed(1)}%` : '—' }}
                    </span>
                </div>
                <div class="mt-2 h-[4px] w-full overflow-hidden rounded-full bg-base-content/10">
                    <div
                        class="h-full rounded-full"
                        :style="{ width: pct(cpuPct), backgroundColor: barColor(cpuPct) }" />
                </div>
                <div class="num mt-2 truncate text-[11px] text-[color:var(--card-fg-soft)]">{{ cpuDetail }}</div>
            </div>

            <div class="tile min-w-0 px-3 py-3">
                <div class="flex items-center gap-1.5">
                    <svg
                        viewBox="0 0 24 24"
                        class="h-3 w-3 shrink-0 text-accent"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.8"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        aria-hidden="true">
                        <rect x="4" y="7.5" width="16" height="9" rx="1.6" />
                        <path d="M7.5 16.5v3M16.5 16.5v3" />
                        <path d="M9.5 11h.01M12 11h.01M14.5 11h.01" />
                    </svg>
                    <span class="shrink-0 text-[11px] text-[color:var(--card-fg)]">内存</span>
                    <span class="num ml-auto min-w-0 truncate text-[11.5px] font-semibold text-[color:var(--card-fg)]">
                        {{ memPct !== null ? `${memPct}%` : '—' }}
                    </span>
                </div>
                <div class="mt-2 h-[4px] w-full overflow-hidden rounded-full bg-base-content/10">
                    <div
                        class="h-full rounded-full"
                        :style="{ width: pct(memPct), backgroundColor: barColor(memPct) }" />
                </div>
                <div class="num mt-2 truncate text-[11px] text-[color:var(--card-fg-soft)]">{{ memDetail }}</div>
            </div>

            <div class="tile min-w-0 px-3 py-3">
                <div class="flex items-center gap-1.5">
                    <svg
                        viewBox="0 0 24 24"
                        class="h-3 w-3 shrink-0 text-info"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.8"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        aria-hidden="true">
                        <rect x="3.5" y="5" width="17" height="6.5" rx="1.6" />
                        <rect x="3.5" y="14" width="17" height="5" rx="1.6" />
                        <path d="M7 8.2h.01" />
                    </svg>
                    <span class="shrink-0 text-[11px] text-[color:var(--card-fg)]">硬盘</span>
                    <span class="num ml-auto min-w-0 truncate text-[11.5px] font-semibold text-[color:var(--card-fg)]">
                        {{ diskPct !== null ? `${diskPct}%` : '—' }}
                    </span>
                </div>
                <div class="mt-2 h-[4px] w-full overflow-hidden rounded-full bg-base-content/10">
                    <div
                        class="h-full rounded-full"
                        :style="{ width: pct(diskPct), backgroundColor: barColor(diskPct) }" />
                </div>
                <div class="num mt-2 truncate text-[11px] text-[color:var(--card-fg-soft)]">{{ diskDetail }}</div>
            </div>

            <div class="tile min-w-0 px-3 py-3">
                <div class="flex items-center gap-1.5">
                    <svg
                        viewBox="0 0 24 24"
                        class="h-3 w-3 shrink-0 text-[color:var(--card-fg-soft)]"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.8"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        aria-hidden="true">
                        <path d="M4 15.5 9 10l3.5 3.5L20 6" />
                        <path d="M20 11V6h-5" />
                    </svg>
                    <span class="shrink-0 text-[11px] text-[color:var(--card-fg)]">流量</span>
                    <span class="num ml-auto min-w-0 truncate text-[11.5px] font-semibold text-[color:var(--card-fg)]">
                        {{ trafficMain }}
                    </span>
                </div>
                <div class="mt-2 h-[4px] w-full overflow-hidden rounded-full bg-base-content/10">
                    <div
                        class="h-full rounded-full"
                        :style="{ width: pct(trafficPct), backgroundColor: barColor(trafficPct) }" />
                </div>
                <div class="num mt-2 truncate text-[11px] text-[color:var(--card-fg-soft)]">{{ trafficDetail }}</div>
            </div>
        </div>

        <!-- 实时速率 / 累计流量 / 剩余天数 -->
        <div class="mt-3 grid grid-cols-2 gap-2.5 2xl:grid-cols-3">
            <div class="tile col-span-2 min-w-0 px-3 py-2.5 2xl:col-span-1">
                <div class="num truncate text-[11px] leading-tight text-success">
                    ↑ {{ machine.online && rate ? formatRate(rate.upBps) : '-' }}
                </div>
                <div class="num truncate text-[11px] leading-tight text-info">
                    ↓ {{ machine.online && rate ? formatRate(rate.downBps) : '-' }}
                </div>
            </div>

            <div class="tile min-w-0 px-3 py-2.5">
                <div class="num truncate text-[11px] leading-tight text-[color:var(--card-fg)]">
                    ↑ {{ formatBytes(machine.total_up) }}
                </div>
                <div class="num truncate text-[11px] leading-tight text-[color:var(--card-fg)]">
                    ↓ {{ formatBytes(machine.total_down) }}
                </div>
            </div>

            <div class="tile flex min-w-0 items-center gap-1 px-3 py-2.5 2xl:col-span-1">
                <svg
                    viewBox="0 0 24 24"
                    class="h-3 w-3 shrink-0 text-[color:var(--card-fg-soft)]"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="1.8"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                    aria-hidden="true">
                    <rect x="3.5" y="5.5" width="17" height="15" rx="2" />
                    <path d="M3.5 10h17M8 3.5v4M16 3.5v4" />
                </svg>
                <span class="num truncate text-[11px] leading-tight" :class="expiryClass">
                    {{ expiryText }}
                </span>
            </div>
        </div>
    </div>
</template>
