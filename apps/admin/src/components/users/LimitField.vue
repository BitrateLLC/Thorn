<script setup lang="ts">
import { computed, useId } from 'vue'
import type { LimitChoice } from '@thorn/shared/utils/limits'
import Select from '@thorn/ui/Select.vue'

/** 限速、设备数的设置：跟随套餐、不限，或单独填一个数 */
const props = defineProps<{
    label: string
    unit: string
    step: 'any' | '1'
    /** 批量设置时多一个「不修改」 */
    keepable?: boolean
}>()

const model = defineModel<LimitChoice>({ required: true })
const id = useId()

const options = computed(() => [
    ...(props.keepable ? [{ value: 'keep', label: '不修改' }] : []),
    { value: 'plan', label: '跟随套餐' },
    { value: 'none', label: '不限' },
    { value: 'own', label: '自定义' },
])
const mode = computed({
    get: () => model.value.mode,
    set: (mode) => (model.value = { ...model.value, mode }),
})
const value = computed({
    get: () => model.value.value,
    set: (value) => (model.value = { ...model.value, value }),
})
</script>

<template>
    <div class="min-w-0">
        <label class="field-label">{{ label }}</label>
        <div class="flex gap-2">
            <Select v-model="mode" :options="options" :class="mode === 'own' ? 'w-24 shrink-0' : 'w-full'" />
            <label v-if="mode === 'own'" class="input input-sm flex min-w-0 grow items-center gap-1.5" :for="id">
                <input
                    :id="id"
                    v-model.number="value"
                    type="number"
                    min="0"
                    :step="step"
                    :aria-label="label"
                    class="num w-full min-w-0" />
                <span class="shrink-0 text-base-content/50">{{ unit }}</span>
            </label>
        </div>
    </div>
</template>
