// e2e-app-args:
import { APP_START_TIMEOUT } from '../helpers/env.js';
import { connectRomm } from '../helpers/romm.js';

const testId = (id: string) => `[data-testid="${id}"]`;

/**
 * Stage `tv-romm-collections`, part A: a desktop start on the seeded fresh
 * profile connects RomM through the welcome, so part B opens TV mode with
 * RomM connected and its collections to list.
 */
describe('tv-romm-collections (a): connect RomM', () => {
  it('connects RomM and lists its collections', async () => {
    await connectRomm();
    await $(testId('library-rail-romm-collections')).waitForExist({
      timeout: APP_START_TIMEOUT,
      timeoutMsg: 'the Collections row never showed after connecting',
    });
  });
});
