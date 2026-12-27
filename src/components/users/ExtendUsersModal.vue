<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useToast } from '../../composables/useToast'
import type { UserView } from '../../shared/api/models'
import { subscriptionApi } from '../../shared/api/modules/subscriptions'
import ModalShell from '../layout/ModalShell.vue'

const props = defineProps<{
    open: boolean
    /** 有到期时间的用户；永久有效和未订阅的不在里面 */
    users: UserView[]
}>()

const emit = defineEmits<{
    (e: 'close'): void
    (e: 'extended'): void
}>()

const { pushToast } = useToast()

const PRESETS = [7, 30, 90, 365]
const days = ref<number | ''>(30)
const saving = ref(false)
const valid = computed(() => Number.isInteger(days.value) && Number(days.value) >= 1 && Number(days.value) <= 3650)

watch(
    () => props.open,
    (open) => {
        if (open) days.value = 30
    },
)

async function submit() {
    if (!valid.value || saving.value) return
    saving.value = true
    try {
        const { extended } = await subscriptionApi.extendSubscriptions(
            props.users.map((u) => u.id),
            Number(days.value),
        )
        pushToast('success', `已为 ${extended} 个用户延长 ${days.value} 天`)
        emit('extended')
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        saving.value = false
    }
}
</script>

<template>
    <ModalShell :open="open" :title="`延长 ${users.length} 个用户的有效期`" width="max-w-sm" @close="emit('close')">
        <form id="extend-users" @submit.prevent="submit">
            <label class="field-label" for="extend-days">延长天数</label>
            <input
                id="extend-days"
                v-model.number="days"
                type="number"
                min="1"
                max="3650"
                data-autofocus
                class="input input-sm num h-9 w-full" />
            <div class="mt-2.5 grid grid-cols-4 gap-1.5">
                <button
                    v-for="n in PRESETS"
                    :key="n"
                    type="button"
                    class="rounded-md border py-1.5 text-[13px] transition-colors"
                    :class="
                        days === n
                            ? 'border-primary/50 bg-primary/10 text-primary'
                            : 'border-base-300 text-base-content/70 hover:bg-base-200'
                    "
                    @click="days = n">
                    {{ n }} 天
                </button>
            </div>
        </form>

        <template #footer>
            <button class="btn btn-ghost btn-sm h-8 min-h-8 px-3 text-[12px] font-normal" @click="emit('close')">
                取消
            </button>
            <button
                type="submit"
                form="extend-users"
                class="btn btn-primary btn-sm h-8 min-h-8 px-3.5 text-[12px]"
                :disabled="!valid || saving">
                <span v-if="saving" class="loading loading-spinner loading-xs" />
                延长
            </button>
        </template>
    </ModalShell>
</template>
