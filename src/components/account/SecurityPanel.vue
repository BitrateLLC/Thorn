<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRoute } from 'vue-router'
import { useAuth } from '../../composables/useAuth'
import { rememberReturn } from '../../composables/useSignin'
import { useToast } from '../../composables/useToast'
import { useI18n } from '../../i18n'
import { errorText } from '../../i18n/server'
import {
    type PublicProvider,
    type SecurityView,
    type TotpSetupView,
    signinApi,
} from '../../shared/api/modules/signin'
import { formatTimeAgo } from '../../shared/utils/format'
import { createPasskey, isCancelled, passkeysSupported } from '../../shared/webauthn'
import TelegramLogin from '../auth/TelegramLogin.vue'
import ModalShell from '../layout/ModalShell.vue'
import FormField from '../ui/FormField.vue'

/** 个人资料里的「登录与安全」：Passkey、两步验证、绑定的第三方账户。用户中心和后台共用。 */
const { user } = useAuth()
const { pushToast } = useToast()
const { t } = useI18n()
const route = useRoute()

const view = ref<SecurityView | null>(null)
const busy = ref(false)

async function load() {
    try {
        view.value = await signinApi.security()
    } catch (err) {
        pushToast('error', errorText(err))
    }
}
onMounted(load)

async function run(fn: () => Promise<unknown>, done?: string) {
    busy.value = true
    try {
        await fn()
        if (done) pushToast('success', done)
        await load()
        return true
    } catch (err) {
        if (!isCancelled(err)) pushToast('error', errorText(err))
        return false
    } finally {
        busy.value = false
    }
}

// ---- Passkey ----
const canAddPasskey = computed(() => Boolean(view.value?.passkey_enabled) && passkeysSupported())
const passkeyDialog = ref(false)
const passkeyName = ref('')

function openPasskey() {
    passkeyName.value = ''
    passkeyDialog.value = true
}

async function addPasskey() {
    const ok = await run(async () => {
        const opts = await signinApi.passkeyRegisterOptions()
        const att = await createPasskey(opts)
        await signinApi.addPasskey({ ...att, challenge_id: opts.challenge_id, name: passkeyName.value.trim() })
    }, t('security.passkeys.added'))
    if (ok) passkeyDialog.value = false
}

function removePasskey(id: number, name: string) {
    if (!window.confirm(t('security.passkeys.confirmRemove', { name }))) return
    void run(() => signinApi.removePasskey(id), t('security.passkeys.removed'))
}

// ---- 两步验证 ----
const setup = ref<TotpSetupView | null>(null)
const setupCode = ref('')
const recoveryCodes = ref<string[]>([])
/** 关闭或重新生成恢复码前，要先输入一个当前验证码 */
const confirmFor = ref<'disable' | 'regen' | null>(null)
const confirmCode = ref('')

async function startTotp() {
    setupCode.value = ''
    await run(async () => {
        setup.value = await signinApi.totpSetup()
    })
}

async function enableTotp() {
    if (!setup.value) return
    const id = setup.value.setup_id
    await run(async () => {
        const res = await signinApi.totpEnable(id, setupCode.value.trim())
        setup.value = null
        recoveryCodes.value = res.recovery_codes
    }, t('security.totp.enabled'))
}

function askCode(which: 'disable' | 'regen') {
    confirmCode.value = ''
    confirmFor.value = which
}

async function confirmTotp() {
    const code = confirmCode.value.trim()
    const which = confirmFor.value
    const ok = await run(async () => {
        if (which === 'disable') await signinApi.totpDisable(code)
        else recoveryCodes.value = (await signinApi.totpRecoveryCodes(code)).recovery_codes
    }, which === 'disable' ? t('security.totp.disabled') : undefined)
    if (ok) confirmFor.value = null
}

async function copyCodes() {
    try {
        await navigator.clipboard.writeText(recoveryCodes.value.join('\n'))
        pushToast('success', t('security.recovery.copy'))
    } catch {
        pushToast('warning', 'Copy failed')
    }
}

