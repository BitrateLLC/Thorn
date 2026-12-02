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
    const currentPath = router.currentRoute.value.fullPath
    if (currentPath.startsWith('/admin') && !currentPath.startsWith('/admin/login')) {
        void router.replace({ name: 'admin-login', query: { redirect: currentPath } })
    } else if (!currentPath.startsWith('/login') && !currentPath.startsWith('/admin/login')) {
        void router.replace({ name: 'portal-login', query: { redirect: currentPath } })
    }
})

const app = createApp(App)
app.directive('reveal', vReveal)
app.use(router).mount('#app')
