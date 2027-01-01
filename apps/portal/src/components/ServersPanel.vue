<script setup lang="ts">
import { computed, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useLiveEvents } from '@thorn/shared/useLiveEvents'
import { useServerActions } from '@thorn/shared/useServerActions'
import { useI18n } from '@thorn/i18n'
import { errorText } from '@thorn/i18n/server'
import type {
    IdcAction,
    IdcFirewall,
    IdcInstanceView,
    IdcStoreProduct,
    IdcStoreView,
    PaymentProviderInfo,
} from '@thorn/api/models'
import { myIdcApi } from '@thorn/api/idc'
import { optionsOf } from '@thorn/shared/utils/server'
import { useConfirm } from '@thorn/ui/useConfirm'
import { useToast } from '@thorn/ui/useToast'
import BackupsDialog from '@thorn/shared/servers/BackupsDialog.vue'
import FirewallDialog from '@thorn/shared/servers/FirewallDialog.vue'
import RdnsDialog from '@thorn/shared/servers/RdnsDialog.vue'
import PasswordDialog from '@thorn/shared/servers/PasswordDialog.vue'
import MetricsDialog from '@thorn/shared/servers/MetricsDialog.vue'
import ReinstallDialog from '@thorn/shared/servers/ReinstallDialog.vue'
import RescueDialog from '@thorn/shared/servers/RescueDialog.vue'
import DisksDialog from './DisksDialog.vue'
import NetworkDialog from './NetworkDialog.vue'
import RenameDialog from './RenameDialog.vue'
import ServerCard, { type ServerCommand } from './ServerCard.vue'
import ServerCheckout from './ServerCheckout.vue'
import ServerStore from './ServerStore.vue'
import ServerUpgrade from './ServerUpgrade.vue'
import SnapshotsDialog from './SnapshotsDialog.vue'
import TrafficDialog from './TrafficDialog.vue'
import { loadBalance } from '../usePayment'

/** 我的云主机；还没有时直接显示在售的 */
const props = defineProps<{
    servers: IdcInstanceView[]
    store: IdcStoreView
    providers: PaymentProviderInfo[]
    refresh: () => Promise<void>
}>()
const emit = defineEmits<{ (e: 'ordered', paid: boolean): void; (e: 'support'): void }>()

const { t } = useI18n()
const { pushToast } = useToast()
const { confirm } = useConfirm()

/** 推送触发的刷新失败了不打扰，下次变化时再读 */
const quietly = () => void props.refresh().catch(() => undefined)
useLiveEvents(quietly, quietly, myIdcApi.eventsUrl)

const { sending, act, force, rescue } = useServerActions({
    servers: () => props.servers,
    act: myIdcApi.act,
    reload: () => props.refresh(),
})

const browsing = ref(false)
const showStore = computed(() => browsing.value || props.servers.length === 0)

/** 打开的弹窗；只记编号，内容随列表刷新 */
type Dialog =
    | 'renew'
    | 'upgrade'
    | 'metrics'
    | 'password'
    | 'reinstall'
    | 'snapshots'
    | 'rename'
    | 'backups'
    | 'firewall'
    | 'rdns'
    | 'traffic'
    | 'disks'
    | 'network'
    | 'rescue'
const dialog = ref<{ kind: Dialog; id: string } | null>(null)
const buying = ref<IdcStoreProduct | null>(null)

/** 从首页点了某一款过来（?tab=servers&product=3），直接打开下单 */
const route = useRoute()
if (route.query.product) {
    const chosen = props.store.products.find((p) => String(p.id) === route.query.product && !p.sold_out)
    browsing.value = true
    buying.value = chosen ?? null
    void useRouter().replace({ query: { tab: 'servers' } })
}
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
        case 'rescue':
            // 有光盘可选时先选一张
            if (!server.rescue && server.isos.length) break
            return void rescue(server)
        case 'delete':
            return void remove(server)
        case 'autoRenew':
            return void change(() =>
                myIdcApi.setOptions(server.id, { ...optionsOf(server), auto_renew: !server.auto_renew }),
            )
        case 'support':
            return emit('support')
    }
    dialog.value = { kind: what, id: server.id }
}

