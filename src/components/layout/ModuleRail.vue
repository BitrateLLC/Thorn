<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import type { ThemeName } from '../../composables/useTheme'
import type { AuthUserView } from '../../shared/api/models'
import type { ModuleMeta } from '../../shared/constants/modules'

const props = defineProps<{
    modules: readonly ModuleMeta[]
    activeModule: string
    activeChild: string
    theme: ThemeName
    user: AuthUserView | null
}>()

const emit = defineEmits<{
    (e: 'navigate', moduleId: string, childId?: string): void
    (e: 'toggleTheme'): void
    (e: 'goPortal'): void
    (e: 'logout'): void
}>()

// 整栏收起（64px 图标栏）
const collapsed = ref(false)
const expanded = computed(() => !collapsed.value)

// 每个根项各自记住展开状态，切到别的模块不会把上面的收起来
const openIds = ref<string[]>(
    (props.modules.find((m) => m.id === props.activeModule)?.children.length ?? 0) > 0 ? [props.activeModule] : [],
)

function isOpen(id: string) {
    return openIds.value.includes(id)
}

watch(
    () => props.activeModule,
    (id) => {
        if (!props.modules.find((m) => m.id === id)?.children.length) return
        if (!isOpen(id)) openIds.value = [...openIds.value, id]
    },
)

function hasChildren(m: ModuleMeta) {
    return m.children.length > 0
}

function activate(m: ModuleMeta) {
    if (!hasChildren(m)) {
        emit('navigate', m.id)
        return
    }

    if (isOpen(m.id)) {
        if (props.activeModule === m.id) {
            openIds.value = openIds.value.filter((id) => id !== m.id)
        } else {
            emit('navigate', m.id, m.children[0].id)
        }
        return
    }

    openIds.value = [...openIds.value, m.id]
    if (!expanded.value) collapsed.value = false
    if (props.activeModule !== m.id) emit('navigate', m.id, m.children[0].id)
}
</script>

