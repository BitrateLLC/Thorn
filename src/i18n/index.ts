import { ref } from 'vue'
import { siteName } from '../composables/useSite'
import { authEn, authZh } from './auth'
import { homeEn, homeZh } from './home'
import { portalEn, portalZh } from './portal'
import { signinEn, signinZh } from './signin'

export type Locale = 'zh' | 'en'

const STORAGE_KEY = 'thorn-lang'

function readStored(): Locale {
    try {
        return window.localStorage.getItem(STORAGE_KEY) === 'en' ? 'en' : 'zh'
    } catch {
        return 'zh'
    }
}

/** 当前界面语言（响应式：模板里调用 t() 会自动随语言切换重新渲染） */
export const locale = ref<Locale>(readStored())

export function setLocale(next: Locale) {
    locale.value = next
    try {
        window.localStorage.setItem(STORAGE_KEY, next)
    } catch {
        // ignore storage errors
    }
    document.documentElement.setAttribute('lang', next === 'zh' ? 'zh-CN' : 'en')
}

/**
 * 文案词典。key 统一 `区域.名称` 的扁平命名，{name} 是占位符，{site} 固定为站点名称。
 * 新增界面时两种语言都要补，缺失时回退中文，再缺失回退 key 本身。
 */
type Dict = Record<string, string>

const zh: Dict = {
    // ── 导航 ──
    'nav.aria': '模块导航',
    'nav.dashboard': '仪表盘',
    'nav.dashboard.hint': '全局运行概览与关键指标',
    'nav.system': '系统管理',
    'nav.system.hint': '系统设置、常见问题、公告、邮件与权限',
    'nav.faqs': '问题管理',
    'nav.announcements': '公告管理',
    'nav.mail': '邮件管理',
    'nav.customers': '用户管理',
    'nav.customers.hint': '用户账户与工单',
    'nav.tickets': '工单管理',
    'nav.settings': '系统设置',
    'nav.users': '用户管理',
    'nav.permissions': '权限管理',
    'nav.nodes': '节点管理',
    'nav.nodes.hint': 'Rose Agent 接入、节点配置与实时下发',
    'nav.machines': '机器管理',
    'nav.nodeList': '节点管理',
    'nav.logs': '下发日志',
    'nav.subscriptions': '订阅管理',
    'nav.subscriptions.hint': '线路编排、套餐、优惠码与订单',
    'nav.endpoints': '线路管理',
    'nav.plans': '订阅套餐',
    'nav.coupons': '优惠管理',
    'nav.orders': '订单管理',
    'nav.templates': '模板管理',
    'nav.gateway': 'AI管理',
    'nav.gateway.hint': '模型路由、密钥与用量策略',
    'nav.idc': 'IDC管理',
    'nav.idc.hint': '机柜、带宽与上架资源',
    'nav.collapse': '收起侧栏',
    'nav.expand': '展开侧栏',
    'nav.brand': 'Thorn 后台',
    'noAccess.title': '还没有可访问的后台页面',
    'noAccess.body':
        '你的账户可以进入后台，但所在权限组还没有勾选任何页面的「查看」权限。请联系管理员在「权限管理」里为权限组开启需要的页面。',

    // ── 顶栏 ──
    'topbar.refresh': '刷新',
    'topbar.refreshTitle': '立即刷新数据',
    'topbar.autoTitle': '每 5 秒自动刷新',
    'topbar.themeToLight': '切换到浅色主题',
    'topbar.themeToDark': '切换到深色主题',
    'topbar.langZh': '简体中文',
    'topbar.langEn': 'English',
    'topbar.langTitle': '界面语言',
    'topbar.langSwitched': '界面语言已切换',
    'topbar.portal': '前台门户',
    'topbar.logout': '退出登录',
    'topbar.loggedOut': '已退出登录',

    // ── 公告 ──
    'notice.title': '公告',
    'notice.unread': '公告，有未读',
    'notice.view': '查看',
    'notice.ok': '知道了',

    // ── 仪表盘 ──
    'dashboard.title': '仪表盘',
    'dashboard.todayRevenue': '今日收入',
    'dashboard.monthRevenue': '月收入',
    'dashboard.pendingTickets': '待处理工单',
    'dashboard.pendingCommission': '待处理佣金',
    'dashboard.monthNewUsers': '月新增用户',
    'dashboard.totalUsers': '总用户',
    'dashboard.monthUpload': '月上传',
    'dashboard.monthDownload': '月下载',
    'dashboard.vsYesterday': '对比昨日',
    'dashboard.vsLastMonth': '对比上月',
    'dashboard.ticketsPending': '有工单等待处理',
    'dashboard.noTickets': '暂无待处理工单',
    'dashboard.commissionPending': '待结算佣金',
    'dashboard.activeUsers': '活跃用户 {n}',
    'dashboard.todayBytes': '今日 {v}',
    'dashboard.revenueOverview': '收入概览',
    'dashboard.totalRevenue': '总收入',
    'dashboard.totalCommission': '总佣金',
    'dashboard.ordersCount': '共 {n} 笔交易',
    'dashboard.avgOrder': '平均订单金额 {v}',
    'dashboard.commissionRatio': '佣金比例: {v}',
    'dashboard.last7': '最近 7 天',
    'dashboard.last30': '最近 30 天',
    'dashboard.last90': '最近 90 天',
    'dashboard.amount': '金额',
    'dashboard.count': '数量',
    'dashboard.days30Ago': '30 天前',
    'dashboard.days15Ago': '15 天前',
    'dashboard.today': '今天',
    'dashboard.daysAgoN': '{n} 天前',
    'dashboard.loadFailed': '仪表盘数据拉取失败: {msg}',

    // ── 表格 ──
    'table.total': '共 {n} 条',
    'table.perPage': '每页',
    'table.prev': '上一页',
    'table.next': '下一页',
    'table.page': '第 {p} / {t} 页',

    // ── 占位页 ──
    'placeholder.note':
        '模块入口和页面骨架已经就位；接口与字段确定后，按节点管理模块的密度和组件规范补齐，不需要改动外层导航。',
    'gateway.missing': 'AI 管理还没有接入数据源：模型路由、密钥与用量都还没有对应接口。',
    'idc.missing': 'IDC 管理还没有接入数据源：机柜、带宽与上架资源都还没有对应接口。',
}

