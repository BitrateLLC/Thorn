<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useAuth } from '@thorn/shared/useAuth'
import { useConfirm } from '@thorn/ui/useConfirm'
import { useToast } from '@thorn/ui/useToast'
import type { CouponView, IdcProductView, SaveCouponReq, SubPlanView } from '@thorn/api/models'
import { idcApi } from '@thorn/api/idc'
import { subscriptionApi } from '@thorn/api/subscriptions'
import { MAX_MONTHS, couponOff, termPrice } from '@thorn/shared/utils/plan'
import { formatPrice } from '@thorn/shared/utils/price'
import ModalShell from '@thorn/ui/ModalShell.vue'
import RowActions from '@thorn/ui/RowActions.vue'
import Segmented from '@thorn/ui/Segmented.vue'
import Switch from '@thorn/ui/Switch.vue'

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

/** 云主机产品；看不了 IDC 的管理员没有 */
const products = ref<IdcProductView[]>([])
onMounted(async () => {
    if (!can('idc:read')) return
    try {
        products.value = await idcApi.products.list()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    }
})

type Scope = CouponView['scope']
/** 能用优惠码的：收费的套餐，或者云主机产品 */
const itemsOf = (scope: Scope) => (scope === 'plans' ? props.plans : products.value).filter((p) => p.price_cents > 0)

function scopeText(c: CouponView): string {
    const ids = c.scope === 'plans' ? c.plan_ids : c.product_ids
    if (!ids.length) return c.scope === 'plans' ? '全部套餐' : '全部云主机'
    const all: { id: number; name: string }[] = c.scope === 'plans' ? props.plans : products.value
    return ids.map((id) => all.find((p) => p.id === id)?.name ?? `#${id}`).join('、')
}

function discountText(c: CouponView): string {
    if (c.kind === 'percent') {
        if (c.value >= 100) return c.max_months ? `免费 ${c.max_months} 个月` : '免费'
        return `${Number((10 - c.value / 10).toFixed(1))} 折`
    }
    return `${c.per_month ? '每月' : '整单'}减 ¥${(c.value / 100).toFixed(2)}`
}

/** 优惠下面的补充：只优惠前几个月、能不能叠加 */
const discountNotes = (c: CouponView) =>
    [
        c.max_months && !(c.kind === 'percent' && c.value >= 100) ? `仅前 ${c.max_months} 个月` : '',
        c.stackable ? '可叠加长期折扣' : '',
    ]
        .filter(Boolean)
        .join(' · ')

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
/** 数字输入框填了内容时，v-model 给的是数字 */
type NumberText = string | number
/** 免费在后端就是减 100% */
type Mode = 'percent' | 'amount' | 'free'
const mode = ref<Mode>('percent')
const zhe = ref<NumberText>('')
const yuan = ref<NumberText>('')
const amountPer = ref<'month' | 'order'>('month')
const months = ref<NumberText>('')
const scope = ref<Scope>('plans')
const itemIds = ref<number[]>([])
const maxUses = ref<NumberText>('')
const perUser = ref<NumberText>('1')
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
    mode.value = 'percent'
    zhe.value = '8'
    yuan.value = ''
    amountPer.value = 'month'
    months.value = ''
    scope.value = 'plans'
    itemIds.value = []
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
    const free = c.kind === 'percent' && c.value >= 100
    mode.value = free ? 'free' : c.kind
    zhe.value = c.kind === 'percent' && !free ? String((100 - c.value) / 10) : ''
    yuan.value = c.kind === 'amount' ? (c.value / 100).toFixed(2) : ''
    amountPer.value = c.kind === 'amount' && !c.per_month ? 'order' : 'month'
    months.value = c.max_months?.toString() ?? ''
    scope.value = c.scope
    itemIds.value = [...(c.scope === 'plans' ? c.plan_ids : c.product_ids)]
    maxUses.value = c.max_uses?.toString() ?? ''
    perUser.value = c.per_user_limit?.toString() ?? ''
    startsDate.value = toDateInput(c.starts_at)
    // 结束时间存的是次日 0 点，显示回结束那一天
    expiresDate.value = toDateInput(c.expires_at ? c.expires_at - 1 : null)
    stackable.value = c.stackable
    enabled.value = c.enabled
    modalOpen.value = true
}

