<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import ClusterOptions from '../../components/idc/ClusterOptions.vue'
import ConnectDialog from '../../components/idc/ConnectDialog.vue'
import FoundDialog from '../../components/idc/FoundDialog.vue'
import IdcDialog from '../../components/idc/IdcDialog.vue'
import TemplatesDialog from '../../components/idc/TemplatesDialog.vue'
import ModuleHeader from '../../layout/ModuleHeader.vue'
import SubPageTabs from '../../layout/SubPageTabs.vue'
import UsageBar from '@thorn/ui/UsageBar.vue'
import FormField from '@thorn/ui/FormField.vue'
import NumberInput from '@thorn/ui/NumberInput.vue'
import RowActions, { type RowAction } from '@thorn/ui/RowActions.vue'
import Select from '@thorn/ui/Select.vue'
import { useAuth } from '@thorn/shared/useAuth'
import { useConfirm } from '@thorn/ui/useConfirm'
import { useIdcPage } from '../../composables/useIdcPage'
import { useI18n } from '@thorn/i18n'
import type { IdcClusterView, SaveIdcClusterReq } from '@thorn/api/models'
import { idcApi } from '@thorn/api/idc'
import { formatBytes, formatTimeAgo, formatUptime } from '@thorn/shared/utils/format'
import { TONE_CLASS } from '@thorn/shared/utils/server'

/** PVE 集群：接入、节点与存储的用量 */
const { hasPermission: can } = useAuth()
const { t } = useI18n()
const { confirm } = useConfirm()

const clusters = ref<IdcClusterView[]>([])
const { ready, busy, run } = useIdcPage(async () => {
    clusters.value = await idcApi.clusters.list()
})

const blank = (): SaveIdcClusterReq => ({
    name: '',
    region: '',
    next_vmid: 10000,
    memory_percent: 100,
    disk_percent: 100,
    backup_storage: null,
    rescue_iso: null,
    isos: [],
    private: null,
})
const form = reactive(blank())
/** undefined：没打开；null：新增 */
const editing = ref<IdcClusterView | null>()
const connectingId = ref<number | null>(null)
const connecting = computed(() => clusters.value.find((c) => c.id === connectingId.value) ?? null)

/** 模板，和 PVE 里面板没有的机器 */
const opened = ref<{ kind: 'templates' | 'found'; id: number } | null>(null)
const target = (kind: 'templates' | 'found') =>
    opened.value?.kind === kind ? (clusters.value.find((c) => c.id === opened.value?.id) ?? null) : null

function open(cluster: IdcClusterView | null) {
    Object.assign(form, blank())
    if (cluster) {
        const { name, region, next_vmid, memory_percent, disk_percent, backup_storage, rescue_iso } = cluster
        Object.assign(form, {
            name,
            region,
            next_vmid,
            memory_percent,
            disk_percent,
            backup_storage: backup_storage ?? NONE,
            rescue_iso: rescue_iso ?? NONE,
            isos: cluster.isos.map((i) => ({ ...i })),
            private: cluster.private && { ...cluster.private },
        })
    }
    editing.value = cluster
}

/** 下拉框里的「不开」 */
const NONE = '-'
const choices = (current: string | null, names: string[], label = (name: string) => name) => [
    { value: NONE, label: '不开' },
    ...[...new Set([...names, ...(current && current !== NONE ? [current] : [])])]
        .sort()
        .map((name) => ({ value: name, label: label(name) })),
]
const backupOptions = computed(() =>
    choices(form.backup_storage, editing.value?.inventory.backup_storages.map((s) => s.name) ?? []),
)
const isoOptions = computed(() =>
    choices(form.rescue_iso, editing.value?.inventory.isos.map((f) => f.id) ?? [], (id) => id.split('/').pop() ?? id),
)

async function upgrade(cluster: IdcClusterView) {
    const ok = await confirm({
        title: `把「${cluster.name}」的 Orris 升级到 ${cluster.update}？`,
        body: '升级时面板会短暂连不上这个集群，云主机不受影响。',
        action: '升级',
    })
    if (ok) await run(() => idcApi.upgradeAgent(cluster.id), '已开始升级')
}

