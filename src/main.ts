import { createApp } from 'vue'
import './style.css'
import App from './App.vue'
import { clearAuthState } from './composables/useAuth'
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

createApp(App).use(router).mount('#app')
