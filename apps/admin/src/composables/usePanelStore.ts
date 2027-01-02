import { computed, onBeforeUnmount, ref, watch, type Ref } from 'vue'
import type {
    CreateNodeReq,
    MachineView,
    NodeView,
    OverviewResponse,
    SyncLogView,
    UpdateNodeReq,
    UpgradeOverview,
} from '@thorn/api/models'
import { machineApi } from '@thorn/api/machines'
import { nodeApi } from '@thorn/api/nodes'
import { systemApi } from '@thorn/api/system'
import { upgradeApi } from '@thorn/api/upgrades'
import { onAccountChange, useAuth } from '@thorn/shared/useAuth'
import { useConfirm } from '@thorn/ui/useConfirm'
import { useLiveEvents, type LiveTopic } from '@thorn/shared/useLiveEvents'
import { useToast } from '@thorn/ui/useToast'

/**
 * 机器速率：优先使用 Agent 上报的宿主机网卡实时速率（net_tx_bps / net_rx_bps），
 * 老版本 Agent 未上报时回退到代理节点累计流量的 90 秒窗口差分。
 * 放在模块作用域，切换页面回来时保留上一段读数，不会瞬间掉成 0。
 */
const traffic = ref<
    Record<
        string,
        {
            upBps: number
            downBps: number
            windowSec: number
            source?: 'nic' | 'proxy'
            series: { up: number; down: number }[]
        }
    >
>({})
const trafficHistory = new Map<string, { at: number; up: number; down: number }[]>()
const nicRateHistory = new Map<string, { seenAt: number | null; up: number; down: number }[]>()

/** 退出登录或切换账号时清空，避免残留上一个账号看到的数据 */
function resetPanelData() {
    overview.value = null
    machines.value = []
    nodes.value = []
    logs.value = []
    upgrades.value = null
    selectedMachineId.value = null
    traffic.value = {}
    trafficHistory.clear()
    nicRateHistory.clear()
}

const { pushToast } = useToast()
const { confirm } = useConfirm()

onAccountChange(resetPanelData)

const overview = ref<OverviewResponse | null>(null)
const machines = ref<MachineView[]>([])
const nodes = ref<NodeView[]>([])
const upgrades = ref<UpgradeOverview | null>(null)
/** 后端单次最多返回 200 条，取满以便按类型筛选时有足够的历史 */
const LOG_LIMIT = 200
const logs = ref<SyncLogView[]>([])

function trackTraffic(list: MachineView[]) {
    const now = Date.now() / 1000
    const activeIds = new Set(list.map((m) => m.machine_id))
    for (const id of Array.from(nicRateHistory.keys())) {
        if (!activeIds.has(id)) nicRateHistory.delete(id)
    }
    for (const id of Array.from(trafficHistory.keys())) {
        if (!activeIds.has(id)) trafficHistory.delete(id)
    }

    const nextTraffic: typeof traffic.value = {}
    for (const m of list) {
        if (!m.online) {
            nicRateHistory.delete(m.machine_id)
            trafficHistory.delete(m.machine_id)
            continue
        }

        if (m.net_tx_bps !== null || m.net_rx_bps !== null) {
            const upBps = m.net_tx_bps ?? 0
            const downBps = m.net_rx_bps ?? 0
            const hist = nicRateHistory.get(m.machine_id) ?? []
            const last = hist[hist.length - 1]
            // 按 Agent 的 last_seen_at 去重，避免同一次上报重复写入曲线
            const isNewFrame =
                !last ||
                (m.last_seen_at !== null ? m.last_seen_at !== last.seenAt : upBps !== last.up || downBps !== last.down)
            if (isNewFrame) {
                if (last && m.last_seen_at !== null && last.seenAt !== null && m.last_seen_at - last.seenAt > 120) {
                    hist.length = 0
                }
                hist.push({ seenAt: m.last_seen_at, up: upBps, down: downBps })
                while (hist.length > 24) hist.shift()
            }
            nicRateHistory.set(m.machine_id, hist)

            nextTraffic[m.machine_id] = {
                upBps,
                downBps,
                windowSec: 0,
                source: 'nic',
                series: hist.map((p) => ({ up: p.up, down: p.down })),
            }
            continue
        }

        nicRateHistory.delete(m.machine_id)
        const h = trafficHistory.get(m.machine_id) ?? []
        const last = h[h.length - 1]
        // 累计值回退说明 Agent 重启或计数重置；间隔太久（切页面回来）也重开一段
        if (last && (m.total_up < last.up || m.total_down < last.down)) h.length = 0
        if (last && now - last.at > 75) h.length = 0
        // 间隔太短的样本会把差分放大成假峰值，一秒内只记一次
        const since = last ? now - last.at : Infinity
        if (since >= 1) h.push({ at: now, up: m.total_up, down: m.total_down })
        while (h.length > 2 && now - h[0].at > 90) h.shift()
        trafficHistory.set(m.machine_id, h)

        let upBps = 0
        let downBps = 0
        let windowSec = 0
        if (h.length >= 2) {
            const first = h[0]
            const dt = now - first.at
            if (dt > 0.5) {
                upBps = Math.max(0, (m.total_up - first.up) / dt)
                downBps = Math.max(0, (m.total_down - first.down) / dt)
                windowSec = dt
            }
        }

        const series = h.slice(1).map((p, i) => {
            const prev = h[i]
            const dt = p.at - prev.at
            return {
                up: dt > 0 ? Math.max(0, (p.up - prev.up) / dt) : 0,
                down: dt > 0 ? Math.max(0, (p.down - prev.down) / dt) : 0,
            }
        })

        // 样本不足两枚时先保留上次在线读数，避免切页面回来闪成 0 B/s
        if (h.length < 2) {
            const prev = traffic.value[m.machine_id]
            if (prev && prev.source === 'proxy') nextTraffic[m.machine_id] = prev
            continue
        }

        nextTraffic[m.machine_id] = { upBps, downBps, windowSec, source: 'proxy', series: series.slice(-24) }
    }
    traffic.value = nextTraffic
}

