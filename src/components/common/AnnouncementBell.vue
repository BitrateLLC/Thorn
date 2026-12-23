<script setup lang="ts">
import type { Announcements } from '../../composables/useAnnouncements'
import { localized, useI18n } from '../../i18n'
import { formatDay } from '../../shared/utils/format'
import ModalShell from '../layout/ModalShell.vue'
import LinkedText from './LinkedText.vue'

/** 顶栏的公告按钮和公告弹窗；一条公告都没有时不显示 */
defineProps<{ notices: Announcements }>()

const { t } = useI18n()
</script>

<template>
    <button
        v-if="notices.items.length"
        type="button"
        class="relative flex h-10 w-10 items-center justify-center rounded-xl text-base-content/60 transition-colors hover:bg-base-content/[0.06] hover:text-base-content"
        :title="t('notice.title')"
        :aria-label="t(notices.unread.length ? 'notice.unread' : 'notice.title')"
        @click="notices.open()">
        <svg
            viewBox="0 0 24 24"
            class="h-[18px] w-[18px]"
            fill="none"
            stroke="currentColor"
            stroke-width="1.6"
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true">
            <path d="M6 16.5V11a6 6 0 1 1 12 0v5.5l1.5 2h-15Z" />
            <path d="M10 21h4" />
        </svg>
        <span
            v-if="notices.unread.length"
            class="absolute top-2 right-2 h-2 w-2 rounded-full bg-error ring-2 ring-base-100" />
    </button>

    <ModalShell
        :open="notices.shown !== null"
        :title="t('notice.title')"
        width="max-w-lg"
        body-class="px-5"
        @close="notices.close()">
        <article
            v-for="a in notices.shown ?? []"
            :key="a.id"
            class="border-b border-base-300/70 py-4 last:border-b-0">
            <div class="flex items-baseline justify-between gap-4">
                <h3 class="min-w-0 text-[15px] font-semibold break-words">{{ localized(a.title, a.title_en) }}</h3>
                <time class="shrink-0 text-[12.5px] text-base-content/50">{{ formatDay(a.published_at) }}</time>
            </div>
            <p class="mt-2 text-[14px] leading-relaxed text-base-content/75">
                <LinkedText :text="localized(a.body, a.body_en)" />
            </p>
        </article>
        <template #footer>
            <button type="button" class="btn btn-primary btn-sm h-9 min-h-9 px-4 text-[13.5px]" @click="notices.close()">
                {{ t('notice.ok') }}
            </button>
        </template>
    </ModalShell>
</template>
