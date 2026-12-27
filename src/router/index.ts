import { createRouter, createWebHistory, type RouteRecordRaw } from 'vue-router'
import { ensureAuthLoaded, ensureSetupState } from '../composables/useAuth'
import { useToast } from '../composables/useToast'
import { t } from '../i18n'
import type { AuthUserView } from '../shared/api/models'
import { visibleModules } from '../shared/constants/modules'
import AdminLayout from '../views/admin/AdminLayout.vue'
import AdminLoginView from '../views/auth/AdminLoginView.vue'
import AuthCallbackView from '../views/auth/AuthCallbackView.vue'
import PortalLoginView from '../views/auth/PortalLoginView.vue'
import SetupView from '../views/auth/SetupView.vue'
import UnsubscribeView from '../views/auth/UnsubscribeView.vue'
import DashboardView from '../views/DashboardView.vue'
import DashboardOverviewView from '../views/DashboardOverviewView.vue'
import GatewayView from '../views/GatewayView.vue'
import HomeView from '../views/HomeView.vue'
import IdcView from '../views/IdcView.vue'
import NoAccessView from '../views/admin/NoAccessView.vue'
import PortalView from '../views/portal/PortalView.vue'
import AnnouncementsView from '../views/system/AnnouncementsView.vue'
import FaqsView from '../views/system/FaqsView.vue'
import MailView from '../views/system/MailView.vue'
import SubscriptionsView from '../views/subscriptions/SubscriptionsView.vue'
import TicketsView from '../views/users/TicketsView.vue'
import UsersView from '../views/users/UsersView.vue'
import PermissionsView from '../views/users/PermissionsView.vue'
import SettingsView from '../views/users/SettingsView.vue'

declare module 'vue-router' {
    interface RouteMeta {
        area?: 'portal' | 'admin'
        requiresAuth?: boolean
        requiresAdmin?: boolean
        guestOnly?: boolean
        module?: string
        child?: string
        permission?: string
    }
}

/** Rejects open-redirect and protocol-relative URLs like `//evil.com`. */
export function isSafeInternalPath(path: unknown): path is string {
    return typeof path === 'string' && path.startsWith('/') && !path.startsWith('//') && !path.includes('\\')
}

/** First admin page in sidebar order the user may view; a notice page when there is none. */
export function firstAllowedAdminPath(user: AuthUserView): string {
    const first = visibleModules((code) => user.effective_permissions.includes(code))[0]
    return first ? (first.children[0]?.path ?? first.path) : '/admin/no-access'
}

