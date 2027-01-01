<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import type {
    AdoptIdcMachineReq,
    IdcClusterView,
    IdcFoundMachine,
    IdcFoundView,
    IdcImageView,
    IdcLeftBackups,
    IdcPoolView,
    IdcProductView,
} from '@thorn/api/models'
import { idcApi } from '@thorn/api/idc'
import { useAuth } from '@thorn/shared/useAuth'
import { useConfirm } from '@thorn/ui/useConfirm'
import ModalShell from '@thorn/ui/ModalShell.vue'
import { formatBytes, formatDay } from '@thorn/shared/utils/format'
import { diskText, memoryText } from '@thorn/shared/utils/server'
import AdoptDialog from './AdoptDialog.vue'
import ChoreList from './ChoreList.vue'
import { useChores } from './useChores'

/** PVE 里有、面板里没有的：手动建的机器可以接管，云主机留下的机器和备份可以清掉 */
const props = defineProps<{
    cluster: IdcClusterView | null
    busy: boolean
    run: (action: () => Promise<unknown>, done: string) => Promise<boolean>
}>()
const emit = defineEmits<{ (e: 'close'): void }>()

const { hasPermission: can } = useAuth()
const { confirm } = useConfirm()

const found = ref<IdcFoundView | null>(null)
const loading = ref(false)
const problem = ref('')
const products = ref<IdcProductView[]>([])
const images = ref<IdcImageView[]>([])
const pools = ref<IdcPoolView[]>([])
const adopting = ref<IdcFoundMachine | null>(null)
const chores = useChores(
    () => props.cluster,
    () => void look(),
)

async function look() {
    const id = props.cluster?.id
    if (!id || loading.value) return
    loading.value = true
    problem.value = ''
    try {
        const [f, p, i, o] = await Promise.all([
            idcApi.found(id),
            idcApi.products.list(),
            idcApi.images.list(),
            idcApi.pools.list(),
        ])
        if (props.cluster?.id !== id) return
        found.value = f
        products.value = p.filter((x) => x.cluster_id === id)
        images.value = i
        pools.value = o.filter((x) => x.cluster_id === id)
    } catch (err) {
        problem.value = err instanceof Error ? err.message : String(err)
    } finally {
        loading.value = false
        // 读的时候换了集群
        if (props.cluster && props.cluster.id !== id) void look()
    }
}
watch(
    () => props.cluster?.id,
    (id) => {
        found.value = null
        adopting.value = null
        if (id) void look()
    },
    { immediate: true },
)

const byHand = computed(() => found.value?.machines.filter((m) => !m.instance) ?? [])
const left = computed(() => found.value?.machines.filter((m) => m.instance) ?? [])
const nothing = computed(() => found.value && !found.value.machines.length && !found.value.backups.length)

const OBSTACLE: Record<NonNullable<IdcFoundMachine['obstacle']>, string> = {
    locked: 'PVE 正在操作这台机器',
    no_disk: '没有启动硬盘',
    no_card: '没有网卡',
    many_cards: '有多块网卡',
    disks: '硬盘的接法不支持',
    privileged: '是特权容器',
    unknown: '读不到配置',
}
const why = (m: IdcFoundMachine) =>
    m.unfinished ? '没有装完' : m.obstacle ? `不能接管：${OBSTACLE[m.obstacle]}` : ''
const details = (m: IdcFoundMachine) =>
    [
        m.node,
        `VMID ${m.vmid}`,
        `${m.cores} 核`,
        memoryText(m.memory_mb),
        [m.disk_gb, ...m.more_disks_gb].map(diskText).join(' + '),
        m.known_addresses.map((a) => a.address).join('、'),
    ]
        .filter(Boolean)
        .join(' · ')

async function adopt(req: AdoptIdcMachineReq) {
    const id = props.cluster!.id
    if (await props.run(() => idcApi.adopt(id, req), '已开始接管')) {
        adopting.value = null
        void look()
    }
}
async function destroy(m: IdcFoundMachine) {
    const ok = await confirm({
        title: `从 PVE 删除「${m.name}」？`,
        body: '机器和硬盘上的数据会一起删除，无法恢复。',
        details: [
            { label: '位置', value: `${m.node} · VMID ${m.vmid}` },
            { label: '状态', value: m.running ? '运行中' : '已关机' },
            { label: '原编号', value: m.instance?.slice(0, 8) ?? '—' },
        ],
        action: '删除',
        danger: true,
    })
    if (ok) await props.run(() => idcApi.destroyLeft(props.cluster!.id, m.vmid), '已开始删除')
}
async function clear(b: IdcLeftBackups) {
    const ok = await confirm({
        title: `删除这 ${b.count} 个备份？`,
        body: '它们的云主机已经不在了。删除后无法恢复。',
        details: [
            { label: '原 VMID', value: String(b.vmid) },
            { label: '原编号', value: b.instance.slice(0, 8) },
            { label: '大小', value: formatBytes(b.bytes) },
            { label: '最近一个', value: formatDay(b.latest) },
        ],
        action: '删除',
        danger: true,
    })
    if (ok) await props.run(() => idcApi.clearBackups(props.cluster!.id, b.instance, b.vmid), '已开始删除')
}
</script>

