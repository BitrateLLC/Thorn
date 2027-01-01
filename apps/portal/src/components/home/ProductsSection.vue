<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from '@thorn/i18n'
import type { PublicPlanView, PublicServerView } from '@thorn/api/models'
import { pricePeriod } from '@thorn/shared/utils/plan'
import { formatPrice } from '@thorn/shared/utils/price'
import HomeIcon, { type HomeIconName } from './HomeIcon.vue'
import { type Kind, type Mode, trimZeros } from './useShowcase'

/** 卖什么、各有什么特点。两样都卖时左右并排，只卖一样时铺开 */
const props = defineProps<{ mode: Mode; servers: PublicServerView[]; plans: PublicPlanView[] }>()
const emit = defineEmits<{ (e: 'browse', kind: Kind): void }>()

const { t } = useI18n()

/** 只写在售产品真有的功能 */
const serverFeatures = computed<HomeIconName[]>(() => {
    const list: [HomeIconName, boolean][] = [
        ['console', true],
        ['hourly', props.servers.some((p) => p.hourly_cents !== null)],
        ['snapshot', props.servers.some((p) => p.snapshot_limit > 0)],
        ['upgrade', props.servers.length > 1],
        ['metrics', true],
    ]
    return list.flatMap(([name, there]) => (there ? [name] : [])).slice(0, 4)
})
const planFeatures: HomeIconName[] = ['lines', 'relay', 'clients', 'usage']

const cheapest = <T extends { price_cents: number; currency: string }>(list: T[]) =>
    list
        .filter((p) => p.currency === list[0].currency)
        .reduce<T | null>((best, p) => (best && best.price_cents <= p.price_cents ? best : p), null)

const panels = computed(() => {
    const server = cheapest(props.servers)
    const plan = cheapest(props.plans)
    return [
        {
            kind: 'servers' as const,
            features: serverFeatures.value,
            price: server && formatPrice(server.price_cents, server.currency),
            period: t('portal.term.month'),
        },
        {
            kind: 'plans' as const,
            features: planFeatures,
            price: plan && formatPrice(plan.price_cents, plan.currency),
            period: plan ? pricePeriod(plan) : '',
        },
    ].filter((p) => props.mode === 'both' || props.mode === p.kind)
})
</script>

<template>
    <section id="products" class="landing-section scroll-mt-16">
        <div class="front-container">
            <div v-reveal class="max-w-2xl">
                <p class="landing-eyebrow">{{ t('home.products.eyebrow') }}</p>
                <h2 class="landing-title">{{ t(`home.products.title.${mode}`) }}</h2>
            </div>

            <div v-if="mode === 'both'" class="mt-9 grid grid-cols-1 gap-5 lg:grid-cols-2">
                <article
                    v-for="(p, i) in panels"
                    :key="p.kind"
                    v-reveal="i * 90"
                    class="flex flex-col rounded-2xl border border-base-300 bg-base-100 p-6 sm:p-8">
                    <div class="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1">
                        <h3 class="text-[21px] font-semibold tracking-tight">{{ t(`home.kind.${p.kind}`) }}</h3>
                        <p v-if="p.price" class="text-[13.5px] text-base-content/60">
                            <span class="num text-[19px] font-semibold text-base-content">
                                {{ trimZeros(p.price) }}
                            </span>
                            / {{ p.period }}{{ t('home.products.from') }}
                        </p>
                    </div>
                    <ul class="mt-7 mb-8 flex flex-col gap-6">
                        <li v-for="f in p.features" :key="f" class="flex gap-4">
                            <span
                                class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-primary/10 text-primary">
                                <HomeIcon :name="f" class="h-5 w-5" />
                            </span>
                            <div class="min-w-0">
                                <h4 class="text-[15px] font-medium">{{ t(`home.feature.${f}`) }}</h4>
                                <p class="mt-1 text-[13.5px] leading-relaxed text-base-content/60">
                                    {{ t(`home.feature.${f}.desc`) }}
                                </p>
                            </div>
                        </li>
                    </ul>
                    <button
                        type="button"
                        class="mt-auto inline-flex h-11 items-center justify-center gap-2 rounded-xl border border-base-300 text-[14px] font-medium text-primary transition-colors hover:border-primary/40 hover:bg-primary/5"
                        @click="emit('browse', p.kind)">
                        {{ t(`home.browse.${p.kind}`) }}
                        <HomeIcon name="arrow" :weight="2" class="h-3.5 w-3.5" />
                    </button>
                </article>
            </div>

            <div v-else class="mt-9 grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-4">
                <div
                    v-for="(f, i) in panels[0].features"
                    :key="f"
                    v-reveal="i * 90"
                    class="rounded-2xl border border-base-300 bg-base-100 p-5">
                    <span class="flex h-10 w-10 items-center justify-center rounded-xl bg-primary/10 text-primary">
                        <HomeIcon :name="f" class="h-5 w-5" />
                    </span>
                    <h3 class="mt-4 text-[15px] font-semibold">{{ t(`home.feature.${f}`) }}</h3>
                    <p class="mt-2 text-[13.5px] leading-relaxed text-base-content/60">
                        {{ t(`home.feature.${f}.desc`) }}
                    </p>
                </div>
            </div>
        </div>
    </section>
</template>
