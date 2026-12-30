import { computed, ref, watch } from 'vue'
import type { GiftChoice, GiftQuoteView, GiftShop } from '@thorn/api/models'
import { t } from '@thorn/i18n'
import { errorText } from '@thorn/i18n/server'
import { gifts } from '../gifts'

/**
 * 确认订单时的打折卡：输入卡密或选账户里的，换了时长按新价格重新算。
 * item 是正在买的东西的编号，换了就清空。
 */
export function useDiscount(options: {
    item: () => string | number | undefined
    /** 在哪买的、是哪个套餐或产品，用来挑出账户里能用的卡；续费云主机时不知道是哪个产品 */
    shop: GiftShop
    offer: () => number | undefined
    months: () => number
    quote: (card: GiftChoice) => Promise<GiftQuoteView>
}) {
    const input = ref('')
    const cardId = ref<number>()
    const error = ref('')
    const applying = ref(false)
    const quote = ref<GiftQuoteView | null>(null)
    /** 真正减了钱的优惠；不能和当前时长的长期折扣叠加时没有 */
    const applied = computed(() => (quote.value?.blocked_by_term ? null : quote.value))
    const message = computed(() => error.value || (quote.value?.blocked_by_term ? t('portal.discount.noStacking') : ''))
    const held = computed(() =>
        gifts.value.held.filter(({ effect }) => {
            const only = options.shop === 'plans' ? effect.plan_ids : effect.product_ids
            const offer = options.offer()
            return effect.scope === options.shop && (!only.length || offer === undefined || only.includes(offer))
        }),
    )
    /** 选了账户里的卡就用它，否则用输入的卡密 */
    const chosen = computed<GiftChoice | null>(() => {
        if (cardId.value !== undefined) return { card_id: cardId.value }
        const code = input.value.trim()
        return code ? { coupon_code: code } : null
    })
    /** 下单时带上的卡 */
    const choice = computed(() => (applied.value ? (chosen.value ?? undefined) : undefined))
    /** 每次询价加一，迟到的旧结果据此丢弃 */
    let seq = 0

    function clear() {
        seq++
        applying.value = false
        input.value = ''
        cardId.value = undefined
        error.value = ''
        quote.value = null
    }

    async function apply() {
        const card = chosen.value
        if (options.item() === undefined || !card) return
        // 等结果时可能关掉了弹窗、换了东西或时长，只认最后一次
        const mine = ++seq
        applying.value = true
        error.value = ''
        try {
            const result = await options.quote(card)
            if (mine === seq) quote.value = result
        } catch (err) {
            if (mine === seq) error.value = errorText(err)
        } finally {
            if (mine === seq) applying.value = false
        }
    }

    /** 再点一次已选的卡就不用它 */
    function pick(id: number) {
        const same = cardId.value === id
        clear()
        if (same) return
        cardId.value = id
        void apply()
    }

    watch(options.item, clear)
    watch(options.months, () => {
        if (!quote.value && !applying.value) return
        quote.value = null
        void apply()
    })

    /** 填了卡密却没点「应用」：先算出优惠，让用户看到新价格再付款 */
    function pending(): boolean {
        if (quote.value || !input.value.trim()) return false
        void apply()
        return true
    }

    return { input, cardId, held, error, applying, quote, applied, choice, message, apply, clear, pick, pending }
}

export type DiscountCard = ReturnType<typeof useDiscount>