function downloadCodes() {
    const blob = new Blob([recoveryCodes.value.join('\n') + '\n'], { type: 'text/plain' })
    const a = document.createElement('a')
    a.href = URL.createObjectURL(blob)
    a.download = `${user.value?.username ?? 'thorn'}-recovery-codes.txt`
    a.click()
    URL.revokeObjectURL(a.href)
}

// ---- 第三方账户 ----
async function linkRedirect(p: PublicProvider) {
    await run(async () => {
        const start = await signinApi.linkStart(p.code)
        if (!start.url) return
        rememberReturn({
            kind: 'link',
            target: user.value?.session_scope === 'admin' ? 'admin' : 'portal',
            path: route.fullPath,
        })
        window.location.assign(start.url)
    })
}

async function linkWidget(p: PublicProvider, data: Record<string, unknown>) {
    await run(async () => {
        const start = await signinApi.linkStart(p.code)
        await signinApi.externalWidget(p.code, start.state, data)
    }, t('signin.linked', { name: p.name }))
}

function unlink(id: number, name: string) {
    if (!window.confirm(t('security.identities.confirmUnlink', { name }))) return
    void run(() => signinApi.unlink(id), t('security.identities.unlinked'))
}

const timeOrNever = (ts: number | null) =>
    ts ? t('security.passkeys.used', { time: formatTimeAgo(ts) }) : t('security.passkeys.never')
</script>

