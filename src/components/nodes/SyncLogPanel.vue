<script setup lang="ts">
import type { SyncLogView } from '../../shared/api/models'
import { formatTimestamp } from '../../shared/utils/format'
import { useDataTable } from '../../composables/useDataTable'
import TablePagination from '../common/TablePagination.vue'

const props = defineProps<{
    logs: SyncLogView[]
}>()

// 下发日志表格：默认按时间倒序，列可排序 + 分页
const { table, rows, total, pageIndex, pageCount, pageSize, toggleSort, sortDir } = useDataTable<SyncLogView>({
    data: () => props.logs,
    columns: [
        { id: 'time', accessorFn: (l) => l.created_at },
        { id: 'machine', accessorFn: (l) => l.machine_id },
        { id: 'event', accessorFn: (l) => l.event_type },
        { id: 'revision', accessorFn: (l) => l.revision ?? -1 },
        { id: 'detail' },
    ],
    pageSize: 15,
    initialSorting: [{ id: 'time', desc: true }],
})

function eventMeta(eventType: string): { dot: string; text: string } {
    switch (eventType) {
        case 'connected':
        case 'hello':
            return { dot: 'dot-live', text: 'text-base-content/80' }
        case 'sync_nodes':
        case 'update_users':
            return { dot: 'bg-primary', text: 'text-base-content/80' }
        case 'force_report':
            return { dot: 'bg-info', text: 'text-base-content/80' }
        case 'disconnected':
            return { dot: 'dot-warn', text: 'text-base-content/65' }
        case 'auth_failed':
        case 'sync_failed':
            return { dot: 'dot-error', text: 'text-error' }
        case 'sync_recovered':
            return { dot: 'dot-live', text: 'text-base-content/80' }
        default:
            return { dot: '', text: 'text-base-content/60' }
    }
}
</script>

<template>
    <div v-if="logs.length === 0" class="flex flex-col items-center px-6 py-16 text-center">
        <span class="dot dot-live opacity-40" />
        <p class="mt-3 text-[13px] text-base-content/75">暂无下发与连接事件</p>
        <p class="sub mt-1">Agent 连接、sync_nodes 下发与状态上报都会记录在这里。</p>
    </div>

    <template v-else>
        <div class="overflow-x-auto">
            <table class="w-full border-collapse text-[13px]">
                <thead class="bg-base-content/[0.035]">
                    <tr>
                        <th class="th pl-4">
                            <button
                                type="button"
                                class="flex items-center gap-1 transition-colors hover:text-base-content"
                                @click="toggleSort('time')">
                                时间
                                <span
                                    class="text-[9px]"
                                    :class="sortDir('time') ? 'text-primary' : 'text-base-content/30'">
                                    {{ sortDir('time') === 'desc' ? '▼' : '▲' }}
                                </span>
                            </button>
                        </th>
                        <th class="th">
                            <button
                                type="button"
                                class="flex items-center gap-1 transition-colors hover:text-base-content"
                                @click="toggleSort('machine')">
                                机器
                                <span
                                    class="text-[9px]"
                                    :class="sortDir('machine') ? 'text-primary' : 'text-base-content/30'">
                                    {{ sortDir('machine') === 'desc' ? '▼' : '▲' }}
                                </span>
                            </button>
                        </th>
                        <th class="th">
                            <button
                                type="button"
                                class="flex items-center gap-1 transition-colors hover:text-base-content"
                                @click="toggleSort('event')">
                                事件
                                <span
                                    class="text-[9px]"
                                    :class="sortDir('event') ? 'text-primary' : 'text-base-content/30'">
                                    {{ sortDir('event') === 'desc' ? '▼' : '▲' }}
                                </span>
                            </button>
                        </th>
                        <th class="th">Revision</th>
                        <th class="th pr-4">详情</th>
                    </tr>
                </thead>
                <tbody>
                    <tr
                        v-for="item in rows"
                        :key="item.id"
                        class="border-b border-base-300/40 transition-colors last:border-0 hover:bg-base-content/[0.05]">
                        <td class="td num pl-4 whitespace-nowrap text-[12px] text-base-content/70">
                            {{ formatTimestamp(item.created_at) }}
                        </td>
                        <td class="td">
                            <span class="num text-[12px] text-base-content/70">{{ item.machine_id }}</span>
                        </td>
                        <td class="td">
                            <div class="flex items-center gap-1.5 whitespace-nowrap">
                                <span class="dot" :class="eventMeta(item.event_type).dot" />
                                <span class="num text-[12px]" :class="eventMeta(item.event_type).text">
                                    {{ item.event_type }}
                                </span>
                            </div>
                        </td>
                        <td class="td num text-[12px] text-base-content/70">
                            {{ item.revision !== null ? `#${item.revision}` : '—' }}
                        </td>
                        <td class="td pr-4 text-[12px] text-base-content/60">{{ item.detail }}</td>
                    </tr>
                </tbody>
            </table>
        </div>

        <TablePagination
            :total="total"
            :page-index="pageIndex"
            :page-count="pageCount"
            :page-size="pageSize"
            :can-prev="table.getCanPreviousPage()"
            :can-next="table.getCanNextPage()"
            :page-sizes="[15, 30, 60]"
            @update:page-size="pageSize = $event"
            @prev="table.previousPage()"
            @next="table.nextPage()" />
    </template>
</template>
