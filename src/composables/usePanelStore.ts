import { computed, ref } from 'vue'
import type {
    CreateNodeReq,
    MachineView,
    NodeView,
    OverviewResponse,
    SyncLogView,
    UpdateNodeReq,
    UpgradeOverview,
} from '../shared/api/models'
import { machineApi } from '../shared/api/modules/machines'
import { nodeApi } from '../shared/api/modules/nodes'
import { systemApi } from '../shared/api/modules/system'
import { upgradeApi } from '../shared/api/modules/upgrades'
import { useAuth } from './useAuth'
import { useConfirm } from './useConfirm'
import { useToast } from './useToast'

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

/** 退出登录或切换账号时清空模块级速率缓存，避免残留上一个账号的流量状态 */
export function resetPanelTrafficCache() {
    traffic.value = {}
    trafficHistory.clear()
    nicRateHistory.clear()
}

const { pushToast } = useToast()
const { confirm } = useConfirm()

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
            // 按 Agent 的 last_seen_at 去重，避免 3 秒轮询把同一帧 15 秒上报重复写入曲线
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
        if (last && now - last.at > 35) h.length = 0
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
const autoRefresh = ref(true)
const refreshing = ref(false)
const busyMachineId = ref<string | null>(null)
const togglingNodeId = ref<number | null>(null)
const savingMachine = ref(false)
const savingNode = ref(false)
const checkingUpgrades = ref(false)
const startingUpgrades = ref(false)

const selectedMachine = computed(() => machines.value.find((m) => m.machine_id === selectedMachineId.value) ?? null)

let pollTimer: number | null = null
let refreshSeq = 0
let manualRefreshSeq = 0
let silentInflight = false

async function refreshAll(silent = false) {
    if (silent && (silentInflight || refreshing.value)) return
    const seq = ++refreshSeq
    if (silent) {
        silentInflight = true
    } else {
        manualRefreshSeq = seq
        refreshing.value = true
    }

    const mid = selectedMachineId.value ?? undefined
    // useAuth 与本模块存在循环依赖，只能在运行时调用，不能提到模块顶层
    const { hasPermission } = useAuth()
    try {
        const canMachines = hasPermission('machines:read')
        const canNodes = hasPermission('nodes:read')
        const canLogs = hasPermission('logs:read')
        const [ovRes, msRes, nsRes, lsRes, upRes] = await Promise.allSettled([
            canMachines || canLogs ? systemApi.getOverview() : Promise.resolve(null),
            canMachines ? machineApi.list() : Promise.resolve([] as MachineView[]),
            canNodes ? nodeApi.list(mid) : Promise.resolve([] as NodeView[]),
            canLogs ? systemApi.listLogs(mid, LOG_LIMIT) : Promise.resolve([] as SyncLogView[]),
            canMachines ? upgradeApi.get() : Promise.resolve(null),
        ])

        // Discard stale out-of-order response if user switched machines or triggered a newer refresh.
        if (seq !== refreshSeq || (selectedMachineId.value ?? undefined) !== mid) {
            return
        }

        const failed: string[] = []
        if (ovRes.status === 'fulfilled') overview.value = ovRes.value
        else failed.push(`概览(${ovRes.reason instanceof Error ? ovRes.reason.message : String(ovRes.reason)})`)

        if (msRes.status === 'fulfilled') {
            machines.value = msRes.value
            trackTraffic(msRes.value)
            if (selectedMachineId.value && !msRes.value.some((m) => m.machine_id === selectedMachineId.value)) {
                selectedMachineId.value = null
            }
        } else {
            failed.push(`机器(${msRes.reason instanceof Error ? msRes.reason.message : String(msRes.reason)})`)
        }

        if (upRes.status === 'fulfilled') upgrades.value = upRes.value

        if (nsRes.status === 'fulfilled') nodes.value = nsRes.value
        else failed.push(`节点(${nsRes.reason instanceof Error ? nsRes.reason.message : String(nsRes.reason)})`)

        if (lsRes.status === 'fulfilled') logs.value = lsRes.value
        else failed.push(`日志(${lsRes.reason instanceof Error ? lsRes.reason.message : String(lsRes.reason)})`)

        if (failed.length > 0 && !silent) {
            pushToast('error', `部分数据拉取失败: ${failed.join('；')}`)
        }
    } catch (err) {
        if (!silent) {
            pushToast('error', `拉取数据失败: ${err instanceof Error ? err.message : String(err)}`)
        }
    } finally {
        if (silent) silentInflight = false
        else if (seq === manualRefreshSeq) refreshing.value = false
    }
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
            pushToast('success', `已更新机器 ${payload.name}`)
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

// 全局单例：轮询与状态只初始化一次，顶部栏与各页面共享同一份数据
let storeReady = false

/** 停止全局轮询（目前常驻运行，预留退出登录时清理使用） */
export function stopPanelPolling() {
    if (pollTimer !== null) {
        window.clearInterval(pollTimer)
        pollTimer = null
    }
}

export function usePanelStore() {
    if (!storeReady) {
        storeReady = true
        void refreshAll()
        pollTimer = window.setInterval(() => {
            if (autoRefresh.value) {
                void refreshAll(true)
            }
        }, 5000)
    }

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
        autoRefresh,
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
