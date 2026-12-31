import { httpRequest } from './client'
import { captchaHeaders } from './turnstile'
import type { AuthSessionView, EmailCodeSentView, PaymentFieldSpec } from './models'

export type SigninTarget = 'portal' | 'admin'

/** 每种登录方式的回答：会话；或要求两步验证；从个人资料绑定账户时是绑定结果 */
export type SigninReply =
    | AuthSessionView
    | { mfa_ticket: string; mfa_expires_in: number }
    | { linked: string }

export function isSession(r: SigninReply): r is AuthSessionView {
    return 'token' in r
}
export function needsSecondFactor(r: SigninReply): r is { mfa_ticket: string; mfa_expires_in: number } {
    return 'mfa_ticket' in r
}

export interface PublicProvider {
    code: string
    kind: string
    name: string
    flow: 'redirect' | 'widget'
    /** 机器人的数字 ID，Telegram 登录用 */
    telegram_bot_id?: string
}

export interface SigninMethodsView {
    passkey: boolean
    email_code: boolean
    providers: PublicProvider[]
}

export interface StartView {
    url: string | null
    state: string
}

export interface PasskeyLoginOptions {
    challenge_id: string
    challenge: string
    rp_id: string
    timeout_ms: number
}

export interface PasskeyRegisterOptions {
    challenge_id: string
    challenge: string
    rp: { id: string; name: string }
    user: { id: string; name: string; display_name: string }
    exclude_credentials: string[]
    algorithms: number[]
    timeout_ms: number
}

export interface PasskeyAssertion {
    credential_id: string
    client_data_json: string
    authenticator_data: string
    signature: string
}

export interface PasskeyAttestation {
    credential_id: string
    client_data_json: string
    authenticator_data: string
    public_key: string
    algorithm: number
}

export interface PasskeyView {
    id: number
    name: string
    created_at: number
    last_used_at: number | null
}

export interface IdentityView {
    id: number
    provider: string
    provider_name: string
    kind: string
    email: string
    display_name: string
    created_at: number
    last_used_at: number | null
}

/** 一个用户设置了哪些登录方式（管理员看） */
export interface UserSigninView {
    user_id: number
    totp_enabled: boolean
    passkeys: number
    identities: IdentityView[]
}

/** 添加登录方式前要再确认一次是本人：刚登录过不用，开了两步验证要验证码，否则要密码 */
export type Proof = 'none' | 'password' | 'code'

export interface SecurityView {
    proof: Proof
    totp_enabled: boolean
    recovery_codes_left: number
    passkey_enabled: boolean
    passkeys: PasskeyView[]
    identities: IdentityView[]
    linkable: PublicProvider[]
}

export interface TotpSetupView {
    setup_id: string
    secret: string
    otpauth_url: string
    qr_svg: string
}

export interface ProviderMeta {
    kind: string
    label: string
    flow: 'redirect' | 'widget'
    help: string
    fields: PaymentFieldSpec[]
}

export interface ProviderConfigView {
    code: string
    kind: string
    name: string
    enabled: boolean
    config: Record<string, string>
    secrets_set: string[]
    callback_url: string | null
}

export interface ProviderConfigReq {
    code: string
    kind: string
    name: string
    enabled: boolean
    config: Record<string, string>
}

export interface SigninSettingsView {
    public_url: string
    passkey: boolean
    email_code: boolean
    providers: ProviderConfigView[]
    kinds: ProviderMeta[]
}

export interface SigninSettingsReq {
    public_url: string
    passkey: boolean
    email_code: boolean
    providers: ProviderConfigReq[]
}

const post = <T>(url: string, body: unknown, skipAuth = false, headers?: Record<string, string>) =>
    httpRequest<T>(url, { method: 'POST', body: JSON.stringify(body ?? {}), skipAuth, headers })

export const signinApi = {
    methods: () => httpRequest<SigninMethodsView>('/api/v1/auth/methods', { skipAuth: true }),
    password: async (body: { username: string; password: string; target: SigninTarget }) =>
        post<SigninReply>('/api/v1/auth/login', body, true, await captchaHeaders()),
    secondFactor: (ticket: string, code: string) => post<SigninReply>('/api/v1/auth/mfa', { ticket, code }, true),
    sendEmailLoginCode: async (account: string) =>
        post<EmailCodeSentView>('/api/v1/auth/email-login/code', { account }, true, await captchaHeaders()),
    emailLogin: (body: { account: string; code: string; target: SigninTarget }) =>
        post<SigninReply>('/api/v1/auth/email-login', body, true),
    passkeyOptions: () => post<PasskeyLoginOptions>('/api/v1/auth/passkey/options', {}, true),
    passkeyLogin: (body: PasskeyAssertion & { challenge_id: string; target: SigninTarget }) =>
        post<SigninReply>('/api/v1/auth/passkey/login', body, true),
    externalStart: async (code: string, target: SigninTarget) =>
        post<StartView>(
            `/api/v1/auth/external/${encodeURIComponent(code)}/start`,
            { target },
            true,
            await captchaHeaders(),
        ),
    externalWidget: (code: string, state: string, data: Record<string, unknown>) =>
        post<SigninReply>(`/api/v1/auth/external/${encodeURIComponent(code)}/widget`, { state, data }, true),
    handoff: (handoff: string) => post<SigninReply>('/api/v1/auth/handoff', { handoff }, true),

    // 已登录：自己的登录方式
    security: () => httpRequest<SecurityView>('/api/v1/auth/security'),
    passkeyRegisterOptions: (proof: string) =>
        post<PasskeyRegisterOptions>('/api/v1/auth/security/passkeys/options', { proof }),
    addPasskey: (body: PasskeyAttestation & { challenge_id: string; name: string }) =>
        post<PasskeyView>('/api/v1/auth/security/passkeys', body),
    removePasskey: (id: number) =>
        httpRequest<{ ok: boolean }>(`/api/v1/auth/security/passkeys/${id}`, { method: 'DELETE' }),
    linkStart: (code: string, proof: string) =>
        post<StartView>(`/api/v1/auth/security/identities/${encodeURIComponent(code)}/start`, { proof }),
    unlink: (id: number) =>
        httpRequest<{ ok: boolean }>(`/api/v1/auth/security/identities/${id}`, { method: 'DELETE' }),
    totpSetup: (proof: string) => post<TotpSetupView>('/api/v1/auth/security/totp/setup', { proof }),
    totpEnable: (setup_id: string, code: string) =>
        post<{ recovery_codes: string[] }>('/api/v1/auth/security/totp/enable', { setup_id, code }),
    totpDisable: (code: string) => post<{ ok: boolean }>('/api/v1/auth/security/totp/disable', { code }),
    totpRecoveryCodes: (code: string) =>
        post<{ recovery_codes: string[] }>('/api/v1/auth/security/totp/recovery-codes', { code }),

    // 管理员
    /** 只有密码、没设置其他登录方式的用户不在里面 */
    listUserSignins: () => httpRequest<UserSigninView[]>('/api/v1/users/signin'),
    resetUserTotp: (userId: number) =>
        httpRequest<{ ok: boolean }>(`/api/v1/users/${userId}/totp`, { method: 'DELETE' }),
    getSettings: () => httpRequest<SigninSettingsView>('/api/v1/system/signin'),
    updateSettings: (body: SigninSettingsReq) =>
        httpRequest<SigninSettingsView>('/api/v1/system/signin', { method: 'PUT', body: JSON.stringify(body) }),
}
