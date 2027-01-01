import { ref, watch } from 'vue'
import { useI18n } from '@thorn/i18n'
import { errorText } from '@thorn/i18n/server'
import type { IdcAction, IdcInstanceView } from '@thorn/api/models'
import { jobText } from './utils/server'
import { useConfirm } from '@thorn/ui/useConfirm'
import { useToast } from '@thorn/ui/useToast'

/** 对云主机下操作：管理端和用户中心共用，只是调用的接口不同 */
export function useServerActions(options: {
    servers: () => IdcInstanceView[]
    act: (id: string, action: IdcAction) => Promise<unknown>
    reload: () => Promise<void>
}) {
    const { pushToast } = useToast()
    const { confirm } = useConfirm()
    const { t } = useI18n()
    const sending = ref(false)

    async function act(server: IdcInstanceView, action: IdcAction): Promise<boolean> {
        if (sending.value) return false
        sending.value = true
        try {
            await options.act(server.id, action)
            await options.reload()
            return true
        } catch (err) {
            pushToast('error', errorText(err))
            return false
        } finally {
            sending.value = false
        }
    }

    /** 强制关机、强制重启：相当于断电，先问一句 */
    async function force(server: IdcInstanceView, kind: 'stop' | 'reset') {
        const ok = await confirm({
            title: t(`server.confirmForce.${kind}`, { name: server.name }),
            body: t('server.confirmForceBody'),
            action: jobText(kind),
            cancel: t('common.cancel'),
            danger: true,
        })
        if (ok) await act(server, { kind })
    }

    /** 进入救援模式会重启，先问一句；退出不用 */
    async function rescue(server: IdcInstanceView) {
        if (server.rescue) return void (await act(server, { kind: 'end_rescue' }))
        const ok = await confirm({
            title: t('server.confirmRescue', { name: server.name }),
            body: t('server.confirmRescueBody'),
            action: t('server.job.start_rescue'),
            cancel: t('common.cancel'),
        })
        if (ok) await act(server, { kind: 'start_rescue' })
    }

    // 操作要过一会儿才有结果：正在看着的操作失败时提示一下
    watch(options.servers, (now, before) => {
        for (const old of before) {
            if (old.job?.state !== 'open') continue
            const server = now.find((s) => s.id === old.id)
            if (server?.job?.id !== old.job.id || server.job.state !== 'failed') continue
            if (server.job.cancelled) {
                pushToast('success', t('server.cancelled', { name: server.name, job: jobText(server.job.kind) }))
            } else {
                pushToast('error', t('server.jobFailed', { name: server.name, job: jobText(server.job.kind) }))
            }
        }
    })

    return { sending, act, force, rescue }
}
