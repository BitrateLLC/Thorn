import type { RouteLocationNormalized, RouteLocationRaw, RouteRecordRaw } from 'vue-router'
import { maySignIn } from '@thorn/api/client'
import type { AuthUserView } from '@thorn/api/models'
import { t } from '@thorn/i18n'
import { page } from '@thorn/shared/startApp'
import { useToast } from '@thorn/ui/useToast'
// 首页跟主文件一起下载，少等一趟
import HomeView from './views/HomeView.vue'

const AuthCallbackView = page(() => import('./views/AuthCallbackView.vue'))
const ConsoleView = page(() => import('./views/ConsoleView.vue'))
const LoginView = page(() => import('./views/LoginView.vue'))
const PortalView = page(() => import('./views/PortalView.vue'))
const SetupView = page(() => import('./views/SetupView.vue'))
const UnsubscribeView = page(() => import('./views/UnsubscribeView.vue'))

export const routes: RouteRecordRaw[] = [
    { path: '/', name: 'home', component: HomeView },
    // 登录 / 注册：同一个页面，两个网址
    {
        path: '/login',
        name: 'login',
        component: LoginView,
        // 以前的注册链接是 /login?mode=register
        beforeEnter: (to) =>
            to.query.mode === 'register'
                ? { name: 'register', query: { ...to.query, mode: undefined }, replace: true }
                : true,
    },
    { path: '/register', name: 'register', component: LoginView },
    { path: '/portal', name: 'portal', component: PortalView },
    { path: '/portal/servers/:id/console', name: 'console', component: ConsoleView, props: true },
    // 第三方登录跳回来的落地页
    { path: '/auth/callback', name: 'auth-callback', component: AuthCallbackView },
    // 群发邮件里的退订链接
    { path: '/unsubscribe/:token', name: 'unsubscribe', component: UnsubscribeView },
    // 首次启动：创建第一个管理员
    { path: '/setup', name: 'setup', component: SetupView },
    { path: '/:pathMatch(.*)*', component: HomeView, beforeEnter: () => '/' },
]

export function guard(to: RouteLocationNormalized, user: AuthUserView | null): true | RouteLocationRaw {
    const { pushToast } = useToast()
    const hasAdminSession = Boolean(user?.can_access_admin && user.session_scope === 'admin')

    if (to.name === 'setup') return '/admin/login'
    if ((to.name === 'login' || to.name === 'register') && user) {
        if (user.can_access_portal) return '/portal'
        return hasAdminSession ? '/admin' : true
    }
    if (to.name === 'portal' || to.name === 'console') {
        if (!user) return { name: 'login', query: { redirect: to.fullPath } }
        if (!user.can_access_portal) {
            pushToast(hasAdminSession ? 'warning' : 'error', t('auth.route.noPortal'))
            return hasAdminSession ? '/admin' : '/admin/login'
        }
    }
    return true
}

export function nextPages(path: string): string[] {
    if (path === '/') return [maySignIn() ? '/portal' : '/login']
    return path === '/login' || path === '/register' ? ['/portal'] : []
}
