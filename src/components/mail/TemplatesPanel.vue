<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useAuth } from '../../composables/useAuth'
import { useConfirm } from '../../composables/useConfirm'
import { useToast } from '../../composables/useToast'
import type {
    MailContent,
    MailTemplate,
    MailTemplates,
    MailVariable,
    SaveMailCampaignReq,
    SystemMailTemplate,
} from '../../shared/api/models'
import { mailApi } from '../../shared/api/modules/mail'
import ModalShell from '../layout/ModalShell.vue'
import FormField from '../ui/FormField.vue'
import RowActions from '../ui/RowActions.vue'
import MailContentEditor from './MailContentEditor.vue'
import SendTestMail from './SendTestMail.vue'

/** 邮件模板：面板自动发的几种邮件，加上管理员自己存的 */
const emit = defineEmits<{ use: [from: Partial<SaveMailCampaignReq>] }>()

const { hasPermission: can } = useAuth()
const { pushToast } = useToast()
const { confirm } = useConfirm()

const templates = ref<MailTemplates>({ system: [], custom: [], variables: [] })
const loading = ref(true)
const busy = ref(false)

async function reload() {
    try {
        templates.value = await mailApi.templates()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        loading.value = false
    }
}
onMounted(() => void reload())

async function run(action: () => Promise<unknown>, done: string): Promise<boolean> {
    if (busy.value) return false
    busy.value = true
    try {
        await action()
        pushToast('success', done)
        await reload()
        return true
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
        return false
    } finally {
        busy.value = false
    }
}

const pick = (x: MailContent): MailContent => ({ subject: x.subject, body: x.body, format: x.format })

// ---- 编辑弹窗 ----
type Target = { kind: 'system'; code: string } | { kind: 'custom'; id: number | null }
const modalOpen = ref(false)
const target = ref<Target>({ kind: 'custom', id: null })
const name = ref('')
const content = ref<MailContent>({ subject: '', body: '', format: 'html' })
const variables = ref<MailVariable[]>([])
/** 每次打开都重新挂载编辑器，从「编辑」开始 */
const session = ref(0)

const title = computed(() =>
    target.value.kind === 'system' ? name.value : target.value.id === null ? '新增模板' : '编辑模板',
)
const canSave = computed(() =>
    can(target.value.kind === 'custom' && target.value.id === null ? 'mail:create' : 'mail:update'),
)
const valid = computed(
    () => name.value.trim() !== '' && content.value.subject.trim() !== '' && content.value.body.trim() !== '',
)

function show(next: Target, title: string, from: MailContent, vars: MailVariable[]) {
    target.value = next
    name.value = title
    content.value = pick(from)
    variables.value = vars
    session.value += 1
    modalOpen.value = true
}
const openSystem = (x: SystemMailTemplate) => show({ kind: 'system', code: x.code }, x.name, x, x.variables)
const openCustom = (x: MailTemplate) => show({ kind: 'custom', id: x.id }, x.name, x, templates.value.variables)

async function save() {
    if (!valid.value) return
    const to = target.value
    const req = { name: name.value, ...content.value }
    const ok = await run(
        () =>
            to.kind === 'system'
                ? mailApi.saveSystemTemplate(to.code, content.value)
                : to.id === null
                  ? mailApi.createTemplate(req)
                  : mailApi.updateTemplate(to.id, req),
        '已保存',
    )
    if (ok) modalOpen.value = false
}

async function restore(x: SystemMailTemplate) {
    const ok = await confirm({ title: `「${x.name}」恢复成默认内容？`, action: '恢复默认', danger: true })
    if (ok) await run(() => mailApi.restoreSystemTemplate(x.code), '已恢复默认')
}
async function remove(x: MailTemplate) {
    const ok = await confirm({ title: `删除模板「${x.name}」？`, action: '删除', danger: true })
    if (ok) await run(() => mailApi.removeTemplate(x.id), '已删除')
}

defineExpose({
    create: () =>
        show(
            { kind: 'custom', id: null },
            '',
            { subject: '', body: '', format: 'html' },
            templates.value.variables,
        ),
})
</script>

<template>
    <section class="panel overflow-hidden">
        <div v-if="loading" class="py-12 text-center text-[13px] text-base-content/55">加载中…</div>
        <table v-else class="table table-sm w-full table-fixed text-[13px]">
            <thead>
                <tr class="border-b border-base-300/60 text-[12px] text-base-content/60">
                    <th class="w-32 sm:w-44">模板</th>
                    <th>主题</th>
                    <th class="hidden w-32 sm:table-cell">类型</th>
                    <th class="w-14 text-right">操作</th>
                </tr>
            </thead>
            <tbody>
                <tr v-for="x in templates.system" :key="x.code" class="border-b border-base-300/40">
                    <td>
                        <button type="button" class="font-medium hover:underline" @click="openSystem(x)">
                            {{ x.name }}
                        </button>
                    </td>
                    <td class="truncate text-base-content/75">{{ x.subject }}</td>
                    <td class="hidden whitespace-nowrap sm:table-cell">{{ x.customized ? '系统 · 已修改' : '系统' }}</td>
                    <td class="text-right">
                        <RowActions
                            :items="[
                                { label: can('mail:update') ? '编辑' : '查看', onSelect: () => openSystem(x) },
                                {
                                    label: '恢复默认',
                                    danger: true,
                                    hidden: !x.customized || !can('mail:update'),
                                    onSelect: () => restore(x),
                                },
                            ]" />
                    </td>
                </tr>
                <tr v-for="x in templates.custom" :key="x.id" class="border-b border-base-300/40">
                    <td>
                        <button
                            type="button"
                            class="block max-w-full truncate font-medium hover:underline"
                            @click="openCustom(x)">
                            {{ x.name }}
                        </button>
                    </td>
                    <td class="truncate text-base-content/75">{{ x.subject }}</td>
                    <td class="hidden sm:table-cell">自定义</td>
                    <td class="text-right">
                        <RowActions
                            :items="[
                                {
                                    label: '用它群发',
                                    hidden: !can('mail:create'),
                                    onSelect: () => emit('use', pick(x)),
                                },
                                { label: can('mail:update') ? '编辑' : '查看', onSelect: () => openCustom(x) },
                                {
                                    label: '删除',
                                    danger: true,
                                    hidden: !can('mail:delete'),
                                    onSelect: () => remove(x),
                                },
                            ]" />
                    </td>
                </tr>
            </tbody>
        </table>
    </section>

    <ModalShell :open="modalOpen" :title="title" width="max-w-3xl" @close="modalOpen = false">
        <div class="flex flex-col gap-3.5">
            <FormField v-if="target.kind === 'custom'" label="模板名称" for="mail-template-name" required>
                <input
                    id="mail-template-name"
                    v-model="name"
                    type="text"
                    maxlength="50"
                    class="input input-sm w-full sm:max-w-xs"
                    data-autofocus />
            </FormField>
            <MailContentEditor :key="session" v-model="content" :variables="variables" :readonly="!canSave" />
        </div>
        <template v-if="canSave" #footer>
            <SendTestMail :content="content" :code="target.kind === 'system' ? target.code : undefined" />
            <button type="button" class="btn btn-ghost btn-sm h-8 min-h-8" @click="modalOpen = false">取消</button>
            <button
                type="button"
                class="btn btn-primary btn-sm h-8 min-h-8"
                :disabled="busy || !valid"
                @click="save">
                <span v-if="busy" class="loading loading-spinner loading-xs" />
                保存
            </button>
        </template>
    </ModalShell>
</template>
