<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import ConnectDialog from '../../components/idc/ConnectDialog.vue'
import IdcDialog from '../../components/idc/IdcDialog.vue'
import ModuleHeader from '../../layout/ModuleHeader.vue'
import SubPageTabs from '../../layout/SubPageTabs.vue'
import UsageBar from '@thorn/ui/UsageBar.vue'
import FormField from '@thorn/ui/FormField.vue'
import NumberInput from '@thorn/ui/NumberInput.vue'
import RowActions from '@thorn/ui/RowActions.vue'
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

const blank = (): SaveIdcClusterReq => ({ name: '', region: '', next_vmid: 10000, memory_percent: 100 })
const form = reactive(blank())
/** undefined：没打开；null：新增 */
const editing = ref<IdcClusterView | null>()
const connectingId = ref<number | null>(null)
const connecting = computed(() => clusters.value.find((c) => c.id === connectingId.value) ?? null)

function open(cluster: IdcClusterView | null) {
    Object.assign(form, blank())
    if (cluster) {
        const { name, region, next_vmid, memory_percent } = cluster
        Object.assign(form, { name, region, next_vmid, memory_percent })
    }
    editing.value = cluster
}

async function save() {
    const known = new Set(clusters.value.map((c) => c.id))
    const id = editing.value?.id ?? null
    if (!(await run(() => idcApi.clusters.save(id, { ...form }), '已保存'))) return
    editing.value = undefined
    // 新增后马上给出接入配置
    if (id === null) connectingId.value = clusters.value.find((c) => !known.has(c.id))?.id ?? null
}

async function remove(cluster: IdcClusterView) {
    const ok = await confirm({ title: `删除集群「${cluster.name}」？`, action: '删除', danger: true })
    if (ok) await run(() => idcApi.clusters.remove(cluster.id), '已删除')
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
                    <div class="ml-auto flex items-center gap-2">
                        <button type="button" class="act !text-primary" @click="connectingId = c.id">接入配置</button>
                        <RowActions
                            :items="[
                                { label: '编辑', hidden: !can('idc:update'), onSelect: () => open(c) },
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
                        class="grid grid-cols-1 items-center gap-x-8 gap-y-3 border-b border-base-300/40 px-5 py-3.5 last:border-b-0 md:grid-cols-[10rem_1fr_1fr]">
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
            </div>
        </IdcDialog>
    </div>
</template>
