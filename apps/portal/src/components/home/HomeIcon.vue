<script setup lang="ts">
/** 首页用的线条图标 */
const ICONS = {
    lines: [
        'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18Z',
        'M3 12h18',
        'M12 3c2.4 2.6 3.8 5.7 3.8 9S14.4 18.4 12 21c-2.4-2.6-3.8-5.7-3.8-9S9.6 5.6 12 3Z',
    ],
    relay: ['M5 6.5h6a3.5 3.5 0 0 1 0 7H9a3.5 3.5 0 0 0 0 7h10', 'M17 17.5l-3-3 3-3'],
    clients: ['M4.5 8.5 12 4l7.5 4.5v7L12 20l-7.5-4.5z', 'M12 12v8', 'M4.5 8.5 12 12l7.5-3.5'],
    usage: ['M12 3.5 4.5 7v5c0 4.3 3 7.4 7.5 8.5 4.5-1.1 7.5-4.2 7.5-8.5V7z', 'm9 12 2.2 2.2L15.5 10'],
    console: ['M4 5.5h16v13H4z', 'm7.5 9.5 2.5 2.5-2.5 2.5', 'M12.5 14.5h4'],
    metrics: ['M4 4.5v15h16', 'm7.5 14.5 3.5-4 3 2.5 4.5-6'],
    snapshot: ['M4.5 12a7.5 7.5 0 1 0 2.3-5.4L4.5 8.8', 'M4.5 4.5v4.3h4.3', 'M12 8v4.3l2.8 1.7'],
    hourly: ['M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17Z', 'M12 7.5V12l3.2 2'],
    upgrade: ['M12 19.5v-13', 'm6.5 12 5.5-5.5 5.5 5.5', 'M6 3.5h12'],
    arrow: ['M5 12h13M13 6.5 18.5 12 13 17.5'],
    check: ['m5 12.5 4.5 4.5L19 7.5'],
    chevron: ['m6 9.5 6 6 6-6'],
    plus: ['M12 4.5v15M4.5 12h15'],
    user: ['M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8ZM4.5 20a7.5 7.5 0 0 1 15 0'],
    login: ['M9.5 4.5H6a1.5 1.5 0 0 0-1.5 1.5v12A1.5 1.5 0 0 0 6 19.5h3.5M14 8.5 18.5 12 14 15.5M18.5 12h-9'],
} as const
export type HomeIconName = keyof typeof ICONS

withDefaults(defineProps<{ name: HomeIconName; weight?: number }>(), { weight: 1.7 })
</script>

<template>
    <svg
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        :stroke-width="weight"
        stroke-linecap="round"
        stroke-linejoin="round"
        aria-hidden="true">
        <path v-for="d in ICONS[name]" :key="d" :d="d" />
    </svg>
</template>
