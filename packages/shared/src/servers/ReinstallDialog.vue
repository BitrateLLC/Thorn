<script setup lang="ts">
import { ref, watch } from 'vue'
import { useI18n } from '@thorn/i18n'
import type { IdcAction, IdcInstanceView } from '@thorn/api/models'
import ModalShell from '@thorn/ui/ModalShell.vue'
import FormField from '@thorn/ui/FormField.vue'
import Select from '@thorn/ui/Select.vue'

/** 重装系统：选系统，密码和公钥都可以不填 */
const props = defineProps<{
    server: IdcInstanceView | null
    images: { id: number; name: string }[]
    sending: boolean
}>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'submit', action: IdcAction): void }>()

const { t } = useI18n()
const imageId = ref<number>()
const password = ref('')
const keys = ref('')

watch(
    () => props.server?.id,
    () => {
        const current = props.server?.image_id
        imageId.value = props.images.some((i) => i.id === current) ? (current ?? undefined) : props.images[0]?.id
        password.value = ''
        keys.value = ''
    },
)

function submit() {
    if (!imageId.value) return
    emit('submit', {
        kind: 'reinstall',
        image_id: imageId.value,
        password: password.value,
        ssh_keys: keys.value.split('\n').filter((k) => k.trim()),
    })
}
</script>

<template>
    <ModalShell
        :open="server !== null"
        :title="t('server.reinstallTitle', { name: server?.name ?? '' })"
        width="max-w-lg"
        body-class="p-5"
        @close="emit('close')">
        <form id="reinstall-form" class="flex flex-col gap-4" @submit.prevent="submit">
            <p class="rounded-lg bg-error/10 px-3.5 py-2.5 text-[13px] text-error">
                {{ t(server?.disks.length ? 'server.reinstallWarnDisks' : 'server.reinstallWarn') }}
            </p>
            <FormField size="md" :label="t('server.image')">
                <Select
                    v-model="imageId"
                    size="md"
                    class="w-full"
                    :placeholder="t('server.imageNone')"
                    :options="images.map((i) => ({ value: i.id, label: i.name }))" />
            </FormField>
            <FormField size="md" :label="t('server.password')" for="reinstall-password">
                <input
                    id="reinstall-password"
                    v-model="password"
                    type="text"
                    class="input num h-9 w-full text-[13.5px]"
                    autocomplete="off"
                    minlength="8"
                    maxlength="64"
                    :placeholder="t('server.passwordAuto')" />
            </FormField>
            <FormField size="md" :label="t('server.sshKeys')" for="reinstall-keys">
                <textarea
                    id="reinstall-keys"
                    v-model="keys"
                    class="textarea num w-full text-[12.5px]"
                    rows="3"
                    spellcheck="false"
                    :placeholder="t('server.sshKeysPh')" />
            </FormField>
        </form>
        <template #footer>
            <button type="button" class="btn btn-ghost btn-sm h-9 min-h-9" @click="emit('close')">
                {{ t('common.cancel') }}
            </button>
            <button
                type="submit"
                form="reinstall-form"
                class="btn btn-error btn-sm h-9 min-h-9"
                :disabled="sending || !imageId">
                <span v-if="sending" class="loading loading-spinner loading-xs" />
                {{ t('server.job.reinstall') }}
            </button>
        </template>
    </ModalShell>
</template>
