/** 原子权限分类：显示名称与排列顺序 */
export const PERMISSION_CATEGORIES: Record<string, string> = {
    access: '访问控制',
    iam: '用户与权限',
    infrastructure: '基础设施',
    subscription: '订阅与线路',
    custom: '自定义权限',
}

const CATEGORY_ORDER = Object.keys(PERMISSION_CATEGORIES)

export function permissionCategoryLabel(category: string): string {
    return PERMISSION_CATEGORIES[category] ?? category
}

/** 按分类分组，已知分类按固定顺序在前，其余按名称排在后面 */
export function groupByCategory<T extends { category: string }>(items: T[]): [string, T[]][] {
    const map = new Map<string, T[]>()
    for (const item of items) {
        const list = map.get(item.category) ?? []
        list.push(item)
        map.set(item.category, list)
    }
    const rank = (c: string) => {
        const i = CATEGORY_ORDER.indexOf(c)
        return i === -1 ? CATEGORY_ORDER.length : i
    }
    return Array.from(map.entries()).sort(([a], [b]) => rank(a) - rank(b) || a.localeCompare(b))
}