<template>
    <div class="flex flex-col divide-y divide-base-300/60">
        <!-- Passkey -->
        <div class="flex flex-col gap-3 py-4 first:pt-0">
            <div class="flex flex-wrap items-start gap-3">
                <div class="min-w-0 flex-1 basis-56">
                    <div class="text-[14.5px] font-medium">{{ t('security.passkeys') }}</div>
                    <p class="mt-0.5 text-[12.5px] text-base-content/60">
                        {{ view && !view.passkey_enabled ? t('security.passkeys.off') : t('security.passkeys.sub') }}
                    </p>
                </div>
                <button
                    v-if="canAddPasskey"
                    type="button"
                    class="btn btn-sm h-8 min-h-8 border-base-300 bg-base-100 font-normal shadow-none"
                    :disabled="busy"
                    @click="openPasskey">
                    {{ t('security.passkeys.add') }}
                </button>
            </div>
            <ul v-if="view?.passkeys.length" class="flex flex-col gap-1.5">
                <li
                    v-for="p in view.passkeys"
                    :key="p.id"
                    class="flex items-center gap-3 rounded-lg bg-base-content/[0.035] px-3 py-2 text-[13px]">
                    <span class="min-w-0 flex-1 truncate font-medium">{{ p.name }}</span>
                    <span class="shrink-0 text-[12px] text-base-content/50">{{ timeOrNever(p.last_used_at) }}</span>
                    <button
                        type="button"
                        class="shrink-0 text-[12.5px] text-error/80 hover:text-error hover:underline"
                        :disabled="busy"
                        @click="removePasskey(p.id, p.name)">
                        {{ t('security.passkeys.remove') }}
                    </button>
                </li>
            </ul>
        </div>

        <!-- 两步验证 -->
        <div class="flex flex-wrap items-start gap-3 py-4">
            <div class="min-w-0 flex-1 basis-56">
                <div class="text-[14.5px] font-medium">{{ t('security.totp') }}</div>
                <p class="mt-0.5 text-[12.5px]" :class="view?.totp_enabled ? 'text-success' : 'text-base-content/60'">
                    {{
                        view?.totp_enabled
                            ? t('security.totp.on', { n: view.recovery_codes_left })
                            : t('security.totp.off')
                    }}
                </p>
            </div>
            <template v-if="view?.totp_enabled">
                <button
                    type="button"
                    class="btn btn-sm h-8 min-h-8 border-base-300 bg-base-100 font-normal shadow-none"
                    :disabled="busy"
                    @click="askCode('regen')">
                    {{ t('security.totp.regen') }}
                </button>
                <button
                    type="button"
                    class="btn btn-sm h-8 min-h-8 border-base-300 bg-base-100 font-normal text-error shadow-none"
                    :disabled="busy"
                    @click="askCode('disable')">
                    {{ t('security.totp.disable') }}
                </button>
            </template>
            <button
                v-else-if="view"
                type="button"
                class="btn btn-primary btn-sm h-8 min-h-8"
                :disabled="busy"
                @click="startTotp">
                {{ t('security.totp.enable') }}
            </button>
        </div>

        <!-- 第三方账户 -->
        <div v-if="view && (view.identities.length || view.linkable.length)" class="flex flex-col gap-3 py-4 last:pb-0">
            <div>
                <div class="text-[14.5px] font-medium">{{ t('security.identities') }}</div>
                <p class="mt-0.5 text-[12.5px] text-base-content/60">{{ t('security.identities.sub') }}</p>
            </div>
            <ul v-if="view.identities.length" class="flex flex-col gap-1.5">
                <li
                    v-for="i in view.identities"
                    :key="i.id"
                    class="flex items-center gap-3 rounded-lg bg-base-content/[0.035] px-3 py-2 text-[13px]">
                    <span class="shrink-0 font-medium">
                        {{ i.provider_name || t('security.identities.removedProvider') }}
                    </span>
                    <span class="min-w-0 flex-1 truncate text-base-content/60">{{ i.email || i.display_name }}</span>
                    <button
                        type="button"
                        class="shrink-0 text-[12.5px] text-error/80 hover:text-error hover:underline"
                        :disabled="busy"
                        @click="unlink(i.id, i.provider_name || i.provider)">
                        {{ t('security.identities.unlink') }}
                    </button>
                </li>
            </ul>
            <div v-if="view.linkable.length" class="flex flex-wrap items-center gap-2">
                <template v-for="p in view.linkable" :key="p.code">
                    <button
                        v-if="p.flow === 'redirect'"
                        type="button"
                        class="btn btn-sm h-8 min-h-8 border-base-300 bg-base-100 font-normal shadow-none"
                        :disabled="busy"
                        @click="linkRedirect(p)">
                        {{ t('security.identities.link', { name: p.name }) }}
                    </button>
                    <TelegramLogin v-else-if="p.telegram_bot" :bot="p.telegram_bot" @auth="(d) => linkWidget(p, d)" />
                </template>
            </div>
        </div>

        <!-- 添加 Passkey -->
        <ModalShell
            :open="passkeyDialog"
            :title="t('security.passkeys.add')"
            width="max-w-sm"
            body-class="px-5 py-5"
            @close="passkeyDialog = false">
            <form id="passkey-form" novalidate @submit.prevent="addPasskey">
                <FormField size="md" :label="t('security.passkeys.name')" for="passkey-name">
                    <input
                        id="passkey-name"
                        v-model="passkeyName"
                        data-autofocus
                        type="text"
                        maxlength="64"
                        class="input auth-input w-full"
                        :placeholder="t('security.passkeys.namePh')" />
                </FormField>
            </form>
            <template #footer>
                <button type="button" class="btn btn-ghost btn-sm h-9 min-h-9" @click="passkeyDialog = false">
                    {{ t('common.cancel') }}
                </button>
                <button type="submit" form="passkey-form" class="btn btn-primary btn-sm h-9 min-h-9" :disabled="busy">
                    <span v-if="busy" class="loading loading-spinner loading-xs" />
                    {{ t('security.passkeys.add') }}
                </button>
            </template>
        </ModalShell>

        <!-- 开启两步验证：扫码并输入验证码 -->
        <ModalShell
            :open="setup !== null"
            :title="t('security.totp.enable')"
            width="max-w-sm"
            body-class="px-5 py-5"
            @close="setup = null">
            <form v-if="setup" id="totp-form" class="flex flex-col gap-4" novalidate @submit.prevent="enableTotp">
                <p class="text-[13px] leading-relaxed text-base-content/70">{{ t('security.totp.scan') }}</p>
                <!-- 二维码是服务端用 qrcode 库生成的 SVG，不含用户输入 -->
                <div class="mx-auto w-48 rounded-lg bg-white p-2" v-html="setup.qr_svg" />
                <code class="num block break-all rounded bg-base-content/[0.05] px-2 py-1.5 text-center text-[12.5px]">
                    {{ setup.secret }}
                </code>
                <FormField size="md" :label="t('security.totp.code')" for="totp-code">
                    <input
                        id="totp-code"
                        v-model="setupCode"
                        data-autofocus
                        type="text"
                        inputmode="numeric"
                        autocomplete="one-time-code"
                        maxlength="6"
                        class="input auth-input num w-full tracking-[0.2em]"
                        placeholder="123456" />
                </FormField>
            </form>
            <template #footer>
                <button type="button" class="btn btn-ghost btn-sm h-9 min-h-9" @click="setup = null">
                    {{ t('common.cancel') }}
                </button>
                <button
                    type="submit"
                    form="totp-form"
                    class="btn btn-primary btn-sm h-9 min-h-9"
                    :disabled="busy || !/^\d{6}$/.test(setupCode.trim())">
                    {{ t('security.totp.enable') }}
                </button>
            </template>
        </ModalShell>

        <!-- 关闭 / 重新生成恢复码前确认 -->
        <ModalShell
            :open="confirmFor !== null"
            :title="confirmFor === 'disable' ? t('security.totp.disable') : t('security.totp.regen')"
            width="max-w-sm"
            body-class="px-5 py-5"
            @close="confirmFor = null">
            <form id="totp-confirm-form" novalidate @submit.prevent="confirmTotp">
                <FormField size="md" :label="t('security.totp.confirmCode')" for="totp-confirm">
                    <input
                        id="totp-confirm"
                        v-model="confirmCode"
                        data-autofocus
                        type="text"
                        autocomplete="one-time-code"
                        maxlength="12"
                        class="input auth-input num w-full tracking-[0.15em]"
                        placeholder="123456" />
                </FormField>
            </form>
            <template #footer>
                <button type="button" class="btn btn-ghost btn-sm h-9 min-h-9" @click="confirmFor = null">
                    {{ t('common.cancel') }}
                </button>
                <button
                    type="submit"
                    form="totp-confirm-form"
                    class="btn btn-sm h-9 min-h-9"
                    :class="confirmFor === 'disable' ? 'btn-error' : 'btn-primary'"
                    :disabled="busy || !confirmCode.trim()">
                    {{ confirmFor === 'disable' ? t('security.totp.disable') : t('security.totp.regen') }}
                </button>
            </template>
        </ModalShell>

        <!-- 恢复码只显示这一次 -->
        <ModalShell
            :open="recoveryCodes.length > 0"
            :title="t('security.recovery.title')"
            :subtitle="t('security.recovery.sub')"
            width="max-w-sm"
            body-class="px-5 py-5"
            @close="recoveryCodes = []">
            <ul class="num grid grid-cols-2 gap-2 text-center text-[14px]">
                <li v-for="c in recoveryCodes" :key="c" class="rounded bg-base-content/[0.05] py-1.5">{{ c }}</li>
            </ul>
            <template #footer>
                <button type="button" class="btn btn-ghost btn-sm mr-auto h-9 min-h-9" @click="copyCodes">
                    {{ t('security.recovery.copy') }}
                </button>
                <button type="button" class="btn btn-ghost btn-sm h-9 min-h-9" @click="downloadCodes">
                    {{ t('security.recovery.download') }}
                </button>
                <button type="button" class="btn btn-primary btn-sm h-9 min-h-9" @click="recoveryCodes = []">
                    {{ t('security.recovery.saved') }}
                </button>
            </template>
        </ModalShell>
    </div>
</template>
