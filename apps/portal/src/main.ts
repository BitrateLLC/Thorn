import '@thorn/ui/theme'
import { addMessages } from '@thorn/i18n'
import { isAdminPath } from '@thorn/shared/navigation'
import { startApp } from '@thorn/shared/startApp'
import { homeEn, homeZh } from './i18n/home'
import { portalEn, portalZh } from './i18n/portal'
import { vReveal } from './reveal'
import { guard, nextPages, routes } from './router'

addMessages({ ...homeZh, ...portalZh }, { ...homeEn, ...portalEn })

startApp({
    routes,
    guard,
    nextPages,
    owns: (path) => !isAdminPath(path),
    loginPath: '/login',
    signingIn: (path) => path === '/login' || path === '/register',
    setup: (app) => app.directive('reveal', vReveal),
})