const selectedMachineId = ref<string | null>(null)
const refreshing = ref(false)
const busyMachineId = ref<string | null>(null)
const togglingNodeId = ref<number | null>(null)
const savingMachine = ref(false)
const savingNode = ref(false)
const checkingUpgrades = ref(false)
const startingUpgrades = ref(false)

const selectedMachine = computed(() => machines.value.find((m) => m.machine_id === selectedMachineId.value) ?? null)

type Part = 'overview' | 'machines' | 'nodes' | 'logs' | 'upgrades'

const PART_NAMES: Record<Part, string> = {
    overview: '概览',
    machines: '机器',
    nodes: '节点',
    logs: '日志',
    upgrades: '升级',
}

/** 节点管理各页面用到的数据；机器详情里要列出节点 */
const PAGE_PARTS: Record<string, Part[]> = {
    machines: ['overview', 'machines', 'nodes', 'upgrades'],
    nodes: ['overview', 'machines', 'nodes'],
    logs: ['machines', 'logs'],
}

/** 每种变化影响哪些数据 */
const TOPIC_PARTS: Record<LiveTopic, Part[]> = {
    machines: ['overview', 'machines', 'upgrades'],
    metrics: ['overview', 'machines', 'nodes'],
    nodes: ['overview', 'machines', 'nodes'],
    logs: ['logs'],
    upgrades: ['upgrades'],
    idc: [],
}

/** 当前页面要用的数据 */
let wanted: Part[] = PAGE_PARTS.machines
/** 每种数据最近一次请求的编号，晚到的旧结果不要 */
const requests: Record<Part, number> = { overview: 0, machines: 0, nodes: 0, logs: 0, upgrades: 0 }

async function load(part: Part) {
    const request = ++requests[part]
    const mid = selectedMachineId.value ?? undefined
    // useAuth 与本模块存在循环依赖，只能在运行时调用，不能提到模块顶层
    const { hasPermission } = useAuth()
    const canMachines = hasPermission('machines:read')
    /** 读取数据；期间又读了一次、或换了筛选的机器，就不用这次的结果 */
    async function fetchInto<T>(target: Ref<T>, allowed: boolean, none: T, fetch: () => Promise<T>) {
        const value = allowed ? await fetch() : none
        if (request !== requests[part] || (selectedMachineId.value ?? undefined) !== mid) return false
        target.value = value
        return true
    }
    switch (part) {
        case 'overview':
            return fetchInto(overview, canMachines || hasPermission('logs:read'), null, systemApi.getOverview)
        case 'nodes':
            return fetchInto(nodes, hasPermission('nodes:read'), [], () => nodeApi.list(mid))
        case 'logs':
            return fetchInto(logs, hasPermission('logs:read'), [], () => systemApi.listLogs(mid, LOG_LIMIT))
        case 'upgrades':
            return fetchInto(upgrades, canMachines, null, upgradeApi.get)
        case 'machines':
            if (!(await fetchInto(machines, canMachines, [], machineApi.list))) return
            trackTraffic(machines.value)
            if (selectedMachineId.value && !selectedMachine.value) selectedMachineId.value = null
    }
}

let manualRefreshes = 0

