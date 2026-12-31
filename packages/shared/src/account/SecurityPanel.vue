<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRoute } from 'vue-router'
import { useAuth } from '../useAuth'
import { rememberReturn } from '../useSignin'
import { useConfirm } from '@thorn/ui/useConfirm'
import { useToast } from '@thorn/ui/useToast'
import { useI18n } from '@thorn/i18n'
import { errorText } from '@thorn/i18n/server'
import {
    type PublicProvider,
    type SecurityView,
    type TotpSetupView,
    signinApi,
} from '@thorn/api/signin'
import { loadTelegram, telegramAuth } from '../telegramLogin'
import { formatTimeAgo } from '../utils/format'
import { createPasskey, isCancelled, passkeysSupported } from '../webauthn'
import ProviderIcon from '../auth/ProviderIcon.vue'
import ModalShell from '@thorn/ui/ModalShell.vue'
import FormField from '@thorn/ui/FormField.vue'
import SecuritySection from './SecuritySection.vue'
import ProofField from './ProofField.vue'

/** 个人资料里的「登录与安全」：Passkey、两步验证、绑定的第三方账户。用户中心和后台共用。 */
const { user } = useAuth()
const { pushToast } = useToast()
const { confirm } = useConfirm()
const { t, locale } = useI18n()
const route = useRoute()

const view = ref<SecurityView | null>(null)
const busy = ref(false)

async function load() {
    try {
        view.value = await signinApi.security()
        if (view.value.linkable.some((p) => p.telegram_bot_id)) loadTelegram().catch(() => {})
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
        if (!isCancelled(err)) {
            pushToast('error', errorText(err))
            // 页面开久了，刚才不用确认的现在可能要确认
            await load()
        }
        return false
    } finally {
        busy.value = false
    }
}

// ---- 确认是本人 ----
const proofKind = computed(() => view.value?.proof ?? 'password')
const proof = ref('')
/** 等用户输入密码或验证码后再做的事 */
const awaitingProof = ref<((proof: string) => Promise<boolean>) | null>(null)

function withProof(action: (proof: string) => Promise<boolean>) {
    if (proofKind.value === 'none') {
        void action('')
        return
    }
    proof.value = ''
    awaitingProof.value = action
}

async function submitProof() {
    if (proof.value.trim() && (await awaitingProof.value?.(proof.value))) awaitingProof.value = null
}

// ---- Passkey ----
const canAddPasskey = computed(() => Boolean(view.value?.passkey_enabled) && passkeysSupported())
/** 本站没开启时没有添加按钮，说明一下原因 */
const passkeySub = computed(() => (view.value && !view.value.passkey_enabled ? t('security.passkeys.off') : ''))
const passkeyDialog = ref(false)
const passkeyName = ref('')

function openPasskey() {
    passkeyName.value = ''
    proof.value = ''
    passkeyDialog.value = true
}

async function addPasskey() {
    const ok = await run(async () => {
        const opts = await signinApi.passkeyRegisterOptions(proof.value)
        const att = await createPasskey(opts)
        await signinApi.addPasskey({ ...att, challenge_id: opts.challenge_id, name: passkeyName.value.trim() })
    }, t('security.passkeys.added'))
    if (ok) passkeyDialog.value = false
}

async function removePasskey(id: number, name: string) {
    const ok = await confirm({
        title: t('security.passkeys.confirmRemove', { name }),
        body: t('security.passkeys.removeNote'),
        action: t('security.passkeys.remove'),
        danger: true,
    })
    if (!ok) return
    void run(() => signinApi.removePasskey(id), t('security.passkeys.removed'))
}

// ---- 两步验证 ----
const setup = ref<TotpSetupView | null>(null)
const setupCode = ref('')
const recoveryCodes = ref<string[]>([])
const totpSub = computed(() =>
    view.value?.totp_enabled ? t('security.totp.left', { n: view.value.recovery_codes_left }) : '',
)
/** 关闭或重新生成恢复码前，要先输入一个当前验证码 */
const confirmFor = ref<'disable' | 'regen' | null>(null)
const confirmCode = ref('')

