<script setup lang="ts">
import type { MachineView, NodeView } from '../../shared/api/models'
import { formatBytes } from '../../shared/utils/format'
import { getProtocolMeta } from '../../shared/constants/protocols'
import { useDataTable } from '../../composables/useDataTable'
import Switch from '../ui/Switch.vue'
import SortableTh from '../common/SortableTh.vue'
import RowActions, { type RowAction } from '../ui/RowActions.vue'
import TablePagination from '../common/TablePagination.vue'
import { useAuth } from '../../composables/useAuth'

/** 按钮级权限 */
const { hasPermission: can } = useAuth()
/** 中转线路的入口转发由线路维护，这里只看不改 */
const editable = (n: NodeView) => !n.managed_by
const managedTitle = (n: NodeView) =>
    n.managed_by ? `由中转线路「${n.managed_by.endpoint_name}」自动维护，请到线路管理中修改` : ''
const ROUTES_PATH = '/admin/subscriptions/endpoints'

/** withToggle：桌面表格没有启用开关列，启用 / 停用放进菜单；手机卡片自带开关 */
function nodeActions(n: NodeView, withToggle = false): RowAction[] {
    if (n.managed_by) return [{ label: '到线路管理修改', to: ROUTES_PATH, title: managedTitle(n) }]
    return [
        { label: '编辑', hidden: !can('nodes:update'), onSelect: () => emit('edit', n) },
        {
            label: n.enabled ? '停用' : '启用',
            hidden: !withToggle || !can('nodes:update'),
            disabled: props.togglingNodeId === n.id,
            onSelect: () => emit('toggle', n),
        },
        { label: '删除', danger: true, hidden: !can('nodes:delete'), onSelect: () => emit('delete', n) },
    ]
}

const props = defineProps<{
    nodes: NodeView[]
    togglingNodeId: number | null
    machines: MachineView[]
}>()

const emit = defineEmits<{
    (e: 'create'): void
    (e: 'edit', node: NodeView): void
    (e: 'toggle', node: NodeView): void
    (e: 'delete', node: NodeView): void
}>()

const STATUS_ORDER: Record<string, number> = {
    running: 0,
    error: 1,
    pending: 2,
    disabled: 3,
    offline: 4,
}

/** 有活跃连接或在线 IP（含最近的 UDP 会话）的用户；同一用户多台设备算一人 */
function onlineUsers(n: NodeView) {
    return n.online_users.filter((u) => u.active_conns > 0 || u.online_ips.length > 0)
}

function onlineTitle(n: NodeView) {
    const list = onlineUsers(n)
    if (list.length === 0) return '当前没有在线用户'
    return list.map((u) => `${u.user}：${u.online_ips.length || 1} 台设备`).join('\n')
}

const ONLINE_HINT = '最近一次上报中有活跃连接的用户数，同一用户多台设备算一人；悬停数字查看明细'

/** 客户端实际连接的地址：机器公网地址（未设置时用探针上报的 IPv4 / IPv6）+ 节点端口，与订阅生成一致 */
function publicAddress(n: NodeView): string | null {
    const m = props.machines.find((x) => x.machine_id === n.machine_id)
    const host = m?.public_host?.trim() || m?.ipv4?.trim() || m?.ipv6?.trim()
    if (!host) return null
    return host.includes(':') && !host.startsWith('[') ? `[${host}]:${n.port}` : `${host}:${n.port}`
}

const { table, rows, total, pageIndex, pageCount, pageSize, toggleSort, sortDir } = useDataTable<NodeView>({
    data: () => props.nodes,
    columns: [
        { id: 'name', accessorFn: (n) => n.name },
        { id: 'protocol', accessorFn: (n) => `${n.protocol}:${n.port}` },
        { id: 'status', accessorFn: (n) => STATUS_ORDER[n.runtime_status] ?? 99 },
        { id: 'online', accessorFn: (n) => onlineUsers(n).length },
        { id: 'traffic', accessorFn: (n) => n.total_up + n.total_down },
        { id: 'actions' },
    ],
    pageSize: 10,
})

function transportLabel(node: NodeView): string {
    if (['hysteria', 'hysteria2', 'tuic', 'masque'].includes(node.protocol)) {
        return 'QUIC'
    }
    const rawTransport = node.config?.transport
    if (rawTransport === undefined || rawTransport === null) {
        return 'TCP'
    }
    if (typeof rawTransport !== 'object' || Array.isArray(rawTransport)) {
        return 'INVALID'
    }
    const rawType = (rawTransport as Record<string, unknown>).type
    if (rawType === undefined || rawType === null) {
        return 'TCP'
    }
    return typeof rawType === 'string' && rawType.trim() ? rawType.trim().toUpperCase() : 'INVALID'
}

