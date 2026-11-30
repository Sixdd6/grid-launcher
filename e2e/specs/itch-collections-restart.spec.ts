import { COLS, coverTags, itchCard, LOGIN_TIMEOUT, openItch, startApp, testId, waitItchTitles, waitText } from '../helpers/itch.js';

/**
 * Stage `itch-collections`, second spec: the app starts again on what
 * `itch-collections` left (an API key, Show games you don't own on, Paper
 * Kite installed). The switch is remembered (`[ui] itch_show_unowned`):
 * Cozy picks opens from its rail row with Glass Harbor still shown, and
 * Paper Kite is still in itch.io › Installed.
 */
describe('itch-collections-restart', () => {
  before(async () => {
    await startApp();
  });

  it('Show games you don’t own is still on after a restart', async () => {
    const pill = await $('button=Library');
    if (await pill.isExisting()) await pill.click();
    const row = $(testId(`library-rail-itch-collection-${COLS.cozy.id}`));
    await row.waitForExist({ timeout: LOGIN_TIMEOUT, timeoutMsg: 'Cozy picks never showed under Collections' });
    await row.click();
    await waitText('library-title', /^Cozy picks\s*· itch\.io collection$/);
    await expect($(testId('itch-show-unowned'))).toBeSelected();
    await waitText('library-count', /^4 games · 1 you don’t own · updated /, LOGIN_TIMEOUT);
    await waitItchTitles(['Glass Harbor', 'Lantern Drift', 'Paper Kite', 'Tin Lighthouse']);
    expect(await coverTags((await itchCard('Glass Harbor')).badge)).toContain('NOT OWNED');
    expect(await coverTags((await itchCard('Paper Kite')).badge)).not.toContain('FREE');
  });

  it('Paper Kite is still in itch.io › Installed', async () => {
    await openItch('installed');
    await waitItchTitles(['Paper Kite']);
  });
});
