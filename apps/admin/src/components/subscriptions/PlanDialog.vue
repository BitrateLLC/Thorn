<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue'
import { useToast } from '@thorn/ui/useToast'
import type { NodeView, PlanBilling, SubEndpointView, SubPlanView, TrafficReset } from '@thorn/api/models'
import { subscriptionApi } from '@thorn/api/subscriptions'
import { MBPS, toMbps } from '@thorn/shared/utils/limits'
import { blankTerms, defaultBilling, termsBilling, termsForm } from '@thorn/shared/utils/plan'
import ModalShell from '@thorn/ui/ModalShell.vue'
import EditorSection from '../nodes/EditorSection.vue'
import FormField from '@thorn/ui/FormField.vue'
import Segmented from '@thorn/ui/Segmented.vue'
import Switch from '@thorn/ui/Switch.vue'
import TermFields from './TermFields.vue'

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
    terms: blankTerms(),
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
const saving = ref(false)

const num = (v: NumberText) => Number(String(v ?? '').trim()) || 0
/** 留空或 0 表示不限 */
const limit = (v: NumberText, scale: number) => (num(v) > 0 ? Math.round(num(v) * scale) : null)

watch(
    () => props.open,
    (open) => {
        if (!open) return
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
            ...(b.mode === 'monthly' ? { terms: termsForm(b) } : {}),
            traffic: p.traffic_limit_bytes ? Number((p.traffic_limit_bytes / GIB).toFixed(4)) : '',
            speed: p.speed_limit_bps ? toMbps(p.speed_limit_bps) : '',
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

function toggle(list: number[], value: number): number[] {
    return list.includes(value) ? list.filter((x) => x !== value) : [...list, value]
}

const priceCents = computed(() => Math.max(0, Math.round(num(form.price) * 100)))
const billing = computed<PlanBilling>(() => ({
    ...defaultBilling(),
    mode: form.mode,
    ...(monthly.value ? termsBilling(form.terms) : {}),
    reset:
        form.reset === 'none'
            ? { kind: 'none' }
            : { kind: form.reset, value: Math.round(num(form.reset === 'days' ? form.resetDays : form.resetDay)) },
    reset_on_renew: form.reset !== 'none' && form.resetOnRenew,
}))

const symbol = computed(() => (form.currency === 'USD' ? '$' : form.currency === 'CNY' ? '¥' : form.currency))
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
        speed_limit_bps: limit(form.speed, MBPS),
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

                <TermFields
                    v-if="monthly"
                    v-model="form.terms"
                    class="mt-4"
                    :price-cents="priceCents"
                    :currency="form.currency" />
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
