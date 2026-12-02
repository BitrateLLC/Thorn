<script setup lang="ts">
import { computed } from 'vue'
import { RouterView, useRoute, useRouter } from 'vue-router'
import ModuleRail from '../../components/layout/ModuleRail.vue'
import TopBar from '../../components/layout/TopBar.vue'
import { useAuth } from '../../composables/useAuth'
import { findModule, MODULES } from '../../shared/constants/modules'

const route = useRoute()
const router = useRouter()
const { hasPermission } = useAuth()

const activeModule = computed(() => route.meta.module ?? 'nodes')
const activeChild = computed(() => route.meta.child ?? '')

const visibleModules = computed(() =>
    MODULES.map((m) => {
        if (m.children.length === 0) return m
        const allowedChildren = m.children.filter((c) => !c.permission || hasPermission(c.permission))
        return { ...m, children: allowedChildren }
    }).filter((m) => m.children.length > 0 || findModule(m.id)?.children.length === 0),
)

function navigate(moduleId: string, childId?: string) {
    const mod = visibleModules.value.find((m) => m.id === moduleId)
    if (!mod) return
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
        <ModuleRail
            :modules="visibleModules"
            :active-module="activeModule"
            :active-child="activeChild"
            @navigate="navigate" />

            <div class="flex min-w-0 flex-1 flex-col pb-14 md:min-h-0 md:pb-0">
                <TopBar />
                <div class="flex min-h-0 flex-1 flex-col md:overflow-y-auto">
                    <RouterView />
                </div>
            </div>
    </div>
</template>
