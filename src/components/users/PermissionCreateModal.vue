<script setup lang="ts">
import { ref, watch } from 'vue'
import type { CreatePermissionReq } from '../../shared/api/models'
import ModalShell from '../layout/ModalShell.vue'

const props = defineProps<{
    open: boolean
    saving: boolean
}>()

const emit = defineEmits<{
    (e: 'close'): void
    (e: 'create', payload: CreatePermissionReq): void
}>()

const resource = ref('')
const action = ref('')
const name = ref('')
const category = ref('custom')
const description = ref('')
const error = ref('')

watch(
    () => props.open,
    (isOpen) => {
        if (!isOpen) return
        resource.value = ''
        action.value = ''
        name.value = ''
        category.value = 'custom'
        description.value = ''
        error.value = ''
    },
)

function submit() {
    const r = resource.value.trim().toLowerCase()
    const a = action.value.trim().toLowerCase()
    if (!r || !a) {
        error.value = '请填写资源与操作（例如 gateway / read）'
        return
    }
    if (!name.value.trim()) {
        error.value = '请填写权限名称'
        return
    }
    emit('create', {
        code: `${r}:${a}`,
        name: name.value.trim(),
        resource: r,
        action: a,
        category: category.value.trim().toLowerCase() || 'custom',
        description: description.value.trim(),
    })
}
</script>

<template>
    <ModalShell
        :open="open"
        title="新增原子权限"
        subtitle="注册新的 PBAC 权限标识（格式 resource:action），供权限组授予或拒绝"
        width="max-w-md"
        @close="emit('close')">
        <div v-if="error" class="mb-3 flex items-start gap-2 rounded-lg bg-error/10 px-3 py-2 text-[11.5px] text-error">
            <span class="dot dot-error mt-1.5" />
            {{ error }}
        </div>

        <form id="perm-create-form" class="flex flex-col gap-3.5" @submit.prevent="submit">
            <div class="grid grid-cols-2 gap-3">
                <div>
                    <label class="field-label" for="p-res">资源 (Resource)</label>
                    <input
                        id="p-res"
                        v-model="resource"
                        type="text"
                        class="input input-sm num w-full"
                        placeholder="gateway"
                        required />
                </div>
                <div>
                    <label class="field-label" for="p-act">操作 (Action)</label>
                    <input
                        id="p-act"
                        v-model="action"
                        type="text"
                        class="input input-sm num w-full"
                        placeholder="write"
                        required />
                </div>
            </div>

            <div class="grid grid-cols-2 gap-3">
                <div>
                    <label class="field-label" for="p-name">显示名称</label>
                    <input
                        id="p-name"
                        v-model="name"
                        type="text"
                        class="input input-sm w-full"
                        placeholder="管理 AI 网关"
                        required />
                </div>
                <div>
                    <label class="field-label" for="p-cat">分类</label>
                    <input
                        id="p-cat"
                        v-model="category"
                        type="text"
                        class="input input-sm num w-full"
                        placeholder="custom" />
                </div>
            </div>

            <div>
                <label class="field-label" for="p-desc">描述</label>
                <input
                    id="p-desc"
                    v-model="description"
                    type="text"
                    class="input input-sm w-full"
                    placeholder="权限用途说明" />
            </div>
        </form>

        <template #footer>
            <button class="btn btn-ghost btn-sm h-8 min-h-8 px-3 text-[12px] font-normal" @click="emit('close')">
                取消
            </button>
            <button
                type="submit"
                form="perm-create-form"
                class="btn btn-primary btn-sm h-8 min-h-8 px-3.5 text-[12px]"
                :disabled="saving">
                <span v-if="saving" class="loading loading-spinner loading-xs" />
                创建权限
            </button>
        </template>
    </ModalShell>
</template>
