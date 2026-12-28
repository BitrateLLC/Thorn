import { onBeforeUnmount, onMounted } from 'vue'
import { HttpError, readEvents } from '@thorn/api/client'

/** 服务端推送的变化种类，和后端 shared/live.rs 对应 */
export type LiveTopic = 'machines' | 'metrics' | 'nodes' | 'logs' | 'upgrades' | 'idc'

const RETRY_MIN_MS = 1000
const RETRY_MAX_MS = 30_000
/** 连上后撑过这么久才算稳定；有的代理很快就掐断长连接，那样重连要越来越慢 */
const STABLE_MS = 60_000

/**
 * 页面显示期间保持一条推送连接，有变化时调用 onChange；切到别的标签页就断开。
 * onSync 表示「可能漏了变化，全部重读」：刚连上时，以及连不上时每次重试（最慢 30 秒一次）。
 */
export function useLiveEvents(
    onChange: (topics: LiveTopic[]) => void,
    onSync: () => void,
    url = '/api/v1/events',
) {
    let connection: AbortController | null = null

    async function run(signal: AbortSignal) {
        let retry = RETRY_MIN_MS
        while (!signal.aborted) {
            let openedAt = 0
            // 有的代理会攒着推送不放：连接迟迟没动静就先读一次，不让页面空着
            const impatient = window.setTimeout(onSync, 1500)
            try {
                await readEvents(url, signal, ({ type, data }) => {
                    if (type === 'open') {
                        openedAt = Date.now()
                        window.clearTimeout(impatient)
                        onSync()
                    } else onChange(JSON.parse(data) as LiveTopic[])
                })
            } catch (err) {
                if (signal.aborted) return
                // 登录失效或没有权限，重试也没用
                if (err instanceof HttpError && (err.status === 401 || err.status === 403)) return
            } finally {
                window.clearTimeout(impatient)
            }
            if (signal.aborted) return
            // 访问令牌到期时服务端会断开，马上重连就好；连上后会全部重读
            if (openedAt === 0) onSync()
            else if (Date.now() - openedAt > STABLE_MS) retry = RETRY_MIN_MS
            await new Promise((resolve) => window.setTimeout(resolve, retry))
            retry = Math.min(retry * 2, RETRY_MAX_MS)
        }
    }

    function follow() {
        const visible = document.visibilityState === 'visible'
        if (visible && !connection) {
            connection = new AbortController()
            void run(connection.signal)
        } else if (!visible) stop()
    }
    function stop() {
        connection?.abort()
        connection = null
    }

    onMounted(() => {
        follow()
        document.addEventListener('visibilitychange', follow)
    })
    onBeforeUnmount(() => {
        document.removeEventListener('visibilitychange', follow)
        stop()
    })
}
