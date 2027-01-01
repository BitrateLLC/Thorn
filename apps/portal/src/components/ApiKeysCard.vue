<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useI18n } from '@thorn/i18n'
import { errorText } from '@thorn/i18n/server'
import type { IdcApiKeyView } from '@thorn/api/models'
import { myIdcApi } from '@thorn/api/idc'
import { type Proof, signinApi } from '@thorn/api/signin'
import ProofField from '@thorn/shared/account/ProofField.vue'
import { formatTimeAgo } from '@thorn/shared/utils/format'
import { useConfirm } from '@thorn/ui/useConfirm'
import { useToast } from '@thorn/ui/useToast'
import FormField from '@thorn/ui/FormField.vue'
import ModalShell from '@thorn/ui/ModalShell.vue'
import ToggleRow from '@thorn/ui/ToggleRow.vue'

/** 给程序用的密钥：查看云主机、开关机 */
const { t } = useI18n()
const { pushToast } = useToast()
const { confirm } = useConfirm()

const keys = ref<IdcApiKeyView[]>([])
const open = ref(false)
const name = ref('')
const readOnly = ref(false)
const saving = ref(false)
/** 密钥比登录活得久，新建前确认是本人 */
const proofKind = ref<Proof>('none')
const proof = ref('')
/** 刚建好的，只显示这一次 */
const created = ref('')
const example = (key: string) => `curl -H 'Authorization: Bearer ${key}' ${window.location.origin}/api/v1/open/servers`

async function run(work: () => Promise<unknown>) {
    if (saving.value) return
    saving.value = true
    try {
        await work()
    } catch (err) {
        pushToast('error', errorText(err))
    } finally {
        saving.value = false
    }
}
const load = async () => void (keys.value = await myIdcApi.keys())
onMounted(() => run(load))

async function loadProof() {
    try {
        proofKind.value = (await signinApi.security()).proof
    } catch {
        proofKind.value = 'password'
    }
}

function start() {
    name.value = ''
    proof.value = ''
    void loadProof()
    readOnly.value = false
    created.value = ''
    open.value = true
}

const create = () =>
    run(async () => {
        try {
            created.value = await myIdcApi.createKey(name.value.trim(), readOnly.value, proof.value)
        } catch (err) {
            // 弹窗开久了，刚才不用确认的现在可能要确认
            void loadProof()
            throw err
        }
        proof.value = ''
        await load()
    })

async function remove(key: IdcApiKeyView) {
    const ok = await confirm({
        title: t('portal.keys.revokeConfirm', { name: key.name }),
        body: t('portal.keys.revokeBody'),
        action: t('portal.keys.revoke'),
        cancel: t('common.cancel'),
        danger: true,
    })
    if (!ok) return
    await run(async () => {
        await myIdcApi.removeKey(key.id)
        await load()
    })
}

async function copy(text: string) {
    try {
        await navigator.clipboard.writeText(text)
        pushToast('success', t('portal.server.copied'))
    } catch {
        pushToast('error', t('portal.link.copyFailed'))
    }
}
</script>

<template>
    <section class="portal-card">
        <div class="portal-card-head">
            <h2 class="portal-card-title">{{ t('portal.keys') }}</h2>
            <button type="button" class="portal-btn-ghost -mr-3" @click="start">{{ t('portal.keys.new') }}</button>
        </div>
        <p class="px-6 pt-4 text-[13px] leading-relaxed text-base-content/55">{{ t('portal.keys.hint') }}</p>
        <p v-if="keys.length === 0" class="px-6 pt-3 pb-5 text-[14px] text-base-content/55">
            {{ t('portal.keys.none') }}
        </p>
        <ul v-else class="divide-y divide-base-300/50 px-6 py-1.5">
            <li v-for="k in keys" :key="k.id" class="flex items-center gap-3 py-3">
                <div class="min-w-0 flex-1">
                    <div class="flex items-center gap-2 text-[14.5px] font-medium">
                        <span class="truncate">{{ k.name }}</span>
                        <span
                            v-if="k.read_only"
                            class="shrink-0 rounded-full bg-base-content/[0.06] px-2 py-0.5 text-[12px] font-normal text-base-content/70">
                            {{ t('portal.keys.readOnly') }}
                        </span>
                    </div>
                    <div class="num truncate text-[12.5px] text-base-content/50">
                        {{ k.hint }}… ·
                        {{
                            k.last_used_at
                                ? t('portal.keys.used', { ago: formatTimeAgo(k.last_used_at) })
                                : t('portal.keys.unused')
                        }}
                    </div>
                </div>
                <button
                    type="button"
                    class="portal-btn-ghost !text-error hover:!bg-error/10"
                    :disabled="saving"
                    @click="remove(k)">
                    {{ t('portal.keys.revoke') }}
                </button>
            </li>
        </ul>

        <ModalShell
            :open="open"
            :title="t('portal.keys.new')"
            width="max-w-md"
            body-class="px-5 py-5"
            @close="open = false">
            <div v-if="created" class="flex flex-col gap-4">
                <p class="text-[13.5px] text-warning">{{ t('portal.keys.once') }}</p>
                <div v-for="text in [created, example(created)]" :key="text" class="flex flex-col gap-1.5">
                    <span v-if="text !== created" class="portal-label">{{ t('portal.keys.example') }}</span>
                    <div class="flex items-start gap-2 rounded-lg bg-base-200/70 px-3 py-2.5">
                        <code class="num min-w-0 flex-1 text-[12.5px] leading-relaxed break-all">{{ text }}</code>
                        <button type="button" class="act shrink-0 !text-[13px] !text-primary" @click="copy(text)">
                            {{ t('portal.server.copy') }}
                        </button>
                    </div>
                </div>
            </div>
            <form v-else id="portal-key-form" class="flex flex-col gap-4" @submit.prevent="create">
                <FormField size="md" :label="t('portal.keys.name')" for="key-name">
                    <input
                        id="key-name"
                        v-model="name"
                        data-autofocus
                        class="input auth-input w-full"
                        maxlength="60"
                        autocomplete="off"
                        :placeholder="t('portal.keys.namePh')"
                        required />
                </FormField>
                <ToggleRow
                    v-model="readOnly"
                    :label="t('portal.keys.readOnly')"
                    :hint="t('portal.keys.readOnlyHint')" />
                <ProofField id="key-proof" v-model="proof" :kind="proofKind" />
            </form>
            <template #footer>
                <button
                    v-if="created"
                    type="button"
                    class="portal-btn-primary !h-10 !shadow-none"
                    @click="open = false">
                    {{ t('portal.keys.done') }}
                </button>
                <template v-else>
                    <button type="button" class="portal-btn-ghost" @click="open = false">
                        {{ t('common.cancel') }}
                    </button>
                    <button
                        type="submit"
                        form="portal-key-form"
                        class="portal-btn-primary !h-10 !shadow-none"
                        :disabled="saving || (proofKind !== 'none' && !proof.trim())">
                        <span v-if="saving" class="loading loading-spinner loading-xs" />
                        {{ t('portal.keys.new') }}
                    </button>
                </template>
            </template>
        </ModalShell>
    </section>
</template>
