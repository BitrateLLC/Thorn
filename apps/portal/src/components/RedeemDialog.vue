<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from '@thorn/i18n'
import { errorText, serverText } from '@thorn/i18n/server'
import { myGiftApi } from '@thorn/api/gifts'
import type { GiftPreviewView } from '@thorn/api/models'
import { formatBytes, formatClock, formatDay } from '@thorn/shared/utils/format'
import ModalShell from '@thorn/ui/ModalShell.vue'
import { useToast } from '@thorn/ui/useToast'
import { discountName, giftTitle, giftValue, gifts } from '../gifts'
import { balance } from '../usePayment'

/** 兑换礼品卡：先看是什么卡、会带来什么变化，再确认 */
const props = defineProps<{ open: boolean }>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'changed'): void }>()

const { t } = useI18n()
const { pushToast } = useToast()

const code = ref('')
const error = ref('')
const busy = ref(false)
const card = ref<GiftPreviewView | null>(null)
const target = ref('')
const currency = computed(() => balance.value.currencies[0] ?? 'CNY')

function reset() {
    code.value = ''
    error.value = ''
    card.value = null
    target.value = ''
}
watch(() => props.open, reset)

async function run(work: () => Promise<void>) {
    if (busy.value) return
    busy.value = true
    error.value = ''
    try {
        await work()
    } catch (err) {
        error.value = errorText(err)
    } finally {
        busy.value = false
    }
}

const submit = () =>
    run(async () => {
        if (!card.value) {
            card.value = await myGiftApi.preview(code.value.trim())
            target.value = card.value.targets[0]?.id ?? ''
            return
        }
        const { effect } = card.value
        await myGiftApi.redeem(code.value.trim(), target.value || undefined)
        pushToast('success', t(`portal.gift.done.${effect.kind}`, { amount: giftValue(effect, currency.value) }))
        reset()
        emit('changed')
    })
</script>

<template>
    <ModalShell :open="open" :title="t('portal.gift.open')" width="max-w-lg" body-class="p-6" @close="emit('close')">
        <form class="flex flex-col gap-4" @submit.prevent="submit">
            <template v-if="!card">
                <div class="flex gap-2">
                    <input
                        v-model="code"
                        type="text"
                        maxlength="40"
                        autocomplete="off"
                        spellcheck="false"
                        class="input num h-11 min-w-0 flex-1 text-[15px] uppercase placeholder:normal-case"
                        :class="error && 'border-error/70'"
                        :placeholder="t('portal.gift.placeholder')"
                        :aria-label="t('portal.gift.placeholder')"
                        data-autofocus
                        required
                        @input="error = ''" />
                    <button type="submit" class="portal-btn-primary min-w-24" :disabled="busy || !code.trim()">
                        <span v-if="busy" class="loading loading-spinner loading-xs" />
                        <template v-else>{{ t('portal.gift.check') }}</template>
                    </button>
                </div>
            </template>

            <template v-else>
                <div class="rounded-xl bg-primary/[0.08] px-5 py-4.5">
                    <div class="flex items-baseline justify-between gap-4 text-[13.5px] text-base-content/60">
                        <span>{{ giftTitle(card.effect) }}</span>
                        <span v-if="card.expires_at" class="num text-[12.5px]">
                            {{ t('portal.gift.until', { date: formatDay(card.expires_at) }) }}
                        </span>
                    </div>
                    <div v-if="giftValue(card.effect, currency)" class="num mt-1 text-[26px] leading-tight font-semibold">
                        {{ giftValue(card.effect, currency) }}
                    </div>
                    <div v-else-if="card.targets.length === 1" class="mt-1.5">
                        <div class="text-[17px] font-semibold">{{ card.targets[0].name }}</div>
                        <div class="num mt-0.5 text-[13.5px] text-base-content/60">
                            {{ t('portal.gift.used', { used: formatBytes(card.targets[0].used_bytes) }) }}
                        </div>
                    </div>
                </div>

                <div v-if="card.targets.length > 1" class="flex flex-col gap-2">
                    <label
                        v-for="s in card.targets"
                        :key="s.id"
                        class="flex cursor-pointer items-center gap-3 rounded-lg border px-3.5 py-2.5 transition-colors has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-primary/70"
                        :class="
                            target === s.id ? 'border-primary bg-primary/[0.07]' : 'border-base-300 hover:border-base-content/25'
                        ">
                        <input v-model="target" type="radio" name="gift-target" class="radio radio-primary radio-sm" :value="s.id" />
                        <span class="min-w-0 flex-1 truncate text-[14.5px] font-medium">{{ s.name }}</span>
                        <span class="num text-[13px] text-base-content/55">
                            {{ t('portal.gift.used', { used: formatBytes(s.used_bytes) }) }}
                        </span>
                    </label>
                </div>

                <p v-if="card.problem" class="text-[14px] text-warning">{{ serverText(card.problem) }}</p>
                <div class="flex justify-end gap-2">
                    <button type="button" class="portal-btn-outline h-11" :disabled="busy" @click="reset">
                        {{ t('portal.gift.other') }}
                    </button>
                    <button v-if="!card.problem" type="submit" class="portal-btn-primary min-w-24" :disabled="busy">
                        <span v-if="busy" class="loading loading-spinner loading-xs" />
                        <template v-else>
                            {{ t(card.effect.kind === 'discount' ? 'portal.gift.keep' : 'portal.gift.redeem') }}
                        </template>
                    </button>
                </div>
            </template>
            <p v-if="error" class="text-[13.5px] text-error" role="alert">{{ error }}</p>
        </form>

        <section v-if="gifts.held.length" class="mt-6">
            <h3 class="portal-label mb-1">{{ t('portal.gift.held') }}</h3>
            <ul class="divide-y divide-base-300/60">
                <li v-for="c in gifts.held" :key="c.id" class="flex items-baseline justify-between gap-4 py-2.5 text-[14px]">
                    <span class="font-medium">{{ discountName(c.effect, currency) }}</span>
                    <span class="num text-right text-[12.5px] text-base-content/55">
                        {{ c.label }}
                        <template v-if="c.expires_at">· {{ t('portal.gift.until', { date: formatDay(c.expires_at) }) }}</template>
                    </span>
                </li>
            </ul>
        </section>

        <section v-if="gifts.redemptions.length" class="mt-6">
            <h3 class="portal-label mb-1">{{ t('portal.gift.history') }}</h3>
            <ul class="divide-y divide-base-300/60">
                <li
                    v-for="r in gifts.redemptions"
                    :key="r.id"
                    class="flex items-baseline justify-between gap-4 py-2.5 text-[14px]">
                    <span class="min-w-0 truncate font-medium">
                        {{ giftTitle(r.effect) }}
                        <span v-if="r.target" class="font-normal text-base-content/60">{{ r.target }}</span>
                        <span class="num">{{ giftValue(r.effect, currency) }}</span>
                    </span>
                    <span class="num shrink-0 text-[12.5px] text-base-content/55">
                        {{ formatDay(r.created_at) }} {{ formatClock(r.created_at) }}
                    </span>
                </li>
            </ul>
        </section>
    </ModalShell>
</template>
