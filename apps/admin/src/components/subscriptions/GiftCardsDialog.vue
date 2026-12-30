<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useAuth } from '@thorn/shared/useAuth'
import type { GiftCardState, GiftCardView, GiftUseView, GiftView, IssuedGiftsView } from '@thorn/api/models'
import { giftApi } from '@thorn/api/gifts'
import { formatMoney } from '@thorn/shared/utils/price'
import ModalShell from '@thorn/ui/ModalShell.vue'
import Segmented from '@thorn/ui/Segmented.vue'
import { useConfirm } from '@thorn/ui/useConfirm'
import { useToast } from '@thorn/ui/useToast'
import { giftName, giftPermission, timeText } from './gift'

/** 一批礼品卡：一人一码的看每张卡，通用码看谁用过 */
const props = defineProps<{
    gift: GiftView | null
    /** 按卡密查到的那张卡，先只显示它 */
    find: GiftCardView | null
}>()
const emit = defineEmits<{
    (e: 'close'): void
    (e: 'issued', result: IssuedGiftsView): void
    (e: 'changed'): void
}>()

const { hasPermission: can } = useAuth()
const { pushToast } = useToast()
const { confirm } = useConfirm()
const fail = (err: unknown) => pushToast('error', err instanceof Error ? err.message : String(err))

const STATES: Record<GiftCardState, { label: string; tone: string }> = {
    unused: { label: '未使用', tone: 'text-base-content/60' },
    held: { label: '已存入账户', tone: 'text-info' },
    used: { label: '已使用', tone: 'text-success' },
    void: { label: '已作废', tone: 'text-base-content/40' },
}

const single = computed(() => props.gift?.code === null)
const may = (action: 'create' | 'update') => props.gift !== null && can(giftPermission(props.gift.effect.kind, action))

const state = ref<GiftCardState | 'all' | 'found'>('all')
const page = ref(1)
const pages = ref(1)
const cards = ref<GiftCardView[]>([])
const uses = ref<GiftUseView[]>([])
const count = ref<number | ''>('')
const busy = ref(false)
let seq = 0

async function load() {
    const id = props.gift?.id
    if (id === undefined || state.value === 'found') return
    const mine = ++seq
    try {
        if (single.value) {
            const result = await giftApi.cards(id, page.value, state.value === 'all' ? '' : state.value)
            if (mine !== seq) return
            cards.value = result.items
            pages.value = Math.max(1, Math.ceil(result.total / result.page_size))
        } else {
            const result = await giftApi.uses(id, page.value)
            if (mine !== seq) return
            uses.value = result.items
            pages.value = Math.max(1, Math.ceil(result.total / result.page_size))
        }
    } catch (err) {
        if (mine === seq) fail(err)
    }
}
watch(
    () => props.gift?.id,
    () => {
        state.value = props.find ? 'found' : 'all'
        page.value = 1
        pages.value = 1
        cards.value = props.find ? [props.find] : []
        uses.value = []
        count.value = ''
        void load()
    },
)
watch(state, () => {
    page.value = 1
    void load()
})
function turn(by: number) {
    page.value += by
    void load()
}

async function voidCard(c: GiftCardView) {
    const ok = await confirm({
        title: `作废尾号 ${c.tail} 的卡？`,
        body: c.username ? `${c.username} 账户里的这张卡会失效，不能恢复。` : '作废后不能恢复。',
        action: '作废',
        danger: true,
    })
    if (!ok) return
    try {
        const gone = await giftApi.voidCard(props.gift!.id, c.id)
        cards.value = cards.value.map((old) => (old.id === gone.id ? gone : old))
        pushToast('info', '已作废')
        emit('changed')
        await load()
    } catch (err) {
        fail(err)
    }
}

async function issue() {
    if (!count.value || busy.value) return
    busy.value = true
    try {
        emit('issued', await giftApi.issue(props.gift!.id, Number(count.value)))
    } catch (err) {
        fail(err)
    } finally {
        busy.value = false
    }
}
</script>

