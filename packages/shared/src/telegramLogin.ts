/**
 * Telegram 登录（https://core.telegram.org/widgets/login）。
 * 只用官方脚本的 Telegram.Login.auth：由我们自己的按钮打开授权窗口，用户确认后拿到
 * Telegram 签名过的用户数据，验签在服务端。机器人要先用 @BotFather 的 /setdomain 设好面板域名。
 */
const SCRIPT = 'https://telegram.org/js/telegram-widget.js?22'

interface TelegramLoginApi {
    auth(
        options: { bot_id: string; request_access?: 'write'; lang?: string },
        done: (data: Record<string, unknown> | false) => void,
    ): void
}

const api = () => (window as unknown as { Telegram?: { Login?: TelegramLoginApi } }).Telegram?.Login

let loading: Promise<TelegramLoginApi> | null = null

/**
 * 加载官方脚本。按钮出现时就要先调用一次：等点击之后才下载的话，
 * 浏览器可能不再认为弹窗是用户点出来的，会拦截。
 */
export function loadTelegram(): Promise<TelegramLoginApi> {
    loading ??= new Promise<TelegramLoginApi>((resolve, reject) => {
        const script = document.createElement('script')
        const fail = () => {
            script.remove()
            loading = null // 下次点击时重试
            reject(new Error('无法连接 Telegram，请检查网络后重试'))
        }
        script.async = true
        script.src = SCRIPT
        script.onload = () => {
            const login = api()
            if (login) resolve(login)
            else fail()
        }
        script.onerror = fail
        document.head.appendChild(script)
    })
    return loading
}

/** 打开 Telegram 授权窗口；用户取消或关掉窗口时返回 null */
export async function telegramAuth(botId: string, lang: string): Promise<Record<string, unknown> | null> {
    const login = await loadTelegram()
    return new Promise((resolve) => {
        login.auth({ bot_id: botId, request_access: 'write', lang }, (data) => resolve(data || null))
    })
}
