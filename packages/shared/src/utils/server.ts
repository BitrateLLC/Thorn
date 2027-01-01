import { t } from '@thorn/i18n'
import type { IdcInstanceDisk, IdcInstanceView, IdcOptions, IdcSize } from '@thorn/api/models'

export type Tone = 'success' | 'warning' | 'error' | 'muted'

export const TONE_CLASS: Record<Tone, string> = {
    success: 'bg-success/10 text-success',
    warning: 'bg-warning/10 text-warning',
    error: 'bg-error/10 text-error',
    muted: 'bg-base-content/[0.07] text-base-content/60',
}

export const memoryText = (mb: number) => (mb % 512 === 0 ? `${mb / 1024} GB` : `${mb} MB`)
export const diskText = (gb: number) => (gb >= 1024 && gb % 1024 === 0 ? `${gb / 1024} TB` : `${gb} GB`)

/** 2 核 · 4 GB · 40 GB */
export const sizeText = (s: IdcSize) =>
    [t('server.cores', { n: s.cores }), memoryText(s.memory_mb), diskText(s.disk_gb)].join(' · ')

/** 正在执行的操作，例如「正在重启」「正在备份 40%」；没有时为空 */
export function busyText(i: Pick<IdcInstanceView, 'job'>): string {
    if (i.job?.state !== 'open') return ''
    const text = t(`server.busy.${i.job.kind}`)
    return i.job.percent === null ? text : `${text} ${i.job.percent}%`
}

/** 云主机现在怎么样；正在执行操作时显示操作 */
export function stateOf(i: IdcInstanceView): { label: string; tone: Tone } {
    const busy = busyText(i)
    if (busy) return { label: busy, tone: 'warning' }
    switch (i.status) {
        case 'waiting':
        case 'creating':
            return { label: t('server.state.waiting'), tone: 'warning' }
        case 'failed':
            return { label: t('server.state.failed'), tone: 'error' }
        case 'deleting':
            return { label: t('server.state.deleting'), tone: 'warning' }
    }
    if (i.rescue) return { label: t('server.state.rescue'), tone: 'warning' }
    if (i.suspended) {
        const expired = i.expires_at !== null && i.expires_at * 1000 <= Date.now()
        return { label: t(expired ? 'server.state.expired' : 'server.state.held'), tone: 'error' }
    }
    return i.running
        ? { label: t('server.state.running'), tone: 'success' }
        : { label: t('server.state.stopped'), tone: 'muted' }
}

/** 能不能操作：已开通、没停用、手上没有别的操作 */
export const canAct = (i: IdcInstanceView) => i.status === 'active' && !i.suspended && i.job?.state !== 'open'

export const jobText = (kind: string) => t(`server.job.${kind}`)

export const optionsOf = (i: IdcInstanceView): IdcOptions => ({ auto_renew: i.auto_renew, backup_days: i.backup_days })

/** 数据盘正在变成什么样；已经就绪时为空 */
export function diskState(d: IdcInstanceDisk): string {
    if (d.deleting) return t('server.disk.deleting')
    if (d.lost) return t('server.disk.lost')
    if (d.applied_gb === 0) return t('server.disk.adding')
    return d.applied_gb < d.gb ? t('server.disk.growing') : ''
}

/** 本月能用多少流量，算上另买的；null 为不限 */
export const trafficLimit = (i: IdcInstanceView) => (i.traffic_gb === null ? null : i.traffic_gb + i.bonus_gb)

/** 从外面怎么连：有自己的 IP 时是 IP，共享公网 IP 时带端口 */
export function accessText(i: IdcInstanceView): string[] {
    return i.addresses.map((a) => (a.nat ? `${a.nat.ip}:${a.nat.first + (i.windows ? 1 : 0)}` : a.address))
}

/** 只取配置的部分 */
export const sizeOf = (s: IdcSize): IdcSize => ({
    cores: s.cores,
    memory_mb: s.memory_mb,
    disk_gb: s.disk_gb,
    rate_mbps: s.rate_mbps,
    traffic_gb: s.traffic_gb,
    snapshot_limit: s.snapshot_limit,
    cpu_percent: s.cpu_percent,
    disk_iops: s.disk_iops,
    disk_mbps: s.disk_mbps,
    backup_limit: s.backup_limit,
})
