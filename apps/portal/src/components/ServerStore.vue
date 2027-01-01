<script setup lang="ts" generic="P extends PublicServerView">
import { computed } from 'vue'
import { useI18n } from '@thorn/i18n'
import type { PublicServerView } from '@thorn/api/models'
import { discountText } from '@thorn/shared/utils/plan'
import { formatPrice } from '@thorn/shared/utils/price'
import { diskText, memoryText } from '@thorn/shared/utils/server'

/** 在售的云主机；centered 时不足三个也居中，不在一侧留空 */
const props = defineProps<{ products: P[]; centered?: boolean }>()
const emit = defineEmits<{ (e: 'choose', product: P): void }>()

const { t } = useI18n()

const columns = computed(() => {
    if (props.centered && props.products.length === 1) return 'mx-auto max-w-sm'
    if (props.centered && props.products.length === 2) return 'mx-auto max-w-3xl sm:grid-cols-2'
    return 'sm:grid-cols-2 lg:grid-cols-3'
})

const specs = (p: P): { label: string; value: string; title?: string }[] => [
    { label: t('portal.server.cpu'), value: t('server.cores', { n: p.cores }) },
    { label: t('portal.server.memory'), value: memoryText(p.memory_mb) },
    { label: t('portal.server.disk'), value: diskText(p.disk_gb) },
    { label: t('portal.server.rate'), value: p.rate_mbps ? `${p.rate_mbps} Mbps` : t('common.unlimited') },
    { label: t('portal.server.traffic'), value: p.traffic_gb ? diskText(p.traffic_gb) : t('common.unlimited') },
    {
        label: 'IP',
        value: [p.nat_ports ? t('portal.server.natPorts', { n: p.nat_ports }) : p.ipv4 && 'IPv4', p.ipv6 && 'IPv6']
            .filter(Boolean)
            .join(' + '),
    },
    ...(p.snapshot_limit
        ? [{ label: t('portal.server.snapshots'), value: t('portal.server.snapshotCount', { n: p.snapshot_limit }) }]
        : []),
    ...(p.backup_limit
        ? [{ label: t('server.backup'), value: t('portal.server.snapshotCount', { n: p.backup_limit }) }]
        : []),
    ...(p.ha ? [{ label: t('server.ha'), value: '✓', title: t('server.ha.hint') }] : []),
]
const offers = (p: P) =>
    p.billing.discounts.map((d) => t('portal.term.upTo', { n: d.months, off: discountText(d.percent_off) })).join(' · ')
</script>

<template>
    <ul class="grid grid-cols-1 gap-5" :class="columns">
        <li v-for="p in products" :key="p.id" class="flex flex-col rounded-2xl border border-base-300 bg-base-100 p-5">
            <div class="flex items-center justify-between gap-3">
                <h2 class="min-w-0 flex-1 truncate text-[16.5px] font-semibold">{{ p.name }}</h2>
                <span
                    v-if="p.container"
                    class="shrink-0 rounded-full bg-primary/10 px-2.5 py-0.5 text-[12.5px] text-primary">
                    {{ t('server.container') }}
                </span>
                <span
                    class="shrink-0 rounded-full bg-base-content/[0.06] px-2.5 py-0.5 text-[12.5px] text-base-content/70">
                    {{ p.region }}
                </span>
            </div>
            <!-- 有一个写了简介就都留一行，价格才对得齐 -->
            <p
                v-if="products.some((x) => x.description)"
                class="mt-1.5 h-5 truncate text-[13px] text-base-content/55"
                :title="p.description">
                {{ p.description }}
            </p>
            <div class="mt-4 flex flex-wrap items-baseline gap-x-1.5 gap-y-1">
                <span class="num text-[30px] leading-none font-semibold tracking-tight">
                    {{ formatPrice(p.price_cents, p.currency) }}
                </span>
                <span class="text-[13px] text-base-content/50">/ {{ t('portal.term.month') }}</span>
                <span v-if="offers(p)" class="ml-auto text-[12.5px] text-success">{{ offers(p) }}</span>
            </div>
            <p
                v-if="products.some((x) => x.hourly_cents !== null)"
                class="num mt-1.5 h-5 text-[13px] text-base-content/60">
                <template v-if="p.hourly_cents !== null">
                    {{ t('portal.hourly.or', { price: formatPrice(p.hourly_cents, p.currency) }) }}
                </template>
            </p>
            <dl class="mt-4 mb-5 flex flex-col gap-2 border-t border-base-300/70 pt-4 text-[13.5px]">
                <div v-for="s in specs(p)" :key="s.label" class="flex items-baseline justify-between gap-4" :title="s.title">
                    <dt class="text-base-content/55">{{ s.label }}</dt>
                    <dd class="num font-medium">{{ s.value }}</dd>
                </div>
            </dl>
            <button
                type="button"
                class="portal-btn-primary mt-auto w-full"
                :disabled="p.sold_out"
                @click="emit('choose', p)">
                {{ t(p.sold_out ? 'portal.server.soldOut' : 'portal.server.order') }}
            </button>
        </li>
    </ul>
</template>