<template>
    <ModalShell :open="gift !== null" :title="gift ? giftName(gift) : ''" width="max-w-xl" @close="emit('close')">
        <template v-if="gift && single">
            <div class="mb-3 flex flex-wrap items-center justify-between gap-3">
                <Segmented
                    v-model="state"
                    label="状态"
                    :options="[
                        { value: 'all', label: '全部' },
                        { value: 'unused', label: '未使用' },
                        { value: 'held', label: '已存入' },
                        { value: 'used', label: '已使用' },
                        { value: 'void', label: '已作废' },
                    ]" />
                <form v-if="may('create')" class="flex gap-2" @submit.prevent="issue">
                    <input
                        v-model="count"
                        type="number"
                        min="1"
                        max="1000"
                        class="input input-sm num w-24"
                        placeholder="张数"
                        aria-label="再生成几张" />
                    <button type="submit" class="btn btn-ghost btn-sm h-8 min-h-8" :disabled="busy || !count">再生成</button>
                </form>
            </div>
            <table class="table table-sm w-full text-[13px]">
                <thead>
                    <tr class="border-b border-base-300/60 text-[12px] text-base-content/60">
                        <th>卡密尾号</th>
                        <th>状态</th>
                        <th>用户</th>
                        <th>使用时间</th>
                        <th />
                    </tr>
                </thead>
                <tbody>
                    <tr v-for="c in cards" :key="c.id" class="border-b border-base-300/40">
                        <td class="num font-medium">{{ c.tail }}</td>
                        <td :class="STATES[c.state].tone">{{ STATES[c.state].label }}</td>
                        <td>{{ c.username ?? '—' }}</td>
                        <td class="num text-[12px]">{{ timeText(c.used_at) || '—' }}</td>
                        <td class="text-right">
                            <button
                                v-if="may('update') && (c.state === 'unused' || c.state === 'held')"
                                type="button"
                                class="text-[12.5px] text-error hover:underline"
                                @click="voidCard(c)">
                                作废
                            </button>
                        </td>
                    </tr>
                </tbody>
            </table>
            <p v-if="!cards.length" class="py-8 text-center text-[12.5px] text-base-content/55">没有这样的卡</p>
        </template>

        <template v-else-if="gift">
            <table v-if="uses.length" class="table table-sm w-full text-[13px]">
                <thead>
                    <tr class="border-b border-base-300/60 text-[12px] text-base-content/60">
                        <th>用户</th>
                        <th>时间</th>
                        <th>{{ gift.effect.kind === 'discount' ? '订单' : '用在' }}</th>
                        <th v-if="gift.effect.kind === 'discount'" class="text-right">减免</th>
                    </tr>
                </thead>
                <tbody>
                    <tr v-for="(u, i) in uses" :key="i" class="border-b border-base-300/40">
                        <td class="font-medium">{{ u.username }}</td>
                        <td class="num text-[12px]">{{ timeText(u.used_at) }}</td>
                        <td class="num text-[12px]">{{ u.order_no ?? (u.target || '—') }}</td>
                        <td v-if="gift.effect.kind === 'discount'" class="num text-right">
                            {{ formatMoney(u.discount_cents, u.currency) }}
                        </td>
                    </tr>
                </tbody>
            </table>
            <p v-else class="py-8 text-center text-[12.5px] text-base-content/55">还没有人用过</p>
        </template>

        <div v-if="pages > 1" class="num mt-3 flex items-center justify-end gap-2 text-[12.5px]">
            <button type="button" class="btn btn-ghost btn-xs" :disabled="page <= 1" @click="turn(-1)">上一页</button>
            {{ page }} / {{ pages }}
            <button type="button" class="btn btn-ghost btn-xs" :disabled="page >= pages" @click="turn(1)">下一页</button>
        </div>
    </ModalShell>
</template>
