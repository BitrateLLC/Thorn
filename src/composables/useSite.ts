import { ref } from 'vue'

const DEFAULT_NAME = 'Thorn'
const defaultTitle = typeof document !== 'undefined' ? document.title : ''

/** 站点名称，来自系统设置；文案里的 {site} 也会换成它 */
export const siteName = ref(DEFAULT_NAME)

export function setSiteName(name: string) {
    siteName.value = name || DEFAULT_NAME
    document.title = siteName.value === DEFAULT_NAME ? defaultTitle : siteName.value
}
