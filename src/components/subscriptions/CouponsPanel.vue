<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useAuth } from '../../composables/useAuth'
import { useConfirm } from '../../composables/useConfirm'
import { useToast } from '../../composables/useToast'
import type { CouponView, SaveCouponReq, SubPlanView } from '../../shared/api/models'
import { subscriptionApi } from '../../shared/api/modules/subscriptions'
import ModalShell from '../layout/ModalShell.vue'
import Switch from '../ui/Switch.vue'
import RowActions from '../ui/RowActions.vue'

/**
 * 优惠管理：优惠码列表与编辑弹窗。
 * 用户在门户下单时填写优惠码；待支付与已支付的订单都算一次使用，取消订单会归还次数。
 */
const props = defineProps<{ plans: SubPlanView[] }>()

const { hasPermission: can } = useAuth()
const { pushToast } = useToast()
const { confirm } = useConfirm()

const coupons = ref<CouponView[]>([])
const loading = ref(false)

async function reload() {
    loading.value = true
    try {
        coupons.value = await subscriptionApi.listCoupons()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        loading.value = false
    }
}
onMounted(() => void reload())

const planName = (id: number) => props.plans.find((p) => p.id === id)?.name ?? `#${id}`

function discountText(c: Pick<CouponView, 'kind' | 'value'>): string {
    if (c.kind === 'percent') return c.value === 100 ? '免费' : `${10 - c.value / 10} 折`
    return `减 ¥${(c.value / 100).toFixed(2)}`
}

function dateText(ts: number | null): string {
    return ts ? new Date(ts * 1000).toLocaleDateString('zh-CN') : ''
}

function validityText(c: CouponView): string {
    if (!c.starts_at && !c.expires_at) return '长期有效'
    if (!c.starts_at) return `${dateText(c.expires_at)} 前`
    if (!c.expires_at) return `${dateText(c.starts_at)} 起`
    return `${dateText(c.starts_at)} – ${dateText(c.expires_at)}`
}

/** 状态：停用 / 未开始 / 已过期 / 已用完 / 生效中 */
function stateOf(c: CouponView): { label: string; tone: string } {
    const now = Date.now() / 1000
    if (!c.enabled) return { label: '已停用', tone: 'bg-base-content/[0.07] text-base-content/55' }
    if (c.starts_at && now < c.starts_at) return { label: '未开始', tone: 'bg-info/10 text-info' }
    if (c.expires_at && now >= c.expires_at)
        return { label: '已过期', tone: 'bg-base-content/[0.07] text-base-content/55' }
    if (c.max_uses !== null && c.used >= c.max_uses) return { label: '已用完', tone: 'bg-warning/10 text-warning' }
    return { label: '生效中', tone: 'bg-success/10 text-success' }
}

// ---- 编辑弹窗 ----
const modalOpen = ref(false)
const editing = ref<CouponView | null>(null)
const saving = ref(false)
const code = ref('')
const name = ref('')
const kind = ref<'percent' | 'amount'>('percent')
/** 折扣：percent 时填几折（如 8 折），amount 时填减免金额（元） */
const amountText = ref('')
const planIds = ref<number[]>([])
const maxUses = ref('')
const perUser = ref('1')
const startsDate = ref('')
const expiresDate = ref('')
const stackable = ref(false)
const enabled = ref(true)

function toDateInput(ts: number | null): string {
    if (!ts) return ''
    const d = new Date(ts * 1000)
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
}

/** 开始日取当天 0 点，结束日取次日 0 点（即包含结束那一天） */
function fromDateInput(raw: string, endOfDay: boolean): number | null {
    const [y, m, d] = raw.split('-').map(Number)
    if (!y || !m || !d) return null
    return Math.floor(new Date(y, m - 1, endOfDay ? d + 1 : d).getTime() / 1000)
}

