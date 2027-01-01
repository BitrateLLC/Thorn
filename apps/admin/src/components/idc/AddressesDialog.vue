<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useConfirm } from '@thorn/ui/useConfirm'
import type { IdcAddressView, IdcAdminInstanceView, IdcInstanceAddress, IdcPoolView } from '@thorn/api/models'
import { idcApi } from '@thorn/api/idc'
import { formatPrice } from '@thorn/shared/utils/price'
import ModalShell from '@thorn/ui/ModalShell.vue'
import NumberInput from '@thorn/ui/NumberInput.vue'
import Switch from '@thorn/ui/Switch.vue'
import Select from '@thorn/ui/Select.vue'

/** 一台云主机的 IP：附加、更换、移除 */
const props = defineProps<{
    server: IdcAdminInstanceView | null
    pools: IdcPoolView[]
    busy: boolean
    run: (action: () => Promise<unknown>, done: string) => Promise<boolean>
}>()
const emit = defineEmits<{ (e: 'close'): void }>()

const { confirm } = useConfirm()
/** 自动分配下一个空闲的 */
const AUTO = 0

const poolId = ref<number>()
/** 正在换的那个；null 时是附加新的 */
const replacing = ref<IdcInstanceAddress | null>(null)
const chosen = ref(AUTO)
/** 附加的月价，从下次续费起算 */
const price = ref<number | null>(0)
const known = ref<IdcAddressView[]>([])

const usable = computed(() => props.pools.filter((p) => p.cluster_id === props.server?.cluster_id))
const free = computed(() => known.value.filter((a) => !a.instance_id))
const now = () => Date.now() / 1000
const options = computed(() => [
    { value: AUTO, label: '自动分配' },
    ...free.value.map((a) => ({
        value: a.id,
        label: a.rests_until && a.rests_until > now() ? `${a.address}（刚收回）` : a.address,
    })),
])

watch(
    () => props.server?.id,
    () => {
        replacing.value = null
        price.value = 0
        poolId.value = usable.value[0]?.id
    },
)
watch([poolId, () => props.server?.ips.join()], async () => {
    known.value = []
    chosen.value = AUTO
    const id = poolId.value
    if (!props.server || !id) return
    const list = await idcApi.addresses(id).catch(() => [])
    if (poolId.value === id) known.value = list
})

/** 换 IP 时只能在原来的池里选 */
async function pick(address: IdcInstanceAddress) {
    replacing.value = address
    for (const pool of usable.value) {
        const list = await idcApi.addresses(pool.id).catch(() => [])
        if (list.some((a) => a.id === address.id)) {
            poolId.value = pool.id
            return
        }
    }
}

async function submit() {
    const { server } = props
    if (!server || !poolId.value) return
    const [pool, wanted, old] = [poolId.value, chosen.value || null, replacing.value]
    const ok = old
        ? await props.run(() => idcApi.replaceAddress(server.id, old.id, wanted), '已更换，正在应用')
        : await props.run(
              () =>
                  idcApi.addAddress(server.id, {
                      pool_id: pool,
                      address_id: wanted,
                      price_cents: Math.round((price.value ?? 0) * 100),
                  }),
              '已附加，正在应用',
          )
    if (ok) replacing.value = null
}

async function drop(address: IdcInstanceAddress) {
    const { server } = props
    if (!server) return
    const ok = await confirm({ title: `移除 ${address.address}？`, action: '移除', danger: true })
    if (ok) await props.run(() => idcApi.dropAddress(server.id, address.id), '已移除，正在应用')
}
</script>

<template>
    <ModalShell
        :open="server !== null"
        :title="`「${server?.name ?? ''}」的 IP`"
        width="max-w-lg"
        body-class="p-5"
        @close="emit('close')">
        <template v-if="server">
            <ul class="mb-4 divide-y divide-base-300/50 text-[13px]">
                <li v-for="a in server.addresses" :key="a.id" class="flex min-h-11 items-center gap-3">
                    <div class="min-w-0 flex-1">
                        <span class="num font-medium">{{ a.address }}</span>
                        <span v-if="a.extra" class="ml-2 text-[12px] text-base-content/50">
                            附加 · {{ formatPrice(a.price_cents, server.currency) }} / 月
                        </span>
                        <div v-if="a.nat || a.rdns" class="num truncate text-[12px] text-base-content/50">
                            {{ a.nat ? `${a.nat.ip}:${a.nat.first}-${a.nat.last}` : a.rdns }}
                        </div>
                    </div>
                    <button type="button" class="act !text-primary" :disabled="busy" @click="pick(a)">更换</button>
                    <button
                        type="button"
                        class="act !text-error disabled:invisible"
                        :disabled="!a.extra || busy"
                        @click="drop(a)">
                        移除
                    </button>
                </li>
            </ul>
            <form class="border-t border-base-300/60 pt-4" @submit.prevent="submit">
                <div class="mb-2 flex items-center justify-between text-[12.5px] font-medium">
                    {{ replacing ? `把 ${replacing.address} 换成` : '附加 IP' }}
                    <button v-if="replacing" type="button" class="act" @click="replacing = null">取消</button>
                </div>
                <div class="flex flex-wrap gap-2">
                    <Select
                        v-if="!replacing"
                        v-model="poolId"
                        class="min-w-0 flex-1"
                        aria-label="IP 池"
                        placeholder="没有 IP 池"
                        :options="usable.map((p) => ({ value: p.id, label: p.name }))" />
                    <Select v-model="chosen" class="min-w-0 flex-1" aria-label="地址" :options="options" />
                    <NumberInput
                        v-if="!replacing"
                        v-model="price"
                        class="!w-32"
                        :step="0.01"
                        :unit="`${server.currency}/月`"
                        aria-label="月价" />
                    <button
                        type="submit"
                        class="btn btn-primary btn-sm h-8 min-h-8"
                        :disabled="busy || !poolId || free.length === 0">
                        {{ replacing ? '更换' : '附加' }}
                    </button>
                </div>
            </form>
            <div
                v-if="server.private_ip || server.can.includes('private')"
                class="mt-4 flex items-center gap-3 border-t border-base-300/60 pt-4 text-[13px]">
                <span class="font-medium">私有网络</span>
                <span class="num text-base-content/50">{{ server.private_ip }}</span>
                <Switch
                    class="ml-auto"
                    :model-value="server.private_ip !== null"
                    :disabled="busy || server.job?.state === 'open'"
                    label="私有网络"
                    @update:model-value="
                        (on: boolean) =>
                            void run(
                                () => idcApi.setPrivate(server!.id, on),
                                on ? '已加入，正在应用' : '已退出，正在应用',
                            )
                    " />
            </div>
        </template>
    </ModalShell>
</template>
