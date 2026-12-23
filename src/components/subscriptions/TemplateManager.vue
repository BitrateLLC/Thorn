<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { subscriptionApi } from '../../shared/api/modules/subscriptions'
import type { SubTemplateView } from '../../shared/api/models'
import { useAuth } from '../../composables/useAuth'
import { useConfirm } from '../../composables/useConfirm'
import { useToast } from '../../composables/useToast'
import CodeEditor from '../ui/CodeEditor.vue'

const { pushToast } = useToast()
const { confirm } = useConfirm()
const { hasPermission } = useAuth()
const canWrite = hasPermission('system:update')

const templates = ref<SubTemplateView[]>([])
const selectedType = ref('')
const draft = ref('')
const dirty = ref(false)
const saving = ref(false)
const loading = ref(true)

/** 客户端显示名 */
const CLIENT_LABELS: Record<string, string> = {
    mihomo: 'Clash Meta',
    singbox: 'Sing-box',
    surge: 'Surge',
    clash: 'Clash',
    stash: 'Stash',
    surfboard: 'Surfboard',
}

function label(type: string) {
    return CLIENT_LABELS[type] ?? type
}

const current = computed(() => templates.value.find((t) => t.client_type === selectedType.value) ?? null)

/** 按客户端推断语言：singbox 是 JSON，其余是 YAML */
const language = computed<'json' | 'yaml'>(() => (selectedType.value === 'singbox' ? 'json' : 'yaml'))

function select(clientType: string) {
    selectedType.value = clientType
    const found = templates.value.find((t) => t.client_type === clientType)
    draft.value = found?.content ?? ''
    dirty.value = false
}

async function load() {
    loading.value = true
    try {
        templates.value = await subscriptionApi.listTemplates()
        if (templates.value.length > 0 && !selectedType.value) {
            select(templates.value[0].client_type)
        }
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        loading.value = false
    }
}

async function save() {
    if (!selectedType.value) return
    saving.value = true
    try {
        const updated = await subscriptionApi.updateTemplate(
            selectedType.value,
            current.value?.name ?? selectedType.value,
            draft.value,
        )
        templates.value = templates.value.map((t) => (t.client_type === updated.client_type ? updated : t))
        dirty.value = false
        pushToast('success', `已保存 ${label(updated.client_type)} 模板`)
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        saving.value = false
    }
}

async function reset() {
    if (!selectedType.value) return
    const ok = await confirm({
        title: `将 ${label(selectedType.value)} 模板恢复为内置默认？`,
        body: '现在的内容会被覆盖。',
        action: '恢复默认',
        danger: true,
    })
    if (!ok) return
    saving.value = true
    try {
        const updated = await subscriptionApi.resetTemplate(selectedType.value)
        templates.value = templates.value.map((t) => (t.client_type === updated.client_type ? updated : t))
        draft.value = updated.content
        dirty.value = false
        pushToast('info', `已重置 ${label(updated.client_type)} 模板`)
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        saving.value = false
    }
}

onMounted(load)
</script>

<template>
    <div class="flex flex-col gap-5">
        <!-- 区块标题 -->
        <div>
            <h2 class="text-[16px] font-semibold">订阅模板</h2>
        </div>

        <!-- 客户端标签 -->
        <div class="flex flex-wrap items-center gap-1 border-b border-base-300">
            <button
                v-for="tpl in templates"
                :key="tpl.client_type"
                type="button"
                class="-mb-px flex items-center gap-1.5 border-b-2 px-3 pt-1 pb-2 text-[13px] transition-colors"
                :class="
                    selectedType === tpl.client_type
                        ? 'border-primary font-semibold text-primary'
                        : 'border-transparent text-base-content/60 hover:border-base-300 hover:text-base-content'
                "
                @click="select(tpl.client_type)">
                {{ label(tpl.client_type) }}
            </button>
        </div>

        <!-- 编辑器 -->
        <div class="flex flex-col gap-2">
            <div class="flex items-center justify-between gap-3">
                <div class="text-[13px] font-medium">
                    {{ label(selectedType) }} 订阅模板
                    <span v-if="dirty" class="ml-1.5 text-[11.5px] font-normal text-warning">未保存</span>
                </div>
                <div v-if="canWrite" class="flex items-center gap-2">
                    <button
                        type="button"
                        class="btn btn-ghost btn-sm h-8 min-h-8 px-3 text-[12px] font-normal"
                        :disabled="saving"
                        @click="reset">
                        恢复默认
                    </button>
                    <button
                        type="button"
                        class="btn btn-primary btn-sm h-8 min-h-8 px-3.5 text-[12px]"
                        :disabled="saving || !dirty"
                        @click="save">
                        保存模板
                    </button>
                </div>
            </div>

            <CodeEditor
                v-if="selectedType"
                :model-value="draft"
                :language="language"
                :readonly="!canWrite"
                @update:model-value="
                    (v: string) => {
                        draft = v
                        dirty = v !== (current?.content ?? '')
                    }
                " />
        </div>

        <p v-if="loading" class="sub">模板加载中…</p>
        <p v-else-if="templates.length === 0" class="sub">暂无可用模板（需要订阅模块权限）。</p>
    </div>
</template>
