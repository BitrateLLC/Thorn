<script setup lang="ts">
import { computed, ref } from 'vue'
import { useRouter } from 'vue-router'
import { useAuth } from '../../composables/useAuth'
import { usePanelStore } from '../../composables/usePanelStore'
import { useTheme } from '../../composables/useTheme'
import { useToast } from '../../composables/useToast'

const router = useRouter()
const store = usePanelStore()
const { pushToast } = useToast()
const { user, logout } = useAuth()
const { theme, setTheme } = useTheme()

// ---- 主题 ----
function toggleTheme() {
    setTheme(theme.value === 'thorn' ? 'thorn-light' : 'thorn')
}

// ---- 语言偏好（翻译资源待接入，先落偏好） ----
const lang = ref(localStorage.getItem('thorn-lang') ?? 'zh')

function setLang(next: 'zh' | 'en') {
    if (next === lang.value) return
    lang.value = next
    try {
        localStorage.setItem('thorn-lang', next)
    } catch {
        // ignore storage errors
    }
    pushToast(
        'info',
        next === 'zh' ? '界面语言：简体中文' : 'Interface language: English (translations pending)',
    )
}

// ---- 用户 ----
const displayName = computed(() => user.value?.display_name ?? '')
const avatarChar = computed(() => displayName.value.slice(0, 1).toUpperCase() || 'A')

async function handleLogout() {
    await logout()
    pushToast('info', '已退出登录')
    void router.replace('/admin/login')
}

function goPortal() {
    void router.push('/portal')
}
</script>

<template>
    <header class="sticky top-0 z-30 border-b border-base-300 bg-base-100">
        <div class="page-shell flex h-12 items-center justify-end gap-2">
            <div class="flex items-center gap-2">
            <!-- 自动刷新 -->
            <label class="flex cursor-pointer select-none items-center gap-2">
                <input
                    type="checkbox"
                    class="peer sr-only"
                    :checked="store.autoRefresh.value"
                    @change="store.autoRefresh.value = ($event.target as HTMLInputElement).checked" />
                <span
                    class="relative h-[18px] w-8 rounded-full bg-base-content/20 shadow-inner transition-colors duration-200 peer-checked:bg-primary peer-focus-visible:ring-2 peer-focus-visible:ring-primary/60 peer-focus-visible:ring-offset-2 peer-focus-visible:ring-offset-base-200">
                    <span
                        class="absolute top-[2px] left-[2px] h-[14px] w-[14px] rounded-full bg-base-content/80 shadow-sm transition-all duration-200 peer-checked:translate-x-[14px] peer-checked:bg-white" />
                </span>
                <span class="micro">Auto 3s</span>
            </label>

            <button
                class="flex h-8 items-center gap-1.5 rounded-md px-2 text-[12px] text-base-content/70 transition-colors hover:bg-base-200 hover:text-base-content disabled:opacity-40"
                :disabled="store.refreshing.value"
                title="立即刷新数据"
                aria-label="立即刷新数据"
                @click="store.refreshAll()">
                <svg
                    viewBox="0 0 24 24"
                    class="h-4 w-4"
                    :class="{ 'animate-spin': store.refreshing.value }"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="1.7"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                    aria-hidden="true">
                    <path d="M21 12a9 9 0 1 1-3.2-6.9" />
                    <path d="M21 3v6h-6" />
                </svg>
                刷新
            </button>

            <span class="mx-1 h-5 w-px bg-base-300" />

            <!-- 语言切换 -->
            <div class="dropdown dropdown-end">
                <div tabindex="0" role="button" class="flex h-8 items-center gap-1.5 rounded-md px-2 text-[12px] text-base-content/70 transition-colors hover:bg-base-200 hover:text-base-content">
                    <svg viewBox="0 0 24 24" class="h-4 w-4" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" aria-hidden="true">
                        <circle cx="12" cy="12" r="8.5" />
                        <path d="M3.5 12h17M12 3.5c2.3 2.2 3.6 5.2 3.6 8.5s-1.3 6.3-3.6 8.5c-2.3-2.2-3.6-5.2-3.6-8.5s1.3-6.3 3.6-8.5Z" />
                    </svg>
                    {{ lang === 'zh' ? '中文' : 'EN' }}
                </div>
                <ul tabindex="0" class="dropdown-content menu z-50 mt-1 w-36 rounded-lg border border-base-300 bg-base-100 p-1 text-[12.5px] shadow-lg">
                    <li>
                        <button :class="lang === 'zh' ? 'text-primary font-medium' : ''" @click="setLang('zh')">简体中文</button>
                    </li>
                    <li>
                        <button :class="lang === 'en' ? 'text-primary font-medium' : ''" @click="setLang('en')">English</button>
                    </li>
                </ul>
            </div>

            <!-- 主题切换 -->
            <button
                class="flex h-8 w-8 items-center justify-center rounded-md text-base-content/70 transition-colors hover:bg-base-200 hover:text-base-content"
                :title="theme === 'thorn' ? '切换到浅色主题' : '切换到深色主题'"
                :aria-label="theme === 'thorn' ? '切换到浅色主题' : '切换到深色主题'"
                @click="toggleTheme">
                <svg v-if="theme === 'thorn'" viewBox="0 0 24 24" class="h-4 w-4" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" aria-hidden="true">
                    <circle cx="12" cy="12" r="3.8" />
                    <path d="M12 2.5v2M12 19.5v2M2.5 12h2M19.5 12h2M5.2 5.2l1.4 1.4M17.4 17.4l1.4 1.4M18.8 5.2l-1.4 1.4M6.6 17.4l-1.4 1.4" />
                </svg>
                <svg v-else viewBox="0 0 24 24" class="h-4 w-4" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                    <path d="M21 12.8A8.5 8.5 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8Z" />
                </svg>
            </button>

            <!-- 用户头像 -->
            <div v-if="user" class="dropdown dropdown-end">
                <div tabindex="0" role="button" class="mt-0.5 flex items-center" :title="displayName">
                    <span class="flex h-7 w-7 items-center justify-center rounded-full bg-primary text-[12px] font-semibold text-primary-content">
                        {{ avatarChar }}
                    </span>
                </div>
                <ul tabindex="0" class="dropdown-content menu z-50 mt-2 w-40 rounded-lg border border-base-300 bg-base-100 p-1 text-[12.5px] shadow-lg">
                    <li class="pointer-events-none px-2 py-1">
                        <div class="flex flex-col">
                            <span class="font-medium text-base-content">{{ displayName }}</span>
                            <span class="text-[11px] text-base-content/55">{{ user.group_name }}</span>
                        </div>
                    </li>
                    <li v-if="user.can_access_portal"><button @click="goPortal">前台门户</button></li>
                    <li><button class="text-error hover:bg-error/10" @click="handleLogout">退出登录</button></li>
                </ul>
            </div>
            </div>
        </div>
    </header>
</template>
