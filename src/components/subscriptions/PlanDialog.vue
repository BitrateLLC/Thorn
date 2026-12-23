<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue'
import { useToast } from '../../composables/useToast'
import type { NodeView, PlanBilling, SubEndpointView, SubPlanView, TrafficReset } from '../../shared/api/models'
import { subscriptionApi } from '../../shared/api/modules/subscriptions'
import { MAX_MONTHS, defaultBilling, termName, termPrice } from '../../shared/utils/plan'
import ModalShell from '../layout/ModalShell.vue'
import EditorSection from '../nodes/EditorSection.vue'
import FormField from '../ui/FormField.vue'
import Segmented from '../ui/Segmented.vue'
import Switch from '../ui/Switch.vue'

/** 新增 / 编辑套餐 */
const props = defineProps<{
    open: boolean
    /** 正在编辑的套餐；null 表示新增 */
    plan: SubPlanView | null
    endpoints: SubEndpointView[]
    nodes: NodeView[]
    /** 新增时排在最后的序号 */
    nextSort: number
}>()
const emit = defineEmits<{
    (e: 'close'): void
    (e: 'saved'): void
    /** 在这里把节点发布成了线路 */
    (e: 'published', endpoint: SubEndpointView): void
}>()

const { pushToast } = useToast()
const GIB = 1024 ** 3
const COMMON_MONTHS = [1, 2, 3, 6, 12, 24]

type NumberText = string | number
const blank = () => ({
    name: '',
    slug: '',
    description: '',
    currency: 'CNY',
    mode: 'monthly' as PlanBilling['mode'],
    price: '' as NumberText,
    lifetime: 'days' as 'days' | 'forever',
    days: 30 as NumberText,
    months: [1, 3, 6, 12],
    customMonths: true,
    /** zhe：几折 */
    discounts: [] as { months: NumberText; zhe: NumberText }[],
    traffic: 100 as NumberText,
    speed: '' as NumberText,
    devices: 3 as NumberText,
    reset: 'month_day' as TrafficReset['kind'],
    resetDay: 1 as NumberText,
    resetDays: 30 as NumberText,
    resetOnRenew: false,
    endpointIds: [] as number[],
    visible: true,
    enabled: true,
    sort: 0,
})
const form = reactive(blank())
const newMonth = ref<NumberText>('')
const saving = ref(false)

const num = (v: NumberText) => Number(String(v ?? '').trim()) || 0
/** 留空或 0 表示不限 */
const limit = (v: NumberText, scale: number) => (num(v) > 0 ? Math.round(num(v) * scale) : null)

watch(
    () => props.open,
    (open) => {
        if (!open) return
        newMonth.value = ''
        const p = props.plan
        if (!p) {
            const endpointIds = props.endpoints.filter((e) => e.enabled).map((e) => e.id)
            Object.assign(form, blank(), { endpointIds, sort: props.nextSort })
            return
        }
        const b = p.billing
        const known = new Set(props.endpoints.map((e) => e.id))
        Object.assign(form, blank(), {
            name: p.name,
            slug: p.slug,
            description: p.description,
            currency: p.currency,
            mode: b.mode,
            price: Number((p.price_cents / 100).toFixed(2)),
            lifetime: p.duration_days === 0 ? 'forever' : 'days',
            days: p.duration_days || 30,
            ...(b.mode === 'monthly' ? { months: [...b.month_options], customMonths: b.custom_months } : {}),
            discounts: b.discounts.map((d) => ({
                months: d.months,
                zhe: Number((10 - d.percent_off / 10).toFixed(1)),
            })),
            traffic: p.traffic_limit_bytes ? Number((p.traffic_limit_bytes / GIB).toFixed(4)) : '',
            speed: p.speed_limit_bps ? Number(((p.speed_limit_bps * 8) / 1_000_000).toFixed(2)) : '',
            devices: p.device_limit ?? '',
            reset: b.reset.kind,
            resetDay: b.reset.kind === 'month_day' ? b.reset.value : 1,
            resetDays: b.reset.kind === 'days' ? b.reset.value : 30,
            resetOnRenew: b.reset_on_renew,
            endpointIds: p.endpoint_ids.filter((id) => known.has(id)),
            visible: p.visible,
            enabled: p.enabled,
            sort: p.sort_order,
        })
    },
    { immediate: true },
)

const monthly = computed(() => form.mode === 'monthly')
const monthChips = computed(() => [...new Set([...COMMON_MONTHS, ...form.months])].sort((a, b) => a - b))

