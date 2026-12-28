import { computed, ref } from 'vue'
import type { AuthConfigView, AuthSessionView, AuthUserView, SetupReq } from '@thorn/api/models'
import { authApi } from '@thorn/api/auth'
import { maySignIn, refreshSession, setAccess, setSessionHandler, setUnauthorizedHandler } from '@thorn/api/client'
import { setSiteName } from '@thorn/i18n/site'

const user = ref<AuthUserView | null>(null)
const initialized = ref(false)

/** 面板是否还在等待首次初始化；null 表示尚未查询。初始化完成后不会再变回 true。 */
const setupPending = ref<boolean | null>(null)
let authConfig: AuthConfigView | null = null

const accountHandlers: (() => void)[] = []

/** 退出登录或换了账户时调用，用来清掉上一个账户的数据 */
export function onAccountChange(fn: () => void) {
    accountHandlers.push(fn)
}

const accountChanged = () => accountHandlers.forEach((fn) => fn())

/** 查询（并缓存）面板是否需要首次初始化。查询失败时不拦截导航。 */
export async function ensureSetupState(): Promise<boolean> {
    if (setupPending.value === false) return false
    try {
        authConfig = await authApi.getConfig()
        setupPending.value = authConfig.needs_setup
        setSiteName(authConfig.site_name)
    } catch {
        return false
    }
    return setupPending.value
}

export function getCachedAuthConfig(): AuthConfigView | null {
    return authConfig
}

/** 订阅链接的完整地址：设置了订阅域名就用它，否则用当前访问的地址 */
export function subscriptionUrl(path: string): string {
    return `${user.value?.sub_base || window.location.origin}${path}`
}

export function clearAuthState() {
    user.value = null
    initialized.value = true
    setAccess(null)
    accountChanged()
}

function showUser(next: AuthUserView) {
    // 别的标签页可能换了账户登录
    if (next.id !== user.value?.id || next.session_scope !== user.value.session_scope) accountChanged()
    user.value = next
    initialized.value = true
}

setSessionHandler((session) => showUser(session.user))

/** 任何一种登录方式拿到会话后都走这里 */
export function applySession(res: AuthSessionView) {
    setAccess(res)
    showUser(res.user)
}

/** 当前登录的用户；force 重新读取一次 */
export async function ensureAuthLoaded(force = false): Promise<AuthUserView | null> {
    if (!force && initialized.value) return user.value
    if (!maySignIn()) {
        clearAuthState()
        return null
    }
    try {
        if (force && user.value) showUser(await authApi.me())
        else if (!(await refreshSession())) clearAuthState()
    } catch {
        // 断网或服务端出错：不当作退出登录，下次再试
    }
    return user.value
}

export function useAuth() {
    const isAuthenticated = computed(() => Boolean(user.value))
    const canAccessAdmin = computed(() => Boolean(user.value?.can_access_admin))
    const hasAdminSession = computed(() =>
        Boolean(user.value?.can_access_admin && user.value?.session_scope === 'admin'),
    )
    const canAccessPortal = computed(() => Boolean(user.value?.can_access_portal))

    function hasPermission(code: string): boolean {
        return user.value?.effective_permissions.includes(code) ?? false
    }

    async function register(payload: {
        username: string
        display_name: string
        email: string
        password: string
        email_code?: string
    }) {
        const res = await authApi.register(payload)
        applySession(res)
        return res
    }

    async function setup(payload: SetupReq) {
        const res = await authApi.setup(payload)
        applySession(res)
        setupPending.value = false
        return res
    }

    async function logout() {
        // 刷新令牌在 Cookie 里，只有服务端能清掉：请求失败就是还没退出
        await authApi.logout()
        clearAuthState()
    }

    async function updateProfile(payload: {
        display_name: string
        email: string
        current_password?: string
        new_password?: string
        email_code?: string
    }) {
        const updated = await authApi.updateProfile(payload)
        user.value = updated
        return updated
    }

    return {
        user,
        initialized,
        isAuthenticated,
        canAccessAdmin,
        hasAdminSession,
        canAccessPortal,
        hasPermission,
        ensureAuthLoaded,
        register,
        setup,
        logout,
        updateProfile,
        clearAuthState,
        setUnauthorizedHandler,
    }
}
