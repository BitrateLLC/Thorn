export function formatPrice(cents: number, currency: string): string {
    if (cents <= 0) return '免费'
    const symbol = currency === 'CNY' ? '¥' : currency === 'USD' ? '$' : `${currency} `
    return `${symbol}${(cents / 100).toFixed(2)}`
}
