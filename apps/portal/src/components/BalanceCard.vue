<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from '@thorn/i18n'
import { errorText, serverText } from '@thorn/i18n/server'
import { myBalanceApi } from '@thorn/api/balance'
import type { PaymentProviderInfo } from '@thorn/api/models'
import { formatClock, formatDay } from '@thorn/shared/utils/format'
import { formatMoney } from '@thorn/shared/utils/price'
import ModalShell from '@thorn/ui/ModalShell.vue'
import Segmented from '@thorn/ui/Segmented.vue'
import { useToast } from '@thorn/ui/useToast'
import ProviderPicker from './ProviderPicker.vue'
import RedeemDialog from './RedeemDialog.vue'
import { balance, usePayment } from '../usePayment'

/** 余额：充值、明细和礼品卡 */
const props = defineProps<{ providers: PaymentProviderInfo[] }>()
const emit = defineEmits<{ (e: 'changed'): void }>()

const { t } = useI18n()
const { pushToast } = useToast()
const dialog = ref<'topup' | 'entries' | 'redeem' | null>(null)
const submitting = ref(false)

const PRESETS = [50, 100, 200, 500]
const currency = ref('')
const amount = ref<number | ''>(100)
const cents = computed(() => Math.round((Number(amount.value) || 0) * 100))
watch(
    () => balance.value.currencies,
    (list) => {
        if (!list.includes(currency.value)) currency.value = list[0] ?? ''
    },
    { immediate: true },
)

const shown = computed(() =>
    balance.value.balances.length
        ? balance.value.balances
        : balance.value.currencies.slice(0, 1).map((c) => ({ currency: c, cents: 0 })),
)
const { provider, selected, submitLabel, settle } = usePayment({
    providers: () => props.providers,
    currency: () => undefined,
    total: () => cents.value || 1,
})

async function topup() {
    if (submitting.value || !selected.value) return
    submitting.value = true
    try {
        const order = await myBalanceApi.topup(currency.value, cents.value, provider.value)
        if (settle(order, { paid: t('portal.balance.done'), ordered: t('portal.balance.ordered') })) return
        dialog.value = null
        emit('changed')
    } catch (err) {
        pushToast('error', errorText(err))
    } finally {
        submitting.value = false
    }
}
</script>

<template>
    <section class="portal-card mb-5 flex flex-wrap items-center gap-x-6 gap-y-4 px-6 py-5">
        <div v-if="!shown.length" class="text-[16px] font-semibold">{{ t('portal.gift.title') }}</div>
        <div v-else>
            <div class="text-[13.5px] text-base-content/60">{{ t('portal.balance') }}</div>
            <div class="mt-1 flex flex-wrap gap-x-5">
                <span
                    v-for="b in shown"
                    :key="b.currency"
                    class="num text-[26px] leading-tight font-semibold tracking-tight">
                    {{ formatMoney(b.cents, b.currency) }}
                </span>
            </div>
        </div>
        <div class="ml-auto flex flex-wrap justify-end gap-2">
            <button type="button" class="portal-btn-outline h-11" @click="dialog = 'redeem'">
                {{ t('portal.gift.open') }}
            </button>
            <button
                v-if="balance.entries.length"
                type="button"
                class="portal-btn-outline h-11"
                @click="dialog = 'entries'">
                {{ t('portal.balance.entries') }}
            </button>
            <button
                v-if="providers.length && balance.currencies.length"
                type="button"
                class="portal-btn-primary"
                @click="dialog = 'topup'">
                {{ t('portal.balance.topup') }}
            </button>
        </div>
    </section>

    <RedeemDialog :open="dialog === 'redeem'" @close="dialog = null" @changed="emit('changed')" />

    <ModalShell
        :open="dialog === 'topup'"
        :title="t('portal.balance.topup')"
        width="max-w-lg"
        body-class="p-6"
        @close="dialog = null">
        <form id="topup-form" class="flex flex-col gap-6" @submit.prevent="topup">
            <div>
                <div class="mb-2.5 flex min-h-8 items-center justify-between gap-3">
                    <label for="topup-amount" class="portal-label">{{ t('portal.order.amount') }}</label>
                    <Segmented
                        v-if="balance.currencies.length > 1"
                        v-model="currency"
                        :options="balance.currencies.map((c) => ({ value: c, label: c }))" />
                </div>
                <div class="grid grid-cols-4 gap-2">
                    <button
                        v-for="p in PRESETS"
                        :key="p"
                        type="button"
                        class="num h-11 rounded-lg border text-[14.5px] font-medium transition-colors"
                        :class="
                            amount === p ? 'border-primary bg-primary/8' : 'border-base-300 hover:border-base-content/30'
                        "
                        :aria-pressed="amount === p"
                        @click="amount = p">
                        {{ p }}
                    </button>
                </div>
                <input
                    id="topup-amount"
                    v-model="amount"
                    type="number"
                    class="input num mt-2 h-11 w-full text-[15px]"
                    min="1"
                    max="1000000"
                    step="0.01"
                    required />
            </div>
            <ProviderPicker v-model="provider" :providers="providers" />
        </form>
        <template #footer>
            <button type="submit" form="topup-form" class="portal-btn-primary" :disabled="submitting || !selected">
                <span v-if="submitting" class="loading loading-spinner loading-xs" />
                {{ submitLabel }}
            </button>
        </template>
    </ModalShell>

    <ModalShell
        :open="dialog === 'entries'"
        :title="t('portal.balance.entries')"
        width="max-w-lg"
        body-class="px-6 py-2"
        @close="dialog = null">
        <ul class="divide-y divide-base-300/60">
            <li v-for="e in balance.entries" :key="e.id" class="flex items-center gap-4 py-3">
                <div class="min-w-0 flex-1">
                    <div class="truncate text-[14px] font-medium">
                        {{ serverText(e.note) || t(`portal.balance.kind.${e.kind}`) }}
                    </div>
                    <div class="num text-[12.5px] text-base-content/55">
                        {{ t(`portal.balance.kind.${e.kind}`) }} · {{ formatDay(e.created_at) }}
                        {{ formatClock(e.created_at) }}
                    </div>
                </div>
                <div class="num text-right">
                    <div class="text-[14.5px] font-semibold" :class="e.cents > 0 && 'text-success'">
                        {{ e.cents > 0 ? '+' : '' }}{{ formatMoney(e.cents, e.currency) }}
                    </div>
                    <div class="text-[12.5px] text-base-content/55">{{ formatMoney(e.balance, e.currency) }}</div>
                </div>
            </li>
        </ul>
    </ModalShell>
</template>
