<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { siteName } from '../../composables/useSite'
import type { ModuleMeta } from '../../shared/constants/modules'
import { useI18n } from '../../i18n'

const { t } = useI18n()

const props = defineProps<{
    modules: readonly ModuleMeta[]
    activeModule: string
    activeChild: string
}>()

const emit = defineEmits<{
    (e: 'navigate', moduleId: string, childId?: string): void
}>()

// 整栏收起（64px 图标栏）
const collapsed = ref(false)

/** 构建时的 git tag；收起侧边栏时只显示 tag 本身（去掉 -3-gabc1234 / -dirty 后缀） */
const version = __APP_VERSION__
const shortVersion = version.match(/^v?\d+\.\d+\.\d+/)?.[0] ?? version.slice(0, 7)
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

    // 有子项的一级标题只负责展开/收起，不触发导航
    if (isOpen(m.id)) {
        openIds.value = openIds.value.filter((id) => id !== m.id)
    } else {
        openIds.value = [...openIds.value, m.id]
        if (!expanded.value) collapsed.value = false
    }
}
</script>

<template>
    <nav
        class="fixed inset-x-0 bottom-0 z-40 flex h-14 items-stretch border-t border-base-300 bg-base-100 transition-[width] duration-200 ease-out md:sticky md:top-0 md:h-full md:flex-none md:flex-col md:border-t-0 md:border-r md:border-base-300 md:pb-2.5 md:pt-0"
        :class="expanded ? 'md:w-[200px]' : 'md:w-[64px]'"
        :aria-label="t('nav.aria')">
        <!-- 品牌 -->
        <a
            href="/admin/dashboard"
            class="hidden md:flex md:h-12 md:shrink-0"
            :class="expanded ? 'md:items-center md:gap-2 md:px-3.5' : 'md:flex-col md:items-center md:justify-center'"
            :title="t('nav.brand')"
            @click.prevent="emit('navigate', 'dashboard')">
            <svg viewBox="0 0 24 24" class="h-9 w-9 shrink-0" aria-hidden="true">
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
                class="text-[21px] leading-none font-bold tracking-tight whitespace-nowrap"
                :class="expanded ? '' : 'mt-1 text-[12px]'">
                {{ siteName }}
            </span>
        </a>
        <div class="mx-1.5 mb-1 hidden h-px shrink-0 bg-base-300/60 md:block" />

        <!-- 模块：根项点击展开 / 收起 -->
        <div class="flex flex-1 items-stretch md:min-h-0 md:flex-1 md:flex-col md:gap-1 md:overflow-y-auto md:px-1.5">
            <div v-for="m in modules" :key="m.id" class="flex flex-1 items-stretch md:block md:flex-none">
                <button
                    type="button"
                    class="relative flex h-full w-full flex-col items-center justify-center gap-1 transition-colors md:h-auto md:flex-none md:rounded-md md:py-2"
                    :class="[
                        expanded ? 'md:flex-row md:justify-start md:gap-2.5 md:px-2' : '',
                        activeModule === m.id && !hasChildren(m)
                            ? 'text-primary'
                            : 'text-base-content/60 hover:bg-base-content/[0.06] hover:text-base-content',
                    ]"
                    :title="t(m.hint)"
                    :aria-expanded="hasChildren(m) ? isOpen(m.id) : undefined"
                    :aria-current="activeModule === m.id && !hasChildren(m) ? 'page' : undefined"
                    @click="activate(m)">
                    <span
                        v-if="activeModule === m.id && !hasChildren(m)"
                        class="absolute top-1.5 bottom-1.5 left-0 hidden w-[2px] rounded-full bg-primary md:block" />
                    <svg
                        viewBox="0 0 24 24"
                        class="h-5 w-5 shrink-0"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.5"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        aria-hidden="true">
                        <path v-for="(d, i) in m.icon" :key="i" :d="d" />
                    </svg>
                    <span
                        class="text-[11.5px] leading-none font-medium whitespace-nowrap"
                        :class="expanded ? 'md:text-[14px]' : 'md:text-[12px]'">
                        {{ t(m.label) }}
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
                <!-- 子项：左侧一条竖向引导线，每项带自己的图标 -->
                <div
                    v-if="expanded && hasChildren(m) && isOpen(m.id)"
                    class="mt-0.5 mb-1 ml-[18px] hidden flex-col gap-0.5 border-l border-base-content/15 pl-2 md:flex">
                    <button
                        v-for="child in m.children"
                        :key="child.id"
                        type="button"
                        class="flex items-center gap-2.5 rounded-md px-2.5 py-2 text-left transition-colors"
                        :class="
                            activeModule === m.id && activeChild === child.id
                                ? 'bg-primary/[0.08] font-medium text-primary'
                                : 'text-base-content/70 hover:bg-base-content/[0.06] hover:text-base-content'
                        "
                        :aria-current="activeModule === m.id && activeChild === child.id ? 'page' : undefined"
                        @click="emit('navigate', m.id, child.id)">
                        <svg
                            viewBox="0 0 24 24"
                            class="h-[17px] w-[17px] shrink-0"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="1.6"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                            aria-hidden="true">
                            <path v-for="(d, i) in child.icon" :key="i" :d="d" />
                        </svg>
                        <span class="truncate text-[13.5px] leading-tight">{{ t(child.label) }}</span>
                    </button>
                </div>
            </div>
        </div>

        <!-- 版本号 -->
        <div
            class="mx-1.5 mt-1.5 hidden shrink-0 items-center border-t border-base-300/60 pt-2 md:flex"
            :class="expanded ? 'gap-2 px-2' : 'justify-center'"
            :title="`Thorn ${version}`">
            <span class="dot dot-live shrink-0" :class="expanded ? '' : 'hidden'" />
            <span class="num truncate text-base-content/45" :class="expanded ? 'text-[12px]' : 'text-[10.5px]'">
                {{ expanded ? version : shortVersion }}
            </span>
        </div>

        <!-- 右缘收起 / 展开手柄 -->
        <button
            type="button"
            class="absolute top-1/2 right-0 z-50 hidden h-7 w-6 translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-md border border-base-300 bg-base-100 text-base-content/50 shadow-sm transition-colors hover:text-base-content md:flex"
            :title="collapsed ? t('nav.expand') : t('nav.collapse')"
            :aria-label="collapsed ? t('nav.expand') : t('nav.collapse')"
            @click="collapsed = !collapsed">
            <svg
                viewBox="0 0 24 24"
                class="h-3.5 w-3.5 transition-transform duration-200"
                :class="collapsed ? 'rotate-180' : ''"
                fill="none"
                stroke="currentColor"
                stroke-width="2"
                stroke-linecap="round"
                stroke-linejoin="round"
                aria-hidden="true">
                <path d="m14 6-6 6 6 6" />
            </svg>
        </button>
    </nav>
</template>
