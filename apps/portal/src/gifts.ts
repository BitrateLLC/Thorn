import { ref } from 'vue'
import { t, tn } from '@thorn/i18n'
import { myGiftApi } from '@thorn/api/gifts'
import type { GiftDiscount, GiftEffect, MyGiftsView } from '@thorn/api/models'
import { discountText } from '@thorn/shared/utils/plan'
import { formatMoney } from '@thorn/shared/utils/price'

/** 账户里的打折卡和兑换记录；兑换、下单后重新读 */
export const gifts = ref<MyGiftsView>({ held: [], redemptions: [] })
export async function loadGifts() {
    gifts.value = await myGiftApi.mine()
}

/** 打折卡减多少；减免金额不带货币，按 currency 显示 */
export function discountName(d: GiftDiscount, currency: string): string {
    const off =
        d.unit === 'percent'
            ? d.value >= 100
                ? t('common.free')
                : discountText(d.value)
            : t(d.per_month ? 'portal.gift.offMonth' : 'portal.gift.offOrder', { amount: formatMoney(d.value, currency) })
    return d.max_months ? `${off} · ${tn('portal.checkout.onlyMonths', d.max_months)}` : off
}

export function giftTitle(e: GiftEffect): string {
    if (e.kind === 'traffic_reset') return t(`portal.gift.reset.${e.scope}`)
    return t(`portal.gift.kind.${e.kind}`)
}

/** 这张卡值多少；流量重置卡没有 */
export function giftValue(e: GiftEffect, currency: string): string {
    if (e.kind === 'balance') return formatMoney(e.cents, e.currency)
    return e.kind === 'discount' ? discountName(e, currency) : ''
}