/** 重新读取当前页面的数据；silent 时不显示加载状态，也不提示失败 */
async function refreshAll(silent = false) {
    if (silent) return refreshParts(wanted)
    manualRefreshes++
    refreshing.value = true
    const parts = wanted
    const results = await Promise.allSettled(parts.map(load))
    refreshing.value = --manualRefreshes > 0
    const failed = results.flatMap((r, i) =>
        r.status === 'rejected'
            ? [`${PART_NAMES[parts[i]]}(${r.reason instanceof Error ? r.reason.message : String(r.reason)})`]
            : [],
    )
    if (failed.length > 0) pushToast('error', `部分数据拉取失败: ${failed.join('；')}`)
}

const waiting = new Set<Part>()
let working = false

/** 后台读取有变化的数据。上一轮没读完就先记着，读完再读，服务端慢的时候不会越积越多 */
async function refreshParts(parts: Part[]) {
    for (const part of parts) if (wanted.includes(part)) waiting.add(part)
    if (working) return
    working = true
    while (waiting.size > 0) {
        const batch = [...waiting]
        waiting.clear()
        await Promise.allSettled(batch.map(load))
    }
    working = false
}

function selectMachine(machineId: string | null) {
    if (selectedMachineId.value !== machineId) {
        selectedMachineId.value = machineId
        // Clear stale rows immediately so users cannot act on the previous machine's nodes while loading.
        nodes.value = []
        logs.value = []
    }
    void refreshAll()
}

async function saveMachine(
    editing: MachineView | null,
    payload: {
        name: string
        token?: string
        remark: string
        region?: string | null
        public_host?: string | null
        traffic_limit_bytes?: number | null
        expires_at?: number | null
        routing?: MachineView['routing']
    },
): Promise<MachineView | null> {
    savingMachine.value = true
    try {
        if (editing) {
            const updated = await machineApi.update(editing.machine_id, {
                name: payload.name,
                remark: payload.remark,
                token: payload.token,
                region: payload.region ?? null,
                public_host: payload.public_host ?? null,
                traffic_limit_bytes: payload.traffic_limit_bytes ?? null,
                expires_at: payload.expires_at ?? null,
            })
            const dispatched = payload.routing && (await machineApi.updateRouting(editing.machine_id, payload.routing))
            pushToast('success', `已更新机器 ${payload.name}`)
            if (dispatched?.needs_upgrade) pushToast('info', '这台机器的 Rose 版本太旧，升级后放行地址才会生效')
            await refreshAll()
            return updated
        }
        const created = await machineApi.create(payload)
        selectedMachineId.value = created.machine_id
        pushToast('success', `已添加机器 ${created.name}，请按接入配置连接 Rose Agent`)
        await refreshAll()
        return created
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
        return null
    } finally {
        savingMachine.value = false
    }
}

async function rotateMachineToken(m: MachineView) {
    const ok = await confirm({
        title: `轮换「${m.name}」的认证 Token？`,
        body: '现有 Agent 需要更新配置后才能重连。',
        action: '轮换',
        danger: true,
    })
    if (!ok) return
    try {
        await machineApi.rotateToken(m.machine_id)
        pushToast('warning', `已轮换 ${m.machine_id} 的 Token`)
        await refreshAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    }
}

async function deleteMachine(m: MachineView) {
    const ok = await confirm({
        title: `删除机器「${m.name}」？`,
        body: '它下面的全部节点会一起删除。',
        details: [{ label: '机器 ID', value: m.machine_id }],
        action: '删除',
        danger: true,
    })
    if (!ok) return
    try {
        await machineApi.remove(m.machine_id)
        if (selectedMachineId.value === m.machine_id) selectedMachineId.value = null
        pushToast('info', `已删除机器 ${m.machine_id}`)
        await refreshAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    }
}

async function syncMachine(m: MachineView) {
    busyMachineId.value = m.machine_id
    try {
        const res = await machineApi.sync(m.machine_id)
        if (res.pushed) {
            pushToast('success', `已向 ${m.machine_id} 下发 Rev #${res.revision}（${res.node_count} 个启用节点）`)
        } else {
            pushToast('warning', `${m.machine_id} 当前离线，已记录 Rev #${res.revision}，上线后自动同步`)
        }
        await refreshAll(true)
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        busyMachineId.value = null
    }
}

async function forceReportMachine(m: MachineView) {
    busyMachineId.value = m.machine_id
    try {
        const res = await machineApi.forceReport(m.machine_id)
        if (res.pushed) {
            pushToast('info', `已向 ${m.machine_id} 发送 force_report`)
        } else {
            pushToast('warning', `${m.machine_id} 当前离线`)
        }
        window.setTimeout(() => void refreshAll(true), 600)
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        busyMachineId.value = null
    }
}

