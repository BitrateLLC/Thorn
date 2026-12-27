<script setup lang="ts">
import { computed, ref } from 'vue'
import { useRouter } from 'vue-router'
import { useAuth } from '../../composables/useAuth'
import { usePanelStore } from '../../composables/usePanelStore'
import { useTheme } from '../../composables/useTheme'
import { useToast } from '../../composables/useToast'
import SecurityPanel from '../account/SecurityPanel.vue'
import LocaleMenu from '../common/LocaleMenu.vue'
import ModalShell from './ModalShell.vue'
import Switch from '../ui/Switch.vue'
import Tooltip from '../ui/Tooltip.vue'
import {
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuPortal,
    DropdownMenuRoot,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from 'reka-ui'
import { errorText } from '../../i18n/server'
import { useI18n } from '../../i18n'

const { t } = useI18n()
const router = useRouter()
const store = usePanelStore()
const { pushToast } = useToast()
const { user, logout } = useAuth()
const { theme, setTheme } = useTheme()

// ---- 主题 ----
function toggleTheme() {
    setTheme(theme.value === 'thorn' ? 'thorn-light' : 'thorn')
}

// ---- 用户 ----
const displayName = computed(() => user.value?.display_name ?? '')
const avatarChar = computed(() => displayName.value.slice(0, 1).toUpperCase() || 'A')

async function handleLogout() {
    try {
        await logout()
    } catch (err) {
        pushToast('error', errorText(err))
        return
    }
    pushToast('info', t('topbar.loggedOut'))
    void router.replace('/admin/login')
}

const securityOpen = ref(false)

function goPortal() {
    void router.push('/portal')
}
</script>

<template>
    <header class="sticky top-0 z-30 border-b border-base-300 bg-base-100">
        <div class="page-shell flex h-12 items-center justify-end gap-2">
            <div class="flex items-center gap-2">
                <!-- 自动刷新 -->
                <div class="flex items-center gap-2" :title="t('topbar.autoTitle')">
                    <Switch v-model="store.autoRefresh.value" size="sm" :label="t('topbar.autoTitle')" />
                    <span class="micro">5s</span>
                </div>

                <Tooltip :content="t('topbar.refreshTitle')">
                    <button
                        class="flex h-8 items-center gap-1.5 rounded-md px-2 text-[12px] text-base-content/70 transition-colors hover:bg-base-200 hover:text-base-content disabled:opacity-40"
                        :disabled="store.refreshing.value"
                        :aria-label="t('topbar.refreshTitle')"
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
                        {{ t('topbar.refresh') }}
                    </button>
                </Tooltip>

                <span class="mx-1 h-5 w-px bg-base-300" />

                <LocaleMenu />

                <!-- 主题切换 -->
                <Tooltip :content="theme === 'thorn' ? t('topbar.themeToLight') : t('topbar.themeToDark')">
                    <button
                        class="flex h-8 w-8 items-center justify-center rounded-md text-base-content/70 transition-colors hover:bg-base-200 hover:text-base-content"
                        :aria-label="theme === 'thorn' ? t('topbar.themeToLight') : t('topbar.themeToDark')"
                        @click="toggleTheme">
                        <svg
                            v-if="theme === 'thorn'"
                            viewBox="0 0 24 24"
                            class="h-4 w-4"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="1.6"
                            stroke-linecap="round"
                            aria-hidden="true">
                            <circle cx="12" cy="12" r="3.8" />
                            <path
                                d="M12 2.5v2M12 19.5v2M2.5 12h2M19.5 12h2M5.2 5.2l1.4 1.4M17.4 17.4l1.4 1.4M18.8 5.2l-1.4 1.4M6.6 17.4l-1.4 1.4" />
                        </svg>
                        <svg
                            v-else
                            viewBox="0 0 24 24"
                            class="h-4 w-4"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="1.6"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                            aria-hidden="true">
                            <path d="M21 12.8A8.5 8.5 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8Z" />
                        </svg>
                    </button>
                </Tooltip>

                <!-- 用户头像 -->
                <DropdownMenuRoot v-if="user">
                    <DropdownMenuTrigger as-child>
                        <button type="button" class="mt-0.5 flex items-center" :title="displayName">
                            <span
                                class="flex h-7 w-7 items-center justify-center rounded-full bg-primary text-[12px] font-semibold text-primary-content">
                                {{ avatarChar }}
                            </span>
                        </button>
                    </DropdownMenuTrigger>
                    <DropdownMenuPortal>
                        <DropdownMenuContent
                            align="end"
                            :side-offset="6"
                            class="z-50 w-44 rounded-lg border border-base-300 bg-base-100 p-1 text-[12.5px] shadow-lg">
                            <div class="px-2 py-1.5">
                                <div class="flex flex-col">
                                    <span class="font-medium text-base-content">{{ displayName }}</span>
                                    <span class="text-[11px] text-base-content/55">{{ user.group_name }}</span>
                                </div>
                            </div>
                            <DropdownMenuSeparator class="my-1 h-px bg-base-300" />
                            <DropdownMenuItem class="ui-menu-item" @select="securityOpen = true">
                                {{ t('security.title') }}
                            </DropdownMenuItem>
                            <DropdownMenuItem v-if="user.can_access_portal" class="ui-menu-item" @select="goPortal">
                                {{ t('topbar.portal') }}
                            </DropdownMenuItem>
                            <DropdownMenuItem class="ui-menu-item text-error" @select="handleLogout">
                                {{ t('topbar.logout') }}
                            </DropdownMenuItem>
                        </DropdownMenuContent>
                    </DropdownMenuPortal>
                </DropdownMenuRoot>
            </div>
        </div>
        <ModalShell
            :open="securityOpen"
            :title="t('security.title')"
            width="max-w-xl"
            body-class=""
            @close="securityOpen = false">
            <SecurityPanel v-if="securityOpen" />
        </ModalShell>
    </header>
</template>
