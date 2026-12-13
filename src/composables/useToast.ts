import { ref } from 'vue'

export type ToastKind = 'success' | 'info' | 'warning' | 'error'

export interface ToastItem {
    id: number
    kind: ToastKind
    text: string
    /** 显示时长（毫秒），倒计时条按它播放 */
    duration: number
}

/** 错误多留一会儿，方便看清 */
const DEFAULT_DURATION: Record<ToastKind, number> = {
    success: 3200,
    info: 3600,
    warning: 4500,
    error: 5500,
}
/** 同时最多显示几条，多出的挤掉最早的 */
const MAX_TOASTS = 4

const toasts = ref<ToastItem[]>([])
let toastSeq = 1

/** 每条提示的计时：悬停时暂停，移开后按剩余时间继续 */
const timers = new Map<number, { handle: number; startedAt: number; remaining: number }>()

function dismissToast(id: number) {
    const timer = timers.get(id)
    if (timer) window.clearTimeout(timer.handle)
    timers.delete(id)
    toasts.value = toasts.value.filter((t) => t.id !== id)
}

function startTimer(id: number, ms: number) {
    timers.set(id, {
        handle: window.setTimeout(() => dismissToast(id), ms),
        startedAt: Date.now(),
        remaining: ms,
    })
}

function pauseToast(id: number) {
    const timer = timers.get(id)
    if (!timer) return
    window.clearTimeout(timer.handle)
    timer.remaining = Math.max(0, timer.remaining - (Date.now() - timer.startedAt))
}

function resumeToast(id: number) {
    const timer = timers.get(id)
    if (timer) startTimer(id, timer.remaining)
}

function pushToast(kind: ToastKind, text: string, durationMs?: number) {
    // 同样的提示连续出现时只保留最新一条（例如反复点登录）
    for (const t of [...toasts.value]) if (t.kind === kind && t.text === text) dismissToast(t.id)
    while (toasts.value.length >= MAX_TOASTS) dismissToast(toasts.value[0].id)

    const id = toastSeq++
    const duration = durationMs ?? DEFAULT_DURATION[kind]
    toasts.value.push({ id, kind, text, duration })
    startTimer(id, duration)
}

export function useToast() {
    return {
        toasts,
        pushToast,
        dismissToast,
        pauseToast,
        resumeToast,
    }
}
