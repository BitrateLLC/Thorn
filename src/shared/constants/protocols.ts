import { randomBase64Bytes, randomSecret, randomUuid } from '../utils/format'

export type UserSchemaKind = 'vless' | 'vmess' | 'password' | 'snell' | 'hysteria' | 'tuic' | 'userpass' | 'none'

export interface ProtocolMeta {
    value: string
    label: string
    category: '主流代理' | 'QUIC 协议' | '经典/转发'
    defaultPort: number
    integratedQuic: boolean
    requiresTls: boolean
    userKind: UserSchemaKind
    description: string
}

export const ROSE_PROTOCOLS: ProtocolMeta[] = [
    {
        value: 'vless',
        label: 'VLESS',
        category: '主流代理',
        defaultPort: 443,
        integratedQuic: false,
        requiresTls: false,
        userKind: 'vless',
        description: '支持 XTLS-Vision、TLS 1.3、REALITY 与多种传输层',
    },
    {
        value: 'vmess',
        label: 'VMess',
        category: '主流代理',
        defaultPort: 10086,
        integratedQuic: false,
        requiresTls: false,
        userKind: 'vmess',
        description: 'VMess AEAD 协议（支持 TCP / WS / gRPC / HTTPUpgrade 等）',
    },
    {
        value: 'trojan',
        label: 'Trojan',
        category: '主流代理',
        defaultPort: 443,
        integratedQuic: false,
        requiresTls: false,
        userKind: 'password',
        description: '密码鉴权，支持回落与 TLS/REALITY',
    },
    {
        value: 'shadowsocks',
        label: 'Shadowsocks',
        category: '主流代理',
        defaultPort: 8388,
        integratedQuic: false,
        requiresTls: false,
        userKind: 'password',
        description: '支持 AEAD & AEAD-2022（BLAKE3）与多用户、UDP',
    },
    {
        value: 'anytls',
        label: 'AnyTLS',
        category: '主流代理',
        defaultPort: 8443,
        integratedQuic: false,
        requiresTls: false,
        userKind: 'password',
        description: 'AnyTLS 填充与多路复用会话协议',
    },
    {
        value: 'naive',
        label: 'NaiveProxy',
        category: '主流代理',
        defaultPort: 443,
        integratedQuic: false,
        requiresTls: false,
        userKind: 'userpass',
        description: 'HTTP/2 CONNECT + 填充代理',
    },
    {
        value: 'hysteria2',
        label: 'Hysteria 2',
        category: 'QUIC 协议',
        defaultPort: 443,
        integratedQuic: true,
        requiresTls: true,
        userKind: 'password',
        description: '内置 QUIC / HTTP/3，支持 Salamander 混淆（需配置 TLS）',
    },
    {
        value: 'tuic',
        label: 'TUIC v5',
        category: 'QUIC 协议',
        defaultPort: 443,
        integratedQuic: true,
        requiresTls: true,
        userKind: 'tuic',
        description: '内置 QUIC 0-RTT 与 UDP 转发（需配置 TLS）',
    },
    {
        value: 'hysteria',
        label: 'Hysteria v1',
        category: 'QUIC 协议',
        defaultPort: 443,
        integratedQuic: true,
        requiresTls: true,
        userKind: 'hysteria',
        description: 'Hysteria v1 QUIC 代理（需配置 TLS）',
    },
    {
        value: 'masque',
        label: 'MASQUE',
        category: 'QUIC 协议',
        defaultPort: 443,
        integratedQuic: true,
        requiresTls: true,
        userKind: 'userpass',
        description: 'HTTP/3 connect-udp 隧道（需配置 TLS）',
    },
    {
        value: 'snell',
        label: 'Snell v4/v5',
        category: '经典/转发',
        defaultPort: 6160,
        integratedQuic: false,
        requiresTls: false,
        userKind: 'snell',
        description: 'Snell 协议，支持 PSK 与 HTTP/TLS 混淆',
    },
    {
        value: 'snell-v6',
        label: 'Snell v6',
        category: '经典/转发',
        defaultPort: 6161,
        integratedQuic: false,
        requiresTls: false,
        userKind: 'snell',
        description: 'Snell v6，支持 default / unshaped / unsafe-raw 模式',
    },
    {
        value: 'socks',
        label: 'SOCKS5',
        category: '经典/转发',
        defaultPort: 1080,
        integratedQuic: false,
        requiresTls: false,
        userKind: 'userpass',
        description: 'RFC 1928/1929 SOCKS5 代理（支持无鉴权或用户名密码）',
    },
    {
        value: 'http',
        label: 'HTTP Proxy',
        category: '经典/转发',
        defaultPort: 8081,
        integratedQuic: false,
        requiresTls: false,
        userKind: 'userpass',
        description: 'HTTP / HTTPS CONNECT 代理',
    },
    {
        value: 'mixed',
        label: 'Mixed (SOCKS5+HTTP)',
        category: '经典/转发',
        defaultPort: 7890,
        integratedQuic: false,
        requiresTls: false,
        userKind: 'userpass',
        description: '单端口自动识别 SOCKS5 + HTTP',
    },
    {
        value: 'dokodemo',
        label: 'Dokodemo-door',
        category: '经典/转发',
        defaultPort: 9000,
        integratedQuic: false,
        requiresTls: false,
        userKind: 'none',
        description: '固定目标 TCP / UDP 端口转发',
    },
]

