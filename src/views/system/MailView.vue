<script setup lang="ts">
import { computed, nextTick, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import ModuleHeader from '../../components/layout/ModuleHeader.vue'
import SubPageTabs from '../../components/layout/SubPageTabs.vue'
import CampaignsPanel from '../../components/mail/CampaignsPanel.vue'
import MailLogPanel from '../../components/mail/MailLogPanel.vue'
import TemplatesPanel from '../../components/mail/TemplatesPanel.vue'
import Segmented from '../../components/ui/Segmented.vue'
import { useAuth } from '../../composables/useAuth'
import { useI18n } from '../../i18n'
import type { SaveMailCampaignReq } from '../../shared/api/models'

/** 邮件管理：群发邮件、邮件模板、发送日志 */
const { hasPermission: can } = useAuth()
const { t } = useI18n()
const route = useRoute()
const router = useRouter()

type Tab = 'campaigns' | 'templates' | 'log'
const TABS = [
    { value: 'campaigns' as Tab, label: '群发邮件' },
    { value: 'templates' as Tab, label: '邮件模板' },
    { value: 'log' as Tab, label: '发送日志' },
]
/** 在网址里，刷新后还在原来那一页 */
const tab = computed<Tab>({
    get: () => TABS.find((x) => x.value === route.query.tab)?.value ?? 'campaigns',
    set: (next) => {
        logOf.value = null
        void router.replace({ query: next === 'campaigns' ? {} : { tab: next } })
    },
})

const campaigns = ref<InstanceType<typeof CampaignsPanel> | null>(null)
const templates = ref<InstanceType<typeof TemplatesPanel> | null>(null)
const logOf = ref<{ id: number; subject: string } | null>(null)

function showLog(campaign: { id: number; subject: string }) {
    tab.value = 'log'
    logOf.value = campaign
}
async function sendWith(from: Partial<SaveMailCampaignReq>) {
    await router.replace({ query: {} })
    await nextTick()
    campaigns.value?.createFrom(from)
}
</script>

<template>
    <div class="flex min-h-full flex-col">
        <ModuleHeader :title="t('nav.mail')">
            <template #actions>
                <!-- 日志页没有按钮，留住高度，切换时不跳 -->
                <div class="h-9">
                    <button
                        v-if="tab !== 'log' && can('mail:create')"
                        type="button"
                        class="btn btn-primary btn-sm h-9 min-h-9 px-3.5 text-[13.5px]"
                        @click="tab === 'campaigns' ? campaigns?.create() : templates?.create()">
                        <svg
                            viewBox="0 0 24 24"
                            class="h-3.5 w-3.5"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="2"
                            stroke-linecap="round"
                            aria-hidden="true">
                            <path d="M12 5v14M5 12h14" />
                        </svg>
                        {{ tab === 'campaigns' ? '新建群发邮件' : '新增模板' }}
                    </button>
                </div>
            </template>
        </ModuleHeader>
        <SubPageTabs module="system" />

        <main class="page-shell flex flex-1 flex-col gap-3.5 pt-4 pb-5">
            <div><Segmented v-model="tab" :options="TABS" size="md" :label="t('nav.mail')" /></div>
            <CampaignsPanel v-if="tab === 'campaigns'" ref="campaigns" @show-log="showLog" />
            <TemplatesPanel v-else-if="tab === 'templates'" ref="templates" @use="sendWith" />
            <MailLogPanel v-else :campaign="logOf" @clear-campaign="logOf = null" />
        </main>
    </div>
</template>
