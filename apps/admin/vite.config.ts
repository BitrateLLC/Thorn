import { appConfig } from '@thorn/vite-config'
import { defineConfig } from 'vite'

export default defineConfig(({ command }) => appConfig(command, { port: 5174, devBase: '/admin/' }))
