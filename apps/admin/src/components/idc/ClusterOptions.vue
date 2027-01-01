<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { idcApi } from '@thorn/api/idc'
import type { IdcClusterView, IdcIso, IdcPoolView, IdcPrivateRange } from '@thorn/api/models'
import FormField from '@thorn/ui/FormField.vue'
import NumberInput from '@thorn/ui/NumberInput.vue'
import Select from '@thorn/ui/Select.vue'

/** 集群里给用户用的光盘，和私有网络 */
const props = defineProps<{ cluster: IdcClusterView }>()
const isos = defineModel<IdcIso[]>('isos', { required: true })
const range = defineModel<IdcPrivateRange | null>('private', { required: true })

const NONE = '-'
const fileName = (id: string) => id.split('/').pop() ?? id
const uniq = (names: string[]) => [...new Set(names)].sort()
const files = computed(() =>
    uniq(props.cluster.inventory.isos.map((f) => f.id)).filter((id) => !isos.value.some((i) => i.id === id)),
)
const bridges = computed(() => [
    { value: NONE, label: '不开' },
    ...uniq([...props.cluster.inventory.bridges.map((b) => b.name), ...(range.value ? [range.value.bridge] : [])]).map(
        (name) => ({ value: name, label: name }),
    ),
])

/** 和私有网络同一个网桥、又没填 VLAN 的 IP 池 */
const pools = ref<IdcPoolView[]>([])
onMounted(async () => (pools.value = await idcApi.pools.list().catch(() => [])))
const untagged = computed(() =>
    pools.value
        .filter((p) => p.cluster_id === props.cluster.id && p.bridge === range.value?.bridge && p.vlan === null)
        .map((p) => `「${p.name}」`)
        .join('、'),
)

function pickBridge(bridge: string) {
    const { first_vlan = 2000, last_vlan = 2999 } = range.value ?? {}
    range.value = bridge === NONE ? null : { bridge, first_vlan, last_vlan }
}
const add = (id: string) =>
    (isos.value = [
        ...isos.value,
        {
            id,
            name: fileName(id)
                .replace(/\.(iso|img)$/i, '')
                .slice(0, 60),
        },
    ])
</script>

<template>
    <FormField label="用户可选的启动光盘" class="sm:col-span-2">
        <ul v-if="isos.length" class="mb-2 flex flex-col gap-2">
            <li v-for="(iso, i) in isos" :key="iso.id" class="flex items-center gap-2">
                <input
                    v-model="iso.name"
                    class="input input-sm min-w-0 flex-1"
                    maxlength="60"
                    :aria-label="`${fileName(iso.id)} 的名称`"
                    required />
                <span class="num w-44 truncate text-[12px] text-base-content/50" :title="iso.id">
                    {{ fileName(iso.id) }}
                </span>
                <button type="button" class="act !text-error" @click="isos = isos.filter((_, n) => n !== i)">
                    移除
                </button>
            </li>
        </ul>
        <Select
            v-if="files.length"
            :model-value="undefined"
            class="w-full"
            placeholder="+ 添加光盘"
            aria-label="添加光盘"
            :options="files.map((id) => ({ value: id, label: fileName(id) }))"
            @update:model-value="add(String($event))" />
        <p v-else-if="!isos.length" class="text-[12px] text-base-content/50">PVE 存储里没有光盘</p>
    </FormField>
    <FormField
        label="私有网络的网桥"
        class="sm:col-span-2"
        hint="每个用户占一个 VLAN。多节点时交换机要放行这段 VLAN，网桥在各节点要同名。">
        <div class="flex flex-wrap items-center gap-2">
            <Select
                :model-value="range?.bridge ?? NONE"
                class="min-w-32 flex-1"
                aria-label="网桥"
                :options="bridges"
                @update:model-value="pickBridge(String($event))" />
            <template v-if="range">
                <span class="text-[12px] text-base-content/50">VLAN</span>
                <NumberInput v-model="range.first_vlan" class="!w-24" :min="2" :max="4094" aria-label="第一个 VLAN" />
                <span class="text-base-content/50">~</span>
                <NumberInput
                    v-model="range.last_vlan"
                    class="!w-24"
                    :min="range.first_vlan || 2"
                    :max="4094"
                    aria-label="最后一个 VLAN" />
            </template>
        </div>
        <p v-if="untagged" class="mt-2 text-[12.5px] leading-relaxed text-warning">
            IP 池{{ untagged }}没填 VLAN，也用这个网桥。网桥没开 VLAN aware 时，客户能进入别人的内网：请打开它，或换一个网桥。
        </p>
    </FormField>
</template>
