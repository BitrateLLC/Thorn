<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useAuth } from '@thorn/shared/useAuth'
import { useToast } from '@thorn/ui/useToast'
import type { GiftEffect, GiftShop, GiftView, IdcProductView, IssuedGiftsView, SubPlanView } from '@thorn/api/models'
import { giftApi } from '@thorn/api/gifts'
import { MAX_MONTHS, giftOff, termPrice } from '@thorn/shared/utils/plan'
import { formatPrice } from '@thorn/shared/utils/price'
import ModalShell from '@thorn/ui/ModalShell.vue'
import Segmented from '@thorn/ui/Segmented.vue'
import Switch from '@thorn/ui/Switch.vue'
import { KINDS, type GiftKind, giftPermission } from './gift'

/** 新建或编辑一批礼品卡。建好之后种类、发放方式和面值不能再改，打折卡的优惠可以 */
const props = defineProps<{ gift: GiftView | 'new' | null; plans: SubPlanView[]; products: IdcProductView[] }>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'saved', result: IssuedGiftsView | null): void }>()

const { hasPermission: can } = useAuth()
const { pushToast } = useToast()

/** 能用打折卡的：收费的套餐，或者云主机产品 */
const itemsOf = (shop: GiftShop) => (shop === 'plans' ? props.plans : props.products).filter((p) => p.price_cents > 0)
const old = computed(() => (props.gift === 'new' ? null : props.gift))

const kind = ref<GiftKind>('discount')
/** 一人一码，或者大家共用一个通用码 */
const own = ref<'own' | 'shared'>('own')
const saving = ref(false)
const code = ref('')
const name = ref('')
/** 数字输入框填了内容时，v-model 给的是数字 */
type NumberText = string | number
const count = ref<NumberText>('10')
const money = ref<NumberText>('')
const currency = ref('CNY')
/** 免费在后端就是减 100% */
type Mode = 'percent' | 'amount' | 'free'
const mode = ref<Mode>('percent')
const zhe = ref<NumberText>('')
const yuan = ref<NumberText>('')
const amountPer = ref<'month' | 'order'>('month')
const months = ref<NumberText>('')
const scope = ref<GiftShop>('plans')
const itemIds = ref<number[]>([])
const maxUses = ref<NumberText>('')
const perUser = ref<NumberText>('1')
const startsDate = ref('')
const expiresDate = ref('')
const stackable = ref(false)
const enabled = ref(true)

const shared = computed(() => own.value === 'shared')
const currencies = computed(() => [
    ...new Set(['CNY', ...props.plans.map((p) => p.currency), ...props.products.map((p) => p.currency), currency.value]),
])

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

/** 打开时填表；关闭时不动，免得关闭动画里内容跳变 */
watch(
    () => props.gift,
    (g) => {
        if (!g) return
        const from = g === 'new' ? null : g
        const e = from?.effect
        kind.value = e?.kind ?? KINDS.find((k) => can(giftPermission(k.value, 'create')))?.value ?? 'discount'
        own.value = from?.code ? 'shared' : 'own'
        code.value = from?.code ?? ''
        name.value = from?.name ?? ''
        count.value = '10'
        money.value = e?.kind === 'balance' ? (e.cents / 100).toFixed(2) : ''
        currency.value = e?.kind === 'balance' ? e.currency : 'CNY'
        const d = e?.kind === 'discount' ? e : null
        const free = d?.unit === 'percent' && d.value >= 100
        mode.value = free ? 'free' : (d?.unit ?? 'percent')
        zhe.value = d ? (d.unit === 'percent' && !free ? String((100 - d.value) / 10) : '') : '8'
        yuan.value = d?.unit === 'amount' ? (d.value / 100).toFixed(2) : ''
        amountPer.value = d?.unit === 'amount' && !d.per_month ? 'order' : 'month'
        months.value = d?.max_months?.toString() ?? ''
        stackable.value = d?.stackable ?? false
        scope.value = e && e.kind !== 'balance' ? e.scope : 'plans'
        itemIds.value = d ? [...(d.scope === 'plans' ? d.plan_ids : d.product_ids)] : []
        maxUses.value = from?.max_uses?.toString() ?? ''
        perUser.value = from ? (from.per_user_limit?.toString() ?? '') : '1'
        startsDate.value = toDateInput(from?.starts_at ?? null)
        // 结束时间存的是次日 0 点，显示回结束那一天
        expiresDate.value = toDateInput(from?.expires_at ? from.expires_at - 1 : null)
        enabled.value = from?.enabled ?? true
    },
    { immediate: true },
)
// 余额卡等于钱，不能共用一个码
watch(kind, (now) => {
    if (now === 'balance') own.value = 'own'
})