function toggleItem(id: number) {
    itemIds.value = itemIds.value.includes(id) ? itemIds.value.filter((p) => p !== id) : [...itemIds.value, id]
}

/** 两边的编号不是一回事，换了就重选 */
function setScope(next: Scope) {
    if (next !== scope.value) itemIds.value = []
    scope.value = next
}

// 免费码默认只送一个月，免得一张码买走好几年
watch(mode, (now) => {
    if (now === 'free' && String(months.value).trim() === '') months.value = '1'
})

/** 每月都算的优惠才有「优惠几个月」 */
const usesMonths = computed(() => mode.value !== 'amount' || amountPer.value === 'month')

/** 表单里的优惠；没填好时为 null */
const discount = computed(() => {
    const off = mode.value === 'free' ? 100 : Math.round(100 - Number(zhe.value) * 10)
    const cents = Math.round(Number(yuan.value) * 100)
    const filled = String(mode.value === 'amount' ? yuan.value : zhe.value).trim() !== ''
    if (mode.value === 'amount' ? !filled || !(cents > 0) : mode.value === 'percent' && !(filled && off >= 1 && off < 100))
        return null
    const limit = Number(months.value)
    return {
        kind: mode.value === 'amount' ? ('amount' as const) : ('percent' as const),
        value: mode.value === 'amount' ? cents : off,
        per_month: mode.value === 'amount' && amountPer.value === 'month',
        max_months: usesMonths.value && limit > 0 ? limit : null,
    }
})

/** 拿一个适用的套餐或产品算给管理员看：最短和最长时长各付多少 */
const example = computed(() => {
    const d = discount.value
    const usable = itemsOf(scope.value).filter((p) => itemIds.value.length === 0 || itemIds.value.includes(p.id))
    // 云主机都是按月付费的
    const byMonth = (p: { billing: SubPlanView['billing'] }) => scope.value === 'servers' || p.billing.mode === 'monthly'
    const plan = usable.find(byMonth) ?? usable[0]
    if (!d || !plan) return null
    const options = byMonth(plan) ? plan.billing.month_options : []
    const terms = options.length > 1 ? [options[0], options[options.length - 1]] : options.length ? options : [0]
    return {
        name: plan.name,
        rows: terms.map((n) => {
            const price = termPrice(plan.price_cents, plan.billing, n)
            const off = couponOff({ ...d, stackable: stackable.value }, price, Math.max(1, n))
            return {
                term: n ? `${n} 个月` : '',
                before: formatPrice(price.amount, plan.currency),
                after: off === null ? '' : formatPrice(price.amount - off, plan.currency),
            }
        }),
    }
})

function optionalCount(raw: NumberText, what: string): number | null | undefined {
    const t = String(raw).trim()
    if (t === '') return null
    const n = Number(t)
    if (!Number.isInteger(n) || n <= 0) {
        pushToast('warning', `${what}需为正整数，留空表示不限`)
        return undefined
    }
    return n
}

