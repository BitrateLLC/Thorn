/**
 * Cloudflare Turnstile 人机验证（https://developers.cloudflare.com/turnstile/）。
 * 页面上放一个 TurnstileWidget；登录（含第三方登录）、注册和发验证码的请求用 captchaHeaders 带上它的结果。
 */
const SCRIPT = 'https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit'

export interface TurnstileApi {
    render(el: HTMLElement, options: Record<string, unknown>): string | undefined
    reset(id: string): void
    remove(id: string): void
}

const api = () => (window as unknown as { turnstile?: TurnstileApi }).turnstile

let loading: Promise<TurnstileApi> | null = null

export function loadTurnstile(): Promise<TurnstileApi> {
    loading ??= new Promise<TurnstileApi>((resolve, reject) => {
        const script = document.createElement('script')
        const fail = () => {
            script.remove()
            loading = null // 下次再试
            reject(new Error('turnstile script failed to load'))
        }
        script.async = true
        script.src = SCRIPT
        script.onload = () => {
            const turnstile = api()
            if (turnstile) resolve(turnstile)
            else fail()
        }
        script.onerror = fail
        document.head.appendChild(script)
    })
    return loading
}

/** 取一次验证结果；站点没开启时为空字符串，还没通过时抛出要显示的提示 */
type TakeToken = () => Promise<string>

let current: TakeToken | null = null

/** 当前页面的验证组件；返回的函数用来注销 */
export function provideCaptcha(take: TakeToken): () => void {
    current = take
    return () => {
        if (current === take) current = null
    }
}

export async function captchaHeaders(): Promise<Record<string, string>> {
    const token = await current?.()
    return token ? { 'X-Turnstile-Token': token } : {}
}
