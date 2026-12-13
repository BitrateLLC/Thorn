<script setup lang="ts">
import ModuleHeader from '../../components/layout/ModuleHeader.vue'
import { useI18n } from '../../i18n'

const { t } = useI18n()
</script>

<template>
    <div class="flex min-h-full flex-col">
        <ModuleHeader :title="t('nav.brand')" />
        <main class="page-shell flex-1 pt-4 pb-5">
            <div class="panel max-w-2xl">
                <div class="flex items-start gap-4 px-5 py-5">
                    <span class="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-base-200">
                        <svg
                            viewBox="0 0 24 24"
                            class="h-[18px] w-[18px] text-base-content/60"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="1.5"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                            aria-hidden="true">
                            <rect x="5" y="10.5" width="14" height="9.5" rx="2" />
                            <path d="M8.5 10.5V8a3.5 3.5 0 0 1 7 0v2.5" />
                        </svg>
                    </span>
                    <div class="min-w-0">
                        <p class="text-[13px] font-medium text-base-content/85">{{ t('noAccess.title') }}</p>
                        <p class="sub mt-1.5 leading-relaxed">{{ t('noAccess.body') }}</p>
                    </div>
                </div>
            </div>
        </main>
    </div>
</template>
