import { httpRequest } from './client'
import type { BalanceView, TopupView } from './models'

const get = <T>(url: string) => httpRequest<T>(url)
const post = <T>(url: string, body?: unknown) =>
    httpRequest<T>(url, { method: 'POST', body: body === undefined ? undefined : JSON.stringify(body) })

/** 管理端 */
export const balanceApi = {
    topups: () => get<TopupView[]>('/api/v1/balance/topups'),
    confirm: (no: string) => post<TopupView>(`/api/v1/balance/topups/${no}/confirm`, {}),
    cancel: (no: string) => post<TopupView>(`/api/v1/balance/topups/${no}/cancel`),
    ofUser: (id: number) => get<BalanceView>(`/api/v1/balance/users/${id}`),
    /** cents 为负时扣款 */
    adjust: (id: number, req: { currency: string; cents: number; note: string }) =>
        post<BalanceView>(`/api/v1/balance/users/${id}`, req),
}

/** 用户中心 */
export const myBalanceApi = {
    get: () => get<BalanceView>('/api/v1/portal/balance'),
    topups: () => get<TopupView[]>('/api/v1/portal/balance/topups'),
    topup: (currency: string, amountCents: number, provider: string) =>
        post<TopupView>('/api/v1/portal/balance/topups', {
            currency,
            amount_cents: amountCents,
            payment_provider: provider,
        }),
    cancelOrder: (no: string) => post<TopupView>(`/api/v1/portal/balance/topups/${no}/cancel`),
}
