<script setup lang="ts">
import { TooltipContent, TooltipPortal, TooltipProvider, TooltipRoot, TooltipTrigger } from 'reka-ui'

/**
 * 悬浮提示：包住目标元素（as-child），hover / 键盘聚焦时显示。
 */
withDefaults(
    defineProps<{
        content: string
        side?: 'top' | 'right' | 'bottom' | 'left'
        delay?: number
    }>(),
    {
        side: 'bottom',
        delay: 200,
    },
)
</script>

<template>
    <TooltipProvider :delay-duration="delay">
        <TooltipRoot>
            <TooltipTrigger as-child>
                <slot />
            </TooltipTrigger>
            <TooltipPortal>
                <TooltipContent
                    :side="side"
                    :side-offset="6"
                    class="z-[60] rounded-md border border-base-300 bg-base-100 px-2 py-1 text-[11px] whitespace-nowrap text-base-content shadow-md">
                    {{ content }}
                </TooltipContent>
            </TooltipPortal>
        </TooltipRoot>
    </TooltipProvider>
</template>
