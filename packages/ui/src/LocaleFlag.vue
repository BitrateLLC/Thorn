<script setup lang="ts">
import type { Locale } from '@thorn/i18n'

defineProps<{ locale: Locale }>()
</script>

<template>
    <span class="inline-block h-3 w-[18px] shrink-0 overflow-hidden rounded-[2px] ring-1 ring-black/10">
        <svg v-if="locale === 'zh'" viewBox="0 0 18 12" class="h-full w-full" aria-hidden="true">
            <rect width="18" height="12" fill="#DE2910" />
            <path
                d="m4 2.6.62 1.56 1.68.09-1.3 1.07.45 1.62L4 6.06 2.55 6.94l.45-1.62-1.3-1.07 1.68-.09z"
                fill="#FFDE00" />
            <circle cx="7.2" cy="2.6" r=".5" fill="#FFDE00" />
            <circle cx="8.1" cy="3.9" r=".5" fill="#FFDE00" />
            <circle cx="8.1" cy="5.5" r=".5" fill="#FFDE00" />
            <circle cx="7.2" cy="6.8" r=".5" fill="#FFDE00" />
        </svg>
        <svg v-else viewBox="0 0 18 12" class="h-full w-full" aria-hidden="true">
            <rect width="18" height="12" fill="#012169" />
            <path d="M0 0l18 12M18 0L0 12" stroke="#ffffff" stroke-width="2.4" />
            <path d="M0 0l18 12M18 0L0 12" stroke="#C8102E" stroke-width="1.1" />
            <path d="M9 0v12M0 6h18" stroke="#ffffff" stroke-width="4" />
            <path d="M9 0v12M0 6h18" stroke="#C8102E" stroke-width="2.2" />
        </svg>
    </span>
</template>
