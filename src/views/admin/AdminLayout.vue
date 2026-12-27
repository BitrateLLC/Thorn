<script setup lang="ts">
import { computed } from 'vue'
import { RouterView, useRoute, useRouter } from 'vue-router'
import ModuleRail from '../../components/layout/ModuleRail.vue'
import TopBar from '../../components/layout/TopBar.vue'
import { useAuth } from '../../composables/useAuth'
import { visibleModules } from '../../shared/constants/modules'

const route = useRoute()
const router = useRouter()
const { hasPermission } = useAuth()

const activeModule = computed(() => route.meta.module ?? '')
const activeChild = computed(() => route.meta.child ?? '')

// 侧边栏按当前用户的权限动态生成
const modules = computed(() => visibleModules(hasPermission))

function navigate(moduleId: string, childId?: string) {
    const mod = modules.value.find((m) => m.id === moduleId)
    if (!mod) {
        // 例如点品牌标志但没有仪表盘权限：回到第一个有权限的页面
        void router.push('/admin')
        return
    }
    if (childId) {
        const child = mod.children.find((c) => c.id === childId)
        if (child) {
            void router.push(child.path)
            return
        }
    }
    void router.push(mod.children[0]?.path ?? mod.path)
}
</script>

<template>
    <div class="flex min-h-screen flex-col md:h-screen md:flex-row md:overflow-hidden">
        <ModuleRail :modules="modules" :active-module="activeModule" :active-child="activeChild" @navigate="navigate" />

        <div class="flex min-w-0 flex-1 flex-col pb-14 md:min-h-0 md:pb-0">
            <TopBar :refreshable="activeModule === 'nodes'" />
            <div class="flex min-h-0 flex-1 flex-col md:overflow-y-auto">
                <RouterView />
            </div>
        </div>
    </div>
</template>
