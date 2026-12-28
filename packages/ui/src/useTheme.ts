import { onMounted, ref } from 'vue'

export const AVAILABLE_THEMES = ['thorn', 'thorn-light'] as const
export type ThemeName = (typeof AVAILABLE_THEMES)[number]

const STORAGE_KEY = 'thorn-theme'

export function useTheme() {
    const saved = typeof window !== 'undefined' ? window.localStorage.getItem(STORAGE_KEY) : null
    // 旧版本存的是 daisyUI 自带主题名，统一迁移到新体系
    const initial: ThemeName = AVAILABLE_THEMES.includes(saved as ThemeName) ? (saved as ThemeName) : 'thorn'

    const theme = ref<ThemeName>(initial)

    function setTheme(next: string) {
        const valid: ThemeName = AVAILABLE_THEMES.includes(next as ThemeName) ? (next as ThemeName) : 'thorn'
        theme.value = valid
        document.documentElement.setAttribute('data-theme', valid)
        try {
            window.localStorage.setItem(STORAGE_KEY, valid)
        } catch {
            // ignore storage errors
        }
    }

    onMounted(() => {
        setTheme(theme.value)
    })

    return {
        theme,
        themes: AVAILABLE_THEMES,
        setTheme,
    }
}
