<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from '@thorn/i18n'
import type { IdcFirewall, IdcFirewallRule, IdcInstanceView } from '@thorn/api/models'
import DragHandle from '@thorn/ui/DragHandle.vue'
import ModalShell from '@thorn/ui/ModalShell.vue'
import Segmented from '@thorn/ui/Segmented.vue'
import Select from '@thorn/ui/Select.vue'
import { useDragSort } from '@thorn/ui/useDragSort'

/** 一台云主机的防火墙：从上往下，第一条匹配的规则生效 */
const props = defineProps<{ server: IdcInstanceView | null; sending: boolean }>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'submit', firewall: IdcFirewall): void }>()

const { t } = useI18n()

const MOST_RULES = 50
interface Row {
    id: number
    accept: 'accept' | 'drop'
    proto: IdcFirewallRule['proto']
    ports: string
    source: string
}
const closed = ref<'open' | 'closed'>('open')
const rows = ref<Row[]>([])
let nextId = 1
const sort = useDragSort(rows, async () => undefined)
const draggingId = sort.draggingId

watch(
    () => props.server?.id,
    () => {
        const now = props.server?.firewall
        closed.value = now?.closed ? 'closed' : 'open'
        rows.value = (now?.rules ?? []).map((r) => ({
            id: nextId++,
            accept: r.accept ? 'accept' : 'drop',
            proto: r.proto,
            ports: r.ports ?? '',
            source: r.source ?? '',
        }))
    },
)

const hasPorts = (row: Row) => row.proto === 'tcp' || row.proto === 'udp'
const PROTOS = computed(() => [
    { value: 'tcp', label: 'TCP' },
    { value: 'udp', label: 'UDP' },
    { value: 'icmp', label: 'ICMP' },
    { value: 'any', label: t('server.firewall.any') },
])
const ACTIONS = computed(() => [
    { value: 'accept', label: t('server.firewall.accept') },
    { value: 'drop', label: t('server.firewall.drop') },
])

const add = () => rows.value.push({ id: nextId++, accept: 'accept', proto: 'tcp', ports: '', source: '' })

function submit() {
    emit('submit', {
        closed: closed.value === 'closed',
        rules: rows.value.map((r) => ({
            accept: r.accept === 'accept',
            proto: r.proto,
            ports: (hasPorts(r) && r.ports.replace(/\s+/g, '').replace(/，/g, ',').replace(/-/g, ':')) || null,
            source: r.source.trim() || null,
        })),
    })
}
</script>

<template>
    <ModalShell
        :open="server !== null"
        :title="`${t('server.firewall')} · ${server?.name ?? ''}`"
        width="max-w-2xl"
        body-class="p-5"
        @close="emit('close')">
        <form id="firewall-form" @submit.prevent="submit">
            <div class="mb-4 flex flex-wrap items-center gap-3">
                <span class="text-[13.5px] font-medium">{{ t('server.firewall.others') }}</span>
                <Segmented
                    v-model="closed"
                    size="md"
                    :label="t('server.firewall.others')"
                    :options="[
                        { value: 'open', label: t('server.firewall.accept') },
                        { value: 'closed', label: t('server.firewall.drop') },
                    ]" />
                <button
                    type="button"
                    class="btn btn-sm ml-auto h-9 min-h-9 border-base-300 bg-base-100 font-normal shadow-none"
                    :disabled="rows.length >= MOST_RULES"
                    @click="add">
                    + {{ t('server.firewall.add') }}
                </button>
            </div>
            <p v-if="rows.length === 0" class="py-8 text-center text-[14px] text-base-content/55">
                {{ t('server.firewall.none') }}
            </p>
            <div v-else class="overflow-x-auto">
                <table class="w-full min-w-[34rem] text-[13px]">
                    <thead>
                        <tr class="text-left text-[12.5px] text-base-content/60">
                            <th class="w-7" />
                            <th class="w-24 pr-2 pb-1.5 font-medium">{{ t('server.firewall.action') }}</th>
                            <th class="w-24 pr-2 pb-1.5 font-medium">{{ t('server.firewall.proto') }}</th>
                            <th class="pr-2 pb-1.5 font-medium">{{ t('server.firewall.ports') }}</th>
                            <th class="pr-2 pb-1.5 font-medium">{{ t('server.firewall.source') }}</th>
                            <th class="w-8" />
                        </tr>
                    </thead>
                    <tbody>
                        <tr
                            v-for="(r, i) in rows"
                            :key="r.id"
                            :data-sort-id="r.id"
                            :class="draggingId === r.id && 'bg-primary/[0.07]'">
                            <td>
                                <DragHandle
                                    :id="r.id"
                                    :name="String(i + 1)"
                                    :title="t('server.firewall.move')"
                                    :sort="sort" />
                            </td>
                            <td class="py-1 pr-2">
                                <Select
                                    v-model="r.accept"
                                    size="md"
                                    class="w-full"
                                    :aria-label="t('server.firewall.action')"
                                    :options="ACTIONS" />
                            </td>
                            <td class="py-1 pr-2">
                                <Select
                                    v-model="r.proto"
                                    size="md"
                                    class="w-full"
                                    :aria-label="t('server.firewall.proto')"
                                    :options="PROTOS" />
                            </td>
                            <td class="py-1 pr-2">
                                <input
                                    v-model="r.ports"
                                    class="input num h-9 w-full text-[13px]"
                                    :aria-label="t('server.firewall.ports')"
                                    :disabled="!hasPorts(r)"
                                    pattern="[0-9:,，\s\-]*"
                                    :placeholder="hasPorts(r) ? t('server.firewall.portsPh') : '—'" />
                            </td>
                            <td class="py-1 pr-2">
                                <input
                                    v-model="r.source"
                                    class="input num h-9 w-full text-[13px]"
                                    :aria-label="t('server.firewall.source')"
                                    pattern="\s*[0-9a-fA-F.:]+(/[0-9]{1,3})?\s*"
                                    :placeholder="t('server.firewall.anywhere')" />
                            </td>
                            <td>
                                <button
                                    type="button"
                                    class="flex h-8 w-8 items-center justify-center rounded-md text-base-content/45 transition-colors hover:bg-error/10 hover:text-error"
                                    :aria-label="t('server.firewall.remove')"
                                    @click="rows.splice(i, 1)">
                                    <svg
                                        viewBox="0 0 24 24"
                                        class="h-3.5 w-3.5"
                                        fill="none"
                                        stroke="currentColor"
                                        stroke-width="2"
                                        stroke-linecap="round"
                                        aria-hidden="true">
                                        <path d="M6 6l12 12M18 6 6 18" />
                                    </svg>
                                </button>
                            </td>
                        </tr>
                    </tbody>
                </table>
            </div>
        </form>
        <template #footer>
            <button type="button" class="btn btn-ghost btn-sm h-9 min-h-9" @click="emit('close')">
                {{ t('common.cancel') }}
            </button>
            <button type="submit" form="firewall-form" class="btn btn-primary btn-sm h-9 min-h-9" :disabled="sending">
                <span v-if="sending" class="loading loading-spinner loading-xs" />
                {{ t('common.save') }}
            </button>
        </template>
    </ModalShell>
</template>
