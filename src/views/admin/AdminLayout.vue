<script setup lang="ts">
import { computed } from 'vue'
import { RouterView, useRoute, useRouter } from 'vue-router'
import ModuleRail from '../../components/layout/ModuleRail.vue'
import { useAuth } from '../../composables/useAuth'
import { useTheme } from '../../composables/useTheme'
import { useToast } from '../../composables/useToast'
import { findModule, MODULES } from '../../shared/constants/modules'

const route = useRoute()
const router = useRouter()
const { user, hasPermission, logout } = useAuth()
const { theme, themes, setTheme } = useTheme()
const { pushToast } = useToast()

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

function toggleTheme() {
    const other = themes.find((t) => t !== theme.value) ?? 'thorn'
    setTheme(other)
}

function goPortal() {
    void router.push('/portal')
}

async function handleLogout() {
    await logout()
    pushToast('info', '已退出登录')
    void router.replace('/admin/login')
}
</script>

<template>
    <div class="flex min-h-screen flex-col md:flex-row">
        <ModuleRail
            :modules="visibleModules"
            :active-module="activeModule"
            :active-child="activeChild"
            :theme="theme"
            :user="user"
            @navigate="navigate"
            @toggle-theme="toggleTheme"
            @go-portal="goPortal"
            @logout="handleLogout" />

        <div class="flex min-w-0 flex-1 flex-col pb-14 md:pb-0">
            <RouterView />
        </div>
    </div>
</template>