function toggleItem(id: number) {
    itemIds.value = itemIds.value.includes(id) ? itemIds.value.filter((p) => p !== id) : [...itemIds.value, id]
}

/** 两边的编号不是一回事，换了就重选 */
function setScope(next: GiftShop) {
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
        unit: mode.value === 'amount' ? ('amount' as const) : ('percent' as const),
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
            const off = giftOff({ ...d, stackable: stackable.value }, price, Math.max(1, n))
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

/** 表单里的卡；没填好时提示并返回 null */
function effect(): GiftEffect | null {
    if (kind.value === 'traffic_reset') return { kind: 'traffic_reset', scope: scope.value }
    if (kind.value === 'balance') {
        const cents = Math.round(Number(money.value) * 100)
        if (cents > 0) return { kind: 'balance', cents, currency: currency.value }
        pushToast('warning', '请填写面值')
        return null
    }
    const d = discount.value
    if (!d) {
        pushToast('warning', mode.value === 'amount' ? '请填写减免金额' : '折扣请填 0.1~9.9，例如 8 表示 8 折')
        return null
    }
    const limit = usesMonths.value ? optionalCount(months.value, '优惠月数') : null
    if (limit === undefined) return null
    if (mode.value === 'free' && limit === null) {
        pushToast('warning', '请填写免费几个月')
        return null
    }
    return {
        kind: 'discount',
        ...d,
        max_months: limit,
        scope: scope.value,
        plan_ids: scope.value === 'plans' ? itemIds.value : [],
        product_ids: scope.value === 'servers' ? itemIds.value : [],
        stackable: stackable.value,
    }
}

async function save() {
    const what = effect()
    if (!what) return
    const max = shared.value ? optionalCount(maxUses.value, '总使用次数') : null
    const per = optionalCount(perUser.value, '每人使用次数')
    if (max === undefined || per === undefined) return
    const req = {
        name: name.value.trim(),
        effect: what,
        code: shared.value ? code.value.trim() : null,
        max_uses: max,
        per_user_limit: per,
        starts_at: fromDateInput(startsDate.value, false),
        expires_at: fromDateInput(expiresDate.value, true),
        enabled: enabled.value,
    }
    saving.value = true
    try {
        if (old.value) {
            await giftApi.update(old.value.id, req)
            pushToast('success', '已保存')
            emit('saved', null)
        } else {
            const result = await giftApi.create({ ...req, count: shared.value ? undefined : Number(count.value) })
            if (shared.value) pushToast('success', `已创建通用码 ${result.gift.code}`)
            emit('saved', result)
        }
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        saving.value = false
    }
}
</script>

<template>
    <ModalShell :open="gift !== null" :title="old ? '编辑礼品卡' : '新增礼品卡'" width="max-w-xl" @close="emit('close')">
        <form id="gift-form" class="flex flex-col gap-3.5" @submit.prevent="save">
            <template v-if="!old">
                <div>
                    <span class="field-label">种类</span>
                    <Segmented
                        v-model="kind"
                        label="种类"
                        size="md"
                        block
                        :options="KINDS.map((k) => ({ ...k, disabled: !can(giftPermission(k.value, 'create')) }))" />
                </div>
                <div v-if="kind !== 'balance'">
                    <span class="field-label">发放方式</span>
                    <Segmented
                        v-model="own"
                        label="发放方式"
                        size="md"
                        block
                        :options="[
                            { value: 'own', label: '一人一码' },
                            { value: 'shared', label: '通用码' },
                        ]" />
                </div>
            </template>

            <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <div v-if="shared">
                    <label class="field-label" for="gift-code">通用码</label>
                    <input
                        id="gift-code"
                        v-model="code"
                        type="text"
                        class="input input-sm num w-full uppercase"
                        placeholder="SPRING20"
                        maxlength="32"
                        required />
                </div>
                <div v-else-if="!old">
                    <label class="field-label" for="gift-count">生成数量</label>
                    <label class="input input-sm flex w-full items-center gap-2">
                        <input
                            id="gift-count"
                            v-model="count"
                            type="number"
                            min="1"
                            max="1000"
                            class="num grow"
                            required />
                        <span class="text-base-content/50">张</span>
                    </label>
                </div>
                <div>
                    <label class="field-label" for="gift-name">备注名（可留空）</label>
                    <input
                        id="gift-name"
                        v-model="name"
                        type="text"
                        class="input input-sm w-full"
                        placeholder="春季活动"
                        maxlength="60" />
                </div>
            </div>

            <div v-if="kind === 'balance'">
                <label class="field-label" for="gift-money">面值</label>
                <div class="flex items-center gap-2">
                    <input
                        id="gift-money"
                        v-model="money"
                        type="number"
                        min="0.01"
                        max="1000000"
                        step="0.01"
                        class="input input-sm num min-w-0 flex-1"
                        placeholder="50"
                        :disabled="old !== null"
                        required />
                    <Segmented
                        v-if="currencies.length > 1 && !old"
                        v-model="currency"
                        label="货币"
                        :options="currencies.map((c) => ({ value: c, label: c }))" />
                    <span v-else class="text-[13px] text-base-content/60">{{ currency }}</span>
                </div>
            </div>

            <div v-else-if="kind === 'traffic_reset' && !old">
                <span class="field-label">重置谁的流量</span>
                <Segmented
                    v-model="scope"
                    label="重置谁的流量"
                    size="md"
                    block
                    :options="[
                        { value: 'plans', label: '订阅套餐' },
                        { value: 'servers', label: '云主机' },
                    ]" />
            </div>

            <template v-else-if="kind === 'discount'">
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
                        <label class="field-label" for="gift-zhe">折扣</label>
                        <label class="input input-sm flex w-full items-center gap-2">
                            <input
                                id="gift-zhe"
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
                        <label class="field-label" for="gift-yuan">减免金额</label>
                        <div class="flex items-center gap-2">
                            <label class="input input-sm flex min-w-0 flex-1 items-center gap-2">
                                <span class="text-base-content/50">¥</span>
                                <input
                                    id="gift-yuan"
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
                        <label class="field-label" for="gift-months">
                            {{ mode === 'free' ? '免费时长' : '优惠前几个月' }}
                        </label>
                        <label class="input input-sm flex w-full items-center gap-2">
                            <input
                                id="gift-months"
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
            </template>

            <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <div v-if="shared">
                    <label class="field-label" for="gift-max">总使用次数</label>
                    <input
                        id="gift-max"
                        v-model="maxUses"
                        type="number"
                        min="1"
                        class="input input-sm num w-full"
                        placeholder="留空不限" />
                </div>
                <div :class="!shared && 'sm:col-span-2'">
                    <label class="field-label" for="gift-per">{{ shared ? '每人使用次数' : '每人最多用几张' }}</label>
                    <input
                        id="gift-per"
                        v-model="perUser"
                        type="number"
                        min="1"
                        class="input input-sm num w-full"
                        :placeholder="shared && kind !== 'discount' ? '必填' : '留空不限'"
                        :required="shared && kind !== 'discount'" />
                </div>
                <div>
                    <label class="field-label" for="gift-start">开始日期</label>
                    <input id="gift-start" v-model="startsDate" type="date" class="input input-sm num w-full" />
                </div>
                <div>
                    <label class="field-label" for="gift-end">结束日期（含当天）</label>
                    <input id="gift-end" v-model="expiresDate" type="date" class="input input-sm num w-full" />
                </div>
            </div>

            <div v-if="kind === 'discount'" class="flex items-center justify-between gap-4">
                <span class="text-[13px]">可与长期折扣同时使用</span>
                <Switch v-model="stackable" label="可与长期折扣同时使用" />
            </div>
            <div class="flex items-center justify-between gap-4">
                <span class="text-[13px]">启用</span>
                <Switch v-model="enabled" label="启用" />
            </div>
        </form>
        <template #footer>
            <button type="button" class="btn btn-ghost btn-sm h-8 min-h-8" @click="emit('close')">取消</button>
            <button type="submit" form="gift-form" class="btn btn-primary btn-sm h-8 min-h-8" :disabled="saving">
                <span v-if="saving" class="loading loading-spinner loading-xs" />
                {{ old ? '保存' : shared ? '创建' : '生成' }}
            </button>
        </template>
    </ModalShell>
</template>
