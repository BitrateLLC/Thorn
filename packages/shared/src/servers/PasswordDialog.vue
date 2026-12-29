<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from '@thorn/i18n'
import type { IdcAction, IdcInstanceView } from '@thorn/api/models'
import ModalShell from '@thorn/ui/ModalShell.vue'
import FormField from '@thorn/ui/FormField.vue'

const props = defineProps<{ server: IdcInstanceView | null; sending: boolean }>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'submit', action: IdcAction): void }>()

const { t } = useI18n()
const password = ref('')
const WINDOWS_PASSWORD = '(?=.*[a-z])(?=.*[A-Z])(?=.*[0-9])[!-~]+'
const hint = computed(() => t(props.server?.windows ? 'server.passwordHintWindows' : 'server.passwordHint'))
watch(
    () => props.server?.id,
    () => (password.value = ''),
)
</script>

<template>
    <ModalShell
        :open="server !== null"
        :title="t('server.passwordTitle', { name: server?.name ?? '' })"
        width="max-w-md"
        body-class="p-5"
        @close="emit('close')">
        <form id="server-password-form" @submit.prevent="emit('submit', { kind: 'set_password', password })">
            <FormField size="md" :label="t('server.passwordNew')" for="server-password">
                <input
                    id="server-password"
                    v-model="password"
                    type="text"
                    class="input num h-9 w-full text-[13.5px]"
                    autocomplete="off"
                    minlength="8"
                    maxlength="64"
                    :pattern="server?.windows ? WINDOWS_PASSWORD : '[!-~]+'"
                    :title="hint"
                    :placeholder="hint"
                    data-autofocus
                    required />
            </FormField>
        </form>
        <template #footer>
            <button type="button" class="btn btn-ghost btn-sm h-9 min-h-9" @click="emit('close')">
                {{ t('common.cancel') }}
            </button>
            <button
                type="submit"
                form="server-password-form"
                class="btn btn-primary btn-sm h-9 min-h-9"
                :disabled="sending">
                <span v-if="sending" class="loading loading-spinner loading-xs" />
                {{ t('common.save') }}
            </button>
        </template>
    </ModalShell>
</template>
