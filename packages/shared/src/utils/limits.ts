import type { UserSubscriptionView } from '@thorn/api/models'

/** 1 Mbps 等于多少字节/秒；后端存的限速单位是字节/秒 */
export const MBPS = 1_000_000 / 8

export const toMbps = (bytesPerSec: number) => Number((bytesPerSec / MBPS).toFixed(2))

/** 限制的选法：keep 不修改（批量设置用），plan 跟随套餐，none 不限，own 单独设置 */
export interface LimitChoice {
    mode: 'keep' | 'plan' | 'none' | 'own'
    value: number | ''
}

export function limitChoice(own: number | null, scale: number): LimitChoice {
    if (own === null) return { mode: 'plan', value: '' }
    if (own === 0) return { mode: 'none', value: '' }
    return { mode: 'own', value: Number((own / scale).toFixed(2)) }
}

/** 选了单独设置就要填一个大于 0 的数 */
export const limitValid = (c: LimitChoice, scale: number) => c.mode !== 'own' || Math.round(Number(c.value) * scale) > 0

/** 给接口的值；undefined 不会发送，表示不修改 */
export function limitValue(c: LimitChoice, scale: number): number | null | undefined {
    if (c.mode === 'keep') return undefined
    if (c.mode === 'plan') return null
    return c.mode === 'none' ? 0 : Math.round(Number(c.value) * scale)
}

export const ownLimits = (s: UserSubscriptionView) => ({
    speed: limitChoice(s.own_speed_limit_bps, MBPS),
    devices: limitChoice(s.own_device_limit, 1),
})
