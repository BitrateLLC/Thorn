import type { Directive } from 'vue'

/**
 * v-reveal —— 滚动进入视口时淡入上浮。
 *
 * 用法：
 *   <section v-reveal>…</section>
 *   <div v-reveal="{ delay: 80 }">…</div>   // 延迟 80ms
 *   <div v-reveal="i * 60">…</div>          // 也接受纯数字延迟
 *
 * 只在元素第一次进入视口时触发一次；尊重系统的「减少动态效果」设置。
 */

export type RevealOptions = {
    /** 延迟毫秒数，用于列表错峰 */
    delay?: number
    /** 初始位移像素，默认 26 */
    y?: number
}

const observers = new WeakMap<HTMLElement, IntersectionObserver>()

function prefersReducedMotion() {
    return typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches
}

function normalize(value: unknown): RevealOptions {
    if (typeof value === 'number') return { delay: value }
    if (value && typeof value === 'object') return value as RevealOptions
    return {}
}

export const vReveal: Directive<HTMLElement, RevealOptions | number | undefined> = {
    // 注意：不要把 class 写在 created 里 —— 挂载时 Vue 会用模板的 class 覆盖掉。
    mounted(el, binding) {
        const opts = normalize(binding.value)

        // 关闭动效或环境不支持时直接显示
        if (prefersReducedMotion() || typeof IntersectionObserver === 'undefined') {
            el.classList.add('reveal-in')
            return
        }

        el.classList.add('reveal')
        if (opts.delay) el.style.setProperty('--reveal-delay', `${opts.delay}ms`)
        if (opts.y !== undefined) el.style.setProperty('--reveal-y', `${opts.y}px`)

        const observer = new IntersectionObserver(
            (entries) => {
                for (const entry of entries) {
                    if (!entry.isIntersecting) continue
                    el.classList.add('reveal-in')
                    observer.disconnect()
                    observers.delete(el)
                }
            },
            // 元素刚进入视口（底部留 40px 余量）就开始播放，动画过程才看得见
            { threshold: 0.01, rootMargin: '0px 0px -40px 0px' },
        )
        observer.observe(el)
        observers.set(el, observer)
    },

    unmounted(el) {
        observers.get(el)?.disconnect()
        observers.delete(el)
    },
}
