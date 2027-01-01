<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { useI18n } from '@thorn/i18n'
import type { PublicRegionView } from '@thorn/api/models'
import RegionFlag from '@thorn/ui/RegionFlag.vue'
import { prefersReducedMotion } from '../../motion'
import { type Mode, regionName, site } from './useShowcase'

/** 云主机的机房和线路的出口地区 */
const props = defineProps<{ mode: Mode; sites: string[]; regions: PublicRegionView[] }>()

const { t, tn } = useI18n()

const rows = computed(() =>
    [
        { key: 'servers', list: props.sites.map(site) },
        { key: 'plans', list: props.regions.map((r) => ({ code: r.code, name: regionName(r.code) })) },
    ].filter((r) => r.list.length),
)
const title = computed(() =>
    rows.value.length > 1
        ? t('home.regions.title.both')
        : tn(`home.regions.title.${rows.value[0].key}`, rows.value[0].list.length),
)

/** 线路多到一行放不下才滚动，否则直接排开；系统设置了减少动态效果时也不滚 */
const marquee = ref(false)
const tracks = ref<HTMLElement[]>([])
watch(
    () => props.regions,
    async () => {
        marquee.value = false
        await nextTick()
        const track = tracks.value.find((el) => el.dataset.key === 'plans')
        if (!track || prefersReducedMotion()) return
        const width = ([...track.children] as HTMLElement[]).reduce((sum, el) => sum + el.offsetWidth + 12, 0)
        marquee.value = width > (track.parentElement?.clientWidth ?? 0)
    },
    { immediate: true, flush: 'post' },
)
const rolls = (key: string) => key === 'plans' && marquee.value
</script>

<template>
    <section id="regions" class="landing-section scroll-mt-16">
        <div class="front-container">
            <div v-reveal>
                <p class="landing-eyebrow">{{ t('home.regions.eyebrow') }}</p>
                <h2 class="landing-title">{{ title }}</h2>
            </div>

            <div class="mt-8 flex flex-col gap-7">
                <div v-for="row in rows" :key="row.key">
                    <h3 v-if="rows.length > 1" class="mb-3 text-[14px] font-medium text-base-content/60">
                        {{ t(`home.regions.${row.key}`) }}
                    </h3>
                    <div class="overflow-hidden" :class="{ 'marquee-mask': rolls(row.key) }">
                        <div
                            ref="tracks"
                            :data-key="row.key"
                            class="marquee-track flex items-center gap-3"
                            :class="rolls(row.key) ? 'w-max pr-3' : 'flex-wrap'">
                            <template v-for="round in rolls(row.key) ? 2 : 1" :key="round">
                                <div
                                    v-for="r in row.list"
                                    :key="`${round}-${r.name}`"
                                    class="flex shrink-0 items-center gap-2 rounded-full border border-base-300 bg-base-100 px-4 py-2"
                                    :aria-hidden="round > 1 || undefined">
                                    <RegionFlag v-if="r.code" :code="r.code" />
                                    <span class="text-[13.5px] text-base-content/80">{{ r.name }}</span>
                                </div>
                            </template>
                        </div>
                    </div>
                </div>
            </div>
        </div>
    </section>
</template>

<style scoped>
.marquee-mask {
    mask-image: linear-gradient(to right, transparent, #000 140px, #000 calc(100% - 140px), transparent);
}

.marquee-mask .marquee-track {
    animation: marquee 34s linear infinite;
}

@keyframes marquee {
    to {
        transform: translateX(-50%);
    }
}
</style>
