<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import type { CouponQuoteView, PaymentProviderInfo, SubPlanView, UserSubscriptionView } from '../../shared/api/models'
import { subscriptionApi } from '../../shared/api/modules/subscriptions'
import { useI18n } from '../../i18n'
import { errorText, serverText } from '../../i18n/server'
import { formatBytes } from '../../shared/utils/format'
import {
    MAX_MONTHS,
    addMonths,
    continuesPlan,
    discountText,
    resetText,
    termName,
    termPrice,
} from '../../shared/utils/plan'
import { toMbps } from '../../shared/utils/limits'
import { formatPrice } from '../../shared/utils/price'
import PaymentIcon from '../common/PaymentIcon.vue'
import ModalShell from '../layout/ModalShell.vue'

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
/** 选了「其他月数」 */
const custom = ref(false)
const monthly = computed(() => props.plan?.billing.mode === 'monthly')
const minMonths = computed(() => props.plan?.billing.month_options[0] ?? 1)

const price = computed(() => {
    const p = props.plan
    return p ? termPrice(p.price_cents, p.billing, months.value) : { full: 0, off: 0, saved: 0, amount: 0 }
})
const terms = computed(() => {
    const p = props.plan
    if (!p) return []
    return p.billing.month_options.map((n) => {
        const { amount, off } = termPrice(p.price_cents, p.billing, n)
        return { months: n, amount, off }
    })
})

function setMonths(value: number, isCustom: boolean) {
    custom.value = isCustom
    months.value = Math.min(MAX_MONTHS, Math.max(minMonths.value, Math.round(value) || minMonths.value))
}

function typeMonths(e: Event) {
    const input = e.target as HTMLInputElement
    setMonths(Number(input.value), true)
    // 超出范围时改回来，即使算出的月数和原来一样
    input.value = String(months.value)
}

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
    () => props.providers,
    (list) => {
        if (!list.some((p) => p.code === provider.value)) provider.value = list[0]?.code ?? ''
    },
    { immediate: true },
)

const couponInput = ref('')
const couponError = ref('')
const applying = ref(false)
const quote = ref<CouponQuoteView | null>(null)
/** 真正减了钱的优惠；优惠码不能和当前时长的长期折扣叠加时没有 */
const applied = computed(() => (quote.value?.blocked_by_term ? null : quote.value))
const couponMessage = computed(
    () => couponError.value || (quote.value?.blocked_by_term ? t('portal.coupon.noStacking') : ''),
)
/** 每次询价加一，迟到的旧结果据此丢弃 */
let quoteSeq = 0

watch(
    () => props.plan?.id,
    () => {
        clearCoupon()
        setMonths(minMonths.value, false)
    },
    { immediate: true },
)
// 换了时长，优惠要按新价格重新算
watch(months, () => {
    if (!quote.value && !applying.value) return
    quote.value = null
    void applyCoupon()
})

function clearCoupon() {
    quoteSeq++
    applying.value = false
    couponInput.value = ''
    couponError.value = ''
    quote.value = null
}

async function applyCoupon() {
    const plan = props.plan
    const code = couponInput.value.trim()
    if (!plan || !code) return
    // 等结果时可能关掉了弹窗、换了套餐或时长，只认最后一次
    const seq = ++quoteSeq
    applying.value = true
    couponError.value = ''
    try {
        const result = await subscriptionApi.quoteCoupon(code, plan.id, monthly.value ? months.value : undefined)
        if (seq === quoteSeq) quote.value = result
    } catch (err) {
        if (seq === quoteSeq) couponError.value = errorText(err)
    } finally {
        if (seq === quoteSeq) applying.value = false
    }
}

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
    // 填了优惠码却没点「应用」：先算出优惠，让用户看到新价格再付款
    if (!quote.value && couponInput.value.trim()) {
        void applyCoupon()
        return
    }
    emit('confirm', provider.value, applied.value?.code, monthly.value ? months.value : undefined)
}

function close() {
    if (!props.submitting) emit('close')
}
</script>

