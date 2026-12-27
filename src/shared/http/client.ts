import type { AuthSessionView } from '../api/models'

/**
 * 登录后有两个令牌：
 * - 访问令牌：每个请求都带，几分钟就过期，只放在内存里；
 * - 刷新令牌：在脚本读不到的 Cookie 里，用来换新的访问令牌。
 */
let access: { token: string; renewAt: number } | null = null

/** 有没有登录过。只是个标记，省得没登录的访客每次打开页面都去试着刷新 */
const SIGNED_IN_KEY = 'thorn.signed_in'
/** 离过期还有这么久就先换新的 */
const RENEW_AHEAD_SECS = 30

export class HttpError extends Error {
    status: number
    constructor(status: number, message: string) {
        super(message)
        this.name = 'HttpError'
        this.status = status
    }
}

let sessionHandler: ((session: AuthSessionView) => void) | null = null
let unauthorizedHandler: (() => void) | null = null

/** 每次换到新的访问令牌时调用，附带最新的用户信息 */
export function setSessionHandler(fn: (session: AuthSessionView) => void) {
    sessionHandler = fn
}

/** 登录已失效、也换不到新令牌时调用 */
export function setUnauthorizedHandler(fn: (() => void) | null) {
    unauthorizedHandler = fn
}

export function maySignIn(): boolean {
    try {
        return access !== null || window.localStorage.getItem(SIGNED_IN_KEY) !== null
    } catch {
        return true // 读不了存储就直接问服务端
    }
}

export function setAccess(session: AuthSessionView | null) {
    access = session && {
        token: session.token,
        renewAt: Date.now() + (session.expires_in - RENEW_AHEAD_SECS) * 1000,
    }
    try {
        window.localStorage.removeItem('thorn_auth_token') // 旧版本把令牌存在这里
        if (session) window.localStorage.setItem(SIGNED_IN_KEY, '1')
        else window.localStorage.removeItem(SIGNED_IN_KEY)
    } catch {
        // 隐私模式下存不了
    }
}

/** 后端所有接口的统一格式；code 为 0 表示成功，出错时等于 HTTP 状态码 */
interface ApiReply<T> {
    code: number
    message: string
    data: T
}

async function read<T>(res: Response): Promise<T> {
    // 反向代理自己返回的错误页（如 502）不是这个格式
    const reply = (await res.json().catch(() => null)) as ApiReply<T> | null
    if (!res.ok || reply?.code !== 0) throw new HttpError(res.status, reply?.message || `HTTP ${res.status}`)
    return reply.data
}

let refreshing: Promise<AuthSessionView | null> | null = null

/** 换新的访问令牌；登录已失效时返回 null。同时有多个请求要换，只换一次 */
export function refreshSession(): Promise<AuthSessionView | null> {
    refreshing ??= fetch('/api/v1/auth/refresh', { method: 'POST' })
        .then((res) => read<AuthSessionView>(res))
        .then((session) => {
            setAccess(session)
            sessionHandler?.(session)
            return session
        })
        .catch((err: unknown) => {
            // 断网或服务端出错时登录还在，下次再试
            if (!(err instanceof HttpError) || err.status !== 401) throw err
            setAccess(null)
            return null
        })
        .finally(() => {
            refreshing = null
        })
    return refreshing
}

async function accessToken(): Promise<string | null> {
    if (access && Date.now() < access.renewAt) return access.token
    if (!maySignIn()) return null
    return (await refreshSession())?.token ?? null
}

/** 带上访问令牌请求；令牌失效时换新的再试一次 */
async function authorizedFetch(url: string, init: RequestInit): Promise<Response> {
    const send = (token: string | null) =>
        fetch(url, { ...init, headers: { ...init.headers, ...(token ? { Authorization: `Bearer ${token}` } : {}) } })
    const token = await accessToken()
    let res = await send(token)
    if (res.status === 401) {
        // 令牌被提前作废（比如服务端清理过）：换一个再试；期间别的请求已经换过就直接用
        const fresh = access && access.token !== token ? access.token : token && (await refreshSession())?.token
        if (fresh) res = await send(fresh)
        if (res.status === 401) unauthorizedHandler?.()
    }
    return res
}

/** 返回响应里的 data；出错时抛出带 message 的 HttpError */
export async function httpRequest<T>(url: string, init?: RequestInit & { skipAuth?: boolean }): Promise<T> {
    const { skipAuth, headers, ...rest } = init ?? {}
    const request = {
        ...rest,
        headers: { 'Content-Type': 'application/json', ...((headers as Record<string, string> | undefined) ?? {}) },
    }
    return read<T>(await (skipAuth ? fetch(url, request) : authorizedFetch(url, request)))
}

/** 逐条读服务端推送（SSE），直到连接断开。EventSource 带不了访问令牌，所以自己读 */
export async function readEvents(
    url: string,
    signal: AbortSignal,
    onEvent: (event: { type: string; data: string }) => void,
): Promise<void> {
    // 服务端每 15 秒至少发一次心跳；电脑休眠或换网络后，连接可能断了却没有任何提示
    const silence = new AbortController()
    let timer = 0
    const heard = () => {
        window.clearTimeout(timer)
        timer = window.setTimeout(() => silence.abort(), 45_000)
    }
    heard()
    try {
        const res = await authorizedFetch(url, { signal: AbortSignal.any([signal, silence.signal]) })
        if (!res.ok || !res.body) return void (await read(res))
        const reader = res.body.pipeThrough(new TextDecoderStream()).getReader()
        let rest = ''
        for (;;) {
            const { done, value } = await reader.read()
            if (done) return
            heard()
            const messages = (rest + value).split('\n\n')
            rest = messages.pop() ?? ''
            for (const message of messages) {
                const event = { type: 'message', data: '' }
                for (const line of message.split('\n')) {
                    if (line.startsWith('event:')) event.type = line.slice(6).trim()
                    else if (line.startsWith('data:')) event.data += line.slice(5).trim()
                }
                if (event.data) onEvent(event) // 没有内容的是心跳
            }
        }
    } finally {
        window.clearTimeout(timer)
    }
}
