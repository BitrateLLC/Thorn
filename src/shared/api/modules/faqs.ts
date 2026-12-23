import { httpRequest } from '../../http/client'
import type { FaqView, PublicFaqView, SaveFaqReq } from '../models'

const BASE = '/api/v1/faqs'

export const faqApi = {
    /** 首页用，不需要登录 */
    listPublic: () => httpRequest<PublicFaqView[]>('/api/v1/public/faqs', { skipAuth: true }),

    list: () => httpRequest<FaqView[]>(BASE),
    create: (req: SaveFaqReq) => httpRequest<FaqView>(BASE, { method: 'POST', body: JSON.stringify(req) }),
    update: (id: number, req: SaveFaqReq) =>
        httpRequest<FaqView>(`${BASE}/${id}`, { method: 'PUT', body: JSON.stringify(req) }),
    /** 传入全部问题的 id，按新的顺序 */
    reorder: (ids: number[]) =>
        httpRequest<FaqView[]>(`${BASE}/order`, { method: 'PUT', body: JSON.stringify({ ids }) }),
    remove: (id: number) => httpRequest<{ deleted: boolean }>(`${BASE}/${id}`, { method: 'DELETE' }),
}
