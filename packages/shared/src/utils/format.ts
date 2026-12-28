import { ref } from 'vue'
import { locale, t } from '@thorn/i18n'

function fillCryptoRandom(buf: Uint8Array): Uint8Array {
    if (typeof crypto === 'undefined' || typeof crypto.getRandomValues !== 'function') {
        throw new Error('当前浏览器环境不支持安全随机源 (Web Crypto)，请使用 HTTPS 或现代浏览器')
    }
    crypto.getRandomValues(buf)
    return buf
}

export function randomUuid(): string {
    if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
        return crypto.randomUUID()
    }
    // RFC 4122 v4 UUID backed strictly by Web Crypto CSPRNG (never falls back to Math.random).
    const bytes = fillCryptoRandom(new Uint8Array(16))
    bytes[6] = (bytes[6] & 0x0f) | 0x40
    bytes[8] = (bytes[8] & 0x3f) | 0x80
    const hex = Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('')
    return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`
}

export function randomSecret(len = 24): string {
    const chars = 'ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789'
    const arr = fillCryptoRandom(new Uint8Array(len))
    let out = ''
    for (let i = 0; i < len; i++) {
        out += chars[arr[i] % chars.length]
    }
    return out
}

/** Generates `byteLen` cryptographically random bytes encoded as standard Base64 (for Shadowsocks 2022 PSKs). */
export function randomBase64Bytes(byteLen: number): string {
    const arr = fillCryptoRandom(new Uint8Array(byteLen))
    let bin = ''
    for (let i = 0; i < arr.length; i++) {
        bin += String.fromCharCode(arr[i])
    }
    return btoa(bin)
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

/** 当前时间，每 10 秒更新，页面上的「几分钟前」跟着走 */
const now = ref(Date.now())
window.setInterval(() => (now.value = Date.now()), 10_000)

export function formatTimeAgo(unixSecs: number | null): string {
    if (!unixSecs) return t('time.never')
    const diff = Math.max(0, Math.floor(now.value / 1000) - unixSecs)
    if (diff < 5) return t('time.now')
    if (diff < 60) return t('time.s', { n: diff })
    if (diff < 3600) return t('time.m', { n: Math.floor(diff / 60) })
    if (diff < 86400) return t('time.h', { n: Math.floor(diff / 3600) })
    return t('time.d', { n: Math.floor(diff / 86400) })
}

/** 今天 / 昨天 / 12月10日（英文 Dec 10）；跨年时带年份 */
export function formatDay(unixSecs: number): string {
    const d = new Date(unixSecs * 1000)
    const now = new Date()
    if (d.toDateString() === now.toDateString()) return t('time.today')
    const yesterday = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1)
    if (d.toDateString() === yesterday.toDateString()) return t('time.yesterday')
    return d.toLocaleDateString(locale.value === 'zh' ? 'zh-CN' : 'en-US', {
        year: d.getFullYear() === now.getFullYear() ? undefined : 'numeric',
        month: locale.value === 'zh' ? 'long' : 'short',
        day: 'numeric',
    })
}

export function formatClock(unixSecs: number): string {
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
