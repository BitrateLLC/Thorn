/**
 * 弹窗打开时页面的滚动条还在，滚轮和触摸只允许滚动弹窗里还能滚的区域，不带动背后的页面。
 * 挂在弹窗内容和遮罩的 wheel、touchmove 上。
 */
export function keepPageStill(e: WheelEvent | TouchEvent) {
    const wheel = e instanceof WheelEvent
    if (wheel && (e.ctrlKey || Math.abs(e.deltaX) > Math.abs(e.deltaY))) return
    if (!wheel && e.touches.length > 1) return
    const root = e.currentTarget as HTMLElement
    for (let el = e.target as Element | null; el && root.contains(el); el = el.parentElement) {
        const room = el.scrollHeight - el.clientHeight
        if (room < 1 || !/auto|scroll/.test(getComputedStyle(el).overflowY)) continue
        if (!wheel || (e.deltaY < 0 ? el.scrollTop > 0 : el.scrollTop < room - 1)) return
    }
    if (e.cancelable) e.preventDefault()
}
