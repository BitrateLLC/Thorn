<script setup lang="ts">
/**
 * 表单字段外壳：标签 + 必填标记 + 右侧动作位 + 说明/错误文字。
 * 输入控件本身放在默认插槽里，保持各处 input 的写法不变。
 */
withDefaults(
    defineProps<{
        label: string
        for?: string
        hint?: string
        error?: string
        required?: boolean
    }>(),
    { for: undefined, hint: undefined, error: undefined, required: false },
)
</script>

<template>
    <div class="min-w-0">
        <div class="mb-1.5 flex min-h-[18px] items-center justify-between gap-2">
            <label :for="$props.for" class="truncate text-[11.5px] font-medium text-base-content/75">
                {{ label }}
                <span v-if="required" class="ml-0.5 text-error/80">*</span>
            </label>
            <slot name="aside" />
        </div>
        <slot />
        <p v-if="error" class="mt-1 text-[11px] leading-snug text-error">{{ error }}</p>
        <p v-else-if="hint" class="mt-1 text-[11px] leading-snug text-base-content/50">{{ hint }}</p>
    </div>
</template>
