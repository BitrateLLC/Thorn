import { httpRequest } from './client'
import type {
    GiftCardState,
    GiftCardView,
    GiftPage,
    GiftPreviewView,
    GiftUseView,
    GiftView,
    IssuedGiftsView,
    MyGiftsView,
    SaveGiftReq,
} from './models'

const send = <T>(method: string, url: string, body?: unknown) =>
    httpRequest<T>(url, { method, body: body === undefined ? undefined : JSON.stringify(body) })

/** 管理端 */
export const giftApi = {
    list: () => httpRequest<GiftView[]>('/api/v1/gifts'),
    create: (req: SaveGiftReq) => send<IssuedGiftsView>('POST', '/api/v1/gifts', req),
    update: (id: number, req: SaveGiftReq) => send<GiftView>('PUT', `/api/v1/gifts/${id}`, req),
    remove: (id: number) => send<{ deleted: boolean }>('DELETE', `/api/v1/gifts/${id}`),
    /** 再生成一些一人一码的卡 */
    issue: (id: number, count: number) => send<IssuedGiftsView>('POST', `/api/v1/gifts/${id}/cards`, { count }),
    cards: (id: number, page: number, state: GiftCardState | '') =>
        httpRequest<GiftPage<GiftCardView>>(`/api/v1/gifts/${id}/cards?page=${page}&state=${state}`),
    uses: (id: number, page: number) => httpRequest<GiftPage<GiftUseView>>(`/api/v1/gifts/${id}/uses?page=${page}`),
    voidCard: (id: number, cardId: number) => send<GiftCardView>('POST', `/api/v1/gifts/${id}/cards/${cardId}/void`),
    /** 用完整卡密查是哪一张 */
    lookup: (code: string) =>
        send<{ gift: GiftView; card: GiftCardView | null }>('POST', '/api/v1/gifts/lookup', { code }),
}

/** 用户中心 */
export const myGiftApi = {
    mine: () => httpRequest<MyGiftsView>('/api/v1/portal/gifts'),
    preview: (code: string) => send<GiftPreviewView>('POST', '/api/v1/portal/gifts/preview', { code }),
    redeem: (code: string, target?: string) => send<unknown>('POST', '/api/v1/portal/gifts/redeem', { code, target }),
}
