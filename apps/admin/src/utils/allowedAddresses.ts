import type { MachineView } from '@thorn/api/models'

type Routing = NonNullable<MachineView['routing']>

/** 机器默认不让用户访问的地址里，单独放行的一个 */
export interface AllowedAddress {
    host: string
    port: number | ''
}

/** 只认「IP + 端口」的放行规则；接口写入的其他规则原样保留 */
function isAllowedAddress(rule: unknown): rule is { host: string; port: number } {
    if (typeof rule !== 'object' || rule === null) return false
    const { action, host, port, ...others } = rule as Record<string, unknown>
    return (
        String(action).toLowerCase() === 'allow' &&
        typeof host === 'string' &&
        typeof port === 'number' &&
        Object.keys(others).length === 0
    )
}

function rulesOf(routing: Routing | null): unknown[] {
    return Array.isArray(routing?.rules) ? routing.rules : []
}

export function readAllowed(routing: Routing | null): AllowedAddress[] {
    return rulesOf(routing)
        .filter(isAllowedAddress)
        .map(({ host, port }) => ({ host, port }))
}

export function withAllowed(routing: Routing | null, allowed: AllowedAddress[]): Routing {
    const others = rulesOf(routing).filter((rule) => !isAllowedAddress(rule))
    return { ...routing, rules: [...others, ...allowed.map((a) => ({ ...a, action: 'allow' }))] }
}

/** 去掉空格和 IPv6 的方括号；不是 IP 时返回 null */
export function normalizeIp(text: string): string | null {
    const ip = text.trim().replace(/^\[(.*)\]$/, '$1')
    if (/^\d+(\.\d+){3}$/.test(ip)) {
        return ip.split('.').every((part) => Number(part) <= 255 && String(Number(part)) === part) ? ip : null
    }
    return ip.includes(':') && URL.canParse(`http://[${ip}]/`) ? ip : null
}
