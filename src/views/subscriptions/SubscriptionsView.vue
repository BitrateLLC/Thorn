<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import ModalShell from '../../components/layout/ModalShell.vue'
import ModuleHeader from '../../components/layout/ModuleHeader.vue'
import CouponsPanel from '../../components/subscriptions/CouponsPanel.vue'
import Switch from '../../components/ui/Switch.vue'
import RowActions from '../../components/ui/RowActions.vue'
import FormField from '../../components/ui/FormField.vue'
import EditorSection from '../../components/nodes/EditorSection.vue'
import { subscriptionUrl, useAuth } from '../../composables/useAuth'
import { useToast } from '../../composables/useToast'
import { findModule } from '../../shared/constants/modules'
import { useI18n } from '../../i18n'
import type {
    EndpointMode,
    MachineView,
    NodeView,
    SubEndpointView,
    SubOrderView,
    SubPlanView,
    SubscriptionPreviewResponse,
    UserSubscriptionView,
    UserView,
} from '../../shared/api/models'
import { iamApi } from '../../shared/api/modules/iam'
import { machineApi } from '../../shared/api/modules/machines'
import { nodeApi } from '../../shared/api/modules/nodes'
import { subscriptionApi } from '../../shared/api/modules/subscriptions'
import { formatBytes, formatTimeAgo } from '../../shared/utils/format'
import Select from '../../components/ui/Select.vue'

const GIB = 1024 * 1024 * 1024

const route = useRoute()
const router = useRouter()
const { hasPermission } = useAuth()
const { t } = useI18n()
const { pushToast } = useToast()

const activeTab = computed(() => String(route.meta.child || 'endpoints'))
/** 订单管理里的两个视图：订单流水与用户订阅，放在地址栏（?view=subscriptions） */
const orderView = computed(() => (route.query.view === 'subscriptions' ? 'subscriptions' : 'orders'))
function setOrderView(view: 'orders' | 'subscriptions') {
    void router.replace({ query: view === 'orders' ? {} : { view } })
}
const couponsPanel = ref<InstanceType<typeof CouponsPanel> | null>(null)

/** 页面标题跟随当前二级页面 */
const pageTitle = computed(() => {
    const mod = findModule('subscriptions')
    const current = mod?.children.find((c) => c.id === activeTab.value)
    return current ? t(current.label) : t('nav.subscriptions')
})
/** 按钮级权限：每个按钮对应一个 资源:动作 */
const can = (code: string) => hasPermission(code)

const loading = ref(false)
const endpoints = ref<SubEndpointView[]>([])
const plans = ref<SubPlanView[]>([])
/** 线路 id → 包含它的套餐 */
const plansByEndpoint = computed(() => {
    const map = new Map<number, SubPlanView[]>()
    for (const p of plans.value) {
        for (const id of p.endpoint_ids) map.set(id, [...(map.get(id) ?? []), p])
    }
    return map
})
/** 能在线路表单里直接选套餐：需要看得到套餐，也能改套餐 */
const canPickPlans = computed(() => can('plans:read') && can('plans:update'))
const userSubs = ref<UserSubscriptionView[]>([])
const orders = ref<SubOrderView[]>([])
const physicalNodes = ref<NodeView[]>([])
const machines = ref<MachineView[]>([])
const allUsers = ref<UserView[]>([])

async function refreshAll() {
    loading.value = true
    void couponsPanel.value?.reload()
    try {
        const [eps, pls, subs, ords, nodesRes, usersRes, machinesRes] = await Promise.allSettled([
            // 只拉有查看权限的数据，避免分页面授权后出现无权限报错
            can('endpoints:read') ? subscriptionApi.listEndpoints() : Promise.resolve([] as SubEndpointView[]),
            can('plans:read') ? subscriptionApi.listPlans() : Promise.resolve([] as SubPlanView[]),
            can('orders:read') ? subscriptionApi.listUserSubscriptions() : Promise.resolve([] as typeof userSubs.value),
            can('orders:read') ? subscriptionApi.listOrders() : Promise.resolve([] as typeof orders.value),
            hasPermission('nodes:read') ? nodeApi.list() : Promise.resolve([] as NodeView[]),
            // 发放订阅要选用户，所以有发放权限也能拉用户列表
            can('users:read') || can('orders:create') ? iamApi.listUsers() : Promise.resolve([] as UserView[]),
            // 中转线路要选入口机器；没有机器查看权限时退回到节点所在的机器
            hasPermission('machines:read') ? machineApi.list() : Promise.resolve([] as MachineView[]),
        ])
        const failed: string[] = []
        const pushErr = (label: string, r: PromiseRejectedResult) => {
            failed.push(`${label}(${r.reason instanceof Error ? r.reason.message : String(r.reason)})`)
        }
        if (eps.status === 'fulfilled') endpoints.value = eps.value
        else pushErr('线路', eps)
        if (pls.status === 'fulfilled') plans.value = pls.value
        else pushErr('套餐', pls)
        if (subs.status === 'fulfilled') userSubs.value = subs.value
        else pushErr('订阅', subs)
        if (ords.status === 'fulfilled') orders.value = ords.value
        else pushErr('订单', ords)
        if (nodesRes.status === 'fulfilled') physicalNodes.value = nodesRes.value
        else pushErr('物理节点', nodesRes)
        if (usersRes.status === 'fulfilled') allUsers.value = usersRes.value
        else pushErr('用户', usersRes)
        if (machinesRes.status === 'fulfilled') machines.value = machinesRes.value
        else pushErr('机器', machinesRes)
        if (failed.length > 0) {
            pushToast('error', `部分数据拉取失败: ${failed.join('；')}`)
        }
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        loading.value = false
    }
}

onMounted(() => {
    void refreshAll()
})

// ---- Endpoint (Direct & Chained Relay) Editor ----
const epModalOpen = ref(false)
const editingEp = ref<SubEndpointView | null>(null)
const savingEp = ref(false)
const epName = ref('')
const epMode = ref<EndpointMode>('direct')
const epDirectNodeId = ref<number | ''>('')
/** 中转（四层转发）：入口机器、入口端口（留空自动分配）、是否把客户端真实 IP 传给落地 */
const epRelayMachineId = ref('')
const epRelayPort = ref<string | number>('')
const epRelayProxyProtocol = ref(true)
/** 中转入口：面板管理的 Rose 机器，或没法装 Rose、只能在别处配转发的外部入口 */
const epRelayExternal = ref(false)
/** 外部入口发 PROXY 头时用的出口 IP，逗号或换行分隔 */
const epRelayTrustedIps = ref('')
const epAdvancedOpen = ref(false)
const epPlanIds = ref<number[]>([])
function toggleEpPlan(id: number) {
    epPlanIds.value = epPlanIds.value.includes(id) ? epPlanIds.value.filter((x) => x !== id) : [...epPlanIds.value, id]
}
const EP_MODES: { value: EndpointMode; label: string }[] = [
    { value: 'direct', label: '直连' },
    { value: 'chain', label: '链式' },
    { value: 'forward', label: '中转' },
]
const RELAY_KINDS = [
    { value: false, label: 'Rose 机器' },
    { value: true, label: '外部转发' },
]
const epChainNodeIds = ref<(number | '')[]>([])
const epHostOverride = ref('')
const epPortOverride = ref<string | number>('')
const epSniOverride = ref('')
const epFingerprint = ref('')
const epSkipCert = ref(false)
const epRate = ref<string | number>(1)
const epSort = ref<string | number>(0)
const epEnabled = ref(true)
const epOverridesJson = ref('{}')
const epRemark = ref('')

function openCreateEndpoint() {
    editingEp.value = null
    epName.value = ''
    epMode.value = 'direct'
    epDirectNodeId.value = proxyNodes.value[0]?.id ?? ''
    epChainNodeIds.value = [proxyNodes.value[0]?.id ?? '', proxyNodes.value[1]?.id ?? proxyNodes.value[0]?.id ?? '']
    epRelayMachineId.value = ''
    epRelayPort.value = ''
    epRelayProxyProtocol.value = true
    epRelayExternal.value = false
    epRelayTrustedIps.value = ''
    epAdvancedOpen.value = false
    epHostOverride.value = ''
    epPortOverride.value = ''
    epSniOverride.value = ''
    epFingerprint.value = ''
    epSkipCert.value = false
    epRate.value = 1
    epSort.value = endpoints.value.length + 1
    epEnabled.value = true
    epOverridesJson.value = '{}'
    epRemark.value = ''
    epPlanIds.value = []
    epModalOpen.value = true
}

