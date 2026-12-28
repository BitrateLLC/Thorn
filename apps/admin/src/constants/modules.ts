export interface ModuleChild {
    id: string
    label: string
    path: string
    permission?: string
    /** 24×24 viewBox 的图标路径，和一级菜单同一种线条风格 */
    icon: string[]
}

/** 二级菜单图标 */
const ICONS = {
    user: ['M18.5 19.5v-1a4 4 0 0 0-4-4h-5a4 4 0 0 0-4 4v1', 'M12 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7Z'],
    ticket: [
        'M4 6.5h16v3.2a2.3 2.3 0 0 0 0 4.6v3.2H4v-3.2a2.3 2.3 0 0 0 0-4.6Z',
        'M14.5 6.5v1.6M14.5 11.2v1.6M14.5 15.9v1.6',
    ],
    settings: [
        'M12 14.8a2.8 2.8 0 1 0 0-5.6 2.8 2.8 0 0 0 0 5.6Z',
        'M10.3 3.5h3.4l.5 2.3 1.6.9 2.2-.8 1.7 2.9-1.7 1.6v1.8l1.7 1.6-1.7 2.9-2.2-.8-1.6.9-.5 2.3h-3.4l-.5-2.3-1.6-.9-2.2.8-1.7-2.9 1.7-1.6v-1.8L4.3 8.8 6 5.9l2.2.8 1.6-.9Z',
    ],
    shield: ['M12 3.5 19 6v5.5c0 4.2-2.9 7.6-7 9-4.1-1.4-7-4.8-7-9V6Z', 'm9 12 2 2 4-4'],
    server: ['M4.5 4.5h15v6h-15ZM4.5 13.5h15v6h-15Z', 'M8 7.5h.01M8 16.5h.01'],
    nodes: [
        'M12 7a2 2 0 1 0 0-4 2 2 0 0 0 0 4ZM5.5 21a2 2 0 1 0 0-4 2 2 0 0 0 0 4ZM18.5 21a2 2 0 1 0 0-4 2 2 0 0 0 0 4Z',
        'M12 7v5M12 12l-5 5M12 12l5 5',
    ],
    log: ['M6 3.5h8.5L19 8v12.5H6Z', 'M14 3.5V8h5', 'M9 12.5h7M9 16h5'],
    route: [
        'M6 20a2 2 0 1 0 0-4 2 2 0 0 0 0 4ZM18 8a2 2 0 1 0 0-4 2 2 0 0 0 0 4Z',
        'M8 18h7.5a3 3 0 0 0 0-6h-7a3 3 0 0 1 0-6H16',
    ],
    box: ['M12 3 20 7.5v9L12 21l-8-4.5v-9Z', 'm4 7.5 8 4.5 8-4.5M12 12v9'],
    tag: ['M3.5 11.8V4.5a1 1 0 0 1 1-1h7.3l8.7 8.7-8.3 8.3Z', 'M8 8h.01'],
    question: [
        'M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17Z',
        'M9.6 9.6a2.5 2.5 0 1 1 3.6 2.3c-.8.4-1.2.9-1.2 1.7M12 16.4h.01',
    ],
    megaphone: ['M4.5 10v4h3l8.5 4.5v-13L7.5 10Z', 'M8.5 14.5 10 20h2.5l-1.2-4M19 9.5a3.5 3.5 0 0 1 0 5'],
    mail: ['M3.5 6h17v12h-17Z', 'm4 6.5 8 6.5 8-6.5'],
    disc: ['M12 20.5a8.5 8.5 0 1 0 0-17 8.5 8.5 0 0 0 0 17Z', 'M12 14.3a2.3 2.3 0 1 0 0-4.6 2.3 2.3 0 0 0 0 4.6Z'],
    globe: [
        'M12 20.5a8.5 8.5 0 1 0 0-17 8.5 8.5 0 0 0 0 17Z',
        'M3.5 12h17M12 3.5c2.4 2.4 3.5 5.2 3.5 8.5s-1.1 6.1-3.5 8.5c-2.4-2.4-3.5-5.2-3.5-8.5s1.1-6.1 3.5-8.5Z',
    ],
    receipt: ['M6 3.5h12v17l-2-1.3-2 1.3-2-1.3-2 1.3-2-1.3-2 1.3Z', 'M9 8h6M9 11.5h6M9 15h3.5'],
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
        label: 'nav.customers',
        hint: 'nav.customers.hint',
        path: '/admin/users/list',
        icon: [
            'M15.5 19v-1.2a3.3 3.3 0 0 0-3.3-3.3H6.8a3.3 3.3 0 0 0-3.3 3.3V19',
            'M9.5 11a3.2 3.2 0 1 0 0-6.4 3.2 3.2 0 0 0 0 6.4Z',
            'M20.5 19v-1.2a3.3 3.3 0 0 0-2.5-3.2M15.5 4.7a3.2 3.2 0 0 1 0 6.2',
        ],
        children: [
            { id: 'list', label: 'nav.users', path: '/admin/users/list', permission: 'users:read', icon: ICONS.user },
            {
                id: 'tickets',
                label: 'nav.tickets',
                path: '/admin/users/tickets',
                permission: 'tickets:read',
                icon: ICONS.ticket,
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
            {
                id: 'machines',
                label: 'nav.machines',
                path: '/admin/nodes/machines',
                permission: 'machines:read',
                icon: ICONS.server,
            },
            {
                id: 'nodes',
                label: 'nav.nodeList',
                path: '/admin/nodes/nodes',
                permission: 'nodes:read',
                icon: ICONS.nodes,
            },
            { id: 'logs', label: 'nav.logs', path: '/admin/nodes/logs', permission: 'logs:read', icon: ICONS.log },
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
                icon: ICONS.route,
            },
            {
                id: 'plans',
                label: 'nav.plans',
                path: '/admin/subscriptions/plans',
                permission: 'plans:read',
                icon: ICONS.box,
            },
            {
                id: 'coupons',
                label: 'nav.coupons',
                path: '/admin/subscriptions/coupons',
                permission: 'coupons:read',
                icon: ICONS.tag,
            },
            {
                id: 'orders',
                label: 'nav.orders',
                path: '/admin/subscriptions/orders',
                permission: 'orders:read',
                icon: ICONS.receipt,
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
        path: '/admin/idc/instances',
        icon: ['M4 5.5h16v5H4ZM4 14h16v5H4Z', 'M7.5 8h.01M7.5 16.5h.01', 'M12 10.5v3.5'],
        children: [
            {
                id: 'instances',
                label: 'nav.idc.instances',
                path: '/admin/idc/instances',
                permission: 'idc:read',
                icon: ICONS.server,
            },
            {
                id: 'products',
                label: 'nav.idc.products',
                path: '/admin/idc/products',
                permission: 'idc:read',
                icon: ICONS.box,
            },
            {
                id: 'orders',
                label: 'nav.idc.orders',
                path: '/admin/idc/orders',
                permission: 'idc:read',
                icon: ICONS.receipt,
            },
            {
                id: 'images',
                label: 'nav.idc.images',
                path: '/admin/idc/images',
                permission: 'idc:read',
                icon: ICONS.disc,
            },
            {
                id: 'pools',
                label: 'nav.idc.pools',
                path: '/admin/idc/pools',
                permission: 'idc:read',
                icon: ICONS.globe,
            },
            {
                id: 'clusters',
                label: 'nav.idc.clusters',
                path: '/admin/idc/clusters',
                permission: 'idc:read',
                icon: ICONS.nodes,
            },
        ],
    },
    {
        id: 'system',
        label: 'nav.system',
        hint: 'nav.system.hint',
        path: '/admin/system/settings',
        icon: [
            'M12 14.8a2.8 2.8 0 1 0 0-5.6 2.8 2.8 0 0 0 0 5.6Z',
            'M10.3 3.5h3.4l.5 2.3 1.6.9 2.2-.8 1.7 2.9-1.7 1.6v1.8l1.7 1.6-1.7 2.9-2.2-.8-1.6.9-.5 2.3h-3.4l-.5-2.3-1.6-.9-2.2.8-1.7-2.9 1.7-1.6v-1.8L4.3 8.8 6 5.9l2.2.8 1.6-.9Z',
        ],
        children: [
            {
                id: 'settings',
                label: 'nav.settings',
                path: '/admin/system/settings',
                permission: 'system:read',
                icon: ICONS.settings,
            },
            {
                id: 'faqs',
                label: 'nav.faqs',
                path: '/admin/system/faqs',
                permission: 'faqs:read',
                icon: ICONS.question,
            },
            {
                id: 'announcements',
                label: 'nav.announcements',
                path: '/admin/system/announcements',
                permission: 'announcements:read',
                icon: ICONS.megaphone,
            },
            {
                id: 'mail',
                label: 'nav.mail',
                path: '/admin/system/mail',
                permission: 'mail:read',
                icon: ICONS.mail,
            },
            {
                id: 'permissions',
                label: 'nav.permissions',
                path: '/admin/system/permissions',
                permission: 'groups:read',
                icon: ICONS.shield,
            },
        ],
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
