<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from '@thorn/i18n'
import type { IdcInstanceView } from '@thorn/api/models'
import FormField from '@thorn/ui/FormField.vue'
import ModalShell from '@thorn/ui/ModalShell.vue'

/** 每个公网 IP 的反向解析 */
const props = defineProps<{
    server: IdcInstanceView | null
    save: (server: IdcInstanceView, addressId: number, name: string) => Promise<boolean>
}>()
const emit = defineEmits<{ (e: 'close'): void }>()

const { t } = useI18n()
const names = ref<Record<number, string>>({})
const saving = ref(false)

/** 共享的公网 IP 不能设置 */
const addresses = computed(() => (props.server?.addresses ?? []).filter((a) => !a.nat))
watch(
    () => props.server?.id,
    () => (names.value = Object.fromEntries(addresses.value.map((a) => [a.id, a.rdns ?? '']))),
)

async function submit() {
    const { server } = props
    if (!server || saving.value) return
    saving.value = true
    try {
        for (const a of addresses.value) {
            const name = (names.value[a.id] ?? '').trim()
            if (name !== (a.rdns ?? '') && !(await props.save(server, a.id, name))) return
        }
        emit('close')
    } finally {
        saving.value = false
    }
}
</script>

<template>
    <ModalShell
        :open="server !== null"
        :title="`${t('server.rdns')} · ${server?.name ?? ''}`"
        width="max-w-md"
        body-class="p-5"
        @close="emit('close')">
        <form id="rdns-form" class="flex flex-col gap-4" @submit.prevent="submit">
            <FormField v-for="a in addresses" :key="a.id" size="md" :label="a.address" :for="`rdns-${a.id}`">
                <input
                    :id="`rdns-${a.id}`"
                    v-model="names[a.id]"
                    class="input num h-9 w-full text-[13.5px]"
                    maxlength="253"
                    placeholder="mail.example.com" />
            </FormField>
        </form>
        <template #footer>
            <button type="button" class="btn btn-ghost btn-sm h-9 min-h-9" @click="emit('close')">
                {{ t('common.cancel') }}
            </button>
            <button type="submit" form="rdns-form" class="btn btn-primary btn-sm h-9 min-h-9" :disabled="saving">
                <span v-if="saving" class="loading loading-spinner loading-xs" />
                {{ t('common.save') }}
            </button>
        </template>
    </ModalShell>
</template>
