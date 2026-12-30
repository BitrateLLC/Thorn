<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { balanceApi } from '@thorn/api/balance'
import type { BalanceView, UserView } from '@thorn/api/models'
import { formatClock, formatDay } from '@thorn/shared/utils/format'
import { formatMoney } from '@thorn/shared/utils/price'
import { useAuth } from '@thorn/shared/useAuth'
import ModalShell from '@thorn/ui/ModalShell.vue'
import Segmented from '@thorn/ui/Segmented.vue'
import Select from '@thorn/ui/Select.vue'
import { useToast } from '@thorn/ui/useToast'

/** 一个用户的余额：明细，加款和扣款 */
const props = defineProps<{ user: UserView | null }>()
const emit = defineEmits<{ (e: 'close'): void }>()

const { hasPermission: can } = useAuth()
const { pushToast } = useToast()
const view = ref<BalanceView | null>(null)
const busy = ref(false)
const way = ref<'add' | 'take'>('add')
const amount = ref<number | ''>('')
const currency = ref('CNY')
const note = ref('')

const KIND = { topup: '充值', payment: '支付', refund: '退款', adjust: '调整', gift: '礼品卡' }
const currencies = computed(() => [
    ...new Set(['CNY', ...(view.value?.currencies ?? []), ...(view.value?.balances.map((b) => b.currency) ?? [])]),
])

async function run(action: () => Promise<BalanceView>) {
    const id = props.user?.id
    busy.value = true
    try {
        const result = await action()
        if (props.user?.id === id) view.value = result
        return true
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
        return false
    } finally {
        busy.value = false
    }
}

watch(
    () => props.user?.id,
    (id) => {
        view.value = null
        way.value = 'add'
        amount.value = ''
        note.value = ''
        if (id) void run(() => balanceApi.ofUser(id))
    },
)

async function adjust() {
    const id = props.user?.id
    const cents = Math.round((Number(amount.value) || 0) * 100) * (way.value === 'add' ? 1 : -1)
    if (!id || !cents || busy.value) return
    const req = { currency: currency.value, cents, note: note.value.trim() }
    if (!(await run(() => balanceApi.adjust(id, req)))) return
    pushToast('success', way.value === 'add' ? '已加款' : '已扣款')
    amount.value = ''
    note.value = ''
}
</script>

<template>
    <ModalShell
        :open="user !== null"
        :title="`「${user?.username ?? ''}」的余额`"
        width="max-w-xl"
        body-class="p-5"
        @close="emit('close')">
        <div class="mb-4 flex min-h-8 flex-wrap gap-x-6">
            <span v-if="view && !view.balances.length" class="num text-[22px] font-semibold">
                {{ formatMoney(0, currencies[0]) }}
            </span>
            <span v-for="b in view?.balances" :key="b.currency" class="num text-[22px] font-semibold">
                {{ formatMoney(b.cents, b.currency) }}
            </span>
        </div>
        <form v-if="can('orders:update')" class="mb-4 flex flex-wrap gap-2" @submit.prevent="adjust">
            <Segmented
                v-model="way"
                label="加款或扣款"
                :options="[
                    { value: 'add', label: '加款' },
                    { value: 'take', label: '扣款' },
                ]" />
            <input
                v-model="amount"
                type="number"
                class="input input-sm num h-8 w-28"
                aria-label="金额"
                placeholder="金额"
                min="0.01"
                step="0.01"
                required />
            <Select
                v-if="currencies.length > 1"
                v-model="currency"
                class="w-20"
                aria-label="货币"
                :options="currencies.map((c) => ({ value: c, label: c }))" />
            <input
                v-model="note"
                class="input input-sm h-8 min-w-32 flex-1"
                aria-label="备注，用户看得到"
                placeholder="备注，用户看得到"
                maxlength="200" />
            <button type="submit" class="btn btn-primary btn-sm h-8 min-h-8" :disabled="busy">确定</button>
        </form>
        <p v-if="view && !view.entries.length" class="py-8 text-center text-[13px] text-base-content/55">还没有明细</p>
        <ul v-else class="divide-y divide-base-300/50 text-[13px]">
            <li v-for="e in view?.entries" :key="e.id" class="flex items-center gap-3 py-2.5">
                <div class="min-w-0 flex-1">
                    <div class="truncate font-medium">{{ e.note || KIND[e.kind] }}</div>
                    <div class="num text-[12px] text-base-content/50">
                        {{ [KIND[e.kind], e.actor, `${formatDay(e.created_at)} ${formatClock(e.created_at)}`].filter(Boolean).join(' · ') }}
                    </div>
                </div>
                <div class="num text-right">
                    <div class="font-semibold" :class="e.cents > 0 && 'text-success'">
                        {{ e.cents > 0 ? '+' : '' }}{{ formatMoney(e.cents, e.currency) }}
                    </div>
                    <div class="text-[12px] text-base-content/50">{{ formatMoney(e.balance, e.currency) }}</div>
                </div>
            </li>
        </ul>
    </ModalShell>
</template>
