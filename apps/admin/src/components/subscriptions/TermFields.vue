<script setup lang="ts">
import { computed, ref } from 'vue'
import { useToast } from '@thorn/ui/useToast'
import { MAX_MONTHS, defaultBilling, termName, termPrice, termsBilling, type TermsForm } from '@thorn/shared/utils/plan'
import { formatPrice } from '@thorn/shared/utils/price'
import FormField from '@thorn/ui/FormField.vue'
import Switch from '@thorn/ui/Switch.vue'

/** 按月卖的东西：可选时长、长期折扣，以及算出来的各档价格 */
const props = defineProps<{ priceCents: number; currency: string }>()
const form = defineModel<TermsForm>({ required: true })

const { pushToast } = useToast()
const COMMON_MONTHS = [1, 2, 3, 6, 12, 24]
const newMonth = ref<string | number>('')
const monthChips = computed(() => [...new Set([...COMMON_MONTHS, ...form.value.months])].sort((a, b) => a - b))

function toggleMonth(m: number) {
    const { months } = form.value
    form.value.months = months.includes(m) ? months.filter((x) => x !== m) : [...months, m]
}

function addMonth() {
    const n = Math.round(Number(newMonth.value))
    if (!(n >= 1 && n <= MAX_MONTHS)) {
        pushToast('warning', `月数需在 1~${MAX_MONTHS} 之间`)
        return
    }
    if (!form.value.months.includes(n)) toggleMonth(n)
    newMonth.value = ''
}

/** 默认接着上一档往后加：6 个月 9 折，12 个月 8 折 */
function addDiscount() {
    const { discounts } = form.value
    const used = discounts.map((d) => Number(d.months))
    const months = [6, 12, 24, 3, 36].find((m) => !used.includes(m)) ?? MAX_MONTHS
    const lowest = Math.min(10, ...discounts.map((d) => Number(d.zhe) || 10))
    discounts.push({ months, zhe: Math.max(1, Number((lowest - 1).toFixed(1))) })
}

/** 用户在前台看到的各档价格 */
const offers = computed(() => {
    const billing = { ...defaultBilling(), mode: 'monthly' as const, ...termsBilling(form.value) }
    return billing.month_options.map((m) => {
        const price = termPrice(props.priceCents, billing, m)
        return { months: m, off: price.off, amount: formatPrice(price.amount, props.currency) }
    })
})
</script>

<template>
    <div class="grid grid-cols-1 gap-x-3.5 gap-y-4 sm:grid-cols-2">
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
                    @click="toggleMonth(m)">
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
</template>
