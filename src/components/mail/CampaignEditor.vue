<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useAuth } from '../../composables/useAuth'
import { useConfirm } from '../../composables/useConfirm'
import type {
    MailAudience,
    MailAudienceOptions,
    MailCampaign,
    MailContent,
    MailTemplates,
    SaveMailCampaignReq,
} from '../../shared/api/models'
import ModalShell from '../layout/ModalShell.vue'
import FormField from '../ui/FormField.vue'
import Select from '../ui/Select.vue'
import AudiencePicker from './AudiencePicker.vue'
import MailContentEditor from './MailContentEditor.vue'
import SendTestMail from './SendTestMail.vue'

/** 写一封群发邮件；已经发出去的只能看 */
const props = defineProps<{
    open: boolean
    /** 正在编辑的草稿或要查看的邮件，新建时为 null */
    campaign: MailCampaign | null
    /** 新建时的初始内容（复制、套用模板） */
    start: Partial<SaveMailCampaignReq>
    templates: MailTemplates
    options: MailAudienceOptions
    busy: boolean
}>()
const emit = defineEmits<{ close: []; save: [req: SaveMailCampaignReq, send: boolean] }>()

const { hasPermission: can } = useAuth()
const { confirm } = useConfirm()

const readonly = computed(() => props.campaign !== null && props.campaign.status !== 'draft')
const content = ref<MailContent>({ subject: '', body: '', format: 'html' })
const audience = ref<MailAudience>({ scope: 'all', ids: [], verified_only: false })
const perMinute = ref(60)
const template = ref<number | undefined>()

watch(
    () => props.open,
    (open) => {
        if (!open) return
        const from = props.campaign ?? props.start
        content.value = { subject: from.subject ?? '', body: from.body ?? '', format: from.format ?? 'html' }
        audience.value = from.audience
            ? { ...from.audience, ids: [...from.audience.ids] }
            : { scope: 'all', ids: [], verified_only: false }
        perMinute.value = from.per_minute ?? 60
        template.value = undefined
    },
    { immediate: true },
)

const templateOptions = computed(() => props.templates.custom.map((x) => ({ value: x.id, label: x.name })))

async function applyTemplate(id: string | number | undefined) {
    const chosen = props.templates.custom.find((x) => x.id === id)
    if (!chosen) return
    const known = props.templates.custom.some((x) => x.subject === content.value.subject && x.body === content.value.body)
    if (!known && (content.value.subject.trim() || content.value.body.trim())) {
        const ok = await confirm({ title: `套用模板「${chosen.name}」？`, body: '已经写的内容会被替换。', action: '套用' })
        if (!ok) return
    }
    template.value = chosen.id
    content.value = { subject: chosen.subject, body: chosen.body, format: chosen.format }
}

const canSave = computed(() => can(props.campaign ? 'mail:update' : 'mail:create'))
const valid = computed(
    () =>
        content.value.subject.trim() !== '' &&
        content.value.body.trim() !== '' &&
        perMinute.value >= 1 &&
        perMinute.value <= 600 &&
        (!['plans', 'groups'].includes(audience.value.scope) || audience.value.ids.length > 0),
)

function save(send: boolean) {
    if (!valid.value) return
    emit('save', { ...content.value, audience: audience.value, per_minute: perMinute.value }, send)
}
</script>

<template>
    <ModalShell
        :open="open"
        :title="readonly ? '查看邮件' : campaign ? '编辑群发邮件' : '新建群发邮件'"
        width="max-w-3xl"
        @close="emit('close')">
        <MailContentEditor v-if="readonly" v-model="content" :variables="templates.variables" readonly />
        <div v-else class="flex flex-col gap-3.5">
            <AudiencePicker v-model="audience" :options="options" />
            <div class="flex flex-wrap gap-x-5 gap-y-3.5">
                <FormField v-if="templateOptions.length" label="模板">
                    <Select
                        :model-value="template"
                        :options="templateOptions"
                        placeholder="选择模板"
                        class="w-44"
                        @update:model-value="applyTemplate" />
                </FormField>
                <FormField label="每分钟发送" for="mail-pace">
                    <div class="flex items-center gap-2 text-[12.5px] text-base-content/60">
                        <input
                            id="mail-pace"
                            v-model.number="perMinute"
                            type="number"
                            min="1"
                            max="600"
                            class="input input-sm num w-24" />
                        封
                    </div>
                </FormField>
            </div>
            <MailContentEditor v-model="content" :variables="templates.variables" />
        </div>
        <template v-if="!readonly" #footer>
            <SendTestMail :content="content" />
            <button
                v-if="canSave"
                type="button"
                class="btn btn-ghost btn-sm h-8 min-h-8"
                :disabled="busy || !valid"
                @click="save(false)">
                存为草稿
            </button>
            <button
                v-if="canSave && can('mail:update')"
                type="button"
                class="btn btn-primary btn-sm h-8 min-h-8"
                :disabled="busy || !valid"
                @click="save(true)">
                <span v-if="busy" class="loading loading-spinner loading-xs" />
                发送
            </button>
        </template>
    </ModalShell>
</template>
