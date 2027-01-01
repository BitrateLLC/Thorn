<script setup lang="ts">
import type { IdcChoreView } from '@thorn/api/models'
import { formatClock, formatDay } from '@thorn/shared/utils/format'
import { TONE_CLASS, type Tone } from '@thorn/shared/utils/server'

/** 集群上做模板、清理残留的进度和结果 */
defineProps<{ chores: IdcChoreView[] }>()

const KIND: Record<string, string> = {
    build_template: '制作模板',
    delete_template: '删除模板',
    destroy: '删除残留的机器',
    clear_backups: '删除残留的备份',
    adopt: '接管',
}
const STATE: Record<IdcChoreView['state'], { label: string; tone: Tone }> = {
    open: { label: '执行中', tone: 'warning' },
    succeeded: { label: '成功', tone: 'success' },
    failed: { label: '失败', tone: 'error' },
}
const when = (secs: number) => `${formatDay(secs)} ${formatClock(secs)}`
</script>

<template>
    <section v-if="chores.length">
        <h3 class="mb-1 text-[13px] font-semibold">最近的操作</h3>
        <ul class="divide-y divide-base-300/50 text-[13px]">
            <li v-for="c in chores" :key="c.id" class="py-2.5">
                <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
                    <span class="font-medium">{{ KIND[c.kind] ?? c.kind }}</span>
                    <span class="num min-w-0 break-all text-base-content/70">{{ c.title }}</span>
                    <span
                        class="inline-flex items-center gap-1.5 rounded-full px-2 py-0.5 text-[12px] font-medium"
                        :class="TONE_CLASS[STATE[c.state].tone]">
                        <span v-if="c.state === 'open'" class="loading loading-spinner h-3 w-3" aria-hidden="true" />
                        {{ STATE[c.state].label }}{{ c.percent === null ? '' : ` ${c.percent}%` }}
                    </span>
                    <span class="num ml-auto text-[12px] text-base-content/50">{{ when(c.created_at) }}</span>
                </div>
                <p
                    v-if="c.error"
                    class="mt-1 text-[12.5px] break-words"
                    :class="c.state === 'failed' ? 'text-error' : 'text-warning'">
                    {{ c.error }}
                </p>
            </li>
        </ul>
    </section>
</template>
