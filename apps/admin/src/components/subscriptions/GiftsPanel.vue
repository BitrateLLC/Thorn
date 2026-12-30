<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useAuth } from '@thorn/shared/useAuth'
import { useConfirm } from '@thorn/ui/useConfirm'
import { useToast } from '@thorn/ui/useToast'
import type { GiftCardView, GiftView, IdcProductView, IssuedGiftsView, SubPlanView } from '@thorn/api/models'
import { giftApi } from '@thorn/api/gifts'
import { idcApi } from '@thorn/api/idc'
import RowActions from '@thorn/ui/RowActions.vue'
import Segmented from '@thorn/ui/Segmented.vue'
import GiftCardsDialog from './GiftCardsDialog.vue'
import GiftCodesDialog from './GiftCodesDialog.vue'
import GiftEditor from './GiftEditor.vue'
import { KINDS, type GiftKind, giftName, giftPermission, giftState, kindName, valueText } from './gift'

/**
 * 礼品卡：打折卡、余额卡和流量重置卡。
 * 每一行是一批卡：大家共用一个通用码，或者一人一码。
 */
const props = defineProps<{ plans: SubPlanView[] }>()

const { hasPermission: can } = useAuth()
const { pushToast } = useToast()
const { confirm } = useConfirm()
const fail = (err: unknown) => pushToast('error', err instanceof Error ? err.message : String(err))

const gifts = ref<GiftView[]>([])
const loading = ref(false)
const kind = ref<GiftKind | 'all'>('all')
const shown = computed(() => gifts.value.filter((g) => kind.value === 'all' || g.effect.kind === kind.value))

async function reload() {
    loading.value = true
    try {
        gifts.value = await giftApi.list()
    } catch (err) {
        fail(err)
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
        fail(err)
    }
})

function scopeText({ effect }: GiftView): string {
    if (effect.kind === 'balance') return ''
    if (effect.kind === 'traffic_reset') return effect.scope === 'plans' ? '订阅套餐' : '云主机'
    const ids = effect.scope === 'plans' ? effect.plan_ids : effect.product_ids
    if (!ids.length) return effect.scope === 'plans' ? '全部套餐' : '全部云主机'
    const all: { id: number; name: string }[] = effect.scope === 'plans' ? props.plans : products.value
    return ids.map((id) => all.find((p) => p.id === id)?.name ?? `#${id}`).join('、')
}

/** 优惠下面的补充：只优惠前几个月、能不能叠加 */
function valueNotes({ effect }: GiftView): string {
    if (effect.kind !== 'discount') return ''
    const free = effect.unit === 'percent' && effect.value >= 100
    return [
        effect.max_months && !free ? `仅前 ${effect.max_months} 个月` : '',
        effect.stackable ? '可叠加长期折扣' : '',
    ]
        .filter(Boolean)
        .join(' · ')
}

const dateText = (ts: number | null) => (ts ? new Date(ts * 1000).toLocaleDateString('zh-CN') : '')
function validityText(g: GiftView): string {
    if (!g.starts_at && !g.expires_at) return '长期有效'
    // 结束时间存的是次日 0 点
    if (!g.starts_at) return `至 ${dateText(g.expires_at! - 1)}`
    if (!g.expires_at) return `${dateText(g.starts_at)} 起`
    return `${dateText(g.starts_at)} – ${dateText(g.expires_at - 1)}`
}

// ---- 弹窗 ----
const editing = ref<GiftView | 'new' | null>(null)
const viewing = ref<GiftView | null>(null)
/** 刚生成的卡密 */
const issued = ref<IssuedGiftsView | null>(null)

function saved(result: IssuedGiftsView | null) {
    editing.value = null
    if (result?.codes.length) issued.value = result
    void reload()
}

async function toggleEnabled(g: GiftView) {
    if (g.enabled) {
        const ok = await confirm({
            title: `停用「${giftName(g)}」？`,
            body: '这一批还没用的卡都不能再用，重新启用后恢复。',
            action: '停用',
        })
        if (!ok) return
    }
    try {
        await giftApi.update(g.id, { ...g, enabled: !g.enabled })
        pushToast('info', `${g.enabled ? '已停用' : '已启用'}「${giftName(g)}」`)
        await reload()
    } catch (err) {
        fail(err)
    }
}

async function remove(g: GiftView) {
    const ok = await confirm({
        title: `删除「${giftName(g)}」？`,
        body: '还没用的卡会全部失效。用过它的订单会保留优惠记录，已经兑换的不受影响。',
        action: '删除',
        danger: true,
    })
    if (!ok) return
    try {
        await giftApi.remove(g.id)
        pushToast('info', `已删除「${giftName(g)}」`)
        await reload()
    } catch (err) {
        fail(err)
    }
}

