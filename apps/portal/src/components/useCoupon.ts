import { computed, ref, watch } from 'vue'
import type { CouponQuoteView } from '@thorn/api/models'
import { t } from '@thorn/i18n'
import { errorText } from '@thorn/i18n/server'

/**
 * 确认订单时的优惠码：输入、询价，换了时长按新价格重新算。
 * item 是正在买的东西的编号，换了就清空。
 */
export function useCoupon(options: {
    item: () => string | number | undefined
    months: () => number
    quote: (code: string) => Promise<CouponQuoteView>
}) {
    const input = ref('')
    const error = ref('')
    const applying = ref(false)
    const quote = ref<CouponQuoteView | null>(null)
    /** 真正减了钱的优惠；优惠码不能和当前时长的长期折扣叠加时没有 */
    const applied = computed(() => (quote.value?.blocked_by_term ? null : quote.value))
    const message = computed(() => error.value || (quote.value?.blocked_by_term ? t('portal.coupon.noStacking') : ''))
    /** 每次询价加一，迟到的旧结果据此丢弃 */
    let seq = 0

    function clear() {
        seq++
        applying.value = false
        input.value = ''
        error.value = ''
        quote.value = null
    }

    async function apply() {
        const code = input.value.trim()
        if (options.item() === undefined || !code) return
        // 等结果时可能关掉了弹窗、换了东西或时长，只认最后一次
        const mine = ++seq
        applying.value = true
        error.value = ''
        try {
            const result = await options.quote(code)
            if (mine === seq) quote.value = result
        } catch (err) {
            if (mine === seq) error.value = errorText(err)
        } finally {
            if (mine === seq) applying.value = false
        }
    }

    watch(options.item, clear)
    watch(options.months, () => {
        if (!quote.value && !applying.value) return
        quote.value = null
        void apply()
    })

    /** 填了优惠码却没点「应用」：先算出优惠，让用户看到新价格再付款 */
    function pending(): boolean {
        if (quote.value || !input.value.trim()) return false
        void apply()
        return true
    }

    return { input, error, applying, quote, applied, message, apply, clear, pending }
}

export type Coupon = ReturnType<typeof useCoupon>
