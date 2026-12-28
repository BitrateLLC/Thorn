import type { Directive } from 'vue'
import { prefersReducedMotion } from './motion'

/**
 * v-reveal —— 第一次滚动进入视口时淡入上浮，只播一次。
 *
 *   <section v-reveal>…</section>
 *   <div v-reveal="i * 60">…</div>   // 延迟多少毫秒，用于列表错峰
 *
 * 不要用在有动态 class 的元素上：Vue 更新 class 时会把这里加的盖掉。
 */
const observers = new WeakMap<Element, IntersectionObserver>()

export const vReveal: Directive<HTMLElement, number | undefined> = {
    mounted(el, { value }) {
        if (prefersReducedMotion()) return
        el.classList.add('reveal')
        if (value) el.style.setProperty('--reveal-delay', `${value}ms`)

        const observer = new IntersectionObserver(
            (entries) => {
                if (!entries.some((e) => e.isIntersecting)) return
                el.classList.replace('reveal', 'reveal-in')
                observer.disconnect()
                observers.delete(el)
            },
            // 露出 40px 才开始播，动画过程才看得见
            { rootMargin: '0px 0px -40px 0px' },
        )
        observer.observe(el)
        observers.set(el, observer)
    },

    unmounted(el) {
        observers.get(el)?.disconnect()
        observers.delete(el)
    },
}
