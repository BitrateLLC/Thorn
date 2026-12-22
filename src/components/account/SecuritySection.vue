<script setup lang="ts">
/** 「登录与安全」里的一块：左侧图标，标题（可带状态标签和一行说明），右侧操作，下方列表。 */
defineProps<{
    title: string
    badge?: string
    sub?: string
}>()
</script>

<template>
    <section class="px-6 py-5">
        <div class="flex flex-wrap items-center gap-x-4 gap-y-3">
            <span
                class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-primary/10 text-primary"
                aria-hidden="true">
                <svg
                    viewBox="0 0 24 24"
                    class="h-5 w-5"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="1.7"
                    stroke-linecap="round"
                    stroke-linejoin="round">
                    <slot name="icon" />
                </svg>
            </span>
            <div class="min-w-0 flex-1 basis-28">
                <div class="flex items-center gap-2">
                    <h3 class="text-[15px] font-medium">{{ title }}</h3>
                    <span
                        v-if="badge"
                        class="rounded-full bg-success/12 px-2 py-0.5 text-[12px] leading-tight font-medium text-success">
                        {{ badge }}
                    </span>
                </div>
                <p v-if="sub" class="mt-0.5 text-[13px] leading-relaxed text-base-content/55">{{ sub }}</p>
            </div>
            <div v-if="$slots.actions" class="flex shrink-0 items-center gap-2">
                <slot name="actions" />
            </div>
        </div>
        <ul
            v-if="$slots.default"
            class="mt-4 divide-y divide-base-300/60 rounded-xl border border-base-300/80 sm:ml-14">
            <slot />
        </ul>
    </section>
</template>
