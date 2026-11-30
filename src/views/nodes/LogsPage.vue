<script setup lang="ts">
import MachineFilter from '../../components/machines/MachineFilter.vue'
import SyncLogPanel from '../../components/nodes/SyncLogPanel.vue'
import type { MachineView, SyncLogView } from '../../shared/api/models'

defineProps<{
    machines: MachineView[]
    logs: SyncLogView[]
    selectedMachine: MachineView | null
}>()

const emit = defineEmits<{
    (e: 'selectMachine', machineId: string | null): void
}>()
</script>

<template>
    <main class="mx-auto flex w-full max-w-[1560px] flex-1 flex-col px-4 pt-3.5 pb-5 lg:px-5">
        <section class="panel flex min-h-[60vh] flex-1 flex-col">
            <div class="flex flex-wrap items-center justify-between gap-x-3 gap-y-2 px-3.5 pt-3 pb-2.5">
                <div class="flex min-w-0 flex-1 items-center gap-2.5">
                    <span class="micro hidden shrink-0 sm:inline">日志</span>
                    <MachineFilter
                        :machines="machines"
                        :selected-id="selectedMachine?.machine_id ?? null"
                        @select="emit('selectMachine', $event)" />
                </div>
                <span class="num shrink-0 text-[11px] text-base-content/60">{{ logs.length }} 条记录</span>
            </div>

            <div class="border-b border-base-300/70" />

            <div class="flex-1 px-1.5 pt-1 pb-1.5">
                <SyncLogPanel :logs="logs" />
            </div>
        </section>
    </main>
</template>
