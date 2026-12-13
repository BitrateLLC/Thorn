export interface ModuleChild {
    id: string
    label: string
    path: string
    permission?: string
}

export interface ModuleMeta {
    id: string
    label: string
    /** 模块栏 hover 提示，一句话说明这个模块管什么 */
    hint: string
    /** Vue Router 路径 */
    path: string
    /** 24×24 viewBox 的图标路径，统一 stroke 线条 */
    icon: string[]
    /** 二级页面。为空表示这个模块还没拆子项，模块栏不显示下拉箭头。 */
    children: ModuleChild[]
    /** 没有二级页面的模块自身的查看权限 */
    permission?: string
}

/**
 * 后台产品级模块。
 * 强调色不按模块区分：琥珀只表示主操作与选中，其余颜色只表示状态。
 */
export const MODULES: ModuleMeta[] = [
    {
        id: 'dashboard',
        label: 'nav.dashboard',
        hint: 'nav.dashboard.hint',
        path: '/admin/dashboard',
        icon: ['M4.5 17.5a7.5 7.5 0 1 1 15 0', 'M12 17.5 15.2 11', 'M12 19.5h.01'],
        children: [],
        permission: 'dashboard:read',
    },
    {
        id: 'users',
        label: 'nav.system',
        hint: 'nav.system.hint',
        path: '/admin/users/list',
        icon: [
            'M16 19v-1.5a3.5 3.5 0 0 0-3.5-3.5h-5A3.5 3.5 0 0 0 4 17.5V19',
            'M10 10.5a3.2 3.2 0 1 0 0-6.4 3.2 3.2 0 0 0 0 6.4Z',
            'M17.5 10.5 20 11.7v2.4c0 2-1.1 3.7-2.5 4.4-1.4-.7-2.5-2.4-2.5-4.4v-2.4l2.5-1.2Z',
        ],
        children: [
            { id: 'settings', label: 'nav.settings', path: '/admin/users/settings', permission: 'system:read' },
            { id: 'list', label: 'nav.users', path: '/admin/users/list', permission: 'users:read' },
            {
                id: 'permissions',
                label: 'nav.permissions',
                path: '/admin/users/permissions',
                permission: 'groups:read',
            },
        ],
    },
    {
        id: 'nodes',
        label: 'nav.nodes',
        hint: 'nav.nodes.hint',
        path: '/admin/nodes/machines',
        icon: [
            'M12 4.5a2.2 2.2 0 1 1 0 4.4 2.2 2.2 0 0 1 0-4.4Z',
            'M5.5 15.1a2.2 2.2 0 1 1 0 4.4 2.2 2.2 0 0 1 0-4.4Z',
            'M18.5 15.1a2.2 2.2 0 1 1 0 4.4 2.2 2.2 0 0 1 0-4.4Z',
            'M12 8.9v2.2M10.4 11.9 6.9 14.6M13.6 11.9l3.5 2.7',
        ],
        children: [
            { id: 'machines', label: 'nav.machines', path: '/admin/nodes/machines', permission: 'machines:read' },
            { id: 'nodes', label: 'nav.nodeList', path: '/admin/nodes/nodes', permission: 'nodes:read' },
            { id: 'logs', label: 'nav.logs', path: '/admin/nodes/logs', permission: 'logs:read' },
        ],
    },
    {
        id: 'subscriptions',
        label: 'nav.subscriptions',
        hint: 'nav.subscriptions.hint',
        path: '/admin/subscriptions/endpoints',
        icon: ['M4 7h16M4 12h10M4 17h7', 'M16.5 13.5 20 17l-3.5 3.5', 'M14 17h6'],
        children: [
            {
                id: 'endpoints',
                label: 'nav.endpoints',
                path: '/admin/subscriptions/endpoints',
                permission: 'endpoints:read',
            },
            {
                id: 'plans',
                label: 'nav.plans',
                path: '/admin/subscriptions/plans',
                permission: 'plans:read',
            },
            {
                id: 'users',
                label: 'nav.subUsers',
                path: '/admin/subscriptions/users',
                permission: 'subscriptions:read',
            },
            {
                id: 'orders',
                label: 'nav.orders',
                path: '/admin/subscriptions/orders',
                permission: 'orders:read',
            },
        ],
    },
    {
        id: 'gateway',
        label: 'nav.gateway',
        hint: 'nav.gateway.hint',
        path: '/admin/gateway',
        icon: [
            'M12 3.5l1.9 5.6 5.6 1.9-5.6 1.9L12 18.5l-1.9-5.6L4.5 11l5.6-1.9Z',
            'M18.5 16.5l.7 2 2 .7-2 .7-.7 2-.7-2-2-.7 2-.7Z',
        ],
        children: [],
        permission: 'gateway:read',
    },
    {
        id: 'idc',
        label: 'nav.idc',
        hint: 'nav.idc.hint',
        path: '/admin/idc',
        icon: ['M4 5.5h16v5H4ZM4 14h16v5H4Z', 'M7.5 8h.01M7.5 16.5h.01', 'M12 10.5v3.5'],
        children: [],
        permission: 'idc:read',
    },
]

export const DEFAULT_MODULE_ID = MODULES[0].id
export const DEFAULT_CHILD_ID = MODULES[0].children[0]?.id ?? ''

/**
 * 按权限动态生成侧边栏：每个页面由自己的查看权限决定是否显示，
 * 一级菜单在其下至少有一个可见页面时才显示，入口指向第一个可见页面。
 */
export function visibleModules(can: (code: string) => boolean): ModuleMeta[] {
    return MODULES.flatMap((m) => {
        if (m.children.length === 0) return !m.permission || can(m.permission) ? [m] : []
        const children = m.children.filter((c) => !c.permission || can(c.permission))
        return children.length > 0 ? [{ ...m, children, path: children[0].path }] : []
    })
}

/** 后台页面列表（侧边栏的叶子），权限矩阵按它分区和排序 */
export interface AdminPage {
    moduleId: string
    moduleLabel: string
    label: string
    path: string
    permission: string
}

export function adminPages(): AdminPage[] {
    return MODULES.flatMap((m) =>
        (m.children.length > 0 ? m.children : [m]).flatMap((c) =>
            c.permission
                ? [{ moduleId: m.id, moduleLabel: m.label, label: c.label, path: c.path, permission: c.permission }]
                : [],
        ),
    )
}

export function findModule(id: string): ModuleMeta | undefined {
    return MODULES.find((m) => m.id === id)
}

export function findChild(moduleId: string, childId: string): ModuleChild | undefined {
    return findModule(moduleId)?.children.find((c) => c.id === childId)
}