function openCreate() {
    editing.value = null
    code.value = ''
    name.value = ''
    kind.value = 'percent'
    amountText.value = '8'
    planIds.value = []
    maxUses.value = ''
    perUser.value = '1'
    startsDate.value = ''
    expiresDate.value = ''
    stackable.value = false
    enabled.value = true
    modalOpen.value = true
}

function openEdit(c: CouponView) {
    editing.value = c
    code.value = c.code
    name.value = c.name
    kind.value = c.kind
    amountText.value = c.kind === 'percent' ? String((100 - c.value) / 10) : (c.value / 100).toFixed(2)
    planIds.value = [...c.plan_ids]
    maxUses.value = c.max_uses?.toString() ?? ''
    perUser.value = c.per_user_limit?.toString() ?? ''
    startsDate.value = toDateInput(c.starts_at)
    // 结束时间存的是次日 0 点，显示回结束那一天
    expiresDate.value = toDateInput(c.expires_at ? c.expires_at - 1 : null)
    stackable.value = c.stackable
    enabled.value = c.enabled
    modalOpen.value = true
}

function togglePlan(id: number) {
    planIds.value = planIds.value.includes(id) ? planIds.value.filter((p) => p !== id) : [...planIds.value, id]
}

const preview = computed(() => {
    const v = Number(amountText.value)
    if (!Number.isFinite(v) || v <= 0) return ''
    if (kind.value === 'percent') return v >= 10 ? '' : `原价 ¥100 的套餐实付 ¥${(v * 10).toFixed(2)}`
    return `每单减 ¥${v.toFixed(2)}，不会减到 0 以下`
})

function optionalCount(raw: string, what: string): number | null | undefined {
    const t = raw.trim()
    if (t === '') return null
    const n = Number(t)
    if (!Number.isInteger(n) || n <= 0) {
        pushToast('warning', `${what}需为正整数，留空表示不限`)
        return undefined
    }
    return n
}

async function save() {
    const v = Number(amountText.value)
    let value: number
    if (kind.value === 'percent') {
        if (!Number.isFinite(v) || v < 0 || v >= 10) {
            pushToast('warning', '折扣请填 0~9.9 之间的数字，例如 8 表示 8 折，0 表示免费')
            return
        }
        value = Math.round(100 - v * 10)
    } else {
        if (!Number.isFinite(v) || v <= 0) {
            pushToast('warning', '请填写减免金额')
            return
        }
        value = Math.round(v * 100)
    }
    const max = optionalCount(maxUses.value, '总使用次数')
    const per = optionalCount(perUser.value, '每人使用次数')
    if (max === undefined || per === undefined) return
    const payload: SaveCouponReq = {
        code: code.value.trim(),
        name: name.value.trim(),
        kind: kind.value,
        value,
        plan_ids: planIds.value,
        max_uses: max,
        per_user_limit: per,
        starts_at: fromDateInput(startsDate.value, false),
        expires_at: fromDateInput(expiresDate.value, true),
        stackable: stackable.value,
        enabled: enabled.value,
    }
    saving.value = true
    try {
        if (editing.value) {
            await subscriptionApi.updateCoupon(editing.value.id, payload)
            pushToast('success', `已保存优惠码 ${payload.code.toUpperCase()}`)
        } else {
            await subscriptionApi.createCoupon(payload)
            pushToast('success', `已创建优惠码 ${payload.code.toUpperCase()}`)
        }
        modalOpen.value = false
        await reload()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        saving.value = false
    }
}

async function toggleEnabled(c: CouponView) {
    try {
        await subscriptionApi.updateCoupon(c.id, { ...c, enabled: !c.enabled })
        pushToast('info', `${c.enabled ? '已停用' : '已启用'}优惠码 ${c.code}`)
        await reload()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    }
}

async function remove(c: CouponView) {
    const ok = await confirm({
        title: `删除优惠码「${c.code}」？`,
        body: '用过它的订单会保留优惠记录。',
        action: '删除',
        danger: true,
    })
    if (!ok) return
    try {
        await subscriptionApi.deleteCoupon(c.id)
        pushToast('info', `已删除优惠码 ${c.code}`)
        await reload()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    }
}

