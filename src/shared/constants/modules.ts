export interface ModuleChild {
    id: string
    label: string
}

export interface ModuleMeta {
    id: string
    label: string
    /** 模块栏 hover 提示，一句话说明这个模块管什么 */
    hint: string
    /** hash 路由地址 */
    path: string
    /** 24×24 viewBox 的图标路径，统一 stroke 线条 */
    icon: string[]
    /** 二级页面。为空表示这个模块还没拆子项，模块栏不显示下拉箭头。 */
    children: ModuleChild[]
}

/**
 * 产品级模块。新增模块只需在这里加一项，并在 App.vue 的视图表里登记组件；
 * 给 children 加一项，模块栏的下拉里就会自动出现对应子项。
 * 强调色不按模块区分：琥珀只表示主操作与选中，其余颜色只表示状态。
 */
export const MODULES: ModuleMeta[] = [
    {
        id: 'nodes',
        label: '代理节点',
        hint: 'Rose Agent 接入、节点配置与实时下发',
        path: '#/nodes',
        icon: [
            'M12 4.5a2.2 2.2 0 1 1 0 4.4 2.2 2.2 0 0 1 0-4.4Z',
            'M5.5 15.1a2.2 2.2 0 1 1 0 4.4 2.2 2.2 0 0 1 0-4.4Z',
            'M18.5 15.1a2.2 2.2 0 1 1 0 4.4 2.2 2.2 0 0 1 0-4.4Z',
            'M12 8.9v2.2M10.4 11.9 6.9 14.6M13.6 11.9l3.5 2.7',
        ],
        children: [
            { id: 'machines', label: '机器管理' },
            { id: 'nodes', label: '节点管理' },
            { id: 'logs', label: '下发日志' },
        ],
    },
    {
        id: 'gateway',
        label: 'AI 网关',
        hint: '模型路由、密钥与用量策略',
        path: '#/gateway',
        icon: [
            'M12 3.5l1.9 5.6 5.6 1.9-5.6 1.9L12 18.5l-1.9-5.6L4.5 11l5.6-1.9Z',
            'M18.5 16.5l.7 2 2 .7-2 .7-.7 2-.7-2-2-.7 2-.7Z',
        ],
        children: [],
    },
    {
        id: 'idc',
        label: 'IDC 机房',
        hint: '机柜、带宽与上架资源',
        path: '#/idc',
        icon: ['M4 5.5h16v5H4ZM4 14h16v5H4Z', 'M7.5 8h.01M7.5 16.5h.01', 'M12 10.5v3.5'],
        children: [],
    },
]

export const DEFAULT_MODULE_ID = MODULES[0].id
export const DEFAULT_CHILD_ID = MODULES[0].children[0]?.id ?? ''

export function findModule(id: string): ModuleMeta | undefined {
    return MODULES.find((m) => m.id === id)
}

export function findChild(moduleId: string, childId: string): ModuleChild | undefined {
    return findModule(moduleId)?.children.find((c) => c.id === childId)
}
