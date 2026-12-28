<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from '@thorn/i18n'
import type { PlanBilling } from '@thorn/api/models'
import { MAX_MONTHS, discountText, termName, termPrice } from '@thorn/shared/utils/plan'
import { formatPrice } from '@thorn/shared/utils/price'

/** 选买几个月：给出的几档，或者自己填 */
const props = defineProps<{ billing: PlanBilling; priceCents: number; currency: string }>()
const months = defineModel<number>({ required: true })

const { t } = useI18n()
/** 选了「其他月数」 */
const custom = ref(false)
const minMonths = computed(() => props.billing.month_options[0] ?? 1)
const terms = computed(() =>
    props.billing.month_options.map((n) => {
        const { amount, off } = termPrice(props.priceCents, props.billing, n)
        return { months: n, amount, off }
    }),
)

function setMonths(value: number, isCustom: boolean) {
    custom.value = isCustom
    months.value = Math.min(MAX_MONTHS, Math.max(minMonths.value, Math.round(value) || minMonths.value))
}

function typeMonths(e: Event) {
    const input = e.target as HTMLInputElement
    setMonths(Number(input.value), true)
    // 超出范围时改回来，即使算出的月数和原来一样
    input.value = String(months.value)
}
</script>

<template>
    <fieldset class="min-w-0">
        <legend class="portal-label mb-2.5">{{ t('portal.checkout.term') }}</legend>
        <div class="grid grid-cols-2 gap-2 sm:grid-cols-3">
            <label
                v-for="o in terms"
                :key="o.months"
                class="relative cursor-pointer rounded-xl border px-3.5 py-2.5 transition-colors has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-primary/70"
                :class="
                    !custom && months === o.months
                        ? 'border-primary bg-primary/[0.07]'
                        : 'border-base-300 hover:border-base-content/25'
                ">
                <input
                    type="radio"
                    name="checkout-term"
                    class="sr-only"
                    :checked="!custom && months === o.months"
                    @change="setMonths(o.months, false)" />
                <span class="flex items-center justify-between gap-2">
                    <span class="truncate text-[14px] font-medium">{{ termName(o.months) }}</span>
                    <span
                        v-if="o.off"
                        class="num shrink-0 rounded bg-success/12 px-1.5 py-0.5 text-[11.5px] leading-tight font-medium text-success">
                        {{ discountText(o.off) }}
                    </span>
                </span>
                <span class="num mt-0.5 block text-[13px] text-base-content/60">
                    {{ formatPrice(o.amount, currency) }}
                </span>
            </label>
            <div
                v-if="billing.custom_months"
                class="rounded-xl border px-3.5 py-2.5 transition-colors"
                :class="custom ? 'border-primary bg-primary/[0.07]' : 'border-base-300'">
                <label for="checkout-months" class="block truncate text-[14px] font-medium">
                    {{ t('portal.checkout.custom') }}
                </label>
                <div class="mt-0.5 -ml-1 flex items-center text-base-content/70">
                    <button
                        type="button"
                        class="flex h-5 w-5 shrink-0 items-center justify-center rounded hover:bg-base-content/10 disabled:opacity-35"
                        :disabled="months <= minMonths"
                        :aria-label="t('portal.checkout.less')"
                        @click="setMonths(months - 1, true)">
                        −
                    </button>
                    <input
                        id="checkout-months"
                        type="number"
                        inputmode="numeric"
                        :min="minMonths"
                        :max="MAX_MONTHS"
                        :value="months"
                        class="num h-5 w-7 [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none rounded bg-transparent text-center text-[13px] outline-none focus:bg-base-content/[0.07]"
                        @change="typeMonths" />
                    <button
                        type="button"
                        class="flex h-5 w-5 shrink-0 items-center justify-center rounded hover:bg-base-content/10 disabled:opacity-35"
                        :disabled="months >= MAX_MONTHS"
                        :aria-label="t('portal.checkout.more')"
                        @click="setMonths(months + 1, true)">
                        +
                    </button>
                    <span class="ml-1 text-[13px] whitespace-nowrap">{{ t('portal.checkout.unit') }}</span>
                </div>
            </div>
        </div>
    </fieldset>
</template>
