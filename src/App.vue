<script setup lang="ts">
import { computed } from 'vue'
import ModuleRail from './components/layout/ModuleRail.vue'
import ToastContainer from './components/layout/ToastContainer.vue'
import { useRoute } from './composables/useRoute'
import { useTheme } from './composables/useTheme'
import { useToast } from './composables/useToast'
import { MODULES } from './shared/constants/modules'
import DashboardView from './views/DashboardView.vue'
import GatewayView from './views/GatewayView.vue'
import IdcView from './views/IdcView.vue'

const { state, navigate } = useRoute()
const { theme, themes, setTheme } = useTheme()
const { toasts } = useToast()

const views = {
    nodes: DashboardView,
    gateway: GatewayView,
    idc: IdcView,
} as const

const currentView = computed(() => views[state.value.module as keyof typeof views] ?? DashboardView)

function toggleTheme() {
    const other = themes.find((t) => t !== theme.value) ?? 'thorn'
    setTheme(other)
}
</script>

<template>
    <div class="flex min-h-screen flex-col md:flex-row">
        <ModuleRail
            :modules="MODULES"
            :active-module="state.module"
            :active-child="state.child"
            :theme="theme"
            @navigate="navigate"
            @toggle-theme="toggleTheme" />

        <div class="flex min-w-0 flex-1 flex-col pb-14 md:pb-0">
            <component :is="currentView" />
        </div>
    </div>
    <ToastContainer :toasts="toasts" />
</template>
