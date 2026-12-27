<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import type { MailAudience, MailAudienceOptions, MailAudienceScope } from '../../shared/api/models'
import { mailApi } from '../../shared/api/modules/mail'
import FormField from '../ui/FormField.vue'
import Select from '../ui/Select.vue'
import Switch from '../ui/Switch.vue'
import { AUDIENCE_SCOPES } from './labels'

/** 群发邮件的收件范围，旁边实时显示人数 */
const props = defineProps<{ options: MailAudienceOptions }>()
const audience = defineModel<MailAudience>({ required: true })

const scope = computed({
    get: () => audience.value.scope,
    set: (scope: MailAudienceScope) => (audience.value = { ...audience.value, scope, ids: [] }),
})
const choices = computed(() =>
    scope.value === 'plans' ? props.options.plans : scope.value === 'groups' ? props.options.groups : null,
)

function toggle(id: number) {
    const ids = audience.value.ids
    audience.value = { ...audience.value, ids: ids.includes(id) ? ids.filter((x) => x !== id) : [...ids, id] }
}

const count = ref<number | null>(null)
let latest = 0
async function recount() {
    const mine = ++latest
    if (choices.value && audience.value.ids.length === 0) {
        count.value = 0
        return
    }
    try {
        const { count: n } = await mailApi.countAudience(audience.value)
        if (mine === latest) count.value = n
    } catch {
        if (mine === latest) count.value = null
    }
}
onMounted(() => void recount())
watch(audience, () => void recount(), { deep: true })
</script>

<template>
    <FormField label="收件人">
        <template #aside>
            <span v-if="count !== null" class="num text-[12px] text-base-content/70">{{ count }} 人</span>
        </template>
        <div class="flex flex-wrap items-center gap-x-5 gap-y-2.5">
            <Select v-model="scope" :options="AUDIENCE_SCOPES" class="w-44" aria-label="收件人" />
            <label class="flex cursor-pointer items-center gap-2 text-[12.5px]">
                <Switch v-model="audience.verified_only" label="仅已验证的邮箱" />
                仅已验证的邮箱
            </label>
        </div>
        <div v-if="choices" class="mt-2.5 flex flex-wrap gap-1.5">
            <button
                v-for="c in choices"
                :key="c.id"
                type="button"
                class="rounded-md border px-2.5 py-1 text-[12.5px] transition-colors"
                :class="
                    audience.ids.includes(c.id)
                        ? 'border-primary bg-primary/10 text-base-content'
                        : 'border-base-300 text-base-content/70 hover:border-base-content/30'
                "
                :aria-pressed="audience.ids.includes(c.id)"
                @click="toggle(c.id)">
                {{ c.name }}
            </button>
            <span v-if="choices.length === 0" class="text-[12.5px] text-base-content/55">
                {{ scope === 'plans' ? '还没有套餐' : '还没有权限组' }}
            </span>
        </div>
    </FormField>
</template>
