<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'

/** 随时间变化的一两条线；没有数据的地方断开。指着某处或用方向键看那一刻的数值 */
const props = defineProps<{
    title: string
    /** 每个点的时间，秒 */
    times: number[]
    series: { name: string; values: (number | null)[] }[]
    format: (value: number) => string
    formatTime: (secs: number) => string
    /** 纵轴最大值；不给就按数据取整 */
    max?: number
    /** 数值的进位，字节用 1024 */
    base?: number
    empty: string
}>()

const HEIGHT = 150
const TOP = 8
const BOTTOM = 22
const LEFT = 62
const RIGHT = 8
/** 两种颜色在深浅两种底色上都分得清，色弱也可以 */
const COLORS = ['var(--color-primary)', '#d97706']

const box = ref<HTMLElement | null>(null)
const width = ref(400)
let observer: ResizeObserver | null = null
onMounted(() => {
    observer = new ResizeObserver(([entry]) => (width.value = Math.max(200, entry.contentRect.width)))
    observer.observe(box.value!)
})
onBeforeUnmount(() => observer?.disconnect())

const known = computed(() => props.series.flatMap((s) => s.values.filter((v) => v !== null)))

const top = computed(() => {
    if (props.max) return props.max
    const base = props.base ?? 1000
    const most = Math.max(...known.value, 1)
    const unit = base ** Math.floor(Math.log(most) / Math.log(base))
    return unit * ([1, 2, 4, 10, 20, 40, 100, 200, 400].find((n) => n * unit >= most) ?? base)
})
const x = (i: number) => {
    const { times } = props
    const span = times[times.length - 1] - times[0] || 1
    return LEFT + ((times[i] - times[0]) / span) * (width.value - LEFT - RIGHT)
}
const y = (v: number) => TOP + (1 - Math.min(v, top.value) / top.value) * (HEIGHT - TOP - BOTTOM)

const ticks = computed(() => [0, 0.5, 1].map((part) => ({ y: y(part * top.value), label: props.format(part * top.value) })))
const timeTicks = computed(() => {
    const count = Math.min(props.times.length, width.value < 380 ? 3 : 5)
    return Array.from({ length: count }, (_, n) => {
        const i = Math.round((n * (props.times.length - 1)) / Math.max(1, count - 1))
        const anchor = n === 0 ? 'start' : n === count - 1 ? 'end' : 'middle'
        return { x: x(i), label: props.formatTime(props.times[i]), anchor }
    })
})

/** 连续有数据的一段段 */
const lines = computed(() =>
    props.series.map((s) => {
        const runs: string[][] = [[]]
        const ends: { first: number; last: number }[] = []
        s.values.forEach((v, i) => {
            const run = runs[runs.length - 1]
            if (v === null) {
                if (run.length) runs.push([])
                return
            }
            if (!run.length) ends.push({ first: i, last: i })
            ends[ends.length - 1].last = i
            run.push(`${x(i).toFixed(1)},${y(v).toFixed(1)}`)
        })
        const drawn = runs.filter((r) => r.length)
        return {
            // 只有一个点时画成圆点
            line: drawn.map((r) => `M${r.join('L')}${r.length === 1 ? `L${r[0]}` : ''}`).join(''),
            area: drawn
                .map((r, n) => `M${x(ends[n].first)},${y(0)}L${r.join('L')}L${x(ends[n].last)},${y(0)}Z`)
                .join(''),
        }
    }),
)

const at = ref<number | null>(null)
function point(e: PointerEvent) {
    const mouse = e.clientX - box.value!.getBoundingClientRect().left
    let best = 0
    props.times.forEach((_, i) => {
        if (Math.abs(x(i) - mouse) < Math.abs(x(best) - mouse)) best = i
    })
    at.value = best
}
function step(by: number) {
    const last = props.times.length - 1
    at.value = Math.min(last, Math.max(0, (at.value ?? last + (by < 0 ? 1 : 0)) + by))
}
const shown = computed(() => {
    const i = at.value
    if (i === null || i >= props.times.length) return null
    return {
        x: x(i),
        time: props.formatTime(props.times[i]),
        rows: props.series.map((s, n) => ({ name: s.name, color: COLORS[n], value: s.values[i] })),
    }
})
const text = (v: number | null) => (v === null ? '—' : props.format(v))
/** 最近一次的数值 */
const latest = (s: { values: (number | null)[] }) => s.values.filter((v) => v !== null).at(-1) ?? null
</script>