/** 按小时计费的，删除就是停止计费 */
async function remove(server: IdcInstanceView) {
    const ok = await confirm({
        title: t('portal.hourly.deleteConfirm', { name: server.name }),
        body: t('portal.hourly.deleteBody'),
        action: t('portal.hourly.delete'),
        cancel: t('common.cancel'),
        danger: true,
    })
    if (ok && (await change(() => myIdcApi.removeInstance(server.id)))) void loadBalance().catch(() => undefined)
}

const saving = ref(false)
/** 改一项设置，成功后刷新 */
async function change(save: () => Promise<unknown>): Promise<boolean> {
    if (saving.value) return false
    saving.value = true
    try {
        await save()
        await props.refresh()
        return true
    } catch (err) {
        pushToast('error', errorText(err))
        return false
    } finally {
        saving.value = false
    }
}

async function saveFirewall(firewall: IdcFirewall) {
    const id = dialog.value?.id
    if (id && (await change(() => myIdcApi.setFirewall(id, firewall)))) dialog.value = null
}

const imagesFor = (server: IdcInstanceView | null) =>
    props.store.images.filter((i) => server && i.min_disk_gb <= server.disk_gb && i.container === server.container)

async function submit(action: IdcAction) {
    const server = props.servers.find((s) => s.id === dialog.value?.id)
    if (server && (await act(server, action))) dialog.value = null
}

async function ordered(paid: boolean) {
    buying.value = null
    dialog.value = null
    browsing.value = false
    await props.refresh().catch(() => undefined)
    emit('ordered', paid)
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
                :sending="sending || saving"
                @command="command(s, $event)" />
        </ul>

        <ServerCheckout
            :product="buying"
            :server="target('renew')"
            :images="store.images"
            :providers="providers"
            @close="((buying = null), (dialog = null))"
            @ordered="ordered" />
        <ServerUpgrade :server="target('upgrade')" :providers="providers" @close="dialog = null" @ordered="ordered" />
        <MetricsDialog :server="target('metrics')" :load="myIdcApi.metrics" @close="dialog = null" />
        <ReinstallDialog
            :server="target('reinstall')"
            :images="imagesFor(target('reinstall'))"
            :sending="sending"
            @close="dialog = null"
            @submit="submit" />
        <PasswordDialog :server="target('password')" :sending="sending" @close="dialog = null" @submit="submit" />
        <RenameDialog :server="target('rename')" :sending="sending" @close="dialog = null" @submit="submit" />
        <TrafficDialog :server="target('traffic')" :providers="providers" @close="dialog = null" @ordered="ordered" />
        <DisksDialog
            :server="target('disks')"
            :providers="providers"
            :sending="sending || saving"
            :change="change"
            @close="dialog = null"
            @ordered="ordered" />
        <NetworkDialog
            :server="target('network')"
            :providers="providers"
            :sending="sending || saving"
            :change="change"
            @close="dialog = null"
            @ordered="ordered" />
        <RescueDialog :server="target('rescue')" :sending="sending" @close="dialog = null" @submit="submit" />
        <BackupsDialog
            :server="target('backups')"
            :sending="sending || saving"
            :act="act"
            :cancel="myIdcApi.cancel"
            @close="dialog = null"
            @options="(options) => void change(() => myIdcApi.setOptions(dialog!.id, options))" />
        <FirewallDialog :server="target('firewall')" :sending="saving" @close="dialog = null" @submit="saveFirewall" />
        <RdnsDialog
            :server="target('rdns')"
            :save="(s, id, name) => change(() => myIdcApi.setRdns(s.id, id, name))"
            @close="dialog = null" />
        <SnapshotsDialog :server="target('snapshots')" :sending="sending" :act="act" @close="dialog = null" />
    </div>
</template>