async function save() {
    const known = new Set(clusters.value.map((c) => c.id))
    const id = editing.value?.id ?? null
    const chosen = (value: string | null) => (value === NONE ? null : value)
    const req = { ...form, backup_storage: chosen(form.backup_storage), rescue_iso: chosen(form.rescue_iso) }
    if (!(await run(() => idcApi.clusters.save(id, req), '已保存'))) return
    editing.value = undefined
    // 新增后马上给出接入配置
    if (id === null) connectingId.value = clusters.value.find((c) => !known.has(c.id))?.id ?? null
}

async function remove(cluster: IdcClusterView) {
    const ok = await confirm({ title: `删除集群「${cluster.name}」？`, action: '删除', danger: true })
    if (ok) await run(() => idcApi.clusters.remove(cluster.id), '已删除')
}

const restOf = (c: IdcClusterView, node: string) => c.resting.find((r) => r.node === node)
async function empty(c: IdcClusterView, node: string) {
    const ok = await confirm({
        title: `把「${node}」上的云主机都迁走？`,
        body: '一台一台迁到其他节点，期间不再往这里开通。虚拟机不用关机，容器会重启；用本地存储时要复制整块硬盘，比较慢。',
        action: '开始迁移',
    })
    if (ok) await run(() => idcApi.restNode(c.id, node, true, true), '已开始迁移')
}
function nodeActions(c: IdcClusterView, node: string): RowAction[] {
    const rest = restOf(c, node)
    const locked = !can('idc:update')
    const set = (resting: boolean, done: string) => () => void run(() => idcApi.restNode(c.id, node, resting), done)
    return [
        { label: '停止开通新机', hidden: locked || Boolean(rest), onSelect: set(true, '不再往这个节点开通') },
        {
            label: rest?.stuck.length ? '重试没迁走的' : '迁走全部云主机',
            hidden: locked || c.nodes.length < 2 || rest?.left === 0 || Boolean(rest?.emptying && !rest.stuck.length),
            onSelect: () => void empty(c, node),
        },
        { label: '停止迁移', hidden: locked || !rest?.emptying, onSelect: set(true, '剩下的不再迁移') },
        { label: '结束维护', hidden: locked || !rest, onSelect: set(false, '节点已恢复使用') },
    ]
}

const share = (used: number, total: number) => (total > 0 ? (used / total) * 100 : null)
/** 共享存储每个节点都会报一次，只显示一份 */
function storages(cluster: IdcClusterView) {
    const shared = new Set(cluster.inventory.storages.filter((s) => s.shared).map((s) => s.name))
    const seen = new Set<string>()
    return cluster.storages.flatMap((s) => {
        const label = shared.has(s.name) ? s.name : `${s.node} · ${s.name}`
        if (seen.has(label)) return []
        seen.add(label)
        return [{ ...s, label }]
    })
}
</script>

