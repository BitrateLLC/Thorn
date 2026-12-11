<script setup lang="ts">
import { useToast } from '../../composables/useToast'
import type { SubOrderView } from '../../shared/api/models'
import { subscriptionApi } from '../../shared/api/modules/subscriptions'
import { formatClock, formatDay } from '../../shared/utils/format'
import { formatPrice } from '../../shared/utils/price'

defineProps<{ orders: SubOrderView[] }>()
const emit = defineEmits<{
    (e: 'browsePlans'): void
    (e: 'changed'): void
}>()

const { pushToast } = useToast()

const STATUS: Record<string, { label: string; tone: string }> = {
    paid: { label: '已支付', tone: 'bg-success/10 text-success' },
    pending: { label: '待支付', tone: 'bg-warning/10 text-warning' },
    cancelled: { label: '已取消', tone: 'bg-base-200 text-base-content/60' },
    refunded: { label: '已退款', tone: 'bg-base-200 text-base-content/60' },
}
const statusOf = (s: string) => STATUS[s] ?? { label: s, tone: 'bg-base-200 text-base-content/60' }

async function cancel(order: SubOrderView) {
    if (!window.confirm(`确定取消待支付订单 ${order.order_no}？`)) return
    try {
        await subscriptionApi.cancelMyOrder(order.order_no)
        pushToast('info', `已取消订单 ${order.order_no}`)
        emit('changed')
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    }
}
</script>

<template>
    <section v-if="orders.length === 0" class="portal-card px-6 py-20 text-center">
        <h2 class="text-[18px] font-semibold">还没有订单</h2>
        <p class="mt-2 text-[14.5px] text-base-content/60">购买套餐后，可以在这里查看支付状态。</p>
        <button type="button" class="portal-btn-primary mt-6" @click="emit('browsePlans')">选购套餐</button>
    </section>

    <ul v-else class="portal-card divide-y divide-base-300/60">
        <li v-for="o in orders" :key="o.id" class="flex flex-wrap items-center gap-x-5 gap-y-2 px-6 py-4.5">
            <div class="min-w-0 flex-1 basis-60">
                <div class="flex items-center gap-2.5">
                    <span class="truncate text-[15px] font-medium">{{ o.plan_name }}</span>
                    <span
                        class="shrink-0 rounded-full px-2.5 py-0.5 text-[12.5px] font-medium"
                        :class="statusOf(o.status).tone">
                        {{ statusOf(o.status).label }}
                    </span>
                </div>
                <div class="num mt-1 text-[13px] break-all text-base-content/55">
                    {{ formatDay(o.created_at) }} {{ formatClock(o.created_at) }} · {{ o.order_no }}
                </div>
                <p v-if="o.payment_instructions && o.status === 'pending'" class="mt-1.5 text-[13.5px] text-warning">
                    {{ o.payment_instructions }}
                </p>
            </div>
            <span class="num text-[16px] font-semibold">{{ formatPrice(o.amount_cents, o.currency) }}</span>
            <button
                v-if="o.status === 'pending'"
                type="button"
                class="portal-btn-ghost !text-error hover:!bg-error/10"
                @click="cancel(o)">
                取消订单
            </button>
        </li>
    </ul>
</template>