function toggle(list: number[], value: number): number[] {
    return list.includes(value) ? list.filter((x) => x !== value) : [...list, value]
}

function addMonth() {
    const n = Math.round(num(newMonth.value))
    if (n < 1 || n > MAX_MONTHS) {
        pushToast('warning', `月数需在 1~${MAX_MONTHS} 之间`)
        return
    }
    if (!form.months.includes(n)) form.months = [...form.months, n]
    newMonth.value = ''
}

/** 默认接着上一档往后加：6 个月 9 折，12 个月 8 折 */
function addDiscount() {
    const used = form.discounts.map((d) => num(d.months))
    const months = [6, 12, 24, 3, 36].find((m) => !used.includes(m)) ?? MAX_MONTHS
    const lowest = Math.min(10, ...form.discounts.map((d) => num(d.zhe) || 10))
    form.discounts.push({ months, zhe: Math.max(1, Number((lowest - 1).toFixed(1))) })
}

const priceCents = computed(() => Math.max(0, Math.round(num(form.price) * 100)))
const billing = computed<PlanBilling>(() => ({
    ...defaultBilling(),
    mode: form.mode,
    ...(monthly.value
        ? {
              month_options: [...form.months].sort((a, b) => a - b),
              custom_months: form.customMonths,
              discounts: form.discounts.map((d) => ({
                  months: Math.round(num(d.months)),
                  percent_off: Math.round((10 - num(d.zhe)) * 10),
              })),
          }
        : {}),
    reset:
        form.reset === 'none'
            ? { kind: 'none' }
            : { kind: form.reset, value: Math.round(num(form.reset === 'days' ? form.resetDays : form.resetDay)) },
    reset_on_renew: form.reset !== 'none' && form.resetOnRenew,
}))

const symbol = computed(() => (form.currency === 'USD' ? '$' : form.currency === 'CNY' ? '¥' : form.currency))
/** 用户在前台看到的各档价格 */
const offers = computed(() =>
    billing.value.month_options.map((m) => {
        const price = termPrice(priceCents.value, billing.value, m)
        return { months: m, off: price.off, amount: `${symbol.value}${(price.amount / 100).toFixed(2)}` }
    }),
)

/** 还没有任何线路以它为出口的节点：不发布成线路就进不了套餐 */
const unpublishedNodes = computed(() => {
    const exits = new Set(props.endpoints.map((e) => e.chain_node_ids.at(-1) ?? e.node_id))
    return props.nodes.filter((n) => n.enabled && !exits.has(n.id))
})
const publishingNodeId = ref<number | null>(null)

async function publishNode(node: NodeView) {
    publishingNodeId.value = node.id
    try {
        const ep = await subscriptionApi.createEndpoint({
            name: node.name,
            mode: 'direct',
            node_id: node.id,
            chain_node_ids: [node.id],
            host_override: null,
            port_override: null,
            sni_override: null,
            fingerprint: null,
            skip_cert_verify: false,
            rate_multiplier: 1,
            sort_order: props.endpoints.length + 1,
            enabled: true,
            client_overrides: {},
            remark: '',
        })
        emit('published', ep)
        form.endpointIds = [...form.endpointIds, ep.id]
        pushToast('success', `已新增线路「${ep.name}」，保存套餐后生效`)
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        publishingNodeId.value = null
    }
}

async function save() {
    if (!monthly.value && form.lifetime === 'days' && num(form.days) < 1) {
        pushToast('warning', '请填写有效天数')
        return
    }
    const payload = {
        slug: form.slug.trim(),
        name: form.name.trim(),
        description: form.description.trim(),
        price_cents: priceCents.value,
        currency: form.currency,
        duration_days: monthly.value ? 30 : form.lifetime === 'forever' ? 0 : Math.round(num(form.days)),
        traffic_limit_bytes: limit(form.traffic, GIB),
        speed_limit_bps: limit(form.speed, 1_000_000 / 8),
        device_limit: limit(form.devices, 1),
        endpoint_ids: form.endpointIds,
        visible: form.visible,
        enabled: form.enabled,
        sort_order: form.sort,
        billing: billing.value,
    }
    saving.value = true
    try {
        if (props.plan) await subscriptionApi.updatePlan(props.plan.id, payload)
        else await subscriptionApi.createPlan(payload)
        pushToast('success', `已${props.plan ? '更新' : '创建'}套餐「${payload.name}」`)
        emit('saved')
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        saving.value = false
    }
}
</script>

