import { ref } from 'vue'

const DEFAULT_NAME = 'Thorn'

/** 站点名称，来自系统设置；文案里的 {site} 也会换成它。后端送出页面时已经写在标题里 */
export const siteName = ref((typeof document !== 'undefined' && document.title) || DEFAULT_NAME)

export function setSiteName(name: string) {
    siteName.value = name || DEFAULT_NAME
    document.title = siteName.value
}
