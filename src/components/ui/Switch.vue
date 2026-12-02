<script setup lang="ts">
import { computed } from 'vue'
import { SwitchRoot, SwitchThumb } from 'reka-ui'

/**
 * 开关：v-model:boolean。Reka Switch 提供键盘与 ARIA 支持。
 * 尺寸：sm（默认，顶栏用）/ xs（表格行内用）。
 */
const props = withDefaults(
    defineProps<{
        size?: 'sm' | 'xs'
        disabled?: boolean
        label?: string
    }>(),
    {
        size: 'sm',
        disabled: false,
        label: undefined,
    },
)

const model = defineModel<boolean>({ default: false })

const trackClass = computed(() =>
    props.size === 'sm' ? 'h-5 w-9 data-[state=checked]:bg-primary' : 'h-[14px] w-6 data-[state=checked]:bg-primary',
)

const thumbClass = computed(() =>
    props.size === 'sm'
        ? 'h-4 w-4 translate-x-[2px] data-[state=checked]:translate-x-[18px]'
        : 'h-[10px] w-[10px] translate-x-[2px] data-[state=checked]:translate-x-[12px]',
)
</script>

<template>
    <SwitchRoot
        v-model="model"
        :disabled="disabled"
        :aria-label="label"
        class="relative inline-flex shrink-0 cursor-pointer items-center rounded-full bg-base-content/20 shadow-inner transition-colors duration-200 outline-none focus-visible:ring-2 focus-visible:ring-primary/60 focus-visible:ring-offset-2 focus-visible:ring-offset-base-100 data-[disabled]:cursor-not-allowed data-[disabled]:opacity-50"
        :class="trackClass">
        <SwitchThumb
            class="block rounded-full bg-base-content/80 shadow-[0_1px_2px_rgba(0,0,0,0.25)] transition-[transform,background-color] duration-300 ease-[cubic-bezier(0.34,1.4,0.64,1)] data-[state=checked]:bg-white"
            :class="thumbClass" />
    </SwitchRoot>
</template>
