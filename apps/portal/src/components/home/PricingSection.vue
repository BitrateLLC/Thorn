<script setup lang="ts">
import { computed } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from '@thorn/i18n'
import type { PublicPlanView, PublicServerView } from '@thorn/api/models'
import { toMbps } from '@thorn/shared/utils/limits'
import { planPerks, pricePeriod } from '@thorn/shared/utils/plan'
import { formatPrice } from '@thorn/shared/utils/price'
import Segmented from '@thorn/ui/Segmented.vue'
import ServerStore from '../ServerStore.vue'
import HomeIcon from './HomeIcon.vue'
import { type Kind, type Mode, trimZeros } from './useShowcase'

/** 价格：两样都卖时用页签切换 */
const props = defineProps<{
    mode: Mode
    servers: PublicServerView[]
    plans: PublicPlanView[]
    loggedIn: boolean
}>()
const kind = defineModel<Kind>('kind', { required: true })

const { t } = useI18n()
const router = useRouter()

/** 首页只放前几款，其余到用户中心看 */
const SHOWN = 6

const shown = computed<Kind>(() => (props.mode === 'both' ? kind.value : props.mode))
const tabs = computed(() =>
    (['servers', 'plans'] as const).map((value) => ({ value, label: t(`home.kind.${value}`) })),
)

/** 没登录的先注册，完成后回到要买的那一项 */
function open(path: string) {
    void router.push(props.loggedIn ? path : { path: '/register', query: { redirect: path } })
}

const planLines = (p: PublicPlanView) => [
    ...planPerks(p).map(trimZeros),
    ...(p.speed_limit_bps ? [t('home.pricing.speed', { n: toMbps(p.speed_limit_bps) })] : []),
]

/** 套餐不足三个时居中，避免一侧留空 */
const planGrid = computed(
    () =>
        ({
            1: 'mx-auto max-w-sm',
            2: 'mx-auto max-w-3xl sm:grid-cols-2',
            4: 'sm:grid-cols-2 lg:grid-cols-4',
        })[props.plans.length] ?? 'sm:grid-cols-2 lg:grid-cols-3',
)
</script>

<template>
    <section id="pricing" class="landing-section scroll-mt-16">
        <div class="front-container">
            <div v-reveal class="text-center">
                <p class="landing-eyebrow">{{ t('home.pricing.eyebrow') }}</p>
                <h2 class="landing-title">{{ t(`home.pricing.title.${mode}`) }}</h2>
            </div>
            <div v-if="mode === 'both'" class="mt-7 flex justify-center">
                <Segmented v-model="kind" size="md" :options="tabs" :label="t('home.pricing.eyebrow')" />
            </div>

            <div v-if="shown === 'servers'" class="mt-9">
                <ServerStore
                    centered
                    :products="servers.slice(0, SHOWN)"
                    @choose="open(`/portal?tab=servers&product=${$event.id}`)" />
                <div v-if="servers.length > SHOWN" class="mt-7 text-center">
                    <button type="button" class="portal-btn-outline" @click="open('/portal?tab=servers&product=all')">
                        {{ t('home.pricing.all', { n: servers.length }) }}
                    </button>
                </div>
            </div>

            <ul v-else class="mt-9 grid grid-cols-1 gap-5" :class="planGrid">
                <li
                    v-for="plan in plans"
                    :key="plan.id"
                    class="flex min-w-0 flex-col rounded-2xl border border-base-300 bg-base-100 p-5">
                    <h3 class="truncate text-[16.5px] font-semibold">{{ plan.name }}</h3>
                    <p
                        v-if="plans.some((p) => p.description)"
                        class="mt-1.5 line-clamp-2 min-h-5 text-[13px] leading-relaxed text-base-content/55">
                        {{ plan.description }}
                    </p>
                    <div class="mt-4 flex flex-wrap items-baseline gap-x-1.5 gap-y-1">
                        <span class="num text-[30px] leading-none font-semibold tracking-tight">
                            {{ trimZeros(formatPrice(plan.price_cents, plan.currency)) }}
                        </span>
                        <span class="text-[13px] text-base-content/50">/ {{ pricePeriod(plan) }}</span>
                    </div>
                    <ul
                        class="mt-4 mb-5 flex flex-col gap-2.5 border-t border-base-300/70 pt-4 text-[13.5px] text-base-content/75">
                        <li v-for="line in planLines(plan)" :key="line" class="flex items-center gap-2">
                            <HomeIcon name="check" :weight="2" class="h-4 w-4 shrink-0 text-success" />
                            {{ line }}
                        </li>
                    </ul>
                    <button
                        type="button"
                        class="portal-btn-primary mt-auto w-full"
                        @click="open('/portal?tab=plans')">
                        {{ t('home.pricing.start') }}
                    </button>
                </li>
            </ul>
        </div>
    </section>
</template>
