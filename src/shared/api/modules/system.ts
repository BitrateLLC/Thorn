import { httpRequest } from '../../http/client'
import type { DashboardView, OverviewResponse, SyncLogView } from '../models'

export const systemApi = {
    getOverview: () => httpRequest<OverviewResponse>('/api/v1/overview'),
    getDashboard: () => httpRequest<DashboardView>('/api/v1/dashboard'),
    listLogs: (machineId?: string, limit = 60) => {
        const params = new URLSearchParams({ limit: String(limit) })
        if (machineId) params.set('machine_id', machineId)
        return httpRequest<SyncLogView[]>(`/api/v1/logs?${params.toString()}`)
    },
}
