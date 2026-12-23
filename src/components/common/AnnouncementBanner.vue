<script setup lang="ts">
import type { Announcements } from '../../composables/useAnnouncements'
import { localized, useI18n } from '../../i18n'

/** 页面最上方的横幅公告，看过或关掉后不再出现 */
defineProps<{ notices: Announcements }>()

const { t } = useI18n()
</script>

<template>
    <div v-if="notices.banner" class="bg-primary text-primary-content">
        <div class="front-container flex h-10 items-center gap-3 text-[13.5px]">
            <button
                type="button"
                class="flex min-w-0 flex-1 items-center justify-center gap-2.5"
                @click="notices.open([notices.banner])">
                <span class="truncate font-medium">{{ localized(notices.banner.title, notices.banner.title_en) }}</span>
                <span class="shrink-0 underline underline-offset-2 opacity-85">{{ t('notice.view') }}</span>
            </button>
            <button
                type="button"
                class="-mr-1.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-md opacity-80 transition-opacity hover:opacity-100"
                :aria-label="t('common.close')"
                @click="notices.markRead([notices.banner])">
                <svg
                    viewBox="0 0 24 24"
                    class="h-4 w-4"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="1.8"
                    stroke-linecap="round"
                    aria-hidden="true">
                    <path d="M6 6l12 12M18 6 6 18" />
                </svg>
            </button>
        </div>
    </div>
</template>
