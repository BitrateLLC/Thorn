<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import ModalShell from '../layout/ModalShell.vue'
import type { CreateNodeReq, MachineView, NodeView, UpdateNodeReq } from '../../shared/api/models'
import {
    ROSE_PROTOCOLS,
    ROSE_TRANSPORTS,
    SS_METHODS,
    base64DecodedByteLength,
    createDefaultUser,
    getProtocolMeta,
    ss2022KeyBytes,
} from '../../shared/constants/protocols'
import { randomBase64Bytes, randomSecret, randomUuid } from '../../shared/utils/format'

const props = defineProps<{
    open: boolean
    editing: NodeView | null
    machines: MachineView[]
    defaultMachineId: string | null
    saving: boolean
}>()

const emit = defineEmits<{
    (e: 'close'): void
    (e: 'create', payload: CreateNodeReq): void
    (e: 'update', id: number, payload: UpdateNodeReq): void
}>()

const activeTab = ref<'form' | 'json'>('form')
const error = ref('')

const machineId = ref('')
const name = ref('')
const tag = ref('')
const protocol = ref('vless')
const listen = ref('0.0.0.0')
const port = ref(443)
const enabled = ref(true)

const ssMethod = ref('2022-blake3-aes-128-gcm')
const ssPassword = ref('')
const udpEnabled = ref(true)
const snellPsk = ref('')
const snellObfs = ref('none')
const snellV6Mode = ref('default')
const dokodemoTarget = ref('127.0.0.1:80')
const hysteriaObfs = ref('')
const allowAnonymous = ref(false)
const hy2Salamander = ref('')
const hy2RecvBps = ref<number | null>(null)

const transportType = ref('tcp')
const wsPath = ref('/ws')
const wsHost = ref('')
const grpcService = ref('GunService')
const grpcAuthority = ref('')
const xhttpMode = ref('auto')
const h2Hosts = ref('')
const mkcpSecurity = ref('aes-128-gcm')
const mkcpSeed = ref('')
const mkcpHeader = ref('none')
const mkcpDnsDomain = ref('')
const obfsMode = ref('http')
const shadowTlsVersion = ref(3)
const shadowTlsHandshake = ref('www.bing.com:443')
const shadowTlsPassword = ref('')
const shadowTlsStrict = ref(true)

const securityMode = ref<'none' | 'tls' | 'reality'>('none')
const tlsInputMode = ref<'path' | 'pem'>('path')
const tlsCertPath = ref('/etc/ssl/cert.pem')
const tlsKeyPath = ref('/etc/ssl/key.pem')
const tlsCertPem = ref('')
const tlsKeyPem = ref('')
const tlsAlpn = ref('')
const tlsServerNames = ref('')

const realityPrivateKey = ref('')
const realityPublicKey = ref('')
const realityDest = ref('www.microsoft.com:443')
const realityServerNames = ref('www.microsoft.com')
const realityShortIds = ref('0123456789abcdef')

const maxConnections = ref<number | null>(null)
const handshakeTimeoutSecs = ref<number | null>(null)
const extraConfigJson = ref('')

const users = ref<Record<string, unknown>[]>([])

const protoMeta = computed(() => getProtocolMeta(protocol.value))

const ss2022Bytes = computed(() => (protocol.value === 'shadowsocks' ? ss2022KeyBytes(ssMethod.value) : null))

const KNOWN_TOP_KEYS = new Set([
    'method',
    'password',
    'udp',
    'psk',
    'obfs',
    'mode',
    'target',
    'allow_anonymous',
    'salamander',
    'recv_bps',
    'max_connections',
    'handshake_timeout_secs',
    'transport',
    'tls',
    'reality',
])
const KNOWN_TRANSPORT_KEYS = new Set([
    'type',
    'path',
    'host',
    'service_name',
    'authority',
    'mode',
    'hosts',
    'security',
    'seed',
    'header',
    'dns_domain',
    'version',
    'handshake',
    'password',
    'strict_mode',
])
const KNOWN_TLS_KEYS = new Set(['cert_pem', 'key_pem', 'cert_path', 'key_path', 'alpn', 'server_names'])
const KNOWN_REALITY_KEYS = new Set(['private_key', 'public_key', 'dest', 'server_names', 'short_ids'])
const RESERVED_SPEC_KEYS = new Set(['node_id', 'tag', 'type', 'listen', 'port', 'users'])
const FORBIDDEN_MERGE_KEYS = new Set(['__proto__', 'constructor', 'prototype'])

function extractUnknownObjectKeys(obj: Record<string, unknown>, known: Set<string>): Record<string, unknown> {
    const extra: Record<string, unknown> = {}
    for (const [k, v] of Object.entries(obj)) {
        if (!known.has(k) && !FORBIDDEN_MERGE_KEYS.has(k)) extra[k] = v
    }
    return extra
}

function isPlainObject(v: unknown): v is Record<string, unknown> {
    return Boolean(v) && typeof v === 'object' && !Array.isArray(v)
}

function deepMergeObjects(
    target: Record<string, unknown>,
    source: Record<string, unknown>,
    depth = 0,
): Record<string, unknown> {
    const out: Record<string, unknown> = { ...target }
    for (const [k, v] of Object.entries(source)) {
        if (FORBIDDEN_MERGE_KEYS.has(k)) continue
        if (depth === 0 && RESERVED_SPEC_KEYS.has(k)) continue
        if (isPlainObject(v) && isPlainObject(out[k])) {
            out[k] = deepMergeObjects(out[k] as Record<string, unknown>, v, depth + 1)
        } else {
            out[k] = v
        }
    }
    return out
}

function regenerateSsServerPsk() {
    const bytes = ss2022KeyBytes(ssMethod.value)
    ssPassword.value = bytes ? randomBase64Bytes(bytes) : randomSecret(20)
}

function onSsMethodChange() {
    if (props.editing) return
    const bytes = ss2022KeyBytes(ssMethod.value)
    if (bytes) {
        if (!ssPassword.value.trim() || base64DecodedByteLength(ssPassword.value) !== bytes) {
            ssPassword.value = randomBase64Bytes(bytes)
        }
        users.value = users.value.map((u) => {
            const pw = typeof u.password === 'string' ? u.password : ''
            return base64DecodedByteLength(pw) === bytes ? u : { ...u, password: randomBase64Bytes(bytes) }
        })
    }
}

function splitCsv(raw: string): string[] {
    return raw
        .split(',')
        .map((s) => s.trim())
        .filter(Boolean)
}