<template>
    <ModalShell
        :open="plan !== null"
        :title="t('portal.checkout.title')"
        width="max-w-3xl"
        body-class=""
        @close="close">
        <div v-if="plan" class="grid grid-cols-1 md:grid-cols-[18rem_minmax(0,1fr)]">
            <!-- 买到什么 -->
            <section class="border-b border-base-300/70 bg-base-200/60 px-6 py-6 md:border-r md:border-b-0">
                <span class="rounded-full bg-primary/12 px-2.5 py-1 text-[12px] leading-none font-medium text-primary">
                    {{ kindLabel }}
                </span>
                <h3 class="mt-3.5 text-[22px] leading-tight font-semibold tracking-tight break-words">{{ plan.name }}</h3>
                <p class="mt-1.5 line-clamp-3 text-[13px] leading-relaxed text-base-content/55">
                    {{ plan.description || t('portal.plan.defaultDesc') }}
                </p>
                <dl class="mt-5 flex flex-col gap-3 border-t border-base-300/70 pt-5 text-[13.5px]">
                    <div v-for="f in facts" :key="f.label" class="flex items-baseline justify-between gap-4">
                        <dt class="text-base-content/55">{{ f.label }}</dt>
                        <dd class="num text-right font-medium">{{ f.value }}</dd>
                    </div>
                </dl>
                <p
                    v-if="notice"
                    class="mt-5 rounded-lg px-3 py-2.5 text-[12.5px] leading-relaxed"
                    :class="notice.warn ? 'bg-warning/10 text-warning' : 'bg-success/10 text-success'">
                    {{ notice.text }}
                </p>
            </section>

            <!-- 怎么付 -->
            <div class="flex min-w-0 flex-col gap-6 px-6 py-6">
                <fieldset v-if="monthly" class="min-w-0">
                    <legend class="portal-label mb-2.5">{{ t('portal.checkout.term') }}</legend>
                    <div class="grid grid-cols-2 gap-2 sm:grid-cols-3">
                        <label
                            v-for="o in terms"
                            :key="o.months"
                            class="relative cursor-pointer rounded-xl border px-3.5 py-2.5 transition-colors has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-primary/70"
                            :class="
                                !custom && months === o.months
                                    ? 'border-primary bg-primary/[0.07]'
                                    : 'border-base-300 hover:border-base-content/25'
                            ">
                            <input
                                type="radio"
                                name="checkout-term"
                                class="sr-only"
                                :checked="!custom && months === o.months"
                                @change="setMonths(o.months, false)" />
                            <span class="flex items-center justify-between gap-2">
                                <span class="truncate text-[14px] font-medium">{{ termName(o.months) }}</span>
                                <span
                                    v-if="o.off"
                                    class="num shrink-0 rounded bg-success/12 px-1.5 py-0.5 text-[11.5px] leading-tight font-medium text-success">
                                    {{ discountText(o.off) }}
                                </span>
                            </span>
                            <span class="num mt-0.5 block text-[13px] text-base-content/60">
                                {{ formatPrice(o.amount, plan.currency) }}
                            </span>
                        </label>
                        <div
                            v-if="plan.billing.custom_months"
                            class="rounded-xl border px-3.5 py-2.5 transition-colors"
                            :class="custom ? 'border-primary bg-primary/[0.07]' : 'border-base-300'">
                            <label for="checkout-months" class="block truncate text-[14px] font-medium">
                                {{ t('portal.checkout.custom') }}
                            </label>
                            <div class="mt-0.5 -ml-1 flex items-center text-base-content/70">
                                <button
                                    type="button"
                                    class="flex h-5 w-5 shrink-0 items-center justify-center rounded hover:bg-base-content/10 disabled:opacity-35"
                                    :disabled="months <= minMonths"
                                    :aria-label="t('portal.checkout.less')"
                                    @click="setMonths(months - 1, true)">
                                    −
                                </button>
                                <input
                                    id="checkout-months"
                                    type="number"
                                    inputmode="numeric"
                                    :min="minMonths"
                                    :max="MAX_MONTHS"
                                    :value="months"
                                    class="num h-5 w-7 [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none rounded bg-transparent text-center text-[13px] outline-none focus:bg-base-content/[0.07]"
                                    @change="typeMonths" />
                                <button
                                    type="button"
                                    class="flex h-5 w-5 shrink-0 items-center justify-center rounded hover:bg-base-content/10 disabled:opacity-35"
                                    :disabled="months >= MAX_MONTHS"
                                    :aria-label="t('portal.checkout.more')"
                                    @click="setMonths(months + 1, true)">
                                    +
                                </button>
                                <span class="ml-1 text-[13px] whitespace-nowrap">{{ t('portal.checkout.unit') }}</span>
                            </div>
                        </div>
                    </div>
                </fieldset>

                <fieldset v-if="total > 0" class="min-w-0">
                    <legend class="portal-label mb-2.5">{{ t('portal.plan.payment') }}</legend>
                    <p v-if="providers.length === 0" class="text-[14px] text-warning">
                        {{ t('portal.checkout.noProvider') }}
                    </p>
                    <div v-else class="flex flex-col gap-2">
                        <label
                            v-for="p in providers"
                            :key="p.code"
                            class="relative flex cursor-pointer items-center gap-3.5 rounded-xl border px-3.5 py-3 transition-colors has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-primary/70"
                            :class="
                                provider === p.code
                                    ? 'border-primary bg-primary/[0.07]'
                                    : 'border-base-300 hover:border-base-content/25'
                            ">
                            <input
                                v-model="provider"
                                type="radio"
                                name="checkout-provider"
                                class="sr-only"
                                :value="p.code"
                                :data-autofocus="provider === p.code ? '' : undefined" />
                            <span
                                class="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg transition-colors"
                                :class="
                                    provider === p.code
                                        ? 'bg-primary text-primary-content'
                                        : 'bg-base-content/[0.06] text-base-content/70'
                                ">
                                <PaymentIcon :kind="p.kind" />
                            </span>
                            <span class="min-w-0 flex-1">
                                <span class="block truncate text-[14.5px] font-medium">{{ serverText(p.name) }}</span>
                                <span class="mt-0.5 block truncate text-[12.5px] text-base-content/55">
                                    {{
                                        p.description
                                            ? serverText(p.description)
                                            : t(p.requires_redirect ? 'portal.checkout.auto' : 'portal.checkout.manual')
                                    }}
                                </span>
                            </span>
                            <svg
                                viewBox="0 0 24 24"
                                class="h-5 w-5 shrink-0 text-primary"
                                :class="provider !== p.code && 'invisible'"
                                aria-hidden="true">
                                <circle cx="12" cy="12" r="10" fill="currentColor" />
                                <path
                                    d="m7.5 12.4 3.1 3.1 6-6.4"
                                    fill="none"
                                    stroke="var(--color-primary-content)"
                                    stroke-width="2.2"
                                    stroke-linecap="round"
                                    stroke-linejoin="round" />
                            </svg>
                        </label>
                    </div>
                </fieldset>

                <form @submit.prevent="applyCoupon">
                    <label class="portal-label mb-2.5 block" for="checkout-coupon">{{ t('portal.coupon.label') }}</label>
                    <div class="flex gap-2">
                        <input
                            id="checkout-coupon"
                            v-model="couponInput"
                            type="text"
                            maxlength="32"
                            autocomplete="off"
                            class="input auth-input num !h-10 min-w-0 flex-1 uppercase placeholder:normal-case"
                            :class="couponMessage ? 'border-error/70' : applied && 'border-success/60'"
                            :placeholder="t('portal.coupon.placeholder')"
                            :readonly="quote !== null"
                            @input="couponError = ''" />
                        <button
                            v-if="quote"
                            type="button"
                            class="portal-btn-outline h-10 min-w-20"
                            :disabled="submitting"
                            @click="clearCoupon">
                            {{ t('portal.coupon.clear') }}
                        </button>
                        <button
                            v-else
                            type="submit"
                            class="portal-btn-outline h-10 min-w-20 disabled:opacity-45"
                            :disabled="applying || !couponInput.trim()">
                            <span v-if="applying" class="loading loading-spinner loading-xs" />
                            <template v-else>{{ t('portal.coupon.apply') }}</template>
                        </button>
                    </div>
                    <p v-if="couponMessage" class="mt-1.5 text-[13px] text-error" role="alert">{{ couponMessage }}</p>
                </form>

                <dl class="mt-auto flex flex-col gap-2.5 border-t border-base-300/70 pt-5 text-[14px]">
                    <div class="flex items-baseline justify-between gap-4">
                        <dt class="text-base-content/60">
                            {{ t('portal.checkout.price') }}
                            <span v-if="monthly" class="num ml-1 text-[13px] text-base-content/45">
                                {{ formatPrice(plan.price_cents, plan.currency) }} × {{ months }}
                            </span>
                        </dt>
                        <dd class="num font-medium">{{ formatPrice(price.full, plan.currency) }}</dd>
                    </div>
                    <div v-if="price.saved > 0" class="flex items-baseline justify-between gap-4 text-success">
                        <dt>
                            {{
                                t('portal.checkout.termOff', {
                                    term: tn('portal.term.months', months),
                                    off: discountText(price.off),
                                })
                            }}
                        </dt>
                        <dd class="num shrink-0 font-medium">−{{ formatPrice(price.saved, plan.currency) }}</dd>
                    </div>
                    <div v-if="applied" class="flex items-baseline justify-between gap-4 text-success">
                        <dt class="min-w-0 truncate">
                            {{ t('portal.checkout.discount') }}
                            <span class="num ml-1 rounded bg-success/12 px-1.5 py-0.5 text-[12px]">{{ applied.code }}</span>
                            <span v-if="applied.only_months" class="ml-1.5 text-[13px]">
                                {{ tn('portal.checkout.onlyMonths', applied.only_months) }}
                            </span>
                        </dt>
                        <dd class="num shrink-0 font-medium">
                            −{{ formatPrice(applied.discount_cents, plan.currency) }}
                        </dd>
                    </div>
                </dl>
            </div>
        </div>

        <template v-if="plan" #footer>
            <div class="mr-auto flex min-w-0 flex-wrap items-baseline gap-x-2.5 py-1 pl-2" aria-live="polite">
                <span class="text-[13.5px] text-base-content/60">{{ t('portal.checkout.total') }}</span>
                <span class="num text-[24px] leading-tight font-semibold tracking-tight">
                    {{ formatPrice(total, plan.currency) }}
                </span>
                <span v-if="total < price.full" class="num text-[13.5px] text-base-content/45 line-through">
                    {{ formatPrice(price.full, plan.currency) }}
                </span>
            </div>
            <button
                type="button"
                class="portal-btn-primary mr-2 shrink-0 !shadow-none sm:min-w-40"
                :disabled="!canSubmit"
                @click="submit">
                <span v-if="submitting" class="loading loading-spinner loading-xs" />
                {{ submitLabel }}
            </button>
        </template>
    </ModalShell>
</template>
