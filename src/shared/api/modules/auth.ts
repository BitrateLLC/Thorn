import { httpRequest } from '../../http/client'
import type { AuthConfigView, AuthSessionView, AuthUserView, EmailCodeSentView, SetupReq } from '../models'

export const authApi = {
    getConfig: () => httpRequest<AuthConfigView>('/api/v1/auth/config', { skipAuth: true }),
    login: (body: { username: string; password: string; target: 'portal' | 'admin' }) =>
        httpRequest<AuthSessionView>('/api/v1/auth/login', {
            method: 'POST',
            body: JSON.stringify(body),
            skipAuth: true,
        }),
    register: (body: {
        username: string
        display_name: string
        email: string
        password: string
        email_code?: string
    }) =>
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
    updateProfile: (body: {
        display_name: string
        email: string
        current_password?: string
        new_password?: string
        email_code?: string
    }) =>
        httpRequest<AuthUserView>('/api/v1/auth/profile', {
            method: 'PUT',
            body: JSON.stringify(body),
        }),
    /** 注册：发到要注册的邮箱；找回密码：account 为用户名或邮箱 */
    sendEmailCode: (body: { purpose: 'register'; email: string } | { purpose: 'reset'; account: string }) =>
        httpRequest<EmailCodeSentView>('/api/v1/auth/email-code', {
            method: 'POST',
            body: JSON.stringify(body),
            skipAuth: true,
        }),
    /** 已登录：发到要换绑的新邮箱 */
    sendBindCode: (email: string) =>
        httpRequest<EmailCodeSentView>('/api/v1/auth/profile/email-code', {
            method: 'POST',
            body: JSON.stringify({ email }),
        }),
    resetPassword: (body: { account: string; code: string; password: string }) =>
        httpRequest<{ ok: boolean }>('/api/v1/auth/reset-password', {
            method: 'POST',
            body: JSON.stringify(body),
            skipAuth: true,
        }),
}
