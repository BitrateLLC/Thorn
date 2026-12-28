<script setup lang="ts">
import { computed, reactive, watch } from 'vue'
import { useToast } from '@thorn/ui/useToast'
import type { IdcClusterView, IdcPoolView, IdcProductView, IdcSize, SaveIdcProductReq } from '@thorn/api/models'
import { blankTerms, defaultBilling, termsBilling, termsForm } from '@thorn/shared/utils/plan'
import TermFields from '../subscriptions/TermFields.vue'
import FormField from '@thorn/ui/FormField.vue'
import NumberInput from '@thorn/ui/NumberInput.vue'
import Select from '@thorn/ui/Select.vue'
import Switch from '@thorn/ui/Switch.vue'
import IdcDialog from './IdcDialog.vue'
import SizeFields from './SizeFields.vue'

/** 新增 / 编辑产品 */
const props = defineProps<{
    /** undefined：没打开；null：新增 */
    product: IdcProductView | null | undefined
    clusters: IdcClusterView[]
    pools: IdcPoolView[]
    busy: boolean
}>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'submit', req: SaveIdcProductReq): void }>()

const { pushToast } = useToast()
/** 下拉框里的「不选」 */
const NONE = 0
const TEMPLATE_STORAGE = '-'

const blank = () => ({
    name: '',
    description: '',
    cluster_id: undefined as number | undefined,
    nodes: [] as string[],
    storage: TEMPLATE_STORAGE,
    ipv4: NONE,
    ipv6: NONE,
    size: {
        cores: 1,
        memory_mb: 1024,
        disk_gb: 20,
        rate_mbps: 100,
        traffic_gb: 1024,
        snapshot_limit: 1,
    } as IdcSize,
    price: null as number | null,
    currency: 'CNY',
    terms: blankTerms(),
    stock: null as number | null,
    enabled: true,
})
const form = reactive(blank())

const cluster = computed(() => props.clusters.find((c) => c.id === form.cluster_id))
const uniq = (names: string[]) => [...new Set(names)].sort()
const nodeNames = computed(() => uniq([...(cluster.value?.nodes.map((n) => n.name) ?? []), ...form.nodes]))
const storageOptions = computed(() => [
    { value: TEMPLATE_STORAGE, label: '和模板相同' },
    ...uniq([...(cluster.value?.inventory.storages.map((s) => s.name) ?? []), form.storage])
        .filter((name) => name !== TEMPLATE_STORAGE)
        .map(
        (name) => ({ value: name, label: name }),
    ),
])
const poolOptions = (family: 4 | 6) => [
    { value: NONE, label: '无' },
    ...props.pools
        .filter((p) => p.cluster_id === form.cluster_id && p.family === family)
        .map((p) => ({ value: p.id, label: `${p.name}（剩 ${p.total - p.used}）` })),
]

/** 换集群后，原来的节点、存储和 IP 池都不适用了 */
function pickCluster() {
    form.nodes = []
    form.storage = TEMPLATE_STORAGE
    form.ipv4 = poolOptions(4)[1]?.value ?? NONE
    form.ipv6 = NONE
}

watch(
    () => props.product,
    (p) => {
        if (p === undefined) return
        Object.assign(form, blank())
        if (!p) {
            form.cluster_id = props.clusters[0]?.id
            pickCluster()
            return
        }
        const { cores, memory_mb, disk_gb, rate_mbps, traffic_gb, snapshot_limit } = p
        Object.assign(form, {
            name: p.name,
            description: p.description,
            cluster_id: p.cluster_id,
            nodes: [...p.nodes],
            storage: p.storage ?? TEMPLATE_STORAGE,
            ipv4: p.ipv4_pool_id ?? NONE,
            ipv6: p.ipv6_pool_id ?? NONE,
            size: { cores, memory_mb, disk_gb, rate_mbps, traffic_gb, snapshot_limit },
            price: p.price_cents / 100,
            currency: p.currency,
            terms: termsForm(p.billing),
            stock: p.stock,
            enabled: p.enabled,
        })
    },
)

const priceCents = computed(() => Math.max(0, Math.round((form.price ?? 0) * 100)))

function toggleNode(name: string) {
    form.nodes = form.nodes.includes(name) ? form.nodes.filter((n) => n !== name) : [...form.nodes, name]
}

