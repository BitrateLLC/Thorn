import { httpRequest } from '../../http/client'
import type { AuthConfigView, AuthSessionView, AuthUserView, PortalSummaryView, SetupReq } from '../models'

export const authApi = {
    getConfig: () => httpRequest<AuthConfigView>('/api/v1/auth/config', { skipAuth: true }),
    login: (body: { username: string; password: string; target: 'portal' | 'admin' }) =>
        httpRequest<AuthSessionView>('/api/v1/auth/login', {
            method: 'POST',
            body: JSON.stringify(body),
            skipAuth: true,
        }),
    register: (body: { username: string; display_name: string; email: string; password: string }) =>
        httpRequest<AuthSessionView>('/api/v1/auth/register', {
            method: 'POST',
            body: JSON.stringify(body),
            skipAuth: true,
        }),
    setup: (body: SetupReq) =>
        httpRequest<AuthSessionView>('/api/v1/auth/setup', {
            method: 'POST',
            body: JSON.stringify(body),
            skipAuth: true,
        }),
    logout: () =>
        httpRequest<{ ok: boolean }>('/api/v1/auth/logout', {
            method: 'POST',
        }),
    me: () => httpRequest<AuthUserView>('/api/v1/auth/me'),
    updateProfile: (body: { display_name: string; email: string; current_password?: string; new_password?: string }) =>
        httpRequest<AuthUserView>('/api/v1/auth/profile', {
            method: 'PUT',
            body: JSON.stringify(body),
        }),
    getPortalSummary: () => httpRequest<PortalSummaryView>('/api/v1/portal/summary'),
}
