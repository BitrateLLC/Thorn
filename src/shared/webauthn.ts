/**
 * 浏览器 Passkey（WebAuthn）调用。服务端只要浏览器已经解析好的公钥（getPublicKey()），
 * 所以这里不需要解析 CBOR。所有二进制都用 base64url 传给服务端。
 */
import type {
    PasskeyAssertion,
    PasskeyAttestation,
    PasskeyLoginOptions,
    PasskeyRegisterOptions,
} from './api/modules/signin'

export function passkeysSupported(): boolean {
    return typeof window !== 'undefined' && 'PublicKeyCredential' in window && Boolean(navigator.credentials)
}

export function toBase64Url(buf: ArrayBuffer | Uint8Array): string {
    const bytes = buf instanceof Uint8Array ? buf : new Uint8Array(buf)
    let s = ''
    for (const b of bytes) s += String.fromCharCode(b)
    return btoa(s).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')
}

export function fromBase64Url(s: string): Uint8Array<ArrayBuffer> {
    const b64 = s.replace(/-/g, '+').replace(/_/g, '/')
    const raw = atob(b64 + '='.repeat((4 - (b64.length % 4)) % 4))
    const out = new Uint8Array(raw.length)
    for (let i = 0; i < raw.length; i++) out[i] = raw.charCodeAt(i)
    return out
}

/** 用户取消、超时等都会抛 NotAllowedError；调用方据此不弹错误 */
export function isCancelled(err: unknown): boolean {
    return err instanceof DOMException && (err.name === 'NotAllowedError' || err.name === 'AbortError')
}

export async function createPasskey(opts: PasskeyRegisterOptions): Promise<PasskeyAttestation> {
    const cred = (await navigator.credentials.create({
        publicKey: {
            challenge: fromBase64Url(opts.challenge),
            rp: opts.rp,
            user: { id: fromBase64Url(opts.user.id), name: opts.user.name, displayName: opts.user.display_name },
            pubKeyCredParams: opts.algorithms.map((alg) => ({ type: 'public-key' as const, alg })),
            excludeCredentials: opts.exclude_credentials.map((id) => ({
                type: 'public-key' as const,
                id: fromBase64Url(id),
            })),
            authenticatorSelection: { residentKey: 'required', requireResidentKey: true, userVerification: 'required' },
            attestation: 'none',
            timeout: opts.timeout_ms,
        },
    })) as PublicKeyCredential | null
    if (!cred) throw new Error('没有创建 Passkey')
    const res = cred.response as AuthenticatorAttestationResponse
    const publicKey = res.getPublicKey?.()
    if (!publicKey) throw new Error('这个浏览器或验证器不支持读取 Passkey 公钥，请换一个浏览器重试')
    return {
        credential_id: toBase64Url(cred.rawId),
        client_data_json: toBase64Url(res.clientDataJSON),
        authenticator_data: toBase64Url(res.getAuthenticatorData()),
        public_key: toBase64Url(publicKey),
        algorithm: res.getPublicKeyAlgorithm(),
    }
}

export async function getPasskey(opts: PasskeyLoginOptions): Promise<PasskeyAssertion> {
    const cred = (await navigator.credentials.get({
        publicKey: {
            challenge: fromBase64Url(opts.challenge),
            rpId: opts.rp_id,
            allowCredentials: [],
            userVerification: 'required',
            timeout: opts.timeout_ms,
        },
    })) as PublicKeyCredential | null
    if (!cred) throw new Error('没有选择 Passkey')
    const res = cred.response as AuthenticatorAssertionResponse
    return {
        credential_id: toBase64Url(cred.rawId),
        client_data_json: toBase64Url(res.clientDataJSON),
        authenticator_data: toBase64Url(res.authenticatorData),
        signature: toBase64Url(res.signature),
    }
}
