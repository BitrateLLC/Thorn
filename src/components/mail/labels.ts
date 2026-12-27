import type { MailAudience, MailAudienceOptions, MailCampaignStatus, MailLogStatus } from '../../shared/api/models'

export const AUDIENCE_SCOPES = [
    { value: 'all', label: '全部用户' },
    { value: 'active', label: '订阅有效的用户' },
    { value: 'inactive', label: '没有有效订阅的用户' },
    { value: 'plans', label: '指定套餐' },
    { value: 'groups', label: '指定权限组' },
]

export function audienceLabel(audience: MailAudience, options: MailAudienceOptions): string {
    const list = audience.scope === 'plans' ? options.plans : audience.scope === 'groups' ? options.groups : null
    if (!list) return AUDIENCE_SCOPES.find((s) => s.value === audience.scope)?.label ?? audience.scope
    return audience.ids.map((id) => list.find((x) => x.id === id)?.name ?? `#${id}（已删除）`).join('、')
}

const SUCCESS = 'bg-success/10 text-success'
const PRIMARY = 'bg-primary/10 text-primary'
const WARNING = 'bg-warning/10 text-warning'
const ERROR = 'bg-error/10 text-error'
const NEUTRAL = 'bg-base-content/[0.07] text-base-content/60'

export const CAMPAIGN_STATUS: Record<MailCampaignStatus, { label: string; tone: string }> = {
    draft: { label: '草稿', tone: NEUTRAL },
    sending: { label: '发送中', tone: PRIMARY },
    paused: { label: '已暂停', tone: WARNING },
    done: { label: '已完成', tone: SUCCESS },
}

export const LOG_STATUS: Record<MailLogStatus, { label: string; tone: string }> = {
    queued: { label: '排队中', tone: NEUTRAL },
    sending: { label: '发送中', tone: PRIMARY },
    sent: { label: '已发送', tone: SUCCESS },
    failed: { label: '失败', tone: ERROR },
    skipped: { label: '已跳过', tone: NEUTRAL },
}

export const MAIL_KINDS: Record<string, string> = {
    campaign: '群发邮件',
    code: '邮箱验证码',
    expiry: '到期提醒',
    ticket_reply: '工单回复',
    test: '测试邮件',
}

export function fullTime(ts: number): string {
    return new Date(ts * 1000).toLocaleString('zh-CN', { hour12: false })
}
