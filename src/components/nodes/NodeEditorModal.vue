<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import ModalShell from '../layout/ModalShell.vue'
import FormField from '../ui/FormField.vue'
import Segmented from '../ui/Segmented.vue'
import Select from '../ui/Select.vue'
import ToggleRow from '../ui/ToggleRow.vue'
import EditorSection from './EditorSection.vue'
import type { CreateNodeReq, MachineView, NodeView, UpdateNodeReq } from '../../shared/api/models'
import {
    ROSE_PROTOCOLS,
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
/** 非校验类的提示（密钥生成失败、复制失败、构建配置失败等）。 */
const notice = ref('')
/** 第一次点保存之后才把校验问题标红，避免一打开表单就满屏报错。 */
const showIssues = ref(false)
const advancedOpen = ref(false)
const copied = ref(false)

type SectionId = 'protocol' | 'basic' | 'transport' | 'security' | 'users' | 'advanced'
const activeSection = ref<SectionId>('protocol')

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
const hy2SendBps = ref<number | null>(null)
const hy2IgnoreClientBandwidth = ref(false)
const hy2AuthTimeoutSecs = ref<number | null>(null)
const tuicCongestion = ref('')
const snellVersion = ref(5)

interface FallbackRow {
    dest: string
    name: string
    alpn: string
    path: string
    xver: number | null
}
const trojanFallbacks = ref<FallbackRow[]>([])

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
const shadowTlsUsers = ref<{ name: string; password: string }[]>([])
const tcpProxyProtocol = ref(false)
const trustedProxies = ref('')
const trustedXff = ref('')
const xhttpMaxSessions = ref<number | null>(null)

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
const realityAlpn = ref('')
const realityMaxTimeDiff = ref<number | null>(null)
const realityMinClientVer = ref('')
const realityMaxClientVer = ref('')
const realityDestTimeout = ref<number | null>(null)
const realityImitateDest = ref(true)
const realityMoreOpen = ref(false)

const maxConnections = ref<number | null>(null)
const handshakeTimeoutSecs = ref<number | null>(null)
const extraConfigJson = ref('')

const users = ref<Record<string, unknown>[]>([])

const protoMeta = computed(() => getProtocolMeta(protocol.value))

/** Rose 对 Hysteria 2 / TUIC 和 mKCP 传输不做连接数上限。 */
const maxConnectionsSupported = computed(
    () =>
        !['hysteria2', 'tuic'].includes(protocol.value) &&
        (protoMeta.value.integratedQuic || transportType.value !== 'mkcp'),
)
/** 握手超时只作用于 TCP 类协议，内置 QUIC 的协议不使用它。 */
const handshakeTimeoutSupported = computed(() => !protoMeta.value.integratedQuic)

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
/** 只对某个协议有意义的顶层字段：只有该协议的节点才由表单接管，其余情况原样保留。 */
const PROTOCOL_TOP_KEYS: Record<string, string[]> = {
    hysteria2: ['send_bps', 'ignore_client_bandwidth', 'auth_timeout_secs'],
    tuic: ['congestion_control'],
    trojan: ['fallbacks'],
}
/** HTTP 类传输：可以从转发头里取客户端真实 IP。 */
const HTTP_TRANSPORTS = new Set(['ws', 'grpc', 'xhttp', 'httpupgrade', 'h2'])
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
    'users',
    'accept_proxy_protocol',
    'trusted_proxies',
    'trusted_x_forwarded_for',
    'max_sessions',
])
const KNOWN_TLS_KEYS = new Set(['cert_pem', 'key_pem', 'cert_path', 'key_path', 'alpn', 'server_names'])
const KNOWN_REALITY_KEYS = new Set([
    'private_key',
    'public_key',
    'dest',
    'server_names',
    'short_ids',
    'alpn',
    'max_time_diff_secs',
    'min_client_ver',
    'max_client_ver',
    'dest_connect_timeout_secs',
    'imitate_dest',
])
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
    notice.value = ''
    showIssues.value = false
    advancedOpen.value = false
    activeSection.value = 'protocol'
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
    hy2SendBps.value = null
    hy2IgnoreClientBandwidth.value = false
    hy2AuthTimeoutSecs.value = null
    tuicCongestion.value = ''
    snellVersion.value = 5
    trojanFallbacks.value = []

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
    shadowTlsUsers.value = []
    tcpProxyProtocol.value = false
    trustedProxies.value = ''
    trustedXff.value = ''
    xhttpMaxSessions.value = null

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
    realityAlpn.value = ''
    realityMaxTimeDiff.value = null
    realityMinClientVer.value = ''
    realityMaxClientVer.value = ''
    realityDestTimeout.value = null
    realityImitateDest.value = true
    realityMoreOpen.value = false

    maxConnections.value = null
    handshakeTimeoutSecs.value = null
    extraConfigJson.value = ''
    users.value = [createDefaultUser('vless', 1)]
}

