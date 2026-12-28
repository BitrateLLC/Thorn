<script setup lang="ts">
import Switch from './Switch.vue'

/** 带说明文字的开关行：整行可点，适合表单里的布尔选项。 */
withDefaults(
    defineProps<{
        label: string
        hint?: string
        disabled?: boolean
    }>(),
    { hint: undefined, disabled: false },
)

const model = defineModel<boolean>({ default: false })
</script>

<template>
    <label
        class="flex items-center justify-between gap-3 rounded-md border border-base-300 bg-base-100 px-3 py-2 transition-colors"
        :class="disabled ? 'cursor-not-allowed opacity-60' : 'cursor-pointer hover:border-base-content/25'">
        <span class="min-w-0">
            <span class="block text-[12px] text-base-content/85">{{ label }}</span>
            <span v-if="hint" class="mt-0.5 block text-[11px] leading-snug text-base-content/50">{{ hint }}</span>
        </span>
        <Switch v-model="model" :disabled="disabled" :label="label" />
    </label>
</template>
