import { expect, test } from 'bun:test';

export function registerArticleLayoutTests({ visit, withPage }) {
  test('on a narrow screen the page actions sit as far below the title as above the summary', () => withPage({ viewport: { width: 390, height: 844 } }, async page => {
    for (const path of ['/recipes/persisted-setting', '/reference/contract-grammar', '/learn/contract-for-humans']) {
      await visit(page, path);
      const gaps = await page.evaluate(() => {
        const box = element => element.getBoundingClientRect();
        const title = document.querySelector('[data-testid="page"] h1');
        const actions = document.querySelector('[data-testid="page-actions"]');
        const summary = document.querySelector('[data-testid="page-summary"]');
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

  test('every highlighted code token reaches 4.5:1 against its code block', async () => {
    for (const colorScheme of ['light', 'dark']) await withPage({ colorScheme }, async page => {
      for (const path of ['/start', '/reference/developer/generate-typescript-data-source-types']) {
        await visit(page, path, false);
        const lowest = await page.evaluate(() => {
          const rgb = value => value.match(/[\d.]+/g).slice(0, 3).map(Number);
          const luminance = ([r, g, b]) => [r, g, b].map(v => v / 255).map(v => v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4).reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
          const backdrop = element => {
            for (let node = element; node; node = node.parentElement) {
              const color = getComputedStyle(node).backgroundColor;
              if (!/rgba\(.*, 0\)$/.test(color) && color !== 'transparent') return color;
            }
            return 'rgb(255, 255, 255)';
          };
          let worst = [Infinity, ''];
          let measured = 0;
          for (const token of document.querySelectorAll('span[style*="light-dark("]')) {
            if (!token.textContent.trim()) continue;
            measured += 1;
            const [a, b] = [luminance(rgb(getComputedStyle(token).color)), luminance(rgb(backdrop(token)))].sort((x, y) => y - x);
            const ratio = (a + 0.05) / (b + 0.05);
            if (ratio < worst[0]) worst = [ratio, getComputedStyle(token).color];
          }
          return [...worst, measured];
        });
        expect([colorScheme, path, lowest[2] > 0, lowest[0] >= 4.5, /^rgb/.test(lowest[1])]).toEqual([colorScheme, path, true, true, true]);
      }
    });
  });

  test('setup and article tabs preserve keyboard focus, wire tabpanel ARIA, and copy runnable commands', () => withPage({}, async page => {
    await page.addInitScript(() => {
      window.clipboardWrites = [];
      Object.defineProperty(navigator, 'clipboard', {
        configurable: true,
        value: { writeText: text => { window.clipboardWrites.push(text); return Promise.resolve(); } },
      });
    });
    await visit(page, '/');
    const cliTab = page.getByTestId('setup-tab-cli');
    await cliTab.focus();
    await page.keyboard.press('Enter');
    const afterCli = await page.evaluate(() => {
      const tab = document.querySelector('[data-testid="setup-tab-cli"]');
      const panel = document.querySelector('[role="tabpanel"][aria-labelledby="setup-tab-cli"]');
      return {
        tablistBackground: getComputedStyle(tab.parentElement).backgroundColor,
        focused: document.activeElement === tab,
        selected: tab.getAttribute('aria-selected'),
        panelRole: panel?.getAttribute('role'),
        labelledBy: panel?.getAttribute('aria-labelledby'),
        panelVisible: panel ? getComputedStyle(panel).display !== 'none' : false,
      };
    });
    expect(afterCli).toEqual({
      tablistBackground: 'rgba(0, 0, 0, 0)',
      focused: true,
      selected: 'true',
      panelRole: 'tabpanel',
      labelledBy: 'setup-tab-cli',
      panelVisible: true,
    });

    await page.getByTestId('setup').getByTestId('copy').click();
    await page.waitForFunction(() => window.clipboardWrites.length === 1);
    const cliCopied = await page.evaluate(() => window.clipboardWrites[0]);
    const cliLines = cliCopied.split('\n');
    expect(cliLines[0]).toContain('cd exact');
    expect(cliLines[1]).toBe('bun scripts/exact.mjs setup');
    expect(cliLines[2]).toContain('cd ../hello');
    expect(cliLines.indexOf('bun exact.mjs test web')).toBeLessThan(cliLines.indexOf('bun exact.mjs web'));

    await cliTab.focus();
    await page.keyboard.press('ArrowRight');
    const afterArrow = await page.evaluate(() => ({
      activeId: document.activeElement?.id,
      selected: document.getElementById('setup-tab-platforms')?.getAttribute('aria-selected'),
      panelVisible: getComputedStyle(document.getElementById('setup-panel-platforms')).display !== 'none',
    }));
    expect(afterArrow).toEqual({ activeId: 'setup-tab-platforms', selected: 'true', panelVisible: true });

    await page.getByTestId('setup').getByTestId('copy').click();
    await page.waitForFunction(() => window.clipboardWrites.length === 2);
    const platformsCopied = await page.evaluate(() => window.clipboardWrites[1]);
    expect(platformsCopied).toContain('bun exact.mjs ios --run');
    expect(platformsCopied).toContain('bun exact.mjs mac --run');

    await visit(page, '/_components');
    const iosTab = page.getByTestId('tab-tabs-0-1');
    await iosTab.focus();
    await page.keyboard.press('Enter');
    const articleTab = await page.evaluate(() => {
      const tab = document.querySelector('[data-testid="tab-tabs-0-1"]');
      return { focused: document.activeElement === tab, selected: tab.getAttribute('aria-selected') };
    });
    expect(articleTab).toEqual({ focused: true, selected: 'true' });

    await visit(page, '/start');
    const promptCopy = page.getByTestId('agent-prompt-copy');
    await promptCopy.focus();
    await page.evaluate(() => { window.promptCopyEl = document.querySelector('[data-testid="agent-prompt-copy"]'); });
    await page.keyboard.press('Enter');
    await page.waitForFunction(() => document.querySelector('[data-testid="agent-prompt-copy"]')?.textContent.trim() === 'Copied');
    const copiedState = await page.evaluate(() => {
      const btn = document.querySelector('[data-testid="agent-prompt-copy"]');
      return { sameNode: btn === window.promptCopyEl, focused: document.activeElement === btn };
    });
    expect(copiedState).toEqual({ sameNode: true, focused: true });
    await page.waitForFunction(() => document.querySelector('[data-testid="agent-prompt-copy"]')?.textContent.trim() === 'Copy prompt', null, { timeout: 4000 });
    const resetState = await page.evaluate(() => {
      const btn = document.querySelector('[data-testid="agent-prompt-copy"]');
      return { sameNode: btn === window.promptCopyEl, focused: document.activeElement === btn };
    });
    expect(resetState).toEqual({ sameNode: true, focused: true });
  }));

  test('prerendered home illustrations respect prefers-reduced-motion without JavaScript', () => withPage({ reducedMotion: 'reduce', javaScriptEnabled: false }, async page => {
    await visit(page, '/', false);
    const animated = await page.evaluate(() =>
      [...document.querySelectorAll('[data-testid="hero-grid"] *, [data-testid="principles"] svg *')]
        .map(el => getComputedStyle(el).animationName)
        .filter(name => name && name !== 'none'),
    );
    expect(animated).toEqual([]);
  }));

  test('ordered-list markers meet WCAG AA 4.5:1 contrast in light and dark', async () => {
    for (const colorScheme of ['light', 'dark']) await withPage({ colorScheme }, async page => {
      await visit(page, '/start');
      const ratio = await page.evaluate(() => {
        const channel = v => (v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
        const lum = css => { const [r, g, b] = css.match(/[\d.]+/g).map(Number); return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b); };
        const backdrop = el => {
          for (let n = el; n; n = n.parentElement) {
            const bg = getComputedStyle(n).backgroundColor;
            if (bg !== 'transparent' && !/^rgba\(.*,\s*0\)$/.test(bg)) return bg;
          }
          return 'rgb(255, 255, 255)';
        };
        const marker = [...document.querySelectorAll('[data-testid="page"] *')].find(el => !el.childElementCount && el.textContent.trim() === '1.');
        if (!marker) return 0;
        const [high, low] = [lum(getComputedStyle(marker).color), lum(backdrop(marker))].sort((a, b) => b - a);
        return Math.round(((high + 0.05) / (low + 0.05)) * 100) / 100;
      });
      expect([colorScheme, ratio >= 4.5]).toEqual([colorScheme, true]);
    });
  });
}
