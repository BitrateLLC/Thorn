<script setup lang="ts">
import { watch } from 'vue'
import { useI18n } from '@thorn/i18n'
import { serverText } from '@thorn/i18n/server'
import type { PaymentProviderInfo } from '@thorn/api/models'
import PaymentIcon from '@thorn/ui/PaymentIcon.vue'

/** 选支付方式，默认第一个 */
const props = defineProps<{ providers: PaymentProviderInfo[] }>()
const provider = defineModel<string>({ required: true })

const { t } = useI18n()

watch(
    () => props.providers,
    (list) => {
        const usable = list.filter((p) => p.enabled)
        if (!usable.some((p) => p.code === provider.value)) provider.value = usable[0]?.code ?? ''
    },
    { immediate: true },
)
</script>

<template>
    <fieldset class="min-w-0">
        <legend class="portal-label mb-2.5">{{ t('portal.plan.payment') }}</legend>
        <p v-if="providers.length === 0" class="text-[14px] text-warning">
            {{ t('portal.checkout.noProvider') }}
        </p>
        <div v-else class="flex flex-col gap-2">
            <label
                v-for="p in providers"
                :key="p.code"
                class="relative flex items-center gap-3.5 rounded-xl border px-3.5 py-3 transition-colors has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-primary/70"
                :class="
                    !p.enabled
                        ? 'cursor-not-allowed border-base-300 opacity-55'
                        : provider === p.code
                          ? 'cursor-pointer border-primary bg-primary/[0.07]'
                          : 'cursor-pointer border-base-300 hover:border-base-content/25'
                ">
                <input
                    v-model="provider"
                    type="radio"
                    name="checkout-provider"
                    class="sr-only"
                    :value="p.code"
                    :disabled="!p.enabled"
                    :data-autofocus="provider === p.code ? '' : undefined" />
                <span
                    class="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg transition-colors"
                    :class="
                        provider === p.code
                            ? 'bg-primary text-primary-content'
                            : 'bg-base-content/[0.06] text-base-content/70'
                    ">
                    <PaymentIcon :kind="p.kind" />
                </span>
                <span class="min-w-0 flex-1">
                    <span class="block truncate text-[14.5px] font-medium">{{ serverText(p.name) }}</span>
                    <span class="mt-0.5 block truncate text-[12.5px] text-base-content/55">
                        {{
                            p.description
                                ? serverText(p.description)
                                : t(p.requires_redirect ? 'portal.checkout.auto' : 'portal.checkout.manual')
                        }}
                    </span>
                </span>
                <svg
                    viewBox="0 0 24 24"
                    class="h-5 w-5 shrink-0 text-primary"
                    :class="provider !== p.code && 'invisible'"
                    aria-hidden="true">
                    <circle cx="12" cy="12" r="10" fill="currentColor" />
                    <path
                        d="m7.5 12.4 3.1 3.1 6-6.4"
                        fill="none"
                        stroke="var(--color-primary-content)"
                        stroke-width="2.2"
                        stroke-linecap="round"
                        stroke-linejoin="round" />
                </svg>
            </label>
        </div>
    </fieldset>
</template>
