<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import ModuleHeader from '../components/layout/ModuleHeader.vue'
import DateRangePicker from '../components/common/DateRangePicker.vue'
import { useTimeRange } from '../composables/useTimeRange'
import { systemApi } from '../shared/api/modules/system'
import type { DashboardView } from '../shared/api/models'
import { formatBytes } from '../shared/utils/format'
import { useAuth } from '../composables/useAuth'
import { useToast } from '../composables/useToast'
import { useI18n } from '../i18n'

const { t } = useI18n()

const { pushToast } = useToast()
const { hasPermission } = useAuth()
/** 营收、佣金卡片与收入概览需要 dashboard:revenue */
const canSeeRevenue = computed(() => hasPermission('dashboard:revenue'))
const data = ref<DashboardView | null>(null)

/** 全局时间范围（页面间共享） */
const { startDate, endDate } = useTimeRange()

/** 区间内的每日收入点（后端按所选区间返回） */
const points = computed(() => data.value?.daily_revenue ?? [])

function money(cents: number | null | undefined) {
    if (cents === null || cents === undefined) return '¥0.00'
    return `¥${(cents / 100).toLocaleString('zh-CN', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`
}

function pct(v: number | null | undefined) {
    if (v === null || v === undefined) return '0%'
    return `${Math.abs(v).toFixed(1)}%`
}

let loadSeq = 0
async function load() {
    const seq = ++loadSeq
    try {
        const res = await systemApi.getDashboard(startDate.value, endDate.value)
        // 快速切换区间时只保留最后一次请求的结果
        if (seq === loadSeq) data.value = res
    } catch (err) {
        if (seq !== loadSeq) return
        pushToast('error', t('dashboard.loadFailed', { msg: err instanceof Error ? err.message : String(err) }))
    }
}

onMounted(load)
watch([startDate, endDate], load)

/** 柱状图指标：按金额或按订单数 */
const metric = ref<'amount' | 'count'>('amount')

/** 收入概览柱状图：按自定义区间；没有数据的日子只画一条细线 */
const bars = computed(() => {
    const list = points.value.map((p) => ({ date: p.date, v: metric.value === 'amount' ? p.cents : p.orders }))
    const max = Math.max(1, ...list.map((p) => p.v))
    return list.map((p, i) => ({
        i,
        date: p.date,
        v: p.v,
        h: p.v > 0 ? Math.max(4, Math.round((p.v / max) * 100)) : 1,
        label: metric.value === 'amount' ? money(p.v) : t('dashboard.ordersCount', { n: p.v }),
    }))
})

const rangeLabel = computed(() => `${startDate.value} 至 ${endDate.value}`)
</script>