<template>
    <div class="flex min-h-0 flex-1 flex-col">
        <ModuleHeader :title="t('nav.idc.clusters')">
            <template #actions>
                <button
                    v-if="clusters.length"
                    type="button"
                    class="btn btn-sm h-9 min-h-9 border-base-300 bg-base-100 px-3.5 text-[13.5px] font-normal shadow-none"
                    :disabled="busy"
                    @click="run(() => idcApi.checkReleases(), '已检查 Orris 更新')">
                    检查更新
                </button>
                <button
                    v-if="can('idc:create')"
                    type="button"
                    class="btn btn-primary btn-sm h-9 min-h-9 px-3.5 text-[13.5px]"
                    @click="open(null)">
                    + 新增集群
                </button>
            </template>
        </ModuleHeader>
        <SubPageTabs module="idc" />

        <main class="page-shell flex flex-1 flex-col gap-4 pt-4 pb-5">
            <div v-if="!ready" class="panel flex justify-center py-14">
                <span class="loading loading-spinner loading-sm text-base-content/40" />
            </div>
            <div v-else-if="clusters.length === 0" class="panel py-14 text-center text-[13px] text-base-content/55">
                还没有 PVE 集群
            </div>

            <section v-for="c in clusters" :key="c.id" class="panel">
                <header class="flex flex-wrap items-center gap-x-3 gap-y-2 px-5 py-4">
                    <h2 class="text-[15px] font-semibold">{{ c.name }}</h2>
                    <span
                        class="rounded-full px-2.5 py-0.5 text-[12px] font-medium"
                        :class="TONE_CLASS[c.online ? 'success' : c.last_seen_at ? 'error' : 'muted']">
                        {{ c.online ? '在线' : c.last_seen_at ? `${formatTimeAgo(c.last_seen_at)}离线` : '等待接入' }}
                    </span>
                    <span
                        v-if="c.firewall_enabled === false"
                        class="rounded-full px-2.5 py-0.5 text-[12px] font-medium"
                        :class="TONE_CLASS.warning"
                        title="PVE 数据中心防火墙没有打开，云主机可以冒用别人的 IP">
                        防火墙未开启
                    </span>
                    <span
                        v-if="c.upgrade"
                        class="flex items-center gap-1.5 rounded-full px-2.5 py-0.5 text-[12px] font-medium"
                        :class="TONE_CLASS[c.upgrade.stuck ? 'error' : 'warning']">
                        <span v-if="!c.upgrade.stuck" class="loading loading-spinner h-3 w-3" aria-hidden="true" />
                        {{ c.upgrade.stuck ? `升级到 ${c.upgrade.version} 没有完成` : `正在升级到 ${c.upgrade.version}` }}
                    </span>
                    <div class="ml-auto flex items-center gap-2">
                        <button
                            v-if="c.update && c.online && (!c.upgrade || c.upgrade.stuck) && can('idc:update')"
                            type="button"
                            class="act !text-primary"
                            :disabled="busy"
                            @click="upgrade(c)">
                            升级到 {{ c.update }}
                        </button>
                        <button type="button" class="act !text-primary" @click="connectingId = c.id">接入配置</button>
                        <RowActions
                            :items="[
                                { label: '编辑', hidden: !can('idc:update'), onSelect: () => open(c) },
                                { label: '模板', onSelect: () => (opened = { kind: 'templates', id: c.id }) },
                                {
                                    label: '接管和清理',
                                    hidden: !can('idc:update') || !c.features.includes('adopt'),
                                    disabled: !c.online,
                                    onSelect: () => (opened = { kind: 'found', id: c.id }),
                                },
                                { label: '删除', danger: true, hidden: !can('idc:delete'), onSelect: () => remove(c) },
                            ]" />
                    </div>
                    <dl class="flex w-full flex-wrap gap-x-6 gap-y-1 text-[12.5px]">
                        <div
                            v-for="f in [
                                { label: '地区', value: c.region },
                                { label: '云主机', value: `${c.instances} 台` },
                                { label: 'PVE', value: c.pve_version },
                                { label: 'Orris', value: c.agent_version },
                            ].filter((f) => f.value)"
                            :key="f.label"
                            class="flex gap-1.5">
                            <dt class="text-base-content/50">{{ f.label }}</dt>
                            <dd class="num">{{ f.value }}</dd>
                        </div>
                    </dl>
                </header>

                <ul v-if="c.nodes.length" class="border-t border-base-300/60">
                    <li
                        v-for="n in c.nodes"
                        :key="n.name"
                        class="grid grid-cols-1 items-center gap-x-8 gap-y-3 border-b border-base-300/40 px-5 py-3.5 last:border-b-0 md:grid-cols-[10rem_1fr_1fr_2rem]">
                        <div class="min-w-0">
                            <div class="flex items-center gap-2 text-[13.5px] font-medium">
                                <span class="dot" :class="n.online ? 'dot-live' : 'dot-error'" />
                                <span class="truncate">{{ n.name }}</span>
                            </div>
                            <div class="num mt-0.5 text-[12px] text-base-content/50">
                                {{ n.online ? `运行 ${formatUptime(n.uptime_secs)}` : '离线' }}
                            </div>
                        </div>
                        <UsageBar label="CPU" :detail="`${n.cpus} 核`" :pct="n.cpu * 100" />
                        <UsageBar
                            label="内存"
                            :detail="`${formatBytes(n.memory_used)} / ${formatBytes(n.memory_total)}`"
                            :pct="share(n.memory_used, n.memory_total)" />
                        <RowActions :items="nodeActions(c, n.name)" :label="`${n.name} 的操作`" />
                        <div v-if="restOf(c, n.name)" class="text-[12.5px] md:col-span-4">
                            <p class="text-warning">
                                维护中，不开通新的云主机。{{
                                    restOf(c, n.name)!.left === 0
                                        ? '上面已经没有云主机。'
                                        : restOf(c, n.name)!.left > restOf(c, n.name)!.stuck.length && restOf(c, n.name)!.emptying
                                          ? `正在迁走，还剩 ${restOf(c, n.name)!.left} 台。`
                                          : `上面还有 ${restOf(c, n.name)!.left} 台。`
                                }}
                            </p>
                            <p v-for="s in restOf(c, n.name)!.stuck" :key="s.id" class="mt-1 break-words text-error">
                                {{ s.name }} 没有迁走：{{ s.why }}
                            </p>
                        </div>
                    </li>
                </ul>
                <div
                    v-if="c.storages.length"
                    class="grid grid-cols-1 gap-x-8 gap-y-4 border-t border-base-300/60 px-5 py-4 sm:grid-cols-2 lg:grid-cols-3">
                    <UsageBar
                        v-for="s in storages(c)"
                        :key="s.label"
                        :label="s.label"
                        :detail="`${formatBytes(s.used)} / ${formatBytes(s.total)}`"
                        :pct="share(s.used, s.total)" />
                </div>
            </section>
        </main>

        <ConnectDialog
            :cluster="connecting"
            :busy="busy"
            @close="connectingId = null"
            @rotate="connecting && run(() => idcApi.rotateToken(connecting!.id), '已换新密钥')" />

        <TemplatesDialog :cluster="target('templates')" :busy="busy" :run="run" @close="opened = null" />
        <FoundDialog :cluster="target('found')" :busy="busy" :run="run" @close="opened = null" />
        <IdcDialog
            :open="editing !== undefined"
            :title="editing ? `编辑集群「${editing.name}」` : '新增集群'"
            :busy="busy"
            width="max-w-lg"
            @close="editing = undefined"
            @submit="save">
            <div class="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
                <FormField label="名称" for="cluster-name" required>
                    <input
                        id="cluster-name"
                        v-model="form.name"
                        class="input input-sm w-full"
                        maxlength="60"
                        data-autofocus
                        required />
                </FormField>
                <FormField label="地区" for="cluster-region" required>
                    <input
                        id="cluster-region"
                        v-model="form.region"
                        class="input input-sm w-full"
                        maxlength="60"
                        placeholder="香港"
                        required />
                </FormField>
                <FormField label="起始 VMID" for="cluster-vmid" required>
                    <NumberInput id="cluster-vmid" v-model="form.next_vmid" :min="100" />
                </FormField>
                <FormField label="内存可分配比例" for="cluster-memory" required>
                    <NumberInput id="cluster-memory" v-model="form.memory_percent" :min="10" :max="1000" unit="%" />
                </FormField>
                <FormField label="硬盘可分配比例" for="cluster-disk" required>
                    <NumberInput id="cluster-disk" v-model="form.disk_percent" :min="10" :max="1000" unit="%" />
                </FormField>
                <template v-if="editing">
                    <FormField label="备份存储">
                        <Select :model-value="form.backup_storage ?? NONE" class="w-full" :options="backupOptions" @update:model-value="form.backup_storage = String($event)" />
                    </FormField>
                    <FormField label="救援光盘" class="sm:col-span-2">
                        <Select :model-value="form.rescue_iso ?? NONE" class="w-full" :options="isoOptions" @update:model-value="form.rescue_iso = String($event)" />
                    </FormField>
                    <ClusterOptions v-model:isos="form.isos" v-model:private="form.private" :cluster="editing" />
                </template>
            </div>
        </IdcDialog>
    </div>
</template>