function securityLabel(node: NodeView): string | null {
    if (node.config?.reality) return 'REALITY'
    if (node.config?.tls) return 'TLS'
    return null
}

function statusMeta(status: string): { label: string; dot: string; text: string } {
    switch (status) {
        case 'running':
            return { label: '运行中', dot: 'dot-live', text: 'text-base-content/80' }
        case 'error':
            return { label: '异常', dot: 'dot-error', text: 'text-error' }
        case 'pending':
            return { label: '等待下发', dot: 'dot-warn', text: 'text-warning' }
        case 'disabled':
            return { label: '已禁用', dot: '', text: 'text-base-content/60' }
        case 'offline':
            return { label: '机器离线', dot: '', text: 'text-base-content/60' }
        default:
            return { label: status, dot: '', text: 'text-base-content/60' }
    }
}
</script>

<template>
    <div v-if="nodes.length === 0" class="flex flex-col items-center px-6 py-16 text-center">
        <svg
            viewBox="0 0 48 48"
            class="h-10 w-10 text-base-content/20"
            fill="none"
            stroke="currentColor"
            stroke-width="1.3"
            aria-hidden="true">
            <rect x="6" y="8" width="36" height="10" rx="2" />
            <rect x="6" y="24" width="36" height="10" rx="2" stroke-dasharray="3 3" />
            <path d="M14 33v6M24 33v6M34 33v6" stroke-linecap="round" />
        </svg>
        <p class="mt-3 text-[14px] font-medium text-base-content/85">当前范围内还没有节点</p>
        <p class="mt-1.5 max-w-md text-[13.5px] text-base-content/60">
            创建节点后，Thorn 会通过 WebSocket 把配置实时推给在线的 Rose Agent。
        </p>
        <button
            v-if="can('nodes:create')"
            class="btn btn-primary btn-sm mt-4 h-9 min-h-9 px-3.5 text-[13.5px]"
            @click="emit('create')">
            新增第一个节点
        </button>
    </div>

    <template v-else>
        <!-- 窄屏：卡片列表 -->
        <div class="flex flex-col sm:hidden">
            <div v-for="n in rows" :key="`m-${n.id}`" class="border-b border-base-300/50 px-4 py-3.5 last:border-0">
                <div class="flex items-center gap-2">
                    <span class="dot" :class="statusMeta(n.runtime_status).dot" />
                    <button
                        type="button"
                        class="truncate text-left text-[14px] font-medium"
                        :class="!n.enabled && 'text-base-content/60'"
                        :disabled="!can('nodes:update') || !editable(n)"
                        @click="emit('edit', n)">
                        {{ n.name }}
                    </button>
                    <Switch
                        class="ml-auto"
                        :model-value="n.enabled"
                        size="sm"
                        :disabled="togglingNodeId === n.id || !can('nodes:update') || !editable(n)"
                        :label="`启用节点 ${n.name}`"
                        @update:model-value="emit('toggle', n)" />
                </div>

                <div class="mt-1.5 flex flex-wrap items-center gap-x-2 gap-y-1">
                    <span class="chip text-[12px]" :title="n.protocol">{{ getProtocolMeta(n.protocol).label }}</span>
                    <span class="num text-[12.5px] text-base-content/70">{{ publicAddress(n) ?? `—:${n.port}` }}</span>
                    <span class="num text-[12.5px] text-base-content/70">{{ n.users.length }} 用户</span>
                </div>

                <div class="mt-2 flex items-end justify-between gap-2">
                    <div class="min-w-0">
                        <div class="text-[12.5px]" :class="statusMeta(n.runtime_status).text">
                            {{ statusMeta(n.runtime_status).label }}
                        </div>
                        <div class="num mt-1 truncate text-[12.5px] text-base-content/70">
                            ↑{{ formatBytes(n.total_up) }} / ↓{{ formatBytes(n.total_down) }} ·
                            <span :title="onlineTitle(n)">{{ onlineUsers(n).length }} 人在线</span>
                            · {{ n.active_conns }} 活跃
                        </div>
                        <div
                            v-if="n.runtime_error"
                            class="mt-1 truncate text-[12.5px] text-error"
                            :title="n.runtime_error">
                            {{ n.runtime_error }}
                        </div>
                    </div>
                    <RowActions class="shrink-0" :items="nodeActions(n)" />
                </div>
            </div>
        </div>

        <!-- 桌面：表格 -->
        <div class="hidden overflow-x-auto sm:block">
            <table class="w-full border-collapse text-[13px] [&_th]:text-[12px]">
                <thead>
                    <tr>
                        <SortableTh label="协议" :dir="sortDir('protocol')" @toggle="toggleSort('protocol')" />
                        <SortableTh label="节点" :dir="sortDir('name')" @toggle="toggleSort('name')" />
                        <th class="th">地址</th>
                        <SortableTh
                            label="在线用户"
                            :hint="ONLINE_HINT"
                            :dir="sortDir('online')"
                            @toggle="toggleSort('online')" />
                        <SortableTh label="流量使用" :dir="sortDir('traffic')" @toggle="toggleSort('traffic')" />
                        <th class="th w-16 text-right">操作</th>
                    </tr>
                </thead>
                <tbody>
                    <tr
                        v-for="n in rows"
                        :key="n.id"
                        class="border-b border-base-300/50 transition-colors last:border-0 hover:bg-base-content/[0.05]">
                        <td class="td whitespace-nowrap">
                            <div class="flex items-center gap-1.5">
                                <span class="chip text-[12px]" :title="n.protocol">
                                    {{ getProtocolMeta(n.protocol).label }}
                                </span>
                                <span class="num text-[12px] text-base-content/60">{{ transportLabel(n) }}</span>
                                <span
                                    v-if="securityLabel(n)"
                                    class="num text-[12px]"
                                    :class="n.config?.reality ? 'text-secondary' : 'text-info'">
                                    {{ securityLabel(n) }}
                                </span>
                            </div>
                        </td>

                        <td class="td">
                            <div class="flex min-w-0 items-center gap-2">
                                <span
                                    class="dot shrink-0"
                                    :class="statusMeta(n.runtime_status).dot"
                                    :title="n.runtime_error || statusMeta(n.runtime_status).label" />
                                <button
                                    type="button"
                                    class="truncate text-left font-medium decoration-base-content/30 underline-offset-2 hover:underline disabled:cursor-default disabled:no-underline"
                                    :class="!n.enabled && 'text-base-content/50'"
                                    :title="n.managed_by ? managedTitle(n) : '编辑节点'"
                                    :disabled="!can('nodes:update') || !editable(n)"
                                    @click="emit('edit', n)">
                                    {{ n.name }}
                                </button>
                                <span
                                    v-if="n.managed_by"
                                    class="shrink-0 rounded bg-warning/10 px-1.5 py-0.5 text-[11px] text-warning"
                                    :title="managedTitle(n)">
                                    中转入口
                                </span>
                                <span
                                    v-if="n.runtime_status !== 'running'"
                                    class="shrink-0 text-[12px]"
                                    :class="statusMeta(n.runtime_status).text"
                                    :title="n.runtime_error ?? undefined">
                                    {{ statusMeta(n.runtime_status).label }}
                                </span>
                            </div>
                        </td>

                        <td class="td whitespace-nowrap">
                            <span
                                v-if="publicAddress(n)"
                                class="num text-base-content/80"
                                :title="`监听 ${n.listen}:${n.port}`">
                                {{ publicAddress(n) }}
                            </span>
                            <span v-else class="num text-base-content/45" title="机器还没有公网地址">
                                —:{{ n.port }}
                            </span>
                            <span
                                v-if="n.managed_by && n.config?.target"
                                class="num ml-1.5 text-[12px] text-base-content/50">
                                → {{ n.config.target }}
                            </span>
                        </td>

                        <td class="td whitespace-nowrap">
                            <span
                                class="num inline-flex items-center gap-1.5"
                                :class="onlineUsers(n).length ? '' : 'text-base-content/40'"
                                :title="onlineTitle(n)">
                                <svg
                                    viewBox="0 0 24 24"
                                    class="h-4 w-4 opacity-70"
                                    fill="none"
                                    stroke="currentColor"
                                    stroke-width="1.8"
                                    stroke-linecap="round"
                                    aria-hidden="true">
                                    <circle cx="12" cy="8" r="3.5" />
                                    <path d="M5 19.5c.8-3.4 3.6-5.5 7-5.5s6.2 2.1 7 5.5" />
                                </svg>
                                {{ onlineUsers(n).length }}
                            </span>
                        </td>

                        <td class="td whitespace-nowrap">
                            <span class="num text-accent">↑ {{ formatBytes(n.total_up) }}</span>
                            <span class="num ml-2.5 text-secondary">↓ {{ formatBytes(n.total_down) }}</span>
                        </td>

                        <td class="td text-right">
                            <RowActions :items="nodeActions(n, true)" />
                        </td>
                    </tr>
                </tbody>
            </table>
        </div>

        <TablePagination
            :total="total"
            :page-index="pageIndex"
            :page-count="pageCount"
            :page-size="pageSize"
            :can-prev="table.getCanPreviousPage()"
            :can-next="table.getCanNextPage()"
            @update:page-size="pageSize = $event"
            @prev="table.previousPage()"
            @next="table.nextPage()" />
    </template>
</template>
