import { createApp, type App } from 'vue'
import {
    createRouter,
    createWebHistory,
    loadRouteLocation,
    type RouteLocationNormalized,
    type RouteLocationRaw,
    type Router,
    type RouteRecordRaw,
} from 'vue-router'
import type { AuthUserView } from '@thorn/api/models'
import { setUnauthorizedHandler } from '@thorn/api/client'
import AppRoot from '@thorn/ui/AppRoot.vue'
import { restoreToasts, saveToasts } from '@thorn/ui/useToast'
import { clearAuthState, ensureAuthLoaded, ensureSetupState } from './useAuth'

export interface AppOptions {
    routes: RouteRecordRaw[]
    /** 这个网址归不归这个应用管；不归它管的由浏览器重新打开，换成另一个应用 */
    owns: (path: string) => boolean
    /** 打开页面前的检查：返回 true 放行，返回地址就改去那里 */
    guard: (to: RouteLocationNormalized, user: AuthUserView | null) => true | RouteLocationRaw
    /** 登录失效时去的登录页 */
    loginPath: string
    /** 不用登录也能停留的页面，登录失效时不离开 */
    signingIn: (path: string) => boolean
    /** 从 path 接下来可能会去的页面，空闲时先下载好 */
    nextPages: (path: string, router: Router) => string[]
    setup?: (app: App) => void
}

class PageLoadError extends Error {}

/** 打开时才下载的页面 */
export const page =
    <T>(load: () => Promise<T>) =>
    () =>
        load().catch((cause: unknown) => {
            throw new PageLoadError('page failed to load', { cause })
        })

export function startApp(options: AppOptions) {
    const router = createRouter({ history: createWebHistory(), routes: options.routes })

    router.beforeEach(async (to) => {
        if (!options.owns(to.path)) {
            // 地址栏已经是这个网址，说明服务端给错了应用：再打开一次还是这里，回首页
            if (to.path === window.location.pathname) return options.owns('/') ? '/' : options.loginPath
            saveToasts()
            window.location.assign(to.fullPath)
            return false
        }
        // 面板还没有任何账户时，所有页面都先进入初始化向导；初始化完成后向导页不再可达。
        const [needsSetup, user] = await Promise.all([ensureSetupState(), ensureAuthLoaded()])
        if (needsSetup) return to.path === '/setup' ? true : '/setup'
        return options.guard(to, user)
    })

    // 面板升级后，之前打开的标签页还在找旧文件：重新打开要去的页面。
    // 第一次打开就失败的不管，否则会一直刷新
    router.onError((err, to) => {
        if (err instanceof PageLoadError && router.currentRoute.value.matched.length > 0) {
            window.location.assign(to.fullPath)
        }
    })

    setUnauthorizedHandler(() => {
        clearAuthState()
        // 第一次打开页面时还没有当前路由，去哪由上面的检查决定
        const { matched, path, fullPath } = router.currentRoute.value
        if (matched.length === 0 || options.signingIn(path)) return
        void router.replace({ path: options.loginPath, query: { redirect: fullPath } })
    })

    /** 先下载好一个页面；失败了等真正打开时再说 */
    const preload = (path: string) => void loadRouteLocation(router.resolve(path)).catch(() => {})

    // 页面显示出来、空闲一会儿后再下载，不和当前页面抢网络
    let timer = 0
    router.afterEach((to) => {
        window.clearTimeout(timer)
        timer = window.setTimeout(() => options.nextPages(to.path, router).forEach(preload), 2000)
    })

    // 直接打开某个页面时，它的文件和登录状态同时请求
    preload(window.location.pathname)

    const app = createApp(AppRoot)
    options.setup?.(app)
    app.use(router).mount('#app')
    restoreToasts()
}

