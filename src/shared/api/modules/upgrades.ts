import { httpRequest } from '../../http/client'
import type { UpgradeOverview } from '../models'

export const upgradeApi = {
    get: () => httpRequest<UpgradeOverview>('/api/v1/upgrades'),
    /** 立即向 GitHub 查询一次最新版本 */
    check: () => httpRequest<UpgradeOverview>('/api/v1/upgrades/check', { method: 'POST' }),
    start: (machineIds: string[]) =>
        httpRequest<UpgradeOverview>('/api/v1/upgrades', {
            method: 'POST',
            body: JSON.stringify({ machine_ids: machineIds }),
        }),
}
