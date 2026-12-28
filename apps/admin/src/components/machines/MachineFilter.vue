<script setup lang="ts">
/**
 * 机器筛选。一行放得下时平铺成标签；放不下（机器多或窗口窄）时收成一个可搜索的下拉，
 * 始终只占一行。父容器需为 flex，本组件占满剩余宽度。
 */
import { computed, onBeforeUnmount, onMounted, ref, useTemplateRef } from 'vue'
import {
    ListboxContent,
    ListboxFilter,
    ListboxItem,
    ListboxRoot,
    PopoverContent,
    PopoverPortal,
    PopoverRoot,
    PopoverTrigger,
} from 'reka-ui'
import type { MachineView } from '@thorn/api/models'
import RegionFlag from '@thorn/ui/RegionFlag.vue'

const props = defineProps<{
    machines: MachineView[]
    selectedId: string | null
}>()

const emit = defineEmits<{
    (e: 'select', machineId: string | null): void
}>()

/** 下拉里「全部机器」的值 */
const ALL = '*'

const box = useTemplateRef<HTMLElement>('box')
const tabs = useTemplateRef<HTMLElement>('tabs')
const compact = ref(false)
const open = ref(false)
const query = ref('')

// 标签在收起后仍隐藏渲染，用来量宽度，窗口变宽时才能还原
let observer: ResizeObserver | undefined
onMounted(() => {
    observer = new ResizeObserver(() => {
        if (!box.value || !tabs.value) return
        compact.value = tabs.value.offsetWidth > box.value.clientWidth
        if (!compact.value) open.value = false
    })
    if (box.value) observer.observe(box.value)
    if (tabs.value) observer.observe(tabs.value)
})
onBeforeUnmount(() => observer?.disconnect())

const selected = computed(() => props.machines.find((m) => m.machine_id === props.selectedId) ?? null)

const matches = computed(() => {
    const words = query.value.trim().toLowerCase().split(/\s+/).filter(Boolean)
    if (words.length === 0) return props.machines
    return props.machines.filter((m) => {
        const text = [m.name, m.remark, m.region, m.public_host, m.ipv4, m.ipv6].filter(Boolean).join(' ').toLowerCase()
        return words.every((w) => text.includes(w))
    })
})

function setOpen(value: boolean) {
    open.value = value
    if (value) query.value = ''
}

function pick(event: Event, machineId: string | null) {
    // 选中状态由父组件决定，不走列表自带的「再点一次取消」
    event.preventDefault()
    open.value = false
    emit('select', machineId)
}

const tabClass = (active: boolean) =>
    active
        ? 'glass-soft text-base-content'
        : 'border border-transparent text-base-content/60 hover:bg-base-content/[0.06] hover:text-base-content'
</script>

<template>
    <div ref="box" class="relative min-w-44 flex-1 overflow-hidden">
        <div
            ref="tabs"
            class="flex w-max items-center gap-1"
            :class="compact && 'invisible absolute top-0 left-0'"
            :inert="compact">
            <button
                type="button"
                class="flex items-center gap-2 rounded-md px-3 py-1.5 text-[13.5px] whitespace-nowrap transition-colors"
                :class="tabClass(selectedId === null)"
                @click="emit('select', null)">
                全部机器
                <span class="num text-[12.5px] text-base-content/60">{{ machines.length }}</span>
            </button>

            <button
                v-for="m in machines"
                :key="m.machine_id"
                type="button"
                class="flex items-center gap-2 rounded-md px-3 py-1.5 text-[13.5px] whitespace-nowrap transition-colors"
                :class="tabClass(selectedId === m.machine_id)"
                :title="m.remark || m.machine_id"
                @click="emit('select', m.machine_id)">
                <span class="dot" :class="m.online ? 'dot-live' : 'dot-error'" />
                {{ m.name }}
            </button>
        </div>

        <PopoverRoot v-if="compact" :open="open" @update:open="setOpen">
            <PopoverTrigger as-child>
                <button
                    type="button"
                    class="glass-soft flex h-9 w-64 max-w-full items-center gap-2 rounded-md px-3 text-left text-[13.5px] transition-colors hover:border-base-content/25 data-[state=open]:border-primary/60"
                    aria-label="选择机器">
                    <template v-if="selected">
                        <span class="dot" :class="selected.online ? 'dot-live' : 'dot-error'" />
                        <span class="min-w-0 flex-1 truncate">{{ selected.name }}</span>
                    </template>
                    <template v-else>
                        <span class="min-w-0 flex-1 truncate">全部机器</span>
                        <span class="num text-[12.5px] text-base-content/60">{{ machines.length }}</span>
                    </template>
                    <svg
                        viewBox="0 0 24 24"
                        class="h-3 w-3 shrink-0 text-base-content/45"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="2.2"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        aria-hidden="true">
                        <path d="m6 9 6 6 6-6" />
                    </svg>
                </button>
            </PopoverTrigger>
            <PopoverPortal>
                <PopoverContent
                    align="start"
                    :side-offset="4"
                    :collision-padding="12"
                    class="z-50 w-80 max-w-[calc(100vw-24px)] overflow-hidden rounded-lg border border-base-300 bg-base-100 text-[13.5px] shadow-lg">
                    <ListboxRoot :model-value="selectedId ?? ALL" highlight-on-hover>
                        <div class="flex items-center gap-2 border-b border-base-300 px-3">
                            <svg
                                viewBox="0 0 24 24"
                                class="h-4 w-4 shrink-0 text-base-content/45"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="1.8"
                                stroke-linecap="round"
                                aria-hidden="true">
                                <circle cx="11" cy="11" r="6.5" />
                                <path d="m16 16 4.5 4.5" />
                            </svg>
                            <ListboxFilter
                                v-model="query"
                                class="h-10 min-w-0 flex-1 bg-transparent outline-none placeholder:text-base-content/45"
                                placeholder="搜索机器"
                                aria-label="搜索机器" />
                        </div>
                        <ListboxContent class="max-h-80 overflow-y-auto p-1">
                            <ListboxItem
                                v-if="!query.trim()"
                                :value="ALL"
                                class="ui-menu-item data-[state=checked]:text-primary"
                                :data-count="machines.length"
                                @select="pick($event, null)">
                                <span class="flex-1">全部机器</span>
                                <span class="num text-[12.5px] text-base-content/60">{{ machines.length }}</span>
                            </ListboxItem>
                            <!-- ListboxItem 只在属性变化时重绘，data-* 让状态跟着刷新 -->
                            <ListboxItem
                                v-for="m in matches"
                                :key="m.machine_id"
                                :value="m.machine_id"
                                class="ui-menu-item data-[state=checked]:text-primary"
                                :title="m.remark || m.name"
                                :data-name="m.name"
                                :data-region="m.region"
                                :data-online="m.online"
                                :data-nodes="m.node_count"
                                @select="pick($event, m.machine_id)">
                                <span class="dot mx-1" :class="m.online ? 'dot-live' : 'dot-error'" />
                                <span class="min-w-0 flex-1 truncate">{{ m.name }}</span>
                                <RegionFlag v-if="m.region" :code="m.region" />
                                <span class="num shrink-0 text-[12.5px] text-base-content/60">
                                    {{ m.node_count }} 节点
                                </span>
                            </ListboxItem>
                            <div v-if="matches.length === 0" class="px-2 py-6 text-center text-base-content/60">
                                没有匹配的机器
                            </div>
                        </ListboxContent>
                    </ListboxRoot>
                </PopoverContent>
            </PopoverPortal>
        </PopoverRoot>
    </div>
</template>
