import { httpRequest } from '../../http/client'
import type { CreateNodeReq, DispatchResult, NodeMutationResponse, NodeView, UpdateNodeReq } from '../models'

export const nodeApi = {
    list: (machineId?: string) => {
        const qs = machineId ? `?machine_id=${encodeURIComponent(machineId)}` : ''
        return httpRequest<NodeView[]>(`/api/v1/nodes${qs}`)
    },
    create: (body: CreateNodeReq) =>
        httpRequest<NodeMutationResponse>('/api/v1/nodes', {
            method: 'POST',
            body: JSON.stringify(body),
        }),
    update: (id: number, body: UpdateNodeReq) =>
        httpRequest<NodeMutationResponse>(`/api/v1/nodes/${id}`, {
            method: 'PUT',
            body: JSON.stringify(body),
        }),
    toggle: (id: number, enabled?: boolean) =>
        httpRequest<NodeMutationResponse>(`/api/v1/nodes/${id}/toggle`, {
            method: 'POST',
            body: JSON.stringify(enabled === undefined ? {} : { enabled }),
        }),
    remove: (id: number) =>
        httpRequest<{ deleted: boolean; dispatch: DispatchResult }>(`/api/v1/nodes/${id}`, {
            method: 'DELETE',
        }),
}
