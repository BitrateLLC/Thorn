import { computed, onBeforeUnmount, onMounted, reactive, ref } from 'vue'
import type { PublishedAnnouncementView } from '../shared/api/models'
import { announcementApi } from '../shared/api/modules/announcements'

/** 页面开着时，隔这么久看一次有没有新公告 */
const POLL_MS = 60_000
const STORAGE_KEY = 'thorn-announcements-read'
const REMEMBER = 200

const keyOf = (a: PublishedAnnouncementView) => `${a.id}:${a.published_at}`

function readStored(): string[] {
    try {
        const raw: unknown = JSON.parse(window.localStorage.getItem(STORAGE_KEY) ?? '[]')
        return Array.isArray(raw) ? raw.filter((k) => typeof k === 'string') : []
    } catch {
        return []
    }
}

/**
 * 前台公告。public 用在首页，portal 用在用户中心（多出只给登录用户看的）。
 * 已读记录存在浏览器里，两处共用；公告重新发布后又算未读。
 */
export function useAnnouncements(scope: 'public' | 'portal') {
    const items = ref<PublishedAnnouncementView[]>([])
    const read = ref<string[]>(readStored())
    /** 弹窗里正在看的公告；null 表示没打开 */
    const shown = ref<PublishedAnnouncementView[] | null>(null)

    const unread = computed(() => items.value.filter((a) => !read.value.includes(keyOf(a))))
    const banner = computed(() => unread.value.find((a) => a.display === 'banner') ?? null)

    function markRead(list: PublishedAnnouncementView[]) {
        // 重新读一遍，保留别的标签页刚记下的
        read.value = [...new Set([...readStored(), ...read.value, ...list.map(keyOf)])].slice(-REMEMBER)
        try {
            window.localStorage.setItem(STORAGE_KEY, JSON.stringify(read.value))
        } catch {
            // 隐私模式下存不了，只在这次访问里有效
        }
    }

    function open(list: PublishedAnnouncementView[] = items.value) {
        shown.value = list
    }

    function close() {
        if (shown.value) markRead(shown.value)
        shown.value = null
    }

    /** 页面上已经有别的弹窗（例如正在付款）时先不打断，下次再弹 */
    function popUp() {
        if (shown.value || document.querySelector('[role="dialog"], [role="alertdialog"]')) return
        const popups = unread.value.filter((a) => a.display === 'popup')
        if (popups.length) open(popups)
    }

    async function refresh() {
        try {
            items.value = await (scope === 'portal' ? announcementApi.listMine() : announcementApi.listPublic())
        } catch {
            return // 公告加载失败不影响页面，下次再试
        }
        read.value = readStored()
        popUp()
    }

    let timer = 0
    function tick() {
        if (document.visibilityState === 'visible') void refresh()
    }
    onMounted(() => {
        void refresh()
        timer = window.setInterval(tick, POLL_MS)
        document.addEventListener('visibilitychange', tick)
    })
    onBeforeUnmount(() => {
        window.clearInterval(timer)
        document.removeEventListener('visibilitychange', tick)
    })

    return reactive({ items, unread, banner, shown, open, close, markRead })
}

export type Announcements = ReturnType<typeof useAnnouncements>
