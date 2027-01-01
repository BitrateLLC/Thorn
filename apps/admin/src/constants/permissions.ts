import { t } from '@thorn/i18n'
import { adminPages, MODULES } from './modules'

/**
 * 权限结构：`资源:动作`。
 * 每个资源使用同一组动作：查看 read / 新增 create / 修改 update / 删除 delete；
 * 管理后台、用户门户与仪表盘的"查看"就是进入权限，进入了就能看到全部内容；
 * 机器的下发与强制上报归在"修改"里。不在这四种里的自定义动作放在"其他"列。
 */

/**
 * 矩阵分区跟随后台侧边栏：每个页面的"查看"权限就是它的菜单权限，
 * 所以页面行按侧边栏的一级菜单分组、按菜单顺序排列；分区与行都从 MODULES 生成。
 */
const ACCESS_SECTION = { id: 'access', label: '访问入口' }
const CUSTOM_SECTION = { id: 'custom', label: '自定义权限' }
export const ORPHAN_CATEGORY = '__orphan'
const ORPHAN_SECTION = { id: ORPHAN_CATEGORY, label: '目录中不存在的权限' }

/** 不属于某个后台页面的入口类资源 */
const ACCESS_RESOURCES = ['admin', 'portal', 'profile']

interface PageRow {
    section: string
    sectionLabel: string
    label: string
    order: number
}

function pageRows(): Map<string, PageRow> {
    const map = new Map<string, PageRow>()
    adminPages().forEach((page, order) => {
        const resource = page.permission.split(':')[0]
        const known = map.get(resource)
        // 整个一级菜单共用一项权限时，用菜单自己的名字
        if (known && resource === page.moduleId) known.label = known.sectionLabel
        if (!known) {
            map.set(resource, {
                section: page.moduleId,
                sectionLabel: t(page.moduleLabel),
                label: t(page.label),
                order,
            })
        }
    })
    return map
}

/** 分区顺序：访问入口 → 侧边栏一级菜单 → 自定义 → 目录中不存在 */
function sectionOrder(): string[] {
    return [ACCESS_SECTION.id, ...MODULES.map((m) => m.id), CUSTOM_SECTION.id, ORPHAN_SECTION.id]
}

/** 权限所在分区 */
export function permissionSection(p: { code: string; resource?: string; category: string }): {
    id: string
    label: string
} {
    if (p.category === ORPHAN_CATEGORY) return ORPHAN_SECTION
    const resource = p.resource || p.code.split(':')[0]
    if (ACCESS_RESOURCES.includes(resource)) return ACCESS_SECTION
    // 余额卡、流量重置卡和打折卡在同一页
    const page = pageRows().get(resource === 'gifts' ? 'coupons' : resource)
    return page ? { id: page.section, label: page.sectionLabel } : CUSTOM_SECTION
}

/** 标准动作，矩阵的固定列 */
export const CRUD_ACTIONS = ['read', 'create', 'update', 'delete'] as const
export type CrudAction = (typeof CRUD_ACTIONS)[number]

export const ACTION_LABELS: Record<string, string> = {
    read: '查看',
    create: '新增',
    update: '修改',
    delete: '删除',
    access: '进入',
    sync: '下发',
    revenue: '营收',
}

/** 资源显示名称，顺序即同一分区内的行顺序 */
export const RESOURCE_LABELS: Record<string, string> = {
    admin: '管理后台',
    portal: '用户门户',
    profile: '个人资料',
    users: '用户',
    groups: '权限组',
    system: '系统设置',
    faqs: '问题管理',
    announcements: '公告管理',
    mail: '邮件管理',
    machines: '机器',
    nodes: '节点',
    logs: '下发日志',
    endpoints: '线路管理',
    plans: '订阅套餐',
    orders: '订单',
    coupons: '优惠管理',
    gifts: '余额卡、流量重置卡',
    tickets: '工单管理',
    dashboard: '仪表盘',
    gateway: 'AI管理',
    idc: 'IDC管理',
}

const RESOURCE_ORDER = Object.keys(RESOURCE_LABELS)

/** 资源名称：后台页面用侧边栏上的名字，其余用固定名称 */
export function resourceLabel(resource: string): string {
    return pageRows().get(resource)?.label ?? RESOURCE_LABELS[resource] ?? resource
}

export function actionLabel(action: string): string {
    return ACTION_LABELS[action] ?? action
}

function rankOf(order: string[], key: string) {
    const i = order.indexOf(key)
    return i === -1 ? order.length : i
}

/** 按分区分组，分区按侧边栏顺序排列 */
export function groupBySection<T extends { code: string; resource?: string; category: string }>(
    items: T[],
): { id: string; label: string; items: T[] }[] {
    const map = new Map<string, { id: string; label: string; items: T[] }>()
    for (const item of items) {
        const section = permissionSection(item)
        const entry = map.get(section.id) ?? { ...section, items: [] }
        entry.items.push(item)
        map.set(section.id, entry)
    }
    const order = sectionOrder()
    return Array.from(map.values()).sort((a, b) => rankOf(order, a.id) - rankOf(order, b.id))
}

interface MatrixPermission {
    code: string
    resource: string
    action: string
    category: string
}

export interface MatrixRow<P extends MatrixPermission> {
    resource: string
    label: string
    /** 标准动作列；资源不支持的动作为 undefined */
    cells: Record<CrudAction, P | undefined>
    /** 其余动作（入口、下发、自定义动作） */
    extra: P[]
}

export interface MatrixSection<P extends MatrixPermission> {
    category: string
    label: string
    rows: MatrixRow<P>[]
}

/** 把权限目录整理成"分区 → 资源行 → 动作列"的矩阵 */
export function buildPermissionMatrix<P extends MatrixPermission>(permissions: P[]): MatrixSection<P>[] {
    const pages = pageRows()
    const rowRank = (resource: string) =>
        pages.get(resource)?.order ?? RESOURCE_ORDER.length + rankOf(RESOURCE_ORDER, resource)
    return groupBySection(permissions).map(({ id, label, items: list }) => {
        const rows = new Map<string, MatrixRow<P>>()
        for (const p of list) {
            const resource = p.resource || p.code.split(':')[0]
            let row = rows.get(resource)
            if (!row) {
                row = {
                    resource,
                    label: resourceLabel(resource),
                    cells: { read: undefined, create: undefined, update: undefined, delete: undefined },
                    extra: [],
                }
                rows.set(resource, row)
            }
            const action = p.action || p.code.split(':')[1] || ''
            if ((CRUD_ACTIONS as readonly string[]).includes(action) && !row.cells[action as CrudAction]) {
                row.cells[action as CrudAction] = p
            } else {
                row.extra.push(p)
            }
        }
        return {
            category: id,
            label,
            rows: Array.from(rows.values()).sort(
                (a, b) => rowRank(a.resource) - rowRank(b.resource) || a.resource.localeCompare(b.resource),
            ),
        }
    })
}
