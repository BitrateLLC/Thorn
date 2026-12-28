/// <reference path="./novnc.d.ts" />
import RFB from '@novnc/novnc'

const SHIFT = 0xffe1
const RETURN = 0xff0d
const TAB = 0xff09
/** 美式键盘上要按住 Shift 的字符 */
const SHIFTED = /[A-Z~!@#$%^&*()_+{}|:"<>?]/

export const canType = (text: string) => /^[\x20-\x7e\t\r\n]*$/.test(text)

/** 把文字一个个敲进去：控制台没有剪贴板 */
export async function typeText(rfb: RFB, text: string) {
    for (const char of text.replaceAll('\r\n', '\n')) {
        const key = char === '\n' || char === '\r' ? RETURN : char === '\t' ? TAB : char.charCodeAt(0)
        const shift = SHIFTED.test(char)
        if (shift) rfb.sendKey(SHIFT, 'ShiftLeft', true)
        rfb.sendKey(key, null)
        if (shift) rfb.sendKey(SHIFT, 'ShiftLeft', false)
        // 太快了虚拟机会漏掉
        await new Promise((resolve) => window.setTimeout(resolve, 12))
    }
}

export { RFB }