function resetFormForCreate() {
    activeTab.value = 'form'
    error.value = ''
    machineId.value = props.defaultMachineId ?? props.machines[0]?.machine_id ?? ''
    protocol.value = 'vless'
    name.value = 'VLESS 节点'
    port.value = 443
    tag.value = 'vless-443'
    listen.value = '0.0.0.0'
    enabled.value = true

    ssMethod.value = '2022-blake3-aes-128-gcm'
    ssPassword.value = randomBase64Bytes(16)
    udpEnabled.value = true
    snellPsk.value = randomSecret(24)
    snellObfs.value = 'none'
    snellV6Mode.value = 'default'
    dokodemoTarget.value = '127.0.0.1:80'
    hysteriaObfs.value = ''
    allowAnonymous.value = false
    hy2Salamander.value = ''
    hy2RecvBps.value = null

    transportType.value = 'tcp'
    wsPath.value = '/ws'
    wsHost.value = ''
    grpcService.value = 'GunService'
    grpcAuthority.value = ''
    xhttpMode.value = 'auto'
    h2Hosts.value = ''
    mkcpSecurity.value = 'aes-128-gcm'
    mkcpSeed.value = ''
    mkcpHeader.value = 'none'
    mkcpDnsDomain.value = ''
    obfsMode.value = 'http'
    shadowTlsVersion.value = 3
    shadowTlsHandshake.value = 'www.bing.com:443'
    shadowTlsPassword.value = randomSecret(16)
    shadowTlsStrict.value = true

    securityMode.value = 'none'
    tlsInputMode.value = 'path'
    tlsCertPath.value = '/etc/ssl/cert.pem'
    tlsKeyPath.value = '/etc/ssl/key.pem'
    tlsCertPem.value = ''
    tlsKeyPem.value = ''
    tlsAlpn.value = ''
    tlsServerNames.value = ''
    realityPrivateKey.value = ''
    realityPublicKey.value = ''
    realityDest.value = 'www.microsoft.com:443'
    realityServerNames.value = 'www.microsoft.com'
    realityShortIds.value = '0123456789abcdef'

    maxConnections.value = null
    handshakeTimeoutSecs.value = null
    extraConfigJson.value = ''
    users.value = [createDefaultUser('vless', 1)]
}

function hydrateFromEditing(node: NodeView) {
    resetFormForCreate()
    machineId.value = node.machine_id
    name.value = node.name
    tag.value = node.tag
    protocol.value = node.protocol
    listen.value = node.listen
    port.value = node.port
    enabled.value = node.enabled
    users.value = node.users.map((u) => ({ ...u }))

    const cfg = (node.config ?? {}) as Record<string, unknown>
    if (typeof cfg.method === 'string') ssMethod.value = cfg.method
    if (typeof cfg.password === 'string') ssPassword.value = cfg.password
    if (typeof cfg.udp === 'boolean') udpEnabled.value = cfg.udp
    if (typeof cfg.psk === 'string') snellPsk.value = cfg.psk
    if (typeof cfg.obfs === 'string') {
        if (node.protocol === 'snell') snellObfs.value = cfg.obfs
        else hysteriaObfs.value = cfg.obfs
    }
    if (typeof cfg.mode === 'string') snellV6Mode.value = cfg.mode
    if (typeof cfg.target === 'string') dokodemoTarget.value = cfg.target
    if (typeof cfg.allow_anonymous === 'boolean') allowAnonymous.value = cfg.allow_anonymous
    if (typeof cfg.salamander === 'string') hy2Salamander.value = cfg.salamander
    if (typeof cfg.recv_bps === 'number') hy2RecvBps.value = cfg.recv_bps
    if (typeof cfg.max_connections === 'number') maxConnections.value = cfg.max_connections
    if (typeof cfg.handshake_timeout_secs === 'number') {
        handshakeTimeoutSecs.value = cfg.handshake_timeout_secs
    }

    const tr = cfg.transport as Record<string, unknown> | undefined
    if (tr && typeof tr === 'object') {
        transportType.value = typeof tr.type === 'string' ? tr.type : 'tcp'
        if (typeof tr.path === 'string') wsPath.value = tr.path
        if (typeof tr.host === 'string') wsHost.value = tr.host
        if (typeof tr.service_name === 'string') grpcService.value = tr.service_name
        if (typeof tr.authority === 'string') grpcAuthority.value = tr.authority
        if (typeof tr.mode === 'string') {
            if (transportType.value === 'xhttp') xhttpMode.value = tr.mode
            if (transportType.value === 'obfs') obfsMode.value = tr.mode
        }
        if (Array.isArray(tr.hosts)) h2Hosts.value = tr.hosts.join(', ')
        if (typeof tr.security === 'string') mkcpSecurity.value = tr.security
        if (typeof tr.seed === 'string') mkcpSeed.value = tr.seed
        if (typeof tr.header === 'string') mkcpHeader.value = tr.header
        if (typeof tr.dns_domain === 'string') mkcpDnsDomain.value = tr.dns_domain
        if (typeof tr.version === 'number') shadowTlsVersion.value = tr.version
        if (typeof tr.handshake === 'string') shadowTlsHandshake.value = tr.handshake
        if (typeof tr.password === 'string') shadowTlsPassword.value = tr.password
        if (typeof tr.strict_mode === 'boolean') shadowTlsStrict.value = tr.strict_mode
    }

    const tls = cfg.tls as Record<string, unknown> | undefined
    const reality = cfg.reality as Record<string, unknown> | undefined
    if (reality && typeof reality === 'object') {
        securityMode.value = 'reality'
        if (typeof reality.private_key === 'string') realityPrivateKey.value = reality.private_key
        if (typeof reality.public_key === 'string') realityPublicKey.value = reality.public_key
        if (typeof reality.dest === 'string') realityDest.value = reality.dest
        if (Array.isArray(reality.server_names)) {
            realityServerNames.value = reality.server_names.join(', ')
        }
        if (Array.isArray(reality.short_ids)) {
            realityShortIds.value = reality.short_ids.join(', ')
        }
    } else if (tls && typeof tls === 'object') {
        securityMode.value = 'tls'
        if (typeof tls.cert_pem === 'string' || typeof tls.key_pem === 'string') {
            tlsInputMode.value = 'pem'
            tlsCertPem.value = String(tls.cert_pem ?? '')
            tlsKeyPem.value = String(tls.key_pem ?? '')
        } else {
            tlsInputMode.value = 'path'
            tlsCertPath.value = String(tls.cert_path ?? '')
            tlsKeyPath.value = String(tls.key_path ?? '')
        }
        if (Array.isArray(tls.alpn)) tlsAlpn.value = tls.alpn.join(', ')
        if (Array.isArray(tls.server_names)) tlsServerNames.value = tls.server_names.join(', ')
    }

    // Preserve any unknown top-level and nested extension keys so renaming a node never drops them.
    const preservedExtra = extractUnknownObjectKeys(cfg, KNOWN_TOP_KEYS)
    if (isPlainObject(tr)) {
        const extraTr = extractUnknownObjectKeys(tr, KNOWN_TRANSPORT_KEYS)
        if (Object.keys(extraTr).length > 0) preservedExtra.transport = extraTr
    }
    if (isPlainObject(tls)) {
        const extraTls = extractUnknownObjectKeys(tls, KNOWN_TLS_KEYS)
        if (Object.keys(extraTls).length > 0) preservedExtra.tls = extraTls
    }
    if (isPlainObject(reality)) {
        const extraReality = extractUnknownObjectKeys(reality, KNOWN_REALITY_KEYS)
        if (Object.keys(extraReality).length > 0) preservedExtra.reality = extraReality
    }
    extraConfigJson.value = Object.keys(preservedExtra).length > 0 ? JSON.stringify(preservedExtra, null, 2) : ''
}

