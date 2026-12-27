<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRoute } from 'vue-router'
import AuthShell from '../../components/auth/AuthShell.vue'
import { useI18n } from '../../i18n'
import { errorText } from '../../i18n/server'
import type { MailSubscriber } from '../../shared/api/models'
import { mailApi } from '../../shared/api/modules/mail'

/** 群发邮件里的退订链接。要点一下才退订：邮箱的安全扫描也会打开链接 */
const token = String(useRoute().params.token)
const { t } = useI18n()

const who = ref<MailSubscriber | null>(null)
const error = ref('')
const busy = ref(false)

onMounted(async () => {
    try {
        who.value = await mailApi.subscriber(token)
    } catch (err) {
        error.value = errorText(err)
    }
})

async function set(subscribed: boolean) {
    busy.value = true
    error.value = ''
    try {
        who.value = await mailApi.setSubscribed(token, subscribed)
    } catch (err) {
        error.value = errorText(err)
    } finally {
        busy.value = false
    }
}
</script>

<template>
    <AuthShell
        variant="portal"
        :title="t(who && !who.subscribed ? 'unsubscribe.done' : 'unsubscribe.title')"
        :subtitle="who?.email">
        <p v-if="error" class="mt-6 rounded-xl bg-error/[0.07] px-4 py-3 text-[13.5px] leading-relaxed text-error">
            {{ error }}
        </p>
        <div v-if="who" class="mt-6">
            <button
                type="button"
                class="btn h-11 min-h-11 w-full rounded-xl text-[15px]"
                :class="who.subscribed ? 'btn-primary' : 'btn-ghost border border-base-300'"
                :disabled="busy"
                @click="set(!who.subscribed)">
                <span v-if="busy" class="loading loading-spinner loading-sm" />
                {{ t(who.subscribed ? 'unsubscribe.submit' : 'unsubscribe.undo') }}
            </button>
        </div>
    </AuthShell>
</template>
