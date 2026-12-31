import { httpRequest } from './client'
import { captchaHeaders } from './turnstile'
import type { AuthConfigView, AuthSessionView, AuthUserView, EmailCodeSentView, SetupReq } from './models'

export const authApi = {
    getConfig: () => httpRequest<AuthConfigView>('/api/v1/auth/config', { skipAuth: true }),
    register: async (body: {
        username: string
        display_name: string
        email: string
        password: string
        email_code?: string
    }) =>
        httpRequest<AuthSessionView>('/api/v1/auth/register', {
            method: 'POST',
            headers: await captchaHeaders(),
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
            skipAuth: true,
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
    sendEmailCode: async (body: { purpose: 'register'; email: string } | { purpose: 'reset'; account: string }) =>
        httpRequest<EmailCodeSentView>('/api/v1/auth/email-code', {
            method: 'POST',
            headers: await captchaHeaders(),
            body: JSON.stringify(body),
            skipAuth: true,
        }),
    /** 已登录：发到要换绑的新邮箱 */
    sendBindCode: (email: string, proof: string) =>
        httpRequest<EmailCodeSentView>('/api/v1/auth/profile/email-code', {
            method: 'POST',
            body: JSON.stringify({ email, proof }),
        }),
    resetPassword: (body: { account: string; code: string; password: string }) =>
        httpRequest<{ ok: boolean }>('/api/v1/auth/reset-password', {
            method: 'POST',
            body: JSON.stringify(body),
            skipAuth: true,
        }),
}