watch(
    () => [props.open, props.editing] as const,
    ([isOpen, item]) => {
        if (!isOpen) return
        if (item) {
            hydrateFromEditing(item)
        } else {
            resetFormForCreate()
        }
    },
    { immediate: true },
)

function onProtocolChange() {
    const meta = getProtocolMeta(protocol.value)
    if (!props.editing) {
        port.value = meta.defaultPort
        tag.value = `${meta.value}-${meta.defaultPort}`
        name.value = `${meta.label} 节点`
        if (protocol.value === 'shadowsocks') {
            const bytes = ss2022KeyBytes(ssMethod.value)
            ssPassword.value = bytes ? randomBase64Bytes(bytes) : randomSecret(20)
        }
        users.value =
            meta.userKind === 'none'
                ? []
                : [createDefaultUser(meta.userKind, 1, { protocol: protocol.value, ssMethod: ssMethod.value })]
    }
    if (meta.requiresTls && securityMode.value !== 'tls') {
        securityMode.value = 'tls'
    }
    if (meta.integratedQuic) {
        transportType.value = 'tcp'
    }
}

function buildConfigObject(): Record<string, unknown> {
    const cfg: Record<string, unknown> = {}
    const meta = protoMeta.value

    if (protocol.value === 'shadowsocks') {
        cfg.method = ssMethod.value
        if (ssPassword.value.trim()) cfg.password = ssPassword.value.trim()
        cfg.udp = udpEnabled.value
    } else if (protocol.value === 'snell') {
        cfg.psk = snellPsk.value.trim()
        if (snellObfs.value && snellObfs.value !== 'none') cfg.obfs = snellObfs.value
    } else if (protocol.value === 'snell-v6') {
        cfg.psk = snellPsk.value.trim()
        cfg.mode = snellV6Mode.value
    } else if (protocol.value === 'dokodemo') {
        if (dokodemoTarget.value.trim()) cfg.target = dokodemoTarget.value.trim()
        cfg.udp = udpEnabled.value
    } else if (protocol.value === 'hysteria') {
        if (hysteriaObfs.value.trim()) cfg.obfs = hysteriaObfs.value.trim()
        if (allowAnonymous.value) cfg.allow_anonymous = true
    } else if (protocol.value === 'hysteria2') {
        if (hy2Salamander.value.trim()) cfg.salamander = hy2Salamander.value.trim()
        if (hy2RecvBps.value && hy2RecvBps.value > 0) cfg.recv_bps = hy2RecvBps.value
        cfg.udp = udpEnabled.value
    } else if (protocol.value === 'masque') {
        if (allowAnonymous.value) cfg.allow_anonymous = true
    }

    if (!meta.integratedQuic && transportType.value !== 'tcp') {
        const tr: Record<string, unknown> = { type: transportType.value }
        if (transportType.value === 'ws' || transportType.value === 'httpupgrade') {
            if (wsPath.value.trim()) tr.path = wsPath.value.trim()
            if (wsHost.value.trim()) tr.host = wsHost.value.trim()
        } else if (transportType.value === 'grpc') {
            if (grpcService.value.trim()) tr.service_name = grpcService.value.trim()
            if (grpcAuthority.value.trim()) tr.authority = grpcAuthority.value.trim()
        } else if (transportType.value === 'xhttp') {
            if (wsPath.value.trim()) tr.path = wsPath.value.trim()
            if (wsHost.value.trim()) tr.host = wsHost.value.trim()
            tr.mode = xhttpMode.value
        } else if (transportType.value === 'h2') {
            if (wsPath.value.trim()) tr.path = wsPath.value.trim()
            const hosts = splitCsv(h2Hosts.value)
            if (hosts.length > 0) tr.hosts = hosts
        } else if (transportType.value === 'mkcp') {
            tr.security = mkcpSecurity.value
            if (mkcpSeed.value.trim()) tr.seed = mkcpSeed.value.trim()
            tr.header = mkcpHeader.value
            if (mkcpHeader.value === 'dns' && mkcpDnsDomain.value.trim()) {
                tr.dns_domain = mkcpDnsDomain.value.trim()
            }
        } else if (transportType.value === 'obfs') {
            tr.mode = obfsMode.value
        } else if (transportType.value === 'shadowtls') {
            tr.version = shadowTlsVersion.value
            tr.handshake = shadowTlsHandshake.value.trim()
            if (shadowTlsPassword.value.trim()) tr.password = shadowTlsPassword.value.trim()
            tr.strict_mode = shadowTlsStrict.value
        }
        cfg.transport = tr
    }

    if (securityMode.value === 'tls') {
        const tls: Record<string, unknown> =
            tlsInputMode.value === 'pem'
                ? { cert_pem: tlsCertPem.value, key_pem: tlsKeyPem.value }
                : { cert_path: tlsCertPath.value.trim(), key_path: tlsKeyPath.value.trim() }
        const alpn = splitCsv(tlsAlpn.value)
        if (alpn.length > 0) tls.alpn = alpn
        const sni = splitCsv(tlsServerNames.value)
        if (sni.length > 0) tls.server_names = sni
        cfg.tls = tls
    } else if (securityMode.value === 'reality') {
        const reality: Record<string, unknown> = {
            private_key: realityPrivateKey.value.trim(),
            dest: realityDest.value.trim(),
        }
        if (realityPublicKey.value.trim()) {
            reality.public_key = realityPublicKey.value.trim()
        }
        const sni = splitCsv(realityServerNames.value)
        if (sni.length > 0) reality.server_names = sni
        const sids = splitCsv(realityShortIds.value)
        if (sids.length > 0) reality.short_ids = sids
        cfg.reality = reality
    }

    if (maxConnections.value && maxConnections.value > 0) {
        cfg.max_connections = maxConnections.value
    }
    if (handshakeTimeoutSecs.value && handshakeTimeoutSecs.value > 0) {
        cfg.handshake_timeout_secs = handshakeTimeoutSecs.value
    }

    let merged = cfg
    if (extraConfigJson.value.trim()) {
        const parsed = JSON.parse(extraConfigJson.value)
        if (!isPlainObject(parsed)) {
            throw new Error('附加配置必须是 JSON 对象')
        }
        merged = deepMergeObjects(cfg, parsed)
    }

    return merged
}

