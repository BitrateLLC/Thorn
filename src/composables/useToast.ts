import { ref } from 'vue'

export interface ToastItem {
    id: number
    kind: 'success' | 'info' | 'warning' | 'error'
    text: string
}

const toasts = ref<ToastItem[]>([])
let toastSeq = 1

export function useToast() {
    function pushToast(kind: ToastItem['kind'], text: string, durationMs = 3600) {
        const id = toastSeq++
        toasts.value.push({ id, kind, text })
        window.setTimeout(() => {
            toasts.value = toasts.value.filter((t) => t.id !== id)
        }, durationMs)
    }

    return {
        toasts,
        pushToast,
    }
}
