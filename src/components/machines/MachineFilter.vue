<script setup lang="ts">
import type { MachineView } from '../../shared/api/models'

defineProps<{
    machines: MachineView[]
    selectedId: string | null
}>()

const emit = defineEmits<{
    (e: 'select', machineId: string | null): void
}>()
</script>

<template>
    <div class="flex min-w-0 items-center gap-1 overflow-x-auto">
        <button
            type="button"
            class="flex shrink-0 items-center gap-2 rounded-md px-3 py-1.5 text-[13.5px] whitespace-nowrap transition-colors"
            :class="
                selectedId === null
                    ? 'glass-soft text-base-content'
                    : 'text-base-content/60 hover:bg-base-content/[0.06] hover:text-base-content'
            "
            @click="emit('select', null)">
            全部机器
            <span class="num text-[12.5px] text-base-content/60">
                {{ machines.length }}
            </span>
        </button>

        <button
            v-for="m in machines"
            :key="m.machine_id"
            type="button"
            class="flex shrink-0 items-center gap-2 rounded-md px-3 py-1.5 text-[13.5px] whitespace-nowrap transition-colors"
            :class="
                selectedId === m.machine_id
                    ? 'glass-soft text-base-content'
                    : 'text-base-content/60 hover:bg-base-content/[0.06] hover:text-base-content'
            "
            :title="m.remark || m.machine_id"
            @click="emit('select', m.machine_id)">
            <span class="dot" :class="m.online ? 'dot-live' : 'dot-error'" />
            {{ m.name }}
        </button>
    </div>
</template>