function cleanUsers(): Record<string, unknown>[] {
    return users.value.map((u) => {
        const out: Record<string, unknown> = {}
        for (const [k, v] of Object.entries(u)) {
            if (v === '' || v === null || v === undefined) continue
            if ((k === 'speed_limit_bps' || k === 'device_limit') && Number(v) <= 0) continue
            out[k] = k === 'speed_limit_bps' || k === 'device_limit' ? Number(v) : v
        }
        return out
    })
}

const previewNodeSpec = computed(() => {
    try {
        const cfg = buildConfigObject()
        return JSON.stringify(
            {
                node_id: props.editing?.id ?? '<auto>',
                tag: tag.value.trim() || `${protocol.value}-${port.value}`,
                type: protocol.value,
                listen: listen.value.trim() || '0.0.0.0',
                port: Number(port.value),
                ...cfg,
                users: cleanUsers(),
            },
            null,
            2,
        )
    } catch (e) {
        return `JSON 配置错误: ${e instanceof Error ? e.message : String(e)}`
    }
})

function addUser() {
    users.value.push(
        createDefaultUser(protoMeta.value.userKind, users.value.length + 1, {
            protocol: protocol.value,
            ssMethod: ssMethod.value,
        }),
    )
}

function removeUser(idx: number) {
    users.value.splice(idx, 1)
}

function submit() {
    error.value = ''
    if (!machineId.value) {
        error.value = '请先选择目标 Rose Agent 机器'
        return
    }
    if (!name.value.trim()) {
        error.value = '请输入节点名称'
        return
    }
    if (!port.value || port.value < 1 || port.value > 65535) {
        error.value = '端口范围必须是 1 ~ 65535'
        return
    }

    // Explicit validation for required fields (footer button is type="button" so it also works from JSON Preview tab).
    if ((protocol.value === 'snell' || protocol.value === 'snell-v6') && !snellPsk.value.trim()) {
        error.value = 'Snell 节点必须填写 PSK 密钥'
        return
    }
    if (protocol.value === 'dokodemo' && !dokodemoTarget.value.trim()) {
        error.value = 'Dokodemo-Door 节点必须填写固定转发目标'
        return
    }
    if (securityMode.value === 'tls') {
        if (tlsInputMode.value === 'path') {
            if (!tlsCertPath.value.trim() || !tlsKeyPath.value.trim()) {
                error.value = 'TLS 证书路径模式下必须填写 cert_path 和 key_path'
                return
            }
        } else if (!tlsCertPem.value.trim() || !tlsKeyPem.value.trim()) {
            error.value = 'TLS 内联 PEM 模式下必须填写 cert_pem 和 key_pem'
            return
        }
    } else if (securityMode.value === 'reality') {
        if (!realityPrivateKey.value.trim() || !realityDest.value.trim()) {
            error.value = 'REALITY 模式下必须填写 X25519 private_key 和 dest'
            return
        }
    }

    // Validate required per-user credentials according to protocol userKind.
    const kind = protoMeta.value.userKind
    for (let i = 0; i < users.value.length; i++) {
        const u = users.value[i]
        const strField = (key: string) => (typeof u[key] === 'string' ? (u[key] as string).trim() : '')
        if ((kind === 'vless' || kind === 'vmess') && !strField('uuid')) {
            error.value = `第 ${i + 1} 个用户缺少必填的 UUID`
            return
        }
        if (kind === 'password' && !strField('password')) {
            error.value = `第 ${i + 1} 个用户缺少必填的密码`
            return
        }
        if (kind === 'snell' && !strField('key')) {
            error.value = `第 ${i + 1} 个用户缺少必填的 User Key`
            return
        }
        if (kind === 'hysteria' && !strField('auth')) {
            error.value = `第 ${i + 1} 个用户缺少必填的 Auth 密钥`
            return
        }
        if (kind === 'tuic' && (!strField('uuid') || !strField('password'))) {
            error.value = `第 ${i + 1} 个 TUIC 用户必须同时填写 UUID 和密码`
            return
        }
        if (kind === 'userpass' && (!strField('username') || !strField('password'))) {
            error.value = `第 ${i + 1} 个用户必须同时填写 username 和 password`
            return
        }
    }

    // Validate Shadowsocks 2022 PSK byte length before submit so Rose Agent never fails to start.
    if (protocol.value === 'shadowsocks') {
        const requiredBytes = ss2022KeyBytes(ssMethod.value)
        if (requiredBytes) {
            const masterLen = base64DecodedByteLength(ssPassword.value)
            if (masterLen !== requiredBytes) {
                error.value = `${ssMethod.value} 要求主密钥为 Base64 编码的 ${requiredBytes} 字节 PSK（可点击「生成」自动生成）`
                return
            }
            for (let i = 0; i < users.value.length; i++) {
                const pw = typeof users.value[i].password === 'string' ? (users.value[i].password as string) : ''
                if (base64DecodedByteLength(pw) !== requiredBytes) {
                    error.value = `${ssMethod.value} 要求第 ${i + 1} 个用户的密钥为 Base64 编码的 ${requiredBytes} 字节 PSK`
                    return
                }
            }
        }
    }

    let cfg: Record<string, unknown>
    try {
        cfg = buildConfigObject()
    } catch (e) {
        error.value = `扩展 JSON 格式无效: ${e instanceof Error ? e.message : String(e)}`
        return
    }

    const finalUsers = cleanUsers()
    const finalTag = tag.value.trim() || `${protocol.value}-${port.value}`

    if (props.editing) {
        emit('update', props.editing.id, {
            name: name.value.trim(),
            tag: finalTag,
            protocol: protocol.value,
            listen: listen.value.trim() || '0.0.0.0',
            port: Number(port.value),
            enabled: enabled.value,
            config: cfg,
            users: finalUsers,
        })
    } else {
        emit('create', {
            machine_id: machineId.value,
            name: name.value.trim(),
            tag: finalTag,
            protocol: protocol.value,
            listen: listen.value.trim() || '0.0.0.0',
            port: Number(port.value),
            enabled: enabled.value,
            config: cfg,
            users: finalUsers,
        })
    }
}
</script>