<template>
    <div class="flex min-h-full flex-col">
        <ModuleHeader :title="t('dashboard.title')" />

        <main class="page-shell flex flex-1 flex-col gap-4 pt-4 pb-5">
            <!-- 指标卡 -->
            <section class="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-4">
                <!-- 今日收入 -->
                <div v-if="canSeeRevenue" class="panel relative p-4">
                    <div class="flex items-start justify-between">
                        <span class="micro">{{ t('dashboard.todayRevenue') }}</span>
                        <svg
                            viewBox="0 0 24 24"
                            class="h-4 w-4 text-base-content/35"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="1.6"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                            aria-hidden="true">
                            <path d="M12 3v18M17 6.5h-6.2a3 3 0 0 0 0 6h2.4a3 3 0 0 1 0 6H7" />
                        </svg>
                    </div>
                    <div class="num mt-2 text-[24px] font-semibold leading-none">
                        {{ money(data?.today_revenue_cents) }}
                    </div>
                    <div class="mt-2 flex items-center gap-1 text-[11px]">
                        <span :class="(data?.today_revenue_delta_pct ?? 0) >= 0 ? 'text-success' : 'text-error'">
                            {{ (data?.today_revenue_delta_pct ?? 0) >= 0 ? '↑' : '↓'
                            }}{{ pct(data?.today_revenue_delta_pct) }}
                        </span>
                        <span class="text-base-content/50">{{ t('dashboard.vsYesterday') }}</span>
                    </div>
                </div>

                <!-- 月收入 -->
                <div v-if="canSeeRevenue" class="panel relative p-4">
                    <div class="flex items-start justify-between">
                        <span class="micro">{{ t('dashboard.monthRevenue') }}</span>
                        <svg
                            viewBox="0 0 24 24"
                            class="h-4 w-4 text-base-content/35"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="1.6"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                            aria-hidden="true">
                            <path d="M4 19V9M10 19V5M16 19v-7M21 19H3" />
                        </svg>
                    </div>
                    <div class="num mt-2 text-[24px] font-semibold leading-none">
                        {{ money(data?.month_revenue_cents) }}
                    </div>
                    <div class="mt-2 flex items-center gap-1 text-[11px]">
                        <span :class="(data?.month_revenue_delta_pct ?? 0) >= 0 ? 'text-success' : 'text-error'">
                            {{ (data?.month_revenue_delta_pct ?? 0) >= 0 ? '↑' : '↓'
                            }}{{ pct(data?.month_revenue_delta_pct) }}
                        </span>
                        <span class="text-base-content/50">{{ t('dashboard.vsLastMonth') }}</span>
                    </div>
                </div>

                <!-- 待处理工单 -->
                <div class="panel relative p-4">
                    <div class="flex items-start justify-between">
                        <span class="micro">{{ t('dashboard.pendingTickets') }}</span>
                        <svg
                            viewBox="0 0 24 24"
                            class="h-4 w-4 text-base-content/35"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="1.6"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                            aria-hidden="true">
                            <path d="M21 12a8 8 0 0 1-8 8H4l2.2-2.6A8 8 0 1 1 21 12Z" />
                        </svg>
                    </div>
                    <div class="num mt-2 text-[24px] font-semibold leading-none">{{ data?.pending_tickets ?? 0 }}</div>
                    <div class="mt-2 text-[11px] text-base-content/50">
                        {{
                            (data?.pending_tickets ?? 0) > 0 ? t('dashboard.ticketsPending') : t('dashboard.noTickets')
                        }}
                    </div>
                </div>

                <!-- 待处理佣金 -->
                <div v-if="canSeeRevenue" class="panel relative p-4">
                    <div class="flex items-start justify-between">
                        <span class="micro">{{ t('dashboard.pendingCommission') }}</span>
                        <svg
                            viewBox="0 0 24 24"
                            class="h-4 w-4 text-base-content/35"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="1.6"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                            aria-hidden="true">
                            <path
                                d="M3.5 7.5h17v11h-17zM3.5 7.5 7 3.5h10l3.5 4M16.5 13a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0Z" />
                        </svg>
                    </div>
                    <div class="num mt-2 text-[24px] font-semibold leading-none">
                        {{ money(data?.pending_commission_cents) }}
                    </div>
                    <div class="mt-2 text-[11px] text-base-content/50">{{ t('dashboard.commissionPending') }}</div>
                </div>

                <!-- 月新增用户 -->
                <div class="panel relative p-4">
                    <div class="flex items-start justify-between">
                        <span class="micro">{{ t('dashboard.monthNewUsers') }}</span>
                        <svg
                            viewBox="0 0 24 24"
                            class="h-4 w-4 text-base-content/35"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="1.6"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                            aria-hidden="true">
                            <path
                                d="M15 19v-1.5a3.5 3.5 0 0 0-3.5-3.5h-4A3.5 3.5 0 0 0 4 17.5V19M11.3 10.5a3.2 3.2 0 1 0 0-6.4 3.2 3.2 0 0 0 0 6.4ZM18.5 8v6M21.5 11h-6" />
                        </svg>
                    </div>
                    <div class="num mt-2 text-[24px] font-semibold leading-none">{{ data?.month_new_users ?? 0 }}</div>
                    <div class="mt-2 flex items-center gap-1 text-[11px]">
                        <span :class="(data?.month_new_users_delta_pct ?? 0) >= 0 ? 'text-success' : 'text-error'">
                            {{ (data?.month_new_users_delta_pct ?? 0) >= 0 ? '↑' : '↓'
                            }}{{ pct(data?.month_new_users_delta_pct) }}
                        </span>
                        <span class="text-base-content/50">{{ t('dashboard.vsLastMonth') }}</span>
                    </div>
                </div>

                <!-- 总用户 -->
                <div class="panel relative p-4">
                    <div class="flex items-start justify-between">
                        <span class="micro">{{ t('dashboard.totalUsers') }}</span>
                        <svg
                            viewBox="0 0 24 24"
                            class="h-4 w-4 text-base-content/35"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="1.6"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                            aria-hidden="true">
                            <path
                                d="M16 19v-1.5a3.5 3.5 0 0 0-3.5-3.5h-5A3.5 3.5 0 0 0 4 17.5V19M10 10.5a3.2 3.2 0 1 0 0-6.4 3.2 3.2 0 0 0 0 6.4ZM17.5 10.5 20 11.7v2.4c0 2-1.1 3.7-2.5 4.4-1.4-.7-2.5-2.4-2.5-4.4v-2.4l2.5-1.2Z" />
                        </svg>
                    </div>
                    <div class="num mt-2 text-[24px] font-semibold leading-none">{{ data?.total_users ?? 0 }}</div>
                    <div class="mt-2 text-[11px] text-base-content/50">
                        {{ t('dashboard.activeUsers', { n: data?.active_users ?? 0 }) }}
                    </div>
                </div>

                <!-- 月上传 -->
                <div class="panel relative p-4">
                    <div class="flex items-start justify-between">
                        <span class="micro">{{ t('dashboard.monthUpload') }}</span>
                        <svg
                            viewBox="0 0 24 24"
                            class="h-4 w-4 text-base-content/35"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="1.6"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                            aria-hidden="true">
                            <path d="M12 16V4m0 0L7.5 8.5M12 4l4.5 4.5M4 16v3a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-3" />
                        </svg>
                    </div>
                    <div class="num mt-2 text-[24px] font-semibold leading-none">
                        {{ formatBytes(data?.month_upload_bytes ?? 0) }}
                    </div>
                    <div class="mt-2 text-[11px] text-base-content/50">
                        {{ t('dashboard.todayBytes', { v: formatBytes(data?.today_upload_bytes ?? 0) }) }}
                    </div>
                </div>

                <!-- 月下载 -->
                <div class="panel relative p-4">
                    <div class="flex items-start justify-between">
                        <span class="micro">{{ t('dashboard.monthDownload') }}</span>
                        <svg
                            viewBox="0 0 24 24"
                            class="h-4 w-4 text-base-content/35"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="1.6"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                            aria-hidden="true">
                            <path d="M12 4v12m0 0 4.5-4.5M12 16l-4.5-4.5M4 16v3a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-3" />
                        </svg>
                    </div>
                    <div class="num mt-2 text-[24px] font-semibold leading-none">
                        {{ formatBytes(data?.month_download_bytes ?? 0) }}
                    </div>
                    <div class="mt-2 text-[11px] text-base-content/50">
                        {{ t('dashboard.todayBytes', { v: formatBytes(data?.today_download_bytes ?? 0) }) }}
                    </div>
                </div>
            </section>

            <!-- 收入概览 -->
            <section v-if="canSeeRevenue" class="panel overflow-hidden">
                <div class="flex flex-wrap items-center justify-between gap-3 border-b border-base-300 px-5 py-3">
                    <div class="flex items-baseline gap-3">
                        <h2 class="text-[14px] font-semibold">{{ t('dashboard.revenueOverview') }}</h2>
                        <span class="num text-[11px] text-base-content/50">{{ rangeLabel }}</span>
                    </div>
                    <div class="flex items-center gap-2">
                        <DateRangePicker v-model:start="startDate" v-model:end="endDate" />
                        <div class="glass-soft flex gap-1 rounded-md p-0.5 text-[11px]" role="group">
                            <button
                                v-for="m in ['amount', 'count'] as const"
                                :key="m"
                                type="button"
                                class="rounded px-2 py-1 transition-colors"
                                :class="
                                    metric === m
                                        ? 'bg-base-content/[0.08] font-medium'
                                        : 'text-base-content/60 hover:text-base-content'
                                "
                                :aria-pressed="metric === m"
                                @click="metric = m">
                                {{ t(m === 'amount' ? 'dashboard.amount' : 'dashboard.count') }}
                            </button>
                        </div>
                    </div>
                </div>

                <div class="px-5 py-4">
                    <div class="grid grid-cols-1 gap-6 sm:grid-cols-2">
                        <div>
                            <div class="sub">{{ t('dashboard.totalRevenue') }}</div>
                            <div class="num mt-1 text-[22px] font-semibold leading-none">
                                {{ money(data?.total_revenue_cents) }}
                            </div>
                            <div class="sub mt-2">
                                {{ t('dashboard.ordersCount', { n: data?.revenue_orders ?? 0 }) }}
                            </div>
                            <div class="sub">{{ t('dashboard.avgOrder', { v: money(data?.avg_order_cents) }) }}</div>
                        </div>
                        <div>
                            <div class="sub">{{ t('dashboard.totalCommission') }}</div>
                            <div class="num mt-1 text-[22px] font-semibold leading-none">
                                {{ money(data?.total_commission_cents) }}
                            </div>
                            <div class="sub mt-2">
                                {{ t('dashboard.ordersCount', { n: data?.commission_orders ?? 0 }) }}
                            </div>
                            <div class="sub">
                                {{
                                    t('dashboard.commissionRatio', {
                                        v: ((data?.commission_ratio ?? 0) * 100).toFixed(1) + '%',
                                    })
                                }}
                            </div>
                        </div>
                    </div>

                    <!-- 近 30 天收入柱状图 -->
                    <div class="mt-5">
                        <div class="flex h-36 items-end gap-1">
                            <div
                                v-for="b in bars"
                                :key="b.i"
                                class="group relative flex-1 rounded-t-[2px] transition-colors"
                                :class="b.v > 0 ? 'bg-primary/25 hover:bg-primary/55' : 'bg-base-content/10'"
                                :style="{ height: `${b.h}%` }"
                                :title="`${b.date} · ${b.label}`">
                                <span
                                    class="pointer-events-none absolute -top-4 left-1/2 hidden -translate-x-1/2 text-[10px] whitespace-nowrap text-base-content/70 group-hover:block">
                                    {{ b.label }}
                                </span>
                            </div>
                        </div>
                        <div
                            class="mt-2 flex justify-between border-t border-base-300 pt-2 text-[10.5px] text-base-content/45">
                            <span>{{ startDate }}</span>
                            <span>{{ endDate }}</span>
                        </div>
                    </div>
                </div>
            </section>
        </main>
    </div>
</template>
