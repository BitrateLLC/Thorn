import '@thorn/ui/theme'
import { addMessages } from '@thorn/i18n'
import { isAdminPath } from '@thorn/shared/navigation'
import { startApp } from '@thorn/shared/startApp'
import { adminEn, adminZh } from './i18n'
import { guard, nextPages, routes } from './router'

addMessages(adminZh, adminEn)

startApp({
    routes,
    guard,
    nextPages,
    owns: isAdminPath,
    loginPath: '/admin/login',
    signingIn: (path) => path === '/admin/login',
})
