import { httpRequest } from '../../http/client'
import type {
    MailAudience,
    MailAudienceOptions,
    MailCampaign,
    MailCampaignAction,
    MailContent,
    MailLogPage,
    MailSubscriber,
    MailTemplate,
    MailTemplates,
    SaveMailCampaignReq,
} from '../models'

const BASE = '/api/v1/mail'
const body = (data: unknown) => JSON.stringify(data)

export interface MailLogQuery {
    kind: string
    status: string
    campaign_id: number | null
    q: string
    page: number
    page_size: number
}

export const mailApi = {
    campaigns: () => httpRequest<MailCampaign[]>(`${BASE}/campaigns`),
    createCampaign: (req: SaveMailCampaignReq) =>
        httpRequest<MailCampaign>(`${BASE}/campaigns`, { method: 'POST', body: body(req) }),
    updateCampaign: (id: number, req: SaveMailCampaignReq) =>
        httpRequest<MailCampaign>(`${BASE}/campaigns/${id}`, { method: 'PUT', body: body(req) }),
    removeCampaign: (id: number) =>
        httpRequest<{ deleted: boolean }>(`${BASE}/campaigns/${id}`, { method: 'DELETE' }),
    act: (id: number, action: MailCampaignAction) =>
        httpRequest<MailCampaign>(`${BASE}/campaigns/${id}/actions`, {
            method: 'POST',
            // 没有设置公开地址时，退订链接用面板当前的地址
            body: body({ action, origin: window.location.origin }),
        }),

    audienceOptions: () => httpRequest<MailAudienceOptions>(`${BASE}/audience`),
    countAudience: (audience: MailAudience) =>
        httpRequest<{ count: number }>(`${BASE}/audience/count`, { method: 'POST', body: body(audience) }),

    templates: () => httpRequest<MailTemplates>(`${BASE}/templates`),
    createTemplate: (req: MailContent & { name: string }) =>
        httpRequest<MailTemplate>(`${BASE}/templates`, { method: 'POST', body: body(req) }),
    updateTemplate: (id: number, req: MailContent & { name: string }) =>
        httpRequest<MailTemplate>(`${BASE}/templates/${id}`, { method: 'PUT', body: body(req) }),
    removeTemplate: (id: number) =>
        httpRequest<{ deleted: boolean }>(`${BASE}/templates/${id}`, { method: 'DELETE' }),
    saveSystemTemplate: (code: string, req: MailContent) =>
        httpRequest<MailTemplates>(`${BASE}/system-templates/${code}`, { method: 'PUT', body: body(req) }),
    restoreSystemTemplate: (code: string) =>
        httpRequest<MailTemplates>(`${BASE}/system-templates/${code}`, { method: 'DELETE' }),

    sendTest: (to: string, content: MailContent, code?: string) =>
        httpRequest<{ sent: boolean }>(`${BASE}/test`, { method: 'POST', body: body({ to, ...content, code }) }),

    log: (query: MailLogQuery) => {
        const params = new URLSearchParams()
        for (const [key, value] of Object.entries(query)) {
            if (value !== null && value !== '') params.set(key, String(value))
        }
        return httpRequest<MailLogPage>(`${BASE}/log?${params}`)
    },

    /** 退订页用，凭邮件里的链接访问 */
    subscriber: (token: string) =>
        httpRequest<MailSubscriber>(`/api/v1/public/mail/subscribers/${encodeURIComponent(token)}`, {
            skipAuth: true,
        }),
    setSubscribed: (token: string, subscribed: boolean) =>
        httpRequest<MailSubscriber>(`/api/v1/public/mail/subscribers/${encodeURIComponent(token)}`, {
            method: 'PUT',
            body: body({ subscribed }),
            skipAuth: true,
        }),
}
