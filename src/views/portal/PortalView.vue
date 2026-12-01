<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { RouterLink, useRouter } from 'vue-router'
import RegionFlag from '../../components/machines/RegionFlag.vue'
import { useAuth } from '../../composables/useAuth'
import { useTheme } from '../../composables/useTheme'
import { useToast } from '../../composables/useToast'
import { firstAllowedAdminPath } from '../../router'
import type { PortalSummaryView } from '../../shared/api/models'
import { authApi } from '../../shared/api/modules/auth'
import { formatTimeAgo } from '../../shared/utils/format'

const router = useRouter()
const { user, canAccessAdmin, hasAdminSession, logout, updateProfile } = useAuth()
const { theme, themes, setTheme } = useTheme()
const { pushToast } = useToast()

const adminEntryPath = computed(() =>
    hasAdminSession.value && user.value ? firstAllowedAdminPath(user.value) : '/admin/login',
)

const summary = ref<PortalSummaryView | null>(null)
const loading = ref(true)

const displayName = ref('')
const email = ref('')
const currentPassword = ref('')
const newPassword = ref('')
const savingProfile = ref(false)

async function loadSummary() {
    loading.value = true
    try {
        summary.value = await authApi.getPortalSummary()
        displayName.value = summary.value.user.display_name
        email.value = summary.value.user.email
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        loading.value = false
    }
}

function toggleTheme() {
    const other = themes.find((t) => t !== theme.value) ?? 'thorn'
    setTheme(other)
}

async function handleSaveProfile() {
    if (!displayName.value.trim()) {
        pushToast('warning', '显示名称不能为空')
        return
    }
    savingProfile.value = true
    try {
        await updateProfile({
            display_name: displayName.value.trim(),
            email: email.value.trim(),
            current_password: currentPassword.value || undefined,
            new_password: newPassword.value || undefined,
        })
        currentPassword.value = ''
        newPassword.value = ''
        pushToast('success', '个人资料已更新')
        await loadSummary()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        savingProfile.value = false
    }
}

async function handleLogout() {
    await logout()
    pushToast('info', '已退出登录')
    void router.replace('/login')
}

onMounted(() => {
    void loadSummary()
})
</script>

