import { httpRequest } from '../../http/client'
import type { DashboardView, OverviewResponse, SyncLogView } from '../models'

export const systemApi = {
    getOverview: () => httpRequest<OverviewResponse>('/api/v1/overview'),
    /** start / end 为面板本地日期 YYYY-MM-DD，决定收入概览的区间。 */
    getDashboard: (start?: string, end?: string) => {
        const params = new URLSearchParams()
        if (start) params.set('start', start)
        if (end) params.set('end', end)
        const qs = params.toString()
        return httpRequest<DashboardView>(`/api/v1/dashboard${qs ? `?${qs}` : ''}`)
    },
    listLogs: (machineId?: string, limit = 60) => {
        const params = new URLSearchParams({ limit: String(limit) })
        if (machineId) params.set('machine_id', machineId)
        return httpRequest<SyncLogView[]>(`/api/v1/logs?${params.toString()}`)
    },
}