// ---- 查卡密 ----
const wanted = ref('')
async function lookup() {
    const code = wanted.value.trim()
    if (!code) return
    try {
        const { gift, card } = await giftApi.lookup(code)
        found.value = card
        viewing.value = gift
        wanted.value = ''
    } catch (err) {
        fail(err)
    }
}
/** 查到的那张卡 */
const found = ref<GiftCardView | null>(null)
function open(g: GiftView) {
    found.value = null
    viewing.value = g
}

const mayCreate = computed(() => can('coupons:create') || can('gifts:create'))
defineExpose({ openCreate: () => (editing.value = 'new'), reload, mayCreate })
</script>

<template>
    <div class="flex flex-wrap items-center justify-between gap-3">
        <Segmented v-model="kind" label="种类" :options="[{ value: 'all', label: '全部' }, ...KINDS]" />
        <form class="flex gap-2" @submit.prevent="lookup">
            <input
                v-model="wanted"
                type="text"
                class="input input-sm num w-56 uppercase placeholder:normal-case"
                placeholder="输入卡密查询"
                aria-label="输入卡密查询"
                autocomplete="off"
                maxlength="40" />
            <button type="submit" class="btn btn-ghost btn-sm h-8 min-h-8" :disabled="!wanted.trim()">查询</button>
        </form>
    </div>

    <section class="panel overflow-hidden">
        <div v-if="!loading && shown.length === 0" class="py-12 text-center text-[12px] text-base-content/55">
            暂无礼品卡
        </div>

        <div v-else class="overflow-x-auto">
            <table class="table table-sm w-full text-[13px]">
                <thead>
                    <tr class="border-b border-base-300/60 text-[12px] text-base-content/60">
                        <th>礼品卡</th>
                        <th>面值</th>
                        <th>适用范围</th>
                        <th>已使用</th>
                        <th>有效期</th>
                        <th>状态</th>
                        <th class="text-right">操作</th>
                    </tr>
                </thead>
                <tbody>
                    <tr v-for="g in shown" :key="g.id" class="border-b border-base-300/40">
                        <td>
                            <div v-if="g.code" class="num font-medium">{{ g.code }}</div>
                            <div v-else class="font-medium">{{ g.name || '一人一码' }}</div>
                            <div class="sub text-[12px]">
                                {{ kindName(g.effect.kind) }}{{ g.code && g.name ? ` · ${g.name}` : '' }}
                            </div>
                        </td>
                        <td>
                            <div class="font-medium">{{ valueText(g.effect) }}</div>
                            <div v-if="valueNotes(g)" class="sub text-[12px]">{{ valueNotes(g) }}</div>
                        </td>
                        <td>
                            <span class="text-[12.5px]">{{ scopeText(g) || '—' }}</span>
                        </td>
                        <td class="num text-[11.5px]">
                            {{ g.used }} / {{ g.code === null ? g.issued : (g.max_uses ?? '不限') }}
                            <div class="sub text-[10.5px]">
                                {{ g.per_user_limit === null ? '每人不限' : `每人 ${g.per_user_limit} 次` }}
                            </div>
                        </td>
                        <td class="num text-[11.5px]">{{ validityText(g) }}</td>
                        <td>
                            <span class="rounded-full px-2 py-0.5 text-[12px] font-medium" :class="giftState(g).tone">
                                {{ giftState(g).label }}
                            </span>
                        </td>
                        <td class="text-right">
                            <RowActions
                                :items="[
                                    { label: g.code === null ? '卡密与使用情况' : '使用记录', onSelect: () => open(g) },
                                    {
                                        label: '编辑',
                                        hidden: !can(giftPermission(g.effect.kind, 'update')),
                                        onSelect: () => (editing = g),
                                    },
                                    {
                                        label: g.enabled ? '停用' : '启用',
                                        hidden: !can(giftPermission(g.effect.kind, 'update')),
                                        onSelect: () => toggleEnabled(g),
                                    },
                                    {
                                        label: '删除',
                                        danger: true,
                                        hidden: !can(giftPermission(g.effect.kind, 'delete')),
                                        onSelect: () => remove(g),
                                    },
                                ]" />
                        </td>
                    </tr>
                </tbody>
            </table>
        </div>
    </section>

    <GiftEditor :gift="editing" :plans="plans" :products="products" @close="editing = null" @saved="saved" />
    <GiftCardsDialog
        :gift="viewing"
        :find="found"
        @close="viewing = null"
        @issued="(result) => ((viewing = null), saved(result))"
        @changed="reload" />
    <GiftCodesDialog :issued="issued" @close="issued = null" />
</template>
