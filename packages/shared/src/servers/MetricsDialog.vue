<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from '@thorn/i18n'
import { errorText } from '@thorn/i18n/server'
import type { IdcInstanceView, IdcMetricPoint, MetricSpan } from '@thorn/api/models'
import LineChart from '@thorn/ui/LineChart.vue'
import ModalShell from '@thorn/ui/ModalShell.vue'
import Segmented from '@thorn/ui/Segmented.vue'
import { formatBytes } from '../utils/format'

/** 一台云主机一段时间里的负载 */
const props = defineProps<{
    server: IdcInstanceView | null
    load: (id: string, span: MetricSpan) => Promise<IdcMetricPoint[]>
}>()
const emit = defineEmits<{ (e: 'close'): void }>()

const { t, locale } = useI18n()
const SPANS: MetricSpan[] = ['hour', 'day', 'week', 'month']
const span = ref<MetricSpan>('hour')
const points = ref<IdcMetricPoint[]>([])
const loading = ref(false)
const failure = ref('')
let seq = 0

async function read() {
    const id = props.server?.id
    if (!id) return
    // 换了时间范围，迟到的旧结果不要
    const mine = ++seq
    loading.value = true
    try {
        const list = await props.load(id, span.value)
        if (mine !== seq) return
        points.value = list
        failure.value = ''
    } catch (err) {
        if (mine === seq) failure.value = errorText(err)
    } finally {
        if (mine === seq) loading.value = false
    }
}

let timer = 0
watch(
    [() => props.server?.id, span],
    ([id], [before]) => {
        window.clearInterval(timer)
        if (id !== before) points.value = []
        failure.value = ''
        if (!id) return void seq++
        void read()
        // PVE 每分钟记一次
        timer = window.setInterval(() => document.visibilityState === 'visible' && void read(), 60_000)
    },
    { immediate: true },
)
onBeforeUnmount(() => window.clearInterval(timer))

const times = computed(() => points.value.map((p) => p.at))
const values = (key: Exclude<keyof IdcMetricPoint, 'at'>) => points.value.map((p) => p[key])
const percent = (v: number) => `${+(v * 100).toFixed(v < 0.1 ? 1 : 0)}%`
const bytes = (v: number) => formatBytes(v).replace(/\.0+ /, ' ')
const rate = (v: number) => `${bytes(v)}/s`
const charts = computed(() => [
    { title: t('server.metrics.cpu'), series: [{ name: 'CPU', values: values('cpu') }], format: percent, max: 1 },
    {
        title: t('server.metrics.memory'),
        series: [{ name: t('server.metrics.memory'), values: values('memory_used') }],
        format: bytes,
        max: (props.server?.memory_mb ?? 1) * 1024 ** 2,
    },
    {
        title: t('server.metrics.net'),
        series: [
            { name: t('server.metrics.in'), values: values('net_in') },
            { name: t('server.metrics.out'), values: values('net_out') },
        ],
        format: rate,
    },
    {
        title: t('server.metrics.disk'),
        series: [
            { name: t('server.metrics.read'), values: values('disk_read') },
            { name: t('server.metrics.write'), values: values('disk_write') },
        ],
        format: rate,
    },
])
const timeText = (secs: number) =>
    new Date(secs * 1000).toLocaleString(locale.value === 'zh' ? 'zh-CN' : 'en-US', {
        ...(span.value === 'week' || span.value === 'month' ? { month: 'numeric', day: 'numeric' } : {}),
        ...(span.value === 'month' ? {} : { hour: '2-digit', minute: '2-digit', hour12: false }),
    })
</script>

<template>
    <ModalShell
        :open="server !== null"
        :title="`${t('server.metrics')} · ${server?.name ?? ''}`"
        width="max-w-4xl"
        body-class="p-5"
        @close="emit('close')">
        <div class="mb-5 flex items-center gap-3">
            <Segmented
                v-model="span"
                size="md"
                :label="t('server.metrics')"
                :options="SPANS.map((value) => ({ value, label: t(`server.metrics.${value}`) }))" />
            <span v-if="loading" class="loading loading-spinner loading-xs text-base-content/50" />
        </div>
        <p v-if="failure && !points.length" class="py-20 text-center text-[13.5px] text-error" role="alert">
            {{ failure }}
        </p>
        <div
            v-else
            class="grid grid-cols-1 gap-x-8 gap-y-7 transition-opacity md:grid-cols-2"
            :class="loading && 'opacity-60'">
            <LineChart
                v-for="c in charts"
                :key="c.title"
                v-bind="c"
                :times="times"
                :format-time="timeText"
                :base="1024"
                :empty="loading ? '' : t('server.metrics.empty')" />
        </div>
    </ModalShell>
</template>
