<script setup lang="ts">
import { computed, ref } from 'vue'
import IdcTable from '../../components/idc/IdcTable.vue'
import ProductDialog from '../../components/idc/ProductDialog.vue'
import ModuleHeader from '../../layout/ModuleHeader.vue'
import SubPageTabs from '../../layout/SubPageTabs.vue'
import DragHandle from '@thorn/ui/DragHandle.vue'
import RowActions from '@thorn/ui/RowActions.vue'
import { useAuth } from '@thorn/shared/useAuth'
import { useConfirm } from '@thorn/ui/useConfirm'
import { useDragSort } from '@thorn/ui/useDragSort'
import { useIdcPage } from '../../composables/useIdcPage'
import { useI18n } from '@thorn/i18n'
import type { IdcClusterView, IdcPoolView, IdcProductView, SaveIdcProductReq } from '@thorn/api/models'
import { idcApi } from '@thorn/api/idc'
import { formatPrice } from '@thorn/shared/utils/price'
import { TONE_CLASS, sizeText } from '@thorn/shared/utils/server'

/** 产品：卖哪些配置，开在哪个集群，多少钱 */
const { hasPermission: can } = useAuth()
const { t } = useI18n()
const { confirm } = useConfirm()

const products = ref<IdcProductView[]>([])
const clusters = ref<IdcClusterView[]>([])
const pools = ref<IdcPoolView[]>([])
const { ready, busy, run } = useIdcPage(async () => {
    const [p, c, i] = await Promise.all([idcApi.products.list(), idcApi.clusters.list(), idcApi.pools.list()])
    if (sort.draggingId.value === null) products.value = p
    clusters.value = c
    pools.value = i
})
const sort = useDragSort(products, async () => {
    await run(() => idcApi.products.reorder(products.value.map((p) => p.id)), '已调整顺序')
})
const draggingId = sort.draggingId
const clusterNames = computed(() => new Map(clusters.value.map((c) => [c.id, c.name])))

/** undefined：没打开；null：新增 */
const editing = ref<IdcProductView | null>()

async function save(req: SaveIdcProductReq) {
    const id = editing.value?.id ?? null
    if (await run(() => idcApi.products.save(id, req), '已保存')) editing.value = undefined
}

/** stock 是一共可以开几台 */
const soldOut = (p: IdcProductView) => p.stock !== null && p.instances >= p.stock

function toggle(p: IdcProductView) {
    const { id, instances: _, full: __, ...req } = p
    void run(() => idcApi.products.save(id, { ...req, enabled: !p.enabled }), p.enabled ? '已下架' : '已上架')
}

async function remove(p: IdcProductView) {
    const ok = await confirm({ title: `删除产品「${p.name}」？`, action: '删除', danger: true })
    if (ok) await run(() => idcApi.products.remove(p.id), '已删除')
}
</script>

<template>
    <div class="flex min-h-0 flex-1 flex-col">
        <ModuleHeader :title="t('nav.idc.products')">
            <template #actions>
                <button
                    v-if="can('idc:create')"
                    type="button"
                    class="btn btn-primary btn-sm h-9 min-h-9 px-3.5 text-[13.5px]"
                    @click="editing = null">
                    + 新增产品
                </button>
            </template>
        </ModuleHeader>
        <SubPageTabs module="idc" />

        <main class="page-shell flex flex-1 flex-col pt-4 pb-5">
            <IdcTable
                :columns="['', '名称', '集群', '配置', '带宽 / 流量', '每月价格', '已开通', '状态', '操作']"
                :ready="ready"
                :empty="products.length === 0"
                empty-text="还没有产品">
                <tr
                    v-for="p in products"
                    :key="p.id"
                    :data-sort-id="p.id"
                    class="border-b border-base-300/40"
                    :class="draggingId === p.id && 'bg-primary/[0.07]'">
                    <td class="w-8 pr-0">
                        <DragHandle v-if="can('idc:update')" :id="p.id" :name="p.name" :sort="sort" />
                    </td>
                    <td class="font-medium">
                        {{ p.name }}
                        <span v-if="p.container" class="ml-1.5 text-[12px] font-normal text-base-content/50">容器</span>
                    </td>
                    <td>{{ clusterNames.get(p.cluster_id) }}</td>
                    <td class="num whitespace-nowrap">{{ sizeText(p) }}</td>
                    <td class="num whitespace-nowrap">
                        {{ p.rate_mbps ? `${p.rate_mbps} Mbps` : '不限速' }} /
                        {{ p.traffic_gb ? `${p.traffic_gb} GB` : '不限' }}
                    </td>
                    <td class="num font-medium">{{ formatPrice(p.price_cents, p.currency) }}</td>
                    <td class="num">
                        {{ p.instances }}<template v-if="p.stock !== null"> / {{ p.stock }}</template>
                    </td>
                    <td>
                        <span
                            class="rounded-full px-2.5 py-0.5 text-[12px] font-medium whitespace-nowrap"
                            :class="TONE_CLASS[!p.enabled ? 'muted' : soldOut(p) || p.full ? 'warning' : 'success']">
                            {{ !p.enabled ? '已下架' : soldOut(p) ? '已售罄' : p.full ? '资源不足' : '在售' }}
                        </span>
                    </td>
                    <td class="text-right">
                        <RowActions
                            :items="[
                                { label: '编辑', hidden: !can('idc:update'), onSelect: () => (editing = p) },
                                {
                                    label: p.enabled ? '下架' : '上架',
                                    hidden: !can('idc:update'),
                                    onSelect: () => toggle(p),
                                },
                                { label: '删除', danger: true, hidden: !can('idc:delete'), onSelect: () => remove(p) },
                            ]" />
                    </td>
                </tr>
            </IdcTable>
        </main>

        <ProductDialog
            :product="editing"
            :clusters="clusters"
            :pools="pools"
            :busy="busy"
            @close="editing = undefined"
            @submit="save" />
    </div>
</template>
