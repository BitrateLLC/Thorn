<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import IdcDialog from '../../components/idc/IdcDialog.vue'
import IdcTable from '../../components/idc/IdcTable.vue'
import PoolAddresses from '../../components/idc/PoolAddresses.vue'
import ModuleHeader from '../../layout/ModuleHeader.vue'
import SubPageTabs from '../../layout/SubPageTabs.vue'
import FormField from '@thorn/ui/FormField.vue'
import NumberInput from '@thorn/ui/NumberInput.vue'
import RowActions from '@thorn/ui/RowActions.vue'
import Select from '@thorn/ui/Select.vue'
import { useAuth } from '@thorn/shared/useAuth'
import { useConfirm } from '@thorn/ui/useConfirm'
import { useIdcPage } from '../../composables/useIdcPage'
import { useToast } from '@thorn/ui/useToast'
import { useI18n } from '@thorn/i18n'
import type { IdcClusterView, IdcPoolView } from '@thorn/api/models'
import { idcApi } from '@thorn/api/idc'

/** IP 池：每个集群有哪些地址可以分给云主机 */
const { hasPermission: can } = useAuth()
const { t } = useI18n()
const { confirm } = useConfirm()
const { pushToast } = useToast()

const pools = ref<IdcPoolView[]>([])
const clusters = ref<IdcClusterView[]>([])
const { ready, busy, run, reload } = useIdcPage(async () => {
    const [p, c] = await Promise.all([idcApi.pools.list(), idcApi.clusters.list()])
    pools.value = p
    clusters.value = c
})
const clusterName = (id: number) => clusters.value.find((c) => c.id === id)?.name ?? ''

const blank = () => ({
    cluster_id: undefined as number | undefined,
    name: '',
    bridge: '',
    vlan: null as number | null,
    network: '',
    gateway: '',
    nameservers: '',
    addresses: '',
})
const form = reactive(blank())
/** undefined：没打开；null：新增 */
const editing = ref<IdcPoolView | null>()
const showing = ref<IdcPoolView | null>(null)

const bridges = computed(() => {
    const cluster = clusters.value.find((c) => c.id === form.cluster_id)
    const names = [...new Set(cluster?.inventory.bridges.map((b) => b.name))].sort()
    if (form.bridge && !names.includes(form.bridge)) names.unshift(form.bridge)
    return names.map((name) => ({ value: name, label: name }))
})

function open(pool: IdcPoolView | null) {
    Object.assign(form, blank(), { cluster_id: clusters.value[0]?.id })
    if (pool) {
        Object.assign(form, {
            cluster_id: pool.cluster_id,
            name: pool.name,
            bridge: pool.bridge,
            vlan: pool.vlan,
            network: pool.network ?? '',
            gateway: pool.gateway ?? '',
            nameservers: pool.nameservers.join(' '),
        })
    } else form.bridge = bridges.value[0]?.value ?? ''
    editing.value = pool
}

function pickCluster() {
    form.bridge = ''
    form.bridge = bridges.value[0]?.value ?? ''
}

async function save() {
    if (!form.cluster_id || !form.bridge) {
        pushToast('warning', form.cluster_id ? '请选择网桥' : '请先添加 PVE 集群')
        return
    }
    const id = editing.value?.id ?? null
    const req = {
        ...form,
        cluster_id: form.cluster_id,
        nameservers: form.nameservers.split(/[\s,，]+/).filter(Boolean),
    }
    if (await run(() => idcApi.pools.save(id, req), '已保存')) editing.value = undefined
}

async function remove(pool: IdcPoolView) {
    const ok = await confirm({ title: `删除 IP 池「${pool.name}」？`, action: '删除', danger: true })
    if (ok) await run(() => idcApi.pools.remove(pool.id), '已删除')
}
</script>

