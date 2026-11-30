export function randomUuid(): string {
    if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
        return crypto.randomUUID()
    }
    return 'xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx'.replace(/[xy]/g, (c) => {
        const r = (Math.random() * 16) | 0
        const v = c === 'x' ? r : (r & 0x3) | 0x8
        return v.toString(16)
    })
}

export function randomSecret(len = 24): string {
    const chars = 'ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789'
    const arr = new Uint8Array(len)
    if (typeof crypto !== 'undefined' && crypto.getRandomValues) {
        crypto.getRandomValues(arr)
    } else {
        for (let i = 0; i < len; i++) arr[i] = Math.floor(Math.random() * 256)
    }
    let out = ''
    for (let i = 0; i < len; i++) {
        out += chars[arr[i] % chars.length]
    }
    return out
}

export function formatBytes(bytes: number): string {
    if (!Number.isFinite(bytes) || bytes <= 0) return '0 B'
    const units = ['B', 'KB', 'MB', 'GB', 'TB']
    const i = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1)
    const val = bytes / Math.pow(1024, i)
    return `${val >= 100 || i === 0 ? val.toFixed(0) : val.toFixed(2)} ${units[i]}`
}

export function formatRate(bytesPerSec: number): string {
    if (!Number.isFinite(bytesPerSec) || bytesPerSec <= 0) return '0 B/s'
    return `${formatBytes(bytesPerSec)}/s`
}

export function formatTimeAgo(unixSecs: number | null): string {
    if (!unixSecs) return '从未连接'
    const diff = Math.max(0, Math.floor(Date.now() / 1000) - unixSecs)
    if (diff < 5) return '刚刚'
    if (diff < 60) return `${diff}s 前`
    if (diff < 3600) return `${Math.floor(diff / 60)}m 前`
    if (diff < 86400) return `${Math.floor(diff / 3600)}h 前`
    return `${Math.floor(diff / 86400)}d 前`
}

export function formatTimestamp(unixSecs: number): string {
    return new Date(unixSecs * 1000).toLocaleTimeString('zh-CN', { hour12: false })
}

export function formatUptime(secs: number | null): string {
    if (secs === null || secs === undefined) return '-'
    const d = Math.floor(secs / 86400)
    const h = Math.floor((secs % 86400) / 3600)
    const m = Math.floor((secs % 3600) / 60)
    if (d > 0) return `${d}d ${h}h`
    if (h > 0) return `${h}h ${m}m`
    return `${m}m ${secs % 60}s`
}
