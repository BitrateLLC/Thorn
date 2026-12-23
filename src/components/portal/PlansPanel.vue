<script setup lang="ts">
import { ref } from 'vue'
import { useToast } from '../../composables/useToast'
import type { PaymentProviderInfo, SubPlanView, UserSubscriptionView } from '../../shared/api/models'
import { subscriptionApi } from '../../shared/api/modules/subscriptions'
import { useI18n } from '../../i18n'
import { errorText, serverText } from '../../i18n/server'
import { formatBytes } from '../../shared/utils/format'
import { formatPrice } from '../../shared/utils/price'
import CheckoutDialog from './CheckoutDialog.vue'

defineProps<{
    plans: SubPlanView[]
    providers: PaymentProviderInfo[]
    current: UserSubscriptionView | null
}>()
const emit = defineEmits<{
    /** paid 为 false 表示订单已创建，等待支付 */
    (e: 'ordered', paid: boolean): void
}>()

const { pushToast } = useToast()
const { t, tn } = useI18n()
const orderingId = ref<number | null>(null)
/** 正在确认订单的付费套餐 */
const checkoutPlan = ref<SubPlanView | null>(null)

/** 免费套餐没有可选的，直接开通；付费套餐先确认订单 */
function choose(plan: SubPlanView) {
    if (plan.price_cents <= 0) void buy(plan)
    else checkoutPlan.value = plan
}

async function buy(plan: SubPlanView, provider?: string, couponCode?: string) {
    orderingId.value = plan.id
    try {
        const order = await subscriptionApi.createMyOrder(plan.id, provider, couponCode)
        // 在线支付：直接去支付平台的付款页，付完会回到「我的订单」
        if (order.status === 'pending' && order.checkout_url) {
            pushToast('info', t('portal.pay.redirecting'))
            window.location.assign(order.checkout_url)
            return
        }
        checkoutPlan.value = null
        const paid = order.status === 'paid'
        if (paid) pushToast('success', t('portal.plan.activated', { name: plan.name }))
        else
            pushToast(
                'info',
                order.payment_instructions
                    ? serverText(order.payment_instructions)
                    : t('portal.plan.ordered', { no: order.order_no }),
            )
        emit('ordered', paid)
    } catch (err) {
        pushToast('error', errorText(err))
    } finally {
        orderingId.value = null
    }
}
</script>

<template>
    <section v-if="plans.length === 0" class="portal-card px-6 py-20 text-center">
        <h2 class="text-[18px] font-semibold">{{ t('portal.plan.empty') }}</h2>
        <p class="mt-2 text-[14.5px] text-base-content/60">{{ t('portal.plan.emptyHint') }}</p>
    </section>

    <template v-else>
        <div class="grid grid-cols-1 gap-5 sm:grid-cols-2 lg:grid-cols-3">
            <div
                v-for="plan in plans"
                :key="plan.id"
                class="flex flex-col rounded-2xl border bg-base-100 p-5 transition-all hover:-translate-y-0.5 hover:shadow-[0_18px_40px_-24px_rgba(30,64,175,0.45)]"
                :class="current?.plan_id === plan.id ? 'border-success/45' : 'border-base-300'">
                <div class="flex items-center justify-between gap-3">
                    <span class="truncate text-[16.5px] font-semibold">{{ plan.name }}</span>
                    <span
                        v-if="current?.plan_id === plan.id"
                        class="flex shrink-0 items-center gap-1.5 text-[13px] font-medium text-success">
                        <svg viewBox="0 0 24 24" class="h-5 w-5" aria-hidden="true">
                            <circle cx="12" cy="12" r="10" fill="currentColor" />
                            <path
                                d="m7.5 12.4 3.1 3.1 6-6.4"
                                fill="none"
                                stroke="#fff"
                                stroke-width="2.2"
                                stroke-linecap="round"
                                stroke-linejoin="round" />
                        </svg>
                        {{ t('portal.plan.current') }}
                    </span>
                </div>
                <p class="mt-1.5 line-clamp-2 text-[13px] leading-relaxed text-base-content/55">
                    {{ plan.description || t('portal.plan.defaultDesc') }}
                </p>

                <div class="mt-4 flex flex-wrap items-baseline gap-x-1.5 gap-y-1">
                    <span class="num text-[30px] leading-none font-semibold tracking-tight">
                        {{ formatPrice(plan.price_cents, plan.currency) }}
                    </span>
                    <span class="text-[13px] text-base-content/50">
                        /
                        {{
                            plan.duration_days === 0
                                ? t('portal.plan.forever')
                                : tn('portal.plan.days', plan.duration_days)
                        }}
                    </span>
                </div>

                <ul class="mt-4 flex flex-col gap-2 text-[13.5px] text-base-content/75">
                    <li
                        v-for="line in [
                            t('portal.plan.traffic', {
                                n: plan.traffic_limit_bytes
                                    ? formatBytes(plan.traffic_limit_bytes)
                                    : t('common.unlimited'),
                            }),
                            tn('portal.plan.routes', plan.endpoint_count),
                            plan.device_limit
                                ? tn('portal.plan.devices', plan.device_limit)
                                : t('portal.plan.anyDevices'),
                        ]"
                        :key="line"
                        class="flex items-center gap-2">
                        <svg
                            viewBox="0 0 24 24"
                            class="h-4 w-4 shrink-0 text-primary"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="2.2"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                            aria-hidden="true">
                            <path d="m5 12.5 4.5 4.5L19 7.5" />
                        </svg>
                        {{ line }}
                    </li>
                </ul>

                <button
                    type="button"
                    class="mt-5 inline-flex h-11 w-full items-center justify-center gap-1.5 rounded-xl text-[14.5px] font-medium transition-all"
                    :class="
                        current?.plan_id === plan.id
                            ? 'border border-base-300 bg-base-100 text-base-content/75 hover:border-primary/40 hover:text-primary'
                            : 'bg-primary text-primary-content hover:opacity-90'
                    "
                    :disabled="orderingId === plan.id"
                    @click="choose(plan)">
                    <span v-if="orderingId === plan.id" class="loading loading-spinner loading-xs" />
                    {{
                        t(
                            current?.plan_id === plan.id
                                ? 'portal.plan.renew'
                                : plan.price_cents <= 0
                                  ? 'portal.plan.getFree'
                                  : 'portal.plan.buy',
                        )
                    }}
                </button>
            </div>
        </div>

        <CheckoutDialog
            :plan="checkoutPlan"
            :providers="providers"
            :current="current"
            :submitting="orderingId !== null"
            @close="checkoutPlan = null"
            @confirm="(provider, coupon) => checkoutPlan && buy(checkoutPlan, provider, coupon)" />
    </template>
</template>
