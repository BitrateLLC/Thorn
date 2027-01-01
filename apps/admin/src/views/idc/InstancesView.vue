<script setup lang="ts">
import { computed, ref } from 'vue'
import TablePagination from '@thorn/ui/TablePagination.vue'
import AddressesDialog from '../../components/idc/AddressesDialog.vue'
import IdcDialog from '../../components/idc/IdcDialog.vue'
import IdcSettingsDialog from '../../components/idc/IdcSettingsDialog.vue'
import IdcTable from '../../components/idc/IdcTable.vue'
import InstanceCreateDialog from '../../components/idc/InstanceCreateDialog.vue'
import InstanceDetailDialog from '../../components/idc/InstanceDetailDialog.vue'
import InstanceDisksDialog from '../../components/idc/InstanceDisksDialog.vue'
import InstanceEditDialog from '../../components/idc/InstanceEditDialog.vue'
import TransferDialog from '../../components/idc/TransferDialog.vue'
import ModuleHeader from '../../layout/ModuleHeader.vue'
import SubPageTabs from '../../layout/SubPageTabs.vue'
import BackupsDialog from '@thorn/shared/servers/BackupsDialog.vue'
import FirewallDialog from '@thorn/shared/servers/FirewallDialog.vue'
import RdnsDialog from '@thorn/shared/servers/RdnsDialog.vue'
import MetricsDialog from '@thorn/shared/servers/MetricsDialog.vue'
import PasswordDialog from '@thorn/shared/servers/PasswordDialog.vue'
import ReinstallDialog from '@thorn/shared/servers/ReinstallDialog.vue'
import RescueDialog from '@thorn/shared/servers/RescueDialog.vue'
import StateTag from '@thorn/shared/servers/StateTag.vue'
import FormField from '@thorn/ui/FormField.vue'
import RowActions, { type RowAction } from '@thorn/ui/RowActions.vue'
import Select from '@thorn/ui/Select.vue'
import { useAuth } from '@thorn/shared/useAuth'
import { useConfirm } from '@thorn/ui/useConfirm'
import { useDataTable } from '@thorn/ui/useDataTable'
import { useIdcPage } from '../../composables/useIdcPage'
import { useServerActions } from '@thorn/shared/useServerActions'
import { useI18n } from '@thorn/i18n'
import type {
    IdcAction,
    IdcAdminInstanceView,
    IdcClusterView,
    IdcFirewall,
    IdcImageView,
    IdcPoolView,
    IdcProductView,
    IdcSettings,
} from '@thorn/api/models'
import { idcApi } from '@thorn/api/idc'
import { formatBytes, formatDay } from '@thorn/shared/utils/format'
import { canAct, sizeText } from '@thorn/shared/utils/server'

/** 所有用户的云主机 */
const { hasPermission: can } = useAuth()
const { t } = useI18n()
const { confirm } = useConfirm()

const servers = ref<IdcAdminInstanceView[]>([])
const products = ref<IdcProductView[]>([])
const images = ref<IdcImageView[]>([])
const pools = ref<IdcPoolView[]>([])
const clusters = ref<IdcClusterView[]>([])
const { ready, busy, run, reload } = useIdcPage(async () => {
    const [s, p, i, o, c] = await Promise.all([
        idcApi.instances(),
        idcApi.products.list(),
        idcApi.images.list(),
        idcApi.pools.list(),
        idcApi.clusters.list(),
    ])
    pools.value = o
    clusters.value = c
    servers.value = s
    products.value = p
    images.value = i
})
const { sending, act, force, rescue } = useServerActions({ servers: () => servers.value, act: idcApi.act, reload })

