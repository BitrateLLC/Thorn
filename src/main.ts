import { createApp } from 'vue'
// 自托管 MiSans（西文 + 中文），按 unicode-range 分片，浏览器只下用到的字形
import 'misans/lib/Latin/MiSansLatinVF.min.css'
import 'misans/lib/Normal/MiSansVF.min.css'
import './style.css'
import App from './App.vue'
import { clearAuthState } from './composables/useAuth'
import { vReveal } from './directives/reveal'
import { router } from './router'
import { setUnauthorizedHandler } from './shared/http/client'

setUnauthorizedHandler(() => {
    clearAuthState()
    // 第一次打开页面时还没有当前路由，去哪由路由守卫决定
    if (router.currentRoute.value.matched.length === 0) return
    const currentPath = router.currentRoute.value.fullPath
    const signingIn = ['/login', '/register', '/admin/login'].some((path) => currentPath.startsWith(path))
    if (signingIn) return
    if (currentPath.startsWith('/admin')) {
        void router.replace({ name: 'admin-login', query: { redirect: currentPath } })
    } else {
        void router.replace({ name: 'portal-login', query: { redirect: currentPath } })
    }
})

const app = createApp(App)
app.directive('reveal', vReveal)
app.use(router).mount('#app')
