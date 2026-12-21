import { ref } from 'vue'
import type { AuthUserView } from '../shared/api/models'
import {
    type PublicProvider,
    type SigninReply,
    type SigninTarget,
    isSession,
    needsSecondFactor,
    signinApi,
} from '../shared/api/modules/signin'
import { getPasskey, isCancelled } from '../shared/webauthn'
import { applySession } from './useAuth'

/** 第三方登录跳转回来后，回调页要知道去哪儿 */
const RETURN_KEY = 'thorn.signin.return'

export interface SigninReturn {
    /** 登录：回到哪个入口；绑定：回到哪个页面 */
    kind: 'login' | 'link'
    target: SigninTarget
    /** 登录成功后要去的页面（登录页的 ?redirect=），或绑定完回到的页面 */
    path?: string
}

export function rememberReturn(r: SigninReturn) {
    try {
        sessionStorage.setItem(RETURN_KEY, JSON.stringify(r))
    } catch {
        // 隐私模式下存不了：回调页按默认去处处理
    }
}

export function takeReturn(): SigninReturn | null {
    try {
        const raw = sessionStorage.getItem(RETURN_KEY)
        sessionStorage.removeItem(RETURN_KEY)
        return raw ? (JSON.parse(raw) as SigninReturn) : null
    } catch {
        return null
    }
}

/**
 * 一个登录页的登录状态：各种登录方式的回答都交给 handle，
 * 拿到会话就调用 onSignedIn，要两步验证就记下票据等用户输入验证码。
 */
export function useSignin(target: SigninTarget, onSignedIn: (user: AuthUserView) => void) {
    const ticket = ref<string | null>(null)
    const busy = ref(false)

    function handle(reply: SigninReply) {
        if (needsSecondFactor(reply)) {
            ticket.value = reply.mfa_ticket
            return
        }
        if (isSession(reply)) {
            ticket.value = null
            applySession(reply)
            onSignedIn(reply.user)
        }
    }

    /** 跑一次登录请求；失败抛给调用方显示 */
    async function run(fn: () => Promise<SigninReply | null>) {
        busy.value = true
        try {
            const reply = await fn()
            if (reply) handle(reply)
        } finally {
            busy.value = false
        }
    }

    const password = (username: string, pw: string) =>
        run(() => signinApi.password({ username, password: pw, target }))

    const emailCode = (account: string, code: string) => run(() => signinApi.emailLogin({ account, code, target }))

    const secondFactor = (code: string) =>
        run(() => (ticket.value ? signinApi.secondFactor(ticket.value, code) : Promise.resolve(null)))

    /** 用户在系统弹窗里取消不算错误 */
    const passkey = () =>
        run(async () => {
            const opts = await signinApi.passkeyOptions()
            try {
                const assertion = await getPasskey(opts)
                return await signinApi.passkeyLogin({ ...assertion, challenge_id: opts.challenge_id, target })
            } catch (err) {
                if (isCancelled(err)) return null
                throw err
            }
        })

    /** 跳转型（OIDC、GitHub、Google）：去提供方登录，回来落到 /auth/callback */
    async function redirect(provider: PublicProvider, path?: string) {
        busy.value = true
        try {
            const start = await signinApi.externalStart(provider.code, target)
            if (!start.url) throw new Error('这个登录方式不需要跳转')
            rememberReturn({ kind: 'login', target, path })
            window.location.assign(start.url)
        } catch (err) {
            busy.value = false
            throw err
        }
    }

    /** 小组件型（Telegram）：页面上拿到签名数据后交给服务端 */
    const widget = (provider: PublicProvider, data: Record<string, unknown>) =>
        run(async () => {
            const start = await signinApi.externalStart(provider.code, target)
            return signinApi.externalWidget(provider.code, start.state, data)
        })

    function cancelSecondFactor() {
        ticket.value = null
    }

    return { ticket, busy, handle, password, emailCode, secondFactor, passkey, redirect, widget, cancelSecondFactor }
}

export type Signin = ReturnType<typeof useSignin>
