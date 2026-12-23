import { httpRequest } from '../../http/client'
import type { AnnouncementView, PublishedAnnouncementView, SaveAnnouncementReq } from '../models'

const BASE = '/api/v1/announcements'

export const announcementApi = {
    /** 首页用，只有面向所有人的公告 */
    listPublic: () =>
        httpRequest<PublishedAnnouncementView[]>('/api/v1/public/announcements', { skipAuth: true }),
    /** 用户中心用，包括只给登录用户看的 */
    listMine: () => httpRequest<PublishedAnnouncementView[]>('/api/v1/portal/announcements'),

    list: () => httpRequest<AnnouncementView[]>(BASE),
    create: (req: SaveAnnouncementReq) =>
        httpRequest<AnnouncementView>(BASE, { method: 'POST', body: JSON.stringify(req) }),
    update: (id: number, req: SaveAnnouncementReq) =>
        httpRequest<AnnouncementView>(`${BASE}/${id}`, { method: 'PUT', body: JSON.stringify(req) }),
    remove: (id: number) => httpRequest<{ deleted: boolean }>(`${BASE}/${id}`, { method: 'DELETE' }),
}
