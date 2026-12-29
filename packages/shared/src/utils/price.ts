import { t } from '@thorn/i18n'

/** 金额，可以是 0 或负数 */
export function formatMoney(cents: number, currency: string): string {
    const symbol = currency === 'CNY' ? '¥' : currency === 'USD' ? '$' : `${currency} `
    return `${cents < 0 ? '-' : ''}${symbol}${(Math.abs(cents) / 100).toFixed(2)}`
}

/** 价格，0 显示为免费 */
export const formatPrice = (cents: number, currency: string) =>
    cents <= 0 ? t('common.free') : formatMoney(cents, currency)
