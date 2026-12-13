/**
 * 权限结构：`资源:动作`。
 * 每个资源使用同一组动作：查看 read / 新增 create / 修改 update / 删除 delete；
 * 入口与少数操作类权限（admin:access、portal:access、machines:sync）放在"其他"列。
 */

/** 原子权限分类（即矩阵里的分区）：显示名称与排列顺序 */
export const PERMISSION_CATEGORIES: Record<string, string> = {
    access: '访问入口',
    iam: '系统管理',
    infrastructure: '节点管理',
    subscription: '订阅管理',
    custom: '自定义权限',
    __orphan: '目录中不存在的权限',
}

const CATEGORY_ORDER = Object.keys(PERMISSION_CATEGORIES)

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
}

/** 资源显示名称，顺序即同一分区内的行顺序 */
export const RESOURCE_LABELS: Record<string, string> = {
    admin: '管理后台',
    portal: '用户门户',
    profile: '个人资料',
    users: '用户',
    groups: '权限组',
    system: '系统设置',
    machines: '机器',
    nodes: '节点',
    logs: '下发日志',
    endpoints: '发布线路',
    plans: '订阅套餐',
    subscriptions: '用户订阅',
    orders: '订单',
}

const RESOURCE_ORDER = Object.keys(RESOURCE_LABELS)

export function permissionCategoryLabel(category: string): string {
    return PERMISSION_CATEGORIES[category] ?? category
}

export function resourceLabel(resource: string): string {
    return RESOURCE_LABELS[resource] ?? resource
}

export function actionLabel(action: string): string {
    return ACTION_LABELS[action] ?? action
}

function rankOf(order: string[], key: string) {
    const i = order.indexOf(key)
    return i === -1 ? order.length : i
}

/** 按分类分组，已知分类按固定顺序在前，其余按名称排在后面 */
export function groupByCategory<T extends { category: string }>(items: T[]): [string, T[]][] {
    const map = new Map<string, T[]>()
    for (const item of items) {
        const list = map.get(item.category) ?? []
        list.push(item)
        map.set(item.category, list)
    }
    return Array.from(map.entries()).sort(
        ([a], [b]) => rankOf(CATEGORY_ORDER, a) - rankOf(CATEGORY_ORDER, b) || a.localeCompare(b),
    )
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
    return groupByCategory(permissions).map(([category, list]) => {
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
            category,
            label: permissionCategoryLabel(category),
            rows: Array.from(rows.values()).sort(
                (a, b) =>
                    rankOf(RESOURCE_ORDER, a.resource) - rankOf(RESOURCE_ORDER, b.resource) ||
                    a.resource.localeCompare(b.resource),
            ),
        }
    })
}
