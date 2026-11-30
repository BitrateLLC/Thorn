import { ref } from 'vue'
import { DEFAULT_CHILD_ID, DEFAULT_MODULE_ID, findModule, MODULES } from '../shared/constants/modules'

const MODULE_IDS = MODULES.map((m) => m.id)

interface RouteState {
    module: string
    child: string
}

function parseHash(): RouteState {
    if (typeof window === 'undefined') {
        return { module: DEFAULT_MODULE_ID, child: DEFAULT_CHILD_ID }
    }
    const [rawModule, rawChild] = window.location.hash
        .replace(/^#\/?/, '')
        .split('/')
        .map((s) => s.trim())

    const moduleId = MODULE_IDS.includes(rawModule) ? rawModule : DEFAULT_MODULE_ID
    const mod = findModule(moduleId)
    const fallback = mod?.children[0]?.id ?? ''
    const childId = mod?.children.some((c) => c.id === rawChild) ? (rawChild as string) : fallback

    return { module: moduleId, child: childId }
}

// 单例：模块栏、页面头部、表格视图共用同一份路由状态
const state = ref<RouteState>(parseHash())
let listening = false

export function useRoute() {
    if (!listening && typeof window !== 'undefined') {
        listening = true
        window.addEventListener('hashchange', () => {
            state.value = parseHash()
        })
        if (!window.location.hash) {
            const { module, child } = state.value
            const hash = child ? `#/${module}/${child}` : `#/${module}`
            window.history.replaceState(null, '', hash)
        }
    }

    function navigate(moduleId: string, childId?: string) {
        const mod = findModule(moduleId)
        if (!mod) return
        const nextChild = childId ?? mod.children[0]?.id ?? ''
        if (state.value.module === moduleId && state.value.child === nextChild) return

        const hash = nextChild ? `#/${moduleId}/${nextChild}` : `#/${moduleId}`
        window.location.hash = hash
        state.value = { module: moduleId, child: nextChild }
    }

    return {
        state,
        navigate,
    }
}
