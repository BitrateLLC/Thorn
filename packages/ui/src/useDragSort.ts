import { onBeforeUnmount, ref, type Ref } from 'vue'

/** 指针离滚动区边缘多近时开始自动滚动 */
const EDGE = 48
const SCROLL_STEP = 10

function scrollParent(el: HTMLElement): HTMLElement {
    for (let p = el.parentElement; p; p = p.parentElement) {
        if (p.scrollHeight > p.clientHeight && /auto|scroll/.test(getComputedStyle(p).overflowY)) return p
    }
    return document.documentElement
}

/**
 * 表格行拖动排序：按住手柄拖，行实时换位，松手后把新顺序交给 commit；
 * 按 Esc 放回原位。每一行要带 data-sort-id。
 */
export function useDragSort<T extends { id: number }>(list: Ref<T[]>, commit: () => Promise<void>) {
    const draggingId = ref<number | null>(null)
    const saving = ref(false)
    let stop: ((keep: boolean) => void) | null = null

    function moveTo(from: number, to: number) {
        const next = [...list.value]
        next.splice(to, 0, ...next.splice(from, 1))
        list.value = next
    }

    async function save() {
        saving.value = true
        try {
            await commit()
        } finally {
            saving.value = false
        }
    }

    function start(e: PointerEvent, id: number) {
        const table = (e.currentTarget as HTMLElement).closest('table')
        if (e.button !== 0 || !table || saving.value || stop) return
        e.preventDefault()

        const { pointerId } = e
        const before = list.value
        const order = before.map((x) => x.id).join()
        const scroller = scrollParent(table)
        const root = document.documentElement
        let y = e.clientY
        let frame = 0
        draggingId.value = id
        root.classList.add('drag-sorting')

        // 每帧最多换位一次，等上一次换位渲染完再量；offsetTop 不受换位动画影响
        const tick = () => {
            const box = scroller === root ? { top: 0, bottom: window.innerHeight } : scroller.getBoundingClientRect()
            if (y < box.top + EDGE) scroller.scrollTop -= SCROLL_STEP
            else if (y > box.bottom - EDGE) scroller.scrollTop += SCROLL_STEP

            const rows = [...table.querySelectorAll<HTMLElement>('[data-sort-id]')]
            const pointer = y - table.getBoundingClientRect().top
            const middle = (i: number) => rows[i].offsetTop + rows[i].offsetHeight / 2
            const from = list.value.findIndex((x) => x.id === id)
            if (from >= 0 && rows.length === list.value.length) {
                let to = from
                while (to < rows.length - 1 && pointer > middle(to + 1)) to++
                while (to > 0 && pointer < middle(to - 1)) to--
                if (to !== from) moveTo(from, to)
            }
            frame = requestAnimationFrame(tick)
        }
        const onMove = (ev: PointerEvent) => {
            if (ev.pointerId === pointerId) y = ev.clientY
        }
        const onUp = (ev: PointerEvent) => {
            if (ev.pointerId === pointerId) stop?.(ev.type === 'pointerup')
        }
        const onKey = (ev: KeyboardEvent) => {
            if (ev.key === 'Escape') stop?.(false)
        }
        stop = (keep) => {
            stop = null
            cancelAnimationFrame(frame)
            window.removeEventListener('pointermove', onMove)
            window.removeEventListener('pointerup', onUp)
            window.removeEventListener('pointercancel', onUp)
            window.removeEventListener('keydown', onKey)
            root.classList.remove('drag-sorting')
            draggingId.value = null
            if (!keep) list.value = before
            else if (list.value.map((x) => x.id).join() !== order) void save()
        }
        window.addEventListener('pointermove', onMove)
        window.addEventListener('pointerup', onUp)
        window.addEventListener('pointercancel', onUp)
        window.addEventListener('keydown', onKey)
        frame = requestAnimationFrame(tick)
    }

    /** 键盘：焦点在手柄上时用上下方向键移动一位 */
    function nudge(id: number, delta: number) {
        const from = list.value.findIndex((x) => x.id === id)
        const to = from + delta
        if (saving.value || stop || from < 0 || to < 0 || to >= list.value.length) return
        moveTo(from, to)
        void save()
    }

    onBeforeUnmount(() => stop?.(false))

    return { draggingId, start, nudge }
}
