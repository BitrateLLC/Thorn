import { computed, onMounted, ref } from 'vue'
import { locale, t } from '@thorn/i18n'
import { faqApi } from '@thorn/api/faqs'
import { listPublicServers } from '@thorn/api/idc'
import type { PublicFaqView, PublicPlanView, PublicRegionView, PublicStoreView } from '@thorn/api/models'
import { subscriptionApi } from '@thorn/api/subscriptions'
import { homeEn, homeZh } from '../../i18n/home'

/** 卖的是什么：云主机、订阅，或者两样都有。页面上的文案和区块跟着变 */
export type Mode = 'both' | 'servers' | 'plans'
export type Kind = 'servers' | 'plans'

/** 接口太慢时不再等，先按订阅显示 */
const PATIENCE_MS = 1500

/** 首页上来自后台的内容：在售的云主机和套餐、线路的出口地区、常见问题 */
export function useShowcase() {
    const store = ref<PublicStoreView>({ products: [], images: [] })
    const plans = ref<PublicPlanView[]>([])
    const regions = ref<PublicRegionView[]>([])
    const faqs = ref<PublicFaqView[]>([])
    const ready = ref(false)

    const mode = computed<Mode>(() => {
        if (!store.value.products.length) return 'plans'
        return plans.value.length ? 'both' : 'servers'
    })
    /** 机房，按产品的顺序，不重复 */
    const sites = computed(() => [...new Set(store.value.products.map((p) => p.region.trim()).filter(Boolean))])

    async function load() {
        const into = <T>(request: Promise<T>, apply: (data: T) => void) => request.then(apply).catch(() => undefined)
        const all = Promise.all([
            into(listPublicServers(), (d) => (store.value = d)),
            into(subscriptionApi.listPublicPlans(), (d) => (plans.value = d)),
            into(subscriptionApi.listPublicRegions(), (d) => (regions.value = d)),
            into(faqApi.listPublic(), (d) => (faqs.value = d)),
        ])
        await Promise.race([all, new Promise((r) => setTimeout(r, PATIENCE_MS))])
        ready.value = true
    }
    onMounted(load)

    return { store, plans, regions, faqs, ready, mode, sites }
}

const intlNames = computed(
    () => new Intl.DisplayNames(locale.value === 'en' ? 'en' : 'zh-CN', { type: 'region', style: 'short' }),
)

export function regionName(code: string): string {
    const key = `home.region.${code}`
    const known = t(key)
    if (known !== key) return known
    try {
        return intlNames.value.of(code) ?? code
    } catch {
        return code // 自定义的地区码，不是标准国家代码
    }
}

const PREFIX = 'home.region.'
const codes = Object.keys(homeZh)
    .filter((k) => k.startsWith(PREFIX))
    .map((k) => k.slice(PREFIX.length))

/** 机房的地区是管理员随手写的文字，认得出国家或地区时才配旗帜和译名 */
export function site(region: string): { code: string | null; name: string } {
    const code = codes.find((c) => region.startsWith(homeZh[PREFIX + c]) || region.startsWith(homeEn[PREFIX + c]))
    const exact = code && [homeZh[PREFIX + code], homeEn[PREFIX + code]].includes(region)
    return { code: code ?? null, name: exact ? regionName(code) : region }
}

/** 价格和流量是整数时不带小数 */
export const trimZeros = (text: string) => text.replace(/\.00(?=\D|$)/, '')
