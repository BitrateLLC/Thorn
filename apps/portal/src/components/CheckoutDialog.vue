<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import type { PaymentProviderInfo, SubPlanView, UserSubscriptionView } from '@thorn/api/models'
import { subscriptionApi } from '@thorn/api/subscriptions'
import { useI18n } from '@thorn/i18n'
import { formatBytes } from '@thorn/shared/utils/format'
import {
    addMonths,
    continuesPlan,
    resetText,
    termPrice,
} from '@thorn/shared/utils/plan'
import { toMbps } from '@thorn/shared/utils/limits'
import CheckoutFrame from './CheckoutFrame.vue'
import CouponField from './CouponField.vue'
import PriceLines from './PriceLines.vue'
import ProviderPicker from './ProviderPicker.vue'
import TermPicker from './TermPicker.vue'
import { useCoupon } from './useCoupon'

/** 确认订单：左边是买到什么，右边选时长、支付方式，用优惠码，底部是应付金额。真正下单由外层处理（confirm）。 */
const props = defineProps<{
    /** 要购买的付费套餐；null 表示没打开 */
    plan: SubPlanView | null
    providers: PaymentProviderInfo[]
    /** 当前的订阅，用来算到期时间、提示会替换掉什么 */
    current: UserSubscriptionView | null
    submitting: boolean
}>()
const emit = defineEmits<{
    (e: 'close'): void
    (e: 'confirm', provider: string, couponCode?: string, months?: number): void
}>()

const { t, tn, locale } = useI18n()

const renewing = computed(() => props.plan !== null && props.current?.plan_id === props.plan.id)
/** 会被替换掉、还能用的套餐 */
const replaced = computed(() => (!renewing.value && props.current?.effective_active ? props.current : null))
const kindLabel = computed(() =>
    t(renewing.value ? 'portal.checkout.renew' : replaced.value ? 'portal.checkout.switch' : 'portal.checkout.new'),
)

// ---- 购买时长（按月付费的套餐） ----
const months = ref(1)
const monthly = computed(() => props.plan?.billing.mode === 'monthly')

const price = computed(() => {
    const p = props.plan
    return p ? termPrice(p.price_cents, p.billing, months.value) : { full: 0, off: 0, saved: 0, amount: 0 }
})
// ---- 买到什么 ----
/** 续费能接上：同一个套餐，没过期 */
const continued = computed(() => props.plan !== null && continuesPlan(props.current, props.plan.id))
const remaining = computed(() => {
    const s = props.current
    return s?.traffic_limit_bytes ? Math.max(0, s.traffic_limit_bytes - s.used_up - s.used_down) : 0
})

const formatDate = (at: Date) =>
    at.toLocaleDateString(locale.value === 'zh' ? 'zh-CN' : 'en-US', {
        year: 'numeric',
        month: locale.value === 'zh' ? 'long' : 'short',
        day: 'numeric',
    })

/** 与后端开通时的算法一致：续费接在原到期日之后，其他情况从现在算起 */
function activeUntil(plan: SubPlanView): string {
    if (!monthly.value && plan.duration_days <= 0) return t('portal.plan.forever')
    const old = renewing.value ? (props.current?.expires_at ?? 0) * 1000 : 0
    const start = new Date(Math.max(Date.now(), old))
    return formatDate(
        monthly.value ? addMonths(start, months.value) : new Date(start.getTime() + plan.duration_days * 86_400_000),
    )
}

/** 不重置的套餐按月买时，几个月的流量一次给足 */
function trafficOf(plan: SubPlanView): string {
    if (!plan.traffic_limit_bytes) return t('common.unlimited')
    const times = monthly.value && plan.billing.reset.kind === 'none' ? months.value : 1
    return formatBytes(plan.traffic_limit_bytes * times)
}

