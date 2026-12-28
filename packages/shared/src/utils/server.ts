import { t } from '@thorn/i18n'
import type { IdcInstanceView, IdcSize } from '@thorn/api/models'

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

/** 正在执行的操作，例如「正在重启」；没有时为空 */
export function busyText(i: Pick<IdcInstanceView, 'job'>): string {
    return i.job?.state === 'open' ? t(`server.busy.${i.job.kind}`) : ''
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
