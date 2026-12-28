<script setup lang="ts">
import { computed, ref } from 'vue'
import TablePagination from '@thorn/ui/TablePagination.vue'
import IdcTable from '../../components/idc/IdcTable.vue'
import ModuleHeader from '../../layout/ModuleHeader.vue'
import SubPageTabs from '../../layout/SubPageTabs.vue'
import RowActions from '@thorn/ui/RowActions.vue'
import Segmented from '@thorn/ui/Segmented.vue'
import { useAuth } from '@thorn/shared/useAuth'
import { useConfirm } from '@thorn/ui/useConfirm'
import { useDataTable } from '@thorn/ui/useDataTable'
import { useIdcPage } from '../../composables/useIdcPage'
import { useI18n } from '@thorn/i18n'
import type { IdcOrderView } from '@thorn/api/models'
import { idcApi } from '@thorn/api/idc'
import { formatTimeAgo } from '@thorn/shared/utils/format'
import { formatPrice } from '@thorn/shared/utils/price'
import { TONE_CLASS, type Tone } from '@thorn/shared/utils/server'

/** 云主机的新购、续费与升级订单 */
const { hasPermission: can } = useAuth()
const { t } = useI18n()
const { confirm } = useConfirm()

const orders = ref<IdcOrderView[]>([])
const { ready, run } = useIdcPage(async () => {
    orders.value = await idcApi.orders()
})

const STATUS: Record<IdcOrderView['status'], { label: string; tone: Tone }> = {
    pending: { label: '待支付', tone: 'warning' },
    paid: { label: '已支付', tone: 'success' },
    cancelled: { label: '已取消', tone: 'muted' },
}
const search = ref('')
const status = ref<IdcOrderView['status'] | 'all'>('all')
const shown = computed(() => {
    const q = search.value.trim().toLowerCase()
    return orders.value.filter(
        (o) =>
            (status.value === 'all' || o.status === status.value) &&
            [o.order_no, o.username, o.title].some((v) => v.toLowerCase().includes(q)),
    )
})
const { table, rows, total, pageIndex, pageCount, pageSize } = useDataTable<IdcOrderView>({
    data: () => shown.value,
    columns: [{ accessorKey: 'id' }],
    pageSize: 20,
})

const facts = (o: IdcOrderView) => [
    { label: '订单号', value: o.order_no },
    { label: '用户', value: o.username },
    { label: '产品', value: o.title },
    { label: '金额', value: formatPrice(o.amount_cents, o.currency) },
    ...(o.coupon_code
        ? [{ label: '优惠码', value: `${o.coupon_code}（减 ${formatPrice(o.discount_cents, o.currency)}）` }]
        : []),
]

async function markPaid(o: IdcOrderView) {
    const what = { new: '确认收款并开通', renew: '确认收款并续费', upgrade: '确认收款并升级' }[o.kind]
    const ok = await confirm({ title: `${what}？`, details: facts(o), action: what })
    if (ok) await run(() => idcApi.confirmOrder(o.order_no), `订单 ${o.order_no} 已确认收款`)
}

async function cancel(o: IdcOrderView) {
    const ok = await confirm({
        title: '取消这个订单？',
        details: facts(o),
        action: '取消订单',
        cancel: '返回',
        danger: true,
    })
    if (ok) await run(() => idcApi.cancelOrder(o.order_no), `已取消订单 ${o.order_no}`)
}
</script>

<template>
    <div class="flex min-h-0 flex-1 flex-col">
        <ModuleHeader :title="t('nav.idc.orders')" />
        <SubPageTabs module="idc" />

        <main class="page-shell flex flex-1 flex-col pt-4 pb-5">
            <IdcTable
                :columns="['订单号', '用户', '内容', '金额', '渠道', '状态', '时间', '操作']"
                :ready="ready"
                :empty="shown.length === 0"
                :empty-text="orders.length ? '没有符合条件的订单' : '还没有订单'">
                <template #toolbar>
                    <div class="flex flex-wrap items-center gap-2.5 border-b border-base-300/60 px-4 py-3">
                        <input
                            v-model="search"
                            type="text"
                            class="input input-sm h-9 w-60 text-[13.5px]"
                            aria-label="搜索订单"
                            placeholder="搜索订单号 / 用户 / 产品" />
                        <Segmented
                            v-model="status"
                            size="md"
                            label="状态"
                            :options="[
                                { value: 'all', label: '全部' },
                                { value: 'pending', label: '待支付' },
                                { value: 'paid', label: '已支付' },
                                { value: 'cancelled', label: '已取消' },
                            ]" />
                    </div>
                </template>
                <tr v-for="o in rows" :key="o.id" class="border-b border-base-300/40">
                    <td class="num font-medium">{{ o.order_no }}</td>
                    <td>{{ o.username }}</td>
                    <td>{{ o.title }}</td>
                    <td class="num">
                        <span class="font-medium">{{ formatPrice(o.amount_cents, o.currency) }}</span>
                        <div v-if="o.coupon_code" class="text-[12px] text-success">
                            {{ o.coupon_code }} −{{ formatPrice(o.discount_cents, o.currency) }}
                        </div>
                    </td>
                    <td class="num text-[12px]">{{ o.payment_provider }}</td>
                    <td>
                        <span
                            class="rounded-full px-2.5 py-0.5 text-[12px] font-medium whitespace-nowrap"
                            :class="TONE_CLASS[STATUS[o.status].tone]">
                            {{ STATUS[o.status].label }}
                        </span>
                    </td>
                    <td class="num text-[12px] whitespace-nowrap text-base-content/60">{{ formatTimeAgo(o.created_at) }}</td>
                    <td class="text-right">
                        <RowActions
                            :items="[
                                {
                                    label: '确认收款',
                                    hidden: o.status !== 'pending' || !can('idc:update'),
                                    onSelect: () => markPaid(o),
                                },
                                {
                                    label: '取消订单',
                                    danger: true,
                                    hidden: o.status !== 'pending' || !can('idc:update'),
                                    onSelect: () => cancel(o),
                                },
                            ]" />
                    </td>
                </tr>
                <template #footer>
                    <TablePagination
                        v-if="total > 0"
                        v-model:page-size="pageSize"
                        :total="total"
                        :page-index="pageIndex"
                        :page-count="pageCount"
                        :can-prev="table.getCanPreviousPage()"
                        :can-next="table.getCanNextPage()"
                        @prev="table.previousPage()"
                        @next="table.nextPage()" />
                </template>
            </IdcTable>
        </main>
    </div>
</template>
