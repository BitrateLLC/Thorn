import { t, tn } from '@thorn/i18n'
import type { CouponView, PlanBilling, SubPlanView, TrafficReset, UserSubscriptionView } from '@thorn/api/models'
import { formatBytes } from './format'

/** 一次最多买几个月，与后端一致 */
export const MAX_MONTHS = 60

export function defaultBilling(): PlanBilling {
    return {
        mode: 'fixed',
        month_options: [],
        custom_months: false,
        discounts: [],
        reset: { kind: 'none' },
        reset_on_renew: false,
    }
}

/** 表单里的时长与折扣；zhe 是几折 */
export interface TermsForm {
    months: number[]
    customMonths: boolean
    discounts: { months: string | number; zhe: string | number }[]
}

export const blankTerms = (): TermsForm => ({ months: [1, 3, 6, 12], customMonths: true, discounts: [] })

export const termsForm = (b: PlanBilling): TermsForm => ({
    months: [...b.month_options],
    customMonths: b.custom_months,
    discounts: b.discounts.map((d) => ({ months: d.months, zhe: Number((10 - d.percent_off / 10).toFixed(1)) })),
})

export const termsBilling = (f: TermsForm) => ({
    month_options: [...f.months].sort((a, b) => a - b),
    custom_months: f.customMonths,
    discounts: f.discounts.map((d) => ({
        months: Math.round(Number(d.months)),
        percent_off: Math.round((10 - Number(d.zhe)) * 10),
    })),
})

/** 买 months 个月的价格，算法与后端一致：取已达到的最高一档折扣 */
export function termPrice(priceCents: number, billing: PlanBilling, months: number) {
    if (billing.mode !== 'monthly') return { full: priceCents, off: 0, saved: 0, amount: priceCents }
    const tier = billing.discounts
        .filter((d) => d.months <= months)
        .reduce((best, d) => (d.months > best.months ? d : best), { months: 0, percent_off: 0 })
    const full = priceCents * months
    const saved = Math.floor((full * tier.percent_off) / 100)
    return { full, off: tier.percent_off, saved, amount: full - saved }
}

/** 优惠码能减多少，算法与后端一致；和长期折扣冲突、用不了时返回 null */
export function couponOff(
    coupon: Pick<CouponView, 'kind' | 'value' | 'per_month' | 'max_months' | 'stackable'>,
    price: { off: number; amount: number },
    months: number,
): number | null {
    const covered = Math.min(coupon.max_months ?? months, months)
    const free = coupon.kind === 'percent' && coupon.value >= 100 && covered === months
    if (price.off > 0 && !coupon.stackable && !free) return null
    const base = Math.floor((price.amount * covered) / months)
    const off =
        coupon.kind === 'percent'
            ? Math.floor((base * coupon.value) / 100)
            : coupon.value * (coupon.per_month ? covered : 1)
    return Math.min(off, base)
}

/** 中文说「几折」，英文说减百分之几 */
export const discountText = (percentOff: number) =>
    t('portal.term.off', { zhe: Number((10 - percentOff / 10).toFixed(1)), off: percentOff })

const TERM_NAMES = [1, 3, 6, 12, 24]
/** 月付、季付、半年付……其他月数直接写几个月 */
export const termName = (months: number) =>
    TERM_NAMES.includes(months) ? t(`portal.term.${months}`) : tn('portal.term.months', months)

/** 订单里的套餐名，按月买的带上月数 */
export const orderTitle = (planName: string, months: number) =>
    months > 0 ? `${planName} · ${tn('portal.term.months', months)}` : planName

const ORDER_STATUS = ['paid', 'pending', 'cancelled', 'refunded']
export const orderStatusText = (status: string) =>
    ORDER_STATUS.includes(status) ? t(`portal.order.${status}`) : status

const SUB_STATUS = ['expired', 'quota_exceeded', 'suspended']
/** 订阅为什么不可用；正常时为空 */
export function subscriptionIssue(
    s: Pick<UserSubscriptionView, 'effective_active' | 'status' | 'expires_at'>,
): string {
    if (s.effective_active) return ''
    // 状态仍是 active 却不可用，说明是到期或流量用完
    if (s.status === 'active') {
        const expired = s.expires_at !== null && s.expires_at * 1000 <= Date.now()
        return t(expired ? 'portal.sub.expired' : 'portal.sub.quota_exceeded')
    }
    return SUB_STATUS.includes(s.status) ? t(`portal.sub.${s.status}`) : s.status
}

/** 价格后面的单位：月、30 天、永久 */
export function pricePeriod(plan: Pick<SubPlanView, 'billing' | 'duration_days'>): string {
    if (plan.billing.mode === 'monthly') return t('portal.term.month')
    return plan.duration_days === 0 ? t('portal.plan.forever') : tn('portal.plan.days', plan.duration_days)
}

/** 流量什么时候重置，不重置时为空；旁边已经写了「流量重置」时用 brief */
export function resetText(reset: TrafficReset, brief = false): string {
    if (reset.kind === 'none') return ''
    const key = reset.kind === 'month_day' ? 'portal.reset.monthDay' : 'portal.reset.days'
    return tn(brief ? `${key}.brief` : key, reset.value)
}

/** 套餐带多少流量；按月付费又不重置时，这是一个月的量 */
export function trafficText(plan: Pick<SubPlanView, 'billing' | 'traffic_limit_bytes'>): string {
    if (!plan.traffic_limit_bytes) return t('common.unlimited')
    const amount = formatBytes(plan.traffic_limit_bytes)
    return plan.billing.mode === 'monthly' && plan.billing.reset.kind === 'none'
        ? `${amount} / ${t('portal.term.month')}`
        : amount
}

/** 套餐卡片上的要点 */
export function planPerks(
    plan: Pick<SubPlanView, 'billing' | 'traffic_limit_bytes' | 'endpoint_count' | 'device_limit'>,
): string[] {
    const reset = resetText(plan.billing.reset)
    const discounts = plan.billing.discounts.map((d) =>
        t('portal.term.upTo', { n: d.months, off: discountText(d.percent_off) }),
    )
    return [
        t('portal.plan.traffic', { n: trafficText(plan) }) + (reset && ` · ${reset}`),
        tn('portal.plan.routes', plan.endpoint_count),
        plan.device_limit ? tn('portal.plan.devices', plan.device_limit) : t('portal.plan.anyDevices'),
        ...(discounts.length ? [discounts.join(' · ')] : []),
    ]
}

/** 再买就是续费：同一个套餐，没过期也没被暂停 */
export function continuesPlan(current: UserSubscriptionView | null, planId: number): boolean {
    return (
        current?.plan_id === planId &&
        ['active', 'quota_exceeded'].includes(current.status) &&
        (current.expires_at === null || current.expires_at * 1000 > Date.now())
    )
}

/** 已经永久有效，再买时长没有意义 */
export const ownsForever = (
    current: UserSubscriptionView | null,
    plan: Pick<SubPlanView, 'id' | 'billing' | 'duration_days'>,
) =>
    continuesPlan(current, plan.id) &&
    current?.expires_at === null &&
    (plan.billing.mode === 'monthly' || plan.duration_days > 0)

/** 按日历加几个月；月底不够天数时落在当月最后一天 */
export function addMonths(from: Date, months: number): Date {
    const d = new Date(from)
    const day = d.getDate()
    d.setDate(1)
    d.setMonth(d.getMonth() + months)
    d.setDate(Math.min(day, new Date(d.getFullYear(), d.getMonth() + 1, 0).getDate()))
    return d
}
