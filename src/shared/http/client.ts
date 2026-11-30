export async function httpRequest<T>(url: string, init?: RequestInit): Promise<T> {
    const res = await fetch(url, {
        headers: {
            'Content-Type': 'application/json',
            ...(init?.headers ?? {}),
        },
        ...init,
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
        throw new Error(errMsg)
    }
    return data as T
}