const search = ref('')
const clusterId = ref(0)
const state = ref('all')
const STATES: { value: string; label: string; match: (s: IdcAdminInstanceView) => boolean }[] = [
    { value: 'all', label: '全部状态', match: () => true },
    { value: 'running', label: '运行中', match: (s) => s.status === 'active' && s.running },
    { value: 'stopped', label: '已关机', match: (s) => s.status === 'active' && !s.running && !s.suspended },
    { value: 'suspended', label: '到期或停用', match: (s) => s.suspended },
    { value: 'waiting', label: '开通中', match: (s) => s.status === 'waiting' || s.status === 'creating' },
    { value: 'failed', label: '开通失败', match: (s) => s.status === 'failed' },
    { value: 'abuse', label: '占用过高', match: (s) => s.abuse !== null },
    { value: 'missing', label: 'PVE 上找不到', match: (s) => s.missing },
    { value: 'drift', label: '和 PVE 不一致', match: (s) => s.drift.length > 0 },
]
const clusterOptions = computed(() => [
    { value: 0, label: '全部集群' },
    ...[...new Map(servers.value.map((s) => [s.cluster_id, s.cluster_name]))].map(([value, label]) => ({ value, label })),
])
const shown = computed(() => {
    const q = search.value.trim().toLowerCase()
    const { match } = STATES.find((s) => s.value === state.value)!
    return servers.value.filter(
        (s) =>
            match(s) &&
            (!clusterId.value || s.cluster_id === clusterId.value) &&
            [s.name, s.username, String(s.vmid ?? ''), ...s.ips].some((v) => v.toLowerCase().includes(q)),
    )
})
const { table, rows, total, pageIndex, pageCount, pageSize } = useDataTable<IdcAdminInstanceView>({
    data: () => shown.value,
    columns: [{ accessorKey: 'id' }],
    pageSize: 20,
})

// 弹窗记住编号，内容随列表刷新
const detailId = ref('')
const detail = computed(() => servers.value.find((s) => s.id === detailId.value) ?? null)
const watchingId = ref('')
const watching = computed(() => servers.value.find((s) => s.id === watchingId.value) ?? null)
const openId = ref<{ kind: 'addresses' | 'disks' | 'backups' | 'firewall' | 'rdns' | 'migrate' | 'rescue' | 'transfer'; id: string } | null>(null)
const opened = (kind: NonNullable<typeof openId.value>['kind']) =>
    openId.value?.kind === kind ? (servers.value.find((s) => s.id === openId.value?.id) ?? null) : null
const editing = ref<IdcAdminInstanceView | null>(null)
const reinstalling = ref<IdcAdminInstanceView | null>(null)
const changingPassword = ref<IdcAdminInstanceView | null>(null)
const retrying = ref<IdcAdminInstanceView | null>(null)
const retryImage = ref<number>()
const creating = ref(false)
const settingsOpen = ref(false)
const imagesFor = (s: IdcAdminInstanceView | null) =>
    images.value.filter((i) => s && i.enabled && i.container === s.container && i.min_disk_gb <= s.disk_gb)

/** 默认还用原来的系统；原来的已经删掉时换第一个 */
function openRetry(s: IdcAdminInstanceView) {
    const usable = imagesFor(s)
    retryImage.value = (usable.find((i) => i.id === s.image_id) ?? usable[0])?.id
    retrying.value = s
}

async function retry() {
    const s = retrying.value
    const image = retryImage.value
    if (s && image && (await run(() => idcApi.retry(s.id, image), '已重新开始开通'))) retrying.value = null
}

async function reinstall(action: IdcAction) {
    const s = reinstalling.value
    if (!s || action.kind !== 'reinstall') return
    if (await act(s, action)) reinstalling.value = null
}

async function setPassword(action: IdcAction) {
    if (changingPassword.value && (await act(changingPassword.value, action))) changingPassword.value = null
}

async function remove(s: IdcAdminInstanceView, forget: boolean) {
    const ok = await confirm({
        title: forget ? `只从面板移除「${s.name}」？` : `删除云主机「${s.name}」？`,
        body: forget
            ? 'PVE 上的虚拟机不会动，要自己去删；它占用的 IP 会马上放回池里。'
            : '虚拟机和硬盘上的数据（包括数据盘）会一起删除，无法恢复。',
        details: [
            { label: '用户', value: s.username },
            { label: 'IP', value: s.ips.join('、') || '—' },
            { label: '位置', value: [s.cluster_name, s.vmid && `VMID ${s.vmid}`].filter(Boolean).join(' · ') },
        ],
        action: forget ? '移除' : '删除',
        danger: true,
    })
    if (ok) await run(() => idcApi.removeInstance(s.id, forget), forget ? '已移除' : '已提交删除')
}

async function saveSettings(req: IdcSettings, rdns: { url: string; key: string }) {
    const save = async () => {
        await idcApi.saveRdns(rdns)
        await idcApi.saveSettings(req)
    }
    if (await run(save, '已保存')) settingsOpen.value = false
}