<template>
    <ModalShell
        :open="cluster !== null && adopting === null"
        :title="`「${cluster?.name ?? ''}」里面板没有的机器`"
        width="max-w-2xl"
        body-class="flex flex-col gap-5 p-5"
        @close="emit('close')">
        <template #head-actions>
            <button type="button" class="act !text-primary" :disabled="loading" @click="look">重新查找</button>
        </template>
        <p v-if="problem" class="text-[13px] text-error">{{ problem }}</p>
        <div v-if="loading && !found" class="flex items-center justify-center gap-2.5 py-10 text-[13px] text-base-content/55">
            <span class="loading loading-spinner loading-sm" />
            正在查找
        </div>
        <template v-if="found">
            <p v-if="found.unseen.length" class="rounded-md bg-warning/10 px-3.5 py-2.5 text-[12.5px] text-warning">
                存储 {{ found.unseen.join('、') }} 没有应答，上面的备份没有列出来。
            </p>
            <p v-if="nothing" class="py-8 text-center text-[13px] text-base-content/50">PVE 里的机器都在面板里</p>

            <section
                v-for="group in [
                    { title: '手动创建的机器', list: byHand },
                    { title: '云主机留下的机器', list: left },
                ].filter((g) => g.list.length)"
                :key="group.title">
                <h3 class="mb-1 text-[13px] font-semibold">{{ group.title }}</h3>
                <ul class="divide-y divide-base-300/50 text-[13px]">
                    <li v-for="m in group.list" :key="m.vmid" class="flex min-h-14 items-center gap-3 py-2">
                        <div class="min-w-0 flex-1">
                            <div class="flex flex-wrap items-center gap-2">
                                <span class="dot" :class="m.running && 'dot-live'" :title="m.running ? '运行中' : '已关机'" />
                                <span class="font-medium break-all">{{ m.name || `VMID ${m.vmid}` }}</span>
                                <span v-if="m.container" class="text-[12px] text-base-content/50">容器</span>
                                <span v-if="why(m)" class="text-[12px] text-warning">{{ why(m) }}</span>
                            </div>
                            <div class="num mt-0.5 text-[12px] break-words text-base-content/50">{{ details(m) }}</div>
                        </div>
                        <button
                            v-if="!why(m) && can('idc:create')"
                            type="button"
                            class="act !text-primary"
                            :disabled="busy"
                            @click="adopting = m">
                            接管
                        </button>
                        <button
                            v-if="m.instance && can('idc:delete')"
                            type="button"
                            class="act !text-error"
                            :disabled="busy"
                            @click="destroy(m)">
                            删除
                        </button>
                    </li>
                </ul>
            </section>

            <section v-if="found.backups.length">
                <h3 class="mb-1 text-[13px] font-semibold">云主机留下的备份</h3>
                <ul class="divide-y divide-base-300/50 text-[13px]">
                    <li v-for="b in found.backups" :key="b.instance" class="flex min-h-14 items-center gap-3 py-2">
                        <div class="min-w-0 flex-1">
                            <span class="num font-medium">
                                VMID {{ b.vmid }} 的 {{ b.count }} 个备份，共 {{ formatBytes(b.bytes) }}
                            </span>
                            <div class="num mt-0.5 truncate text-[12px] text-base-content/50">
                                最近 {{ formatDay(b.latest) }} · {{ b.instance }}
                            </div>
                        </div>
                        <button
                            v-if="can('idc:delete')"
                            type="button"
                            class="act !text-error"
                            :disabled="busy"
                            @click="clear(b)">
                            删除
                        </button>
                    </li>
                </ul>
            </section>
        </template>
        <ChoreList :chores="chores.filter((c) => !c.kind.endsWith('_template'))" />
    </ModalShell>
    <AdoptDialog
        :machine="adopting"
        :products="products"
        :images="images"
        :pools="pools"
        :busy="busy"
        @close="adopting = null"
        @submit="adopt" />
</template>
