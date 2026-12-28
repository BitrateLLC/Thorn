<script setup lang="ts">
import { nextTick } from 'vue'

/** 表格行最前面的拖动手柄，配合 useDragSort 使用 */
const props = defineProps<{
    id: number
    name: string
    sort: { start: (e: PointerEvent, id: number) => void; nudge: (id: number, delta: number) => void }
}>()

function nudge(e: KeyboardEvent, delta: number) {
    const handle = e.currentTarget as HTMLElement
    props.sort.nudge(props.id, delta)
    // 换位会移动这一行的元素，浏览器会因此丢掉焦点
    void nextTick(() => handle.focus())
}
</script>

<template>
    <button
        type="button"
        class="flex h-7 w-6 cursor-grab touch-none items-center justify-center rounded text-base-content/35 transition-colors hover:bg-base-content/[0.07] hover:text-base-content/70"
        title="拖动排序"
        :aria-label="`拖动排序：${name}，也可以按上下方向键`"
        @pointerdown="sort.start($event, id)"
        @keydown.up.prevent="nudge($event, -1)"
        @keydown.down.prevent="nudge($event, 1)">
        <svg viewBox="0 0 24 24" class="h-4 w-4" fill="currentColor" aria-hidden="true">
            <circle cx="9" cy="6" r="1.5" />
            <circle cx="15" cy="6" r="1.5" />
            <circle cx="9" cy="12" r="1.5" />
            <circle cx="15" cy="12" r="1.5" />
            <circle cx="9" cy="18" r="1.5" />
            <circle cx="15" cy="18" r="1.5" />
        </svg>
    </button>
</template>