async function save() {
    const d = discount.value
    if (!d) {
        pushToast('warning', mode.value === 'amount' ? '请填写减免金额' : '折扣请填 0.1~9.9，例如 8 表示 8 折')
        return
    }
    const limit = usesMonths.value ? optionalCount(months.value, '优惠月数') : null
    if (limit === undefined) return
    if (mode.value === 'free' && limit === null) {
        pushToast('warning', '请填写免费几个月')
        return
    }
    const max = optionalCount(maxUses.value, '总使用次数')
    const per = optionalCount(perUser.value, '每人使用次数')
    if (max === undefined || per === undefined) return
    const payload: SaveCouponReq = {
        code: code.value.trim(),
        name: name.value.trim(),
        ...d,
        max_months: limit,
        scope: scope.value,
        plan_ids: scope.value === 'plans' ? itemIds.value : [],
        product_ids: scope.value === 'servers' ? itemIds.value : [],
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
                        <th>适用范围</th>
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
                            <div v-if="discountNotes(c)" class="sub text-[12px]">{{ discountNotes(c) }}</div>
                        </td>
                        <td>
                            <span class="text-[12.5px]">{{ scopeText(c) }}</span>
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
                <Segmented
                    v-model="mode"
                    label="优惠方式"
                    size="md"
                    block
                    :options="[
                        { value: 'percent', label: '打折' },
                        { value: 'amount', label: '减金额' },
                        { value: 'free', label: '免费' },
                    ]" />
            </div>

            <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <div v-if="mode === 'percent'">
                    <label class="field-label" for="coupon-zhe">折扣</label>
                    <label class="input input-sm flex w-full items-center gap-2">
                        <input
                            id="coupon-zhe"
                            v-model="zhe"
                            type="number"
                            min="0.1"
                            max="9.9"
                            step="0.1"
                            class="num grow"
                            placeholder="8"
                            required />
                        <span class="text-base-content/50">折</span>
                    </label>
                </div>
                <div v-else-if="mode === 'amount'">
                    <label class="field-label" for="coupon-yuan">减免金额</label>
                    <div class="flex items-center gap-2">
                        <label class="input input-sm flex min-w-0 flex-1 items-center gap-2">
                            <span class="text-base-content/50">¥</span>
                            <input
                                id="coupon-yuan"
                                v-model="yuan"
                                type="number"
                                min="0.01"
                                step="0.01"
                                class="num min-w-0 grow"
                                placeholder="10"
                                required />
                        </label>
                        <Segmented
                            v-model="amountPer"
                            label="怎么减"
                            :options="[
                                { value: 'month', label: '每月' },
                                { value: 'order', label: '整单' },
                            ]" />
                    </div>
                </div>
                <div v-if="usesMonths">
                    <label class="field-label" for="coupon-months">
                        {{ mode === 'free' ? '免费时长' : '优惠前几个月' }}
                    </label>
                    <label class="input input-sm flex w-full items-center gap-2">
                        <input
                            id="coupon-months"
                            v-model="months"
                            type="number"
                            min="1"
                            :max="MAX_MONTHS"
                            class="num grow"
                            :placeholder="mode === 'free' ? '1' : '留空不限'"
                            :required="mode === 'free'" />
                        <span class="text-base-content/50">个月</span>
                    </label>
                </div>
            </div>

            <dl v-if="example" class="flex flex-col gap-1.5 rounded-lg bg-base-200/70 px-3 py-2.5 text-[12.5px]">
                <div v-for="row in example.rows" :key="row.term" class="flex items-baseline justify-between gap-4">
                    <dt class="text-base-content/65">{{ example.name }} {{ row.term }}</dt>
                    <dd v-if="row.after" class="num">
                        <span class="mr-2 text-base-content/45 line-through">{{ row.before }}</span>
                        <span class="font-medium">{{ row.after }}</span>
                    </dd>
                    <dd v-else class="text-warning">已有长期折扣，不能用</dd>
                </div>
            </dl>

            <div>
                <span class="field-label">适用范围</span>
                <Segmented
                    :model-value="scope"
                    label="适用范围"
                    size="md"
                    block
                    class="mb-2.5"
                    :options="[
                        { value: 'plans', label: '订阅套餐' },
                        { value: 'servers', label: '云主机', disabled: !can('idc:read') },
                    ]"
                    @update:model-value="setScope" />
                <div class="flex flex-wrap gap-1.5">
                    <button
                        type="button"
                        class="rounded-md border px-2.5 py-1 text-[12.5px] transition-colors"
                        :class="
                            itemIds.length === 0
                                ? 'border-primary/50 bg-primary/10 text-primary'
                                : 'border-base-300 text-base-content/70 hover:border-base-content/30'
                        "
                        :aria-pressed="itemIds.length === 0"
                        @click="itemIds = []">
                        全部
                    </button>
                    <button
                        v-for="p in itemsOf(scope)"
                        :key="p.id"
                        type="button"
                        class="rounded-md border px-2.5 py-1 text-[12.5px] transition-colors"
                        :class="
                            itemIds.includes(p.id)
                                ? 'border-primary/50 bg-primary/10 text-primary'
                                : 'border-base-300 text-base-content/70 hover:border-base-content/30'
                        "
                        :aria-pressed="itemIds.includes(p.id)"
                        @click="toggleItem(p.id)">
                        {{ p.name }}
                    </button>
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