<template>
    <figure class="min-w-0">
        <figcaption class="mb-2 flex items-center gap-4 text-[13px]">
            <span class="font-medium">{{ title }}</span>
            <span class="num ml-auto flex gap-4 text-base-content/65">
                <span v-for="(s, n) in series" :key="s.name" class="flex items-center gap-1.5">
                    <i v-if="series.length > 1" class="h-0.5 w-3 rounded-full" :style="{ background: COLORS[n] }" />
                    <template v-if="series.length > 1">{{ s.name }}</template>
                    <span class="font-medium text-base-content">{{ text(latest(s)) }}</span>
                </span>
            </span>
        </figcaption>
        <div
            ref="box"
            class="relative rounded outline-none focus-visible:ring-2 focus-visible:ring-primary/50"
            role="img"
            tabindex="0"
            :aria-label="`${title}：${series.map((s) => `${s.name} ${text(latest(s))}`).join('，')}`"
            @pointermove="point"
            @pointerdown="point"
            @pointerleave="at = null"
            @blur="at = null"
            @keydown.left.prevent="step(-1)"
            @keydown.right.prevent="step(1)">
            <svg :width="width" :height="HEIGHT" class="block" aria-hidden="true">
                <g v-for="t in ticks" :key="t.y">
                    <line :x1="LEFT" :x2="width - RIGHT" :y1="t.y" :y2="t.y" stroke="var(--color-base-300)" />
                    <text :x="LEFT - 8" :y="t.y + 4" text-anchor="end" class="num fill-base-content/55 text-[11px]">
                        {{ t.label }}
                    </text>
                </g>
                <template v-if="known.length">
                    <text
                        v-for="(t, n) in timeTicks"
                        :key="n"
                        :x="t.x"
                        :y="HEIGHT - 4"
                        :text-anchor="t.anchor"
                        class="num fill-base-content/55 text-[11px]">
                        {{ t.label }}
                    </text>
                    <path v-if="lines.length === 1" :d="lines[0].area" :fill="COLORS[0]" opacity="0.1" />
                    <path
                        v-for="(l, n) in lines"
                        :key="n"
                        :d="l.line"
                        fill="none"
                        :stroke="COLORS[n]"
                        stroke-width="2"
                        stroke-linejoin="round"
                        stroke-linecap="round" />
                </template>
                <g v-if="shown && known.length">
                    <line
                        :x1="shown.x"
                        :x2="shown.x"
                        :y1="TOP"
                        :y2="HEIGHT - BOTTOM"
                        stroke="currentColor"
                        opacity="0.35" />
                    <template v-for="r in shown.rows" :key="r.name">
                        <circle
                            v-if="r.value !== null"
                            :cx="shown.x"
                            :cy="y(r.value)"
                            r="4"
                            :fill="r.color"
                            stroke="var(--color-base-100)"
                            stroke-width="2" />
                    </template>
                </g>
            </svg>
            <p
                v-if="!known.length"
                class="absolute inset-0 flex items-center justify-center pb-4 pl-14 text-[13px] text-base-content/50">
                {{ empty }}
            </p>
            <div
                v-else-if="shown"
                class="pointer-events-none absolute top-0 z-10 rounded-md border border-base-300 bg-base-100 px-2.5 py-1.5 text-[12px] whitespace-nowrap shadow-lg"
                :style="shown.x > width / 2 ? { right: `${width - shown.x + 10}px` } : { left: `${shown.x + 10}px` }">
                <div class="num mb-0.5 text-base-content/55">{{ shown.time }}</div>
                <div v-for="r in shown.rows" :key="r.name" class="flex items-center gap-1.5">
                    <i class="h-0.5 w-3 rounded-full" :style="{ background: r.color }" />
                    <span class="num font-semibold">{{ text(r.value) }}</span>
                    <span v-if="series.length > 1" class="text-base-content/60">{{ r.name }}</span>
                </div>
            </div>
        </div>
    </figure>
</template>
