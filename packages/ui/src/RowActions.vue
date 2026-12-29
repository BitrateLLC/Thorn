<script setup lang="ts">
/**
 * 表格行尾的「⋯」操作菜单。传入一组动作，没有权限的用 hidden 过滤掉；
 * 一个可见动作都没有时整个按钮不渲染。danger 的动作显示为红色并与上面隔开。
 */
import { computed } from 'vue'
import { useRouter } from 'vue-router'
import {
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuPortal,
    DropdownMenuRoot,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from 'reka-ui'

export interface RowAction {
    label: string
    /** 点击执行；与 to 二选一 */
    onSelect?: () => void
    /** 跳转的路由 */
    to?: string
    danger?: boolean
    disabled?: boolean
    /** 不满足权限等条件时隐藏 */
    hidden?: boolean
    title?: string
}

const props = withDefaults(defineProps<{ items: RowAction[]; label?: string }>(), { label: '更多操作' })

const router = useRouter()
const visible = computed(() => props.items.filter((a) => !a.hidden))
const normal = computed(() => visible.value.filter((a) => !a.danger))
const danger = computed(() => visible.value.filter((a) => a.danger))

function run(a: RowAction) {
    if (a.disabled) return
    if (a.to) void router.push(a.to)
    else a.onSelect?.()
}
</script>

<template>
    <DropdownMenuRoot v-if="visible.length" :modal="false">
        <DropdownMenuTrigger as-child>
            <button
                type="button"
                class="inline-flex h-7 w-7 items-center justify-center rounded-md text-base-content/70 transition-colors hover:bg-base-content/[0.07] hover:text-base-content data-[state=open]:bg-base-content/[0.07] data-[state=open]:text-base-content"
                :title="label"
                :aria-label="label"
                @click.stop
                @dblclick.stop>
                <svg viewBox="0 0 24 24" class="h-4 w-4" fill="currentColor" aria-hidden="true">
                    <circle cx="5.5" cy="12" r="1.6" />
                    <circle cx="12" cy="12" r="1.6" />
                    <circle cx="18.5" cy="12" r="1.6" />
                </svg>
            </button>
        </DropdownMenuTrigger>
        <DropdownMenuPortal>
            <DropdownMenuContent
                align="end"
                :side-offset="4"
                :collision-padding="8"
                class="z-50 max-h-(--reka-dropdown-menu-content-available-height) min-w-32 overflow-y-auto rounded-lg border border-base-300 bg-base-100 p-1 text-[13px] shadow-lg">
                <DropdownMenuItem
                    v-for="a in normal"
                    :key="a.label"
                    class="ui-menu-item data-[disabled]:cursor-default data-[disabled]:opacity-40"
                    :disabled="a.disabled"
                    :title="a.title"
                    @select="run(a)">
                    {{ a.label }}
                </DropdownMenuItem>
                <DropdownMenuSeparator v-if="normal.length && danger.length" class="my-1 h-px bg-base-300/70" />
                <DropdownMenuItem
                    v-for="a in danger"
                    :key="a.label"
                    class="ui-menu-item text-error data-[disabled]:cursor-default data-[disabled]:opacity-40 data-[highlighted]:!bg-error/10"
                    :disabled="a.disabled"
                    :title="a.title"
                    @select="run(a)">
                    {{ a.label }}
                </DropdownMenuItem>
            </DropdownMenuContent>
        </DropdownMenuPortal>
    </DropdownMenuRoot>
</template>
