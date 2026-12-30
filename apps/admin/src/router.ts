import type { RouteLocationNormalized, RouteLocationRaw, RouteRecordRaw, Router } from 'vue-router'
import type { AuthUserView } from '@thorn/api/models'
import { t } from '@thorn/i18n'
import { isAdminPath, isSafeInternalPath } from '@thorn/shared/navigation'
import { page } from '@thorn/shared/startApp'
import { useToast } from '@thorn/ui/useToast'
import { visibleModules } from './constants/modules'

declare module 'vue-router' {
    interface RouteMeta {
        module?: string
        child?: string
        permission?: string
    }
}

/** 侧栏顺序里第一个有权限的页面；一个都没有时是说明页 */
export function firstAllowedAdminPath(user: AuthUserView): string {
    const first = visibleModules((code) => user.effective_permissions.includes(code))[0]
    return first ? (first.children[0]?.path ?? first.path) : '/admin/no-access'
}

const AdminLayout = page(() => import('./layout/AdminLayout.vue'))
const LoginView = page(() => import('./views/LoginView.vue'))
const DashboardView = page(() => import('./views/DashboardView.vue'))
const DashboardOverviewView = page(() => import('./views/DashboardOverviewView.vue'))
const GatewayView = page(() => import('./views/GatewayView.vue'))
const InstancesView = page(() => import('./views/idc/InstancesView.vue'))
const ConsoleView = page(() => import('./views/idc/ConsoleView.vue'))
const ProductsView = page(() => import('./views/idc/ProductsView.vue'))
const IdcOrdersView = page(() => import('./views/idc/IdcOrdersView.vue'))
const ImagesView = page(() => import('./views/idc/ImagesView.vue'))
const PoolsView = page(() => import('./views/idc/PoolsView.vue'))
const ClustersView = page(() => import('./views/idc/ClustersView.vue'))
const NoAccessView = page(() => import('./views/NoAccessView.vue'))
const AnnouncementsView = page(() => import('./views/system/AnnouncementsView.vue'))
const FaqsView = page(() => import('./views/system/FaqsView.vue'))
const MailView = page(() => import('./views/system/MailView.vue'))
const SubscriptionsView = page(() => import('./views/subscriptions/SubscriptionsView.vue'))
const TicketsView = page(() => import('./views/users/TicketsView.vue'))
const UsersView = page(() => import('./views/users/UsersView.vue'))
const PermissionsView = page(() => import('./views/users/PermissionsView.vue'))
const SettingsView = page(() => import('./views/users/SettingsView.vue'))