const en: Dict = {
    // ── Navigation ──
    'nav.aria': 'Module navigation',
    'nav.dashboard': 'Dashboard',
    'nav.dashboard.hint': 'Global overview and key metrics',
    'nav.system': 'System',
    'nav.system.hint': 'Settings, FAQ, announcements, mail and permissions',
    'nav.faqs': 'FAQ',
    'nav.announcements': 'Announcements',
    'nav.mail': 'Mail',
    'nav.customers': 'Users',
    'nav.customers.hint': 'User accounts and tickets',
    'nav.tickets': 'Tickets',
    'nav.settings': 'Settings',
    'nav.users': 'Users',
    'nav.permissions': 'Permissions',
    'nav.nodes': 'Nodes',
    'nav.nodes.hint': 'Rose Agent onboarding, node config and live sync',
    'nav.machines': 'Machines',
    'nav.nodeList': 'Nodes',
    'nav.logs': 'Sync logs',
    'nav.subscriptions': 'Subscriptions',
    'nav.subscriptions.hint': 'Routes, plans, coupons and orders',
    'nav.endpoints': 'Routes',
    'nav.plans': 'Plans',
    'nav.coupons': 'Coupons',
    'nav.orders': 'Orders',
    'nav.templates': 'Template management',
    'nav.gateway': 'AI',
    'nav.gateway.hint': 'Model routing, keys and usage policies',
    'nav.idc': 'IDC',
    'nav.idc.hint': 'Racks, bandwidth and hosting resources',
    'nav.collapse': 'Collapse sidebar',
    'nav.expand': 'Expand sidebar',
    'nav.brand': 'Thorn Admin',
    'noAccess.title': 'No admin pages available yet',
    'noAccess.body':
        'Your account can enter the admin console, but your group has no page with the View permission. Ask an administrator to enable the pages you need under Permissions.',

    // ── Top bar ──
    'topbar.refresh': 'Refresh',
    'topbar.refreshTitle': 'Refresh now',
    'topbar.autoTitle': 'Auto refresh every 5s',
    'topbar.themeToLight': 'Switch to light theme',
    'topbar.themeToDark': 'Switch to dark theme',
    'topbar.langZh': '简体中文',
    'topbar.langEn': 'English',
    'topbar.langTitle': 'Language',
    'topbar.langSwitched': 'Language switched',
    'topbar.portal': 'Portal',
    'topbar.logout': 'Sign out',
    'topbar.loggedOut': 'Signed out',

    // ── Announcements ──
    'notice.title': 'Announcements',
    'notice.unread': 'Announcements, unread',
    'notice.view': 'View',
    'notice.ok': 'Got it',

    // ── Dashboard ──
    'dashboard.title': 'Dashboard',
    'dashboard.todayRevenue': "Today's revenue",
    'dashboard.monthRevenue': 'Monthly revenue',
    'dashboard.pendingTickets': 'Pending tickets',
    'dashboard.pendingCommission': 'Pending commission',
    'dashboard.monthNewUsers': 'New users',
    'dashboard.totalUsers': 'Total users',
    'dashboard.monthUpload': 'Monthly upload',
    'dashboard.monthDownload': 'Monthly download',
    'dashboard.vsYesterday': 'vs yesterday',
    'dashboard.vsLastMonth': 'vs last month',
    'dashboard.ticketsPending': 'Tickets awaiting response',
    'dashboard.noTickets': 'No pending tickets',
    'dashboard.commissionPending': 'Awaiting settlement',
    'dashboard.activeUsers': '{n} active',
    'dashboard.todayBytes': 'Today {v}',
    'dashboard.revenueOverview': 'Revenue overview',
    'dashboard.totalRevenue': 'Total revenue',
    'dashboard.totalCommission': 'Total commission',
    'dashboard.ordersCount': '{n} transactions',
    'dashboard.avgOrder': 'Avg order {v}',
    'dashboard.commissionRatio': 'Commission ratio: {v}',
    'dashboard.last7': 'Last 7 days',
    'dashboard.last30': 'Last 30 days',
    'dashboard.last90': 'Last 90 days',
    'dashboard.amount': 'Amount',
    'dashboard.count': 'Count',
    'dashboard.days30Ago': '30 days ago',
    'dashboard.days15Ago': '15 days ago',
    'dashboard.today': 'Today',
    'dashboard.daysAgoN': '{n} days ago',
    'dashboard.loadFailed': 'Failed to load dashboard: {msg}',

    // ── Table ──
    'table.total': '{n} rows',
    'table.perPage': 'Rows',
    'table.prev': 'Prev',
    'table.next': 'Next',
    'table.page': 'Page {p} / {t}',

    // ── Placeholders ──
    'placeholder.note':
        'The module entry and page skeleton are in place. Once the API and fields are settled, fill this page following the density and component conventions of the Nodes module — no navigation changes needed.',
    'gateway.missing': 'The AI module has no data source yet: model routing, keys and usage are not wired up.',
    'idc.missing': 'The IDC module has no data source yet: racks, bandwidth and hosting resources are not wired up.',
}