defineExpose({ openCreate, reload })
</script>

<template>
    <section class="panel overflow-hidden">
        <div v-if="!loading && coupons.length === 0" class="py-12 text-center text-[12px] text-base-content/55">
            暂无优惠码。点击右上角「新增优惠码」创建，用户在门户下单时填写即可享受优惠。
        </div>

        <div v-else class="overflow-x-auto">
            <table class="table table-sm w-full text-[13px]">
                <thead>
                    <tr class="border-b border-base-300/60 text-[12px] text-base-content/60">
                        <th>优惠码</th>
                        <th>优惠</th>
                        <th>适用套餐</th>
                        <th>已使用</th>
                        <th>有效期</th>
                        <th>状态</th>
                        <th class="text-right">操作</th>
                    </tr>
                </thead>
                <tbody>
                    <tr v-for="c in coupons" :key="c.id" class="border-b border-base-300/40">
                        <td>
                            <div class="num font-medium">{{ c.code }}</div>
                            <div v-if="c.name" class="sub text-[12px]">{{ c.name }}</div>
                        </td>
                        <td>
                            <div class="font-medium">{{ discountText(c) }}</div>
                            <div v-if="c.stackable" class="sub text-[12px]">可叠加长期折扣</div>
                        </td>
                        <td>
                            <span v-if="c.plan_ids.length === 0" class="sub">全部套餐</span>
                            <span v-else class="text-[11.5px]">{{ c.plan_ids.map(planName).join('、') }}</span>
                        </td>
                        <td class="num text-[11.5px]">
                            {{ c.used }} / {{ c.max_uses ?? '不限' }}
                            <div class="sub text-[10.5px]">
                                {{ c.per_user_limit === null ? '每人不限' : `每人 ${c.per_user_limit} 次` }}
                            </div>
                        </td>
                        <td class="num text-[11.5px]">{{ validityText(c) }}</td>
                        <td>
                            <span class="rounded-full px-2 py-0.5 text-[12px] font-medium" :class="stateOf(c).tone">
                                {{ stateOf(c).label }}
                            </span>
                        </td>
                        <td class="text-right">
                            <RowActions
                                :items="[
                                    { label: '编辑', hidden: !can('coupons:update'), onSelect: () => openEdit(c) },
                                    {
                                        label: c.enabled ? '停用' : '启用',
                                        hidden: !can('coupons:update'),
                                        onSelect: () => toggleEnabled(c),
                                    },
                                    {
                                        label: '删除',
                                        danger: true,
                                        hidden: !can('coupons:delete'),
                                        onSelect: () => remove(c),
                                    },
                                ]" />
                        </td>
                    </tr>
                </tbody>
            </table>
        </div>
    </section>

    <ModalShell
        :open="modalOpen"
        :title="editing ? `编辑优惠码 ${editing.code}` : '新增优惠码'"
        width="max-w-xl"
        @close="modalOpen = false">
        <form id="coupon-form" class="flex flex-col gap-3.5" @submit.prevent="save">
            <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <div>
                    <label class="field-label" for="coupon-code">优惠码</label>
                    <input
                        id="coupon-code"
                        v-model="code"
                        type="text"
                        class="input input-sm num w-full uppercase"
                        placeholder="SPRING20"
                        maxlength="32"
                        data-autofocus
                        required />
                </div>
                <div>
                    <label class="field-label" for="coupon-name">名称（可留空）</label>
                    <input
                        id="coupon-name"
                        v-model="name"
                        type="text"
                        class="input input-sm w-full"
                        placeholder="春季活动"
                        maxlength="60" />
                </div>
            </div>

            <div>
                <span class="field-label">优惠方式</span>
                <div class="flex flex-wrap items-center gap-2">
                    <div class="glass-soft inline-flex gap-1 rounded-lg p-1">
                        <button
                            v-for="k in [
                                { id: 'percent', label: '打折' },
                                { id: 'amount', label: '减金额' },
                            ] as const"
                            :key="k.id"
                            type="button"
                            class="rounded-md px-3 py-1 text-[12.5px] transition-colors"
                            :class="
                                kind === k.id
                                    ? 'bg-base-100 font-medium shadow-sm'
                                    : 'text-base-content/60 hover:text-base-content'
                            "
                            @click="
                                () => {
                                    kind = k.id
                                    amountText = k.id === 'percent' ? '8' : '10'
                                }
                            ">
                            {{ k.label }}
                        </button>
                    </div>
                    <div class="flex items-center gap-1.5">
                        <span v-if="kind === 'amount'" class="text-[13px] text-base-content/60">减 ¥</span>
                        <input
                            v-model="amountText"
                            type="number"
                            :step="kind === 'percent' ? 0.5 : 0.01"
                            min="0"
                            class="input input-sm num w-24" />
                        <span v-if="kind === 'percent'" class="text-[13px] text-base-content/60">折</span>
                    </div>
                </div>
                <p v-if="preview" class="sub mt-1">{{ preview }}</p>
            </div>

            <div>
                <span class="field-label">适用套餐（都不选表示全部套餐）</span>
                <div class="flex flex-wrap gap-1.5">
                    <button
                        v-for="p in plans.filter((p) => p.price_cents > 0)"
                        :key="p.id"
                        type="button"
                        class="rounded-md border px-2.5 py-1 text-[12.5px] transition-colors"
                        :class="
                            planIds.includes(p.id)
                                ? 'border-primary/50 bg-primary/10 text-primary'
                                : 'border-base-300 text-base-content/70 hover:border-base-content/30'
                        "
                        :aria-pressed="planIds.includes(p.id)"
                        @click="togglePlan(p.id)">
                        {{ p.name }}
                    </button>
                    <span v-if="plans.every((p) => p.price_cents <= 0)" class="sub">还没有付费套餐</span>
                </div>
            </div>

            <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <div>
                    <label class="field-label" for="coupon-max">总使用次数</label>
                    <input
                        id="coupon-max"
                        v-model="maxUses"
                        type="number"
                        min="1"
                        class="input input-sm num w-full"
                        placeholder="留空不限" />
                </div>
                <div>
                    <label class="field-label" for="coupon-per">每人使用次数</label>
                    <input
                        id="coupon-per"
                        v-model="perUser"
                        type="number"
                        min="1"
                        class="input input-sm num w-full"
                        placeholder="留空不限" />
                </div>
                <div>
                    <label class="field-label" for="coupon-start">开始日期</label>
                    <input id="coupon-start" v-model="startsDate" type="date" class="input input-sm num w-full" />
                </div>
                <div>
                    <label class="field-label" for="coupon-end">结束日期（含当天）</label>
                    <input id="coupon-end" v-model="expiresDate" type="date" class="input input-sm num w-full" />
                </div>
            </div>

            <div class="flex items-center justify-between gap-4">
                <span class="text-[13px]">可与长期折扣同时使用</span>
                <Switch v-model="stackable" label="可与长期折扣同时使用" />
            </div>
            <div class="flex items-center justify-between gap-4">
                <span class="text-[13px]">启用</span>
                <Switch v-model="enabled" label="启用" />
            </div>
        </form>
        <template #footer>
            <button type="button" class="btn btn-ghost btn-sm h-8 min-h-8" @click="modalOpen = false">取消</button>
            <button type="submit" form="coupon-form" class="btn btn-primary btn-sm h-8 min-h-8" :disabled="saving">
                <span v-if="saving" class="loading loading-spinner loading-xs" />
                {{ editing ? '保存' : '创建优惠码' }}
            </button>
        </template>
    </ModalShell>
</template>
