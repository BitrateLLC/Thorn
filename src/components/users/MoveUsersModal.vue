<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useToast } from '../../composables/useToast'
import type { PermissionGroupView, UserView } from '../../shared/api/models'
import { iamApi } from '../../shared/api/modules/iam'
import ModalShell from '../layout/ModalShell.vue'
import Select from '../ui/Select.vue'

const props = defineProps<{
    open: boolean
    users: UserView[]
    groups: PermissionGroupView[]
}>()

const emit = defineEmits<{
    (e: 'close'): void
    (e: 'moved'): void
}>()

const { pushToast } = useToast()

const groupId = ref<number>()
const saving = ref(false)

/** 能转移过去的组：已启用，且不是所有人都已经在里面 */
const targets = computed(() =>
    props.groups.filter((g) => g.enabled && props.users.some((u) => u.group_id !== g.id)),
)
const options = computed(() =>
    targets.value.map((g) => ({ value: g.id, label: g.is_admin ? `${g.name}（管理员组）` : g.name })),
)
const target = computed(() => targets.value.find((g) => g.id === groupId.value))

watch(
    () => props.open,
    (open) => {
        if (open) groupId.value = undefined
    },
)

async function submit() {
    const group = target.value
    if (!group || saving.value) return
    saving.value = true
    try {
        const { moved } = await iamApi.moveUsers({ user_ids: props.users.map((u) => u.id), group_id: group.id })
        pushToast('success', `已将 ${moved} 个用户转移到 ${group.name}`)
        emit('moved')
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        saving.value = false
    }
}
</script>

<template>
    <ModalShell :open="open" :title="`转移 ${users.length} 个用户`" width="max-w-sm" @close="emit('close')">
        <label class="field-label">转移到</label>
        <Select v-model="groupId" size="md" class="w-full" :options="options" placeholder="选择权限组" />
        <p v-if="target?.is_admin" class="mt-2.5 text-[13px] text-warning">这些用户将可以进入管理后台</p>

        <template #footer>
            <button class="btn btn-ghost btn-sm h-8 min-h-8 px-3 text-[12px] font-normal" @click="emit('close')">
                取消
            </button>
            <button
                type="button"
                class="btn btn-primary btn-sm h-8 min-h-8 px-3.5 text-[12px]"
                :disabled="!target || saving"
                @click="submit">
                <span v-if="saving" class="loading loading-spinner loading-xs" />
                转移
            </button>
        </template>
    </ModalShell>
</template>
