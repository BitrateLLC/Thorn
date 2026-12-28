<script setup lang="ts">
import { computed } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useAuth } from '@thorn/shared/useAuth'
import { useI18n } from '@thorn/i18n'
import { findModule } from '../constants/modules'

/** 窄屏下没有侧边栏时，切换同一个一级菜单里的页面 */
const props = defineProps<{ module: string }>()

const route = useRoute()
const router = useRouter()
const { hasPermission } = useAuth()
const { t } = useI18n()

const pages = computed(() =>
    (findModule(props.module)?.children ?? []).filter((c) => !c.permission || hasPermission(c.permission)),
)
</script>

<template>
    <div class="page-shell pt-4 md:hidden">
        <div class="glass-soft flex gap-1 overflow-x-auto rounded-lg p-1">
            <button
                v-for="c in pages"
                :key="c.id"
                type="button"
                class="flex-1 rounded-md px-2 py-1.5 text-[13px] whitespace-nowrap transition-colors"
                :class="
                    route.meta.child === c.id
                        ? 'bg-base-content/[0.08] text-base-content'
                        : 'text-base-content/60 hover:text-base-content'
                "
                @click="router.push(c.path)">
                {{ t(c.label) }}
            </button>
        </div>
    </div>
</template>