function openEditEndpoint(ep: SubEndpointView) {
    editingEp.value = ep
    epName.value = ep.name
    epMode.value = ep.mode === 'chain' || ep.mode === 'forward' ? ep.mode : 'direct'
    epDirectNodeId.value = ep.chain_node_ids[0] ?? ep.node_id ?? ''
    epChainNodeIds.value =
        ep.chain_node_ids.length >= 2
            ? [...ep.chain_node_ids]
            : [ep.chain_node_ids[0] ?? '', proxyNodes.value[1]?.id ?? '']
    epRelayMachineId.value = ep.relay?.machine_id ?? ''
    epRelayPort.value = ep.relay?.port ?? ''
    epRelayProxyProtocol.value = ep.relay_proxy_protocol
    epRelayExternal.value = ep.mode === 'forward' && ep.relay_external
    epRelayTrustedIps.value = (ep.relay_trusted_ips ?? []).join(', ')
    epHostOverride.value = ep.host_override ?? ''
    epPortOverride.value = ep.port_override ?? ''
    epSniOverride.value = ep.sni_override ?? ''
    epFingerprint.value = ep.fingerprint ?? ''
    epSkipCert.value = ep.skip_cert_verify
    epRate.value = ep.rate_multiplier
    epSort.value = ep.sort_order
    epEnabled.value = ep.enabled
    epOverridesJson.value =
        Object.keys(ep.client_overrides ?? {}).length > 0 ? JSON.stringify(ep.client_overrides, null, 2) : '{}'
    epRemark.value = ep.remark
    epPlanIds.value = (plansByEndpoint.value.get(ep.id) ?? []).map((p) => p.id)
    epAdvancedOpen.value = ep.skip_cert_verify || Object.keys(ep.client_overrides ?? {}).length > 0
    epModalOpen.value = true
}

function addChainHop() {
    if (epChainNodeIds.value.length >= 5) return
    epChainNodeIds.value.push('')
}

function removeChainHop(idx: number) {
    if (epChainNodeIds.value.length <= 2) return
    epChainNodeIds.value.splice(idx, 1)
}

function moveChainHop(idx: number, delta: number) {
    const next = idx + delta
    if (next < 0 || next >= epChainNodeIds.value.length) return
    const list = [...epChainNodeIds.value]
    const [item] = list.splice(idx, 1)
    list.splice(next, 0, item)
    epChainNodeIds.value = list
}

async function saveEndpoint() {
    if (!epName.value.trim()) {
        pushToast('warning', '请输入线路名称')
        return
    }
    let overrides: Record<string, unknown> = {}
    if (epOverridesJson.value.trim()) {
        try {
            const parsed = JSON.parse(epOverridesJson.value)
            if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
                throw new Error('必须是 JSON 对象')
            }
            overrides = parsed as Record<string, unknown>
        } catch (err) {
            pushToast('error', `客户端覆写 JSON 无效: ${err instanceof Error ? err.message : String(err)}`)
            return
        }
    }

    const rawPort = String(epPortOverride.value ?? '').trim()
    const portVal = rawPort ? Number(rawPort) : null
    if (portVal !== null && (!Number.isInteger(portVal) || portVal < 1 || portVal > 65535)) {
        pushToast('error', '覆写端口必须为 1~65535')
        return
    }

    const chainIds =
        epMode.value === 'chain'
            ? epChainNodeIds.value.map(Number).filter((n) => Number.isInteger(n) && n > 0)
            : epDirectNodeId.value
              ? [Number(epDirectNodeId.value)]
              : []

    if (epMode.value === 'direct' && chainIds.length !== 1) {
        pushToast('warning', '直连线路请选择 1 个物理节点')
        return
    }
    let relayPort: number | null = null
    if (epMode.value === 'forward') {
        if (chainIds.length !== 1) {
            pushToast('warning', '中转线路请选择 1 个落地节点')
            return
        }
        if (epRelayExternal.value) {
            if (!epHostOverride.value.trim() || portVal === null) {
                pushToast('warning', '外部转发请填写入口地址和端口')
                return
            }
        } else if (!epRelayMachineId.value) {
            pushToast('warning', '中转线路请选择入口机器')
            return
        }
        const raw = String(epRelayPort.value ?? '').trim()
        relayPort = raw ? Number(raw) : null
        if (relayPort !== null && (!Number.isInteger(relayPort) || relayPort < 1 || relayPort > 65535)) {
            pushToast('error', '入口端口必须为 1~65535')
            return
        }
    }
    if (epMode.value === 'chain' && chainIds.length < 2) {
        pushToast('warning', '链式 Relay 线路至少需要选择 2 个不同的物理节点')
        return
    }

    const payload = {
        name: epName.value.trim(),
        mode: epMode.value,
        node_id: epMode.value === 'chain' ? null : chainIds[0],
        chain_node_ids: chainIds,
        relay_machine_id: epMode.value === 'forward' && !epRelayExternal.value ? epRelayMachineId.value : null,
        relay_external: epMode.value === 'forward' && epRelayExternal.value,
        relay_trusted_ips: epRelayTrustedIps.value
            .split(/[\s,，]+/)
            .map((v) => v.trim())
            .filter(Boolean),
        relay_port: relayPort,
        relay_proxy_protocol: epRelayProxyProtocol.value,
        host_override: epHostOverride.value.trim() || null,
        port_override: portVal,
        sni_override: epSniOverride.value.trim() || null,
        fingerprint: epFingerprint.value.trim() || null,
        skip_cert_verify: epSkipCert.value,
        rate_multiplier: Number(epRate.value) || 1,
        sort_order: Number(epSort.value) || 0,
        enabled: epEnabled.value,
        client_overrides: overrides,
        remark: epRemark.value.trim(),
        ...(canPickPlans.value ? { plan_ids: epPlanIds.value } : {}),
    }

    savingEp.value = true
    try {
        if (editingEp.value) {
            await subscriptionApi.updateEndpoint(editingEp.value.id, payload)
            pushToast('success', `已更新线路「${payload.name}」并同步在线节点`)
        } else {
            await subscriptionApi.createEndpoint(payload)
            pushToast('success', `已创建线路「${payload.name}」`)
        }
        epModalOpen.value = false
        await refreshAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        savingEp.value = false
    }
}

async function removeEndpoint(ep: SubEndpointView) {
    if (!window.confirm(`确定删除线路「${ep.name}」？`)) return
    try {
        await subscriptionApi.deleteEndpoint(ep.id)
        pushToast('info', `已删除线路「${ep.name}」`)
        await refreshAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    }
}

// ---- Plan Editor ----
const planModalOpen = ref(false)
const editingPlan = ref<SubPlanView | null>(null)
const savingPlan = ref(false)
const planSlug = ref('')
const planName = ref('')
const planDesc = ref('')
const planPriceYuan = ref<string | number>(0)
const planCurrency = ref('CNY')
const planDays = ref<string | number>(30)
const planTrafficGb = ref<string | number>('')
const planSpeedMbps = ref<string | number>('')
const planDeviceLimit = ref<string | number>('')
const planEndpointIds = ref<number[]>([])
const planVisible = ref(true)
const planEnabled = ref(true)
const planSort = ref<string | number>(0)

function openCreatePlan() {
    editingPlan.value = null
    planSlug.value = ''
    planName.value = ''
    planDesc.value = ''
    planPriceYuan.value = 0
    planCurrency.value = 'CNY'
    planDays.value = 30
    planTrafficGb.value = 100
    planSpeedMbps.value = ''
    planDeviceLimit.value = 3
    planEndpointIds.value = endpoints.value.filter((e) => e.enabled).map((e) => e.id)
    planVisible.value = true
    planEnabled.value = true
    planSort.value = plans.value.length + 1
    planModalOpen.value = true
}

function openEditPlan(p: SubPlanView) {
    editingPlan.value = p
    planSlug.value = p.slug
    planName.value = p.name
    planDesc.value = p.description
    planPriceYuan.value = Number((p.price_cents / 100).toFixed(2))
    planCurrency.value = p.currency
    planDays.value = p.duration_days
    planTrafficGb.value = p.traffic_limit_bytes ? Number((p.traffic_limit_bytes / GIB).toFixed(4)) : ''
    planSpeedMbps.value = p.speed_limit_bps ? Number(((p.speed_limit_bps * 8) / 1_000_000).toFixed(2)) : ''
    planDeviceLimit.value = p.device_limit ?? ''
    const existingEndpointIds = new Set(endpoints.value.map((e) => e.id))
    planEndpointIds.value = p.endpoint_ids.filter((id) => existingEndpointIds.has(id))
    planVisible.value = p.visible
    planEnabled.value = p.enabled
    planSort.value = p.sort_order
    planModalOpen.value = true
}

function togglePlanEndpoint(id: number) {
    if (planEndpointIds.value.includes(id)) {
        planEndpointIds.value = planEndpointIds.value.filter((x) => x !== id)
    } else {
        planEndpointIds.value = [...planEndpointIds.value, id]
    }
}

/** 还没有任何线路以它为出口的节点：不发布成线路就进不了套餐 */
const unpublishedNodes = computed(() => {
    const exits = new Set(endpoints.value.map((e) => e.chain_node_ids.at(-1) ?? e.node_id))
    return proxyNodes.value.filter((n) => n.enabled && !exits.has(n.id))
})
const publishingNodeId = ref<number | null>(null)

