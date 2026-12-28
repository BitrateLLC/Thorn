import { ref } from 'vue'

function toISODate(d: Date) {
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
}

/**
 * 全局时间范围：模块级状态，所有页面共享同一份“总时间”。
 * 仪表盘、统计面板等直接读这里，切换页面不丢失选择。
 */
const endDate = ref(toISODate(new Date()))
const startDate = ref(toISODate(new Date(Date.now() - 29 * 86400_000)))

export function useTimeRange() {
    function setRange(start: string, end: string) {
        if (!start || !end) return
        if (start > end) {
            startDate.value = end
            endDate.value = start
            return
        }
        startDate.value = start
        endDate.value = end
    }

    function resetToLastDays(days: number) {
        const end = new Date()
        const start = new Date(Date.now() - (days - 1) * 86400_000)
        endDate.value = toISODate(end)
        startDate.value = toISODate(start)
    }

    return { startDate, endDate, setRange, resetToLastDays }
}

export { toISODate }
