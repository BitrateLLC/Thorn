import { computed, ref } from 'vue'
import { useI18n } from '@thorn/i18n'
import { serverText } from '@thorn/i18n/server'
import { myBalanceApi } from '@thorn/api/balance'
import type { BalanceView, PaymentProviderInfo } from '@thorn/api/models'
import { useToast } from '@thorn/ui/useToast'
import { formatMoney } from '@thorn/shared/utils/price'

/** 用户的余额；付款后重新读 */
export const balance = ref<BalanceView>({ balances: [], currencies: [], entries: [] })
export async function loadBalance() {
    balance.value = await myBalanceApi.get()
}

const BALANCE = 'balance'

/** 付款方式：在线支付渠道，加上这种货币的余额 */
export function usePayment(options: {
    providers: () => PaymentProviderInfo[]
    currency: () => string | undefined
    total: () => number
}) {
    const { t } = useI18n()
    const { pushToast } = useToast()
    const provider = ref('')

    const choices = computed<PaymentProviderInfo[]>(() => {
        const currency = options.currency()
        const cents = balance.value.balances.find((b) => b.currency === currency)?.cents ?? 0
        if (!currency || cents <= 0) return options.providers()
        const enough = cents >= options.total()
        const own = {
            code: BALANCE,
            kind: BALANCE,
            name: t('portal.balance.pay'),
            description: t(enough ? 'portal.balance.available' : 'portal.balance.short', {
                amount: formatMoney(cents, currency),
            }),
            enabled: enough,
            requires_redirect: false,
        }
        return enough ? [own, ...options.providers()] : [...options.providers(), own]
    })
    const selected = computed(() => choices.value.find((p) => p.code === provider.value && p.enabled))
    const submitLabel = computed(() => {
        if (options.total() <= 0) return t('portal.plan.getFree')
        const now = selected.value?.requires_redirect || provider.value === BALANCE
        return t(now ? 'portal.checkout.pay' : 'portal.checkout.submit')
    })

    /** 下单之后：在线支付时去付款页并返回 true，否则提示结果 */
    function settle(
        order: { status: string; checkout_url: string | null; payment_instructions: string | null },
        texts: { paid: string; ordered: string },
    ): boolean {
        if (order.status === 'pending' && order.checkout_url) {
            pushToast('info', t('portal.pay.redirecting'))
            window.location.assign(order.checkout_url)
            return true
        }
        if (order.status === 'paid') pushToast('success', texts.paid)
        else pushToast('info', order.payment_instructions ? serverText(order.payment_instructions) : texts.ordered)
        return false
    }

    return { provider, choices, selected, submitLabel, settle }
}
