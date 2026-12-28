<script setup lang="ts">
import { computed } from 'vue'
import {
    SelectContent,
    SelectItem,
    SelectItemIndicator,
    SelectItemText,
    SelectPortal,
    SelectRoot,
    SelectTrigger,
    SelectValue,
    SelectViewport,
} from 'reka-ui'

/**
 * 下拉选择：v-model:string | number。
 * 外观沿用项目 input 风格，弹层由 Reka 提供（键盘导航、点击外部关闭）。
 */
export interface SelectOption {
    value: string | number
    label: string
}

// aria-label 等属性给按钮，外层没有自己的元素
defineOptions({ inheritAttrs: false })

const props = withDefaults(
    defineProps<{
        options: SelectOption[]
        placeholder?: string
        size?: 'xs' | 'sm' | 'md'
        disabled?: boolean
        class?: string
    }>(),
    {
        placeholder: '请选择',
        size: 'sm',
        disabled: false,
        class: '',
    },
)

const model = defineModel<string | number | undefined>()

const triggerClass = computed(
    () =>
        ({
            xs: 'h-6 min-h-6 px-2 text-[11px]',
            sm: 'h-8 min-h-8 px-2.5 text-[12px]',
            md: 'h-9 min-h-9 px-3 text-[13.5px]',
        })[props.size],
)
</script>

<template>
    <SelectRoot v-model="model" :disabled="disabled">
        <SelectTrigger
            v-bind="$attrs"
            class="input flex items-center justify-between gap-1.5 text-left whitespace-nowrap focus:outline-none data-[placeholder]:text-base-content/50 disabled:cursor-not-allowed disabled:opacity-50"
            :class="[triggerClass, props.class]">
            <SelectValue :placeholder="placeholder" />
            <svg
                viewBox="0 0 24 24"
                class="h-3 w-3 shrink-0 text-base-content/45"
                fill="none"
                stroke="currentColor"
                stroke-width="2.2"
                stroke-linecap="round"
                stroke-linejoin="round"
                aria-hidden="true">
                <path d="m6 9 6 6 6-6" />
            </svg>
        </SelectTrigger>
        <SelectPortal>
            <SelectContent
                position="popper"
                :side-offset="4"
                class="z-50 max-h-64 min-w-[var(--reka-select-trigger-width)] overflow-hidden rounded-lg border border-base-300 bg-base-100 p-1 shadow-lg"
                :class="size === 'md' ? 'text-[13.5px]' : 'text-[12.5px]'">
                <SelectViewport>
                    <SelectItem
                        v-for="opt in options"
                        :key="opt.value"
                        :value="opt.value"
                        class="ui-menu-item justify-between data-[highlighted]:bg-base-content/[0.06]">
                        <SelectItemText>{{ opt.label }}</SelectItemText>
                        <SelectItemIndicator>
                            <svg
                                viewBox="0 0 24 24"
                                class="h-3.5 w-3.5 text-primary"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="2.4"
                                stroke-linecap="round"
                                stroke-linejoin="round"
                                aria-hidden="true">
                                <path d="m5 12.5 4.5 4.5L19 7.5" />
                            </svg>
                        </SelectItemIndicator>
                    </SelectItem>
                </SelectViewport>
            </SelectContent>
        </SelectPortal>
    </SelectRoot>
</template>