/** 手动限速，或者解除 */
async function slow(s: IdcAdminInstanceView, slowed: boolean) {
    const ok = await confirm({
        title: slowed ? `给「${s.name}」限速？` : `解除「${s.name}」的限速？`,
        body: slowed ? 'CPU 和带宽按设置里的数值限制，用户能看到已被限速。' : '恢复到产品的配置。还是占用过高的话会再次提醒。',
        details: [{ label: '用户', value: s.username }],
        action: slowed ? '限速' : '解除',
    })
    if (ok) await run(() => idcApi.slow(s.id, slowed), slowed ? '正在限速' : '正在解除')
}

async function startRescue(action: IdcAction) {
    const s = opened('rescue')
    if (s && (await act(s, action))) openId.value = null
}

async function transfer(username: string) {
    const s = opened('transfer')
    if (s && (await run(() => idcApi.transfer(s.id, username), '已过户'))) openId.value = null
}

async function resetTraffic(s: IdcAdminInstanceView) {
    const ok = await confirm({
        title: `重置「${s.name}」的本月流量？`,
        body: '已用流量从零算起，限速会解除。',
        details: [
            { label: '用户', value: s.username },
            { label: '已用', value: formatBytes(s.traffic_used) },
        ],
        action: '重置',
    })
    if (ok) await run(() => idcApi.resetTraffic(s.id), '已重置流量')
}

const node = ref<string>()
const otherNodes = (s: IdcAdminInstanceView) =>
    (clusters.value.find((c) => c.id === s.cluster_id)?.nodes ?? []).filter((n) => n.name !== s.node)
function openMigrate(s: IdcAdminInstanceView) {
    node.value = otherNodes(s).find((n) => n.online)?.name
    openId.value = { kind: 'migrate', id: s.id }
}
async function migrate() {
    const s = opened('migrate')
    const to = node.value
    if (s && to && (await run(() => idcApi.migrate(s.id, to), '已开始迁移'))) openId.value = null
}

async function saveFirewall(firewall: IdcFirewall) {
    const id = openId.value?.id
    if (id && (await run(() => idcApi.setFirewall(id, firewall), '已保存'))) openId.value = null
}

const openConsole = (s: IdcAdminInstanceView) =>
    window.open(`/admin/idc/instances/${s.id}/console`, '_blank', 'noopener')

function actionsFor(s: IdcAdminInstanceView): RowAction[] {
    const locked = !can('idc:update')
    const idle = canAct(s)
    const active = s.status === 'active'
    const stuck = s.status === 'failed' || s.missing
    const show = (kind: 'addresses' | 'disks' | 'backups' | 'firewall' | 'rdns') => () => {
        openId.value = { kind, id: s.id }
    }
    return [
        { label: '详情', onSelect: () => (detailId.value = s.id) },
        { label: '控制台', hidden: locked || !active || !s.running || s.suspended, onSelect: () => void openConsole(s) },
        { label: '监控', hidden: !active, onSelect: () => (watchingId.value = s.id) },
        { label: '编辑', hidden: locked || !active, onSelect: () => (editing.value = s) },
        {
            label: '重新开通',
            hidden: locked || !stuck,
            onSelect: () => openRetry(s),
        },
        { label: '开机', hidden: locked || !active || s.running, disabled: !idle, onSelect: () => void act(s, { kind: 'start' }) },
        { label: '关机', hidden: locked || !active || !s.running, disabled: !idle, onSelect: () => void act(s, { kind: 'shutdown' }) },
        { label: '重启', hidden: locked || !active || !s.running, disabled: !idle, onSelect: () => void act(s, { kind: 'reboot' }) },
        { label: '强制关机', hidden: locked || !active || !s.running, disabled: !idle, onSelect: () => void force(s, 'stop') },
        { label: '强制重启', hidden: locked || !active || !s.running, disabled: !idle, onSelect: () => void force(s, 'reset') },
        { label: '重置流量', hidden: locked || !active || !s.traffic_used, onSelect: () => void resetTraffic(s) },
        { label: '管理 IP', hidden: locked || !active, onSelect: show('addresses') },
        { label: '数据盘', hidden: locked || !active || s.container, onSelect: show('disks') },
        { label: '反向解析', hidden: locked || !active || !s.can.includes('rdns'), onSelect: show('rdns') },
        { label: '防火墙', hidden: locked || !active || !s.can.includes('firewall'), onSelect: show('firewall') },
        { label: '备份', hidden: locked || !active || !s.can.includes('backups'), onSelect: show('backups') },
        {
            label: s.rescue ? '退出救援模式' : '救援模式',
            hidden: locked || !active || !(s.rescue || s.isos.length || s.can.includes('rescue')),
            disabled: !idle,
            // 有光盘可选时先选一张
            onSelect: () => {
                if (!s.rescue && s.isos.length) openId.value = { kind: 'rescue', id: s.id }
                else void rescue(s)
            },
        },
        {
            label: '迁移到其他节点',
            hidden: locked || !active || s.missing || !otherNodes(s).length,
            disabled: s.job?.state === 'open',
            onSelect: () => openMigrate(s),
        },
        {
            label: s.slowed ? '解除限速' : '限速',
            hidden: locked || !active,
            onSelect: () => void slow(s, !s.slowed),
        },
        {
            label: '过户',
            hidden: locked || s.status === 'deleting',
            disabled: s.job?.state === 'open',
            onSelect: () => (openId.value = { kind: 'transfer', id: s.id }),
        },
        { label: '修改密码', hidden: locked || !active || s.container, disabled: !idle, onSelect: () => (changingPassword.value = s) },
        { label: '重装系统', hidden: locked || !active, disabled: !idle, onSelect: () => (reinstalling.value = s) },
        { label: '只从面板移除', danger: true, hidden: !can('idc:delete'), onSelect: () => void remove(s, true) },
        {
            label: '删除',
            danger: true,
            hidden: !can('idc:delete') || s.status === 'deleting',
            onSelect: () => void remove(s, false),
        },
    ]
}
</script>