<template>
    <nav
        class="fixed inset-x-0 bottom-0 z-40 flex h-14 items-stretch border-t border-base-content/10 bg-base-100/30 backdrop-blur-2xl transition-[width] duration-200 ease-out md:sticky md:top-0 md:h-screen md:flex-none md:flex-col md:border-t-0 md:border-r md:border-base-content/10 md:py-2.5"
        :class="expanded ? 'md:w-[176px]' : 'md:w-[64px]'"
        aria-label="模块导航">
        <!-- 品牌 -->
        <a
            href="/admin/nodes/machines"
            class="hidden md:flex"
            :class="expanded ? 'md:items-center md:gap-2 md:px-3.5' : 'md:flex-col md:items-center md:justify-center'"
            title="Thorn Admin"
            @click.prevent="emit('navigate', 'nodes', 'machines')">
            <svg viewBox="0 0 24 24" class="h-5 w-5 shrink-0" aria-hidden="true">
                <defs>
                    <linearGradient
                        id="thorn-mark"
                        x1="3.5"
                        y1="2.5"
                        x2="20.5"
                        y2="21.5"
                        gradientUnits="userSpaceOnUse">
                        <stop stop-color="#ffd79a" />
                        <stop offset="1" stop-color="#df7c1e" />
                    </linearGradient>
                </defs>
                <path d="M12 1.6 22.4 12 12 22.4 1.6 12Z" fill="url(#thorn-mark)" />
                <path d="M12 6.2 17.8 12 12 17.8 6.2 12Z" fill="#0c0f14" fill-opacity="0.62" />
            </svg>
            <span
                class="leading-none font-semibold tracking-tight whitespace-nowrap"
                :class="expanded ? 'text-[14px]' : 'mt-1 text-[11.5px]'">
                Thorn
            </span>
            <span
                v-if="expanded"
                class="ml-auto rounded bg-primary/15 px-1.5 py-0.5 text-[9.5px] font-semibold tracking-wider text-primary uppercase">
                Admin
            </span>
        </a>
        <div class="mx-1.5 my-2 hidden h-px bg-base-300/60 md:block" />

        <!-- 模块：根项点击展开 / 收起 -->
        <div class="flex flex-1 items-stretch md:flex-none md:flex-col md:gap-0.5 md:px-1.5">
            <div v-for="m in modules" :key="m.id" class="flex flex-1 items-stretch md:block md:flex-none">
                <button
                    type="button"
                    class="relative flex h-full w-full flex-col items-center justify-center gap-1 transition-colors md:h-auto md:flex-none md:rounded-md md:py-1.5"
                    :class="[
                        expanded ? 'md:flex-row md:justify-start md:gap-2 md:px-2' : '',
                        activeModule === m.id
                            ? 'text-primary'
                            : 'text-base-content/60 hover:bg-base-content/[0.06] hover:text-base-content',
                    ]"
                    :title="m.hint"
                    :aria-expanded="hasChildren(m) ? isOpen(m.id) : undefined"
                    :aria-current="activeModule === m.id && !hasChildren(m) ? 'page' : undefined"
                    @click="activate(m)">
                    <span
                        v-if="activeModule === m.id"
                        class="absolute top-1.5 bottom-1.5 left-0 hidden w-[2px] rounded-full bg-primary md:block" />
                    <svg
                        viewBox="0 0 24 24"
                        class="h-[18px] w-[18px] shrink-0"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.5"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        aria-hidden="true">
                        <path v-for="(d, i) in m.icon" :key="i" :d="d" />
                    </svg>
                    <span
                        class="text-[11px] leading-none whitespace-nowrap"
                        :class="expanded ? 'md:text-[13.5px]' : 'md:text-[11.5px]'">
                        {{ m.label }}
                    </span>
                    <svg
                        v-if="hasChildren(m)"
                        viewBox="0 0 24 24"
                        class="absolute hidden transition-transform duration-200 md:block"
                        :class="[
                            expanded ? 'right-1.5 h-3 w-3' : 'top-1 right-1 h-2.5 w-2.5',
                            isOpen(m.id) ? 'rotate-180' : '',
                        ]"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="2.2"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        aria-hidden="true">
                        <path d="m6 9 6 6 6-6" />
                    </svg>
                </button>

                <!-- 子项 -->
                <div
                    v-if="expanded && hasChildren(m) && isOpen(m.id)"
                    class="mb-0.5 hidden flex-col gap-px pl-1 md:flex">
                    <button
                        v-for="child in m.children"
                        :key="child.id"
                        type="button"
                        class="flex items-center gap-2 rounded-md py-1 pr-2 pl-3 text-left transition-colors"
                        :class="
                            activeModule === m.id && activeChild === child.id
                                ? 'bg-base-content/[0.08] text-base-content'
                                : 'text-base-content/65 hover:bg-base-content/[0.05] hover:text-base-content'
                        "
                        @click="emit('navigate', m.id, child.id)">
                        <span
                            class="dot shrink-0"
                            :class="activeModule === m.id && activeChild === child.id ? 'bg-primary' : ''" />
                        <span class="truncate text-[12px] leading-tight">{{ child.label }}</span>
                    </button>
                </div>
            </div>
        </div>

        <div class="hidden flex-1 md:block" />

        <!-- 当前管理员与前台切换 -->
        <div v-if="user" class="hidden md:block md:px-1.5">
            <div class="mx-0.5 mb-1.5 h-px bg-base-300/60" />
            <div v-if="expanded" class="mb-1.5 rounded-md bg-base-content/[0.045] px-2 py-1.5">
                <div class="truncate text-[12px] font-medium text-base-content/90">{{ user.display_name }}</div>
                <div class="truncate text-[10.5px] text-base-content/55">{{ user.group_name }}</div>
            </div>
            <button
                v-if="user.can_access_portal"
                type="button"
                class="flex h-7 w-full items-center rounded-md px-2 text-base-content/65 transition-colors hover:bg-base-content/[0.06] hover:text-base-content"
                :class="expanded ? 'justify-start gap-2' : 'justify-center'"
                title="前往前台用户门户"
                @click="emit('goPortal')">
                <svg
                    viewBox="0 0 24 24"
                    class="h-3.5 w-3.5 shrink-0"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="1.6"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                    aria-hidden="true">
                    <path d="M14 4h6v6M10 14 20 4M18 13v6a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h6" />
                </svg>
                <span v-if="expanded" class="text-[11.5px] leading-none">前台门户</span>
            </button>
            <button
                type="button"
                class="flex h-7 w-full items-center rounded-md px-2 text-base-content/65 transition-colors hover:bg-error/10 hover:text-error"
                :class="expanded ? 'justify-start gap-2' : 'justify-center'"
                title="退出登录"
                @click="emit('logout')">
                <svg
                    viewBox="0 0 24 24"
                    class="h-3.5 w-3.5 shrink-0"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="1.6"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                    aria-hidden="true">
                    <path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4M16 17l5-5-5-5M21 12H9" />
                </svg>
                <span v-if="expanded" class="text-[11.5px] leading-none">退出登录</span>
            </button>
        </div>

        <!-- 底部：主题 + 收起 -->
        <div class="flex items-center pr-1 md:mt-1 md:flex-col md:gap-0.5 md:px-1.5 md:pr-0">
            <button
                type="button"
                class="flex h-10 w-11 flex-col items-center justify-center gap-1 rounded-md text-base-content/60 transition-colors hover:bg-base-content/[0.06] hover:text-base-content md:h-auto md:w-full md:py-1.5"
                :class="expanded ? 'md:flex-row md:justify-start md:gap-2 md:px-2' : 'md:flex-col'"
                :title="props.theme === 'thorn' ? '切换到浅色主题' : '切换到深色主题'"
                :aria-label="props.theme === 'thorn' ? '切换到浅色主题' : '切换到深色主题'"
                @click="emit('toggleTheme')">
                <svg
                    v-if="props.theme === 'thorn'"
                    viewBox="0 0 24 24"
                    class="h-[18px] w-[18px] shrink-0"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="1.5"
                    stroke-linecap="round"
                    aria-hidden="true">
                    <circle cx="12" cy="12" r="3.8" />
                    <path
                        d="M12 2.5v2M12 19.5v2M2.5 12h2M19.5 12h2M5.2 5.2l1.4 1.4M17.4 17.4l1.4 1.4M18.8 5.2l-1.4 1.4M6.6 17.4l-1.4 1.4" />
                </svg>
                <svg
                    v-else
                    viewBox="0 0 24 24"
                    class="h-[18px] w-[18px] shrink-0"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="1.5"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                    aria-hidden="true">
                    <path d="M21 12.8A8.5 8.5 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8Z" />
                </svg>
                <span class="text-[11.5px] leading-none whitespace-nowrap">主题</span>
            </button>

            <button
                type="button"
                class="hidden h-7 w-full items-center rounded-md px-2 text-base-content/70 transition-colors hover:bg-base-content/[0.06] hover:text-base-content md:flex"
                :class="expanded ? 'justify-start gap-2' : 'justify-center'"
                :title="collapsed ? '展开侧栏' : '收起侧栏'"
                :aria-label="collapsed ? '展开侧栏' : '收起侧栏'"
                @click="collapsed = !collapsed">
                <svg
                    viewBox="0 0 24 24"
                    class="h-3.5 w-3.5 shrink-0 transition-transform duration-200"
                    :class="collapsed ? 'rotate-180' : ''"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="1.7"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                    aria-hidden="true">
                    <path d="M14 6l-6 6 6 6" />
                    <path d="M20 5v14" />
                </svg>
                <span v-if="expanded" class="text-[11.5px] leading-none">收起</span>
            </button>
        </div>
    </nav>
</template>
