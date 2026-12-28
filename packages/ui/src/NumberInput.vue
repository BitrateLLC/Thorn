<script setup lang="ts">
/** 带单位的数字输入框；optional 时留空代表「不限」，值为 null */
withDefaults(
    defineProps<{
        id?: string
        unit?: string
        /** 放在前面的符号，例如 ¥ */
        prefix?: string
        min?: number
        max?: number
        step?: number | 'any'
        optional?: boolean
        placeholder?: string
    }>(),
    { id: undefined, unit: '', prefix: '', min: 0, max: undefined, step: 1, optional: false, placeholder: '不限' },
)
const model = defineModel<number | null>({ required: true })

function type(e: Event) {
    const { value } = e.target as HTMLInputElement
    model.value = value === '' ? null : Number(value)
}
</script>

<template>
    <label class="input input-sm flex w-full items-center gap-2">
        <span v-if="prefix" class="text-base-content/50">{{ prefix }}</span>
        <input
            :id="id"
            :value="model"
            type="number"
            :min="min"
            :max="max"
            :step="step"
            class="num min-w-0 grow"
            :placeholder="optional ? placeholder : ''"
            :required="!optional"
            @input="type" />
        <span v-if="unit" class="text-base-content/50">{{ unit }}</span>
    </label>
</template>