export const ROSE_TRANSPORTS = [
    { value: 'tcp', label: 'TCP (直连)' },
    { value: 'ws', label: 'WebSocket (ws)' },
    { value: 'grpc', label: 'gRPC (grpc)' },
    { value: 'xhttp', label: 'XHTTP / SplitHTTP (xhttp)' },
    { value: 'httpupgrade', label: 'HTTPUpgrade (httpupgrade)' },
    { value: 'h2', label: 'HTTP/2 (h2)' },
    { value: 'quic', label: 'QUIC (quic)' },
    { value: 'mkcp', label: 'mKCP (mkcp)' },
    { value: 'obfs', label: 'Simple-obfs (obfs)' },
    { value: 'shadowtls', label: 'ShadowTLS (shadowtls)' },
] as const

export const SS_METHODS = [
    '2022-blake3-aes-128-gcm',
    '2022-blake3-aes-256-gcm',
    '2022-blake3-chacha20-poly1305',
    'aes-256-gcm',
    'aes-128-gcm',
    'chacha20-ietf-poly1305',
]

export function getProtocolMeta(protocol: string): ProtocolMeta {
    return (
        ROSE_PROTOCOLS.find((p) => p.value === protocol) ?? {
            value: protocol,
            label: protocol.toUpperCase(),
            category: '经典/转发',
            defaultPort: 8443,
            integratedQuic: false,
            requiresTls: false,
            userKind: 'password',
            description: '',
        }
    )
}

export function ss2022KeyBytes(method: string): number | null {
    switch (method.trim().toLowerCase()) {
        case '2022-blake3-aes-128-gcm':
            return 16
        case '2022-blake3-aes-256-gcm':
        case '2022-blake3-chacha20-poly1305':
            return 32
        default:
            return null
    }
}

export function base64DecodedByteLength(value: string): number | null {
    const trimmed = value.trim()
    if (!trimmed || !/^[A-Za-z0-9+/]+={0,2}$/.test(trimmed) || trimmed.length % 4 !== 0) {
        return null
    }
    try {
        return atob(trimmed).length
    } catch {
        return null
    }
}

export function createDefaultUser(
    kind: UserSchemaKind,
    index = 1,
    opts?: { protocol?: string; ssMethod?: string },
): Record<string, unknown> {
    switch (kind) {
        case 'vless':
        case 'vmess':
            return { name: `user-${index}`, uuid: randomUuid() }
        case 'password': {
            const pskBytes = opts?.protocol === 'shadowsocks' && opts.ssMethod ? ss2022KeyBytes(opts.ssMethod) : null
            return {
                name: `user-${index}`,
                password: pskBytes ? randomBase64Bytes(pskBytes) : randomSecret(20),
            }
        }
        case 'snell':
            return { name: `user-${index}`, key: randomSecret(24) }
        case 'hysteria':
            return { name: `user-${index}`, auth: randomSecret(20) }
        case 'tuic':
            return {
                name: `user-${index}`,
                uuid: randomUuid(),
                password: randomSecret(16),
            }
        case 'userpass':
            return { username: `user${index}`, password: randomSecret(16) }
        case 'none':
        default:
            return {}
    }
}
