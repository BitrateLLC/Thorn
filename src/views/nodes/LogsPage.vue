<script setup lang="ts">
import { computed, ref } from 'vue'
import MachineFilter from '../../components/machines/MachineFilter.vue'
import SyncLogPanel from '../../components/nodes/SyncLogPanel.vue'
import Segmented from '../../components/ui/Segmented.vue'
import type { MachineView, SyncLogView } from '../../shared/api/models'
import { syncLogMeta } from '../../shared/utils/syncLog'

const props = defineProps<{
    machines: MachineView[]
    logs: SyncLogView[]
    selectedMachine: MachineView | null
}>()

const emit = defineEmits<{
    (e: 'selectMachine', machineId: string | null): void
}>()

type LogFilter = 'all' | 'connection' | 'dispatch' | 'error'

const filter = ref<LogFilter>('all')

const errorCount = computed(() => props.logs.filter((l) => syncLogMeta(l.event_type).category === 'error').length)

const filterOptions = computed(() => [
    { value: 'all' as const, label: '全部' },
    { value: 'connection' as const, label: '连接' },
    { value: 'dispatch' as const, label: '下发' },
    { value: 'error' as const, label: errorCount.value > 0 ? `异常 ${errorCount.value}` : '异常' },
])

const visibleLogs = computed(() =>
    filter.value === 'all' ? props.logs : props.logs.filter((l) => syncLogMeta(l.event_type).category === filter.value),
)

const emptyText = computed(() => {
    if (filter.value === 'all' || props.logs.length === 0) return {}
    return filter.value === 'error'
        ? { emptyTitle: '没有异常', emptyHint: '最近的日志里没有认证失败或下发失败。' }
        : { emptyTitle: '没有这类日志', emptyHint: '切换到「全部」查看其他事件。' }
})
</script>

<template>
    <main class="page-shell pt-4 pb-6">
        <section class="panel overflow-hidden">
            <div class="flex flex-wrap items-center justify-between gap-3 border-b border-base-300 px-4 py-3">
                <MachineFilter
                    :machines="machines"
                    :selected-id="selectedMachine?.machine_id ?? null"
                    @select="emit('selectMachine', $event)" />
                <Segmented v-model="filter" size="md" label="事件类型" :options="filterOptions" />
            </div>

            <!-- 切换筛选条件后重建表格，从第一页开始看 -->
            <SyncLogPanel
                :key="`${filter}:${selectedMachine?.machine_id ?? ''}`"
                :logs="visibleLogs"
                :machines="machines"
                v-bind="emptyText" />
        </section>
    </main>
</template>