<template>
    <ModalShell
        :open="open"
        :title="plan ? `编辑套餐「${plan.name}」` : '新增套餐'"
        width="max-w-3xl"
        body-class="bg-base-200/40 p-4"
        @close="emit('close')">
        <form id="plan-form" class="flex flex-col gap-3" @submit.prevent="save">
            <EditorSection id="basic" title="基本信息">
                <div class="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
                    <FormField label="名称" for="plan-name" required>
                        <input
                            id="plan-name"
                            v-model="form.name"
                            type="text"
                            class="input input-sm w-full"
                            placeholder="Pro"
                            maxlength="100"
                            :data-autofocus="plan ? undefined : ''"
                            required />
                    </FormField>
                    <FormField label="标识（slug）" for="plan-slug" required>
                        <input
                            id="plan-slug"
                            v-model="form.slug"
                            type="text"
                            class="input input-sm num w-full"
                            placeholder="pro"
                            maxlength="64"
                            required />
                    </FormField>
                    <FormField label="简介" for="plan-desc" class="sm:col-span-2">
                        <input
                            id="plan-desc"
                            v-model="form.description"
                            type="text"
                            class="input input-sm w-full"
                            placeholder="高速中转 + 落地线路" />
                    </FormField>
                </div>
            </EditorSection>

            <EditorSection id="price" title="价格与时长">
                <template #aside>
                    <Segmented
                        v-model="form.mode"
                        label="计费方式"
                        :options="[
                            { value: 'monthly', label: '按月付费' },
                            { value: 'fixed', label: '一次性' },
                        ]" />
                </template>

                <div class="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
                    <FormField :label="monthly ? '每月价格' : '总价'" for="plan-price" required>
                        <label class="input input-sm flex w-full items-center gap-2">
                            <span class="text-base-content/50">{{ symbol }}</span>
                            <input
                                id="plan-price"
                                v-model="form.price"
                                type="number"
                                :min="monthly ? 0.01 : 0"
                                step="0.01"
                                class="num grow"
                                :placeholder="monthly ? '' : '0 为免费'"
                                required />
                        </label>
                    </FormField>
                    <FormField v-if="!monthly" label="有效期" for="plan-days">
                        <div class="flex items-center gap-2.5">
                            <Segmented
                                v-model="form.lifetime"
                                label="有效期"
                                :options="[
                                    { value: 'days', label: '限时' },
                                    { value: 'forever', label: '永久' },
                                ]" />
                            <label v-if="form.lifetime === 'days'" class="input input-sm flex min-w-0 flex-1 items-center gap-2">
                                <input
                                    id="plan-days"
                                    v-model="form.days"
                                    type="number"
                                    min="1"
                                    max="36500"
                                    class="num grow"
                                    required />
                                <span class="text-base-content/50">天</span>
                            </label>
                        </div>
                    </FormField>
                </div>

                <div v-if="monthly" class="mt-4 grid grid-cols-1 gap-x-3.5 gap-y-4 sm:grid-cols-2">
                    <FormField label="可选时长">
                        <div class="flex flex-wrap gap-1.5">
                            <button
                                v-for="m in monthChips"
                                :key="m"
                                type="button"
                                class="h-8 rounded-md border px-2.5 text-[12.5px] transition-colors"
                                :class="
                                    form.months.includes(m)
                                        ? 'border-primary/50 bg-primary/10 font-medium text-primary'
                                        : 'border-base-300 text-base-content/65 hover:border-base-content/30'
                                "
                                :aria-pressed="form.months.includes(m)"
                                @click="form.months = toggle(form.months, m)">
                                {{ m }} 个月
                            </button>
                            <span class="input input-sm flex h-8 w-32 items-center gap-1.5 pr-1">
                                <input
                                    v-model="newMonth"
                                    type="number"
                                    min="1"
                                    :max="MAX_MONTHS"
                                    class="num min-w-0 grow"
                                    placeholder="其他月数"
                                    aria-label="其他月数"
                                    @keydown.enter.prevent="addMonth" />
                                <button
                                    type="button"
                                    class="h-6 shrink-0 rounded px-1.5 text-[12px] font-medium text-primary hover:bg-primary/10 disabled:opacity-40"
                                    :disabled="!newMonth"
                                    @click="addMonth">
                                    添加
                                </button>
                            </span>
                        </div>
                        <label class="mt-3 flex w-fit cursor-pointer items-center gap-2 text-[12.5px]">
                            <Switch v-model="form.customMonths" size="xs" label="用户可以自己填月数" />
                            用户可以自己填月数
                        </label>
                    </FormField>

                    <FormField label="长期折扣">
                        <ul v-if="form.discounts.length" class="mb-2 flex flex-col gap-2">
                            <li
                                v-for="(d, i) in form.discounts"
                                :key="i"
                                class="flex items-center gap-1.5 text-[12.5px] whitespace-nowrap text-base-content/70">
                                满
                                <input
                                    v-model="d.months"
                                    type="number"
                                    min="1"
                                    :max="MAX_MONTHS"
                                    class="input input-sm num w-15"
                                    aria-label="满几个月"
                                    required />
                                个月打
                                <input
                                    v-model="d.zhe"
                                    type="number"
                                    min="0.1"
                                    max="9.9"
                                    step="0.1"
                                    class="input input-sm num w-15"
                                    aria-label="打几折"
                                    required />
                                折
                                <button
                                    type="button"
                                    class="ml-auto flex h-7 w-7 items-center justify-center rounded-md text-base-content/45 transition-colors hover:bg-error/10 hover:text-error"
                                    aria-label="删除这档折扣"
                                    @click="form.discounts.splice(i, 1)">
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
                        </ul>
                        <button
                            type="button"
                            class="h-8 rounded-md border border-dashed border-base-content/25 px-3 text-[12.5px] text-base-content/70 transition-colors hover:border-primary/50 hover:text-primary"
                            @click="addDiscount">
                            + 添加折扣
                        </button>
                    </FormField>

                    <FormField v-if="offers.length && priceCents > 0" label="用户看到的价格" class="sm:col-span-2">
                        <ul class="grid grid-cols-2 gap-2 sm:grid-cols-4">
                            <li v-for="o in offers" :key="o.months" class="rounded-md bg-base-content/[0.04] px-3 py-2">
                                <div class="flex items-center justify-between gap-2 text-[12px] text-base-content/60">
                                    {{ termName(o.months) }}
                                    <span v-if="o.off" class="num font-medium text-success">
                                        {{ Number((10 - o.off / 10).toFixed(1)) }} 折
                                    </span>
                                </div>
                                <div class="num mt-0.5 text-[14px] font-semibold">{{ o.amount }}</div>
                            </li>
                        </ul>
                    </FormField>
                </div>
            </EditorSection>

            <EditorSection id="traffic" title="流量与限制">
                <div class="grid grid-cols-1 gap-3.5 sm:grid-cols-3">
                    <FormField :label="monthly && form.reset === 'none' ? '每月流量' : '流量'" for="plan-traffic">
                        <label class="input input-sm flex w-full items-center gap-2">
                            <input
                                id="plan-traffic"
                                v-model="form.traffic"
                                type="number"
                                min="0"
                                step="any"
                                class="num min-w-0 grow"
                                placeholder="不限" />
                            <span class="text-base-content/50">GiB</span>
                        </label>
                    </FormField>
                    <FormField label="限速" for="plan-speed">
                        <label class="input input-sm flex w-full items-center gap-2">
                            <input
                                id="plan-speed"
                                v-model="form.speed"
                                type="number"
                                min="0"
                                step="any"
                                class="num min-w-0 grow"
                                placeholder="不限" />
                            <span class="text-base-content/50">Mbps</span>
                        </label>
                    </FormField>
                    <FormField label="同时在线" for="plan-devices">
                        <label class="input input-sm flex w-full items-center gap-2">
                            <input
                                id="plan-devices"
                                v-model="form.devices"
                                type="number"
                                min="0"
                                class="num min-w-0 grow"
                                placeholder="不限" />
                            <span class="text-base-content/50">台</span>
                        </label>
                    </FormField>
                </div>

                <FormField v-if="num(form.traffic) > 0" label="流量重置" class="mt-4">
                    <div class="flex flex-wrap items-center gap-x-4 gap-y-3">
                        <Segmented
                            v-model="form.reset"
                            label="流量重置"
                            :options="[
                                { value: 'month_day', label: '每月固定日期' },
                                { value: 'days', label: '从购买日起按天数' },
                                { value: 'none', label: '不重置' },
                            ]" />
                        <span
                            v-if="form.reset === 'month_day'"
                            class="flex items-center gap-2 text-[12.5px] text-base-content/70">
                            每月
                            <input
                                v-model="form.resetDay"
                                type="number"
                                min="1"
                                max="28"
                                class="input input-sm num w-16"
                                aria-label="每月几号"
                                required />
                            号
                        </span>
                        <span
                            v-else-if="form.reset === 'days'"
                            class="flex items-center gap-2 text-[12.5px] text-base-content/70">
                            每
                            <input
                                v-model="form.resetDays"
                                type="number"
                                min="1"
                                max="3650"
                                class="input input-sm num w-20"
                                aria-label="每隔几天"
                                required />
                            天
                        </span>
                        <span v-else class="text-[12.5px] text-base-content/60">
                            {{ monthly ? '买几个月就一次给几个月的流量，用完为止' : '用完为止，再次购买会累加' }}
                        </span>
                        <label
                            v-if="form.reset !== 'none'"
                            class="flex cursor-pointer items-center gap-2 text-[12.5px] sm:ml-auto">
                            <Switch v-model="form.resetOnRenew" size="xs" label="续费时也重置" />
                            续费时也重置
                        </label>
                    </div>
                </FormField>
            </EditorSection>

            <EditorSection id="routes" title="包含的线路">
                <template #aside>
                    <span class="num text-[12px] text-base-content/55">
                        已选 {{ form.endpointIds.length }} / {{ endpoints.length }}
                    </span>
                </template>
                <div v-if="endpoints.length" class="-mx-2 grid max-h-52 grid-cols-1 overflow-y-auto sm:grid-cols-2">
                    <label
                        v-for="ep in endpoints"
                        :key="ep.id"
                        class="flex cursor-pointer items-center gap-2.5 rounded-md px-2 py-1.5 text-[12.5px] hover:bg-base-content/[0.04]">
                        <input
                            type="checkbox"
                            class="checkbox checkbox-xs"
                            :checked="form.endpointIds.includes(ep.id)"
                            @change="form.endpointIds = toggle(form.endpointIds, ep.id)" />
                        <span class="truncate">{{ ep.name }}</span>
                        <span class="ml-auto shrink-0 text-[11.5px] text-base-content/50">
                            {{ ep.mode === 'chain' ? 'Relay' : ep.mode === 'forward' ? '中转' : '直连' }}
                        </span>
                    </label>
                </div>
                <p v-else-if="unpublishedNodes.length === 0" class="text-[12.5px] text-base-content/60">
                    还没有节点，请先到「节点管理」创建。
                </p>
                <div v-if="unpublishedNodes.length" :class="endpoints.length > 0 && 'mt-3'">
                    <p class="text-[12px] text-base-content/60">还没有发布成线路的节点</p>
                    <ul class="mt-1.5 flex max-h-40 flex-col gap-1 overflow-y-auto">
                        <li
                            v-for="n in unpublishedNodes"
                            :key="n.id"
                            class="flex items-center gap-2 rounded-md bg-base-content/[0.04] py-1 pr-1 pl-3 text-[12.5px]">
                            <span class="truncate">{{ n.name }}</span>
                            <span class="num text-[11.5px] text-base-content/55">{{ n.protocol }}</span>
                            <button
                                type="button"
                                class="act ml-auto shrink-0 text-primary"
                                :disabled="publishingNodeId !== null"
                                @click="publishNode(n)">
                                发布并加入
                            </button>
                        </li>
                    </ul>
                </div>
                <p v-if="form.endpointIds.length === 0" class="mt-2 text-[12px] text-error">
                    没有选择线路，用户拿到的订阅是空的。
                </p>
            </EditorSection>
        </form>

        <template #footer>
            <div class="mr-auto flex flex-wrap items-center gap-x-5 gap-y-2 text-[12.5px]">
                <label class="flex cursor-pointer items-center gap-2">
                    <Switch v-model="form.enabled" size="xs" label="启用" />
                    启用
                </label>
                <label class="flex cursor-pointer items-center gap-2">
                    <Switch v-model="form.visible" size="xs" label="前台展示" />
                    前台展示
                </label>
            </div>
            <button type="button" class="btn btn-ghost btn-sm h-8 min-h-8" @click="emit('close')">取消</button>
            <button type="submit" form="plan-form" class="btn btn-primary btn-sm h-8 min-h-8" :disabled="saving">
                <span v-if="saving" class="loading loading-spinner loading-xs" />
                保存
            </button>
        </template>
    </ModalShell>
</template>
