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
      const textBox = element => { const range = document.createRange(); range.selectNodeContents(element); return range.getBoundingClientRect(); };
      const labels = [...document.querySelectorAll('nav[aria-label="Page"] *')].filter(element => !element.childElementCount && ['Is this helpful?', 'On this page'].includes(element.textContent));
      return labels.map(label => [label.textContent, textBox(label).width > 0 && textBox(label).height > 0, Math.round(textBox(label).left - textBox(labels[0]).left)]);
    });
    expect(rail).toEqual([['Is this helpful?', true, 0], ['On this page', true, 0]]);
  }));

  for (const [path, width] of [['/reference/pitfalls/layout', 390], ['/learn/contract-for-agents/completion-criteria', 320]]) test(`at ${width}px each breadcrumb separator stays on the line of the crumb before it on ${path}`, () => withPage({ viewport: { width, height: 844 } }, async page => {
    await visit(page, path);
    const trail = await page.evaluate(() => {
      const nav = document.querySelector('[data-testid="breadcrumbs"]');
      const middle = box => (box.top + box.bottom) / 2;
      const crumbs = [...nav.firstElementChild.children].filter(element => element.dataset.testid !== 'crumb-current');
      const homeIcon = nav.querySelector('img').getBoundingClientRect();
      return {
        homeIconOpensHome: document.elementFromPoint(homeIcon.left + homeIcon.width / 2, homeIcon.top + homeIcon.height / 2).closest('a')?.getAttribute('href') === '/',
        wraps: nav.getBoundingClientRect().height > 40,
        overflows: nav.firstElementChild.scrollWidth > nav.firstElementChild.clientWidth,
        separators: crumbs.map(crumb => {
          const title = crumb.querySelector('[data-testid^="crumb-"]');
          const separator = crumb.lastElementChild.getBoundingClientRect();
          return [title.textContent, separator.width > 0 && Math.abs(middle([...title.getClientRects()].at(-1)) - middle(separator)) < 8];
        }),
      };
    });
    expect(trail).toEqual({ homeIconOpensHome: true, wraps: true, overflows: false, separators: trail.separators.map(([title]) => [title, true]) });
    expect(trail.separators.length).toBeGreaterThan(1);
  }));
}