<template>
    <div class="flex min-h-screen flex-col">
        <!-- 前台顶部栏 -->
        <header class="sticky top-0 z-30 border-b border-base-content/10 bg-base-100/35 backdrop-blur-2xl">
            <div class="mx-auto flex h-13 max-w-6xl items-center gap-3 px-4 sm:px-6">
                <div class="flex items-center gap-2">
                    <svg viewBox="0 0 24 24" class="h-5 w-5 shrink-0" aria-hidden="true">
                        <defs>
                            <linearGradient
                                id="thorn-portal-nav"
                                x1="3.5"
                                y1="2.5"
                                x2="20.5"
                                y2="21.5"
                                gradientUnits="userSpaceOnUse">
                                <stop stop-color="#ffd79a" />
                                <stop offset="1" stop-color="#df7c1e" />
                            </linearGradient>
                        </defs>
                        <path d="M12 1.6 22.4 12 12 22.4 1.6 12Z" fill="url(#thorn-portal-nav)" />
                        <path d="M12 6.2 17.8 12 12 17.8 6.2 12Z" fill="#0c0f14" fill-opacity="0.62" />
                    </svg>
                    <span class="text-[14px] font-semibold tracking-tight">Thorn</span>
                    <span class="chip text-base-content/70">用户门户</span>
                </div>

                <div class="ml-auto flex items-center gap-2">
                    <RouterLink
                        v-if="canAccessAdmin"
                        :to="adminEntryPath"
                        class="btn btn-primary btn-xs h-7 min-h-7 px-2.5 text-[11.5px]">
                        进入管理后台
                    </RouterLink>
                    <button
                        type="button"
                        class="btn btn-ghost btn-xs h-7 min-h-7 px-2 text-[11.5px] font-normal text-base-content/70"
                        @click="toggleTheme">
                        {{ theme === 'thorn' ? '浅色' : '深色' }}
                    </button>
                    <button
                        type="button"
                        class="btn btn-ghost btn-xs h-7 min-h-7 px-2 text-[11.5px] font-normal text-base-content/70 hover:text-error"
                        @click="handleLogout">
                        退出
                    </button>
                </div>
            </div>
        </header>

        <main class="mx-auto flex w-full max-w-6xl flex-1 flex-col gap-5 px-4 py-6 sm:px-6">
            <!-- 欢迎与权限组概览 -->
            <section class="panel rise flex flex-col gap-4 px-5 py-5 sm:flex-row sm:items-center sm:justify-between">
                <div>
                    <div class="flex flex-wrap items-center gap-2">
                        <h1 class="text-[18px] font-semibold tracking-tight">
                            {{ user?.display_name ?? '-' }}
                        </h1>
                        <span class="chip" :class="user?.group_is_admin ? 'text-primary' : 'text-secondary'">
                            {{ user?.group_name ?? '-' }}
                        </span>
                    </div>
                    <p class="sub mt-1.5">
                        账户
                        <code class="num text-base-content/80">{{ user?.username }}</code>
                        <span v-if="user?.last_login_at">· 最近登录 {{ formatTimeAgo(user.last_login_at) }}</span>
                    </p>
                </div>
                <div class="grid grid-cols-3 gap-4 sm:text-right">
                    <div>
                        <div class="micro">在线节点机</div>
                        <div class="readout mt-1 text-[20px] font-semibold text-success">
                            {{ summary?.machines_online ?? 0 }}
                            <span class="text-[12px] text-base-content/50">/ {{ summary?.machines_total ?? 0 }}</span>
                        </div>
                    </div>
                    <div>
                        <div class="micro">运行服务</div>
                        <div class="readout mt-1 text-[20px] font-semibold text-primary">
                            {{ summary?.nodes_running ?? 0 }}
                        </div>
                    </div>
                    <div>
                        <div class="micro">生效权限</div>
                        <div class="readout mt-1 text-[20px] font-semibold">
                            {{ user?.effective_permissions.length ?? 0 }}
                        </div>
                    </div>
                </div>
            </section>

            <div class="grid grid-cols-1 gap-5 lg:grid-cols-3">
                <!-- 左侧：可用线路状态 -->
                <section class="panel flex flex-col gap-3 px-5 py-4 lg:col-span-2">
                    <div class="flex items-center justify-between gap-2">
                        <div>
                            <h2 class="text-[14px] font-semibold">节点服务状态</h2>
                            <p class="sub">实时展示当前在线区域与可用协议</p>
                        </div>
                        <button
                            type="button"
                            class="btn btn-ghost btn-xs h-7 min-h-7 px-2 text-[11px] font-normal text-base-content/70"
                            :disabled="loading"
                            @click="loadSummary">
                            刷新
                        </button>
                    </div>

                    <div v-if="loading && !summary" class="py-10 text-center text-[12px] text-base-content/55">
                        加载服务状态中...
                    </div>
                    <div
                        v-else-if="!summary || summary.services.length === 0"
                        class="py-10 text-center text-[12px] text-base-content/55">
                        暂无已接入节点服务
                    </div>
                    <div v-else class="grid grid-cols-1 gap-3 sm:grid-cols-2">
                        <div
                            v-for="svc in summary.services"
                            :key="svc.machine_id"
                            class="glass-card flex flex-col gap-2.5 p-4">
                            <div class="flex items-center gap-2">
                                <span class="dot shrink-0" :class="svc.online ? 'dot-live' : 'dot-error'" />
                                <span class="min-w-0 truncate text-[13px] font-semibold text-[color:var(--card-fg)]">
                                    {{ svc.name }}
                                </span>
                                <span class="ml-auto flex items-center gap-1.5">
                                    <RegionFlag :code="svc.region" />
                                    <span class="num text-[11px] text-[color:var(--card-fg-soft)]">
                                        {{ svc.running_nodes }} 节点
                                    </span>
                                </span>
                            </div>
                            <div class="flex flex-wrap gap-1">
                                <span
                                    v-for="proto in svc.protocols.slice(0, 6)"
                                    :key="proto"
                                    class="rounded bg-base-content/[0.08] px-1.5 py-0.5 font-mono text-[10px] uppercase text-[color:var(--card-fg-soft)]">
                                    {{ proto }}
                                </span>
                                <span
                                    v-if="svc.protocols.length === 0"
                                    class="text-[11px] text-[color:var(--card-fg-soft)]">
                                    待上报协议能力
                                </span>
                            </div>
                        </div>
                    </div>
                </section>

                <!-- 右侧：PBAC 生效权限 + 个人资料 -->
                <div class="flex flex-col gap-5">
                    <section class="panel px-5 py-4">
                        <h2 class="text-[14px] font-semibold">我的 PBAC 权限</h2>
                        <p class="sub mt-0.5">所属权限组：{{ user?.group_name }}（{{ user?.group_slug }}）</p>
                        <div class="mt-3 flex flex-wrap gap-1.5">
                            <span
                                v-for="code in user?.effective_permissions ?? []"
                                :key="code"
                                class="chip text-[10px]">
                                {{ code }}
                            </span>
                            <span v-if="(user?.effective_permissions.length ?? 0) === 0" class="sub">暂无生效权限</span>
                        </div>
                    </section>

                    <section class="panel px-5 py-4">
                        <h2 class="text-[14px] font-semibold">个人资料与密码</h2>
                        <form class="mt-3 flex flex-col gap-3" @submit.prevent="handleSaveProfile">
                            <div>
                                <label class="field-label" for="prof-name">显示名称</label>
                                <input
                                    id="prof-name"
                                    v-model="displayName"
                                    type="text"
                                    class="input input-sm w-full"
                                    required />
                            </div>
                            <div>
                                <label class="field-label" for="prof-email">邮箱</label>
                                <input id="prof-email" v-model="email" type="email" class="input input-sm num w-full" />
                            </div>
                            <div class="border-t border-base-300/60 pt-2.5">
                                <label class="field-label" for="prof-cur-pw">当前密码（修改密码时必填）</label>
                                <input
                                    id="prof-cur-pw"
                                    v-model="currentPassword"
                                    type="password"
                                    autocomplete="current-password"
                                    class="input input-sm w-full"
                                    placeholder="不改密码请留空" />
                            </div>
                            <div>
                                <label class="field-label" for="prof-new-pw">新密码</label>
                                <input
                                    id="prof-new-pw"
                                    v-model="newPassword"
                                    type="password"
                                    autocomplete="new-password"
                                    class="input input-sm w-full"
                                    placeholder="至少 6 位字符" />
                            </div>
                            <button
                                type="submit"
                                class="btn btn-primary btn-sm mt-1 h-8 min-h-8 w-full text-[12px]"
                                :disabled="savingProfile">
                                <span v-if="savingProfile" class="loading loading-spinner loading-xs" />
                                保存资料
                            </button>
                        </form>
                    </section>
                </div>
            </div>
        </main>
    </div>
</template>
