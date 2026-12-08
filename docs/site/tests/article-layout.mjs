import { expect, test } from 'bun:test';

export function registerArticleLayoutTests({ visit, withPage }) {
  test('on a narrow screen the page actions sit as far below the title as above the summary', () => withPage({ viewport: { width: 390, height: 844 } }, async page => {
    for (const path of ['/recipes/persisted-setting', '/reference/contract-grammar', '/learn/contract-for-humans']) {
      await visit(page, path);
      const gaps = await page.evaluate(() => {
        const box = element => element.getBoundingClientRect();
        const title = document.querySelector('[data-testid="page"] h1');
        const actions = document.querySelector('[data-testid="page-actions"]');
        const summary = title.parentElement.nextElementSibling;
        return {
          wrapped: box(actions).top >= box(title).bottom,
          above: Math.round(box(actions).top - box(title).bottom),
          below: Math.round(box(summary).top - box(actions).bottom),
        };
      });
      expect([path, gaps]).toEqual([path, { wrapped: true, above: 10, below: 10 }]);
    }
  }));

  test('the labels in the right rail start at the same x', () => withPage({}, async page => {
    await visit(page, '/modules');
    const rail = await page.evaluate(() => {
      const textLeft = element => { const range = document.createRange(); range.selectNodeContents(element); return Math.round(range.getBoundingClientRect().left); };
      const labels = [...document.querySelectorAll('nav[aria-label="Page"] *')].filter(element => !element.childElementCount && ['Is this helpful?', 'On this page'].includes(element.textContent));
      return labels.map(label => [label.textContent, textLeft(label) - textLeft(labels[0])]);
    });
    expect(rail).toEqual([['Is this helpful?', 0], ['On this page', 0]]);
  }));
}
