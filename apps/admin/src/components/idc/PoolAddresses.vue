<script setup lang="ts">
import { ref, watch } from 'vue'
import { useAuth } from '@thorn/shared/useAuth'
import { useToast } from '@thorn/ui/useToast'
import type { IdcAddressView, IdcPoolView } from '@thorn/api/models'
import { idcApi } from '@thorn/api/idc'
import ModalShell from '@thorn/ui/ModalShell.vue'

/** 一个 IP 池里的地址：谁在用，添加和移除 */
const props = defineProps<{ pool: IdcPoolView | null }>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'changed'): void }>()

const { hasPermission: can } = useAuth()
const { pushToast } = useToast()
const addresses = ref<IdcAddressView[]>([])
const input = ref('')
const busy = ref(false)

async function load(pool: IdcPoolView) {
    const list = await idcApi.addresses(pool.id)
    if (props.pool?.id === pool.id) addresses.value = list
}

async function run(action: () => Promise<unknown>) {
    const { pool } = props
    if (!pool || busy.value) return
    busy.value = true
    try {
        await action()
        await load(pool)
        emit('changed')
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        busy.value = false
    }
}

const resting = (a: IdcAddressView) => a.rests_until !== null && a.rests_until * 1000 > Date.now()

async function add() {
    await run(async () => {
        const { added } = await idcApi.addAddresses(props.pool!.id, input.value)
        pushToast('success', `已添加 ${added} 个地址`)
        input.value = ''
    })
}

watch(
    () => props.pool?.id,
    async () => {
        addresses.value = []
        input.value = ''
        if (props.pool) await run(async () => undefined)
    },
)
</script>

<template>
    <ModalShell
        :open="pool !== null"
        :title="`「${pool?.name ?? ''}」的地址`"
        width="max-w-lg"
        body-class="p-5"
        @close="emit('close')">
        <form v-if="can('idc:update')" class="mb-3 flex gap-2" @submit.prevent="add">
            <input
                v-model="input"
                class="input input-sm num min-w-0 flex-1"
                aria-label="要添加的地址"
                placeholder="192.0.2.10-192.0.2.50"
                required />
            <button type="submit" class="btn btn-primary btn-sm h-8 min-h-8" :disabled="busy">添加</button>
        </form>
        <ul class="max-h-[50vh] divide-y divide-base-300/50 overflow-y-auto text-[13px]">
            <li v-for="a in addresses" :key="a.id" class="flex h-10 items-center gap-3 px-1">
                <span class="num">{{ a.address }}</span>
                <span v-if="a.nat_port !== null && pool?.nat" class="num text-[12px] text-base-content/50">
                    {{ a.nat_port }}-{{ a.nat_port + pool.nat.ports - 1 }}
                </span>
                <span class="ml-auto truncate" :class="a.instance_id ? '' : 'text-base-content/45'">
                    {{ a.instance_id ? a.instance_name : resting(a) ? '刚收回' : '空闲' }}
                </span>
                <button
                    v-if="can('idc:update')"
                    type="button"
                    class="act !text-error disabled:invisible"
                    :disabled="Boolean(a.instance_id) || busy"
                    @click="run(() => idcApi.removeAddress(a.id))">
                    移除
                </button>
            </li>
        </ul>
    </ModalShell>
</template>