async function publishNodeToPlan(node: NodeView) {
    publishingNodeId.value = node.id
    try {
        const ep = await subscriptionApi.createEndpoint({
            name: node.name,
            mode: 'direct',
            node_id: node.id,
            chain_node_ids: [node.id],
            host_override: null,
            port_override: null,
            sni_override: null,
            fingerprint: null,
            skip_cert_verify: false,
            rate_multiplier: 1,
            sort_order: endpoints.value.length + 1,
            enabled: true,
            client_overrides: {},
            remark: '',
        })
        endpoints.value = [...endpoints.value, ep]
        planEndpointIds.value = [...planEndpointIds.value, ep.id]
        pushToast('success', `已新增线路「${ep.name}」，保存套餐后生效`)
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        publishingNodeId.value = null
    }
}

async function savePlan() {
    const rawTraffic = String(planTrafficGb.value ?? '').trim()
    const trafficBytes = rawTraffic && Number(rawTraffic) > 0 ? Math.round(Number(rawTraffic) * GIB) : null
    const rawSpeed = String(planSpeedMbps.value ?? '').trim()
    const speedBps = rawSpeed && Number(rawSpeed) > 0 ? Math.round((Number(rawSpeed) * 1_000_000) / 8) : null
    const rawDev = String(planDeviceLimit.value ?? '').trim()
    const devLimit = rawDev && Number(rawDev) > 0 ? Math.round(Number(rawDev)) : null

    const payload = {
        slug: planSlug.value.trim(),
        name: planName.value.trim(),
        description: planDesc.value.trim(),
        price_cents: Math.max(0, Math.round((Number(planPriceYuan.value) || 0) * 100)),
        currency: planCurrency.value.trim() || 'CNY',
        duration_days: Math.max(0, Math.round(Number(planDays.value) || 0)),
        traffic_limit_bytes: trafficBytes,
        speed_limit_bps: speedBps,
        device_limit: devLimit,
        endpoint_ids: planEndpointIds.value,
        visible: planVisible.value,
        enabled: planEnabled.value,
        sort_order: Number(planSort.value) || 0,
    }

    savingPlan.value = true
    try {
        if (editingPlan.value) {
            await subscriptionApi.updatePlan(editingPlan.value.id, payload)
            pushToast('success', `已更新套餐「${payload.name}」`)
        } else {
            await subscriptionApi.createPlan(payload)
            pushToast('success', `已创建套餐「${payload.name}」`)
        }
        planModalOpen.value = false
        await refreshAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        savingPlan.value = false
    }
}

async function removePlan(p: SubPlanView) {
    if (!window.confirm(`确定删除套餐「${p.name}」？`)) return
    try {
        await subscriptionApi.deletePlan(p.id)
        pushToast('info', `已删除套餐「${p.name}」`)
        await refreshAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    }
}

// ---- Grant Subscription Modal ----
const grantModalOpen = ref(false)
const savingGrant = ref(false)
const grantUserId = ref<number | ''>('')
const grantPlanId = ref<number | ''>('')
const grantDurationDays = ref<string | number>('')
const grantResetUsage = ref(true)

function openGrantModal() {
    grantUserId.value = allUsers.value[0]?.id ?? ''
    grantPlanId.value = plans.value[0]?.id ?? ''
    grantDurationDays.value = ''
    grantResetUsage.value = true
    grantModalOpen.value = true
}

async function submitGrant() {
    if (!grantUserId.value || !grantPlanId.value) {
        pushToast('warning', '请选择用户与套餐')
        return
    }
    savingGrant.value = true
    try {
        const rawDays = String(grantDurationDays.value ?? '').trim()
        await subscriptionApi.grantSubscription({
            user_id: Number(grantUserId.value),
            plan_id: Number(grantPlanId.value),
            duration_days: rawDays !== '' ? Number(rawDays) : null,
            reset_usage: grantResetUsage.value,
        })
        pushToast('success', '已开通/续期订阅并自动同步至在线节点')
        grantModalOpen.value = false
        await refreshAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        savingGrant.value = false
    }
}

async function resetSubToken(sub: UserSubscriptionView, rotateCreds: boolean) {
    const tip = rotateCreds
        ? `确定重置 ${sub.username} 的订阅链接并更换代理 UUID/密码？（旧客户端配置将立即失效）`
        : `确定仅重置 ${sub.username} 的订阅拉取链接？`
    if (!window.confirm(tip)) return
    try {
        await subscriptionApi.resetUserToken(sub.user_id, rotateCreds)
        pushToast('success', rotateCreds ? '已重置订阅链接与代理凭据并热推至节点' : '已重置订阅链接')
        await refreshAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    }
}

async function toggleSubSuspend(sub: UserSubscriptionView) {
    const nextStatus = sub.status === 'suspended' ? 'active' : 'suspended'
    try {
        await subscriptionApi.updateSubscription(sub.user_id, {
            plan_id: sub.plan_id,
            status: nextStatus,
            traffic_limit_bytes: sub.traffic_limit_bytes,
            speed_limit_bps: sub.speed_limit_bps,
            device_limit: sub.device_limit,
            expires_at: sub.expires_at,
            reset_usage: false,
        })
        pushToast(
            'info',
            nextStatus === 'suspended' ? `已暂停 ${sub.username} 的订阅` : `已恢复 ${sub.username} 的订阅`,
        )
        await refreshAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    }
}

async function removeSubscription(sub: UserSubscriptionView) {
    if (!window.confirm(`确定删除 ${sub.username} 的订阅记录？删除后将立即从节点移除其凭据。`)) return
    try {
        await subscriptionApi.deleteSubscription(sub.user_id)
        pushToast('info', `已移除 ${sub.username} 的订阅`)
        await refreshAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    }
}

// ---- Multi-Client Preview Modal ----
const previewModalOpen = ref(false)
const previewSub = ref<UserSubscriptionView | null>(null)
const previewTarget = ref('mihomo')
const previewMode = ref<'full' | 'provider'>('full')
const previewRaw = ref(true)
const previewLoading = ref(false)
const previewData = ref<SubscriptionPreviewResponse | null>(null)
let previewReqSeq = 0

const previewSupportsProvider = computed(
    () => previewTarget.value === 'mihomo' || previewTarget.value === 'singbox' || previewTarget.value === 'surge',
)

async function openPreview(sub: UserSubscriptionView, target = 'mihomo') {
    previewSub.value = sub
    previewData.value = null
    const targetChanged = previewTarget.value !== target
    previewTarget.value = target
    previewModalOpen.value = true
    // If watch([previewTarget, previewMode, previewRaw]) will already fire, avoid duplicate double-fetch.
    if (!targetChanged) {
        await loadPreview()
    }
}

async function loadPreview() {
    if (!previewSub.value) return
    const seq = ++previewReqSeq
    previewLoading.value = true
    try {
        const useRaw = (previewTarget.value === 'shadowrocket' || previewTarget.value === 'uri') && previewRaw.value
        const mode = previewSupportsProvider.value ? previewMode.value : 'full'
        const res = await subscriptionApi.previewUserSubscription(
            previewSub.value.user_id,
            previewTarget.value,
            useRaw,
            mode,
        )
        if (seq !== previewReqSeq) return
        previewData.value = res
    } catch (err) {
        if (seq !== previewReqSeq) return
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        if (seq === previewReqSeq) previewLoading.value = false
    }
}

watch([previewTarget, previewMode, previewRaw], () => {
    if (previewModalOpen.value) void loadPreview()
})

async function copyText(text: string, label: string) {
    try {
        await navigator.clipboard.writeText(text)
        pushToast('success', `已复制${label}`)
    } catch {
        pushToast('error', '复制失败，请手动选中复制')
    }
}

function buildSubUrl(token: string, target?: string, mode: 'full' | 'provider' = 'full'): string {
    const base = subscriptionUrl(`/sub/${token}`)
    const params = new URLSearchParams()
    if (target) params.set('target', target)
    if (mode === 'provider') params.set('mode', 'provider')
    const qs = params.toString()
    return qs ? `${base}?${qs}` : base
}

// ---- Orders ----
async function confirmOrderPaid(order: SubOrderView) {
    if (
        !window.confirm(
            `确认订单 ${order.order_no} 已收款，并立即为用户 ${order.username} 开通「${order.plan_name}」？`,
        )
    ) {
        return
    }
    try {
        await subscriptionApi.confirmOrder(order.order_no)
        pushToast('success', `订单 ${order.order_no} 已确认收款并激活订阅`)
        await refreshAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    }
}

async function cancelOrderAdmin(order: SubOrderView) {
    if (!window.confirm(`确定取消订单 ${order.order_no}？`)) return
    try {
        await subscriptionApi.cancelOrder(order.order_no)
        pushToast('info', `已取消订单 ${order.order_no}`)
        await refreshAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    }
}

function formatPrice(cents: number, currency: string): string {
    if (cents <= 0) return '免费'
    const symbol = currency === 'CNY' ? '¥' : currency === 'USD' ? '$' : `${currency} `
    return `${symbol}${(cents / 100).toFixed(2)}`
}

function formatExpiry(ts: number | null): string {
    if (!ts) return '永久有效'
    return new Date(ts * 1000).toLocaleDateString('zh-CN')
}

function nodeOptionLabel(n: NodeView): string {
    return `#${n.id} [${n.machine_id}] ${n.name} (${n.protocol.toUpperCase()}:${n.port})${n.enabled ? '' : ' [禁用]'}`
}

