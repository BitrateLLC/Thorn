<script setup lang="ts">
import { ref, watch } from 'vue'
import { useI18n } from '@thorn/i18n'
import type { IdcAction, IdcInstanceView } from '@thorn/api/models'
import ModalShell from '@thorn/ui/ModalShell.vue'
import FormField from '@thorn/ui/FormField.vue'

const props = defineProps<{ server: IdcInstanceView | null; sending: boolean }>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'submit', action: IdcAction): void }>()

const { t } = useI18n()
const name = ref('')
watch(
    () => props.server?.id,
    () => (name.value = props.server?.name ?? ''),
)
</script>

<template>
    <ModalShell
        :open="server !== null"
        :title="t('portal.server.rename')"
        width="max-w-md"
        body-class="p-5"
        @close="emit('close')">
        <form id="rename-form" @submit.prevent="emit('submit', { kind: 'rename', name: name.trim() })">
            <FormField size="md" :label="t('portal.server.name')" for="rename-name">
                <input
                    id="rename-name"
                    v-model="name"
                    class="input h-9 w-full text-[13.5px]"
                    maxlength="60"
                    data-autofocus
                    required />
            </FormField>
        </form>
        <template #footer>
            <button type="button" class="btn btn-ghost btn-sm h-9 min-h-9" @click="emit('close')">
                {{ t('common.cancel') }}
            </button>
            <button type="submit" form="rename-form" class="btn btn-primary btn-sm h-9 min-h-9" :disabled="sending">
                {{ t('common.save') }}
            </button>
        </template>
    </ModalShell>
</template>
