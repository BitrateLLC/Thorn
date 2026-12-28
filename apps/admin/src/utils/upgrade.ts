import type { MachineUpgrade, MachineView, UpgradeReason } from '@thorn/api/models'

export interface UpgradeStatus {
    text: string
    tone: string
    /** 机器或 Agent 返回的错误原文 */
    error?: string
}

const REASON_TEXT: Record<UpgradeReason, string> = {
    offline: '离线，未升级',
    unsupported: '需手动升级',
    current: '已是最新',
    stopped: '前面有机器失败，未升级',
    no_answer: '升级失败：Agent 没有响应',
    timeout: '升级失败：等待结果超时',
    host: '升级失败',
}

export function isUpgrading(u: MachineUpgrade | null | undefined): boolean {
    return u?.job?.state === 'queued' || u?.job?.state === 'running'
}

/** 现在能不能从面板升级这台机器 */
export function canUpgrade(m: MachineView, u: MachineUpgrade | null | undefined): boolean {
    return !!u && m.online && u.supported && u.outdated && !isUpgrading(u)
}

export function upgradeStatus(m: MachineView, u: MachineUpgrade | null | undefined): UpgradeStatus {
    const job = u?.job
    if (job?.state === 'queued') return { text: '排队中', tone: 'text-base-content/60' }
    if (job?.state === 'running') return { text: '升级中', tone: 'text-primary' }
    if (!m.agent_version) return { text: '从未连接', tone: 'text-base-content/60' }
    if (!u?.outdated) return { text: '已是最新', tone: 'text-success' }
    if (job?.state === 'failed') {
        return { text: REASON_TEXT[job.reason ?? 'host'], tone: 'text-error', error: job.error ?? undefined }
    }
    if (job?.state === 'skipped' && (job.reason === 'host' || job.reason === 'stopped')) {
        return { text: REASON_TEXT[job.reason], tone: 'text-warning', error: job.error ?? undefined }
    }
    if (!m.online) return { text: '离线', tone: 'text-base-content/60' }
    if (!u.supported) return { text: '需手动升级', tone: 'text-warning' }
    return { text: '可升级', tone: 'text-primary' }
}
