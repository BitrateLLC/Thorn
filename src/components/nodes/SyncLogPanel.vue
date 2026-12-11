<script setup lang="ts">
import { computed } from 'vue'
import type { MachineView, SyncLogView } from '../../shared/api/models'
import { useDataTable } from '../../composables/useDataTable'
import { formatClock, formatDay } from '../../shared/utils/format'
import { syncLogDetail, syncLogMeta, type SyncLogTone } from '../../shared/utils/syncLog'
import SortableTh from '../common/SortableTh.vue'
import TablePagination from '../common/TablePagination.vue'

/**
 * 下发日志表格：默认按时间倒序，列可排序 + 分页。
 * 日志页和机器详情弹窗共用，按容器宽度（而非屏幕宽度）切换表格 / 列表布局。
 */
const props = withDefaults(
    defineProps<{
        logs: SyncLogView[]
        /** 用于把 machine_id 显示成机器名称 */
        machines?: MachineView[]
        showMachine?: boolean
        emptyTitle?: string
        emptyHint?: string
    }>(),
    {
        machines: () => [],
        showMachine: true,
        emptyTitle: '暂无下发与连接事件',
        emptyHint: 'Agent 连接、节点下发与状态上报都会记录在这里。',
    },
)

const machineNames = computed(() => new Map(props.machines.map((m) => [m.machine_id, m.name])))

function machineName(id: string): string {
    return machineNames.value.get(id) || id
}

const { table, rows, total, pageIndex, pageCount, pageSize, toggleSort, sortDir } = useDataTable<SyncLogView>({
    data: () => props.logs,
    columns: [
        // 时间戳只精确到秒，同一秒内的先后顺序由自增 id 决定
        { id: 'time', accessorFn: (l) => l.id },
        { id: 'event', accessorFn: (l) => syncLogMeta(l.event_type).label },
        { id: 'machine', accessorFn: (l) => machineName(l.machine_id) },
    ],
    pageSize: 15,
    initialSorting: [{ id: 'time', desc: true }],
})

const columns = computed(() => [
    { id: 'time', label: '时间' },
    { id: 'event', label: '事件' },
    ...(props.showMachine ? [{ id: 'machine', label: '机器' }] : []),
])

const TONE_CLASS: Record<SyncLogTone, string> = {
    success: 'bg-success/10 text-success',
    warning: 'bg-warning/10 text-warning',
    primary: 'bg-primary/10 text-primary',
    error: 'bg-error/10 text-error',
    neutral: 'bg-base-content/[0.07] text-base-content/70',
}

const viewRows = computed(() =>
    rows.value.map((log) => ({
        log,
        meta: syncLogMeta(log.event_type),
        detail: syncLogDetail(log),
        day: formatDay(log.created_at),
        clock: formatClock(log.created_at),
        fullTime: new Date(log.created_at * 1000).toLocaleString('zh-CN', { hour12: false }),
    })),
)
</script>

<template>
    <div v-if="logs.length === 0" class="flex flex-col items-center px-6 py-16 text-center">
        <p class="text-[15px] font-medium text-base-content/85">{{ emptyTitle }}</p>
        <p class="mt-1.5 text-[13.5px] text-base-content/60">{{ emptyHint }}</p>
    </div>

    <div v-else class="@container">
        <!-- 窄容器：逐条堆叠 -->
        <ul class="divide-y divide-base-300/60 @2xl:hidden">
            <li v-for="r in viewRows" :key="r.log.id" class="px-4 py-3">
                <div class="flex items-center justify-between gap-3">
                    <span class="log-badge" :class="TONE_CLASS[r.meta.tone]" :title="r.log.event_type">
                        {{ r.meta.label }}
                    </span>
                    <time class="num shrink-0 text-[13px] text-base-content/60" :title="r.fullTime">
                        {{ r.day }} {{ r.clock }}
                    </time>
                </div>
                <p
                    class="num mt-2 text-[13.5px] leading-relaxed break-words text-base-content/80"
                    :title="r.log.detail">
                    {{ r.detail }}
                </p>
                <p v-if="showMachine || r.log.revision !== null" class="num mt-1 text-[12.5px] text-base-content/60">
                    <span v-if="showMachine">{{ machineName(r.log.machine_id) }}</span>
                    <span v-if="showMachine && r.log.revision !== null">·</span>
                    <span v-if="r.log.revision !== null">配置版本 #{{ r.log.revision }}</span>
                </p>
            </li>
        </ul>

        <!-- 宽容器：表格，多余宽度全部留给详情列 -->
        <table class="hidden w-full border-collapse text-[14px] @2xl:table">
            <thead>
                <tr>
                    <SortableTh
                        v-for="c in columns"
                        :key="c.id"
                        :label="c.label"
                        :dir="sortDir(c.id)"
                        @toggle="toggleSort(c.id)" />
                    <th class="th w-full">详情</th>
                    <th class="th text-right">配置版本</th>
                </tr>
            </thead>
            <tbody>
                <tr
                    v-for="r in viewRows"
                    :key="r.log.id"
                    class="border-b border-base-300/50 transition-colors last:border-0 hover:bg-base-content/[0.03]">
                    <td class="td whitespace-nowrap">
                        <time class="num" :title="r.fullTime">
                            <span class="text-base-content/55">{{ r.day }}</span>
                            <span class="ml-2 text-base-content/90">{{ r.clock }}</span>
                        </time>
                    </td>
                    <td class="td">
                        <span class="log-badge" :class="TONE_CLASS[r.meta.tone]" :title="r.log.event_type">
                            {{ r.meta.label }}
                        </span>
                    </td>
                    <td
                        v-if="showMachine"
                        class="td font-medium whitespace-nowrap text-base-content/90"
                        :title="r.log.machine_id">
                        {{ machineName(r.log.machine_id) }}
                    </td>
                    <td class="td num leading-relaxed break-words text-base-content/75" :title="r.log.detail">
                        {{ r.detail }}
                    </td>
                    <td class="td num text-right whitespace-nowrap text-base-content/60">
                        {{ r.log.revision !== null ? `#${r.log.revision}` : '—' }}
                    </td>
                </tr>
            </tbody>
        </table>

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
    </div>
</template>

<style scoped>
.log-badge {
    display: inline-block;
    border-radius: 6px;
    padding: 3px 9px;
    font-size: 13px;
    font-weight: 500;
    line-height: 1.4;
    white-space: nowrap;
}
</style>
