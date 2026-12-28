import type { SyncLogView } from '@thorn/api/models'

/** 日志分类：工具栏的筛选项按它分组，other 只出现在「全部」里 */
export type SyncLogCategory = 'connection' | 'dispatch' | 'error' | 'other'

export type SyncLogTone = 'success' | 'warning' | 'primary' | 'error' | 'neutral'

export interface SyncLogMeta {
    label: string
    category: SyncLogCategory
    tone: SyncLogTone
}

const EVENT_META: Record<string, SyncLogMeta> = {
    connected: { label: '已连接', category: 'connection', tone: 'success' },
    hello: { label: 'Agent 上线', category: 'connection', tone: 'success' },
    disconnected: { label: '连接断开', category: 'connection', tone: 'warning' },
    sync_nodes: { label: '下发节点', category: 'dispatch', tone: 'primary' },
    update_users: { label: '同步用户', category: 'dispatch', tone: 'primary' },
    force_report: { label: '请求上报', category: 'dispatch', tone: 'primary' },
    sync_recovered: { label: '下发恢复', category: 'dispatch', tone: 'success' },
    upgrade: { label: '升级', category: 'dispatch', tone: 'primary' },
    upgrade_failed: { label: '升级失败', category: 'error', tone: 'error' },
    sync_failed: { label: '下发失败', category: 'error', tone: 'error' },
    auth_failed: { label: '认证失败', category: 'error', tone: 'error' },
    machine_created: { label: '机器创建', category: 'other', tone: 'neutral' },
    token_rotated: { label: '密钥更换', category: 'other', tone: 'neutral' },
}

export function syncLogMeta(eventType: string): SyncLogMeta {
    return EVENT_META[eventType] ?? { label: eventType, category: 'other', tone: 'neutral' }
}

const REASONS: Record<string, string> = {
    'auto sync on hello': '连接后自动下发',
    'manual sync': '手动下发',
    'routing updated': '路由已更新',
    'machine updated': '修改机器',
    'machine deleted': '删除机器',
    'machine address changed': '机器地址变化',
    'endpoint created': '新建线路',
    'endpoint updated': '修改线路',
    'endpoint deleted': '删除线路',
    'plan updated': '修改套餐',
    'plan deleted': '删除套餐',
    'subscription activated': '开通订阅',
    'subscription updated': '修改订阅',
    'subscription deleted': '删除订阅',
    'subscription credentials rotated': '重置订阅凭据',
    'subscription quota/expiry eviction': '订阅到期或流量用尽',
    'expired subscription eviction': '订阅到期',
    'periodic expiry reaper': '订阅到期',
    'order confirmed paid': '订单已支付',
    'free order auto-activated': '领取免费套餐',
    'user disabled': '停用用户',
    'user re-enabled': '启用用户',
    'user deleted': '删除用户',
}

/** 同时发生的几处变更会合并成一次下发，原因用 "; " 隔开 */
function syncReason(reason: string): string {
    return [...new Set(reason.split('; ').map(oneReason))].join('、')
}

function oneReason(reason: string): string {
    if (REASONS[reason]) return REASONS[reason]
    const deleted = /^node #(\d+) deleted$/.exec(reason)
    if (deleted) return `删除节点 #${deleted[1]}`
    const node = /^node '(.*)' (created|updated|enabled|disabled|users updated \((\d+) user\(s\)\))$/.exec(reason)
    if (!node) return reason
    const [, tag, action, users] = node
    if (users !== undefined) return `更新节点 ${tag} 的用户（${users} 个）`
    const verbs: Record<string, string> = { created: '新建', updated: '修改', enabled: '启用', disabled: '停用' }
    return `${verbs[action]}节点 ${tag}`
}

/**
 * 后端写入的 detail 是固定句式的英文，这里转成中文。
 * 认不出的句式原样返回，避免丢信息；界面上仍可悬停查看原文。
 */
