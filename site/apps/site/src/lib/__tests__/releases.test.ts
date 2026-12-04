import { describe, expect, it } from 'vitest';

import {
  compareVersions,
  loadReleaseHistory,
  parseReleaseFeed,
  parseWorkspaceVersion,
  renderNotes,
  workspaceVersion,
} from '../releases.ts';

const feed = [
  { tag_name: 'v0.1.9', published_at: '2026-12-04T13:00:00Z', body: '## Features\n\n- **New.** `x`', html_url: 'https://example.test/v0.1.9' },
  { tag_name: 'v0.1.10', published_at: '2026-12-20T09:00:00Z', body: 'ten', html_url: 'https://example.test/v0.1.10' },
  { tag_name: 'v0.2.0-rc.1', published_at: '2026-12-21T09:00:00Z', body: 'rc', prerelease: true },
  { tag_name: 'v0.1.11', published_at: '2026-12-22T09:00:00Z', body: 'draft', draft: true },
  { tag_name: 'nightly', published_at: '2026-12-23T09:00:00Z', body: 'not a version' },
];

const respond = (body: unknown, status = 200) =>
  (async () => new Response(JSON.stringify(body), { status })) as unknown as typeof fetch;

describe('workspace version', () => {
  it('reads [workspace.package] and no other table', () => {
    const manifest = '[package]\nversion = "9.9.9"\n\n[workspace.package]\nedition = "2021"\nversion = "0.1.9"\n\n[workspace.dependencies]\ntokio = { version = "1.44" }\n';
    expect(parseWorkspaceVersion(manifest)).toBe('0.1.9');
  });

  it('refuses a manifest without one', () => {
    expect(() => parseWorkspaceVersion('[package]\nversion = "1.0.0"\n')).toThrow(/workspace\.package/);
    expect(() => parseWorkspaceVersion('[workspace.package]\nedition = "2021"\n[x]\nversion = "1"\n')).toThrow(/no version/);
  });

  it('resolves against the real repository', () => {
    expect(workspaceVersion()).toMatch(/^\d+\.\d+\.\d+/);
  });
});

describe('release feed', () => {
  it('orders by version, not by text or by publication order', () => {
    expect(parseReleaseFeed(feed).map((r) => r.version)).toEqual(['0.1.10', '0.1.9']);
    expect(compareVersions('0.1.10', '0.1.9')).toBeGreaterThan(0);
    expect(compareVersions('0.2.0', '0.2.0-rc.1')).toBeGreaterThan(0);
  });

  it('drops drafts, prereleases and tags that are not versions', () => {
    const versions = parseReleaseFeed(feed).map((r) => r.version);
    for (const absent of ['0.2.0-rc.1', '0.1.11', 'nightly']) expect(versions).not.toContain(absent);
  });

  it('carries the date, notes and link of each release', () => {
    const release = parseReleaseFeed(feed).find((r) => r.version === '0.1.9');
    expect(release).toMatchObject({ date: '2026-12-04', url: 'https://example.test/v0.1.9' });
    expect(release?.notes).toContain('## Features');
  });

  it('reports an API error payload instead of treating it as empty', () => {
    expect(() => parseReleaseFeed({ message: 'API rate limit exceeded' })).toThrow(/rate limit/);
  });
});

describe('loading the history', () => {
  it('takes the current version from the newest published release', async () => {
    const history = await loadReleaseHistory({ fetchImpl: respond(feed), strict: true });
    expect(history.source).toBe('feed');
    expect(history.current).toEqual({ version: '0.1.10', date: '2026-12-20' });
    expect(history.releases).toHaveLength(2);
  });

  it('falls back to the Cargo.toml version when the feed is down and the build is not strict', async () => {
    const history = await loadReleaseHistory({ fetchImpl: respond({ message: 'nope' }, 503), strict: false });
    expect(history.source).toBe('workspace');
    expect(history.current).toEqual({ version: workspaceVersion(), date: null });
    expect(history.releases).toEqual([]);
  });

  it('fails a strict (CI) build rather than ship an empty history', async () => {
    await expect(loadReleaseHistory({ fetchImpl: respond([], 200), strict: true })).rejects.toThrow(/no published release/);
    await expect(loadReleaseHistory({ fetchImpl: respond({}, 403), strict: true })).rejects.toThrow(/HTTP 403/);
  });

  it('sends the token when there is one', async () => {
    let seen: string | null = 'unset';
    const spy = (async (_url: string, init?: RequestInit) => {
      seen = new Headers(init?.headers).get('authorization');
      return new Response(JSON.stringify(feed));
    }) as unknown as typeof fetch;
    await loadReleaseHistory({ fetchImpl: spy, strict: true, token: 'abc' });
    expect(seen).toBe('Bearer abc');
  });
});

describe('release notes rendering', () => {
  it('renders headings one level down, lists and paragraphs', () => {
    const html = renderNotes('## Features\n\n- **New recipe.** Uses `mx add`\n- Second\n\nA closing line\nthat wraps.');
    expect(html).toBe(
      [
        '<h3>Features</h3>',
        '<ul>',
        '<li><strong>New recipe.</strong> Uses <code>mx add</code></li>',
        '<li>Second</li>',
        '</ul>',
        '<p>A closing line that wraps.</p>',
      ].join('\n')
    );
  });

  it('joins a wrapped list item and escapes markup in the notes', () => {
    const html = renderNotes('- first line\n  continues <script>alert(1)</script>');
    expect(html).toContain('<li>first line continues &lt;script&gt;alert(1)&lt;/script&gt;</li>');
    expect(html).not.toContain('<script>');
  });

  it('cannot be made to break out of a link attribute', () => {
    const html = renderNotes('- [x](https://example.test/"onmouseover="alert(1)) and "quoted" text');
    // The quote must reach the page as an entity, inside the href value, so no
    // second attribute can start.
    expect(html).not.toMatch(/"\s*onmouseover\s*=/);
    expect(html).toContain('href="https://example.test/&quot;onmouseover=&quot;alert(1"');
    expect(html).toContain('&quot;quoted&quot;');
    expect(renderNotes('[ok](https://example.test/a?b=1&c=2)')).toBe(
      '<p><a href="https://example.test/a?b=1&amp;c=2">ok</a></p>'
    );
  });
});
