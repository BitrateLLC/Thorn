<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useToast } from '../../composables/useToast'
import type { TurnstileSettingsView } from '../../shared/api/models'
import { systemApi } from '../../shared/api/modules/system'
import TurnstileWidget from '../auth/TurnstileWidget.vue'
import Switch from '../ui/Switch.vue'

/**
 * Cloudflare Turnstile 人机验证。随页面顶部的「保存设置」一起保存（见 save）。
 * 开启或换 Key 时要先用新 Key 验证一次：填错的 Key 会让所有人都登录不了，包括管理员。
 */
defineProps<{ canUpdate: boolean }>()

const { pushToast } = useToast()

const saved = ref<TurnstileSettingsView | null>(null)
const enabled = ref(false)
const siteKey = ref('')
const secretKey = ref('')
const widget = ref<InstanceType<typeof TurnstileWidget> | null>(null)

function apply(view: TurnstileSettingsView) {
    saved.value = view
    enabled.value = view.enabled
    siteKey.value = view.site_key
    secretKey.value = ''
}

onMounted(async () => {
    try {
        apply(await systemApi.getTurnstile())
    } catch (err) {
        pushToast('error', `读取人机验证设置失败：${err instanceof Error ? err.message : String(err)}`)
    }
})

const changed = computed(
    () =>
        saved.value !== null &&
        (enabled.value !== saved.value.enabled ||
            siteKey.value.trim() !== saved.value.site_key ||
            secretKey.value.trim() !== ''),
)
const needsCheck = computed(() => enabled.value && changed.value && siteKey.value.trim() !== '')

async function save() {
    if (!changed.value) return
    const token = needsCheck.value ? ((await widget.value?.take()) ?? '') : ''
    apply(
        await systemApi.updateTurnstile({
            enabled: enabled.value,
            site_key: siteKey.value.trim(),
            secret_key: secretKey.value.trim(),
            token,
        }),
    )
}
defineExpose({ save })
</script>

<template>
    <div v-if="saved" class="panel divide-y divide-base-300/60">
        <div class="flex items-center justify-between gap-4 px-5 py-4">
            <div class="min-w-0 text-[13.5px] font-medium">Cloudflare 人机验证</div>
            <Switch v-model="enabled" label="Cloudflare 人机验证" :disabled="!canUpdate" />
        </div>
        <div v-if="enabled" class="grid grid-cols-1 gap-4 px-5 py-4 sm:grid-cols-2">
            <div>
                <label class="field-label !text-[13px] !normal-case" for="turnstile-site-key">Site Key</label>
                <input
                    id="turnstile-site-key"
                    v-model.lazy="siteKey"
                    type="text"
                    autocomplete="off"
                    spellcheck="false"
                    class="input input-sm num w-full"
                    placeholder="0x4AAAAAAA..."
                    :disabled="!canUpdate" />
            </div>
            <div>
                <label class="field-label !text-[13px] !normal-case" for="turnstile-secret-key">Secret Key</label>
                <input
                    id="turnstile-secret-key"
                    v-model="secretKey"
                    type="password"
                    autocomplete="new-password"
                    class="input input-sm num w-full"
                    :placeholder="saved.secret_set ? '已保存，留空不修改' : '0x4AAAAAAA...'"
                    :disabled="!canUpdate" />
            </div>
            <div v-if="needsCheck" class="sm:col-span-2">
                <div class="field-label !text-[13px] !normal-case">验证通过后再保存</div>
                <TurnstileWidget :key="siteKey" ref="widget" :site-key="siteKey.trim()" class="max-w-sm" />
            </div>
        </div>
    </div>
</template>
