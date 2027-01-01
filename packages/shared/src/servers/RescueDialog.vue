<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from '@thorn/i18n'
import type { IdcAction, IdcInstanceView } from '@thorn/api/models'
import FormField from '@thorn/ui/FormField.vue'
import ModalShell from '@thorn/ui/ModalShell.vue'
import Select from '@thorn/ui/Select.vue'

/** 进入救援模式前选从哪张光盘启动 */
const props = defineProps<{ server: IdcInstanceView | null; sending: boolean }>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'submit', action: IdcAction): void }>()

const { t } = useI18n()
const RESCUE = 'rescue'
const iso = ref(RESCUE)
const discs = computed(() => [
    ...(props.server?.can.includes('rescue') ? [{ value: RESCUE, label: t('server.disc.rescue') }] : []),
    ...(props.server?.isos ?? []).map((i) => ({ value: i.id, label: i.name })),
])
watch(
    () => props.server?.id,
    () => (iso.value = discs.value[0]?.value ?? RESCUE),
)
const submit = () => emit('submit', { kind: 'start_rescue', iso: iso.value === RESCUE ? undefined : iso.value })
</script>

<template>
    <ModalShell
        :open="server !== null"
        :title="t('server.confirmRescue', { name: server?.name ?? '' })"
        width="max-w-md"
        body-class="p-5"
        @close="emit('close')">
        <form id="server-rescue-form" @submit.prevent="submit">
            <FormField size="md" :label="t('server.disc')" :hint="t('server.confirmRescueBody')">
                <Select v-model="iso" size="md" class="w-full" :options="discs" />
            </FormField>
        </form>
        <template #footer>
            <button type="button" class="btn btn-ghost btn-sm h-9 min-h-9" @click="emit('close')">
                {{ t('common.cancel') }}
            </button>
            <button
                type="submit"
                form="server-rescue-form"
                class="btn btn-primary btn-sm h-9 min-h-9"
                :disabled="sending">
                <span v-if="sending" class="loading loading-spinner loading-xs" />
                {{ t('server.job.start_rescue') }}
            </button>
        </template>
    </ModalShell>
</template>
