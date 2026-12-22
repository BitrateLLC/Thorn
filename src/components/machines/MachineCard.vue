<script setup lang="ts">
import { computed } from 'vue'
import type { MachineUpgrade, MachineView } from '../../shared/api/models'
import { formatBytes, formatRate, formatTimeAgo } from '../../shared/utils/format'
import { cpuUsage, diskUsage, memUsage } from '../../shared/utils/machineMetrics'
import { isUpgrading, upgradeStatus } from '../../shared/utils/upgrade'
import OsIcon from './OsIcon.vue'
import RegionFlag from './RegionFlag.vue'
import UsageBar from './UsageBar.vue'

const props = defineProps<{
    machine: MachineView
    rate: { upBps: number; downBps: number } | null
    upgrade: MachineUpgrade | null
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

const usages = computed(() => {
    const m = props.machine
    const rows = [
        { label: 'CPU', ...cpuUsage(m) },
        { label: '内存', ...memUsage(m) },
        { label: '硬盘', ...diskUsage(m) },
    ]
    // 只有设了上限才有「用了百分之几」可言
    if (m.traffic_limit_bytes) {
        const used = m.total_up + m.total_down
        rows.push({
            label: '流量',
            detail: `${formatBytes(used)} / ${formatBytes(m.traffic_limit_bytes)}`,
            pct: Math.min(100, (used / m.traffic_limit_bytes) * 100),
        })
    }
    return rows
})

const subtitle = computed(() => {
    const m = props.machine
    if (!m.online) return m.last_seen_at ? `离线 · 最后上报 ${formatTimeAgo(m.last_seen_at)}` : '离线 · 从未连接'
    return m.os_name ?? ([m.os, m.arch].filter(Boolean).join(' / ') || m.machine_id)
})

/** 到期提示；没设到期时间则不显示 */
const expiry = computed(() => {
    const at = props.machine.expires_at
    if (!at) return null
    const days = Math.ceil((at - Date.now() / 1000) / 86400)
    if (days <= 0) return { text: '已过期', tone: 'text-error' }
    return { text: `剩余 ${days} 天`, tone: days <= 7 ? 'text-warning' : '' }
})

const revision = computed(() => {
    const m = props.machine
    if (isUpgrading(props.upgrade)) return { ...upgradeStatus(m, props.upgrade), title: '' }
    if (m.sync_status === 'failed') {
        return {
            text: '下发失败',
            tone: 'text-error',
            title: m.sync_errors.map((e) => e.error).join('；'),
        }
    }
    if (m.online && m.applied_revision !== m.desired_revision) {
        return {
            text: '配置待应用',
            tone: 'text-warning',
            title: `新配置 #${m.desired_revision} 等待 Agent 应用（当前 #${m.applied_revision}）`,
        }
    }
    /** 正常同步时不显示版本号 */
    return null
})

const touchOnly = typeof window !== 'undefined' && window.matchMedia('(hover: none)').matches

function handleClick() {
    if (touchOnly) emit('open', props.machine)
    else emit('select', props.machine)
}
</script>

<template>
    <div
        class="panel flex cursor-pointer flex-col transition-[border-color,box-shadow] duration-150"
        :class="
            selected
                ? '!border-primary/60 ring-1 ring-primary/40'
                : 'hover:!border-primary/40 hover:shadow-[0_4px_14px_-6px_rgb(0_0_0/0.2)]'
        "
        @click="handleClick"
        @dblclick="emit('open', machine)">
        <header class="flex items-start gap-3 px-5 pt-4.5">
            <div class="min-w-0 flex-1">
                <div class="flex items-center gap-2">
                    <span class="dot !h-2 !w-2" :class="machine.online ? 'dot-live' : 'dot-error'" />
                    <h3 class="truncate text-[15px] font-semibold tracking-tight">{{ machine.name }}</h3>
                </div>
                <p
                    class="num mt-1 truncate text-[12.5px]"
                    :class="machine.online ? 'text-base-content/60' : 'text-error/90'"
                    :title="subtitle">
                    {{ subtitle }}
                </p>
            </div>
            <span class="mt-0.5 flex shrink-0 items-center gap-1.5">
                <RegionFlag :code="machine.region" shape="tile" />
                <OsIcon :os="machine.os" :os-name="machine.os_name" :arch="machine.arch" />
            </span>
        </header>

        <div class="flex flex-col gap-3.5 px-5 py-4" :class="!machine.online && 'opacity-50'">
            <UsageBar v-for="u in usages" :key="u.label" :label="u.label" :detail="u.detail" :pct="u.pct" />
        </div>

        <dl class="mt-auto grid grid-cols-2 border-t border-base-300/70">
            <div class="min-w-0 px-5 py-3">
                <dt class="text-[12px] text-base-content/60">实时速率</dt>
                <dd class="num mt-1 text-[13px] leading-relaxed font-medium">
                    <div class="truncate">
                        <span class="text-accent">↑</span>
                        {{ machine.online && rate ? formatRate(rate.upBps) : '—' }}
                    </div>
                    <div class="truncate">
                        <span class="text-primary">↓</span>
                        {{ machine.online && rate ? formatRate(rate.downBps) : '—' }}
                    </div>
                </dd>
            </div>
            <div class="min-w-0 border-l border-base-300/70 px-5 py-3">
                <dt class="text-[12px] text-base-content/60">代理流量</dt>
                <dd class="num mt-1 text-[13px] leading-relaxed font-medium">
                    <div class="truncate">
                        <span class="text-accent">↑</span>
                        {{ formatBytes(machine.total_up) }}
                    </div>
                    <div class="truncate">
                        <span class="text-primary">↓</span>
                        {{ formatBytes(machine.total_down) }}
                    </div>
                </dd>
            </div>
        </dl>

        <footer
            class="num flex items-center gap-2 border-t border-base-300/70 py-2 pr-2.5 pl-5 text-[12.5px] text-base-content/60">
            <span v-if="revision" class="truncate" :class="revision.tone" :title="revision.title">
                {{ revision.text }}
            </span>
            <span v-if="revision && expiry" class="text-base-content/30">·</span>
            <span v-if="expiry" class="shrink-0" :class="expiry.tone">{{ expiry.text }}</span>
            <button
                type="button"
                class="ml-auto shrink-0 rounded-md px-2.5 py-1 text-[13px] font-medium text-primary transition-colors hover:bg-primary/10"
                @click.stop="emit('open', machine)"
                @dblclick.stop>
                详情
            </button>
        </footer>
    </div>
</template>
