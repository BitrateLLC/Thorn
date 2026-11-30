import { httpRequest } from '../../http/client'
import type { CreateMachineReq, DispatchResult, MachineView, UpdateMachineReq } from '../models'

export const machineApi = {
    list: () => httpRequest<MachineView[]>('/api/v1/machines'),
    create: (body: CreateMachineReq) =>
        httpRequest<MachineView>('/api/v1/machines', {
            method: 'POST',
            body: JSON.stringify(body),
        }),
    update: (machineId: string, body: UpdateMachineReq) =>
        httpRequest<MachineView>(`/api/v1/machines/${encodeURIComponent(machineId)}`, {
            method: 'PUT',
            body: JSON.stringify(body),
        }),
    remove: (machineId: string) =>
        httpRequest<{ deleted: boolean }>(`/api/v1/machines/${encodeURIComponent(machineId)}`, {
            method: 'DELETE',
        }),
    rotateToken: (machineId: string) =>
        httpRequest<MachineView>(`/api/v1/machines/${encodeURIComponent(machineId)}/rotate-token`, {
            method: 'POST',
        }),
    sync: (machineId: string) =>
        httpRequest<DispatchResult>(`/api/v1/machines/${encodeURIComponent(machineId)}/sync`, {
            method: 'POST',
        }),
    forceReport: (machineId: string) =>
        httpRequest<{ machine_id: string; pushed: boolean }>(
            `/api/v1/machines/${encodeURIComponent(machineId)}/force-report`,
            { method: 'POST' },
        ),
    getDesiredState: (machineId: string) =>
        httpRequest<Record<string, unknown>>(`/api/v1/machines/${encodeURIComponent(machineId)}/desired-state`),
}