function hydrateFromEditing(node: NodeView) {
    resetFormForCreate()
    // 编辑时以节点现有配置为准：先撤掉新建表单的预填值，否则保存时会凭空写入节点原本没有的字段。
    // 留空的字段不会写出，由 Rose 使用自己的默认值。
    ssPassword.value = ''
    udpEnabled.value = node.protocol === 'hysteria2' // Rose：Hysteria 2 默认开 UDP，SS / Dokodemo 默认关
    dokodemoTarget.value = ''
    wsPath.value = ''
    grpcService.value = ''
    mkcpSecurity.value = 'original' // Rose mKCP 的默认加密
    shadowTlsHandshake.value = ''
    shadowTlsPassword.value = ''
    realityDest.value = ''
    realityServerNames.value = ''
    realityShortIds.value = ''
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
    if (node.protocol === 'hysteria2') {
        if (typeof cfg.send_bps === 'number') hy2SendBps.value = cfg.send_bps
        if (typeof cfg.ignore_client_bandwidth === 'boolean') {
            hy2IgnoreClientBandwidth.value = cfg.ignore_client_bandwidth
        }
        if (typeof cfg.auth_timeout_secs === 'number') hy2AuthTimeoutSecs.value = cfg.auth_timeout_secs
    }
    if (node.protocol === 'tuic' && typeof cfg.congestion_control === 'string') {
        tuicCongestion.value = cfg.congestion_control.trim().toLowerCase().replace('newreno', 'new_reno')
    }
    const snellFormVersion = node.protocol === 'snell' && (cfg.version === 4 || cfg.version === 5)
    if (snellFormVersion) snellVersion.value = cfg.version as number
    if (node.protocol === 'trojan' && Array.isArray(cfg.fallbacks)) {
        trojanFallbacks.value = cfg.fallbacks.filter(isPlainObject).map((f) => ({
            dest: typeof f.dest === 'string' ? f.dest : '',
            name: typeof f.name === 'string' ? f.name : '',
            alpn: typeof f.alpn === 'string' ? f.alpn : '',
            path: typeof f.path === 'string' ? f.path : '',
            xver: typeof f.xver === 'number' ? f.xver : null,
        }))
    }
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
        if (Array.isArray(tr.users)) {
            shadowTlsUsers.value = tr.users.filter(isPlainObject).map((u) => ({
                name: typeof u.name === 'string' ? u.name : '',
                password: typeof u.password === 'string' ? u.password : '',
            }))
        }
        if (typeof tr.accept_proxy_protocol === 'boolean') tcpProxyProtocol.value = tr.accept_proxy_protocol
        if (Array.isArray(tr.trusted_proxies)) trustedProxies.value = tr.trusted_proxies.join(', ')
        if (Array.isArray(tr.trusted_x_forwarded_for)) trustedXff.value = tr.trusted_x_forwarded_for.join(', ')
        if (typeof tr.max_sessions === 'number') xhttpMaxSessions.value = tr.max_sessions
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
        if (Array.isArray(reality.alpn)) realityAlpn.value = reality.alpn.join(', ')
        if (typeof reality.max_time_diff_secs === 'number') realityMaxTimeDiff.value = reality.max_time_diff_secs
        if (typeof reality.min_client_ver === 'string') realityMinClientVer.value = reality.min_client_ver
        if (typeof reality.max_client_ver === 'string') realityMaxClientVer.value = reality.max_client_ver
        if (typeof reality.dest_connect_timeout_secs === 'number') {
            realityDestTimeout.value = reality.dest_connect_timeout_secs
        }
        if (typeof reality.imitate_dest === 'boolean') realityImitateDest.value = reality.imitate_dest
        realityMoreOpen.value =
            Boolean(realityAlpn.value || realityMinClientVer.value || realityMaxClientVer.value) ||
            realityMaxTimeDiff.value !== null ||
            realityDestTimeout.value !== null ||
            !realityImitateDest.value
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
    const knownTop = new Set([...KNOWN_TOP_KEYS, ...(PROTOCOL_TOP_KEYS[node.protocol] ?? [])])
    if (snellFormVersion) knownTop.add('version')
    // Snell 在 v6 模式下靠 mode 字段工作，表单的 snell 只管 v4/v5，这种节点原样保留 mode。
    if (node.protocol === 'snell' && !snellFormVersion && 'version' in cfg) knownTop.delete('mode')
    const preservedExtra = extractUnknownObjectKeys(cfg, knownTop)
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
    advancedOpen.value =
        Boolean(extraConfigJson.value) ||
        (maxConnections.value !== null && maxConnectionsSupported.value) ||
        (handshakeTimeoutSecs.value !== null && handshakeTimeoutSupported.value)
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
        if (snellVersion.value !== 5) cfg.version = snellVersion.value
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
        if (hy2SendBps.value && hy2SendBps.value > 0) cfg.send_bps = hy2SendBps.value
        if (hy2RecvBps.value && hy2RecvBps.value > 0) cfg.recv_bps = hy2RecvBps.value
        if (hy2IgnoreClientBandwidth.value) cfg.ignore_client_bandwidth = true
        if (hy2AuthTimeoutSecs.value && hy2AuthTimeoutSecs.value > 0) cfg.auth_timeout_secs = hy2AuthTimeoutSecs.value
        cfg.udp = udpEnabled.value
    } else if (protocol.value === 'masque') {
        if (allowAnonymous.value) cfg.allow_anonymous = true
    } else if (protocol.value === 'tuic') {
        if (tuicCongestion.value) cfg.congestion_control = tuicCongestion.value
    } else if (protocol.value === 'trojan' && trojanFallbacks.value.length > 0) {
        cfg.fallbacks = trojanFallbacks.value.map((f) => {
            const out: Record<string, unknown> = { dest: f.dest.trim() }
            if (f.name.trim()) out.name = f.name.trim()
            if (f.alpn.trim()) out.alpn = f.alpn.trim()
            if (f.path.trim()) out.path = f.path.trim()
            if (typeof f.xver === 'number' && f.xver > 0) out.xver = f.xver
            return out
        })
    }

    const trustedProxyList = splitCsv(trustedProxies.value)
    const tcpExtras = transportType.value === 'tcp' && tcpProxyProtocol.value
    if (!meta.integratedQuic && (transportType.value !== 'tcp' || tcpExtras)) {
        const tr: Record<string, unknown> = { type: transportType.value }
        if (transportType.value === 'tcp') {
            if (tcpProxyProtocol.value) tr.accept_proxy_protocol = true
        } else if (transportType.value === 'ws' || transportType.value === 'httpupgrade') {
            if (wsPath.value.trim()) tr.path = wsPath.value.trim()
            if (wsHost.value.trim()) tr.host = wsHost.value.trim()
        } else if (transportType.value === 'grpc') {
            if (grpcService.value.trim()) tr.service_name = grpcService.value.trim()
            if (grpcAuthority.value.trim()) tr.authority = grpcAuthority.value.trim()
        } else if (transportType.value === 'xhttp') {
            if (wsPath.value.trim()) tr.path = wsPath.value.trim()
            if (wsHost.value.trim()) tr.host = wsHost.value.trim()
            tr.mode = xhttpMode.value
            if (xhttpMaxSessions.value && xhttpMaxSessions.value > 0) tr.max_sessions = xhttpMaxSessions.value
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
            if (shadowTlsUsers.value.length > 0) {
                tr.users = shadowTlsUsers.value.map((u) => ({ name: u.name.trim(), password: u.password.trim() }))
            }
        }
        if (HTTP_TRANSPORTS.has(transportType.value)) {
            const xff = splitCsv(trustedXff.value)
            if (xff.length > 0) tr.trusted_x_forwarded_for = xff
        }
        if (tcpExtras || HTTP_TRANSPORTS.has(transportType.value)) {
            if (trustedProxyList.length > 0) tr.trusted_proxies = trustedProxyList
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
        const ralpn = splitCsv(realityAlpn.value)
        if (ralpn.length > 0) reality.alpn = ralpn
        if (realityMaxTimeDiff.value && realityMaxTimeDiff.value > 0) {
            reality.max_time_diff_secs = realityMaxTimeDiff.value
        }
        if (realityMinClientVer.value.trim()) reality.min_client_ver = realityMinClientVer.value.trim()
        if (realityMaxClientVer.value.trim()) reality.max_client_ver = realityMaxClientVer.value.trim()
        if (realityDestTimeout.value && realityDestTimeout.value > 0) {
            reality.dest_connect_timeout_secs = realityDestTimeout.value
        }
        if (!realityImitateDest.value) reality.imitate_dest = false
        cfg.reality = reality
    }

    if (maxConnectionsSupported.value && maxConnections.value && maxConnections.value > 0) {
        cfg.max_connections = maxConnections.value
    }
    if (handshakeTimeoutSupported.value && handshakeTimeoutSecs.value && handshakeTimeoutSecs.value > 0) {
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

// ───────────────────────── 视图辅助 ─────────────────────────

const INPUT = 'input input-sm w-full text-[12.5px]'
const MONO = 'input input-sm w-full font-mono text-[11.5px]'

const TAB_OPTIONS = [
    { value: 'form' as const, label: '表单' },
    { value: 'json' as const, label: 'JSON 预览' },
]

const PROTOCOL_GROUPS = (['主流代理', 'QUIC 协议', '经典/转发'] as const).map((cat) => ({
    cat,
    items: ROSE_PROTOCOLS.filter((p) => p.category === cat),
}))

const PARAM_PROTOCOLS = new Set([
    'shadowsocks',
    'snell',
    'snell-v6',
    'dokodemo',
    'hysteria',
    'hysteria2',
    'masque',
    'tuic',
    'trojan',
])

const TRANSPORT_CHOICES = [
    { value: 'tcp', label: 'TCP', hint: '直连，可配 Vision' },
    { value: 'ws', label: 'WebSocket', hint: '可走 CDN' },
    { value: 'grpc', label: 'gRPC', hint: 'HTTP/2 多路复用' },
    { value: 'xhttp', label: 'XHTTP', hint: 'SplitHTTP，可走 CDN' },
    { value: 'httpupgrade', label: 'HTTPUpgrade', hint: '轻量 WS' },
    { value: 'h2', label: 'HTTP/2', hint: 'h2 流' },
    { value: 'quic', label: 'QUIC', hint: '必须启用 TLS' },
    { value: 'mkcp', label: 'mKCP', hint: 'UDP 传输' },
    { value: 'obfs', label: 'Simple-obfs', hint: 'HTTP/TLS 伪装' },
    { value: 'shadowtls', label: 'ShadowTLS', hint: '借真实站点握手' },
]

/** 这些传输层自带伪装，Rose 不允许再叠加顶层 tls / reality。 */
const OUTERLESS_TRANSPORTS = new Set(['mkcp', 'obfs', 'shadowtls'])

const MKCP_HEADERS = ['none', 'srtp', 'utp', 'wechat-video', 'dtls', 'wireguard', 'dns'].map((v) => ({
    value: v,
    label: v,
}))

const ssMethodOptions = SS_METHODS.map((m) => ({ value: m, label: m }))

const machineOptions = computed(() =>
    props.machines.map((m) => ({
        value: m.machine_id,
        label: `${m.name}${m.online ? '' : '（离线）'}`,
    })),
)

const selectedMachine = computed(() => props.machines.find((m) => m.machine_id === machineId.value) ?? null)

const hasProtocolParams = computed(() => PARAM_PROTOCOLS.has(protocol.value))

const securityOptions = computed(() => {
    const meta = protoMeta.value
    const outerless = !meta.integratedQuic && OUTERLESS_TRANSPORTS.has(transportType.value)
    const quicTransport = !meta.integratedQuic && transportType.value === 'quic'
    return [
        {
            value: 'none' as const,
            label: '无加密',
            disabled: meta.requiresTls || quicTransport,
            title: meta.requiresTls
                ? `${meta.label} 必须使用 TLS`
                : quicTransport
                  ? 'QUIC 传输必须启用 TLS'
                  : undefined,
        },
        {
            value: 'tls' as const,
            label: 'TLS',
            disabled: outerless,
            title: outerless ? '该传输层不能叠加 TLS' : undefined,
        },
        {
            value: 'reality' as const,
            label: 'REALITY',
            disabled: meta.integratedQuic || outerless || quicTransport,
            title:
                meta.integratedQuic || quicTransport
                    ? 'QUIC 不支持 REALITY'
                    : outerless
                      ? '该传输层不能叠加 REALITY'
                      : undefined,
        },
    ]
})

// 传输层 / 协议变化后，如果当前安全层已不可用，自动切到第一个可用项。
watch([protocol, transportType], () => {
    const opts = securityOptions.value
    if (opts.find((o) => o.value === securityMode.value)?.disabled) {
        securityMode.value = opts.find((o) => !o.disabled)?.value ?? 'none'
    }
})

const transportDisplay = computed(() =>
    protoMeta.value.integratedQuic
        ? 'QUIC'
        : (TRANSPORT_CHOICES.find((t) => t.value === transportType.value)?.label ?? transportType.value),
)

const securityDisplay = computed(
    () => ({ none: '明文', tls: 'TLS', reality: 'REALITY' })[securityMode.value] ?? securityMode.value,
)

const listenDisplay = computed(() => {
    const l = listen.value.trim() || '0.0.0.0'
    return l.includes(':') && !l.startsWith('[') ? `[${l}]` : l
})

const summaryLine = computed(() => {
    const parts = [
        protoMeta.value.label,
        transportDisplay.value,
        securityDisplay.value,
        `${listenDisplay.value}:${port.value || '—'}`,
    ]
    if (protoMeta.value.userKind !== 'none') parts.push(`${users.value.length} 用户`)
    return parts.join(' · ')
})

const sections = computed(() => {
    const list: { id: SectionId; label: string; count?: number }[] = [
        { id: 'protocol', label: '协议' },
        { id: 'basic', label: '基础与监听' },
    ]
    if (!protoMeta.value.integratedQuic) list.push({ id: 'transport', label: '传输层' })
    list.push({ id: 'security', label: '安全层' })
    if (protoMeta.value.userKind !== 'none') list.push({ id: 'users', label: '用户', count: users.value.length })
    list.push({ id: 'advanced', label: '高级' })
    return list
})

function selectProtocol(value: string) {
    if (protocol.value === value) return
    protocol.value = value
    onProtocolChange()
}

function setSsMethod(value: string | number | undefined) {
    ssMethod.value = String(value ?? '')
    onSsMethodChange()
}

function setFlow(u: Record<string, unknown>, value: string) {
    u.flow = value
}

function addFallback() {
    trojanFallbacks.value.push({ dest: '127.0.0.1:80', name: '', alpn: '', path: '', xver: null })
}

/** 限速输入是字节/秒，提示里换算成 Mbps 方便核对。 */
function bpsHint(bps: number | null, direction: string): string {
    if (!bps || bps <= 0) return `${direction}；字节/秒，留空不限`
    const mbps = (bps * 8) / 1_000_000
    return `${direction}；≈ ${mbps >= 10 ? mbps.toFixed(0) : mbps.toFixed(1)} Mbps`
}

// ───────────────────────── 密钥生成 ─────────────────────────

function fromBase64Url(value: string): Uint8Array | null {
    const t = value.trim()
    if (!t || !/^[A-Za-z0-9_-]+={0,2}$/.test(t)) return null
    const std = t.replace(/=+$/, '').replace(/-/g, '+').replace(/_/g, '/')
    try {
        const bin = atob(std + '='.repeat((4 - (std.length % 4)) % 4))
        return Uint8Array.from(bin, (c) => c.charCodeAt(0))
    } catch {
        return null
    }
}

function randomHex(byteLen: number): string {
    const buf = new Uint8Array(byteLen)
    crypto.getRandomValues(buf)
    return Array.from(buf, (b) => b.toString(16).padStart(2, '0')).join('')
}

const X25519_ALGO = { name: 'X25519' } as AlgorithmIdentifier
/** PKCS#8 头：把 32 字节 X25519 私钥包装成 WebCrypto 能导入的格式。 */
const X25519_PKCS8_PREFIX = [
    0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x6e, 0x04, 0x22, 0x04, 0x20,
]
const KEYGEN_UNSUPPORTED =
    '当前浏览器无法生成 X25519 密钥（需要较新的浏览器且通过 HTTPS 访问），请在服务器上运行 `xray x25519` 后粘贴'

async function generateRealityKeys() {
    notice.value = ''
    try {
        const pair = (await crypto.subtle.generateKey(X25519_ALGO, true, ['deriveBits'])) as CryptoKeyPair
        const jwk = await crypto.subtle.exportKey('jwk', pair.privateKey)
        if (!jwk.d || !jwk.x) throw new Error('missing jwk fields')
        realityPrivateKey.value = jwk.d
        realityPublicKey.value = jwk.x
    } catch {
        notice.value = KEYGEN_UNSUPPORTED
    }
}

async function derivePublicKey() {
    notice.value = ''
    const raw = fromBase64Url(realityPrivateKey.value)
    if (!raw || raw.length !== 32) {
        notice.value = '私钥不是有效的 base64url 32 字节 X25519 密钥，无法推导公钥'
        return
    }
    try {
        const key = await crypto.subtle.importKey(
            'pkcs8',
            new Uint8Array([...X25519_PKCS8_PREFIX, ...raw]),
            X25519_ALGO,
            true,
            ['deriveBits'],
        )
        const jwk = await crypto.subtle.exportKey('jwk', key)
        if (!jwk.x) throw new Error('missing public key')
        realityPublicKey.value = jwk.x
    } catch {
        notice.value = KEYGEN_UNSUPPORTED
    }
}

function regenerateShortIds() {
    realityShortIds.value = randomHex(8)
}

// ───────────────────────── 校验（与 Thorn 后端 rose_schema 保持一致） ─────────────────────────

interface Issue {
    section: SectionId
    field: string
    message: string
}

const UUID_RE = /^(?:[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}|[0-9a-f]{32})$/i

function isEndpoint(value: string): boolean {
    const t = value.trim()
    let host: string
    let portStr: string
    if (t.startsWith('[')) {
        const i = t.indexOf(']:')
        if (i < 0) return false
        host = t.slice(1, i)
        portStr = t.slice(i + 2)
    } else {
        const i = t.lastIndexOf(':')
        if (i < 0) return false
        host = t.slice(0, i)
        portStr = t.slice(i + 1)
    }
    const p = Number(portStr)
    return host.length > 0 && /^\d{1,5}$/.test(portStr) && p >= 1 && p <= 65535
}

function isLoopback(host: string): boolean {
    const h = host
        .trim()
        .replace(/^\[|\]$/g, '')
        .toLowerCase()
    return h === 'localhost' || h === '::1' || /^127\./.test(h)
}

const extraParsed = computed<{ ok: true; value: Record<string, unknown> } | { ok: false; message: string }>(() => {
    if (!extraConfigJson.value.trim()) return { ok: true, value: {} }
    try {
        const parsed: unknown = JSON.parse(extraConfigJson.value)
        return isPlainObject(parsed) ? { ok: true, value: parsed } : { ok: false, message: '附加配置必须是 JSON 对象' }
    } catch (e) {
        return { ok: false, message: `附加配置 JSON 格式无效：${e instanceof Error ? e.message : String(e)}` }
    }
})

const issues = computed<Issue[]>(() => {
    const out: Issue[] = []
    const add = (section: SectionId, field: string, message: string) => out.push({ section, field, message })
    const meta = protoMeta.value
    const p = protocol.value

    // 协议参数
    if (p === 'shadowsocks' && ss2022Bytes.value && base64DecodedByteLength(ssPassword.value) !== ss2022Bytes.value) {
        add(
            'protocol',
            'ssPassword',
            `${ssMethod.value} 要求主密钥为 Base64 编码的 ${ss2022Bytes.value} 字节 PSK，可点「生成」`,
        )
    }
    if ((p === 'snell' || p === 'snell-v6') && !snellPsk.value.trim()) {
        add('protocol', 'snellPsk', 'Snell 节点必须填写 PSK 密钥')
    }
    if (
        p === 'snell-v6' &&
        snellV6Mode.value === 'unsafe-raw' &&
        !isLoopback(listen.value || '0.0.0.0') &&
        !(extraParsed.value.ok && extraParsed.value.value.allow_unsafe_raw_public === true)
    ) {
        add(
            'protocol',
            'snellV6Mode',
            'unsafe-raw 会关闭加密和 PSK 鉴权，只能监听回环地址（或在附加 JSON 里设置 "allow_unsafe_raw_public": true）',
        )
    }
    if (p === 'dokodemo') {
        if (!dokodemoTarget.value.trim()) add('protocol', 'dokodemoTarget', 'Dokodemo-door 必须填写固定转发目标')
        else if (!isEndpoint(dokodemoTarget.value)) add('protocol', 'dokodemoTarget', '转发目标格式应为 host:port')
    }
    if (p === 'trojan') {
        trojanFallbacks.value.forEach((f, i) => {
            if (!isEndpoint(f.dest)) add('protocol', `fallback:${i}`, `第 ${i + 1} 条回落的目标格式应为 host:port`)
        })
    }

    // 基础
    if (!machineId.value) add('basic', 'machine', '请选择目标 Rose Agent 机器')
    if (!name.value.trim()) add('basic', 'name', '请输入节点名称')
    if (!port.value || port.value < 1 || port.value > 65535 || !Number.isInteger(Number(port.value))) {
        add('basic', 'port', '端口范围必须是 1 ~ 65535')
    }

    // 传输层
    if (!meta.integratedQuic) {
        if (transportType.value === 'shadowtls' && !isEndpoint(shadowTlsHandshake.value)) {
            add('transport', 'shadowTlsHandshake', 'ShadowTLS 握手目标格式应为 host:port，例如 www.bing.com:443')
        }
        if (transportType.value === 'shadowtls') {
            const usable = shadowTlsUsers.value.some((u) => u.password.trim())
            if (shadowTlsVersion.value === 2 && !shadowTlsPassword.value.trim()) {
                add('transport', 'shadowTlsPassword', 'ShadowTLS v2 必须填写密码')
            }
            if (shadowTlsVersion.value === 3 && !shadowTlsPassword.value.trim() && !usable) {
                add('transport', 'shadowTlsPassword', 'ShadowTLS v3 需要填写密码，或至少添加一个带密码的用户')
            }
            if (shadowTlsVersion.value === 3) {
                shadowTlsUsers.value.forEach((u, i) => {
                    if (!u.name.trim() || !u.password.trim()) {
                        add('transport', `stls:${i}`, `第 ${i + 1} 个 ShadowTLS 用户需要同时填写 name 和 password`)
                    }
                })
            }
        }
        const trustVisible =
            (transportType.value === 'tcp' && tcpProxyProtocol.value) || HTTP_TRANSPORTS.has(transportType.value)
        const badProxy = trustVisible
            ? splitCsv(trustedProxies.value).find((c) => !/^[0-9a-f:.]+(\/\d{1,3})?$/i.test(c))
            : undefined
        if (badProxy !== undefined) add('transport', 'trustedProxies', `可信代理 "${badProxy}" 不是合法的 IP 或 CIDR`)
        if (transportType.value === 'mkcp' && mkcpHeader.value === 'dns' && !mkcpDnsDomain.value.trim()) {
            add('transport', 'mkcpDnsDomain', 'mKCP 使用 dns 头部伪装时必须填写 dns_domain')
        }
    }

    // 安全层
    if (securityMode.value === 'tls') {
        if (tlsInputMode.value === 'path') {
            if (!tlsCertPath.value.trim()) add('security', 'tlsCert', '请填写证书路径 cert_path')
            if (!tlsKeyPath.value.trim()) add('security', 'tlsKey', '请填写私钥路径 key_path')
        } else {
            if (!tlsCertPem.value.includes('-----BEGIN')) add('security', 'tlsCert', '请粘贴 PEM 格式的证书')
            if (!tlsKeyPem.value.includes('-----BEGIN')) add('security', 'tlsKey', '请粘贴 PEM 格式的私钥')
        }
    } else if (securityMode.value === 'reality') {
        if (fromBase64Url(realityPrivateKey.value)?.length !== 32) {
            add('security', 'realityKey', 'REALITY 私钥应为 base64url 编码的 32 字节 X25519 密钥，可点「生成密钥对」')
        }
        if (!isEndpoint(realityDest.value))
            add('security', 'realityDest', 'dest 格式应为 host:port，例如 www.microsoft.com:443')
        if (splitCsv(realityServerNames.value).length === 0) {
            add('security', 'realityServerNames', 'REALITY 至少需要一个 server_name')
        }
        const badSid = splitCsv(realityShortIds.value).find(
            (s) => s.length % 2 !== 0 || s.length > 16 || !/^[0-9a-f]*$/i.test(s),
        )
        const verOk = (v: string) =>
            !v.trim() ||
            (/^\d{1,3}(\.\d{1,3}){0,2}$/.test(v.trim()) &&
                v
                    .trim()
                    .split('.')
                    .every((n) => Number(n) <= 255))
        if (!verOk(realityMinClientVer.value)) add('security', 'realityMinVer', '最低客户端版本格式应为 x[.y[.z]]')
        if (!verOk(realityMaxClientVer.value)) add('security', 'realityMaxVer', '最高客户端版本格式应为 x[.y[.z]]')
        if (badSid !== undefined)
            add('security', 'realityShortIds', `short_id "${badSid}" 无效：应为偶数位十六进制，最长 16 位`)
    }

    // 用户
    const kind = meta.userKind
    if (kind !== 'none') {
        if (p === 'shadowsocks' && users.value.length > 0 && ssMethod.value === '2022-blake3-chacha20-poly1305') {
            add('users', 'users', '2022-blake3-chacha20-poly1305 不支持多用户，请清空用户列表或改用 AES 加密方式')
        }
        const names = new Set<string>()
        const creds = new Set<string>()
        users.value.forEach((u, i) => {
            const n = i + 1
            const s = (k: string) => (typeof u[k] === 'string' ? (u[k] as string).trim() : '')
            const f = (k: string) => `user:${i}:${k}`
            const need = (k: string, label: string) => {
                if (!s(k)) add('users', f(k), `第 ${n} 个用户缺少${label}`)
            }

            if (kind === 'vless' || kind === 'vmess' || kind === 'tuic') {
                if (!s('uuid')) add('users', f('uuid'), `第 ${n} 个用户缺少 UUID`)
                else if (!UUID_RE.test(s('uuid'))) add('users', f('uuid'), `第 ${n} 个用户的 UUID 格式不正确`)
            }
            if (kind === 'password' || kind === 'tuic') need('password', '密码')
            if (kind === 'snell') need('key', ' User Key')
            if (kind === 'hysteria') need('auth', ' Auth 密钥')
            if (kind === 'userpass') {
                need('username', '用户名')
                need('password', '密码')
            }
            if (p === 'shadowsocks' && ss2022Bytes.value && s('password')) {
                if (base64DecodedByteLength(s('password')) !== ss2022Bytes.value) {
                    add(
                        'users',
                        f('password'),
                        `${ssMethod.value} 要求第 ${n} 个用户的密钥为 Base64 编码的 ${ss2022Bytes.value} 字节 PSK`,
                    )
                }
            }
            if (kind === 'vless' && s('flow')) {
                if (s('flow') !== 'xtls-rprx-vision') {
                    add('users', f('flow'), `第 ${n} 个用户的 flow "${s('flow')}" 不受支持`)
                } else if (transportType.value !== 'tcp' || securityMode.value === 'none') {
                    add('users', f('flow'), `第 ${n} 个用户使用 Vision 流控，需要 TCP 传输 + TLS 或 REALITY`)
                } else if (tcpProxyProtocol.value) {
                    add('users', f('flow'), `第 ${n} 个用户使用 Vision 流控，不能与 PROXY protocol 同时开启`)
                }
            }

            for (const key of ['name', 'username']) {
                const v = s(key)
                if (!v) continue
                if (names.has(v)) add('users', f(key), `用户名 "${v}" 重复`)
                names.add(v)
            }
            const credKey =
                kind === 'vless' || kind === 'vmess' || kind === 'tuic'
                    ? 'uuid'
                    : kind === 'password'
                      ? 'password'
                      : kind === 'snell'
                        ? 'key'
                        : kind === 'hysteria'
                          ? 'auth'
                          : null
            if (credKey && s(credKey)) {
                const c = credKey === 'uuid' ? s(credKey).replace(/-/g, '').toLowerCase() : s(credKey)
                if (creds.has(c)) add('users', f(credKey), `第 ${n} 个用户的凭据与前面的用户重复`)
                creds.add(c)
            }
        })
    }

    // 高级
    if (!extraParsed.value.ok) add('advanced', 'extraJson', extraParsed.value.message)
    return out
})

const issueByField = computed(() => {
    const map = new Map<string, string>()
    if (!showIssues.value) return map
    for (const it of issues.value) if (!map.has(it.field)) map.set(it.field, it.message)
    return map
})

/** 某字段的错误文字（未提交过则为 undefined）。 */
function fe(field: string): string | undefined {
    return issueByField.value.get(field)
}

function sectionIssues(id: SectionId): number {
    return showIssues.value ? issues.value.filter((i) => i.section === id).length : 0
}

function rowIssue(idx: number): string | undefined {
    if (!showIssues.value) return undefined
    return issues.value.find((i) => i.field.startsWith(`user:${idx}:`))?.message
}

const bannerText = computed(() => {
    if (notice.value) return notice.value
    if (showIssues.value && issues.value.length > 0) return issues.value[0].message
    return ''
})

const bannerMore = computed(() => (notice.value || !showIssues.value ? 0 : Math.max(0, issues.value.length - 1)))

// ───────────────────────── 用户列表 ─────────────────────────

interface UserColumn {
    key: string
    label: string
    span: string
    placeholder?: string
    mono?: boolean
    type?: 'text' | 'number' | 'flow'
    required?: boolean
    gen?: () => string
}

const nameCol = (span: string): UserColumn => ({ key: 'name', label: '备注名', span, placeholder: 'user-1' })
const limitCol = (span: string): UserColumn => ({
    key: 'device_limit',
    label: '设备数',
    span,
    type: 'number',
    placeholder: '不限',
})

const userColumns = computed<UserColumn[]>(() => {
    switch (protoMeta.value.userKind) {
        case 'vless':
            return [
                nameCol('md:col-span-2'),
                { key: 'uuid', label: 'UUID', span: 'md:col-span-6', mono: true, required: true, gen: randomUuid },
                { key: 'flow', label: 'Flow', span: 'md:col-span-2', type: 'flow' },
                limitCol('md:col-span-2'),
            ]
        case 'vmess':
            return [
                nameCol('md:col-span-3'),
                { key: 'uuid', label: 'UUID', span: 'md:col-span-6', mono: true, required: true, gen: randomUuid },
                limitCol('md:col-span-3'),
            ]
        case 'password':
            return [
                nameCol('md:col-span-3'),
                {
                    key: 'password',
                    label: ss2022Bytes.value ? `密钥（${ss2022Bytes.value}B Base64）` : '密码',
                    span: 'md:col-span-6',
                    mono: true,
                    required: true,
                    gen: () => (ss2022Bytes.value ? randomBase64Bytes(ss2022Bytes.value) : randomSecret(20)),
                },
                limitCol('md:col-span-3'),
            ]
        case 'snell':
            return [
                nameCol('md:col-span-3'),
                {
                    key: 'key',
                    label: 'User Key',
                    span: 'md:col-span-6',
                    mono: true,
                    required: true,
                    gen: () => randomSecret(24),
                },
                limitCol('md:col-span-3'),
            ]
        case 'hysteria':
            return [
                nameCol('md:col-span-3'),
                {
                    key: 'auth',
                    label: 'Auth 密钥',
                    span: 'md:col-span-6',
                    mono: true,
                    required: true,
                    gen: () => randomSecret(20),
                },
                limitCol('md:col-span-3'),
            ]
        case 'tuic':
            return [
                nameCol('md:col-span-2'),
                { key: 'uuid', label: 'UUID', span: 'md:col-span-6', mono: true, required: true, gen: randomUuid },
                {
                    key: 'password',
                    label: '密码',
                    span: 'md:col-span-4',
                    mono: true,
                    required: true,
                    gen: () => randomSecret(16),
                },
            ]
        case 'userpass':
            return [
                { key: 'username', label: '用户名', span: 'md:col-span-4', required: true, placeholder: 'user1' },
                {
                    key: 'password',
                    label: '密码',
                    span: 'md:col-span-5',
                    mono: true,
                    required: true,
                    gen: () => randomSecret(16),
                },
                limitCol('md:col-span-3'),
            ]
        default:
            return []
    }
})

// ───────────────────────── 分区导航 ─────────────────────────

function goSection(id: SectionId) {
    activeSection.value = id
    spyLockedUntil = performance.now() + 900
    if (id === 'advanced') advancedOpen.value = true
    void nextTick(() => {
        document.getElementById(`nodesec-${id}`)?.scrollIntoView({ behavior: 'smooth', block: 'start' })
    })
}

const formEl = ref<HTMLFormElement | null>(null)
let spyFrame = 0
/** 点击导航后的平滑滚动期间不让滚动监听覆盖选中项。 */
let spyLockedUntil = 0

function updateActiveSection() {
    spyFrame = 0
    const form = formEl.value
    const scroller = form?.closest('.overflow-y-auto') as HTMLElement | null | undefined
    if (!form || !scroller || performance.now() < spyLockedUntil) return
    const list = sections.value
    const line = scroller.getBoundingClientRect().top + 72
    let current = list[0].id
    for (const s of list) {
        const el = document.getElementById(`nodesec-${s.id}`)
        if (el && el.getBoundingClientRect().top <= line) current = s.id
    }
    if (scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 4) current = list[list.length - 1].id
    activeSection.value = current
}

function onAnyScroll(e: Event) {
    const form = formEl.value
    if (!form || !(e.target instanceof Node) || !e.target.contains(form)) return
    if (!spyFrame) spyFrame = requestAnimationFrame(updateActiveSection)
}

onMounted(() => document.addEventListener('scroll', onAnyScroll, true))
onBeforeUnmount(() => {
    document.removeEventListener('scroll', onAnyScroll, true)
    if (spyFrame) cancelAnimationFrame(spyFrame)
})

// ───────────────────────── 提交 ─────────────────────────

async function copyPreview() {
    try {
        await navigator.clipboard.writeText(previewNodeSpec.value)
        copied.value = true
        setTimeout(() => (copied.value = false), 1500)
    } catch {
        notice.value = '复制失败：浏览器未授予剪贴板权限'
    }
}

function submit() {
    notice.value = ''
    showIssues.value = true
    const first = issues.value[0]
    if (first) {
        activeTab.value = 'form'
        goSection(first.section)
        return
    }

    let cfg: Record<string, unknown>
    try {
        cfg = buildConfigObject()
    } catch (e) {
        notice.value = `附加配置 JSON 无效：${e instanceof Error ? e.message : String(e)}`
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
        :title="editing ? `编辑节点 · ${editing.name}` : '新增 Rose 节点'"
        :subtitle="
            editing
                ? `#${editing.id} · ${editing.machine_id} — 保存后推送新 revision 给 Rose Agent`
                : '保存后写入 SQLite，并把新 revision 推送给在线的 Rose Agent'
        "
        width="max-w-5xl"
        body-class="bg-base-200/50"
        @close="emit('close')">
        <template #head-actions>
            <Segmented v-model="activeTab" :options="TAB_OPTIONS" size="xs" label="编辑视图" />
        </template>

        <!-- JSON 预览 -->
        <div v-if="activeTab === 'json'" class="flex flex-col gap-3 p-4">
            <div v-if="bannerText">
                <div class="rounded-lg border border-error/40 bg-base-100 shadow-sm">
                    <div
                        role="alert"
                        class="flex items-start gap-2.5 rounded-lg bg-error/10 px-3 py-2 text-[12px] text-error">
                        <span class="dot dot-error mt-[5px]" />
                        <span class="min-w-0 flex-1 leading-relaxed">{{ bannerText }}</span>
                        <span v-if="bannerMore > 0" class="num shrink-0 text-[11px] text-error/75">
                            另有 {{ bannerMore }} 处
                        </span>
                    </div>
                </div>
            </div>
            <div class="code-surface overflow-hidden bg-base-100">
                <div class="flex items-center justify-between gap-2 border-b border-base-300/70 px-3 py-2">
                    <span class="flex items-center gap-2">
                        <span class="micro">sync_nodes.nodes[]</span>
                        <span class="sub">只读 · 由表单生成</span>
                    </span>
                    <button type="button" class="act" @click="copyPreview">{{ copied ? '已复制' : '复制' }}</button>
                </div>
                <pre
                    class="max-h-[62vh] overflow-auto p-4 font-mono text-[11.5px] leading-relaxed"><code>{{ previewNodeSpec }}</code></pre>
            </div>
        </div>

        <div v-else class="lg:grid lg:grid-cols-[196px_minmax(0,1fr)]">
            <!-- 左侧：概要 + 分区导航（大屏） -->
            <aside class="hidden border-r border-base-300/70 lg:block">
                <div class="sticky top-0 flex flex-col gap-4 p-4">
                    <div class="rounded-lg border border-base-300/80 bg-base-100 p-3">
                        <div class="micro">{{ protoMeta.category }}</div>
                        <div class="mt-1 truncate text-[15px] font-semibold tracking-tight">{{ protoMeta.label }}</div>
                        <div class="num mt-0.5 truncate text-[12px] text-base-content/65">
                            {{ listenDisplay }}:{{ port || '—' }}
                        </div>
                        <div class="mt-2.5 flex flex-wrap gap-1">
                            <span class="chip">{{ transportDisplay }}</span>
                            <span
                                class="chip font-sans"
                                :class="
                                    securityMode === 'reality'
                                        ? '!border-secondary/40 !text-secondary'
                                        : securityMode === 'tls'
                                          ? '!border-info/40 !text-info'
                                          : '!text-base-content/50'
                                ">
                                {{ securityDisplay }}
                            </span>
                        </div>
                        <div class="mt-3 flex items-center gap-1.5 border-t border-base-300/60 pt-2.5 text-[11.5px]">
                            <span class="dot" :class="selectedMachine?.online ? 'dot-live' : ''" />
                            <span class="truncate text-base-content/70">
                                {{ selectedMachine?.name ?? '未选择机器' }}
                            </span>
                        </div>
                    </div>

                    <nav class="flex flex-col gap-0.5" aria-label="表单分区">
                        <button
                            v-for="(s, i) in sections"
                            :key="s.id"
                            type="button"
                            class="flex items-center gap-2.5 rounded-md px-2 py-1.5 text-left text-[12px] transition-colors"
                            :class="
                                activeSection === s.id
                                    ? 'bg-base-content/[0.07] font-medium text-base-content'
                                    : 'text-base-content/60 hover:bg-base-content/[0.04] hover:text-base-content/85'
                            "
                            @click="goSection(s.id)">
                            <span
                                class="num flex h-[18px] w-[18px] shrink-0 items-center justify-center rounded-full border text-[10px]"
                                :class="
                                    activeSection === s.id
                                        ? 'border-primary bg-primary text-primary-content'
                                        : 'border-base-300 text-base-content/50'
                                ">
                                {{ i + 1 }}
                            </span>
                            <span class="min-w-0 flex-1 truncate">{{ s.label }}</span>
                            <span v-if="sectionIssues(s.id) > 0" class="dot dot-error" />
                            <span v-else-if="s.count !== undefined" class="num text-[11px] text-base-content/45">
                                {{ s.count }}
                            </span>
                        </button>
                    </nav>
                </div>
            </aside>

            <form
                id="node-form"
                ref="formEl"
                class="flex min-w-0 flex-col gap-3 p-4"
                novalidate
                @submit.prevent="submit">
                <!-- 提示条：吸顶，滚动时始终可见 -->
                <div v-if="bannerText" class="sticky top-0 z-20 -mb-1 pb-1">
                    <div class="rounded-lg border border-error/40 bg-base-100 shadow-sm">
                        <div
                            role="alert"
                            class="flex items-start gap-2.5 rounded-lg bg-error/10 px-3 py-2 text-[12px] text-error">
                            <span class="dot dot-error mt-[5px]" />
                            <span class="min-w-0 flex-1 leading-relaxed">{{ bannerText }}</span>
                            <span v-if="bannerMore > 0" class="num shrink-0 text-[11px] text-error/75">
                                另有 {{ bannerMore }} 处
                            </span>
                        </div>
                    </div>
                </div>
                <!-- ① 协议 -->
                <EditorSection
                    id="protocol"
                    title="协议"
                    :description="protoMeta.description"
                    :issues="sectionIssues('protocol')">
                    <template #aside>
                        <span class="chip">{{ protoMeta.integratedQuic ? 'QUIC' : 'TCP' }}</span>
                    </template>

                    <div class="flex flex-col gap-2.5">
                        <div
                            v-for="g in PROTOCOL_GROUPS"
                            :key="g.cat"
                            class="flex flex-col gap-1.5 sm:flex-row sm:items-start sm:gap-3">
                            <span class="shrink-0 pt-1 text-[11px] text-base-content/50 sm:w-16">{{ g.cat }}</span>
                            <div class="flex flex-wrap gap-1.5">
                                <button
                                    v-for="p in g.items"
                                    :key="p.value"
                                    type="button"
                                    :aria-pressed="protocol === p.value"
                                    :title="p.description"
                                    class="rounded-md border px-2.5 py-1 text-[12px] transition-colors"
                                    :class="
                                        protocol === p.value
                                            ? 'border-primary/70 bg-primary/12 font-medium text-primary'
                                            : 'border-base-300 text-base-content/75 hover:border-base-content/30 hover:text-base-content'
                                    "
                                    @click="selectProtocol(p.value)">
                                    {{ p.label }}
                                </button>
                            </div>
                        </div>
                    </div>

                    <p v-if="editing && protocol !== editing.protocol" class="mt-3 text-[11.5px] text-warning">
                        协议已从 {{ editing.protocol }} 改为
                        {{ protocol }}：原有用户的字段不会自动转换，请核对下方用户列表。
                    </p>

                    <!-- 协议专有参数 -->
                    <div
                        v-if="hasProtocolParams"
                        class="mt-4 grid grid-cols-1 gap-3.5 border-t border-dashed border-base-300 pt-4 sm:grid-cols-2">
                        <template v-if="protocol === 'shadowsocks'">
                            <FormField
                                label="加密方式"
                                :hint="
                                    ssMethod === '2022-blake3-chacha20-poly1305'
                                        ? '仅单用户：节点用户须为空，订阅用户不会下发到此节点，订阅中也不会出现它'
                                        : undefined
                                ">
                                <Select
                                    :model-value="ssMethod"
                                    :options="ssMethodOptions"
                                    class="w-full font-mono"
                                    @update:model-value="setSsMethod" />
                            </FormField>
                            <FormField
                                label="服务端主密钥"
                                :required="Boolean(ss2022Bytes)"
                                :error="fe('ssPassword')"
                                :hint="
                                    ss2022Bytes
                                        ? `Base64 编码的 ${ss2022Bytes} 字节 PSK`
                                        : '单用户模式的默认密码，可留空'
                                ">
                                <template #aside>
                                    <button type="button" class="act !text-primary" @click="regenerateSsServerPsk">
                                        生成
                                    </button>
                                </template>
                                <input
                                    v-model="ssPassword"
                                    type="text"
                                    :class="[MONO, fe('ssPassword') && 'border-error/70']" />
                            </FormField>
                            <ToggleRow
                                v-model="udpEnabled"
                                class="sm:col-span-2"
                                label="UDP 转发"
                                hint="同时监听 UDP，转发 UDP 流量" />
                        </template>

                        <template v-else-if="protocol === 'snell' || protocol === 'snell-v6'">
                            <FormField label="PSK 密钥" required :error="fe('snellPsk')">
                                <template #aside>
                                    <button
                                        type="button"
                                        class="act !text-primary"
                                        @click="snellPsk = randomSecret(24)">
                                        生成
                                    </button>
                                </template>
                                <input
                                    v-model="snellPsk"
                                    type="text"
                                    :class="[MONO, fe('snellPsk') && 'border-error/70']" />
                            </FormField>
                            <FormField v-if="protocol === 'snell'" label="协议版本" hint="v5 兼容 v4 客户端">
                                <Segmented
                                    v-model="snellVersion"
                                    block
                                    :options="[
                                        { value: 5, label: 'v5' },
                                        { value: 4, label: 'v4' },
                                    ]" />
                            </FormField>
                            <FormField
                                v-if="protocol === 'snell'"
                                class="sm:col-span-2"
                                label="混淆模式"
                                hint="http / tls 仅做流量外观伪装">
                                <Segmented
                                    v-model="snellObfs"
                                    block
                                    :options="[
                                        { value: 'none', label: '无' },
                                        { value: 'http', label: 'HTTP' },
                                        { value: 'tls', label: 'TLS' },
                                    ]" />
                            </FormField>
                            <FormField
                                v-else
                                label="模式"
                                :error="fe('snellV6Mode')"
                                :hint="snellV6Mode === 'unsafe-raw' ? '不加密、不鉴权，仅用于回环地址' : undefined">
                                <Segmented
                                    v-model="snellV6Mode"
                                    block
                                    :options="[
                                        { value: 'default', label: 'default' },
                                        { value: 'unshaped', label: 'unshaped' },
                                        { value: 'unsafe-raw', label: 'unsafe-raw' },
                                    ]" />
                            </FormField>
                        </template>

                        <template v-else-if="protocol === 'dokodemo'">
                            <FormField
                                label="固定转发目标"
                                required
                                :error="fe('dokodemoTarget')"
                                hint="所有入站连接都转发到这里">
                                <input
                                    v-model="dokodemoTarget"
                                    type="text"
                                    :class="[MONO, fe('dokodemoTarget') && 'border-error/70']"
                                    placeholder="127.0.0.1:8080" />
                            </FormField>
                            <ToggleRow v-model="udpEnabled" class="self-end" label="UDP 转发" />
                        </template>

                        <template v-else-if="protocol === 'hysteria2'">
                            <FormField label="Salamander 混淆密码" hint="留空则不混淆；客户端需填同一密码">
                                <template #aside>
                                    <button
                                        type="button"
                                        class="act !text-primary"
                                        @click="hy2Salamander = randomSecret(16)">
                                        生成
                                    </button>
                                </template>
                                <input v-model="hy2Salamander" type="text" :class="MONO" />
                            </FormField>
                            <FormField label="认证超时（秒）" hint="留空使用 Rose 默认值">
                                <input
                                    v-model.number="hy2AuthTimeoutSecs"
                                    type="number"
                                    min="1"
                                    :class="[INPUT, 'num']"
                                    placeholder="默认" />
                            </FormField>
                            <FormField label="发送限速 send_bps" :hint="bpsHint(hy2SendBps, '服务端 → 客户端（下载）')">
                                <input
                                    v-model.number="hy2SendBps"
                                    type="number"
                                    min="0"
                                    :class="[INPUT, 'num']"
                                    placeholder="不限" />
                            </FormField>
                            <FormField label="接收限速 recv_bps" :hint="bpsHint(hy2RecvBps, '客户端 → 服务端（上传）')">
                                <input
                                    v-model.number="hy2RecvBps"
                                    type="number"
                                    min="0"
                                    :class="[INPUT, 'num']"
                                    placeholder="不限" />
                            </FormField>
                            <ToggleRow
                                v-model="hy2IgnoreClientBandwidth"
                                class="sm:col-span-2"
                                label="忽略客户端带宽声明"
                                hint="不按客户端上报的带宽做 Brutal 拥塞控制，改用 BBR" />
                            <ToggleRow
                                v-model="udpEnabled"
                                class="sm:col-span-2"
                                label="允许 UDP"
                                hint="允许客户端通过 QUIC 数据报转发 UDP" />
                        </template>

                        <template v-else-if="protocol === 'hysteria' || protocol === 'masque'">
                            <FormField v-if="protocol === 'hysteria'" label="XPlus 混淆密码" hint="留空则不混淆">
                                <input v-model="hysteriaObfs" type="text" :class="MONO" />
                            </FormField>
                            <ToggleRow
                                v-model="allowAnonymous"
                                :class="protocol === 'hysteria' ? 'self-end' : 'sm:col-span-2'"
                                label="无用户时允许匿名"
                                hint="用户列表为空时不做鉴权" />
                        </template>

                        <template v-else-if="protocol === 'tuic'">
                            <FormField class="sm:col-span-2" label="拥塞控制" hint="默认由 Rose 决定">
                                <Segmented
                                    v-model="tuicCongestion"
                                    block
                                    :options="[
                                        { value: '', label: '默认' },
                                        { value: 'bbr', label: 'BBR' },
                                        { value: 'cubic', label: 'CUBIC' },
                                        { value: 'new_reno', label: 'NewReno' },
                                    ]" />
                            </FormField>
                        </template>

                        <template v-else-if="protocol === 'trojan'">
                            <div class="sm:col-span-2">
                                <div class="mb-1.5 flex items-center justify-between gap-2">
                                    <span class="text-[11.5px] font-medium text-base-content/75">回落 fallbacks</span>
                                    <button type="button" class="act !text-primary" @click="addFallback">
                                        + 添加回落
                                    </button>
                                </div>
                                <p v-if="trojanFallbacks.length === 0" class="sub">
                                    未通过 Trojan 鉴权的连接会被直接断开。添加回落后，可按 SNI / ALPN /
                                    路径转给真实网站。
                                </p>
                                <div v-else class="overflow-hidden rounded-md border border-base-300/80">
                                    <div
                                        class="hidden items-center gap-2 bg-base-content/[0.035] px-2.5 py-1.5 text-[11px] font-medium text-base-content/55 md:flex">
                                        <div class="grid flex-1 grid-cols-12 gap-2">
                                            <span class="md:col-span-4">
                                                目标 dest
                                                <span class="ml-0.5 text-error/70">*</span>
                                            </span>
                                            <span class="md:col-span-3">SNI name</span>
                                            <span class="md:col-span-2">ALPN</span>
                                            <span class="md:col-span-2">路径 path</span>
                                            <span class="md:col-span-1">xver</span>
                                        </div>
                                        <span class="w-7 shrink-0" />
                                    </div>
                                    <div
                                        v-for="(f, idx) in trojanFallbacks"
                                        :key="idx"
                                        class="border-t border-base-300/60 px-2.5 py-2 first:border-t-0 md:first:border-t">
                                        <div class="flex items-start gap-2">
                                            <div class="grid flex-1 grid-cols-1 gap-2 md:grid-cols-12">
                                                <input
                                                    v-model="f.dest"
                                                    type="text"
                                                    :class="[
                                                        MONO,
                                                        'md:col-span-4',
                                                        fe(`fallback:${idx}`) && 'border-error/70',
                                                    ]"
                                                    placeholder="127.0.0.1:80" />
                                                <input
                                                    v-model="f.name"
                                                    type="text"
                                                    :class="[MONO, 'md:col-span-3']"
                                                    placeholder="any" />
                                                <input
                                                    v-model="f.alpn"
                                                    type="text"
                                                    :class="[MONO, 'md:col-span-2']"
                                                    placeholder="h2" />
                                                <input
                                                    v-model="f.path"
                                                    type="text"
                                                    :class="[MONO, 'md:col-span-2']"
                                                    placeholder="/" />
                                                <select
                                                    v-model.number="f.xver"
                                                    class="select select-sm w-full text-[12px] md:col-span-1"
                                                    title="向回落目标发送的 PROXY protocol 版本">
                                                    <option :value="null">0</option>
                                                    <option :value="1">1</option>
                                                    <option :value="2">2</option>
                                                </select>
                                            </div>
                                            <button
                                                type="button"
                                                class="mt-0.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-md text-base-content/45 transition-colors hover:bg-error/10 hover:text-error"
                                                :aria-label="`移除第 ${idx + 1} 条回落`"
                                                @click="trojanFallbacks.splice(idx, 1)">
                                                ✕
                                            </button>
                                        </div>
                                        <p v-if="fe(`fallback:${idx}`)" class="mt-1 text-[11px] text-error">
                                            {{ fe(`fallback:${idx}`) }}
                                        </p>
                                    </div>
                                </div>
                            </div>
                        </template>
                    </div>
                </EditorSection>

                <!-- ② 基础与监听 -->
                <EditorSection id="basic" title="基础与监听" :issues="sectionIssues('basic')">
                    <div class="grid grid-cols-1 gap-3.5 sm:grid-cols-4">
                        <FormField
                            class="sm:col-span-2"
                            label="目标机器"
                            required
                            :error="fe('machine')"
                            :hint="editing ? '节点创建后不能迁移到其他机器' : undefined">
                            <Select
                                :model-value="machineId || undefined"
                                :options="machineOptions"
                                placeholder="选择 Rose Agent 机器"
                                :disabled="Boolean(editing)"
                                class="w-full"
                                :class="fe('machine') && 'border-error/70'"
                                @update:model-value="machineId = String($event ?? '')" />
                        </FormField>
                        <FormField class="sm:col-span-2" label="节点名称" for="node-name" required :error="fe('name')">
                            <input
                                id="node-name"
                                v-model="name"
                                type="text"
                                :class="[INPUT, fe('name') && 'border-error/70']"
                                placeholder="例如：香港 VLESS" />
                        </FormField>
                        <FormField
                            class="sm:col-span-2"
                            label="监听地址"
                            for="node-listen"
                            hint="0.0.0.0 监听所有 IPv4；:: 同时监听 IPv6">
                            <input id="node-listen" v-model="listen" type="text" :class="MONO" placeholder="0.0.0.0" />
                        </FormField>
                        <FormField label="端口" for="node-port" required :error="fe('port')">
                            <input
                                id="node-port"
                                v-model.number="port"
                                type="number"
                                min="1"
                                max="65535"
                                :class="[INPUT, 'num', fe('port') && 'border-error/70']" />
                        </FormField>
                        <FormField label="Inbound Tag" for="node-tag" hint="留空自动生成">
                            <input
                                id="node-tag"
                                v-model="tag"
                                type="text"
                                :class="MONO"
                                :placeholder="`${protocol}-${port || 443}`" />
                        </FormField>
                        <ToggleRow
                            v-model="enabled"
                            class="sm:col-span-4"
                            label="启用节点"
                            hint="关闭后只保存配置，Agent 不会启动这个入站" />
                    </div>
                </EditorSection>

                <!-- ③ 传输层 -->
                <EditorSection
                    v-if="!protoMeta.integratedQuic"
                    id="transport"
                    title="传输层"
                    description="客户端与节点之间承载协议数据的方式"
                    :issues="sectionIssues('transport')">
                    <div class="grid grid-cols-2 gap-1.5 sm:grid-cols-5">
                        <button
                            v-for="t in TRANSPORT_CHOICES"
                            :key="t.value"
                            type="button"
                            :aria-pressed="transportType === t.value"
                            class="rounded-md border px-2.5 py-1.5 text-left transition-colors"
                            :class="
                                transportType === t.value
                                    ? 'border-primary/70 bg-primary/10'
                                    : 'border-base-300 hover:border-base-content/30'
                            "
                            @click="transportType = t.value">
                            <span
                                class="block text-[12px]"
                                :class="
                                    transportType === t.value ? 'font-medium text-primary' : 'text-base-content/85'
                                ">
                                {{ t.label }}
                            </span>
                            <span class="mt-0.5 block truncate text-[10.5px] text-base-content/50">{{ t.hint }}</span>
                        </button>
                    </div>

                    <div
                        v-if="transportType !== 'quic'"
                        class="mt-4 grid grid-cols-1 gap-3.5 border-t border-dashed border-base-300 pt-4 sm:grid-cols-2">
                        <template v-if="transportType === 'tcp'">
                            <ToggleRow
                                v-model="tcpProxyProtocol"
                                class="sm:col-span-2"
                                label="接受 PROXY protocol"
                                hint="节点前有 HAProxy / 负载均衡时开启，以拿到客户端真实 IP；不能与 Vision 流控同时使用" />
                        </template>

                        <template v-else-if="['ws', 'httpupgrade', 'xhttp', 'h2'].includes(transportType)">
                            <FormField label="Path">
                                <input
                                    v-model="wsPath"
                                    type="text"
                                    :class="MONO"
                                    :placeholder="transportType === 'h2' ? '/h2' : '/ws'" />
                            </FormField>
                            <FormField v-if="transportType === 'h2'" label="Hosts" hint="逗号分隔，可留空">
                                <input
                                    v-model="h2Hosts"
                                    type="text"
                                    :class="MONO"
                                    placeholder="a.example.com, b.example.com" />
                            </FormField>
                            <FormField v-else label="Host" hint="可留空">
                                <input v-model="wsHost" type="text" :class="MONO" placeholder="cdn.example.com" />
                            </FormField>
                            <FormField v-if="transportType === 'xhttp'" class="sm:col-span-2" label="XHTTP 模式">
                                <Segmented
                                    v-model="xhttpMode"
                                    block
                                    :options="[
                                        { value: 'auto', label: 'auto' },
                                        { value: 'packet-up', label: 'packet-up' },
                                        { value: 'stream-up', label: 'stream-up' },
                                        { value: 'stream-one', label: 'stream-one' },
                                    ]" />
                            </FormField>
                            <FormField
                                v-if="transportType === 'xhttp'"
                                label="最大会话数 max_sessions"
                                hint="留空使用 Rose 默认值">
                                <input
                                    v-model.number="xhttpMaxSessions"
                                    type="number"
                                    min="1"
                                    :class="[INPUT, 'num']"
                                    placeholder="默认" />
                            </FormField>
                        </template>

                        <template v-else-if="transportType === 'grpc'">
                            <FormField label="Service Name">
                                <input v-model="grpcService" type="text" :class="MONO" placeholder="GunService" />
                            </FormField>
                            <FormField label="Authority" hint="可留空">
                                <input v-model="grpcAuthority" type="text" :class="MONO" />
                            </FormField>
                        </template>

                        <template v-else-if="transportType === 'mkcp'">
                            <FormField class="sm:col-span-2" label="加密">
                                <Segmented
                                    v-model="mkcpSecurity"
                                    block
                                    :options="[
                                        { value: 'none', label: 'none' },
                                        { value: 'original', label: 'original' },
                                        { value: 'aes-128-gcm', label: 'aes-128-gcm' },
                                    ]" />
                            </FormField>
                            <FormField label="Seed" hint="可留空">
                                <input v-model="mkcpSeed" type="text" :class="MONO" />
                            </FormField>
                            <FormField label="头部伪装">
                                <Select v-model="mkcpHeader" :options="MKCP_HEADERS" class="w-full" />
                            </FormField>
                            <FormField
                                v-if="mkcpHeader === 'dns'"
                                class="sm:col-span-2"
                                label="DNS 域名"
                                required
                                :error="fe('mkcpDnsDomain')">
                                <input
                                    v-model="mkcpDnsDomain"
                                    type="text"
                                    :class="[MONO, fe('mkcpDnsDomain') && 'border-error/70']"
                                    placeholder="example.com" />
                            </FormField>
                        </template>

                        <template v-else-if="transportType === 'obfs'">
                            <FormField class="sm:col-span-2" label="混淆模式">
                                <Segmented
                                    v-model="obfsMode"
                                    :options="[
                                        { value: 'http', label: 'HTTP' },
                                        { value: 'tls', label: 'TLS' },
                                    ]" />
                            </FormField>
                        </template>

                        <template v-else-if="transportType === 'shadowtls'">
                            <FormField label="版本">
                                <Segmented
                                    v-model="shadowTlsVersion"
                                    block
                                    :options="[
                                        { value: 3, label: 'v3' },
                                        { value: 2, label: 'v2' },
                                        { value: 1, label: 'v1' },
                                    ]" />
                            </FormField>
                            <FormField
                                label="握手目标"
                                required
                                :error="fe('shadowTlsHandshake')"
                                hint="真实存在的 TLS 1.3 站点">
                                <input
                                    v-model="shadowTlsHandshake"
                                    type="text"
                                    :class="[MONO, fe('shadowTlsHandshake') && 'border-error/70']"
                                    placeholder="www.bing.com:443" />
                            </FormField>
                            <FormField label="密码" :required="shadowTlsVersion === 2" :error="fe('shadowTlsPassword')">
                                <template #aside>
                                    <button
                                        type="button"
                                        class="act !text-primary"
                                        @click="shadowTlsPassword = randomSecret(16)">
                                        生成
                                    </button>
                                </template>
                                <input
                                    v-model="shadowTlsPassword"
                                    type="text"
                                    :class="[MONO, fe('shadowTlsPassword') && 'border-error/70']" />
                            </FormField>
                            <ToggleRow
                                v-model="shadowTlsStrict"
                                class="self-end"
                                label="Strict 模式"
                                hint="v3 严格校验" />
                            <div v-if="shadowTlsVersion === 3" class="sm:col-span-2">
                                <div class="mb-1.5 flex items-center justify-between gap-2">
                                    <span class="text-[11.5px] font-medium text-base-content/75">
                                        ShadowTLS 用户
                                        <span class="font-normal text-base-content/50">（可选，填写后按用户鉴权）</span>
                                    </span>
                                    <button
                                        type="button"
                                        class="act !text-primary"
                                        @click="
                                            shadowTlsUsers.push({
                                                name: `stls-${shadowTlsUsers.length + 1}`,
                                                password: randomSecret(16),
                                            })
                                        ">
                                        + 添加
                                    </button>
                                </div>
                                <div v-if="shadowTlsUsers.length > 0" class="flex flex-col gap-1.5">
                                    <div v-for="(u, idx) in shadowTlsUsers" :key="idx" class="flex items-center gap-2">
                                        <input
                                            v-model="u.name"
                                            type="text"
                                            :class="[
                                                INPUT,
                                                'max-w-[180px]',
                                                fe(`stls:${idx}`) && !u.name.trim() && 'border-error/70',
                                            ]"
                                            placeholder="name" />
                                        <input
                                            v-model="u.password"
                                            type="text"
                                            :class="[
                                                MONO,
                                                fe(`stls:${idx}`) && !u.password.trim() && 'border-error/70',
                                            ]"
                                            placeholder="password" />
                                        <button
                                            type="button"
                                            class="flex h-7 w-7 shrink-0 items-center justify-center rounded-md text-base-content/45 transition-colors hover:bg-error/10 hover:text-error"
                                            :aria-label="`移除 ShadowTLS 用户 ${idx + 1}`"
                                            @click="shadowTlsUsers.splice(idx, 1)">
                                            ✕
                                        </button>
                                    </div>
                                </div>
                            </div>
                        </template>

                        <!-- 客户端真实 IP：PROXY protocol 或 HTTP 转发头 -->
                        <template
                            v-if="(transportType === 'tcp' && tcpProxyProtocol) || HTTP_TRANSPORTS.has(transportType)">
                            <FormField
                                v-if="HTTP_TRANSPORTS.has(transportType)"
                                label="真实 IP 请求头"
                                hint="逗号分隔，如 X-Forwarded-For, CF-Connecting-IP；留空则不读取">
                                <input v-model="trustedXff" type="text" :class="MONO" placeholder="X-Forwarded-For" />
                            </FormField>
                            <FormField
                                :class="!HTTP_TRANSPORTS.has(transportType) && 'sm:col-span-2'"
                                label="可信代理 trusted_proxies"
                                :error="fe('trustedProxies')"
                                hint="逗号分隔的 IP / CIDR；留空表示信任任何来源，客户端可伪造 IP">
                                <input
                                    v-model="trustedProxies"
                                    type="text"
                                    :class="[MONO, fe('trustedProxies') && 'border-error/70']"
                                    placeholder="10.0.0.0/8, 173.245.48.0/20" />
                            </FormField>
                        </template>
                    </div>

                    <p v-if="OUTERLESS_TRANSPORTS.has(transportType)" class="sub mt-3">
                        {{ transportDisplay }} 自带伪装层，不能再叠加 TLS / REALITY，安全层已自动设为「无加密」。
                    </p>
                    <p v-else-if="transportType === 'quic'" class="sub mt-3">QUIC 传输必须在安全层启用 TLS。</p>
                    <p v-else-if="transportType === 'tcp'" class="sub mt-3">
                        原始 TCP。VLESS 搭配 REALITY + xtls-rprx-vision 是最常见的组合。
                    </p>
                </EditorSection>

                <!-- ④ 安全层 -->
                <EditorSection
                    id="security"
                    title="安全层"
                    :description="
                        protoMeta.integratedQuic
                            ? `${protoMeta.label} 使用内置 QUIC，必须配置 TLS 证书`
                            : '对外暴露的加密与伪装方式'
                    "
                    :issues="sectionIssues('security')">
                    <Segmented v-model="securityMode" :options="securityOptions" block label="安全层" />

                    <p
                        v-if="securityMode === 'none' && ['trojan', 'anytls', 'naive'].includes(protocol)"
                        class="mt-3 text-[11.5px] leading-relaxed text-warning">
                        {{ protoMeta.label }} 的客户端默认走 TLS。只有前面已有反向代理（如 Nginx / Caddy）负责 TLS
                        时才应选「无加密」，否则客户端无法连接。
                    </p>
                    <p v-else-if="securityMode === 'none'" class="sub mt-3">
                        明文传输。只建议在内网，或已经有外层加密（如 ShadowTLS、Shadowsocks）时使用。
                    </p>

                    <div v-else-if="securityMode === 'tls'" class="mt-4 grid grid-cols-1 gap-3.5 sm:grid-cols-2">
                        <FormField class="sm:col-span-2" label="证书来源">
                            <Segmented
                                v-model="tlsInputMode"
                                size="xs"
                                :options="[
                                    { value: 'path', label: '服务器上的文件路径' },
                                    { value: 'pem', label: '粘贴 PEM 内容' },
                                ]" />
                        </FormField>
                        <template v-if="tlsInputMode === 'path'">
                            <FormField
                                label="证书 cert_path"
                                required
                                :error="fe('tlsCert')"
                                hint="Agent 所在机器上的路径">
                                <input
                                    v-model="tlsCertPath"
                                    type="text"
                                    :class="[MONO, fe('tlsCert') && 'border-error/70']"
                                    placeholder="/etc/ssl/cert.pem" />
                            </FormField>
                            <FormField label="私钥 key_path" required :error="fe('tlsKey')">
                                <input
                                    v-model="tlsKeyPath"
                                    type="text"
                                    :class="[MONO, fe('tlsKey') && 'border-error/70']"
                                    placeholder="/etc/ssl/key.pem" />
                            </FormField>
                        </template>
                        <template v-else>
                            <FormField label="证书 cert_pem" required :error="fe('tlsCert')">
                                <textarea
                                    v-model="tlsCertPem"
                                    rows="4"
                                    class="textarea textarea-sm w-full font-mono text-[11px] leading-snug"
                                    :class="fe('tlsCert') && 'border-error/70'"
                                    placeholder="-----BEGIN CERTIFICATE-----" />
                            </FormField>
                            <FormField label="私钥 key_pem" required :error="fe('tlsKey')">
                                <textarea
                                    v-model="tlsKeyPem"
                                    rows="4"
                                    class="textarea textarea-sm w-full font-mono text-[11px] leading-snug"
                                    :class="fe('tlsKey') && 'border-error/70'"
                                    placeholder="-----BEGIN PRIVATE KEY-----" />
                            </FormField>
                        </template>
                        <FormField label="ALPN" hint="逗号分隔，可留空">
                            <input v-model="tlsAlpn" type="text" :class="MONO" placeholder="h2, http/1.1" />
                        </FormField>
                        <FormField label="SNI 列表" hint="逗号分隔，可留空">
                            <input v-model="tlsServerNames" type="text" :class="MONO" placeholder="example.com" />
                        </FormField>
                    </div>

                    <div v-else class="mt-4 grid grid-cols-1 gap-3.5 sm:grid-cols-2">
                        <FormField
                            class="sm:col-span-2"
                            label="私钥 private_key"
                            required
                            :error="fe('realityKey')"
                            hint="base64url 编码的 32 字节 X25519 私钥，只保存在服务端">
                            <template #aside>
                                <button type="button" class="act !text-primary" @click="generateRealityKeys">
                                    生成密钥对
                                </button>
                            </template>
                            <input
                                v-model="realityPrivateKey"
                                type="text"
                                autocomplete="off"
                                spellcheck="false"
                                :class="[MONO, fe('realityKey') && 'border-error/70']" />
                        </FormField>
                        <FormField class="sm:col-span-2" label="公钥 public_key" hint="客户端订阅中的 pbk，可留空">
                            <template #aside>
                                <button
                                    type="button"
                                    class="act"
                                    :disabled="!realityPrivateKey.trim()"
                                    @click="derivePublicKey">
                                    由私钥推导
                                </button>
                            </template>
                            <input v-model="realityPublicKey" type="text" spellcheck="false" :class="MONO" />
                        </FormField>
                        <FormField
                            label="回落目标 dest"
                            required
                            :error="fe('realityDest')"
                            hint="需支持 TLS 1.3 + H2 的真实站点">
                            <input
                                v-model="realityDest"
                                type="text"
                                :class="[MONO, fe('realityDest') && 'border-error/70']"
                                placeholder="www.microsoft.com:443" />
                        </FormField>
                        <FormField
                            label="server_names"
                            required
                            :error="fe('realityServerNames')"
                            hint="逗号分隔，客户端 SNI 必须在其中">
                            <input
                                v-model="realityServerNames"
                                type="text"
                                :class="[MONO, fe('realityServerNames') && 'border-error/70']"
                                placeholder="www.microsoft.com" />
                        </FormField>
                        <FormField
                            class="sm:col-span-2"
                            label="short_ids"
                            :error="fe('realityShortIds')"
                            hint="逗号分隔；偶数位十六进制，最长 16 位，可含空串">
                            <template #aside>
                                <button type="button" class="act !text-primary" @click="regenerateShortIds">
                                    生成
                                </button>
                            </template>
                            <input
                                v-model="realityShortIds"
                                type="text"
                                :class="[MONO, fe('realityShortIds') && 'border-error/70']"
                                placeholder="0123456789abcdef" />
                        </FormField>
                        <div class="sm:col-span-2">
                            <button
                                type="button"
                                class="act flex items-center gap-1 !px-0"
                                :aria-expanded="realityMoreOpen"
                                @click="realityMoreOpen = !realityMoreOpen">
                                更多 REALITY 选项
                                <svg
                                    viewBox="0 0 24 24"
                                    class="h-3.5 w-3.5 transition-transform"
                                    :class="realityMoreOpen && 'rotate-180'"
                                    fill="none"
                                    stroke="currentColor"
                                    stroke-width="1.8"
                                    stroke-linecap="round"
                                    stroke-linejoin="round"
                                    aria-hidden="true">
                                    <path d="m6 9 6 6 6-6" />
                                </svg>
                            </button>
                        </div>
                        <template v-if="realityMoreOpen">
                            <FormField label="ALPN" hint="逗号分隔，可留空">
                                <input v-model="realityAlpn" type="text" :class="MONO" placeholder="h2, http/1.1" />
                            </FormField>
                            <FormField label="最大时间差（秒）" hint="客户端时钟偏差上限，留空不检查">
                                <input
                                    v-model.number="realityMaxTimeDiff"
                                    type="number"
                                    min="0"
                                    :class="[INPUT, 'num']"
                                    placeholder="不检查" />
                            </FormField>
                            <FormField label="最低客户端版本" :error="fe('realityMinVer')" hint="Xray 版本号，如 1.8.0">
                                <input
                                    v-model="realityMinClientVer"
                                    type="text"
                                    :class="[MONO, fe('realityMinVer') && 'border-error/70']"
                                    placeholder="不限" />
                            </FormField>
                            <FormField
                                label="最高客户端版本"
                                :error="fe('realityMaxVer')"
                                hint="Xray 版本号，如 25.1.1">
                                <input
                                    v-model="realityMaxClientVer"
                                    type="text"
                                    :class="[MONO, fe('realityMaxVer') && 'border-error/70']"
                                    placeholder="不限" />
                            </FormField>
                            <FormField label="dest 连接超时（秒）" hint="默认 10 秒">
                                <input
                                    v-model.number="realityDestTimeout"
                                    type="number"
                                    min="1"
                                    :class="[INPUT, 'num']"
                                    placeholder="10" />
                            </FormField>
                            <ToggleRow
                                v-model="realityImitateDest"
                                class="self-end"
                                label="模仿 dest 握手"
                                hint="探测 dest 以模仿其密码套件与记录长度（默认开启）" />
                        </template>
                    </div>
                </EditorSection>

                <!-- ⑤ 用户 -->
                <EditorSection
                    v-if="protoMeta.userKind !== 'none'"
                    id="users"
                    title="用户"
                    :description="
                        protoMeta.userKind === 'userpass'
                            ? '用户列表为空时表示免认证'
                            : '每个用户一组独立凭据；保存后可在用户页单独调整'
                    "
                    :issues="sectionIssues('users')">
                    <template #aside>
                        <button
                            type="button"
                            class="btn btn-sm h-7 min-h-7 border-base-300 bg-transparent px-2.5 text-[11.5px] font-normal hover:border-primary/60 hover:bg-primary/10"
                            @click="addUser">
                            <svg
                                viewBox="0 0 24 24"
                                class="h-3.5 w-3.5"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="2"
                                stroke-linecap="round"
                                aria-hidden="true">
                                <path d="M12 5v14M5 12h14" />
                            </svg>
                            添加用户
                        </button>
                    </template>

                    <p v-if="fe('users')" class="mb-2 text-[11.5px] text-error">{{ fe('users') }}</p>

                    <div
                        v-if="users.length === 0"
                        class="flex flex-col items-center rounded-md border border-dashed border-base-300 px-4 py-6 text-center">
                        <p class="text-[12px] text-base-content/70">还没有用户</p>
                        <p class="sub mt-1">
                            {{
                                protoMeta.userKind === 'userpass'
                                    ? '当前为免认证模式，任何人都能连接这个入站'
                                    : '没有用户时客户端无法通过鉴权，建议至少添加一个'
                            }}
                        </p>
                    </div>

                    <div v-else class="overflow-hidden rounded-md border border-base-300/80">
                        <!-- 列头（中屏以上） -->
                        <div class="hidden items-center gap-2 bg-base-content/[0.035] px-2.5 py-1.5 md:flex">
                            <div class="grid flex-1 grid-cols-12 gap-2">
                                <span
                                    v-for="col in userColumns"
                                    :key="col.key"
                                    class="text-[11px] font-medium text-base-content/55"
                                    :class="col.span">
                                    {{ col.label }}
                                    <span v-if="col.required" class="ml-0.5 text-error/70">*</span>
                                </span>
                            </div>
                            <span class="w-7 shrink-0" />
                        </div>

                        <div
                            v-for="(u, idx) in users"
                            :key="idx"
                            class="border-t border-base-300/60 px-2.5 py-2 first:border-t-0 md:first:border-t">
                            <div class="flex items-start gap-2">
                                <div class="grid flex-1 grid-cols-1 gap-2 md:grid-cols-12">
                                    <div v-for="col in userColumns" :key="col.key" class="min-w-0" :class="col.span">
                                        <span class="mb-1 block text-[11px] text-base-content/55 md:hidden">
                                            {{ col.label }}
                                        </span>
                                        <select
                                            v-if="col.type === 'flow'"
                                            class="select select-sm w-full text-[12px]"
                                            :class="fe(`user:${idx}:flow`) && 'border-error/70'"
                                            :value="typeof u.flow === 'string' ? u.flow : ''"
                                            @change="setFlow(u, ($event.target as HTMLSelectElement).value)">
                                            <option value="">无</option>
                                            <option value="xtls-rprx-vision">Vision</option>
                                            <option
                                                v-if="
                                                    typeof u.flow === 'string' &&
                                                    u.flow &&
                                                    u.flow !== 'xtls-rprx-vision'
                                                "
                                                :value="u.flow">
                                                {{ u.flow }}
                                            </option>
                                        </select>
                                        <input
                                            v-else-if="col.type === 'number'"
                                            v-model.number="u[col.key]"
                                            type="number"
                                            min="0"
                                            class="input input-sm num w-full text-[12px]"
                                            :placeholder="col.placeholder" />
                                        <div v-else class="relative">
                                            <input
                                                v-model="u[col.key]"
                                                type="text"
                                                spellcheck="false"
                                                class="input input-sm w-full"
                                                :class="[
                                                    col.mono ? 'font-mono text-[11.5px]' : 'text-[12.5px]',
                                                    col.gen && 'pr-8',
                                                    fe(`user:${idx}:${col.key}`) && 'border-error/70',
                                                ]"
                                                :placeholder="col.placeholder" />
                                            <button
                                                v-if="col.gen"
                                                type="button"
                                                class="absolute top-1/2 right-1 flex h-6 w-6 -translate-y-1/2 items-center justify-center rounded text-base-content/45 transition-colors hover:bg-base-content/[0.08] hover:text-primary"
                                                :title="`随机生成${col.label}`"
                                                :aria-label="`随机生成${col.label}`"
                                                @click="u[col.key] = col.gen()">
                                                <svg
                                                    viewBox="0 0 24 24"
                                                    class="h-3.5 w-3.5"
                                                    fill="none"
                                                    stroke="currentColor"
                                                    stroke-width="1.8"
                                                    stroke-linecap="round"
                                                    stroke-linejoin="round"
                                                    aria-hidden="true">
                                                    <path d="M20 11a8 8 0 0 0-14.9-3.9M4 4v4h4" />
                                                    <path d="M4 13a8 8 0 0 0 14.9 3.9M20 20v-4h-4" />
                                                </svg>
                                            </button>
                                        </div>
                                    </div>
                                </div>
                                <button
                                    type="button"
                                    class="mt-0.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-md text-base-content/45 transition-colors hover:bg-error/10 hover:text-error max-md:mt-5"
                                    :aria-label="`移除第 ${idx + 1} 个用户`"
                                    :title="`移除第 ${idx + 1} 个用户`"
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
                            <p v-if="rowIssue(idx)" class="mt-1 text-[11px] text-error">{{ rowIssue(idx) }}</p>
                        </div>
                    </div>
                </EditorSection>

                <!-- ⑥ 高级 -->
                <EditorSection
                    id="advanced"
                    title="高级"
                    description="连接上限、握手超时，以及表单未覆盖的原始字段"
                    :issues="sectionIssues('advanced')"
                    :collapsed="!advancedOpen">
                    <template #aside>
                        <button
                            type="button"
                            class="act flex items-center gap-1"
                            :aria-expanded="advancedOpen"
                            @click="advancedOpen = !advancedOpen">
                            {{ advancedOpen ? '收起' : '展开' }}
                            <svg
                                viewBox="0 0 24 24"
                                class="h-3.5 w-3.5 transition-transform"
                                :class="advancedOpen && 'rotate-180'"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="1.8"
                                stroke-linecap="round"
                                stroke-linejoin="round"
                                aria-hidden="true">
                                <path d="m6 9 6 6 6-6" />
                            </svg>
                        </button>
                    </template>

                    <div class="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
                        <p v-if="!maxConnectionsSupported || !handshakeTimeoutSupported" class="sub sm:col-span-2">
                            {{
                                !maxConnectionsSupported && !handshakeTimeoutSupported
                                    ? `${protoMeta.label} 不支持连接数上限和握手超时，这两项已隐藏。`
                                    : !maxConnectionsSupported
                                      ? `${protoMeta.integratedQuic ? protoMeta.label : 'mKCP 传输'} 不支持连接数上限，该项已隐藏。`
                                      : `${protoMeta.label} 使用内置 QUIC，不使用握手超时，该项已隐藏。`
                            }}
                        </p>
                        <FormField v-if="maxConnectionsSupported" label="最大并发连接数" hint="留空表示不限制">
                            <input
                                v-model.number="maxConnections"
                                type="number"
                                min="0"
                                :class="[INPUT, 'num']"
                                placeholder="不限" />
                        </FormField>
                        <FormField v-if="handshakeTimeoutSupported" label="握手超时（秒）" hint="默认 10 秒">
                            <input
                                v-model.number="handshakeTimeoutSecs"
                                type="number"
                                min="0"
                                :class="[INPUT, 'num']"
                                placeholder="默认" />
                        </FormField>
                        <FormField
                            class="sm:col-span-2"
                            label="附加配置 JSON"
                            :error="fe('extraJson')"
                            :hint="
                                editing && extraConfigJson
                                    ? '这里是该节点里表单未识别的字段，保存时会原样合并回去'
                                    : '合并到节点配置顶层，用于表单未提供的字段'
                            ">
                            <textarea
                                v-model="extraConfigJson"
                                rows="5"
                                spellcheck="false"
                                class="textarea textarea-sm w-full font-mono text-[11.5px] leading-snug"
                                :class="fe('extraJson') && 'border-error/70'"
                                placeholder='{ "fallbacks": [{ "dest": "127.0.0.1:80" }] }' />
                        </FormField>
                    </div>
                </EditorSection>
            </form>
        </div>

        <template #footer>
            <div class="mr-auto hidden min-w-0 items-center gap-2 text-[11.5px] text-base-content/60 sm:flex">
                <span class="dot shrink-0" :class="selectedMachine?.online ? 'dot-live' : ''" />
                <span class="max-w-[160px] truncate">{{ selectedMachine?.name ?? '未选择机器' }}</span>
                <span class="text-base-content/30">/</span>
                <span class="num truncate">{{ summaryLine }}</span>
            </div>
            <button
                type="button"
                class="btn btn-ghost btn-sm h-8 min-h-8 px-3 text-[12px] font-normal"
                @click="emit('close')">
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