const facts = computed(() => {
    const p = props.plan
    if (!p) return []
    const reset = resetText(p.billing.reset, true)
    return [
        { label: t('portal.checkout.traffic'), value: trafficOf(p) },
        ...(reset ? [{ label: t('portal.checkout.reset'), value: reset }] : []),
        ...(p.speed_limit_bps
            ? [
                  {
                      label: t('portal.checkout.speed'),
                      value: `${toMbps(p.speed_limit_bps)} Mbps`,
                  },
              ]
            : []),
        { label: t('portal.checkout.routes'), value: t('portal.checkout.routeCount', { n: p.endpoint_count }) },
        {
            label: t('portal.checkout.devices'),
            value: p.device_limit ? t('portal.sub.deviceCount', { n: p.device_limit }) : t('common.unlimited'),
        },
        ...(!monthly.value && p.duration_days > 0
            ? [{ label: t('portal.checkout.duration'), value: tn('portal.plan.days', p.duration_days) }]
            : []),
        { label: t('portal.checkout.until'), value: activeUntil(p) },
    ]
})

/** 付款前要知道的事：会替换掉什么，或者续费对流量的影响 */
const notice = computed(() => {
    const p = props.plan
    const now = props.current
    if (!p) return null
    if (replaced.value) {
        const name = replaced.value.plan_name ?? t('portal.sub.noPlan')
        return { warn: true, text: t('portal.checkout.replaces', { name }) }
    }
    if (!continued.value || !now || !p.traffic_limit_bytes) return null
    if (p.billing.reset.kind === 'none') {
        return remaining.value > 0
            ? { warn: false, text: t('portal.checkout.carries', { n: formatBytes(remaining.value) }) }
            : null
    }
    if (remaining.value > 0 || p.billing.reset_on_renew || !now.next_reset_at) return null
    return {
        warn: true,
        text: t('portal.checkout.usedUp', { date: formatDate(new Date(now.next_reset_at * 1000)) }),
    }
})

const provider = ref('')
watch(
    () => props.plan?.id,
    () => (months.value = props.plan?.billing.month_options[0] ?? 1),
    { immediate: true },
)
const coupon = useCoupon({
    item: () => props.plan?.id,
    months: () => months.value,
    quote: (code) => subscriptionApi.quoteCoupon(code, props.plan!.id, monthly.value ? months.value : undefined),
})
const { applied, applying } = coupon

const total = computed(() => applied.value?.amount_cents ?? price.value.amount)
const selected = computed(() => props.providers.find((p) => p.code === provider.value))
/** 全额优惠后不用付款，也就不用选支付方式 */
const canSubmit = computed(() => !applying.value && !props.submitting && (total.value <= 0 || Boolean(selected.value)))

const submitLabel = computed(() => {
    if (total.value <= 0) return t('portal.plan.getFree')
    if (!selected.value?.requires_redirect) return t('portal.checkout.submit')
    return t('portal.checkout.pay')
})

function submit() {
    if (!canSubmit.value) return
    if (coupon.pending()) return
    emit('confirm', provider.value, applied.value?.code, monthly.value ? months.value : undefined)
}
</script>

<template>
    <CheckoutFrame
        :open="plan !== null"
        :tag="kindLabel"
        :name="plan?.name ?? ''"
        :description="plan?.description || t('portal.plan.defaultDesc')"
        :facts="facts"
        :notice="notice"
        :total="total"
        :full="price.full"
        :currency="plan?.currency ?? ''"
        :can-submit="canSubmit"
        :submitting="submitting"
        :submit-label="submitLabel"
        @close="emit('close')"
        @submit="submit">
        <template v-if="plan">
            <TermPicker
                v-if="monthly"
                :key="plan.id"
                v-model="months"
                :billing="plan.billing"
                :price-cents="plan.price_cents"
                :currency="plan.currency" />

            <ProviderPicker v-if="total > 0" v-model="provider" :providers="providers" />

            <CouponField :coupon="coupon" :submitting="submitting" />

            <PriceLines
                :label="t('portal.checkout.price')"
                :price="price"
                :unit-cents="plan.price_cents"
                :months="monthly ? months : null"
                :currency="plan.currency"
                :coupon="applied" />
        </template>
    </CheckoutFrame>
</template>
