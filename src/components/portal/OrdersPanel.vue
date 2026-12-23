<script setup lang="ts">
import { useConfirm } from '../../composables/useConfirm'
import { useToast } from '../../composables/useToast'
import type { SubOrderView } from '../../shared/api/models'
import { subscriptionApi } from '../../shared/api/modules/subscriptions'
import { useI18n } from '../../i18n'
import { errorText, serverText } from '../../i18n/server'
import { formatClock, formatDay } from '../../shared/utils/format'
import { orderTitle } from '../../shared/utils/plan'
import { formatPrice } from '../../shared/utils/price'

defineProps<{ orders: SubOrderView[] }>()
const emit = defineEmits<{
    (e: 'browsePlans'): void
    (e: 'changed'): void
}>()

const { pushToast } = useToast()
const { confirm } = useConfirm()
const { t } = useI18n()

const STATUS_TONE: Record<string, string> = {
    paid: 'bg-success/10 text-success',
    pending: 'bg-warning/10 text-warning',
    cancelled: 'bg-base-200 text-base-content/60',
    refunded: 'bg-base-200 text-base-content/60',
}
const statusOf = (s: string) => ({
    label: s in STATUS_TONE ? t(`portal.order.${s}`) : s,
    tone: STATUS_TONE[s] ?? 'bg-base-200 text-base-content/60',
})

async function cancel(order: SubOrderView) {
    const ok = await confirm({
        title: t('portal.order.cancelConfirm'),
        details: [
            { label: t('portal.order.no'), value: order.order_no },
            { label: t('portal.order.plan'), value: orderTitle(order.plan_name, order.months) },
            { label: t('portal.order.amount'), value: formatPrice(order.amount_cents, order.currency) },
        ],
        action: t('portal.order.cancel'),
        cancel: t('common.back'),
        danger: true,
    })
    if (!ok) return
    try {
        await subscriptionApi.cancelMyOrder(order.order_no)
        pushToast('info', t('portal.order.cancelDone', { no: order.order_no }))
        emit('changed')
    } catch (err) {
        pushToast('error', errorText(err))
    }
}
</script>

<template>
    <section v-if="orders.length === 0" class="portal-card px-6 py-20 text-center">
        <h2 class="text-[18px] font-semibold">{{ t('portal.order.empty') }}</h2>
        <p class="mt-2 text-[14.5px] text-base-content/60">{{ t('portal.order.emptyHint') }}</p>
        <button type="button" class="portal-btn-primary mt-6" @click="emit('browsePlans')">
            {{ t('portal.title.plans') }}
        </button>
    </section>

    <ul v-else class="portal-card divide-y divide-base-300/60">
        <li v-for="o in orders" :key="o.id" class="flex flex-wrap items-center gap-x-5 gap-y-2 px-6 py-4.5">
            <div class="min-w-0 flex-1 basis-60">
                <div class="flex items-center gap-2.5">
                    <span class="truncate text-[15px] font-medium">{{ orderTitle(o.plan_name, o.months) }}</span>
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
                    {{ serverText(o.payment_instructions) }}
                </p>
            </div>
            <div class="flex flex-col items-end">
                <span class="num text-[16px] font-semibold">{{ formatPrice(o.amount_cents, o.currency) }}</span>
                <span v-if="o.discount_cents > 0" class="num text-[12px] text-success">
                    {{
                        t('portal.order.discount', {
                            code: o.coupon_code ?? '',
                            amount: formatPrice(o.discount_cents, o.currency),
                        })
                    }}
                </span>
            </div>
            <a v-if="o.status === 'pending' && o.checkout_url" :href="o.checkout_url" class="portal-btn-outline">
                {{ t('portal.pay.go') }}
            </a>
            <button
                v-if="o.status === 'pending'"
                type="button"
                class="portal-btn-ghost !text-error hover:!bg-error/10"
                @click="cancel(o)">
                {{ t('portal.order.cancel') }}
            </button>
        </li>
    </ul>
</template>
