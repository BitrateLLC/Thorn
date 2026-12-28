import { ref } from 'vue'
import { useLiveEvents } from '@thorn/shared/useLiveEvents'
import { useToast } from '@thorn/ui/useToast'

const text = (err: unknown) => (err instanceof Error ? err.message : String(err))

/** IDC 管理的页面：读数据、随推送刷新、执行改动 */
export function useIdcPage(load: () => Promise<void>) {
    const { pushToast } = useToast()
    const ready = ref(false)
    const busy = ref(false)
    let latest = Promise.resolve()

    async function read() {
        try {
            await load()
        } catch (err) {
            pushToast('error', text(err))
        } finally {
            ready.value = true
        }
    }
    /** 一次只读一轮，晚到的旧结果不会盖住新的 */
    const reload = () => (latest = latest.then(read))
    useLiveEvents((topics) => {
        if (topics.includes('idc')) void reload()
    }, reload)

    /** 执行一次改动，成功后提示并刷新 */
    async function run(action: () => Promise<unknown>, done: string): Promise<boolean> {
        if (busy.value) return false
        busy.value = true
        try {
            await action()
            pushToast('success', done)
            await reload()
            return true
        } catch (err) {
            pushToast('error', text(err))
            return false
        } finally {
            busy.value = false
        }
    }

    return { ready, busy, reload, run }
}
