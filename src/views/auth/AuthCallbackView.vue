<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { RouterLink, useRouter } from 'vue-router'
import AuthShell from '../../components/auth/AuthShell.vue'
import SecondFactorForm from '../../components/auth/SecondFactorForm.vue'
import { type SigninReturn, takeReturn, useSignin } from '../../composables/useSignin'
import { useToast } from '../../composables/useToast'
import { useI18n } from '../../i18n'
import { errorText, serverText } from '../../i18n/server'
import { firstAllowedAdminPath } from '../../router'
import { signinApi } from '../../shared/api/modules/signin'

/**
 * 第三方登录的落地页。服务端回调完成后跳到这里，地址的 # 后面是一次性的 handoff
 * （或错误信息）；用它换回会话，再去登录前想去的页面。
 */
const router = useRouter()
const { pushToast } = useToast()
const { t } = useI18n()

const ret: SigninReturn = takeReturn() ?? { kind: 'login', target: 'portal' }
const error = ref('')
const signin = useSignin(ret.target, (user) => {
    if (ret.target === 'admin') {
        pushToast('success', t('auth.admin.done', { group: serverText(user.group_name) }))
        void router.replace(ret.path ?? firstAllowedAdminPath(user))
    } else {
        pushToast('success', t('auth.welcome', { name: user.display_name }))
        void router.replace(ret.path ?? '/portal')
    }
})

onMounted(async () => {
    const params = new URLSearchParams(window.location.hash.slice(1))
    // handoff 只能用一次，别留在地址栏和历史记录里
    window.history.replaceState(window.history.state, '', window.location.pathname)
    const failed = params.get('error')
    const handoff = params.get('handoff')
    if (failed || !handoff) {
        error.value = serverText(failed ?? t('signin.callback.failed'))
        return
    }
    try {
        const reply = await signinApi.handoff(handoff)
        if ('linked' in reply) {
            pushToast('success', t('signin.linked', { name: reply.linked }))
            void router.replace(ret.path ?? '/portal')
            return
        }
        signin.handle(reply)
    } catch (err) {
        error.value = errorText(err)
    }
})

const loginPath = ret.kind === 'link' ? (ret.path ?? '/portal') : ret.target === 'admin' ? '/admin/login' : '/login'
</script>

<template>
    <AuthShell
        :variant="ret.target === 'admin' ? 'admin' : 'portal'"
        :title="
            t(signin.ticket.value ? 'signin.mfa.title' : error ? 'signin.callback.failed' : 'signin.callback.title')
        ">
        <SecondFactorForm v-if="signin.ticket.value" :signin="signin" />
        <div v-else-if="error" class="mt-6 flex flex-col gap-4">
            <p class="rounded-xl bg-error/[0.07] px-4 py-3 text-[13.5px] leading-relaxed text-error">{{ error }}</p>
            <RouterLink :to="loginPath" class="btn btn-primary h-11 min-h-11 w-full rounded-xl text-[15px]">
                {{ t('signin.callback.back') }}
            </RouterLink>
        </div>
        <div v-else class="mt-8 flex items-center justify-center gap-2 text-[14px] text-base-content/60">
            <span class="loading loading-spinner loading-sm" />
            {{ t('signin.callback.working') }}
        </div>
    </AuthShell>
</template>
