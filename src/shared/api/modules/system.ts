import { httpRequest } from '../../http/client'
import type {
    DashboardView,
    MailSettings,
    NotificationSettingsReq,
    NotificationSettingsView,
    OverviewResponse,
    PaymentSettingsView,
    SiteSettings,
    UpdatePaymentSettingsReq,
    SyncLogView,
    TelegramSettings,
    TurnstileSettingsReq,
    TurnstileSettingsView,
} from '../models'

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
    getPayments: () => httpRequest<PaymentSettingsView>('/api/v1/system/payments'),
    updatePayments: (body: UpdatePaymentSettingsReq) =>
        httpRequest<PaymentSettingsView>('/api/v1/system/payments', {
            method: 'PUT',
            body: JSON.stringify(body),
        }),
    getTurnstile: () => httpRequest<TurnstileSettingsView>('/api/v1/system/turnstile'),
    updateTurnstile: (body: TurnstileSettingsReq) =>
        httpRequest<TurnstileSettingsView>('/api/v1/system/turnstile', {
            method: 'PUT',
            body: JSON.stringify(body),
        }),
    getSite: () => httpRequest<SiteSettings>('/api/v1/system/site'),
    updateSite: (body: SiteSettings) =>
        httpRequest<SiteSettings>('/api/v1/system/site', {
            method: 'PUT',
            body: JSON.stringify(body),
        }),
    getNotifications: () => httpRequest<NotificationSettingsView>('/api/v1/system/notifications'),
    updateNotifications: (body: NotificationSettingsReq) =>
        httpRequest<NotificationSettingsView>('/api/v1/system/notifications', {
            method: 'PUT',
            body: JSON.stringify(body),
        }),
    /** 用页面上（未必已保存）的设置发一封测试邮件 */
    testMail: (mail: MailSettings, to: string) =>
        httpRequest<{ ok: boolean }>('/api/v1/system/notifications/test-mail', {
            method: 'POST',
            body: JSON.stringify({ mail, to }),
        }),
    testTelegram: (telegram: TelegramSettings) =>
        httpRequest<{ ok: boolean }>('/api/v1/system/notifications/test-telegram', {
            method: 'POST',
            body: JSON.stringify({ telegram }),
        }),
}
