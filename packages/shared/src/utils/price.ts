import { t } from '@thorn/i18n'

export function formatPrice(cents: number, currency: string): string {
    if (cents <= 0) return t('common.free')
    const symbol = currency === 'CNY' ? '¥' : currency === 'USD' ? '$' : `${currency} `
    return `${symbol}${(cents / 100).toFixed(2)}`
}
