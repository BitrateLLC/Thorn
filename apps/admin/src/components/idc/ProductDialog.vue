<script setup lang="ts">
import { computed, reactive, watch } from 'vue'
import { useToast } from '@thorn/ui/useToast'
import type { IdcClusterView, IdcPoolView, IdcProductView, IdcSize, SaveIdcProductReq } from '@thorn/api/models'
import { blankTerms, defaultBilling, termsBilling, termsForm } from '@thorn/shared/utils/plan'
import TermFields from '../subscriptions/TermFields.vue'
import FormField from '@thorn/ui/FormField.vue'
import NumberInput from '@thorn/ui/NumberInput.vue'
import Segmented from '@thorn/ui/Segmented.vue'
import Select from '@thorn/ui/Select.vue'
import { sizeOf } from '@thorn/shared/utils/server'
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
        cpu_percent: null,
        disk_iops: null,
        disk_mbps: null,
        backup_limit: 0,
    } as IdcSize,
    kind: 'vm' as 'vm' | 'ct',
    packs: [] as { gb: number | null; price: number | null }[],
    /** 数据盘；价格留空为不卖 */
    disks: { step: 10, price: null, max: 1000, count: 4 } as Record<'step' | 'price' | 'max' | 'count', number | null>,
    diskBackups: false,
    /** 故障自动恢复 */
    ha: false,
    /** 用户自己加购、更换 IPv4；价格留空为不提供 */
    ips: { price: null, max: 4, replace: null } as Record<'price' | 'max' | 'replace', number | null>,
    price: null as number | null,
    /** 每小时的价格，留空为只能包月 */
    hourly: null as number | null,
    currency: 'CNY',
    terms: blankTerms(),
    stock: null as number | null,
    enabled: true,
})
const form = reactive(blank())

const yuan = (cents: number | null | undefined) => (cents == null ? null : cents / 100)
const centsOf = (price: number | null) => (price === null ? null : Math.round(price * 100))

const cluster = computed(() => props.clusters.find((c) => c.id === form.cluster_id))
const uniq = (names: string[]) => [...new Set(names)].sort()
const nodeNames = computed(() => uniq([...(cluster.value?.nodes.map((n) => n.name) ?? []), ...form.nodes]))
const storageOptions = computed(() => [
    { value: TEMPLATE_STORAGE, label: form.kind === 'ct' ? '请选择' : '和模板相同' },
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
        Object.assign(form, {
            name: p.name,
            description: p.description,
            cluster_id: p.cluster_id,
            nodes: [...p.nodes],
            storage: p.storage ?? TEMPLATE_STORAGE,
            ipv4: p.ipv4_pool_id ?? NONE,
            ipv6: p.ipv6_pool_id ?? NONE,
            size: sizeOf(p),
            kind: p.container ? 'ct' : 'vm',
            packs: p.packs.map((x) => ({ gb: x.gb, price: x.price_cents / 100 })),
            disks: p.disks
                ? {
                      step: p.disks.step_gb,
                      price: p.disks.price_cents / 100,
                      max: p.disks.max_gb,
                      count: p.disks.max_disks,
                  }
                : blank().disks,
            diskBackups: p.disks?.in_backups ?? false,
            ha: p.ha,
            ips: {
                price: yuan(p.addresses?.price_cents),
                max: p.addresses?.max ?? 4,
                replace: yuan(p.addresses?.replace_cents),
            },
            hourly: yuan(p.hourly_cents),
            price: p.price_cents / 100,
            currency: p.currency,
            terms: termsForm(p.billing),
            stock: p.stock,
            enabled: p.enabled,
        })
    },
)

/** 池子是共享公网 IP 时没有单独的 IPv4 可卖 */
const sellsIps = computed(() => props.pools.some((p) => p.id === form.ipv4 && !p.nat))

const fullBackups = computed(() => cluster.value?.features.includes('full_backups') ?? false)
/** 硬盘要在每个节点都读得到的存储上；和模板相同时，开通后才知道 */
const canHa = computed(
    () =>
        (cluster.value?.features.includes('ha') ?? false) &&
        (form.storage === TEMPLATE_STORAGE ||
            (cluster.value?.inventory.storages.some((s) => s.name === form.storage && s.shared) ?? false)),
)

const symbol = computed(() => (form.currency === 'CNY' ? '¥' : form.currency === 'USD' ? '$' : form.currency))
const priceCents = computed(() => Math.max(0, Math.round((form.price ?? 0) * 100)))

function toggleNode(name: string) {
    form.nodes = form.nodes.includes(name) ? form.nodes.filter((n) => n !== name) : [...form.nodes, name]
}