async function checkUpgrades() {
    checkingUpgrades.value = true
    try {
        upgrades.value = await upgradeApi.check()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        checkingUpgrades.value = false
    }
}

async function startUpgrades(machineIds: string[]) {
    const version = upgrades.value?.latest ?? ''
    const ok = await confirm({
        title: `升级 ${machineIds.length} 台机器？`,
        body: `会升级到 ${version}，升级时这些机器上的连接会断开。`,
        action: '升级',
    })
    if (!ok) return
    startingUpgrades.value = true
    try {
        upgrades.value = await upgradeApi.start(machineIds)
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        startingUpgrades.value = false
    }
}

/** 机器详情里的日志：不依赖当前筛选，单独拉这台机器的记录 */
async function fetchMachineLogs(machineId: string, limit = 40): Promise<SyncLogView[]> {
    try {
        return await systemApi.listLogs(machineId, limit)
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
        return []
    }
}

async function createNode(payload: CreateNodeReq): Promise<boolean> {
    savingNode.value = true
    try {
        const res = await nodeApi.create(payload)
        if (res.dispatch.pushed) {
            pushToast(
                'success',
                `节点「${res.node.name}」已创建并实时下发至 ${res.dispatch.machine_id} (Rev #${res.dispatch.revision})`,
            )
        } else {
            pushToast('info', `节点「${res.node.name}」已保存 (Rev #${res.dispatch.revision})，Agent 上线后将自动拉取`)
        }
        await refreshAll()
        return true
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
        return false
    } finally {
        savingNode.value = false
    }
}

async function updateNode(id: number, payload: UpdateNodeReq): Promise<boolean> {
    savingNode.value = true
    try {
        const res = await nodeApi.update(id, payload)
        if (res.dispatch.pushed) {
            pushToast('success', `节点「${res.node.name}」已更新并实时下发 (Rev #${res.dispatch.revision})`)
        } else {
            pushToast('info', `节点「${res.node.name}」已保存，等待机器上线同步`)
        }
        await refreshAll()
        return true
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
        return false
    } finally {
        savingNode.value = false
    }
}

async function toggleNode(node: NodeView) {
    togglingNodeId.value = node.id
    try {
        const res = await nodeApi.toggle(node.id, !node.enabled)
        const stateText = res.node.enabled ? '启用' : '禁用'
        pushToast(
            res.dispatch.pushed ? 'success' : 'info',
            `节点「${node.name}」已${stateText}${res.dispatch.pushed ? '并实时下发' : '（机器离线待同步）'}`,
        )
        await refreshAll(true)
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        togglingNodeId.value = null
    }
}

async function deleteNode(node: NodeView) {
    const ok = await confirm({
        title: `删除节点「${node.name}」？`,
        details: [
            { label: '协议', value: node.protocol },
            { label: '端口', value: String(node.port) },
        ],
        action: '删除',
        danger: true,
    })
    if (!ok) return
    try {
        const res = await nodeApi.remove(node.id)
        pushToast(
            res.dispatch.pushed ? 'info' : 'warning',
            `已删除节点「${node.name}」${res.dispatch.pushed ? '，已通知 Agent 停止监听' : ''}`,
        )
        await refreshAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    }
}

/** 节点管理页面显示期间，服务端有变化就读取对应的数据。page 是当前子页面 */
export function usePanelLive(page: () => string) {
    watch(page, (id) => {
        wanted = PAGE_PARTS[id] ?? PAGE_PARTS.machines
        void refreshAll()
    })
    wanted = PAGE_PARTS[page()] ?? PAGE_PARTS.machines
    useLiveEvents(
        (topics) => void refreshParts(topics.flatMap((topic) => TOPIC_PARTS[topic] ?? [])),
        () => void refreshAll(true),
    )
    onBeforeUnmount(() => {
        waiting.clear()
    })
}

/** 顶部栏与各页面共享同一份数据 */
export function usePanelStore() {
    return {
        overview,
        machines,
        traffic,
        nodes,
        logs,
        upgrades,
        checkingUpgrades,
        startingUpgrades,
        selectedMachineId,
        selectedMachine,
        refreshing,
        busyMachineId,
        togglingNodeId,
        savingMachine,
        savingNode,
        refreshAll,
        selectMachine,
        saveMachine,
        rotateMachineToken,
        deleteMachine,
        syncMachine,
        forceReportMachine,
        checkUpgrades,
        startUpgrades,
        fetchMachineLogs,
        createNode,
        updateNode,
        toggleNode,
        deleteNode,
    }
}
