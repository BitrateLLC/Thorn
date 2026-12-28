<script setup lang="ts">
import ModalShell from '@thorn/ui/ModalShell.vue'

/** 带取消、保存按钮的表单弹窗 */
withDefaults(defineProps<{ open: boolean; title: string; busy: boolean; width?: string; action?: string }>(), {
    width: 'max-w-xl',
    action: '保存',
})
const emit = defineEmits<{ (e: 'close'): void; (e: 'submit'): void }>()
</script>

<template>
    <ModalShell :open="open" :title="title" :width="width" body-class="p-5" @close="emit('close')">
        <form id="idc-form" class="flex flex-col gap-5" @submit.prevent="emit('submit')">
            <slot />
        </form>
        <template #footer>
            <div v-if="$slots.aside" class="mr-auto"><slot name="aside" /></div>
            <button type="button" class="btn btn-ghost btn-sm h-8 min-h-8" @click="emit('close')">取消</button>
            <button type="submit" form="idc-form" class="btn btn-primary btn-sm h-8 min-h-8" :disabled="busy">
                <span v-if="busy" class="loading loading-spinner loading-xs" />
                {{ action }}
            </button>
        </template>
    </ModalShell>
</template>
