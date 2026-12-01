<script setup lang="ts">
import { computed } from 'vue'

/** 操作系统小徽标：一块带底色的方形 logo，深浅主题都清楚 */
const props = defineProps<{
    os: string | null | undefined
    osName?: string | null
    arch?: string | null
}>()

const kind = computed(() => {
    const v = `${props.os ?? ''} ${props.osName ?? ''}`.toLowerCase()
    if (
        v.includes('linux') ||
        v.includes('debian') ||
        v.includes('ubuntu') ||
        v.includes('alpine') ||
        v.includes('centos') ||
        v.includes('rocky') ||
        v.includes('alma') ||
        v.includes('arch')
    ) {
        return 'linux'
    }
    if (v.includes('win')) return 'windows'
    if (v.includes('darwin') || v.includes('mac')) return 'mac'
    return 'other'
})

const titleText = computed(() => {
    const label = props.osName || props.os || '未知系统'
    return `${label}${props.arch ? ` / ${props.arch}` : ''}`
})

const badge = computed(
    () =>
        ({
            linux: 'bg-primary/15 text-primary',
            windows: 'bg-info/15 text-info',
            mac: 'bg-base-content/10 text-base-content/75',
            other: 'bg-base-content/10 text-base-content/65',
        })[kind.value],
)
</script>

<template>
    <span class="inline-flex items-center rounded-[4px] p-[2px]" :class="badge" :title="titleText">
        <svg
            v-if="kind === 'linux'"
            viewBox="0 0 24 24"
            class="h-[13px] w-[13px] shrink-0 text-current"
            role="img"
            aria-label="Linux">
            <path
                d="M12 2.2c-3.2 0-5 2.7-5 6.1 0 2-.9 3.7-1.7 5.1-.7 1.1-1 1.8-1 2.5 0 1.6 3.4 2.9 7.7 2.9s7.7-1.3 7.7-2.9c0-.7-.3-1.4-1-2.5-.8-1.4-1.7-3.1-1.7-5.1 0-3.4-1.8-6.1-5-6.1Z"
                fill="currentColor" />
            <ellipse cx="12" cy="12.7" rx="3.1" ry="3.5" fill="var(--color-base-100)" opacity="0.85" />
            <circle cx="10.2" cy="7.6" r="0.95" fill="var(--color-base-100)" />
            <circle cx="13.8" cy="7.6" r="0.95" fill="var(--color-base-100)" />
            <path d="M12 9.3 10.7 11h2.6Z" fill="#f0a44a" />
        </svg>

        <svg
            v-else-if="kind === 'windows'"
            viewBox="0 0 24 24"
            class="h-[13px] w-[13px] shrink-0 text-current"
            role="img"
            aria-label="Windows">
            <path
                d="M3 5.2 11 4v7.3H3Zm9.5-1.5L21 2.5v9.5h-8.5ZM3 12.7h8v7.2l-8-1.2Zm9.5 0H21v9.2l-8.5-1.2Z"
                fill="currentColor" />
        </svg>

        <svg
            v-else-if="kind === 'mac'"
            viewBox="0 0 24 24"
            class="h-[13px] w-[13px] shrink-0 text-current"
            role="img"
            aria-label="macOS">
            <path
                d="M15.8 3.4c.8-1 1.3-2.3 1.2-3.4h-1.3c-.9 0-1.7.6-2.3 1.2-.6.7-1 1.6-.9 2.5 1.2.1 2.4-.5 3.3-1.3Zm4.9 14c-.6 1.3-1.5 2.8-2.6 3.8-.8.8-1.5 1.2-2.2 1.2-.7 0-1-.2-1.9-.2-.9 0-1.2.2-1.9.2-.7 0-1.5-.5-2.3-1.3C7.7 18.8 6.5 14 8 11c.7-1.4 2-2.3 3.4-2.3.7 0 1.4.5 1.9.5.6 0 1.4-.6 2.4-.5.9 0 1.9.5 2.6 1.3-2.3 1.2-1.9 4.4.4 5.2Z"
                fill="currentColor" />
        </svg>

        <svg v-else viewBox="0 0 24 24" class="h-[13px] w-[13px] shrink-0 text-current" role="img" aria-label="系统">
            <rect x="3.5" y="5" width="17" height="6" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.6" />
            <rect x="3.5" y="13" width="17" height="6" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.6" />
            <path d="M7 8h.01M7 16h.01" stroke="currentColor" stroke-width="2" stroke-linecap="round" />
        </svg>
    </span>
</template>
