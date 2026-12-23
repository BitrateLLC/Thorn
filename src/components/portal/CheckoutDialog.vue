<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import type { CouponQuoteView, PaymentProviderInfo, SubPlanView, UserSubscriptionView } from '../../shared/api/models'
import { subscriptionApi } from '../../shared/api/modules/subscriptions'
import { useI18n } from '../../i18n'
import { errorText, serverText } from '../../i18n/server'
import { formatBytes } from '../../shared/utils/format'
import { formatPrice } from '../../shared/utils/price'
import PaymentIcon from '../common/PaymentIcon.vue'
import ModalShell from '../layout/ModalShell.vue'

/** 确认订单：左边是买到什么，右边选支付方式、用优惠码，底部是应付金额。真正下单由外层处理（confirm）。 */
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
    (e: 'confirm', provider: string, couponCode?: string): void
}>()

const { t, tn, locale } = useI18n()

const renewing = computed(() => props.plan !== null && props.current?.plan_id === props.plan.id)
/** 会被替换掉、还能用的套餐 */
const replaced = computed(() => (!renewing.value && props.current?.effective_active ? props.current : null))
const kindLabel = computed(() =>
    t(renewing.value ? 'portal.checkout.renew' : replaced.value ? 'portal.checkout.switch' : 'portal.checkout.new'),
)

/** 与后端开通时的算法一致：续费接在原到期日之后，其他情况从现在算起 */
function activeUntil(plan: SubPlanView): string {
    if (plan.duration_days <= 0) return t('portal.plan.forever')
    const now = Date.now()
    const old = renewing.value ? (props.current?.expires_at ?? 0) * 1000 : 0
    return new Date(Math.max(now, old) + plan.duration_days * 86_400_000).toLocaleDateString(
        locale.value === 'zh' ? 'zh-CN' : 'en-US',
        { year: 'numeric', month: locale.value === 'zh' ? 'long' : 'short', day: 'numeric' },
    )
}

const facts = computed(() => {
    const p = props.plan
    if (!p) return []
    return [
        {
            label: t('portal.checkout.traffic'),
            value: p.traffic_limit_bytes ? formatBytes(p.traffic_limit_bytes) : t('common.unlimited'),
        },
        ...(p.speed_limit_bps
            ? [
                  {
                      label: t('portal.checkout.speed'),
                      value: `${Number(((p.speed_limit_bps * 8) / 1_000_000).toFixed(2))} Mbps`,
                  },
              ]
            : []),
        { label: t('portal.checkout.routes'), value: t('portal.checkout.routeCount', { n: p.endpoint_count }) },
        {
            label: t('portal.checkout.devices'),
            value: p.device_limit ? t('portal.sub.deviceCount', { n: p.device_limit }) : t('common.unlimited'),
        },
        ...(p.duration_days > 0
            ? [{ label: t('portal.checkout.duration'), value: tn('portal.plan.days', p.duration_days) }]
            : []),
        { label: t('portal.checkout.until'), value: activeUntil(p) },
    ]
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

watch(() => props.plan?.id, clearCoupon)

function clearCoupon() {
    couponInput.value = ''
    couponError.value = ''
    quote.value = null
}

async function applyCoupon() {
    const plan = props.plan
    const code = couponInput.value.trim()
    if (!plan || !code || applying.value) return
    applying.value = true
    couponError.value = ''
    try {
        const result = await subscriptionApi.quoteCoupon(code, plan.id)
        // 等结果时弹窗可能已经关掉，或换了套餐
        if (props.plan?.id === plan.id) quote.value = result
    } catch (err) {
        if (props.plan?.id === plan.id) couponError.value = errorText(err)
    } finally {
        applying.value = false
    }
}

const total = computed(() => quote.value?.amount_cents ?? props.plan?.price_cents ?? 0)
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
    emit('confirm', provider.value, quote.value?.code)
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
                    v-if="replaced"
                    class="mt-5 rounded-lg bg-warning/10 px-3 py-2.5 text-[12.5px] leading-relaxed text-warning">
                    {{ t('portal.checkout.replaces', { name: replaced.plan_name ?? t('portal.sub.noPlan') }) }}
                </p>
            </section>

            <!-- 怎么付 -->
            <div class="flex min-w-0 flex-col gap-6 px-6 py-6">
                <fieldset v-if="total > 0" class="min-w-0">
                    <legend class="portal-label mb-2.5">{{ t('portal.plan.payment') }}</legend>
                    <p v-if="providers.length === 0" class="text-[14px] text-warning">
                        {{ t('portal.checkout.noProvider') }}
                    </p>
                    <div v-else class="flex flex-col gap-2">
                        <label
                            v-for="p in providers"
                            :key="p.code"
                            class="flex cursor-pointer items-center gap-3.5 rounded-xl border px-3.5 py-3 transition-colors has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-primary/70"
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
                            :class="couponError ? 'border-error/70' : quote && 'border-success/60'"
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
                    <p v-if="couponError" class="mt-1.5 text-[13px] text-error" role="alert">{{ couponError }}</p>
                </form>

                <dl class="mt-auto flex flex-col gap-2.5 border-t border-base-300/70 pt-5 text-[14px]">
                    <div class="flex items-baseline justify-between gap-4">
                        <dt class="text-base-content/60">{{ t('portal.checkout.price') }}</dt>
                        <dd class="num font-medium">{{ formatPrice(plan.price_cents, plan.currency) }}</dd>
                    </div>
                    <div v-if="quote" class="flex items-baseline justify-between gap-4 text-success">
                        <dt class="min-w-0 truncate">
                            {{ t('portal.checkout.discount') }}
                            <span class="num ml-1 rounded bg-success/12 px-1.5 py-0.5 text-[12px]">{{ quote.code }}</span>
                        </dt>
                        <dd class="num shrink-0 font-medium">
                            −{{ formatPrice(quote.discount_cents, plan.currency) }}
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
                <span v-if="quote" class="num text-[13.5px] text-base-content/45 line-through">
                    {{ formatPrice(plan.price_cents, plan.currency) }}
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