const messages: Record<Locale, Dict> = {
    zh: { ...zh, ...homeZh, ...authZh, ...portalZh, ...signinZh },
    en: { ...en, ...homeEn, ...authEn, ...portalEn, ...signinEn },
}

/** 翻译：读取 locale.value，模板中使用会建立响应式依赖 */
export function t(key: string, params?: Record<string, string | number>): string {
    const dict = messages[locale.value]
    let text = dict[key] ?? messages.zh[key] ?? key
    if (params) {
        for (const [k, v] of Object.entries(params)) {
            text = text.split(`{${k}}`).join(String(v))
        }
    }
    return text.split('{site}').join(siteName.value)
}

/** 带数量的翻译：n 为 1 且有 `key.one` 时用单数写法，数量填入 {n} */
export function tn(key: string, n: number): string {
    const one = `${key}.one`
    return t(n === 1 && one in messages[locale.value] ? one : key, { n })
}

/** 后台填写的双语内容：英文界面优先用英文，没填时用中文 */
export function localized(zhText: string, enText: string): string {
    return locale.value === 'en' && enText ? enText : zhText
}

export function useI18n() {
    return { t, tn, locale, setLocale }
}

/** 应用启动时同步 <html lang> */
export function initI18n() {
    document.documentElement.setAttribute('lang', locale.value === 'zh' ? 'zh-CN' : 'en')
}