const routes: RouteRecordRaw[] = [
    // 产品首页（公开）
    {
        path: '/',
        name: 'home',
        component: HomeView,
    },
    // 前台登录 / 注册：同一个页面，两个网址
    {
        path: '/login',
        name: 'portal-login',
        component: PortalLoginView,
        meta: { area: 'portal', guestOnly: true },
        // 以前的注册链接是 /login?mode=register
        beforeEnter: (to) =>
            to.query.mode === 'register'
                ? { name: 'portal-register', query: { ...to.query, mode: undefined }, replace: true }
                : true,
    },
    {
        path: '/register',
        name: 'portal-register',
        component: PortalLoginView,
        meta: { area: 'portal', guestOnly: true },
    },
    // 前台用户门户
    {
        path: '/portal',
        name: 'portal-home',
        component: PortalView,
        meta: { area: 'portal', requiresAuth: true },
    },
    // 第三方登录跳回来的落地页
    {
        path: '/auth/callback',
        name: 'auth-callback',
        component: AuthCallbackView,
    },
    // 群发邮件里的退订链接
    {
        path: '/unsubscribe/:token',
        name: 'unsubscribe',
        component: UnsubscribeView,
    },
    // 首次启动：创建第一个管理员
    {
        path: '/setup',
        name: 'setup',
        component: SetupView,
    },
    // 后台管理员专用登录页
    {
        path: '/admin/login',
        name: 'admin-login',
        component: AdminLoginView,
        meta: { area: 'admin' },
    },
    // 后台控制台（要求管理员权限组 + admin 作用域会话 + PBAC admin:read）
    {
        path: '/admin',
        component: AdminLayout,
        meta: { area: 'admin', requiresAuth: true, requiresAdmin: true },
        children: [
            // 后台首页：跳到第一个有权限的页面（在路由守卫里处理）
            { path: '', name: 'admin-home', component: NoAccessView, meta: { area: 'admin' } },
            {
                path: 'no-access',
                name: 'admin-no-access',
                component: NoAccessView,
                meta: { area: 'admin' },
            },
            {
                path: 'dashboard',
                name: 'admin-dashboard',
                component: DashboardOverviewView,
                meta: { area: 'admin', module: 'dashboard', child: '', permission: 'dashboard:read' },
            },
            {
                path: 'nodes',
                redirect: '/admin/nodes/machines',
            },
            {
                path: 'nodes/machines',
                name: 'admin-machines',
                component: DashboardView,
                meta: { area: 'admin', module: 'nodes', child: 'machines', permission: 'machines:read' },
            },
            {
                path: 'nodes/nodes',
                name: 'admin-nodes',
                component: DashboardView,
                meta: { area: 'admin', module: 'nodes', child: 'nodes', permission: 'nodes:read' },
            },
            {
                path: 'nodes/logs',
                name: 'admin-logs',
                component: DashboardView,
                meta: { area: 'admin', module: 'nodes', child: 'logs', permission: 'logs:read' },
            },
            {
                path: 'subscriptions',
                redirect: '/admin/subscriptions/endpoints',
            },
            {
                path: 'subscriptions/endpoints',
                name: 'admin-sub-endpoints',
                component: SubscriptionsView,
                meta: { area: 'admin', module: 'subscriptions', child: 'endpoints', permission: 'endpoints:read' },
            },
            {
                path: 'subscriptions/plans',
                name: 'admin-sub-plans',
                component: SubscriptionsView,
                meta: { area: 'admin', module: 'subscriptions', child: 'plans', permission: 'plans:read' },
            },
            {
                path: 'subscriptions/coupons',
                name: 'admin-sub-coupons',
                component: SubscriptionsView,
                meta: { area: 'admin', module: 'subscriptions', child: 'coupons', permission: 'coupons:read' },
            },
            {
                path: 'subscriptions/orders',
                name: 'admin-sub-orders',
                component: SubscriptionsView,
                meta: { area: 'admin', module: 'subscriptions', child: 'orders', permission: 'orders:read' },
            },
            {
                // 用户订阅已并入订单管理
                path: 'subscriptions/users',
                redirect: { path: '/admin/subscriptions/orders', query: { view: 'subscriptions' } },
            },
            {
                // 模板管理已并入系统设置
                path: 'subscriptions/templates',
                redirect: '/admin/system/settings',
            },
            {
                path: 'users',
                redirect: '/admin/users/list',
            },
            {
                path: 'users/list',
                name: 'admin-users',
                component: UsersView,
                meta: { area: 'admin', module: 'users', child: 'list', permission: 'users:read' },
            },
            {
                path: 'users/tickets',
                name: 'admin-tickets',
                component: TicketsView,
                meta: { area: 'admin', module: 'users', child: 'tickets', permission: 'tickets:read' },
            },
            {
                path: 'system',
                redirect: '/admin/system/settings',
            },
            {
                path: 'system/settings',
                name: 'admin-settings',
                component: SettingsView,
                meta: { area: 'admin', module: 'system', child: 'settings', permission: 'system:read' },
            },
            {
                path: 'system/faqs',
                name: 'admin-faqs',
                component: FaqsView,
                meta: { area: 'admin', module: 'system', child: 'faqs', permission: 'faqs:read' },
            },
            {
                path: 'system/announcements',
                name: 'admin-announcements',
                component: AnnouncementsView,
                meta: { area: 'admin', module: 'system', child: 'announcements', permission: 'announcements:read' },
            },
            {
                path: 'system/mail',
                name: 'admin-mail',
                component: MailView,
                meta: { area: 'admin', module: 'system', child: 'mail', permission: 'mail:read' },
            },
            {
                path: 'system/permissions',
                name: 'admin-permissions',
                component: PermissionsView,
                meta: { area: 'admin', module: 'system', child: 'permissions', permission: 'groups:read' },
            },
            // 旧地址：系统设置与权限管理移到了系统管理下，权限组早已并入权限管理
            { path: 'users/settings', redirect: '/admin/system/settings' },
            { path: 'users/permissions', redirect: (to) => ({ path: '/admin/system/permissions', query: to.query }) },
            { path: 'users/groups', redirect: '/admin/system/permissions' },
            {
                path: 'gateway',
                name: 'admin-gateway',
                component: GatewayView,
                meta: { area: 'admin', module: 'gateway', child: '', permission: 'gateway:read' },
            },
            {
                path: 'idc',
                name: 'admin-idc',
                component: IdcView,
                meta: { area: 'admin', module: 'idc', child: '', permission: 'idc:read' },
            },
        ],
    },
    {
        path: '/:pathMatch(.*)*',
        redirect: '/',
    },
]