function submit() {
    if (!form.cluster_id) return pushToast('warning', '请先添加 PVE 集群')
    if (!form.ipv4 && !form.ipv6) return pushToast('warning', '请至少选择一个 IP 池')
    if (form.kind === 'ct' && form.storage === TEMPLATE_STORAGE) return pushToast('warning', '容器要选择存储')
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
        container: form.kind === 'ct',
        packs: form.size.traffic_gb
            ? form.packs.map((x) => ({ gb: x.gb ?? 0, price_cents: Math.round((x.price ?? 0) * 100) }))
            : [],
        addresses:
            sellsIps.value && (form.ips.price !== null || form.ips.replace !== null)
                ? {
                      price_cents: centsOf(form.ips.price),
                      max: form.ips.max ?? 1,
                      replace_cents: centsOf(form.ips.replace),
                  }
                : null,
        hourly_cents: form.hourly ? centsOf(form.hourly) : null,
        ha: form.ha && canHa.value,
        disks:
            form.kind === 'vm' && form.disks.price
                ? {
                      step_gb: form.disks.step ?? 0,
                      price_cents: Math.round(form.disks.price * 100),
                      max_gb: form.disks.max ?? 0,
                      max_disks: form.disks.count ?? 0,
                      in_backups: form.diskBackups && fullBackups.value,
                  }
                : null,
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
            <div class="mb-3 flex min-h-7 items-center justify-between gap-3">
                <h3 class="text-[13px] font-semibold">配置</h3>
                <Segmented
                    v-model="form.kind"
                    label="类型"
                    :options="[
                        { value: 'vm', label: '虚拟机' },
                        { value: 'ct', label: 'LXC 容器' },
                    ]" />
            </div>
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
                <label
                    v-if="canHa"
                    class="col-span-2 flex cursor-pointer items-center gap-2 text-[12.5px] sm:col-span-4">
                    <Switch v-model="form.ha" size="xs" label="故障自动恢复" />
                    节点故障时在其他节点上自动启动（硬盘要在共享存储上，只对新开的云主机生效）
                </label>
            </div>
        </section>

        <section class="border-t border-base-300/60 pt-4">
            <h3 class="mb-3 text-[13px] font-semibold">价格</h3>
            <div class="mb-4 grid grid-cols-1 gap-3.5 sm:grid-cols-3">
                <FormField label="每月价格" for="product-price" required>
                    <NumberInput
                        id="product-price"
                        v-model="form.price"
                        :min="0.01"
                        :step="0.01"
                        :prefix="symbol" />
                </FormField>
                <FormField label="每小时价格" for="product-hourly">
                    <NumberInput
                        id="product-hourly"
                        v-model="form.hourly"
                        :min="0.01"
                        :step="0.01"
                        :prefix="symbol"
                        optional
                        placeholder="只能包月" />
                </FormField>
                <FormField label="最多开通" for="product-stock">
                    <NumberInput id="product-stock" v-model="form.stock" optional unit="台" />
                </FormField>
            </div>
            <TermFields v-model="form.terms" :price-cents="priceCents" :currency="form.currency" />
            <FormField v-if="form.size.traffic_gb" label="流量包" class="mt-4">
                <ul class="flex flex-wrap items-center gap-2">
                    <li v-for="(p, i) in form.packs" :key="i" class="flex items-center gap-1.5">
                        <NumberInput v-model="p.gb" class="!w-28" :min="1" unit="GB" aria-label="流量" />
                        <NumberInput
                            v-model="p.price"
                            class="!w-28"
                            :min="0.01"
                            :step="0.01"
                            :prefix="symbol"
                            aria-label="价格" />
                        <button
                            type="button"
                            class="flex h-7 w-7 items-center justify-center rounded-md text-base-content/45 transition-colors hover:bg-error/10 hover:text-error"
                            aria-label="删除这个流量包"
                            @click="form.packs.splice(i, 1)">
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
                    </li>
                    <li v-if="form.packs.length < 10">
                        <button
                            type="button"
                            class="h-8 rounded-md border border-dashed border-base-content/25 px-3 text-[12.5px] text-base-content/70 transition-colors hover:border-primary/50 hover:text-primary"
                            @click="form.packs.push({ gb: null, price: null })">
                            + 添加流量包
                        </button>
                    </li>
                </ul>
            </FormField>
            <div v-if="form.kind === 'vm'" class="mt-4 grid grid-cols-2 gap-3.5 sm:grid-cols-4">
                <FormField label="数据盘月价（每个步长）" for="product-disk-price">
                    <NumberInput
                        id="product-disk-price"
                        v-model="form.disks.price"
                        :min="0.01"
                        :step="0.01"
                        :prefix="symbol"
                        optional
                        placeholder="不卖" />
                </FormField>
                <template v-if="form.disks.price">
                    <FormField label="步长" for="product-disk-step" required>
                        <NumberInput id="product-disk-step" v-model="form.disks.step" :min="1" unit="GB" />
                    </FormField>
                    <FormField label="单盘最大" for="product-disk-max" required>
                        <NumberInput
                            id="product-disk-max"
                            v-model="form.disks.max"
                            :min="form.disks.step ?? 1"
                            unit="GB" />
                    </FormField>
                    <FormField label="每台最多" for="product-disk-count" required>
                        <NumberInput id="product-disk-count" v-model="form.disks.count" :min="1" :max="8" unit="块" />
                    </FormField>
                    <label
                        v-if="fullBackups && form.size.backup_limit"
                        class="col-span-2 flex cursor-pointer items-center gap-2 text-[12.5px] sm:col-span-4">
                        <Switch v-model="form.diskBackups" size="xs" label="备份包含数据盘" />
                        备份时连数据盘一起备份（更占空间，恢复时数据盘也会回到备份时的样子）
                    </label>
                </template>
            </div>
            <div v-if="sellsIps" class="mt-4 grid grid-cols-2 gap-3.5 sm:grid-cols-4">
                <FormField label="加购 IPv4 月价" for="product-ip-price">
                    <NumberInput
                        id="product-ip-price"
                        v-model="form.ips.price"
                        :step="0.01"
                        :prefix="symbol"
                        optional
                        placeholder="不卖" />
                </FormField>
                <FormField v-if="form.ips.price !== null" label="每台最多" for="product-ip-max" required>
                    <NumberInput id="product-ip-max" v-model="form.ips.max" :min="1" :max="64" unit="个" />
                </FormField>
                <FormField label="更换 IPv4 一次" for="product-ip-replace">
                    <NumberInput
                        id="product-ip-replace"
                        v-model="form.ips.replace"
                        :step="0.01"
                        :prefix="symbol"
                        optional
                        placeholder="不能更换" />
                </FormField>
            </div>
        </section>
    </IdcDialog>
</template>