<template>
    <ModalShell
        :open="open"
        :title="editing ? `编辑节点 #${editing.id}` : '新增 Rose 节点'"
        subtitle="保存后写入 SQLite，并把 revision 推送给在线的 Rose Agent"
        width="max-w-4xl"
        body-class="px-5 py-4"
        @close="emit('close')">
        <template #head-actions>
            <div class="flex rounded-md bg-base-200/80 p-0.5">
                <button
                    v-for="tab in [
                        { key: 'form', label: '可视化配置' },
                        { key: 'json', label: 'JSON 预览' },
                    ]"
                    :key="tab.key"
                    type="button"
                    class="rounded-[5px] px-2.5 py-1 text-[11.5px] transition-colors"
                    :class="
                        activeTab === tab.key
                            ? 'bg-base-300/80 text-base-content'
                            : 'text-base-content/60 hover:text-base-content/80'
                    "
                    @click="activeTab = tab.key as 'form' | 'json'">
                    {{ tab.label }}
                </button>
            </div>
        </template>

        <div v-if="error" class="mb-3 flex items-start gap-2 rounded-lg bg-error/10 px-3 py-2 text-[11.5px] text-error">
            <span class="dot dot-error mt-1.5" />
            {{ error }}
        </div>

        <!-- JSON 预览 -->
        <div v-if="activeTab === 'json'" class="code-surface overflow-hidden">
            <div class="flex items-center justify-between border-b border-base-300/70 px-3 py-1.5">
                <span class="micro">sync_nodes.nodes[]</span>
                <span class="num text-[11px] text-base-content/70">只读</span>
            </div>
            <pre
                class="max-h-[58vh] overflow-auto p-3.5 text-[11.5px] leading-relaxed"><code class="num">{{ previewNodeSpec }}</code></pre>
        </div>

        <!-- 表单 -->
        <form v-else id="node-form" class="flex flex-col gap-5" @submit.prevent="submit">
            <!-- 基础配置 -->
            <section>
                <div class="mb-3 flex items-center gap-2.5">
                    <span class="micro">基础配置</span>
                    <span class="h-px flex-1 bg-base-300/60" />
                    <span class="sub num">#{{ editing?.id ?? 'auto' }}</span>
                </div>
                <div class="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
                    <div>
                        <label class="field-label" for="node-machine">目标机器</label>
                        <select
                            id="node-machine"
                            v-model="machineId"
                            class="select select-sm w-full"
                            :disabled="Boolean(editing)"
                            required>
                            <option value="" disabled>选择 Rose Agent 机器</option>
                            <option v-for="m in machines" :key="m.machine_id" :value="m.machine_id">
                                {{ m.name }} · {{ m.machine_id }}{{ m.online ? '' : '（离线）' }}
                            </option>
                        </select>
                    </div>

                    <div>
                        <label class="field-label" for="node-protocol">代理协议</label>
                        <select
                            id="node-protocol"
                            v-model="protocol"
                            class="select select-sm num w-full text-[12px]"
                            @change="onProtocolChange">
                            <option v-for="p in ROSE_PROTOCOLS" :key="p.value" :value="p.value">
                                {{ p.label }} · {{ p.value }}
                            </option>
                        </select>
                    </div>

                    <div>
                        <label class="field-label" for="node-name">节点名称</label>
                        <input id="node-name" v-model="name" type="text" class="input input-sm w-full" required />
                    </div>

                    <div>
                        <label class="field-label" for="node-tag">Inbound Tag</label>
                        <input
                            id="node-tag"
                            v-model="tag"
                            type="text"
                            class="input input-sm num w-full text-[12px]"
                            placeholder="vless-443" />
                    </div>

                    <div>
                        <label class="field-label" for="node-listen">监听地址</label>
                        <input
                            id="node-listen"
                            v-model="listen"
                            type="text"
                            class="input input-sm num w-full text-[12px]"
                            placeholder="0.0.0.0" />
                    </div>

                    <div>
                        <label class="field-label" for="node-port">监听端口</label>
                        <input
                            id="node-port"
                            v-model.number="port"
                            type="number"
                            min="1"
                            max="65535"
                            class="input input-sm num w-full text-[12px]"
                            required />
                    </div>
                </div>

                <div class="mt-3 flex flex-wrap items-center justify-between gap-2">
                    <p class="sub max-w-lg text-base-content/60">{{ protoMeta.description }}</p>
                    <label class="flex cursor-pointer items-center gap-2">
                        <input v-model="enabled" type="checkbox" class="toggle toggle-primary toggle-xs" />
                        <span class="text-[11.5px] text-base-content/70">启用并下发该节点</span>
                    </label>
                </div>
            </section>

            <!-- 协议专有参数 -->
            <section
                v-if="
                    ['shadowsocks', 'snell', 'snell-v6', 'dokodemo', 'hysteria', 'hysteria2', 'masque'].includes(
                        protocol,
                    )
                ">
                <div class="mb-3 flex items-center gap-2.5">
                    <span class="micro">{{ protoMeta.label }} 参数</span>
                    <span class="h-px flex-1 bg-base-300/60" />
                </div>
                <div class="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
                    <template v-if="protocol === 'shadowsocks'">
                        <div>
                            <label class="field-label">加密方式</label>
                            <select
                                v-model="ssMethod"
                                class="select select-sm num w-full text-[12px]"
                                @change="onSsMethodChange">
                                <option v-for="m in SS_METHODS" :key="m" :value="m">{{ m }}</option>
                            </select>
                        </div>
                        <div>
                            <label class="field-label">
                                主密码 / Server PSK
                                <span v-if="ss2022Bytes" class="text-primary">({{ ss2022Bytes }}B Base64 必填)</span>
                            </label>
                            <div class="flex gap-1.5">
                                <input
                                    v-model="ssPassword"
                                    type="text"
                                    class="input input-sm num w-full text-[12px]"
                                    :placeholder="
                                        ss2022Bytes ? `Base64 编码 ${ss2022Bytes} 字节 PSK` : '单用户/默认密码'
                                    " />
                                <button
                                    type="button"
                                    class="btn btn-sm h-8 min-h-8 shrink-0 px-2 text-[11.5px] font-normal"
                                    @click="regenerateSsServerPsk">
                                    生成
                                </button>
                            </div>
                        </div>
                        <div class="flex items-end pb-1.5">
                            <label class="flex cursor-pointer items-center gap-2">
                                <input v-model="udpEnabled" type="checkbox" class="checkbox checkbox-xs" />
                                <span class="text-[11.5px] text-base-content/70">同时启用 UDP 转发</span>
                            </label>
                        </div>
                    </template>

                    <template v-else-if="protocol === 'snell'">
                        <div class="sm:col-span-2">
                            <label class="field-label">PSK 密钥</label>
                            <input
                                v-model="snellPsk"
                                type="text"
                                class="input input-sm num w-full text-[12px]"
                                required />
                        </div>
                        <div>
                            <label class="field-label">混淆模式</label>
                            <select v-model="snellObfs" class="select select-sm num w-full text-[12px]">
                                <option value="none">none</option>
                                <option value="http">http</option>
                                <option value="tls">tls</option>
                            </select>
                        </div>
                    </template>

                    <template v-else-if="protocol === 'snell-v6'">
                        <div class="sm:col-span-2">
                            <label class="field-label">PSK 密钥</label>
                            <input
                                v-model="snellPsk"
                                type="text"
                                class="input input-sm num w-full text-[12px]"
                                required />
                        </div>
                        <div>
                            <label class="field-label">模式</label>
                            <select v-model="snellV6Mode" class="select select-sm num w-full text-[12px]">
                                <option value="default">default</option>
                                <option value="unshaped">unshaped</option>
                                <option value="unsafe-raw">unsafe-raw</option>
                            </select>
                        </div>
                    </template>

                    <template v-else-if="protocol === 'dokodemo'">
                        <div class="sm:col-span-2">
                            <label class="field-label">固定转发目标</label>
                            <input
                                v-model="dokodemoTarget"
                                type="text"
                                class="input input-sm num w-full text-[12px]"
                                placeholder="127.0.0.1:8080" />
                        </div>
                        <div class="flex items-end pb-1.5">
                            <label class="flex cursor-pointer items-center gap-2">
                                <input v-model="udpEnabled" type="checkbox" class="checkbox checkbox-xs" />
                                <span class="text-[11.5px] text-base-content/70">启用 UDP 转发</span>
                            </label>
                        </div>
                    </template>

                    <template v-else-if="protocol === 'hysteria2'">
                        <div>
                            <label class="field-label">Salamander 混淆密码</label>
                            <input v-model="hy2Salamander" type="text" class="input input-sm num w-full text-[12px]" />
                        </div>
                        <div>
                            <label class="field-label">接收限速 recv_bps</label>
                            <input
                                v-model.number="hy2RecvBps"
                                type="number"
                                class="input input-sm num w-full text-[12px]"
                                placeholder="字节/秒，可留空" />
                        </div>
                        <div class="flex items-end pb-1.5">
                            <label class="flex cursor-pointer items-center gap-2">
                                <input v-model="udpEnabled" type="checkbox" class="checkbox checkbox-xs" />
                                <span class="text-[11.5px] text-base-content/70">允许 UDP</span>
                            </label>
                        </div>
                    </template>

                    <template v-else-if="protocol === 'hysteria' || protocol === 'masque'">
                        <div v-if="protocol === 'hysteria'" class="sm:col-span-2">
                            <label class="field-label">XPlus 混淆密码</label>
                            <input v-model="hysteriaObfs" type="text" class="input input-sm num w-full text-[12px]" />
                        </div>
                        <div class="flex items-end pb-1.5">
                            <label class="flex cursor-pointer items-center gap-2">
                                <input v-model="allowAnonymous" type="checkbox" class="checkbox checkbox-xs" />
                                <span class="text-[11.5px] text-base-content/70">无用户时允许匿名</span>
                            </label>
                        </div>
                    </template>
                </div>
            </section>

            <!-- 传输层 + 安全层 -->
            <div class="grid grid-cols-1 gap-6 lg:grid-cols-2">
                <section>
                    <div class="mb-3 flex items-center gap-2.5">
                        <span class="micro">传输层</span>
                        <span class="h-px flex-1 bg-base-300/60" />
                    </div>
                    <p v-if="protoMeta.integratedQuic" class="sub leading-relaxed">
                        {{ protoMeta.label }} 使用内置 QUIC 传输层，无需额外配置外部 transport。
                    </p>
                    <div v-else class="flex flex-col gap-2.5">
                        <select v-model="transportType" class="select select-sm num w-full text-[12px]">
                            <option v-for="t in ROSE_TRANSPORTS" :key="t.value" :value="t.value">
                                {{ t.label }}
                            </option>
                        </select>

                        <template v-if="['ws', 'httpupgrade', 'xhttp'].includes(transportType)">
                            <input
                                v-model="wsPath"
                                type="text"
                                class="input input-sm num w-full text-[12px]"
                                placeholder="Path，例如 /ws" />
                            <input
                                v-model="wsHost"
                                type="text"
                                class="input input-sm num w-full text-[12px]"
                                placeholder="Host（可选）" />
                            <select
                                v-if="transportType === 'xhttp'"
                                v-model="xhttpMode"
                                class="select select-sm num w-full text-[12px]">
                                <option value="auto">auto</option>
                                <option value="packet-up">packet-up</option>
                                <option value="stream-up">stream-up</option>
                                <option value="stream-one">stream-one</option>
                            </select>
                        </template>

                        <template v-else-if="transportType === 'grpc'">
                            <input
                                v-model="grpcService"
                                type="text"
                                class="input input-sm num w-full text-[12px]"
                                placeholder="service_name" />
                            <input
                                v-model="grpcAuthority"
                                type="text"
                                class="input input-sm num w-full text-[12px]"
                                placeholder="authority（可选）" />
                        </template>

                        <template v-else-if="transportType === 'h2'">
                            <input
                                v-model="wsPath"
                                type="text"
                                class="input input-sm num w-full text-[12px]"
                                placeholder="Path，例如 /h2" />
                            <input
                                v-model="h2Hosts"
                                type="text"
                                class="input input-sm num w-full text-[12px]"
                                placeholder="hosts，逗号分隔（可选）" />
                        </template>

                        <template v-else-if="transportType === 'mkcp'">
                            <select v-model="mkcpSecurity" class="select select-sm num w-full text-[12px]">
                                <option value="none">none</option>
                                <option value="original">original</option>
                                <option value="aes-128-gcm">aes-128-gcm</option>
                            </select>
                            <input
                                v-model="mkcpSeed"
                                type="text"
                                class="input input-sm num w-full text-[12px]"
                                placeholder="seed（可选）" />
                            <select v-model="mkcpHeader" class="select select-sm num w-full text-[12px]">
                                <option value="none">none</option>
                                <option value="srtp">srtp</option>
                                <option value="utp">utp</option>
                                <option value="wechat-video">wechat-video</option>
                                <option value="dtls">dtls</option>
                                <option value="wireguard">wireguard</option>
                                <option value="dns">dns</option>
                            </select>
                            <input
                                v-if="mkcpHeader === 'dns'"
                                v-model="mkcpDnsDomain"
                                type="text"
                                class="input input-sm num w-full text-[12px]"
                                placeholder="dns_domain" />
                        </template>

                        <template v-else-if="transportType === 'obfs'">
                            <select v-model="obfsMode" class="select select-sm num w-full text-[12px]">
                                <option value="http">http</option>
                                <option value="tls">tls</option>
                            </select>
                        </template>

                        <template v-else-if="transportType === 'shadowtls'">
                            <div class="grid grid-cols-2 gap-2">
                                <select v-model.number="shadowTlsVersion" class="select select-sm w-full">
                                    <option :value="3">ShadowTLS v3</option>
                                    <option :value="2">ShadowTLS v2</option>
                                    <option :value="1">ShadowTLS v1</option>
                                </select>
                                <label class="flex cursor-pointer items-center gap-1.5">
                                    <input v-model="shadowTlsStrict" type="checkbox" class="checkbox checkbox-xs" />
                                    <span class="num text-[11px] text-base-content/70">strict</span>
                                </label>
                            </div>
                            <input
                                v-model="shadowTlsHandshake"
                                type="text"
                                class="input input-sm num w-full text-[12px]"
                                placeholder="handshake，例如 www.bing.com:443" />
                            <input
                                v-model="shadowTlsPassword"
                                type="text"
                                class="input input-sm num w-full text-[12px]"
                                placeholder="password" />
                        </template>
                    </div>
                </section>

                <section>
                    <div class="mb-3 flex items-center gap-2.5">
                        <span class="micro">安全层</span>
                        <span class="h-px flex-1 bg-base-300/60" />
                    </div>
                    <div class="flex flex-col gap-2.5">
                        <div class="flex gap-0.5 rounded-lg bg-base-200/80 p-0.5">
                            <button
                                type="button"
                                class="flex-1 rounded-md py-1.5 text-[11.5px] transition-colors disabled:opacity-25"
                                :class="
                                    securityMode === 'none'
                                        ? 'bg-base-300/80 text-base-content'
                                        : 'text-base-content/60 hover:text-base-content/80'
                                "
                                :disabled="protoMeta.requiresTls"
                                @click="securityMode = 'none'">
                                无加密
                            </button>
                            <button
                                type="button"
                                class="flex-1 rounded-md py-1.5 text-[11.5px] transition-colors"
                                :class="
                                    securityMode === 'tls'
                                        ? 'bg-info/20 text-info'
                                        : 'text-base-content/60 hover:text-base-content/80'
                                "
                                @click="securityMode = 'tls'">
                                TLS 1.3
                            </button>
                            <button
                                type="button"
                                class="flex-1 rounded-md py-1.5 text-[11.5px] transition-colors disabled:opacity-25"
                                :class="
                                    securityMode === 'reality'
                                        ? 'bg-secondary/20 text-secondary'
                                        : 'text-base-content/60 hover:text-base-content/80'
                                "
                                :disabled="protoMeta.integratedQuic"
                                @click="securityMode = 'reality'">
                                REALITY
                            </button>
                        </div>

                        <template v-if="securityMode === 'tls'">
                            <div class="flex gap-4 py-0.5">
                                <label
                                    class="flex cursor-pointer items-center gap-1.5 text-[11px] text-base-content/65">
                                    <input v-model="tlsInputMode" value="path" type="radio" class="radio radio-xs" />
                                    证书路径
                                </label>
                                <label
                                    class="flex cursor-pointer items-center gap-1.5 text-[11px] text-base-content/65">
                                    <input v-model="tlsInputMode" value="pem" type="radio" class="radio radio-xs" />
                                    内联 PEM
                                </label>
                            </div>
                            <template v-if="tlsInputMode === 'path'">
                                <input
                                    v-model="tlsCertPath"
                                    type="text"
                                    class="input input-sm num w-full text-[12px]"
                                    placeholder="cert_path" />
                                <input
                                    v-model="tlsKeyPath"
                                    type="text"
                                    class="input input-sm num w-full text-[12px]"
                                    placeholder="key_path" />
                            </template>
                            <template v-else>
                                <textarea
                                    v-model="tlsCertPem"
                                    rows="2"
                                    class="textarea textarea-sm num w-full text-[11px]"
                                    placeholder="-----BEGIN CERTIFICATE-----" />
                                <textarea
                                    v-model="tlsKeyPem"
                                    rows="2"
                                    class="textarea textarea-sm num w-full text-[11px]"
                                    placeholder="-----BEGIN PRIVATE KEY-----" />
                            </template>
                            <div class="grid grid-cols-2 gap-2">
                                <input
                                    v-model="tlsAlpn"
                                    type="text"
                                    class="input input-sm num w-full text-[11.5px]"
                                    placeholder="ALPN，如 h2,http/1.1" />
                                <input
                                    v-model="tlsServerNames"
                                    type="text"
                                    class="input input-sm num w-full text-[11.5px]"
                                    placeholder="SNI 列表" />
                            </div>
                        </template>

                        <template v-else-if="securityMode === 'reality'">
                            <input
                                v-model="realityPrivateKey"
                                type="text"
                                class="input input-sm num w-full text-[12px]"
                                placeholder="X25519 private_key（服务端私钥）" />
                            <input
                                v-model="realityPublicKey"
                                type="text"
                                class="input input-sm num w-full text-[12px]"
                                placeholder="X25519 public_key（客户端订阅用 pbk，可选）" />
                            <input
                                v-model="realityDest"
                                type="text"
                                class="input input-sm num w-full text-[12px]"
                                placeholder="dest，如 www.microsoft.com:443" />
                            <div class="grid grid-cols-2 gap-2">
                                <input
                                    v-model="realityServerNames"
                                    type="text"
                                    class="input input-sm num w-full text-[11.5px]"
                                    placeholder="server_names" />
                                <input
                                    v-model="realityShortIds"
                                    type="text"
                                    class="input input-sm num w-full text-[11.5px]"
                                    placeholder="short_ids" />
                            </div>
                        </template>
                        <p v-else class="sub leading-relaxed">
                            明文传输。仅建议在内网或已有外层加密（如 ShadowTLS）时使用。
                        </p>
                    </div>
                </section>
            </div>

            <!-- 用户 -->
            <section v-if="protoMeta.userKind !== 'none'">
                <div class="mb-3 flex items-center gap-2.5">
                    <span class="micro">节点用户</span>
                    <span class="num text-[11px] text-base-content/70">{{ users.length }}</span>
                    <span class="h-px flex-1 bg-base-300/60" />
                    <button type="button" class="act !text-primary" @click="addUser">+ 添加用户</button>
                </div>

                <div v-if="users.length === 0" class="sub py-3">
                    暂无用户。SOCKS5 / HTTP / Mixed 无用户时表示免认证。
                </div>

                <div class="flex flex-col gap-1.5">
                    <div
                        v-for="(u, idx) in users"
                        :key="idx"
                        class="grid grid-cols-1 items-center gap-2 rounded-lg bg-base-200/60 p-2 md:grid-cols-12">
                        <template v-if="protoMeta.userKind === 'vless' || protoMeta.userKind === 'vmess'">
                            <input
                                v-model="u.name"
                                type="text"
                                class="input input-xs w-full md:col-span-2"
                                placeholder="备注名" />
                            <div class="flex gap-1 md:col-span-5">
                                <input
                                    v-model="u.uuid"
                                    type="text"
                                    class="input input-xs num w-full text-[11px]"
                                    placeholder="UUID"
                                    required />
                                <button type="button" class="act shrink-0 !px-1.5" @click="u.uuid = randomUuid()">
                                    随机
                                </button>
                            </div>
                            <input
                                v-if="protoMeta.userKind === 'vless'"
                                v-model="u.flow"
                                type="text"
                                class="input input-xs num text-[11px] md:col-span-2"
                                placeholder="flow" />
                            <input
                                v-model.number="u.device_limit"
                                type="number"
                                min="0"
                                class="input input-xs num text-[11px]"
                                :class="protoMeta.userKind === 'vless' ? 'md:col-span-2' : 'md:col-span-4'"
                                placeholder="设备数" />
                        </template>

                        <template v-else-if="protoMeta.userKind === 'password'">
                            <input
                                v-model="u.name"
                                type="text"
                                class="input input-xs w-full md:col-span-3"
                                placeholder="用户名" />
                            <div class="flex gap-1 md:col-span-6">
                                <input
                                    v-model="u.password"
                                    type="text"
                                    class="input input-xs num w-full text-[11px]"
                                    placeholder="密码"
                                    required />
                                <button
                                    type="button"
                                    class="act shrink-0 !px-1.5"
                                    @click="
                                        u.password = ss2022Bytes ? randomBase64Bytes(ss2022Bytes) : randomSecret(20)
                                    ">
                                    随机
                                </button>
                            </div>
                            <input
                                v-model.number="u.device_limit"
                                type="number"
                                min="0"
                                class="input input-xs num text-[11px] md:col-span-2"
                                placeholder="设备数" />
                        </template>

                        <template v-else-if="protoMeta.userKind === 'snell'">
                            <input
                                v-model="u.name"
                                type="text"
                                class="input input-xs w-full md:col-span-3"
                                placeholder="用户名" />
                            <div class="flex gap-1 md:col-span-6">
                                <input
                                    v-model="u.key"
                                    type="text"
                                    class="input input-xs num w-full text-[11px]"
                                    placeholder="User Key"
                                    required />
                                <button type="button" class="act shrink-0 !px-1.5" @click="u.key = randomSecret(24)">
                                    随机
                                </button>
                            </div>
                            <input
                                v-model.number="u.device_limit"
                                type="number"
                                min="0"
                                class="input input-xs num text-[11px] md:col-span-2"
                                placeholder="设备数" />
                        </template>

                        <template v-else-if="protoMeta.userKind === 'hysteria'">
                            <input
                                v-model="u.name"
                                type="text"
                                class="input input-xs w-full md:col-span-3"
                                placeholder="用户名" />
                            <div class="flex gap-1 md:col-span-6">
                                <input
                                    v-model="u.auth"
                                    type="text"
                                    class="input input-xs num w-full text-[11px]"
                                    placeholder="Auth 密钥"
                                    required />
                                <button type="button" class="act shrink-0 !px-1.5" @click="u.auth = randomSecret(20)">
                                    随机
                                </button>
                            </div>
                            <input
                                v-model.number="u.device_limit"
                                type="number"
                                min="0"
                                class="input input-xs num text-[11px] md:col-span-2"
                                placeholder="设备数" />
                        </template>

                        <template v-else-if="protoMeta.userKind === 'tuic'">
                            <input
                                v-model="u.name"
                                type="text"
                                class="input input-xs w-full md:col-span-2"
                                placeholder="备注名" />
                            <div class="flex gap-1 md:col-span-5">
                                <input
                                    v-model="u.uuid"
                                    type="text"
                                    class="input input-xs num w-full text-[11px]"
                                    placeholder="UUID"
                                    required />
                                <button type="button" class="act shrink-0 !px-1.5" @click="u.uuid = randomUuid()">
                                    随机
                                </button>
                            </div>
                            <input
                                v-model="u.password"
                                type="text"
                                class="input input-xs num text-[11px] md:col-span-4"
                                placeholder="密码"
                                required />
                        </template>

                        <template v-else-if="protoMeta.userKind === 'userpass'">
                            <input
                                v-model="u.username"
                                type="text"
                                class="input input-xs num text-[11px] md:col-span-4"
                                placeholder="username"
                                required />
                            <div class="flex gap-1 md:col-span-5">
                                <input
                                    v-model="u.password"
                                    type="text"
                                    class="input input-xs num w-full text-[11px]"
                                    placeholder="password"
                                    required />
                                <button
                                    type="button"
                                    class="act shrink-0 !px-1.5"
                                    @click="u.password = randomSecret(16)">
                                    随机
                                </button>
                            </div>
                            <input
                                v-model.number="u.device_limit"
                                type="number"
                                min="0"
                                class="input input-xs num text-[11px] md:col-span-2"
                                placeholder="设备数" />
                        </template>

                        <div class="flex justify-end md:col-span-1">
                            <button
                                type="button"
                                class="act !px-1.5 text-error hover:!bg-error/10 hover:!text-error"
                                aria-label="移除用户"
                                @click="removeUser(idx)">
                                <svg
                                    viewBox="0 0 24 24"
                                    class="h-3.5 w-3.5"
                                    fill="none"
                                    stroke="currentColor"
                                    stroke-width="1.7"
                                    stroke-linecap="round"
                                    stroke-linejoin="round"
                                    aria-hidden="true">
                                    <path d="M4 7h16M9 7V5h6v2M6 7l1 13h10l1-13M10 11v6M14 11v6" />
                                </svg>
                            </button>
                        </div>
                    </div>
                </div>
            </section>

            <!-- 高级选项 -->
            <details class="group">
                <summary class="flex cursor-pointer list-none items-center gap-2.5">
                    <span class="micro">高级选项</span>
                    <span class="h-px flex-1 bg-base-300/60" />
                    <svg
                        viewBox="0 0 24 24"
                        class="h-3.5 w-3.5 text-base-content/60 transition-transform group-open:rotate-180"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.8"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        aria-hidden="true">
                        <path d="m6 9 6 6 6-6" />
                    </svg>
                </summary>
                <div class="mt-3 grid grid-cols-1 gap-3 sm:grid-cols-2">
                    <div>
                        <label class="field-label">最大并发连接数</label>
                        <input
                            v-model.number="maxConnections"
                            type="number"
                            min="0"
                            class="input input-sm num w-full text-[12px]"
                            placeholder="留空表示不限制" />
                    </div>
                    <div>
                        <label class="field-label">握手超时（秒）</label>
                        <input
                            v-model.number="handshakeTimeoutSecs"
                            type="number"
                            min="0"
                            class="input input-sm num w-full text-[12px]"
                            placeholder="由 Rose 决定" />
                    </div>
                    <div class="sm:col-span-2">
                        <label class="field-label">附加配置 JSON（合并到节点顶层）</label>
                        <textarea
                            v-model="extraConfigJson"
                            rows="3"
                            class="textarea textarea-sm num w-full text-[11.5px]"
                            placeholder='例如 {"fallbacks": [{"dest": "127.0.0.1:80"}]}' />
                    </div>
                </div>
            </details>
        </form>

        <template #footer>
            <button class="btn btn-ghost btn-sm h-8 min-h-8 px-3 text-[12px] font-normal" @click="emit('close')">
                取消
            </button>
            <button
                type="button"
                class="btn btn-primary btn-sm h-8 min-h-8 px-3.5 text-[12px]"
                :disabled="saving"
                @click="submit">
                <span v-if="saving" class="loading loading-spinner loading-xs" />
                {{ editing ? '保存并下发' : '创建并下发' }}
            </button>
        </template>
    </ModalShell>
</template>
