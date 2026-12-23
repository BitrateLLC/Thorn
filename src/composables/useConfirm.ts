import { shallowRef } from 'vue'

export interface ConfirmOptions {
    /** 一句话问清楚要做什么，例如「删除节点「HK」？」 */
    title: string
    /** 会有什么后果；\n 换行 */
    body?: string
    /** 需要核对的信息，例如订单号、金额 */
    details?: { label: string; value: string }[]
    /** 确认按钮的文字，用动词：删除、重置…… */
    action: string
    /** 取消按钮的文字，默认「取消」 */
    cancel?: string
    /** 删除、重置等难以挽回的操作：按钮显示为红色，默认聚焦在取消上 */
    danger?: boolean
}

const current = shallowRef<ConfirmOptions | null>(null)
let resolveCurrent: ((ok: boolean) => void) | null = null

function settle(ok: boolean) {
    const resolve = resolveCurrent
    resolveCurrent = null
    current.value = null
    resolve?.(ok)
}

/** 弹出确认框，等用户选择；同时只有一个，新的会取消旧的 */
function confirm(options: ConfirmOptions): Promise<boolean> {
    settle(false)
    return new Promise((resolve) => {
        resolveCurrent = resolve
        current.value = options
    })
}

export function useConfirm() {
    return { confirm, current, settle }
}