export const router = createRouter({
    history: createWebHistory(),
    routes,
})

router.beforeEach(async (to) => {
    // 面板还没有任何账户时，所有页面都先进入初始化向导；初始化完成后向导页不再可达。
    const needsSetup = await ensureSetupState()
    if (needsSetup) return to.name === 'setup' ? true : { name: 'setup' }
    if (to.name === 'setup') return { name: 'admin-login' }

    const user = await ensureAuthLoaded()
    const { pushToast } = useToast()

    const requiresAuth = to.matched.some((r) => r.meta.requiresAuth)
    const requiresAdmin = to.matched.some((r) => r.meta.requiresAdmin)
    const hasAdminSession = Boolean(user?.can_access_admin && user?.session_scope === 'admin')

    if ((to.name === 'portal-login' || to.name === 'portal-register') && user) {
        if (user.can_access_portal) return '/portal'
        if (hasAdminSession) return firstAllowedAdminPath(user)
        return true
    }

    if (to.name === 'admin-login' && hasAdminSession && user) {
        const raw = to.query.redirect
        if (isSafeInternalPath(raw) && raw.startsWith('/admin') && !raw.startsWith('/admin/login')) {
            return raw
        }
        return firstAllowedAdminPath(user)
    }

    if (requiresAdmin) {
        if (!user) {
            return { name: 'admin-login', query: { redirect: to.fullPath } }
        }
        if (!user.can_access_admin) {
            pushToast('error', t('auth.route.adminOnly'))
            return user.can_access_portal ? { name: 'portal-home' } : { name: 'portal-login' }
        }
        if (user.session_scope !== 'admin') {
            pushToast('info', t('auth.route.needAdminLogin'))
            return { name: 'admin-login', query: { redirect: to.fullPath } }
        }
        if (to.name === 'admin-home') return firstAllowedAdminPath(user)
        if (to.name === 'admin-no-access') {
            const first = firstAllowedAdminPath(user)
            if (first !== to.path) return first
        }
        const neededPerm = to.meta.permission
        if (neededPerm && !user.effective_permissions.includes(neededPerm)) {
            const fallback = firstAllowedAdminPath(user)
            if (fallback !== to.path) {
                pushToast('warning', t('auth.route.missingPerm', { perm: neededPerm }))
                return fallback
            }
        }
    } else if (requiresAuth) {
        if (!user) {
            return { name: 'portal-login', query: { redirect: to.fullPath } }
        }
        if (to.name === 'portal-home' && !user.can_access_portal) {
            if (hasAdminSession) {
                pushToast('warning', t('auth.route.noPortal'))
                return firstAllowedAdminPath(user)
            }
            pushToast('error', t('auth.route.noPortal'))
            return { name: 'admin-login' }
        }
    }

    return true
})
