import { computed, ref } from 'vue'
import type { AuthConfigView, AuthUserView, SetupReq } from '../shared/api/models'
import { authApi } from '../shared/api/modules/auth'
import { getStoredToken, setStoredToken, setUnauthorizedHandler } from '../shared/http/client'
import { resetPanelTrafficCache } from './usePanelStore'
import { setSiteName } from './useSite'

const user = ref<AuthUserView | null>(null)
const token = ref<string | null>(getStoredToken())
const initialized = ref(false)
let inflightLoad: Promise<AuthUserView | null> | null = null

/** 面板是否还在等待首次初始化；null 表示尚未查询。初始化完成后不会再变回 true。 */
const setupPending = ref<boolean | null>(null)
let authConfig: AuthConfigView | null = null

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
    token.value = null
    user.value = null
    initialized.value = true
    setStoredToken(null)
    resetPanelTrafficCache()
}

export async function ensureAuthLoaded(force = false): Promise<AuthUserView | null> {
    if (!force && initialized.value) return user.value
    if (!token.value) {
        user.value = null
        initialized.value = true
        return null
    }
    if (inflightLoad && !force) return inflightLoad
    inflightLoad = authApi
        .me()
        .then((me) => {
            user.value = me
            initialized.value = true
            return me
        })
        .catch(() => {
            clearAuthState()
            return null
        })
        .finally(() => {
            inflightLoad = null
        })
    return inflightLoad
}

export function useAuth() {
    const isAuthenticated = computed(() => Boolean(token.value && user.value))
    const canAccessAdmin = computed(() => Boolean(user.value?.can_access_admin))
    const hasAdminSession = computed(() =>
        Boolean(user.value?.can_access_admin && user.value?.session_scope === 'admin'),
    )
    const canAccessPortal = computed(() => Boolean(user.value?.can_access_portal))

    function hasPermission(code: string): boolean {
        return user.value?.effective_permissions.includes(code) ?? false
    }

    async function login(username: string, password: string, target: 'portal' | 'admin') {
        const res = await authApi.login({ username, password, target })
        resetPanelTrafficCache()
        token.value = res.token
        user.value = res.user
        initialized.value = true
        setStoredToken(res.token)
        return res
    }

    async function register(payload: {
        username: string
        display_name: string
        email: string
        password: string
        email_code?: string
    }) {
        const res = await authApi.register(payload)
        resetPanelTrafficCache()
        token.value = res.token
        user.value = res.user
        initialized.value = true
        setStoredToken(res.token)
        return res
    }

    async function setup(payload: SetupReq) {
        const res = await authApi.setup(payload)
        resetPanelTrafficCache()
        token.value = res.token
        user.value = res.user
        initialized.value = true
        setupPending.value = false
        setStoredToken(res.token)
        return res
    }

    async function logout() {
        try {
            if (token.value) await authApi.logout()
        } catch {
            // ignore network errors on logout
        } finally {
            clearAuthState()
        }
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
        token,
        initialized,
        isAuthenticated,
        canAccessAdmin,
        hasAdminSession,
        canAccessPortal,
        hasPermission,
        ensureAuthLoaded,
        login,
        register,
        setup,
        logout,
        updateProfile,
        clearAuthState,
        setUnauthorizedHandler,
    }
}