/** 能发布成线路的节点：中转线路自动维护的入口转发不算 */
const proxyNodes = computed(() => physicalNodes.value.filter((n) => !n.managed_by))
const physicalNodeOptions = computed(() => proxyNodes.value.map((n) => ({ value: n.id, label: nodeOptionLabel(n) })))
/** 中转的落地：Dokodemo 本身只是转发，不能当落地 */
const landingNodeOptions = computed(() =>
    proxyNodes.value.filter((n) => n.protocol !== 'dokodemo').map((n) => ({ value: n.id, label: nodeOptionLabel(n) })),
)
const landingNode = computed(() => physicalNodes.value.find((n) => n.id === Number(epDirectNodeId.value)) ?? null)
/** 入口机器：除落地所在机器外的所有机器 */
const relayMachineOptions = computed(() => {
    const list =
        machines.value.length > 0
            ? machines.value.map((m) => ({ id: m.machine_id, name: m.name, region: m.region }))
            : [...new Set(physicalNodes.value.map((n) => n.machine_id))].map((id) => ({ id, name: id, region: null }))
    return list
        .filter((m) => m.id !== landingNode.value?.machine_id)
        .map((m) => ({
            value: m.id,
            label: `${m.region ? `[${m.region}] ` : ''}${m.name}${m.name === m.id ? '' : ` (${m.id})`}`,
        }))
})
const UDP_PROTOCOLS = new Set(['hysteria', 'hysteria2', 'tuic', 'masque'])
/** 落地会不会接收中转传来的真实 IP（与后端判断一致：纯 TCP 传输、非 QUIC 协议、非 Vision） */
const landingRelayHint = computed(() => {
    const n = landingNode.value
    if (!n) return null
    const cfg = n.config as Record<string, unknown>
    const transport = (cfg.transport ?? null) as Record<string, unknown> | null
    const kind = String(transport?.type ?? 'tcp').toLowerCase()
    const udp =
        UDP_PROTOCOLS.has(n.protocol) ||
        kind === 'quic' ||
        kind === 'mkcp' ||
        (n.protocol === 'shadowsocks' && cfg.udp === true)
    let realIp: string | null = null
    if (UDP_PROTOCOLS.has(n.protocol) || kind === 'quic' || kind === 'mkcp') {
        realIp = '落地走 UDP/QUIC，无法传递真实 IP'
    } else if (kind !== 'tcp') {
        realIp = `落地使用 ${kind.toUpperCase()} 传输，无法传递真实 IP`
    } else if (
        n.protocol === 'vless' &&
        cfg.reality &&
        !transport?.accept_proxy_protocol &&
        !transport?.detect_proxy_protocol
    ) {
        realIp = '落地是 VLESS Vision，为保留 Vision 不传递真实 IP'
    }
    return { udp, realIp }
})
const grantUserOptions = computed(() =>
    allUsers.value.map((u) => ({ value: u.id, label: `${u.display_name}（${u.username}）` })),
)
const grantPlanOptions = computed(() =>
    plans.value.map((p) => ({
        value: p.id,
        label: `${p.name}（${formatPrice(p.price_cents, p.currency)} / ${p.duration_days ? `${p.duration_days} 天` : '永久'}）`,
    })),
)
</script>