<template>
    <div class="flex min-h-0 flex-1 flex-col">
        <ModuleHeader :title="t('nav.idc.pools')">
            <template #actions>
                <button
                    v-if="can('idc:create')"
                    type="button"
                    class="btn btn-primary btn-sm h-9 min-h-9 px-3.5 text-[13.5px]"
                    @click="open(null)">
                    + 新增 IP 池
                </button>
            </template>
        </ModuleHeader>
        <SubPageTabs module="idc" />

        <main class="page-shell flex flex-1 flex-col pt-4 pb-5">
            <IdcTable
                :columns="['名称', '集群', '网段', '网关', '网桥', '已分配', '操作']"
                :ready="ready"
                :empty="pools.length === 0"
                empty-text="还没有 IP 池">
                <tr v-for="p in pools" :key="p.id" class="border-b border-base-300/40">
                    <td class="font-medium">{{ p.name }}</td>
                    <td>{{ clusterName(p.cluster_id) }}</td>
                    <td class="num">{{ p.network ?? '—' }}</td>
                    <td class="num">{{ p.gateway ?? '—' }}</td>
                    <td class="num">
                        {{ p.bridge }}<span v-if="p.vlan" class="text-base-content/50"> · VLAN {{ p.vlan }}</span>
                    </td>
                    <td>
                        <button
                            type="button"
                            class="num font-medium hover:underline"
                            :class="p.used >= p.total ? 'text-error' : 'text-primary'"
                            @click="showing = p">
                            {{ p.used }} / {{ p.total }}
                        </button>
                    </td>
                    <td class="text-right">
                        <RowActions
                            :items="[
                                { label: '查看地址', onSelect: () => (showing = p) },
                                { label: '编辑', hidden: !can('idc:update'), onSelect: () => open(p) },
                                { label: '删除', danger: true, hidden: !can('idc:delete'), onSelect: () => remove(p) },
                            ]" />
                    </td>
                </tr>
            </IdcTable>
        </main>

        <PoolAddresses :pool="showing" @close="showing = null" @changed="reload" />

        <IdcDialog
            :open="editing !== undefined"
            :title="editing ? `编辑 IP 池「${editing.name}」` : '新增 IP 池'"
            :busy="busy"
            @close="editing = undefined"
            @submit="save">
            <div class="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
                <FormField label="名称" for="pool-name" required>
                    <input
                        id="pool-name"
                        v-model="form.name"
                        class="input input-sm w-full"
                        maxlength="60"
                        placeholder="香港 IPv4"
                        data-autofocus
                        required />
                </FormField>
                <FormField label="集群" required>
                    <Select
                        v-model="form.cluster_id"
                        class="w-full"
                        :disabled="Boolean(editing)"
                        :options="clusters.map((c) => ({ value: c.id, label: c.name }))"
                        @update:model-value="pickCluster" />
                </FormField>
                <FormField label="网桥" for="pool-bridge" required>
                    <Select v-if="bridges.length" v-model="form.bridge" class="w-full" :options="bridges" />
                    <input
                        v-else
                        id="pool-bridge"
                        v-model="form.bridge"
                        class="input input-sm num w-full"
                        placeholder="vmbr0"
                        required />
                </FormField>
                <FormField label="VLAN" for="pool-vlan">
                    <NumberInput id="pool-vlan" v-model="form.vlan" :min="1" :max="4094" optional placeholder="无" />
                </FormField>
                <FormField label="网段" for="pool-network" required>
                    <input
                        id="pool-network"
                        v-model="form.network"
                        class="input input-sm num w-full"
                        placeholder="192.0.2.0/24"
                        required />
                </FormField>
                <FormField label="网关" for="pool-gateway">
                    <input
                        id="pool-gateway"
                        v-model="form.gateway"
                        class="input input-sm num w-full"
                        placeholder="192.0.2.1" />
                </FormField>
                <FormField label="DNS" for="pool-dns" class="sm:col-span-2">
                    <input
                        id="pool-dns"
                        v-model="form.nameservers"
                        class="input input-sm num w-full"
                        placeholder="1.1.1.1 8.8.8.8" />
                </FormField>
                <FormField v-if="!editing" label="可分配的地址" for="pool-addresses" class="sm:col-span-2" required>
                    <textarea
                        id="pool-addresses"
                        v-model="form.addresses"
                        class="textarea num w-full text-[12.5px]"
                        rows="3"
                        placeholder="192.0.2.10-192.0.2.50, 192.0.2.60"
                        required />
                </FormField>
            </div>
        </IdcDialog>
    </div>
</template>
