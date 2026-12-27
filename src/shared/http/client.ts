const TOKEN_STORAGE_KEY = 'thorn_auth_token'

export class HttpError extends Error {
    status: number
    constructor(status: number, message: string) {
        super(message)
        this.name = 'HttpError'
        this.status = status
    }
}

let unauthorizedHandler: (() => void) | null = null

export function setUnauthorizedHandler(fn: (() => void) | null) {
    unauthorizedHandler = fn
}

export function getStoredToken(): string | null {
    if (typeof window === 'undefined') return null
    try {
        return window.localStorage.getItem(TOKEN_STORAGE_KEY)
    } catch {
        return null
    }
}

export function setStoredToken(token: string | null) {
    if (typeof window === 'undefined') return
    try {
        if (token) window.localStorage.setItem(TOKEN_STORAGE_KEY, token)
        else window.localStorage.removeItem(TOKEN_STORAGE_KEY)
    } catch {
        // ignore storage failures in private browsing
    }
}

/** 后端所有接口的统一格式；code 为 0 表示成功，出错时等于 HTTP 状态码 */
interface ApiReply<T> {
    code: number
    message: string
    data: T
}

/** 返回响应里的 data；出错时抛出带 message 的 HttpError */
export async function httpRequest<T>(url: string, init?: RequestInit & { skipAuth?: boolean }): Promise<T> {
    const token = init?.skipAuth ? null : getStoredToken()
    const headers: Record<string, string> = {
        'Content-Type': 'application/json',
        ...(token ? { Authorization: `Bearer ${token}` } : {}),
        ...((init?.headers as Record<string, string> | undefined) ?? {}),
    }

    const res = await fetch(url, {
        ...init,
        headers,
    })
    // 反向代理自己返回的错误页（如 502）不是这个格式
    const reply = (await res.json().catch(() => null)) as ApiReply<T> | null
    if (!res.ok || reply?.code !== 0) {
        if (res.status === 401 && !init?.skipAuth && unauthorizedHandler) {
            unauthorizedHandler()
        }
        throw new HttpError(res.status, reply?.message || `HTTP ${res.status}`)
    }
    return reply.data
}
