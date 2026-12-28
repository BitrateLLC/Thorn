/** 只接受站内路径；`//evil.com` 这样的会跳到别的网站 */
export function isSafeInternalPath(path: unknown): path is string {
    return typeof path === 'string' && path.startsWith('/') && !path.startsWith('//') && !path.includes('\\')
}

/** 管理后台是另一个应用，它的页面都在 /admin 下 */
export const isAdminPath = (path: string) => /^\/admin(\/|$)/.test(path)
