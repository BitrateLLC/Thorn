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
    const text = await res.text()
    let data: unknown = null
    if (text) {
        try {
            data = JSON.parse(text)
        } catch {
            data = text
        }
    }
    if (!res.ok) {
        const errMsg =
            typeof data === 'object' && data !== null && 'error' in data
                ? String((data as { error: unknown }).error)
                : `HTTP ${res.status}`
        if (res.status === 401 && !init?.skipAuth && unauthorizedHandler) {
            unauthorizedHandler()
        }
        throw new HttpError(res.status, errMsg)
    }
    return data as T
}
