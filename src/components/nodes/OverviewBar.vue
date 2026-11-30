<script setup lang="ts">
import { computed } from 'vue'
import type { OverviewResponse } from '../../shared/api/models'
import { formatBytes, formatRate } from '../../shared/utils/format'

const props = defineProps<{
    overview: OverviewResponse | null
    traffic?: Record<string, { upBps: number; downBps: number }>
}>()

const onlineRatio = computed(() => {
    const total = props.overview?.machines_total ?? 0
    if (!total) return 0
    return Math.round(((props.overview?.machines_online ?? 0) / total) * 100)
})

const runningRatio = computed(() => {
    const total = props.overview?.nodes_enabled ?? 0
    if (!total) return 0
    return Math.round(((props.overview?.nodes_running ?? 0) / total) * 100)
})

const upRatio = computed(() => {
    const up = props.overview?.total_up ?? 0
    const down = props.overview?.total_down ?? 0
    if (up + down === 0) return 0
    return Math.round((up / (up + down)) * 100)
})

/** 全场实时速率：各在线机器速率求和，由累计流量差分得来 */
const throughput = computed(() => {
    const rates = Object.values(props.traffic ?? {})
    return rates.reduce((acc, r) => ({ up: acc.up + r.upBps, down: acc.down + r.downBps }), { up: 0, down: 0 })
})
</script>

<template>
    <section class="panel grid grid-cols-2 gap-px overflow-hidden bg-base-content/10 xl:grid-cols-4">
        <!-- Agent 在线 -->
        <div class="bg-base-100/30 px-3.5 py-3">
            <div class="flex h-4 items-center gap-2">
                <span class="dot" :class="overview?.machines_online ? 'dot-live' : ''" />
                <span class="micro">Agents online</span>
            </div>
            <div class="mt-1.5 flex h-[26px] items-baseline gap-1.5">
                <span class="readout text-[22px] font-semibold leading-none">
                    {{ overview?.machines_online ?? 0 }}
                </span>
                <span class="num text-[12px] leading-none text-base-content/60">
                    / {{ overview?.machines_total ?? 0 }}
                </span>
            </div>
            <div class="mt-1 h-[3px] w-full overflow-hidden rounded-full bg-base-content/10">
                <div
                    class="h-full rounded-full bg-success/80 transition-[width] duration-500"
                    :style="{ width: `${onlineRatio}%` }" />
            </div>
            <div class="sub mt-2">WebSocket 持久化控制面</div>
        </div>

        <!-- 运行节点 -->
        <div class="bg-base-100/30 px-3.5 py-3">
            <div class="flex h-4 items-center gap-2">
                <span
                    class="dot"
                    :class="
                        (overview?.nodes_error ?? 0) > 0 ? 'dot-error' : overview?.nodes_running ? 'dot-live' : ''
                    " />
                <span class="micro">Nodes running</span>
            </div>
            <div class="mt-1.5 flex h-[26px] items-baseline gap-1.5">
                <span class="readout text-[22px] font-semibold leading-none">
                    {{ overview?.nodes_running ?? 0 }}
                </span>
                <span class="num text-[12px] leading-none text-base-content/60">
                    / {{ overview?.nodes_enabled ?? 0 }}
                </span>
                <span class="text-[11px] leading-none text-base-content/60">启用</span>
            </div>
            <div class="mt-1 h-[3px] w-full overflow-hidden rounded-full bg-base-content/10">
                <div
                    class="h-full rounded-full bg-primary/80 transition-[width] duration-500"
                    :style="{ width: `${runningRatio}%` }" />
            </div>
            <div class="sub mt-2 flex items-center gap-1.5">
                <span>共 {{ overview?.nodes_total ?? 0 }} 个节点</span>
                <template v-if="(overview?.nodes_error ?? 0) > 0">
                    <span class="h-2.5 w-px bg-base-content/25" />
                    <span class="font-medium text-error">{{ overview?.nodes_error }} 个异常</span>
                </template>
            </div>
        </div>

        <!-- 连接 -->
        <div class="bg-base-100/30 px-3.5 py-3">
            <div class="flex h-4 items-center gap-2">
                <span class="dot" :class="overview?.active_conns ? 'dot-live' : ''" />
                <span class="micro">Live conns</span>
            </div>
            <div class="mt-1.5 flex h-[26px] items-baseline gap-1.5">
                <span class="readout text-[22px] font-semibold leading-none">
                    {{ overview?.active_conns ?? 0 }}
                </span>
            </div>
            <div class="mt-1 h-[3px] w-full rounded-full bg-base-content/10" />
            <div class="sub mt-2">所有在线节点当前并发</div>
        </div>

        <!-- 流量：当前速率 + 累计 -->
        <div class="bg-base-100/30 px-3.5 py-3">
            <div class="flex h-4 items-center gap-2">
                <span class="micro">Traffic</span>
            </div>
            <div class="mt-1.5 flex h-[26px] items-center gap-2 sm:gap-3">
                <span
                    class="readout text-[11.5px] font-semibold leading-none whitespace-nowrap text-accent sm:text-[13px]">
                    <span class="mr-0.5 text-[11px] opacity-70">↑</span>
                    {{ formatRate(throughput.up) }}
                </span>
                <span
                    class="readout text-[11.5px] font-semibold leading-none whitespace-nowrap text-secondary sm:text-[13px]">
                    <span class="mr-0.5 text-[11px] opacity-70">↓</span>
                    {{ formatRate(throughput.down) }}
                </span>
            </div>
            <div class="mt-1 flex h-[3px] w-full overflow-hidden rounded-full bg-base-content/10">
                <div class="h-full bg-accent/80 transition-[width] duration-500" :style="{ width: `${upRatio}%` }" />
                <div class="h-full flex-1 bg-secondary/80" />
            </div>
            <div class="sub mt-2 flex items-center gap-2">
                <span class="text-base-content/60">累计</span>
                <span class="readout text-[11px] text-accent">↑{{ formatBytes(overview?.total_up ?? 0) }}</span>
                <span class="readout text-[11px] text-secondary">↓{{ formatBytes(overview?.total_down ?? 0) }}</span>
            </div>
        </div>
    </section>
</template>
