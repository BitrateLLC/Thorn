import { ref, watch } from 'vue'
import type { IdcChoreView, IdcClusterView } from '@thorn/api/models'
import { idcApi } from '@thorn/api/idc'

/** 一个集群上的任务；集群列表每次刷新都跟着读一次，done 在有任务结束时调用 */
export function useChores(cluster: () => IdcClusterView | null, done?: () => void) {
    const chores = ref<IdcChoreView[]>([])
    let loaded = false
    watch(
        cluster,
        async (now, before) => {
            if (now?.id !== before?.id) {
                chores.value = []
                loaded = false
            }
            if (!now) return
            try {
                const list = await idcApi.chores(now.id)
                if (cluster()?.id !== now.id) return
                // 做得快的，第一次读到时就已经结束了
                const ended =
                    loaded &&
                    list.some((c) => c.state !== 'open' && chores.value.find((old) => old.id === c.id)?.state !== c.state)
                chores.value = list
                loaded = true
                if (ended) done?.()
            } catch {
                // 下次刷新时再读
            }
        },
        { immediate: true },
    )
    return chores
}
