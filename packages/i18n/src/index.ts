import { ref } from 'vue'
import { authEn, authZh } from './auth'
import { commonEn, commonZh } from './common'
import { serverEn, serverZh } from './vps'
import { signinEn, signinZh } from './signin'
import { siteName } from './site'

export type Locale = 'zh' | 'en'

const STORAGE_KEY = 'thorn-lang'

function readStored(): Locale {
    try {
        return window.localStorage.getItem(STORAGE_KEY) === 'en' ? 'en' : 'zh'
    } catch {
        return 'zh'
    }
}

/** 当前界面语言（响应式：模板里调用 t() 会自动随语言切换重新渲染） */
export const locale = ref<Locale>(readStored())

export function setLocale(next: Locale) {
    locale.value = next
    try {
        window.localStorage.setItem(STORAGE_KEY, next)
    } catch {
        // ignore storage errors
    }
    document.documentElement.setAttribute('lang', next === 'zh' ? 'zh-CN' : 'en')
}

/**
 * 文案词典。key 统一 `区域.名称` 的扁平命名，{name} 是占位符，{site} 固定为站点名称。
 * 这里只放两个应用共用的；各应用自己的文字在启动时用 addMessages 加进来。
 * 新增界面时两种语言都要补，缺失时回退中文，再缺失回退 key 本身。
 */
type Dict = Record<string, string>

const messages: Record<Locale, Dict> = {
    zh: { ...commonZh, ...authZh, ...signinZh, ...serverZh },
    en: { ...commonEn, ...authEn, ...signinEn, ...serverEn },
}

export function addMessages(zh: Dict, en: Dict) {
    Object.assign(messages.zh, zh)
    Object.assign(messages.en, en)
}

/** 翻译：读取 locale.value，模板中使用会建立响应式依赖 */
export function t(key: string, params?: Record<string, string | number>): string {
    const dict = messages[locale.value]
    let text = dict[key] ?? messages.zh[key] ?? key
    if (params) {
        for (const [k, v] of Object.entries(params)) {
            text = text.split(`{${k}}`).join(String(v))
        }
    }
    return text.split('{site}').join(siteName.value)
}

/** 带数量的翻译：n 为 1 且有 `key.one` 时用单数写法，数量填入 {n} */
export function tn(key: string, n: number): string {
    const one = `${key}.one`
    return t(n === 1 && one in messages[locale.value] ? one : key, { n })
}

/** 后台填写的双语内容：英文界面优先用英文，没填时用中文 */
export function localized(zhText: string, enText: string): string {
    return locale.value === 'en' && enText ? enText : zhText
}

export function useI18n() {
    return { t, tn, locale, setLocale }
}

/** 应用启动时同步 <html lang> */
export function initI18n() {
    document.documentElement.setAttribute('lang', locale.value === 'zh' ? 'zh-CN' : 'en')
}
