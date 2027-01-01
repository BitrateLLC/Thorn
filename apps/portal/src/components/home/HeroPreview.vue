<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from '@thorn/i18n'
import type { PublicRegionView, PublicStoreView } from '@thorn/api/models'
import { diskText, sizeText } from '@thorn/shared/utils/server'
import RegionFlag from '@thorn/ui/RegionFlag.vue'
import UsageBar from '@thorn/ui/UsageBar.vue'
import HomeIcon from './HomeIcon.vue'
import { type Mode, regionName, site } from './useShowcase'

/** 首屏右侧的示意：一台云主机和一份订阅。配置和地区是真的，用量只是示意 */
const props = defineProps<{ mode: Mode; store: PublicStoreView; regions: PublicRegionView[] }>()

const { t, tn } = useI18n()

const server = computed(() => (props.mode === 'plans' ? null : props.store.products[0]))
const place = computed(() => site(server.value?.region ?? ''))
const lineTotal = computed(() => props.regions.reduce((sum, r) => sum + r.line_count, 0))
/** 两张卡片叠在一起时少列几行 */
const rows = computed(() => props.regions.slice(0, props.mode === 'both' ? 3 : 6))
</script>

<template>
    <div class="preview-wrap w-full max-w-[440px]" :class="mode === 'both' && 'lg:max-w-[480px]'">
        <div v-if="server" class="preview-card" :class="mode === 'both' && 'pb-10! sm:mr-10'">
            <div class="flex items-center gap-2.5">
                <RegionFlag v-if="place.code" :code="place.code" />
                <span class="min-w-0 truncate text-[14px] font-semibold">{{ server.name }}</span>
                <span
                    class="ml-auto flex shrink-0 items-center gap-1.5 rounded-full bg-success/10 px-2.5 py-0.5 text-[12px] font-medium text-success">
                    <span class="h-1.5 w-1.5 rounded-full bg-success" />
                    {{ t('server.state.running') }}
                </span>
            </div>
            <p class="num mt-1.5 truncate text-[12.5px] text-base-content/55">
                {{ [place.name, store.images[0], sizeText(server)].filter(Boolean).join(' · ') }}
            </p>
            <div class="mt-4 flex flex-col gap-3">
                <UsageBar :label="t('portal.server.cpu')" :detail="t('server.cores', { n: server.cores })" :pct="23" />
                <UsageBar
                    :label="t('portal.server.memory')"
                    :detail="`${server.memory_mb / 1024} GB`"
                    :pct="41" />
                <UsageBar
                    v-if="server.traffic_gb"
                    :label="t('portal.server.trafficUsed')"
                    :detail="diskText(server.traffic_gb)"
                    :pct="18" />
            </div>
        </div>

        <div
            v-if="mode !== 'servers'"
            class="preview-card"
            :class="mode === 'both' && 'preview-second relative -mt-5 sm:ml-10'">
            <div class="flex items-center gap-2">
                <span class="h-1.5 w-1.5 rounded-full bg-success" />
                <span class="text-[13px] font-medium">{{ t('home.card.status') }}</span>
                <span v-if="lineTotal" class="num ml-auto text-[12px] text-base-content/55">
                    {{ tn('home.card.lines', lineTotal) }}
                </span>
            </div>
            <div class="mt-4">
                <UsageBar :label="t('home.card.usage')" detail="128 GB / 500 GB" :pct="26" />
            </div>
            <ul v-if="rows.length" class="mt-4 flex flex-col divide-y divide-base-300/60 border-t border-base-300/60">
                <li
                    v-for="(r, i) in rows"
                    :key="r.code"
                    class="preview-row flex items-center gap-2.5 py-2.5"
                    :style="{ '--i': i }">
                    <RegionFlag :code="r.code" />
                    <span class="min-w-0 flex-1 truncate text-[13px] font-medium">{{ regionName(r.code) }}</span>
                    <span class="num text-[12px] text-base-content/55">{{ tn('home.card.lines', r.line_count) }}</span>
                </li>
            </ul>
            <div class="mt-2 flex items-center justify-end gap-1 text-[12.5px] font-medium text-primary">
                {{ t('home.card.copy') }}
                <HomeIcon name="arrow" :weight="2" class="h-3 w-3" />
            </div>
        </div>
    </div>
</template>

<style scoped>
.preview-card {
    border-radius: 16px;
    border: 1px solid var(--color-base-300);
    background: var(--color-base-100);
    padding: 20px;
    box-shadow: 0 24px 60px -36px rgba(15, 23, 42, 0.5);
    animation: preview-in 900ms cubic-bezier(0.215, 0.61, 0.355, 1) 500ms backwards;
}

.preview-second {
    animation-delay: 680ms;
}

.preview-row {
    animation: row-in 600ms cubic-bezier(0.215, 0.61, 0.355, 1) calc(900ms + var(--i) * 60ms) backwards;
}

.preview-wrap {
    animation: float 4s ease-in-out infinite alternate;
}

/* 动画只动 transform / translate / opacity，由浏览器的合成线程播放，不占主线程 */
@keyframes preview-in {
    from {
        opacity: 0;
        transform: translateY(32px) scale(0.96) rotate(1.5deg);
    }
}

@keyframes row-in {
    from {
        opacity: 0;
        transform: translateX(22px);
    }
}

@keyframes float {
    to {
        translate: 0 9px;
    }
}

@media (prefers-reduced-motion: reduce) {
    .preview-wrap,
    .preview-card,
    .preview-row {
        animation: none;
    }
}
</style>