export function syncLogDetail(log: Pick<SyncLogView, 'event_type' | 'detail'>): string {
    const d = log.detail
    let m: RegExpExecArray | null
    switch (log.event_type) {
        case 'connected':
            m = /^agent WebSocket connected from (.+)$/.exec(d)
            return m ? `来自 ${m[1]}` : d
        case 'disconnected':
            m = /^agent WebSocket disconnected \((.+)\)$/.exec(d)
            if (m) return `来自 ${m[1]}`
            m = /^agent silent for (\d+) s, session closed \((.+)\)$/.exec(d)
            return m ? `${m[1]} 秒没有响应，来自 ${m[2]}` : d
        case 'hello':
            m = /^rose (\S+) \((.+)\), (\d+) protocols, (\d+) transports$/.exec(d)
            return m ? `Rose ${m[1]} · ${m[2]} · ${m[3]} 种协议 · ${m[4]} 种传输` : d
        case 'sync_nodes':
            m = /^(.*): (\d+) enabled node\(s\), (pushed to live agent|queued \(agent offline\))$/.exec(d)
            if (!m) return d
            return [
                syncReason(m[1]),
                `${m[2]} 个启用节点`,
                m[3].startsWith('pushed') ? '已推送' : 'Agent 离线，上线后下发',
            ].join(' · ')
        case 'update_users':
            m = /^users of (\d+) node\(s\) updated \((.*)\)$/.exec(d)
            if (m) return `${syncReason(m[2])} · 更新 ${m[1]} 个节点的用户`
            // 旧版面板写入的记录
            m = /^subscription user projection synced \((.*)\)$/.exec(d)
            return m ? `${syncReason(m[1])} · 订阅用户已同步` : d
        case 'force_report':
            if (d === 'requested immediate metrics report') return '已请求立即上报状态'
            return d === 'agent offline' ? 'Agent 离线，未能发出请求' : d
        case 'upgrade':
            m = /^upgraded to (\S+)$/.exec(d)
            if (m) return `已升级到 ${m[1]}`
            m = /^upgrade from (\S+) to (\S+) requested$/.exec(d)
            return m ? `从 v${m[1]} 升级到 ${m[2]}` : d
        case 'upgrade_failed':
            // 冒号后面是机器返回的错误原文
            return d
                .replace(/^upgrade to (\S+) failed: /, '升级到 $1 失败：')
                .replace(/^upgrade to (\S+) refused: /, '无法升级到 $1：')
                .replace(/the agent did not answer$/, 'Agent 没有响应')
                .replace(/no outcome reported in time$/, '等待结果超时')
        case 'auth_failed':
            if (d === 'missing Bearer token') return '请求未携带密钥'
            m = /^invalid token from (.+)$/.exec(d)
            if (m) return `密钥不正确，来自 ${m[1]}`
            m = /^unregistered machine_id from (.+)$/.exec(d)
            return m ? `机器未登记，来自 ${m[1]}` : d
        case 'sync_failed':
            // 冒号后面是 Agent 返回的错误原文，保留以便排查
            return d
                .replace(/^agent refused sync_nodes revision (\d+): /, 'Agent 拒绝了版本 #$1：')
                .replace(/^agent could not apply update_users for node #(\d+): /, '节点 #$1 的用户更新未生效：')
                .replace(/^agent could not apply (\S+): /, 'Agent 未能执行 $1：')
        case 'sync_recovered':
            return d.startsWith('agent applied a later command') ? '后续下发已生效，没有未解决的失败' : d
        case 'machine_created':
            m = /^registered machine '(.*)'$/.exec(d)
            return m ? `登记机器 ${m[1]}` : d
        case 'token_rotated':
            if (d === 'machine auth token rotated') return '密钥已更换'
            return d.startsWith('machine auth token rotated;') ? '密钥已更换，原有连接已断开' : d
        default:
            return d
    }
}