export const routes: RouteRecordRaw[] = [
    { path: '/admin/login', name: 'admin-login', component: LoginView },
    {
        path: '/admin',
        component: AdminLayout,
        children: [
            // 后台首页：跳到第一个有权限的页面（在路由守卫里处理）
            { path: '', name: 'admin-home', component: NoAccessView },
            {
                path: 'no-access',
                name: 'admin-no-access',
                component: NoAccessView,
            },
            {
                path: 'dashboard',
                name: 'admin-dashboard',
                component: DashboardOverviewView,
                meta: { module: 'dashboard', child: '', permission: 'dashboard:read' },
            },
            {
                path: 'nodes',
                redirect: '/admin/nodes/machines',
            },
            {
                path: 'nodes/machines',
                name: 'admin-machines',
                component: DashboardView,
                meta: { module: 'nodes', child: 'machines', permission: 'machines:read' },
            },
            {
                path: 'nodes/nodes',
                name: 'admin-nodes',
                component: DashboardView,
                meta: { module: 'nodes', child: 'nodes', permission: 'nodes:read' },
            },
            {
                path: 'nodes/logs',
                name: 'admin-logs',
                component: DashboardView,
                meta: { module: 'nodes', child: 'logs', permission: 'logs:read' },
            },
            {
                path: 'subscriptions',
                redirect: '/admin/subscriptions/endpoints',
            },
            {
                path: 'subscriptions/endpoints',
                name: 'admin-sub-endpoints',
                component: SubscriptionsView,
                meta: { module: 'subscriptions', child: 'endpoints', permission: 'endpoints:read' },
            },
            {
                path: 'subscriptions/plans',
                name: 'admin-sub-plans',
                component: SubscriptionsView,
                meta: { module: 'subscriptions', child: 'plans', permission: 'plans:read' },
            },
            {
                path: 'subscriptions/gifts',
                name: 'admin-sub-gifts',
                component: SubscriptionsView,
                meta: { module: 'subscriptions', child: 'gifts', permission: 'coupons:read' },
            },
            // 优惠码已并入礼品卡
            { path: 'subscriptions/coupons', redirect: '/admin/subscriptions/gifts' },
            {
                path: 'subscriptions/orders',
                name: 'admin-sub-orders',
                component: SubscriptionsView,
                meta: { module: 'subscriptions', child: 'orders', permission: 'orders:read' },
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
                meta: { module: 'users', child: 'list', permission: 'users:read' },
            },
            {
                path: 'users/tickets',
                name: 'admin-tickets',
                component: TicketsView,
                meta: { module: 'users', child: 'tickets', permission: 'tickets:read' },
            },
            {
                path: 'system',
                redirect: '/admin/system/settings',
            },
            {
                path: 'system/settings',
                name: 'admin-settings',
                component: SettingsView,
                meta: { module: 'system', child: 'settings', permission: 'system:read' },
            },
            {
                path: 'system/faqs',
                name: 'admin-faqs',
                component: FaqsView,
                meta: { module: 'system', child: 'faqs', permission: 'faqs:read' },
            },
            {
                path: 'system/announcements',
                name: 'admin-announcements',
                component: AnnouncementsView,
                meta: { module: 'system', child: 'announcements', permission: 'announcements:read' },
            },
            {
                path: 'system/mail',
                name: 'admin-mail',
                component: MailView,
                meta: { module: 'system', child: 'mail', permission: 'mail:read' },
            },
            {
                path: 'system/permissions',
                name: 'admin-permissions',
                component: PermissionsView,
                meta: { module: 'system', child: 'permissions', permission: 'groups:read' },
            },
            // 旧地址：系统设置与权限管理移到了系统管理下，权限组早已并入权限管理
            { path: 'users/settings', redirect: '/admin/system/settings' },
            { path: 'users/permissions', redirect: (to) => ({ path: '/admin/system/permissions', query: to.query }) },
            { path: 'users/groups', redirect: '/admin/system/permissions' },
            {
                path: 'gateway',
                name: 'admin-gateway',
                component: GatewayView,
                meta: { module: 'gateway', child: '', permission: 'gateway:read' },
            },
            { path: 'idc', redirect: '/admin/idc/instances' },
            {
                path: 'idc/instances',
                name: 'admin-idc-instances',
                component: InstancesView,
                meta: { module: 'idc', child: 'instances', permission: 'idc:read' },
            },
            {
                path: 'idc/products',
                name: 'admin-idc-products',
                component: ProductsView,
                meta: { module: 'idc', child: 'products', permission: 'idc:read' },
            },
            {
                path: 'idc/orders',
                name: 'admin-idc-orders',
                component: IdcOrdersView,
                meta: { module: 'idc', child: 'orders', permission: 'idc:read' },
            },
            {
                path: 'idc/images',
                name: 'admin-idc-images',
                component: ImagesView,
                meta: { module: 'idc', child: 'images', permission: 'idc:read' },
            },
            {
                path: 'idc/pools',
                name: 'admin-idc-pools',
                component: PoolsView,
                meta: { module: 'idc', child: 'pools', permission: 'idc:read' },
            },
            {
                path: 'idc/clusters',
                name: 'admin-idc-clusters',
                component: ClustersView,
                meta: { module: 'idc', child: 'clusters', permission: 'idc:read' },
            },
        ],
    },
    // 云主机的控制台占满整个窗口，不要侧栏
    {
        path: '/admin/idc/instances/:id/console',
        name: 'admin-idc-console',
        component: ConsoleView,
        props: true,
        meta: { permission: 'idc:update' },
    },
    // 没有这个页面就回后台首页；不在 /admin 下的会换到前台应用
    {
        path: '/:pathMatch(.*)*',
        component: NoAccessView,
        beforeEnter: () => '/admin',
    },
]

/** 要求有后台权限，并且是从后台登录页登录的 */
export function guard(to: RouteLocationNormalized, user: AuthUserView | null): true | RouteLocationRaw {
    const { pushToast } = useToast()

    if (to.name === 'admin-login') {
        if (!user?.can_access_admin || user.session_scope !== 'admin') return true
        const raw = to.query.redirect
        const back = isSafeInternalPath(raw) && isAdminPath(raw) && !raw.startsWith('/admin/login')
        return back ? raw : firstAllowedAdminPath(user)
    }

    if (!user) return { name: 'admin-login', query: { redirect: to.fullPath } }
    if (!user.can_access_admin) {
        pushToast('error', t('auth.route.adminOnly'))
        return user.can_access_portal ? '/portal' : '/login'
    }
    if (user.session_scope !== 'admin') {
        pushToast('info', t('auth.route.needAdminLogin'))
        return { name: 'admin-login', query: { redirect: to.fullPath } }
    }
    const first = firstAllowedAdminPath(user)
    if (to.name === 'admin-home') return first
    if (to.name === 'admin-no-access' && first !== to.path) return first
    const needed = to.meta.permission
    if (needed && !user.effective_permissions.includes(needed) && first !== to.path) {
        pushToast('warning', t('auth.route.missingPerm', { perm: needed }))
        return first
    }
    return true
}

export function nextPages(path: string, router: Router): string[] {
    if (path === '/admin/login') return ['/admin/dashboard']
    return router.getRoutes().flatMap((r) => (r.path.startsWith('/admin/') && !r.path.includes(':') && !r.redirect ? r.path : []))
}
