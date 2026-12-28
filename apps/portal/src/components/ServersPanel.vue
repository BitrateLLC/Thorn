<script setup lang="ts">
import { computed, ref } from 'vue'
import { useLiveEvents } from '@thorn/shared/useLiveEvents'
import { useServerActions } from '@thorn/shared/useServerActions'
import { useI18n } from '@thorn/i18n'
import type { IdcAction, IdcInstanceView, IdcStoreProduct, IdcStoreView, PaymentProviderInfo } from '@thorn/api/models'
import { myIdcApi } from '@thorn/api/idc'
import PasswordDialog from '@thorn/shared/servers/PasswordDialog.vue'
import MetricsDialog from '@thorn/shared/servers/MetricsDialog.vue'
import ReinstallDialog from '@thorn/shared/servers/ReinstallDialog.vue'
import RenameDialog from './RenameDialog.vue'
import ServerCard, { type ServerCommand } from './ServerCard.vue'
import ServerCheckout from './ServerCheckout.vue'
import ServerStore from './ServerStore.vue'
import ServerUpgrade from './ServerUpgrade.vue'
import SnapshotsDialog from './SnapshotsDialog.vue'

/** 我的云主机；还没有时直接显示在售的 */
const props = defineProps<{
    servers: IdcInstanceView[]
    store: IdcStoreView
    providers: PaymentProviderInfo[]
    refresh: () => Promise<void>
}>()
const emit = defineEmits<{ (e: 'ordered'): void; (e: 'support'): void }>()

const { t } = useI18n()

/** 推送触发的刷新失败了不打扰，下次变化时再读 */
const quietly = () => void props.refresh().catch(() => undefined)
useLiveEvents(quietly, quietly, myIdcApi.eventsUrl)

const { sending, act, force } = useServerActions({
    servers: () => props.servers,
    act: myIdcApi.act,
    reload: () => props.refresh(),
})

const browsing = ref(false)
const showStore = computed(() => browsing.value || props.servers.length === 0)

/** 打开的弹窗；只记编号，内容随列表刷新 */
type Dialog = 'renew' | 'upgrade' | 'metrics' | 'password' | 'reinstall' | 'snapshots' | 'rename'
const dialog = ref<{ kind: Dialog; id: string } | null>(null)
const buying = ref<IdcStoreProduct | null>(null)
const target = (kind: Dialog) =>
    dialog.value?.kind === kind ? (props.servers.find((s) => s.id === dialog.value?.id) ?? null) : null

function command(server: IdcInstanceView, what: ServerCommand) {
    switch (what) {
        case 'start':
        case 'shutdown':
        case 'reboot':
            return void act(server, { kind: what })
        case 'stop':
        case 'reset':
            return void force(server, what)
        case 'console':
            return void window.open(`/portal/servers/${server.id}/console`, '_blank', 'noopener')
        case 'support':
            return emit('support')
        default:
            dialog.value = { kind: what, id: server.id }
    }
}

async function submit(action: IdcAction) {
    const server = props.servers.find((s) => s.id === dialog.value?.id)
    if (server && (await act(server, action))) dialog.value = null
}

async function ordered() {
    buying.value = null
    dialog.value = null
    browsing.value = false
    await props.refresh().catch(() => undefined)
    emit('ordered')
}
</script>

<template>
    <div>
        <div v-if="servers.length && store.products.length" class="mb-5 flex sm:-mt-16 sm:justify-end">
            <button v-if="browsing" type="button" class="portal-btn-outline h-11" @click="browsing = false">
                {{ t('portal.server.back') }}
            </button>
            <button v-else type="button" class="portal-btn-primary" @click="browsing = true">
                {{ t('portal.server.buy') }}
            </button>
        </div>

        <ServerStore v-if="showStore && store.products.length" :products="store.products" @choose="buying = $event" />
        <section v-else-if="showStore" class="portal-card px-6 py-20 text-center">
            <h2 class="text-[18px] font-semibold">{{ t('portal.server.empty') }}</h2>
        </section>
        <ul v-else class="flex flex-col gap-5">
            <ServerCard
                v-for="s in servers"
                :key="s.id"
                :server="s"
                :sending="sending"
                @command="command(s, $event)" />
        </ul>

        <ServerCheckout
            :product="buying"
            :server="target('renew')"
            :images="store.images"
            :providers="providers"
            @close="((buying = null), (dialog = null))"
            @ordered="ordered" />
        <ServerUpgrade
            :server="target('upgrade')"
            :providers="providers"
            @close="dialog = null"
            @ordered="ordered" />
        <MetricsDialog :server="target('metrics')" :load="myIdcApi.metrics" @close="dialog = null" />
        <ReinstallDialog
            :server="target('reinstall')"
            :images="store.images.filter((i) => i.min_disk_gb <= (target('reinstall')?.disk_gb ?? 0))"
            :sending="sending"
            @close="dialog = null"
            @submit="submit" />
        <PasswordDialog :server="target('password')" :sending="sending" @close="dialog = null" @submit="submit" />
        <RenameDialog :server="target('rename')" :sending="sending" @close="dialog = null" @submit="submit" />
        <SnapshotsDialog :server="target('snapshots')" :sending="sending" :act="act" @close="dialog = null" />
    </div>
</template>