<template>
    <div class="flex min-h-0 flex-1 flex-col">
        <ModuleHeader :title="t('nav.idc.instances')">
            <template #actions>
                <button
                    v-if="can('idc:update')"
                    type="button"
                    class="btn btn-sm h-9 min-h-9 border-base-300 bg-base-100 px-3.5 text-[13.5px] font-normal shadow-none"
                    @click="settingsOpen = true">
                    设置
                </button>
                <button
                    v-if="can('idc:create')"
                    type="button"
                    class="btn btn-primary btn-sm h-9 min-h-9 px-3.5 text-[13.5px]"
                    @click="creating = true">
                    + 开通云主机
                </button>
            </template>
        </ModuleHeader>
        <SubPageTabs module="idc" />

        <main class="page-shell flex flex-1 flex-col pt-4 pb-5">
            <IdcTable
                :columns="['名称', '用户', '配置', 'IP', '位置', '状态', '到期', '操作']"
                :ready="ready"
                :empty="shown.length === 0"
                :empty-text="servers.length ? '没有符合条件的云主机' : '还没有云主机'">
                <template #toolbar>
                    <div class="flex flex-wrap items-center gap-2.5 border-b border-base-300/60 px-4 py-3">
                        <input
                            v-model="search"
                            type="text"
                            class="input input-sm h-9 w-60 text-[13.5px]"
                            aria-label="搜索云主机"
                            placeholder="搜索名称 / 用户 / IP / VMID" />
                        <Select v-model="state" size="md" class="w-36" :options="STATES" />
                        <Select v-if="clusterOptions.length > 2" v-model="clusterId" size="md" class="w-40" :options="clusterOptions" />
                    </div>
                </template>
                <tr v-for="s in rows" :key="s.id" class="border-b border-base-300/40">
                    <td>
                        <button type="button" class="text-left font-medium hover:text-primary" @click="detailId = s.id">
                            {{ s.name }}
                        </button>
                        <div class="text-[12px] text-base-content/50">{{ s.product_name }}</div>
                    </td>
                    <td>{{ s.username }}</td>
                    <td class="num whitespace-nowrap">{{ sizeText(s) }}</td>
                    <td class="num">
                        <div v-for="ip in s.ips" :key="ip">{{ ip }}</div>
                    </td>
                    <td>
                        <span class="whitespace-nowrap">{{ s.cluster_name }}</span>
                        <div v-if="s.vmid" class="num text-[12px] text-base-content/50">
                            {{ [s.node, s.vmid].filter(Boolean).join(' · ') }}
                        </div>
                    </td>
                    <td>
                        <StateTag :server="s" />
                        <div v-if="!s.cluster_online" class="mt-1 text-[12px] text-error">集群离线</div>
                        <div v-else-if="s.note" class="mt-1 max-w-56 truncate text-[12px] text-error" :title="s.note">
                            {{ s.note }}
                        </div>
                        <div v-if="s.abuse" class="mt-1 text-[12px] whitespace-nowrap text-warning">
                            占用过高{{ s.slowed ? '，已限速' : '' }}
                        </div>
                        <div v-if="s.drift.length" class="mt-1 text-[12px] whitespace-nowrap text-warning">
                            和 PVE 不一致
                        </div>
                    </td>
                    <td class="whitespace-nowrap">
                        {{ s.hourly_cents !== null ? '按小时' : s.expires_at === null ? '永久' : formatDay(s.expires_at) }}
                    </td>
                    <td class="text-right"><RowActions :items="actionsFor(s)" /></td>
                </tr>
                <template #footer>
                    <TablePagination
                        v-if="total > 0"
                        v-model:page-size="pageSize"
                        :total="total"
                        :page-index="pageIndex"
                        :page-count="pageCount"
                        :can-prev="table.getCanPreviousPage()"
                        :can-next="table.getCanNextPage()"
                        @prev="table.previousPage()"
                        @next="table.nextPage()" />
                </template>
            </IdcTable>
        </main>

        <AddressesDialog :server="opened('addresses')" :pools="pools" :busy="busy" :run="run" @close="openId = null" />
        <InstanceDisksDialog :server="opened('disks')" :busy="busy" :run="run" @close="openId = null" />
        <BackupsDialog
            :server="opened('backups')"
            :sending="sending || busy"
            :act="(s, action) => act(s, action)"
            :cancel="idcApi.cancel"
            @close="openId = null"
            @options="(options) => void run(() => idcApi.setOptions(openId!.id, options), '已保存')" />
        <FirewallDialog :server="opened('firewall')" :sending="busy" @close="openId = null" @submit="saveFirewall" />
        <RdnsDialog
            :server="opened('rdns')"
            :save="(s, id, name) => run(() => idcApi.setRdns(s.id, id, name), '已保存')"
            @close="openId = null" />
        <IdcDialog
            :open="opened('migrate') !== null"
            :title="`迁移「${opened('migrate')?.name ?? ''}」`"
            action="迁移"
            width="max-w-sm"
            :busy="busy || !node"
            @close="openId = null"
            @submit="migrate">
            <FormField label="迁移到" required>
                <Select
                    v-model="node"
                    class="w-full"
                    placeholder="没有在线的节点"
                    :options="
                        (opened('migrate') ? otherNodes(opened('migrate')!) : [])
                            .filter((n) => n.online)
                            .map((n) => ({ value: n.name, label: n.name }))
                    " />
            </FormField>
            <p v-if="opened('migrate')?.container" class="text-[12.5px] text-warning">容器迁移时会重启</p>
        </IdcDialog>
        <RescueDialog :server="opened('rescue')" :sending="sending" @close="openId = null" @submit="startRescue" />
        <TransferDialog :server="opened('transfer')" :busy="busy" @close="openId = null" @submit="transfer" />
        <InstanceDetailDialog :server="detail" :busy="busy" :run="run" @close="detailId = ''" />
        <MetricsDialog :server="watching" :load="idcApi.metrics" @close="watchingId = ''" />
        <InstanceEditDialog
            :server="editing"
            :busy="busy"
            @close="editing = null"
            @submit="async (req) => (await run(() => idcApi.updateInstance(editing!.id, req), '已保存')) && (editing = null)" />
        <InstanceCreateDialog
            :open="creating"
            :products="products"
            :images="images"
            :busy="busy"
            @close="creating = false"
            @submit="async (req) => (await run(() => idcApi.createInstance(req), '已开始开通')) && (creating = false)" />
        <IdcSettingsDialog
            :open="settingsOpen"
            :busy="busy"
            @close="settingsOpen = false"
            @submit="saveSettings" />
        <IdcDialog
            :open="retrying !== null"
            :title="`重新开通「${retrying?.name ?? ''}」`"
            action="重新开通"
            width="max-w-sm"
            :busy="busy || !retryImage"
            @close="retrying = null"
            @submit="retry">
            <p v-if="retrying?.note" class="text-[12.5px] break-words text-error">{{ retrying.note }}</p>
            <FormField label="系统" required>
                <Select
                    v-model="retryImage"
                    class="w-full"
                    placeholder="没有可用的镜像"
                    :options="imagesFor(retrying).map((i) => ({ value: i.id, label: i.name }))" />
            </FormField>
        </IdcDialog>
        <ReinstallDialog
            :server="reinstalling"
            :images="imagesFor(reinstalling)"
            :sending="sending"
            @close="reinstalling = null"
            @submit="reinstall" />
        <PasswordDialog
            :server="changingPassword"
            :sending="sending"
            @close="changingPassword = null"
            @submit="setPassword" />
    </div>
</template>
