import { expect, test } from 'bun:test';

export function registerFragmentLinkTests({ visit, withPage }) {
  test('a deep page resolves and follows its table-of-contents and permalink links with a query', () => withPage({}, async page => {
    const start = '/reference/developer/generate-typescript-data-source-types?utm=x';
    await visit(page, start);
    const toc = page.getByTestId('toc').getByRole('link', { name: 'Notifications', exact: true });
    const permalink = page.getByTestId('h-push').locator('..').getByRole('link', { name: 'Link to this section' });
    expect(await toc.evaluate(a => [a.getAttribute('href'), a.dataset.exactHref])).toEqual([`${start}#notifications`, '#notifications']);
    expect(await permalink.evaluate(a => [a.getAttribute('href'), a.dataset.exactHref])).toEqual([`${start}#push`, '#push']);
    await page.evaluate(() => { globalThis.sameDoc = true; });
    const inView = id => page.waitForFunction(testId => {
      const box = document.querySelector(`[data-testid="${testId}"]`).getBoundingClientRect();
      return box.top >= 0 && box.bottom <= innerHeight;
    }, id);
    await toc.click();
    await inView('h-notifications');
    expect(await page.evaluate(() => [globalThis.sameDoc, location.pathname + location.search + location.hash])).toEqual([true, `${start}#notifications`]);
    await permalink.click();
    await inView('h-push');
    expect(await page.evaluate(() => [globalThis.sameDoc, location.pathname + location.search + location.hash])).toEqual([true, `${start}#push`]);
    await page.goBack();
    await page.waitForFunction(() => location.hash === '#notifications');
    await page.goBack();
    await page.waitForFunction(() => location.hash === '');
    expect(await page.evaluate(() => [globalThis.sameDoc, location.pathname + location.search + location.hash])).toEqual([true, start]);
  }));
}
