import type { GiftDiscount, GiftEffect, GiftView } from '@thorn/api/models'
import { formatMoney } from '@thorn/shared/utils/price'

/** 礼品卡种类，顺序即新建时的顺序 */
export const KINDS = [
    { value: 'discount', label: '打折卡' },
    { value: 'balance', label: '余额卡' },
    { value: 'traffic_reset', label: '流量重置卡' },
] as const
export type GiftKind = GiftEffect['kind']

export const kindName = (kind: GiftKind) => KINDS.find((k) => k.value === kind)?.label ?? kind

/** 打折卡沿用原来优惠码的权限，能直接到账的卡是另一组 */
export const giftPermission = (kind: GiftKind, action: 'create' | 'update' | 'delete') =>
    `${kind === 'discount' ? 'coupons' : 'gifts'}:${action}`

function discountText(d: GiftDiscount): string {
    if (d.unit === 'percent') {
        if (d.value >= 100) return d.max_months ? `免费 ${d.max_months} 个月` : '免费'
        return `${Number((10 - d.value / 10).toFixed(1))} 折`
    }
    return `${d.per_month ? '每月' : '整单'}减 ¥${(d.value / 100).toFixed(2)}`
}

/** 这张卡值多少 */
export function valueText(e: GiftEffect): string {
    if (e.kind === 'discount') return discountText(e)
    if (e.kind === 'balance') return formatMoney(e.cents, e.currency)
    return e.scope === 'plans' ? '重置套餐流量' : '重置云主机流量'
}

/** 怎么称呼一批卡：备注名、通用码，都没有就用种类和面值 */
export const giftName = (g: GiftView) => g.name || g.code || `${kindName(g.effect.kind)} ${valueText(g.effect)}`

/** 状态：停用 / 未开始 / 已过期 / 已用完 / 生效中 */
export function giftState(g: GiftView): { label: string; tone: string } {
    const now = Date.now() / 1000
    const quiet = 'bg-base-content/[0.07] text-base-content/55'
    if (!g.enabled) return { label: '已停用', tone: quiet }
    if (g.starts_at && now < g.starts_at) return { label: '未开始', tone: 'bg-info/10 text-info' }
    if (g.expires_at && now >= g.expires_at) return { label: '已过期', tone: quiet }
    const most = g.code === null ? g.issued : g.max_uses
    if (most !== null && g.used >= most) return { label: '已用完', tone: 'bg-warning/10 text-warning' }
    return { label: '生效中', tone: 'bg-success/10 text-success' }
}

export const timeText = (ts: number | null) =>
    ts ? new Date(ts * 1000).toLocaleString('zh-CN', { dateStyle: 'short', timeStyle: 'short' }) : ''
