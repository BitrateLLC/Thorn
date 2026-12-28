declare module '@novnc/novnc' {
    /** 只写用到的部分，全部见 node_modules/@novnc/novnc/docs/API.md */
    export default class RFB extends EventTarget {
        constructor(target: HTMLElement, url: string, options?: { credentials?: { password?: string } })
        scaleViewport: boolean
        background: string
        focus(options?: FocusOptions): void
        disconnect(): void
        sendCtrlAltDel(): void
        /** 不给 down 时按下再松开 */
        sendKey(keysym: number, code: string | null, down?: boolean): void
    }
}
