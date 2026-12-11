<script setup lang="ts">
/**
 * 表单字段外壳：标签 + 必填标记 + 右侧动作位 + 说明/错误文字。
 * 输入控件本身放在默认插槽里，保持各处 input 的写法不变。
 * size="md" 用于登录页、用户门户等面向普通用户的页面，字号更大。
 */
withDefaults(
    defineProps<{
        label: string
        for?: string
        hint?: string
        error?: string
        required?: boolean
        size?: 'sm' | 'md'
    }>(),
    { for: undefined, hint: undefined, error: undefined, required: false, size: 'sm' },
)
</script>

<template>
    <div class="min-w-0">
        <div class="mb-1.5 flex min-h-[18px] items-center justify-between gap-2">
            <label
                :for="$props.for"
                class="truncate font-medium"
                :class="size === 'md' ? 'text-[13px] text-base-content/80' : 'text-[11.5px] text-base-content/75'">
                {{ label }}
                <span v-if="required" class="ml-0.5 text-error/80">*</span>
            </label>
            <slot name="aside" />
        </div>
        <slot />
        <p v-if="error" class="mt-1 leading-snug text-error" :class="size === 'md' ? 'text-[12.5px]' : 'text-[11px]'">
            {{ error }}
        </p>
        <p
            v-else-if="hint"
            class="mt-1 leading-snug text-base-content/50"
            :class="size === 'md' ? 'text-[12.5px]' : 'text-[11px]'">
            {{ hint }}
        </p>
    </div>
</template>
