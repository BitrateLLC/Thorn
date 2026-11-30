<script setup lang="ts">
import ModuleHeader from './ModuleHeader.vue'
import type { ModuleMeta } from '../../shared/constants/modules'

defineProps<{
    module: ModuleMeta
    /** 这个模块缺什么，用一句实话写清楚 */
    missing: string
}>()
</script>

<template>
    <div class="flex min-h-full flex-col">
        <ModuleHeader :title="module.label" />

        <main class="mx-auto w-full max-w-[1560px] flex-1 px-4 pt-4 pb-6 lg:px-6">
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
                            <path v-for="(d, i) in module.icon" :key="i" :d="d" />
                        </svg>
                    </span>
                    <div class="min-w-0">
                        <p class="text-[13px] font-medium text-base-content/85">
                            {{ missing }}
                        </p>
                        <p class="sub mt-1.5 leading-relaxed">
                            模块入口和页面骨架已经就位；接口与字段确定后，在这一页按代理节点模块的密度和组件规范补齐，不需要改动外层导航。
                        </p>
                    </div>
                </div>
                <div class="flex items-center gap-2 border-t border-base-300/60 px-5 py-2.5">
                    <span class="dot" />
                    <span class="num text-[11px] text-base-content/70">{{ module.path }}</span>
                </div>
            </div>
        </main>
    </div>
</template>
