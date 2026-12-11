import { computed, ref, watch } from 'vue'
import {
    getCoreRowModel,
    getPaginationRowModel,
    getSortedRowModel,
    useVueTable,
    type ColumnDef,
    type PaginationState,
    type SortingState,
} from '@tanstack/vue-table'

/**
 * TanStack Table 的轻封装：排序 + 前端分页。
 * 单元格仍由各页面模板自定义渲染，这里只提供行数据与表格状态。
 */
export function useDataTable<T>(options: {
    data: () => T[]
    columns: ColumnDef<T, unknown>[]
    pageSize?: number
    initialSorting?: SortingState
}) {
    const sorting = ref<SortingState>(options.initialSorting ?? [])
    const pagination = ref<PaginationState>({ pageIndex: 0, pageSize: options.pageSize ?? 10 })

    const table = useVueTable<T>({
        get data() {
            return options.data()
        },
        columns: options.columns,
        state: {
            get sorting() {
                return sorting.value
            },
            get pagination() {
                return pagination.value
            },
        },
        onSortingChange: (updater) => {
            sorting.value = typeof updater === 'function' ? updater(sorting.value) : updater
        },
        onPaginationChange: (updater) => {
            pagination.value = typeof updater === 'function' ? updater(pagination.value) : updater
        },
        // 列表每隔几秒会刷新一次数据，默认行为会因此跳回第一页
        autoResetPageIndex: false,
        getCoreRowModel: getCoreRowModel(),
        getSortedRowModel: getSortedRowModel(),
        getPaginationRowModel: getPaginationRowModel(),
    })

    /** 当前页的行数据（已排序、已分页） */
    const rows = computed(() => table.getRowModel().rows.map((r) => r.original))
    const pageCount = computed(() => Math.max(1, table.getPageCount()))
    const total = computed(() => table.getPrePaginationRowModel().rows.length)
    const pageIndex = computed(() => pagination.value.pageIndex)

    // 数据变少后当前页可能已不存在，退回最后一页
    watch(pageCount, (count) => {
        if (pagination.value.pageIndex >= count) table.setPageIndex(count - 1)
    })

    function toggleSort(id: string) {
        table.getColumn(id)?.toggleSorting()
        table.setPageIndex(0)
    }

    function sortDir(id: string): 'asc' | 'desc' | false {
        return table.getColumn(id)?.getIsSorted() ?? false
    }

    const pageSize = computed({
        get: () => pagination.value.pageSize,
        set: (v: number) => table.setPageSize(v),
    })

    return { table, rows, total, pageIndex, pageCount, pageSize, toggleSort, sortDir }
}