<template>
    <div class="flex min-h-full flex-col">
        <!-- 页头 -->
        <ModuleHeader :title="pageTitle">
            <template #actions>
                <button
                    type="button"
                    class="btn btn-ghost btn-xs h-7 min-h-7 px-2.5 text-[11.5px] font-normal"
                    :disabled="loading"
                    @click="refreshAll">
                    刷新
                </button>
                <button
                    v-if="activeTab === 'endpoints' && can('endpoints:create')"
                    type="button"
                    class="btn btn-primary btn-xs h-7 min-h-7 px-3 text-[11.5px]"
                    @click="openCreateEndpoint">
                    + 新增线路
                </button>
                <button
                    v-if="activeTab === 'plans' && can('plans:create')"
                    type="button"
                    class="btn btn-primary btn-xs h-7 min-h-7 px-3 text-[11.5px]"
                    @click="openCreatePlan">
                    + 新增套餐
                </button>
                <button
                    v-if="activeTab === 'coupons' && can('coupons:create')"
                    type="button"
                    class="btn btn-primary btn-xs h-7 min-h-7 px-3 text-[11.5px]"
                    @click="couponsPanel?.openCreate()">
                    + 新增优惠码
                </button>
                <button
                    v-if="activeTab === 'orders' && orderView === 'subscriptions' && can('orders:create')"
                    type="button"
                    class="btn btn-primary btn-xs h-7 min-h-7 px-3 text-[11.5px]"
                    @click="openGrantModal">
                    + 发放 / 续期订阅
                </button>
            </template>
        </ModuleHeader>

        <main class="page-shell flex flex-1 flex-col gap-5 pt-4 pb-5">
            <!-- TAB 1: 线路 / 链式 Relay -->
            <section v-if="activeTab === 'endpoints'" class="panel overflow-hidden">
                <div v-if="endpoints.length === 0" class="py-12 text-center text-[12px] text-base-content/55">
                    暂无线路。点击右上角「新增线路」，即可将物理节点编排为直连或「好线路 → 烂线路」链式 Relay 线路。
                </div>

                <div v-else class="overflow-x-auto">
                    <table class="table table-sm w-full text-[13px]">
                        <thead>
                            <tr class="border-b border-base-300/60 text-[12px] text-base-content/60">
                                <th>线路名称</th>
                                <th>模式 / 转发链路</th>
                                <th>客户端覆写</th>
                                <th>倍率</th>
                                <th>状态</th>
                                <th v-if="can('plans:read')">套餐</th>
                                <th class="text-right">操作</th>
                            </tr>
                        </thead>
                        <tbody>
                            <tr v-for="ep in endpoints" :key="ep.id" class="border-b border-base-300/40">
                                <td>
                                    <div class="font-medium">{{ ep.name }}</div>
                                    <div v-if="ep.remark" class="sub text-[12px]">{{ ep.remark }}</div>
                                </td>
                                <td>
                                    <div class="flex flex-wrap items-center gap-1">
                                        <span
                                            class="rounded px-1.5 py-0.5 text-[11px]"
                                            :class="
                                                ep.mode === 'chain'
                                                    ? 'bg-primary/10 text-primary'
                                                    : ep.mode === 'forward'
                                                      ? 'bg-warning/10 text-warning'
                                                      : 'bg-info/10 text-info'
                                            ">
                                            {{
                                                ep.mode === 'chain'
                                                    ? `${ep.hops.length} 跳 Relay`
                                                    : ep.mode === 'forward'
                                                      ? '中转'
                                                      : '直连'
                                            }}
                                        </span>
                                        <template v-if="ep.mode === 'forward'">
                                            <span
                                                v-if="ep.relay"
                                                class="inline-flex items-center gap-1 rounded bg-base-200/70 px-1.5 py-0.5 text-[12px]"
                                                :title="
                                                    ep.relay.runtime_error ??
                                                    `${ep.relay.udp ? 'TCP+UDP' : 'TCP'}:${ep.relay.port} → ${ep.relay.target}`
                                                ">
                                                <span
                                                    class="dot h-1.5 w-1.5"
                                                    :class="
                                                        ep.relay.online && ep.relay.runtime_status !== 'error'
                                                            ? 'dot-live'
                                                            : 'dot-error'
                                                    " />
                                                <span>{{ ep.relay.machine_name }}</span>
                                                <span
                                                    v-if="ep.relay.proxy_protocol"
                                                    class="text-[11px] text-success"
                                                    title="落地可看到客户端真实 IP">
                                                    真实IP
                                                </span>
                                            </span>
                                            <span
                                                v-else-if="ep.relay_external"
                                                class="inline-flex items-center gap-1 rounded bg-base-200/70 px-1.5 py-0.5 text-[12px]"
                                                title="外部转发（面板不管理）">
                                                <span>外部</span>
                                                <span class="num text-[11px] text-base-content/60">
                                                    {{ ep.host_override }}:{{ ep.port_override }}
                                                </span>
                                                <span v-if="ep.relay_proxy_protocol" class="text-[11px] text-success">
                                                    真实IP
                                                </span>
                                            </span>
                                            <span
                                                v-else
                                                class="rounded bg-error/10 px-1.5 py-0.5 text-[12px] text-error">
                                                入口转发丢失，请重新保存
                                            </span>
                                            <span class="text-base-content/40">⇢</span>
                                        </template>
                                        <template v-for="(hop, idx) in ep.hops" :key="hop.node_id">
                                            <span v-if="idx > 0" class="text-base-content/40">→</span>
                                            <span
                                                class="inline-flex items-center gap-1 rounded bg-base-200/70 px-1.5 py-0.5 text-[12px]"
                                                :title="`${hop.protocol.toUpperCase()}:${hop.port}`">
                                                <span
                                                    class="dot h-1.5 w-1.5"
                                                    :class="hop.online ? 'dot-live' : 'dot-error'" />
                                                <span>{{ hop.machine_name }}</span>
                                            </span>
                                        </template>
                                    </div>
                                </td>
                                <td class="num text-[12px] text-base-content/70">
                                    <div v-if="ep.host_override">Host: {{ ep.host_override }}</div>
                                    <div v-if="ep.port_override">Port: {{ ep.port_override }}</div>
                                    <div v-if="ep.sni_override">SNI: {{ ep.sni_override }}</div>
                                    <div v-if="Object.keys(ep.client_overrides ?? {}).length > 0" class="text-primary">
                                        + 自定义 JSON ({{ Object.keys(ep.client_overrides).join(', ') }})
                                    </div>
                                    <span
                                        v-if="
                                            !ep.host_override &&
                                            !ep.port_override &&
                                            !ep.sni_override &&
                                            Object.keys(ep.client_overrides ?? {}).length === 0
                                        "
                                        class="text-base-content/45">
                                        默认
                                    </span>
                                </td>
                                <td class="num">{{ ep.rate_multiplier }}x</td>
                                <td>
                                    <span
                                        class="chip text-[11px]"
                                        :class="ep.enabled ? 'text-success' : 'text-base-content/45'">
                                        {{ ep.enabled ? '启用' : '停用' }}
                                    </span>
                                </td>
                                <td v-if="can('plans:read')">
                                    <div v-if="plansByEndpoint.get(ep.id)?.length" class="flex flex-wrap gap-1">
                                        <span
                                            v-for="p in plansByEndpoint.get(ep.id)"
                                            :key="p.id"
                                            class="rounded bg-base-200/80 px-1.5 py-0.5 text-[12px]"
                                            :class="!p.enabled && 'text-base-content/45 line-through'">
                                            {{ p.name }}
                                        </span>
                                    </div>
                                    <span v-else class="text-base-content/40">—</span>
                                </td>
                                <td class="text-right">
                                    <RowActions
                                        :items="[
                                            {
                                                label: '编辑',
                                                hidden: !can('endpoints:update'),
                                                onSelect: () => openEditEndpoint(ep),
                                            },
                                            {
                                                label: '删除',
                                                danger: true,
                                                hidden: !can('endpoints:delete'),
                                                onSelect: () => removeEndpoint(ep),
                                            },
                                        ]" />
                                </td>
                            </tr>
                        </tbody>
                    </table>
                </div>
            </section>

            <!-- TAB 2: 订阅套餐 -->
            <section v-else-if="activeTab === 'plans'" class="grid grid-cols-1 gap-4 md:grid-cols-2 lg:grid-cols-3">
                <div
                    v-if="plans.length === 0"
                    class="panel col-span-full py-12 text-center text-[12px] text-base-content/55">
                    暂无订阅套餐。请先创建线路，再添加套餐并勾选包含的线路。
                </div>
                <div v-for="p in plans" :key="p.id" class="panel flex flex-col gap-3 p-5">
                    <div class="flex items-start justify-between gap-2">
                        <div>
                            <div class="flex items-center gap-2">
                                <h3 class="text-[14px] font-semibold">{{ p.name }}</h3>
                                <span class="chip text-[10px]">{{ p.slug }}</span>
                            </div>
                            <p class="sub mt-1">{{ p.description || '无描述' }}</p>
                        </div>
                        <div class="text-right">
                            <div class="readout text-[18px] font-semibold text-primary">
                                {{ formatPrice(p.price_cents, p.currency) }}
                            </div>
                            <div class="sub num">{{ p.duration_days === 0 ? '永久' : `${p.duration_days} 天` }}</div>
                        </div>
                    </div>

                    <div class="grid grid-cols-3 gap-2 rounded-lg bg-base-200/50 p-2.5 text-[11px]">
                        <div>
                            <div class="text-base-content/55">流量上限</div>
                            <div class="num font-medium">
                                {{ p.traffic_limit_bytes ? formatBytes(p.traffic_limit_bytes) : '不限' }}
                            </div>
                        </div>
                        <div>
                            <div class="text-base-content/55">包含线路</div>
                            <div class="num font-medium" :class="p.endpoint_count === 0 && 'text-error'">
                                {{ p.endpoint_count }} 条
                            </div>
                        </div>
                        <div>
                            <div class="text-base-content/55">设备上限</div>
                            <div class="num font-medium">{{ p.device_limit ?? '不限' }}</div>
                        </div>
                    </div>

                    <div
                        v-if="p.endpoint_count === 0"
                        class="flex items-center justify-between gap-3 rounded-lg bg-error/10 px-3 py-2 text-[12px] text-error">
                        没有包含线路，用户的订阅是空的
                        <button
                            v-if="can('plans:update')"
                            type="button"
                            class="shrink-0 font-medium hover:underline"
                            @click="openEditPlan(p)">
                            添加线路
                        </button>
                    </div>

                    <div class="mt-auto flex items-center justify-between pt-2">
                        <div class="flex gap-1.5">
                            <span class="chip text-[10px]" :class="p.enabled ? 'text-success' : 'text-error'">
                                {{ p.enabled ? '启用' : '停用' }}
                            </span>
                            <span class="chip text-[10px]" :class="p.visible ? 'text-info' : 'text-base-content/50'">
                                {{ p.visible ? '前台可见' : '隐藏' }}
                            </span>
                        </div>
                        <RowActions
                            :items="[
                                { label: '编辑', hidden: !can('plans:update'), onSelect: () => openEditPlan(p) },
                                {
                                    label: '删除',
                                    danger: true,
                                    hidden: !can('plans:delete'),
                                    onSelect: () => removePlan(p),
                                },
                            ]" />
                    </div>
                </div>
            </section>

            <!-- TAB 3: 用户订阅 -->
            <CouponsPanel v-else-if="activeTab === 'coupons'" ref="couponsPanel" :plans="plans" />

            <!-- 订单管理：订单流水 / 用户订阅 两个视图 -->
            <div v-if="activeTab === 'orders'" class="glass-soft inline-flex w-fit gap-1 rounded-lg p-1">
                <button
                    v-for="v in [
                        { id: 'orders', label: '订单', n: orders.length },
                        { id: 'subscriptions', label: '用户订阅', n: userSubs.length },
                    ] as const"
                    :key="v.id"
                    type="button"
                    class="flex items-center gap-1.5 rounded-md px-3.5 py-1.5 text-[13px] transition-colors"
                    :class="
                        orderView === v.id
                            ? 'bg-base-100 font-medium text-base-content shadow-sm'
                            : 'text-base-content/60 hover:text-base-content'
                    "
                    :aria-pressed="orderView === v.id"
                    @click="setOrderView(v.id)">
                    {{ v.label }}
                    <span class="num text-[11px] text-base-content/45">{{ v.n }}</span>
                </button>
            </div>

            <section v-if="activeTab === 'orders' && orderView === 'subscriptions'" class="panel overflow-hidden">
                <div v-if="userSubs.length === 0" class="py-12 text-center text-[12px] text-base-content/55">
                    暂无用户订阅记录。
                </div>

                <div v-else class="overflow-x-auto">
                    <table class="table table-sm w-full text-[13px]">
                        <thead>
                            <tr class="border-b border-base-300/60 text-[12px] text-base-content/60">
                                <th>用户</th>
                                <th>当前套餐</th>
                                <th>流量用量</th>
                                <th>到期时间</th>
                                <th>状态</th>
                                <th class="text-right">操作</th>
                            </tr>
                        </thead>
                        <tbody>
                            <tr v-for="s in userSubs" :key="s.id" class="border-b border-base-300/40">
                                <td>
                                    <div class="font-medium">{{ s.display_name || s.username }}</div>
                                    <div class="sub num text-[12px]">{{ s.username }} · #{{ s.user_id }}</div>
                                </td>
                                <td>
                                    <div>{{ s.plan_name ?? '未绑定套餐' }}</div>
                                    <div class="sub num text-[10.5px]">{{ s.endpoint_count }} 条线路</div>
                                </td>
                                <td class="num text-[11.5px]">
                                    {{ formatBytes(s.used_up + s.used_down) }} /
                                    {{ s.traffic_limit_bytes ? formatBytes(s.traffic_limit_bytes) : '不限' }}
                                </td>
                                <td class="num text-[11.5px]">{{ formatExpiry(s.expires_at) }}</td>
                                <td>
                                    <span
                                        class="chip text-[11px]"
                                        :class="s.effective_active ? 'text-success' : 'text-error'">
                                        {{ s.effective_active ? '生效中' : s.status }}
                                    </span>
                                </td>
                                <td class="text-right">
                                    <RowActions
                                        :items="[
                                            { label: '预览配置', onSelect: () => openPreview(s, 'mihomo') },
                                            {
                                                label: '复制链接',
                                                onSelect: () => copyText(buildSubUrl(s.sub_token), '订阅链接'),
                                            },
                                            {
                                                label: '重置密钥',
                                                hidden: !can('orders:update'),
                                                onSelect: () => resetSubToken(s, true),
                                            },
                                            {
                                                label: s.status === 'suspended' ? '恢复' : '暂停',
                                                hidden: !can('orders:update'),
                                                onSelect: () => toggleSubSuspend(s),
                                            },
                                            {
                                                label: '删除',
                                                danger: true,
                                                hidden: !can('orders:delete'),
                                                onSelect: () => removeSubscription(s),
                                            },
                                        ]" />
                                </td>
                            </tr>
                        </tbody>
                    </table>
                </div>
            </section>

            <section v-else-if="activeTab === 'orders'" class="panel overflow-hidden">
                <div v-if="orders.length === 0" class="py-12 text-center text-[12px] text-base-content/55">
                    暂无订单记录。
                </div>

                <div v-else class="overflow-x-auto">
                    <table class="table table-sm w-full text-[13px]">
                        <thead>
                            <tr class="border-b border-base-300/60 text-[12px] text-base-content/60">
                                <th>订单号</th>
                                <th>用户 / 套餐</th>
                                <th>金额</th>
                                <th>渠道</th>
                                <th>状态</th>
                                <th>时间</th>
                                <th class="text-right">操作</th>
                            </tr>
                        </thead>
                        <tbody>
                            <tr v-for="o in orders" :key="o.id" class="border-b border-base-300/40">
                                <td class="num font-medium">{{ o.order_no }}</td>
                                <td>
                                    <div>{{ o.username }}</div>
                                    <div class="sub text-[12px]">{{ o.plan_name }}</div>
                                </td>
                                <td>
                                    <div class="num font-medium">{{ formatPrice(o.amount_cents, o.currency) }}</div>
                                    <div v-if="o.discount_cents > 0" class="sub num text-[10.5px]">
                                        {{ o.coupon_code }} −{{ formatPrice(o.discount_cents, o.currency) }}
                                    </div>
                                </td>
                                <td class="num text-[12px]">{{ o.payment_provider }}</td>
                                <td>
                                    <span
                                        class="chip text-[11px]"
                                        :class="
                                            o.status === 'paid'
                                                ? 'text-success'
                                                : o.status === 'pending'
                                                  ? 'text-warning'
                                                  : 'text-base-content/50'
                                        ">
                                        {{ o.status }}
                                    </span>
                                </td>
                                <td class="sub num text-[12px]">{{ formatTimeAgo(o.created_at) }}</td>
                                <td class="text-right">
                                    <RowActions
                                        :items="[
                                            {
                                                label: '确认收款并开通',
                                                hidden: o.status !== 'pending' || !can('orders:update'),
                                                onSelect: () => confirmOrderPaid(o),
                                            },
                                            {
                                                label: '取消订单',
                                                danger: true,
                                                hidden: o.status !== 'pending' || !can('orders:update'),
                                                onSelect: () => cancelOrderAdmin(o),
                                            },
                                        ]" />
                                </td>
                            </tr>
                        </tbody>
                    </table>
                </div>
            </section>
        </main>

        <!-- Modal: 编辑/创建线路 -->
        <ModalShell
            :open="epModalOpen"
            :title="editingEp ? `编辑线路 #${editingEp.id}` : '新增线路'"
            width="max-w-2xl"
            @close="epModalOpen = false">
            <div class="flex flex-col gap-3">
                <!-- 线路 -->
                <EditorSection id="route" title="线路">
                    <template #aside>
                        <label class="flex cursor-pointer items-center gap-2 text-[12px] text-base-content/75">
                            <Switch v-model="epEnabled" size="xs" />
                            {{ epEnabled ? '启用' : '停用' }}
                        </label>
                    </template>
                    <div class="flex flex-col gap-3.5">
                        <div class="grid grid-cols-1 gap-3.5 sm:grid-cols-[1fr_auto]">
                            <FormField label="名称" required>
                                <input
                                    v-model="epName"
                                    type="text"
                                    class="input input-sm w-full"
                                    placeholder="如 香港 IPLC → 日本落地" />
                            </FormField>
                            <FormField label="模式">
                                <div class="flex h-8 gap-0.5 rounded-lg bg-base-200 p-0.5">
                                    <button
                                        v-for="m in EP_MODES"
                                        :key="m.value"
                                        type="button"
                                        class="min-w-16 flex-1 rounded-md px-3 text-[12.5px] transition-colors"
                                        :class="
                                            epMode === m.value
                                                ? 'bg-base-100 font-medium text-base-content shadow-sm'
                                                : 'text-base-content/60 hover:text-base-content'
                                        "
                                        @click="epMode = m.value">
                                        {{ m.label }}
                                    </button>
                                </div>
                            </FormField>
                        </div>

                        <!-- 直连 -->
                        <FormField v-if="epMode === 'direct'" label="节点" required>
                            <Select
                                v-model="epDirectNodeId"
                                :options="physicalNodeOptions"
                                placeholder="选择节点"
                                class="num w-full" />
                        </FormField>

                        <!-- 链式 -->
                        <FormField v-else-if="epMode === 'chain'" label="转发顺序" required>
                            <template #aside>
                                <button
                                    type="button"
                                    class="text-[11.5px] text-primary disabled:opacity-40"
                                    :disabled="epChainNodeIds.length >= 5"
                                    @click="addChainHop">
                                    + 加一跳
                                </button>
                            </template>
                            <ol class="flex flex-col gap-2">
                                <li v-for="(_, idx) in epChainNodeIds" :key="idx" class="flex items-center gap-2">
                                    <span
                                        class="num flex h-6 w-6 shrink-0 items-center justify-center rounded-full text-[11px] font-medium"
                                        :class="
                                            idx + 1 === epChainNodeIds.length
                                                ? 'bg-primary/15 text-primary'
                                                : 'bg-base-200 text-base-content/70'
                                        "
                                        :title="
                                            idx === 0 ? '入口' : idx + 1 === epChainNodeIds.length ? '落地' : '中转'
                                        ">
                                        {{ idx + 1 }}
                                    </span>
                                    <Select
                                        v-model="epChainNodeIds[idx]"
                                        :options="physicalNodeOptions"
                                        placeholder="选择节点"
                                        class="num min-w-0 flex-1" />
                                    <div class="flex shrink-0 items-center">
                                        <button
                                            type="button"
                                            class="act px-1.5"
                                            title="上移"
                                            :disabled="idx === 0"
                                            @click="moveChainHop(idx, -1)">
                                            ↑
                                        </button>
                                        <button
                                            type="button"
                                            class="act px-1.5"
                                            title="下移"
                                            :disabled="idx + 1 === epChainNodeIds.length"
                                            @click="moveChainHop(idx, 1)">
                                            ↓
                                        </button>
                                        <button
                                            type="button"
                                            class="act px-1.5 text-error"
                                            title="移除"
                                            :disabled="epChainNodeIds.length <= 2"
                                            @click="removeChainHop(idx)">
                                            ✕
                                        </button>
                                    </div>
                                </li>
                            </ol>
                        </FormField>

                        <!-- 中转 -->
                        <template v-else>
                            <FormField label="落地节点" required>
                                <Select
                                    v-model="epDirectNodeId"
                                    :options="landingNodeOptions"
                                    placeholder="选择落地节点"
                                    class="num w-full" />
                            </FormField>
                            <div class="rounded-lg border border-base-300/70 bg-base-200/40 p-3">
                                <div class="mb-3 flex items-center justify-between gap-3">
                                    <span class="text-[12px] font-medium text-base-content/75">入口</span>
                                    <div class="flex gap-0.5 rounded-md bg-base-300/50 p-0.5 text-[12px]">
                                        <button
                                            v-for="opt in RELAY_KINDS"
                                            :key="String(opt.value)"
                                            type="button"
                                            class="rounded px-2.5 py-0.5 transition-colors"
                                            :class="
                                                epRelayExternal === opt.value
                                                    ? 'bg-base-100 font-medium shadow-sm'
                                                    : 'text-base-content/60 hover:text-base-content'
                                            "
                                            @click="epRelayExternal = opt.value">
                                            {{ opt.label }}
                                        </button>
                                    </div>
                                </div>
                                <div v-if="!epRelayExternal" class="grid grid-cols-1 gap-3 sm:grid-cols-[1fr_10rem]">
                                    <FormField label="入口机器" required>
                                        <Select
                                            v-model="epRelayMachineId"
                                            :options="relayMachineOptions"
                                            placeholder="选择入口机器"
                                            class="w-full" />
                                    </FormField>
                                    <FormField label="入口端口">
                                        <input
                                            v-model="epRelayPort"
                                            type="number"
                                            min="1"
                                            max="65535"
                                            class="input input-sm num w-full"
                                            placeholder="自动分配" />
                                    </FormField>
                                </div>
                                <div v-else class="grid grid-cols-1 gap-3 sm:grid-cols-[1fr_10rem]">
                                    <FormField label="入口地址" required>
                                        <input
                                            v-model="epHostOverride"
                                            type="text"
                                            class="input input-sm num w-full"
                                            placeholder="转发服务给的域名或 IP" />
                                    </FormField>
                                    <FormField label="入口端口" required>
                                        <input
                                            v-model="epPortOverride"
                                            type="number"
                                            min="1"
                                            max="65535"
                                            class="input input-sm num w-full"
                                            placeholder="如 31000" />
                                    </FormField>
                                </div>
                                <div
                                    class="mt-3 flex flex-wrap items-center gap-x-3 gap-y-2 border-t border-base-300/60 pt-3">
                                    <label class="flex cursor-pointer items-center gap-2 text-[12px]">
                                        <Switch v-model="epRelayProxyProtocol" size="xs" />
                                        传递客户端真实 IP
                                    </label>
                                    <template v-if="landingRelayHint">
                                        <span
                                            v-if="!epRelayExternal"
                                            class="rounded bg-base-300/60 px-1.5 py-0.5 text-[11px] text-base-content/70">
                                            {{ landingRelayHint.udp ? 'TCP + UDP' : 'TCP' }}
                                        </span>
                                        <span
                                            v-if="epRelayProxyProtocol && landingRelayHint.realIp"
                                            class="rounded bg-warning/15 px-1.5 py-0.5 text-[11px] text-warning">
                                            {{ landingRelayHint.realIp }}
                                        </span>
                                    </template>
                                    <span
                                        v-if="!epRelayExternal && editingEp?.relay"
                                        class="num ml-auto text-[11px] text-base-content/50">
                                        {{ editingEp.relay.machine_name }}:{{ editingEp.relay.port }} →
                                        {{ editingEp.relay.target }}
                                    </span>
                                </div>
                                <FormField
                                    v-if="epRelayExternal && epRelayProxyProtocol"
                                    class="mt-3"
                                    label="转发出口 IP"
                                    required
                                    hint="转发服务连到落地时用的 IP 或网段，需要它发送 PROXY protocol；多个用逗号分隔">
                                    <input
                                        v-model="epRelayTrustedIps"
                                        type="text"
                                        class="input input-sm num w-full"
                                        placeholder="如 198.51.100.7, 203.0.113.0/24" />
                                </FormField>
                            </div>
                        </template>

                        <FormField v-if="canPickPlans && plans.length" label="加入套餐">
                            <div class="flex flex-wrap gap-1.5">
                                <button
                                    v-for="p in plans"
                                    :key="p.id"
                                    type="button"
                                    class="inline-flex h-7 items-center gap-1.5 rounded-md border px-2.5 text-[12.5px] transition-colors"
                                    :class="
                                        epPlanIds.includes(p.id)
                                            ? 'border-primary/50 bg-primary/10 text-primary'
                                            : 'border-base-300 text-base-content/70 hover:border-base-content/30'
                                    "
                                    @click="toggleEpPlan(p.id)">
                                    <svg
                                        v-if="epPlanIds.includes(p.id)"
                                        viewBox="0 0 16 16"
                                        class="h-3 w-3"
                                        fill="none"
                                        stroke="currentColor"
                                        stroke-width="2.4"
                                        stroke-linecap="round"
                                        stroke-linejoin="round"
                                        aria-hidden="true">
                                        <path d="m4 8.4 2.6 2.6L12 5.4" />
                                    </svg>
                                    {{ p.name }}
                                    <span v-if="!p.enabled" class="text-[11px] text-base-content/45">停用</span>
                                </button>
                            </div>
                        </FormField>

                        <FormField label="备注">
                            <input v-model="epRemark" type="text" class="input input-sm w-full" placeholder="可选" />
                        </FormField>
                    </div>
                </EditorSection>

                <!-- 客户端参数 -->
                <EditorSection id="client" title="客户端参数">
                    <div class="grid grid-cols-2 gap-3.5 sm:grid-cols-4">
                        <template v-if="!(epMode === 'forward' && epRelayExternal)">
                            <FormField label="入口 Host 覆写" class="col-span-2">
                                <input
                                    v-model="epHostOverride"
                                    type="text"
                                    class="input input-sm num w-full"
                                    placeholder="默认用机器地址" />
                            </FormField>
                            <FormField label="入口端口覆写">
                                <input
                                    v-model="epPortOverride"
                                    type="number"
                                    min="1"
                                    max="65535"
                                    class="input input-sm num w-full"
                                    placeholder="默认" />
                            </FormField>
                        </template>
                        <FormField label="流量倍率">
                            <input
                                v-model="epRate"
                                type="number"
                                step="0.1"
                                min="0.1"
                                class="input input-sm num w-full" />
                        </FormField>
                        <FormField
                            label="SNI 覆写"
                            :class="epMode === 'forward' && epRelayExternal ? '' : 'col-span-2'">
                            <input
                                v-model="epSniOverride"
                                type="text"
                                class="input input-sm num w-full"
                                placeholder="自动" />
                        </FormField>
                        <FormField label="uTLS 指纹">
                            <input
                                v-model="epFingerprint"
                                type="text"
                                class="input input-sm num w-full"
                                placeholder="chrome / safari" />
                        </FormField>
                        <FormField label="排序">
                            <input v-model="epSort" type="number" class="input input-sm num w-full" />
                        </FormField>
                    </div>
                </EditorSection>

                <!-- 高级 -->
                <EditorSection id="advanced" title="高级" :collapsed="!epAdvancedOpen">
                    <template #aside>
                        <button
                            type="button"
                            class="text-[12px] text-base-content/60 hover:text-base-content"
                            @click="epAdvancedOpen = !epAdvancedOpen">
                            {{ epAdvancedOpen ? '收起' : '展开' }}
                        </button>
                    </template>
                    <div class="flex flex-col gap-3.5">
                        <label class="flex w-fit cursor-pointer items-center gap-2 text-[12px]">
                            <input v-model="epSkipCert" type="checkbox" class="checkbox checkbox-xs" />
                            跳过证书校验
                        </label>
                        <FormField label="按客户端覆写 JSON">
                            <textarea
                                v-model="epOverridesJson"
                                rows="4"
                                class="textarea textarea-sm num w-full font-mono text-[11.5px]"
                                placeholder='{"mihomo": {"tfo": true}, "singbox": {"tcp_fast_open": true}}' />
                        </FormField>
                    </div>
                </EditorSection>
            </div>

            <template #footer>
                <button type="button" class="btn btn-ghost btn-sm h-8 min-h-8" @click="epModalOpen = false">
                    取消
                </button>
                <button
                    type="button"
                    class="btn btn-primary btn-sm h-8 min-h-8"
                    :disabled="savingEp"
                    @click="saveEndpoint">
                    <span v-if="savingEp" class="loading loading-spinner loading-xs" />
                    保存线路
                </button>
            </template>
        </ModalShell>

        <!-- Modal: 编辑/创建套餐 -->
        <ModalShell
            :open="planModalOpen"
            :title="editingPlan ? `编辑套餐「${editingPlan.name}」` : '新增订阅套餐'"
            subtitle="配置套餐价格、时长、流量/限速/设备策略及包含的线路"
            width="max-w-2xl"
            @close="planModalOpen = false">
            <div class="flex flex-col gap-3.5">
                <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
                    <div>
                        <label class="field-label">套餐标识 (slug)</label>
                        <input
                            v-model="planSlug"
                            type="text"
                            class="input input-sm num w-full"
                            placeholder="pro-monthly" />
                    </div>
                    <div>
                        <label class="field-label">套餐名称</label>
                        <input v-model="planName" type="text" class="input input-sm w-full" placeholder="Pro 月付" />
                    </div>
                </div>

                <div>
                    <label class="field-label">套餐简介</label>
                    <input
                        v-model="planDesc"
                        type="text"
                        class="input input-sm w-full"
                        placeholder="高速中转 + 落地线路" />
                </div>

                <div class="grid grid-cols-2 gap-3 sm:grid-cols-4">
                    <div>
                        <label class="field-label">价格（元，0=免费）</label>
                        <input
                            v-model="planPriceYuan"
                            type="number"
                            min="0"
                            step="0.01"
                            class="input input-sm num w-full" />
                    </div>
                    <div>
                        <label class="field-label">有效天数（0=永久）</label>
                        <input v-model="planDays" type="number" min="0" class="input input-sm num w-full" />
                    </div>
                    <div>
                        <label class="field-label">流量上限 (GiB)</label>
                        <input
                            v-model="planTrafficGb"
                            type="number"
                            min="0"
                            step="any"
                            class="input input-sm num w-full"
                            placeholder="留空不限" />
                    </div>
                    <div>
                        <label class="field-label">同时在线设备数</label>
                        <input
                            v-model="planDeviceLimit"
                            type="number"
                            min="0"
                            class="input input-sm num w-full"
                            placeholder="留空不限" />
                    </div>
                </div>

                <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
                    <div>
                        <label class="field-label">单用户限速 (Mbps，留空不限)</label>
                        <input
                            v-model="planSpeedMbps"
                            type="number"
                            min="0"
                            step="any"
                            class="input input-sm num w-full"
                            placeholder="例如 200" />
                    </div>
                    <div class="flex items-end gap-4 pb-1.5">
                        <label class="flex cursor-pointer items-center gap-1.5 text-[12px]">
                            <input v-model="planVisible" type="checkbox" class="checkbox checkbox-xs" />
                            前台商店展示
                        </label>
                        <label class="flex cursor-pointer items-center gap-1.5 text-[12px]">
                            <Switch v-model="planEnabled" size="xs" />
                            启用
                        </label>
                    </div>
                </div>

                <div>
                    <label class="field-label">包含的线路（已选 {{ planEndpointIds.length }} 条）</label>
                    <div
                        v-if="endpoints.length > 0"
                        class="grid max-h-48 grid-cols-1 gap-1.5 overflow-y-auto rounded-lg border border-base-300/60 bg-base-200/35 p-2.5 sm:grid-cols-2">
                        <label
                            v-for="ep in endpoints"
                            :key="ep.id"
                            class="flex cursor-pointer items-center gap-2 rounded px-2 py-1 text-[12px] hover:bg-base-200/70">
                            <input
                                type="checkbox"
                                class="checkbox checkbox-xs"
                                :checked="planEndpointIds.includes(ep.id)"
                                @change="togglePlanEndpoint(ep.id)" />
                            <span class="truncate">{{ ep.name }}</span>
                            <span class="chip ml-auto text-[9.5px]">
                                {{ ep.mode === 'chain' ? 'Relay' : ep.mode === 'forward' ? '中转' : '直连' }}
                            </span>
                        </label>
                    </div>
                    <p v-else-if="unpublishedNodes.length === 0" class="text-[12px] text-base-content/60">
                        还没有节点。请先到「节点管理」创建节点。
                    </p>
                    <div v-if="unpublishedNodes.length > 0" class="mt-2.5">
                        <p class="text-[12px] text-base-content/60">下面的节点还没有发布成线路，用户拿不到它们：</p>
                        <ul class="mt-1.5 flex max-h-40 flex-col gap-1 overflow-y-auto">
                            <li
                                v-for="n in unpublishedNodes"
                                :key="n.id"
                                class="flex items-center gap-2 rounded-lg bg-base-200/50 py-1 pr-1 pl-3 text-[12.5px]">
                                <span class="truncate">{{ n.name }}</span>
                                <span class="num text-[11.5px] text-base-content/55">{{ n.protocol }}</span>
                                <button
                                    type="button"
                                    class="act ml-auto shrink-0 text-primary"
                                    :disabled="publishingNodeId !== null"
                                    @click="publishNodeToPlan(n)">
                                    发布并加入
                                </button>
                            </li>
                        </ul>
                    </div>
                    <p v-if="planEndpointIds.length === 0" class="mt-2 text-[12px] text-error">
                        没有选择线路，购买这个套餐的用户拿到的订阅是空的。
                    </p>
                </div>
            </div>

            <template #footer>
                <button type="button" class="btn btn-ghost btn-sm h-8 min-h-8" @click="planModalOpen = false">
                    取消
                </button>
                <button
                    type="button"
                    class="btn btn-primary btn-sm h-8 min-h-8"
                    :disabled="savingPlan"
                    @click="savePlan">
                    <span v-if="savingPlan" class="loading loading-spinner loading-xs" />
                    保存套餐
                </button>
            </template>
        </ModalShell>

        <!-- Modal: 发放/续期订阅 -->
        <ModalShell
            :open="grantModalOpen"
            title="发放 / 续期用户订阅"
            subtitle="开通后自动生成专属代理凭据，并即时热推送到套餐内所有节点（含 Relay 链各跳）"
            width="max-w-lg"
            @close="grantModalOpen = false">
            <div class="flex flex-col gap-3.5">
                <div>
                    <label class="field-label">目标用户</label>
                    <Select v-model="grantUserId" :options="grantUserOptions" placeholder="选择用户" class="w-full" />
                </div>
                <div>
                    <label class="field-label">分配套餐</label>
                    <Select v-model="grantPlanId" :options="grantPlanOptions" placeholder="选择套餐" class="w-full" />
                </div>
                <div>
                    <label class="field-label">自定义有效天数（留空按套餐默认）</label>
                    <input
                        v-model="grantDurationDays"
                        type="number"
                        min="0"
                        class="input input-sm num w-full"
                        placeholder="留空按套餐默认" />
                </div>
                <label class="flex cursor-pointer items-center gap-2 text-[12px]">
                    <input v-model="grantResetUsage" type="checkbox" class="checkbox checkbox-xs" />
                    同时清零已用流量
                </label>
            </div>

            <template #footer>
                <button type="button" class="btn btn-ghost btn-sm h-8 min-h-8" @click="grantModalOpen = false">
                    取消
                </button>
                <button
                    type="button"
                    class="btn btn-primary btn-sm h-8 min-h-8"
                    :disabled="savingGrant"
                    @click="submitGrant">
                    <span v-if="savingGrant" class="loading loading-spinner loading-xs" />
                    确认发放
                </button>
            </template>
        </ModalShell>

        <!-- Modal: 多客户端配置实时预览 -->
        <ModalShell
            :open="previewModalOpen"
            :title="`订阅配置预览 · ${previewSub?.username ?? ''}`"
            subtitle="实时按各代理客户端官方规范编译当前用户的订阅内容（含链式 Relay）"
            width="max-w-4xl"
            @close="previewModalOpen = false">
            <div class="flex flex-col gap-3">
                <div class="flex flex-wrap items-center justify-between gap-2">
                    <div class="flex flex-wrap gap-1 rounded-lg bg-base-200/80 p-1">
                        <button
                            v-for="item in [
                                { key: 'mihomo', label: 'Mihomo (YAML)' },
                                { key: 'singbox', label: 'sing-box (JSON)' },
                                { key: 'surge', label: 'Surge (INI)' },
                                { key: 'shadowrocket', label: 'Shadowrocket' },
                                { key: 'uri', label: '通用 URI' },
                            ]"
                            :key="item.key"
                            type="button"
                            class="rounded-md px-2.5 py-1 text-[11.5px]"
                            :class="
                                previewTarget === item.key
                                    ? 'bg-primary/20 text-primary font-medium'
                                    : 'text-base-content/65 hover:text-base-content'
                            "
                            @click="previewTarget = item.key">
                            {{ item.label }}
                        </button>
                    </div>
                    <div class="flex flex-wrap items-center gap-2">
                        <div
                            v-if="previewSupportsProvider"
                            class="flex gap-1 rounded-lg bg-base-200/80 p-0.5 text-[11px]">
                            <button
                                type="button"
                                class="rounded-md px-2 py-0.5 transition-colors"
                                :class="
                                    previewMode === 'full'
                                        ? 'bg-primary/20 text-primary font-medium'
                                        : 'text-base-content/65 hover:text-base-content'
                                "
                                @click="previewMode = 'full'">
                                完整配置
                            </button>
                            <button
                                type="button"
                                class="rounded-md px-2 py-0.5 transition-colors"
                                :class="
                                    previewMode === 'provider'
                                        ? 'bg-primary/20 text-primary font-medium'
                                        : 'text-base-content/65 hover:text-base-content'
                                "
                                @click="previewMode = 'provider'">
                                纯节点 Provider
                            </button>
                        </div>
                        <label
                            v-if="previewTarget === 'shadowrocket' || previewTarget === 'uri'"
                            class="flex cursor-pointer items-center gap-1.5 text-[11.5px]">
                            <input v-model="previewRaw" type="checkbox" class="checkbox checkbox-xs" />
                            明文预览（不 Base64）
                        </label>
                        <button
                            v-if="previewSub"
                            type="button"
                            class="btn btn-ghost btn-xs h-7 min-h-7 px-2.5 text-[11.5px]"
                            @click="
                                copyText(
                                    buildSubUrl(
                                        previewSub.sub_token,
                                        previewTarget,
                                        previewSupportsProvider ? previewMode : 'full',
                                    ),
                                    '订阅链接',
                                )
                            ">
                            复制链接
                        </button>
                        <button
                            v-if="previewData"
                            type="button"
                            class="btn btn-ghost btn-xs h-7 min-h-7 px-2.5 text-[11.5px]"
                            @click="copyText(previewData.body, '配置内容')">
                            复制内容
                        </button>
                    </div>
                </div>

                <div
                    v-if="previewData"
                    class="rounded-lg bg-base-200/60 px-3 py-1.5 text-[11px] num text-base-content/75">
                    Subscription-Userinfo: {{ previewData.userinfo_header }}
                </div>

                <div
                    v-if="previewData && previewData.issues.length > 0"
                    class="rounded-lg px-3.5 py-2.5 text-[13px] leading-relaxed"
                    :class="previewData.node_count === 0 ? 'bg-error/10 text-error' : 'bg-warning/10 text-warning'">
                    <div class="font-semibold">
                        {{
                            previewData.node_count === 0
                                ? '客户端获取不到任何节点'
                                : `已下发 ${previewData.node_count} 条线路，另有问题需要处理`
                        }}
                    </div>
                    <ul class="mt-1 list-disc pl-5">
                        <li v-for="issue in previewData.issues" :key="issue">{{ issue }}</li>
                    </ul>
                </div>

                <div class="code-surface overflow-hidden">
                    <div v-if="previewLoading" class="py-12 text-center text-[12px] text-base-content/55">
                        编译中...
                    </div>
                    <pre
                        v-else
                        class="max-h-[55vh] overflow-auto p-3.5 text-[11.5px] leading-relaxed"><code class="num">{{ previewData?.body ?? '' }}</code></pre>
                </div>
            </div>
        </ModalShell>
    </div>
</template>
