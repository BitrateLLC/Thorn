<script setup lang="ts">
/**
 * 节点编辑器里的一块分区卡片。`id` 会成为锚点 `nodesec-<id>`，
 * 左侧导航靠它滚动定位；`issues` > 0 时边框变红提示该区有待修正项。
 */
withDefaults(
    defineProps<{
        id: string
        title: string
        description?: string
        issues?: number
        collapsed?: boolean
    }>(),
    { description: undefined, issues: 0, collapsed: false },
)

defineEmits<{ (e: 'toggle'): void }>()
</script>

<template>
    <section
        :id="`nodesec-${id}`"
        :data-section="id"
        class="scroll-mt-14 rounded-lg border bg-base-100 transition-colors"
        :class="issues > 0 ? 'border-error/50' : 'border-base-300/80'">
        <header class="flex items-start justify-between gap-3 px-4 py-3">
            <div class="min-w-0">
                <h3 class="flex items-center gap-2 text-[13px] leading-tight font-semibold">
                    {{ title }}
                    <span v-if="issues > 0" class="num text-[11px] font-normal text-error">{{ issues }} 处待修正</span>
                </h3>
                <p v-if="description" class="sub mt-1">{{ description }}</p>
            </div>
            <div class="flex shrink-0 items-center gap-2">
                <slot name="aside" />
            </div>
        </header>
        <div v-if="!collapsed" class="px-4 pb-4">
            <slot />
        </div>
    </section>
</template>
