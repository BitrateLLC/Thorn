import { httpRequest } from '../../http/client'
import type { TicketDetailView, TicketStatus, TicketView } from '../models'

function postJson<T>(url: string, body?: unknown): Promise<T> {
    return httpRequest<T>(url, {
        method: 'POST',
        body: body === undefined ? undefined : JSON.stringify(body),
    })
}

export const ticketApi = {
    // ---- 用户门户 ----
    listMine: () => httpRequest<TicketView[]>('/api/v1/portal/tickets'),
    create: (subject: string, body: string) => postJson<TicketDetailView>('/api/v1/portal/tickets', { subject, body }),
    getMine: (id: number) => httpRequest<TicketDetailView>(`/api/v1/portal/tickets/${id}`),
    replyMine: (id: number, body: string) => postJson<TicketDetailView>(`/api/v1/portal/tickets/${id}/reply`, { body }),
    closeMine: (id: number) => postJson<TicketDetailView>(`/api/v1/portal/tickets/${id}/close`),

    // ---- 后台 ----
    list: (status?: TicketStatus) =>
        httpRequest<TicketView[]>(status ? `/api/v1/tickets?status=${status}` : '/api/v1/tickets'),
    get: (id: number) => httpRequest<TicketDetailView>(`/api/v1/tickets/${id}`),
    reply: (id: number, body: string) => postJson<TicketDetailView>(`/api/v1/tickets/${id}/reply`, { body }),
    setStatus: (id: number, status: 'open' | 'closed') =>
        postJson<TicketDetailView>(`/api/v1/tickets/${id}/status`, { status }),
    remove: (id: number) => httpRequest<{ deleted: boolean }>(`/api/v1/tickets/${id}`, { method: 'DELETE' }),
}
