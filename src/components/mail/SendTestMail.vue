<script setup lang="ts">
import { ref } from 'vue'
import { useAuth } from '../../composables/useAuth'
import { useToast } from '../../composables/useToast'
import type { MailContent } from '../../shared/api/models'
import { mailApi } from '../../shared/api/modules/mail'

/** 把正在编辑的内容发一封给自己看看，变量用示例内容代入 */
const props = defineProps<{ content: MailContent; code?: string }>()

const { user, hasPermission } = useAuth()
const { pushToast } = useToast()
const to = ref(user.value?.email ?? '')
const sending = ref(false)

async function send() {
    const address = to.value.trim()
    if (!address) {
        pushToast('warning', '请填写测试收件地址')
        return
    }
    sending.value = true
    try {
        await mailApi.sendTest(address, props.content, props.code)
        pushToast('success', `测试邮件已发送到 ${address}`)
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        sending.value = false
    }
}
</script>

<template>
    <form v-if="hasPermission('mail:update')" class="mr-auto flex min-w-0 items-center gap-2" @submit.prevent="send">
        <input
            v-model="to"
            type="email"
            class="input input-sm num w-28 min-w-0 sm:w-52"
            placeholder="测试收件地址"
            aria-label="测试收件地址" />
        <button type="submit" class="btn btn-ghost btn-sm h-8 min-h-8 px-2.5" :disabled="sending">
            <span v-if="sending" class="loading loading-spinner loading-xs" />
            发送测试
        </button>
    </form>
</template>
