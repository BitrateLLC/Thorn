<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import IdcDialog from '../../components/idc/IdcDialog.vue'
import IdcTable from '../../components/idc/IdcTable.vue'
import NatScriptDialog from '../../components/idc/NatScriptDialog.vue'
import PoolAddresses from '../../components/idc/PoolAddresses.vue'
import ModuleHeader from '../../layout/ModuleHeader.vue'
import SubPageTabs from '../../layout/SubPageTabs.vue'
import FormField from '@thorn/ui/FormField.vue'
import NumberInput from '@thorn/ui/NumberInput.vue'
import RowActions from '@thorn/ui/RowActions.vue'
import Select from '@thorn/ui/Select.vue'
import Switch from '@thorn/ui/Switch.vue'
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
    shared: false,
    natIp: '',
    natFirst: 20000 as number | null,
    natPorts: 20 as number | null,
})
const form = reactive(blank())
/** undefined：没打开；null：新增 */
const editing = ref<IdcPoolView | null>()
const showing = ref<IdcPoolView | null>(null)
const scripting = ref<IdcPoolView | null>(null)

const bridges = computed(() => {
    const cluster = clusters.value.find((c) => c.id === form.cluster_id)
    const names = [...new Set(cluster?.inventory.bridges.map((b) => b.name))].sort()
    if (form.bridge && !names.includes(form.bridge)) names.unshift(form.bridge)
    return names.map((name) => ({ value: name, label: name }))
})

/** 和私有网络同一个网桥，又没填 VLAN */
const exposed = computed(() => {
    const cluster = clusters.value.find((c) => c.id === form.cluster_id)
    return form.vlan === null && Boolean(form.bridge) && cluster?.private?.bridge === form.bridge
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
            ...(pool.nat && {
                shared: true,
                natIp: pool.nat.ip,
                natFirst: pool.nat.first_port,
                natPorts: pool.nat.ports,
            }),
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
    const { shared, natIp, natFirst, natPorts, ...rest } = form
    const req = {
        ...rest,
        cluster_id: form.cluster_id,
        nat: shared ? { ip: natIp.trim(), first_port: natFirst ?? 0, ports: natPorts ?? 0 } : null,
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
                    <td class="num">
                        {{ p.network ?? '—' }}
                        <div v-if="p.nat" class="text-[12px] text-base-content/50">共享 {{ p.nat.ip }}</div>
                    </td>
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
                                { label: '端口转发脚本', hidden: !p.nat, onSelect: () => (scripting = p) },
                                { label: '编辑', hidden: !can('idc:update'), onSelect: () => open(p) },
                                { label: '删除', danger: true, hidden: !can('idc:delete'), onSelect: () => remove(p) },
                            ]" />
                    </td>
                </tr>
            </IdcTable>
        </main>

        <NatScriptDialog :pool="scripting" @close="scripting = null" />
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
                <p v-if="exposed" class="text-[12.5px] leading-relaxed text-warning sm:col-span-2">
                    私有网络也用这个网桥。网桥没开 VLAN aware 时，客户能进入别人的内网：请打开它、填 VLAN，或换一个网桥。
                </p>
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
            <section v-if="!form.network.includes(':')" class="border-t border-base-300/60 pt-4">
                <label class="flex w-fit cursor-pointer items-center gap-2 text-[12.5px]">
                    <Switch v-model="form.shared" size="xs" label="共享一个公网 IP" />
                    共享一个公网 IP，每台分一段端口（NAT）
                </label>
                <div v-if="form.shared" class="mt-3.5 grid grid-cols-1 gap-3.5 sm:grid-cols-3">
                    <FormField label="公网 IP" for="pool-nat-ip" required>
                        <input
                            id="pool-nat-ip"
                            v-model="form.natIp"
                            class="input input-sm num w-full"
                            placeholder="203.0.113.5"
                            required />
                    </FormField>
                    <FormField label="起始端口" for="pool-nat-first" required>
                        <NumberInput id="pool-nat-first" v-model="form.natFirst" :min="1024" :max="65000" />
                    </FormField>
                    <FormField label="每台端口数" for="pool-nat-ports" required>
                        <NumberInput id="pool-nat-ports" v-model="form.natPorts" :min="3" :max="1000" unit="个" />
                    </FormField>
                </div>
            </section>
        </IdcDialog>
    </div>
</template>