function startTotp(proof: string) {
    setupCode.value = ''
    return run(async () => {
        setup.value = await signinApi.totpSetup(proof)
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
function linkRedirect(p: PublicProvider, proof: string) {
    return run(async () => {
        const start = await signinApi.linkStart(p.code, proof)
        if (!start.url) return
        rememberReturn({
            kind: 'link',
            target: user.value?.session_scope === 'admin' ? 'admin' : 'portal',
            path: route.fullPath,
        })
        window.location.assign(start.url)
    })
}

async function linkTelegram(p: PublicProvider, botId: string, proof: string) {
    let data: Record<string, unknown> | null
    try {
        data = await telegramAuth(botId, locale.value)
    } catch (err) {
        pushToast('error', errorText(err))
        return false
    }
    if (!data) return false
    const signed = data
    return run(async () => {
        const start = await signinApi.linkStart(p.code, proof)
        await signinApi.externalWidget(p.code, start.state, signed)
    }, t('signin.linked', { name: p.name }))
}

function link(p: PublicProvider) {
    const botId = p.telegram_bot_id
    withProof((proof) => (botId ? linkTelegram(p, botId, proof) : linkRedirect(p, proof)))
}

async function unlink(id: number, name: string) {
    const ok = await confirm({
        title: t('security.identities.confirmUnlink', { name }),
        body: t('security.identities.unlinkNote'),
        action: t('security.identities.unlink'),
        danger: true,
    })
    if (!ok) return
    void run(() => signinApi.unlink(id), t('security.identities.unlinked'))
}

const timeOrNever = (ts: number | null) =>
    ts ? t('security.passkeys.used', { time: formatTimeAgo(ts) }) : t('security.passkeys.never')
</script>

<template>
    <div class="divide-y divide-base-300/60">
        <SecuritySection :title="t('security.passkeys')" :sub="passkeySub">
            <template #icon>
                <circle cx="8" cy="15" r="4.5" />
                <path d="m11.2 11.8 8.3-8.3M16 7l3 3" />
            </template>
            <template v-if="canAddPasskey" #actions>
                <button type="button" class="portal-btn-outline" :disabled="busy" @click="openPasskey">
                    {{ t('security.passkeys.add') }}
                </button>
            </template>
            <template v-if="view?.passkeys.length" #default>
                <li v-for="p in view.passkeys" :key="p.id" class="security-row">
                    <div class="security-row-text">
                        <span class="truncate">{{ p.name }}</span>
                        <small>{{ timeOrNever(p.last_used_at) }}</small>
                    </div>
                    <button type="button" class="security-remove" :disabled="busy" @click="removePasskey(p.id, p.name)">
                        {{ t('security.passkeys.remove') }}
                    </button>
                </li>
            </template>
        </SecuritySection>

        <SecuritySection
            :title="t('security.totp')"
            :badge="view?.totp_enabled ? t('security.totp.on') : ''"
            :sub="totpSub">
            <template #icon>
                <rect x="6.5" y="2.5" width="11" height="19" rx="2.5" />
                <path d="m9.5 12 1.8 1.8 3.4-3.6" />
            </template>
            <template v-if="view" #actions>
                <template v-if="view.totp_enabled">
                    <button type="button" class="portal-btn-outline" :disabled="busy" @click="askCode('regen')">
                        {{ t('security.totp.regen') }}
                    </button>
                    <button type="button" class="security-remove" :disabled="busy" @click="askCode('disable')">
                        {{ t('security.totp.disable') }}
                    </button>
                </template>
                <button v-else type="button" class="portal-btn-outline" :disabled="busy" @click="withProof(startTotp)">
                    {{ t('security.totp.enable') }}
                </button>
            </template>
        </SecuritySection>

        <!-- 已绑定的在前，还能绑定的接在后面 -->
        <SecuritySection
            v-if="view && (view.identities.length || view.linkable.length)"
            :title="t('security.identities')">
            <template #icon>
                <path d="M10 14a4.5 4.5 0 0 0 6.4 0l3-3A4.5 4.5 0 0 0 13 4.6l-1 1" />
                <path d="M14 10a4.5 4.5 0 0 0-6.4 0l-3 3a4.5 4.5 0 0 0 6.4 6.4l1-1" />
            </template>
            <li v-for="i in view.identities" :key="i.id" class="security-row">
                <ProviderIcon :kind="i.kind" class="text-base-content/70" />
                <div class="security-row-text">
                    <span class="truncate">{{ i.provider_name || t('security.identities.removedProvider') }}</span>
                    <small v-if="i.email || i.display_name">{{ i.email || i.display_name }}</small>
                </div>
                <button
                    type="button"
                    class="security-remove"
                    :disabled="busy"
                    @click="unlink(i.id, i.provider_name || i.provider)">
                    {{ t('security.identities.unlink') }}
                </button>
            </li>
            <li v-for="p in view.linkable" :key="p.code" class="security-row">
                <ProviderIcon :kind="p.kind" class="text-base-content/35" />
                <div class="security-row-text">
                    <span class="truncate">{{ p.name }}</span>
                </div>
                <button
                    v-if="p.flow === 'redirect' || p.telegram_bot_id"
                    type="button"
                    class="portal-btn-ghost"
                    :aria-label="`${t('security.identities.link')} ${p.name}`"
                    :disabled="busy"
                    @click="link(p)">
                    {{ t('security.identities.link') }}
                </button>
            </li>
        </SecuritySection>

        <!-- 添加 Passkey -->
        <ModalShell
            :open="passkeyDialog"
            :title="t('security.passkeys.add')"
            width="max-w-sm"
            body-class="px-5 py-5"
            @close="passkeyDialog = false">
            <form id="passkey-form" class="flex flex-col gap-4" novalidate @submit.prevent="addPasskey">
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
                <ProofField id="passkey-proof" v-model="proof" :kind="proofKind" />
            </form>
            <template #footer>
                <button type="button" class="btn btn-ghost btn-sm h-9 min-h-9" @click="passkeyDialog = false">
                    {{ t('common.cancel') }}
                </button>
                <button
                    type="submit"
                    form="passkey-form"
                    class="btn btn-primary btn-sm h-9 min-h-9"
                    :disabled="busy || (proofKind !== 'none' && !proof.trim())">
                    <span v-if="busy" class="loading loading-spinner loading-xs" />
                    {{ t('security.passkeys.add') }}
                </button>
            </template>
        </ModalShell>

        <!-- 开启两步验证、绑定第三方账户前确认是本人 -->
        <ModalShell
            :open="awaitingProof !== null"
            :title="t('security.proof.title')"
            width="max-w-sm"
            body-class="px-5 py-5"
            @close="awaitingProof = null">
            <form id="proof-form" novalidate @submit.prevent="submitProof">
                <ProofField id="proof" v-model="proof" :kind="proofKind" autofocus />
            </form>
            <template #footer>
                <button type="button" class="btn btn-ghost btn-sm h-9 min-h-9" @click="awaitingProof = null">
                    {{ t('common.cancel') }}
                </button>
                <button
                    type="submit"
                    form="proof-form"
                    class="btn btn-primary btn-sm h-9 min-h-9"
                    :disabled="busy || !proof.trim()">
                    <span v-if="busy" class="loading loading-spinner loading-xs" />
                    {{ t('security.proof.continue') }}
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
                <div class="mx-auto w-fit overflow-hidden rounded-lg bg-white [&>svg]:block" v-html="setup.qr_svg" />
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
