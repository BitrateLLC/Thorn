<script setup lang="ts" generic="T extends string | number">
/**
 * 分段选择器：一组互斥按钮，v-model 为选中值。
 * 用于少量（2~5 个）选项的切换，比下拉框更直观。
 */
export interface SegmentedOption<V> {
    value: V
    label: string
    disabled?: boolean
    title?: string
}

withDefaults(
    defineProps<{
        options: SegmentedOption<T>[]
        size?: 'xs' | 'sm' | 'md'
        block?: boolean
        label?: string
    }>(),
    { size: 'sm', block: false, label: undefined },
)

const model = defineModel<T>({ required: true })
</script>

<template>
    <div
        role="radiogroup"
        :aria-label="label"
        class="inline-flex gap-0.5 rounded-md border border-base-300 bg-base-200/70 p-0.5"
        :class="block && 'flex w-full'">
        <button
            v-for="opt in options"
            :key="String(opt.value)"
            type="button"
            role="radio"
            :aria-checked="model === opt.value"
            :disabled="opt.disabled"
            :title="opt.title"
            class="rounded-[5px] whitespace-nowrap transition-colors disabled:cursor-not-allowed disabled:opacity-35"
            :class="[
                size === 'xs'
                    ? 'px-2 py-0.5 text-[11px]'
                    : size === 'md'
                      ? 'px-3.5 py-1.5 text-[13.5px]'
                      : 'px-3 py-1 text-[12px]',
                block && 'flex-1',
                model === opt.value
                    ? 'bg-base-300 font-medium text-base-content shadow-[0_1px_2px_rgb(0_0_0/0.2)]'
                    : 'text-base-content/60 enabled:hover:text-base-content',
            ]"
            @click="model = opt.value">
            {{ opt.label }}
        </button>
    </div>
</template>