function submit() {
    if (!form.cluster_id) return pushToast('warning', '请先添加 PVE 集群')
    if (!form.ipv4 && !form.ipv6) return pushToast('warning', '请至少选择一个 IP 池')
    emit('submit', {
        cluster_id: form.cluster_id,
        name: form.name.trim(),
        description: form.description.trim(),
        nodes: form.nodes,
        storage: form.storage === TEMPLATE_STORAGE ? null : form.storage,
        ipv4_pool_id: form.ipv4 || null,
        ipv6_pool_id: form.ipv6 || null,
        ...form.size,
        price_cents: priceCents.value,
        currency: form.currency,
        billing: { ...defaultBilling(), mode: 'monthly', ...termsBilling(form.terms) },
        stock: form.stock,
        enabled: form.enabled,
    })
}
</script>

<template>
    <IdcDialog
        :open="product !== undefined"
        :title="product ? `编辑产品「${product.name}」` : '新增产品'"
        :busy="busy"
        width="max-w-3xl"
        @close="emit('close')"
        @submit="submit">
        <template #aside>
            <label class="flex cursor-pointer items-center gap-2 text-[12.5px]">
                <Switch v-model="form.enabled" size="xs" label="上架" />
                上架
            </label>
        </template>

        <div class="grid grid-cols-1 gap-3.5 sm:grid-cols-3">
            <FormField label="名称" for="product-name" required>
                <input
                    id="product-name"
                    v-model="form.name"
                    class="input input-sm w-full"
                    maxlength="60"
                    data-autofocus
                    required />
            </FormField>
            <FormField label="简介" for="product-desc" class="sm:col-span-2">
                <input id="product-desc" v-model="form.description" class="input input-sm w-full" maxlength="200" />
            </FormField>
        </div>

        <section class="border-t border-base-300/60 pt-4">
            <h3 class="mb-3 text-[13px] font-semibold">配置</h3>
            <SizeFields v-model="form.size" />
        </section>

        <section class="border-t border-base-300/60 pt-4">
            <h3 class="mb-3 text-[13px] font-semibold">开在哪里</h3>
            <div class="grid grid-cols-2 gap-3.5 sm:grid-cols-4">
                <FormField label="集群" required>
                    <Select
                        v-model="form.cluster_id"
                        class="w-full"
                        :options="clusters.map((c) => ({ value: c.id, label: c.name }))"
                        @update:model-value="pickCluster" />
                </FormField>
                <FormField label="存储">
                    <Select v-model="form.storage" class="w-full" :options="storageOptions" />
                </FormField>
                <FormField label="IPv4 池">
                    <Select v-model="form.ipv4" class="w-full" :options="poolOptions(4)" />
                </FormField>
                <FormField label="IPv6 池">
                    <Select v-model="form.ipv6" class="w-full" :options="poolOptions(6)" />
                </FormField>
                <FormField v-if="nodeNames.length > 1" label="节点" class="col-span-2 sm:col-span-4">
                    <div class="flex flex-wrap gap-1.5">
                        <button
                            type="button"
                            class="h-8 rounded-md border px-2.5 text-[12.5px] transition-colors"
                            :class="
                                form.nodes.length === 0
                                    ? 'border-primary/50 bg-primary/10 font-medium text-primary'
                                    : 'border-base-300 text-base-content/65 hover:border-base-content/30'
                            "
                            :aria-pressed="form.nodes.length === 0"
                            @click="form.nodes = []">
                            全部节点
                        </button>
                        <button
                            v-for="n in nodeNames"
                            :key="n"
                            type="button"
                            class="num h-8 rounded-md border px-2.5 text-[12.5px] transition-colors"
                            :class="
                                form.nodes.includes(n)
                                    ? 'border-primary/50 bg-primary/10 font-medium text-primary'
                                    : 'border-base-300 text-base-content/65 hover:border-base-content/30'
                            "
                            :aria-pressed="form.nodes.includes(n)"
                            @click="toggleNode(n)">
                            {{ n }}
                        </button>
                    </div>
                </FormField>
            </div>
        </section>

        <section class="border-t border-base-300/60 pt-4">
            <h3 class="mb-3 text-[13px] font-semibold">价格</h3>
            <div class="mb-4 grid grid-cols-1 gap-3.5 sm:grid-cols-2">
                <FormField label="每月价格" for="product-price" required>
                    <NumberInput
                        id="product-price"
                        v-model="form.price"
                        :min="0.01"
                        :step="0.01"
                        :prefix="form.currency === 'CNY' ? '¥' : form.currency === 'USD' ? '$' : form.currency" />
                </FormField>
                <FormField label="最多开通" for="product-stock">
                    <NumberInput id="product-stock" v-model="form.stock" optional unit="台" />
                </FormField>
            </div>
            <TermFields v-model="form.terms" :price-cents="priceCents" :currency="form.currency" />
        </section>
    </IdcDialog>
</template>
