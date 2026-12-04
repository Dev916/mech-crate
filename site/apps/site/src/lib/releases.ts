/**
 * Release history for the landing page and `/docs/project/releases/`.
 *
 * Nothing here is maintained by hand per release:
 *
 * - the **current version** is the newest published release, and when the
 *   release feed cannot be reached it is the `[workspace.package] version` in
 *   the repository's root `Cargo.toml`;
 * - the **history** is the GitHub Releases feed of `RELEASES_REPO`, read at
 *   build time: tag, publication date and the notes exactly as published.
 *
 * `release.yml` re-deploys the site after it publishes a release, so the site
 * picks a new version up without anyone editing a file.
 *
 * The feed is a network call, so it can fail. In CI that is a build failure: a
 * deploy must never replace a good releases page with an empty one. Outside CI
 * (a laptop, a container with no network) the build falls back to the version
 * from `Cargo.toml` with no history and says so on the page.
 */
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

import { defaultRepoRoot } from '../loaders/lib/sources.ts';
import { renderInline } from '../loaders/lib/known-broken.ts';

export const RELEASES_REPO = 'unyform-ai/mech-crate-releases';
export const RELEASES_URL = `https://github.com/${RELEASES_REPO}/releases`;
const RELEASES_API = `https://api.github.com/repos/${RELEASES_REPO}/releases?per_page=100`;

export interface Release {
  /** Without the leading `v`. */
  version: string;
  /** Publication date, `YYYY-MM-DD`. */
  date: string;
  /** The published notes, as markdown. */
  notes: string;
  /** The release's page on GitHub. */
  url: string;
}

export interface ReleaseHistory {
  /** The version the site presents as current. */
  current: { version: string; date: string | null };
  /** Newest first. Empty when the feed could not be read outside CI. */
  releases: Release[];
  /** Where the data came from; `workspace` means the feed was unreachable. */
  source: 'feed' | 'workspace';
}

/** `[workspace.package] version` from a root `Cargo.toml`. */
export function parseWorkspaceVersion(manifest: string): string {
  const start = manifest.indexOf('[workspace.package]');
  if (start === -1) throw new Error('Cargo.toml has no [workspace.package] table');
  const rest = manifest.slice(start + '[workspace.package]'.length);
  const nextTable = rest.search(/^\[/m);
  const table = nextTable === -1 ? rest : rest.slice(0, nextTable);
  const match = /^version\s*=\s*"([^"]+)"/m.exec(table);
  if (!match?.[1]) throw new Error('Cargo.toml [workspace.package] has no version');
  return match[1];
}

/** The version this checkout builds. */
export function workspaceVersion(repoRoot: string = defaultRepoRoot()): string {
  return parseWorkspaceVersion(readFileSync(join(repoRoot, 'Cargo.toml'), 'utf8'));
}

/** Numeric comparison of dotted versions; a prerelease sorts before its release. */
export function compareVersions(a: string, b: string): number {
  const [coreA = '', preA] = a.split('-', 2);
  const [coreB = '', preB] = b.split('-', 2);
  const partsA = coreA.split('.').map(Number);
  const partsB = coreB.split('.').map(Number);
  for (let i = 0; i < Math.max(partsA.length, partsB.length); i += 1) {
    const diff = (partsA[i] ?? 0) - (partsB[i] ?? 0);
    if (diff !== 0) return diff;
  }
  if (preA === preB) return 0;
  if (preA === undefined) return 1;
  if (preB === undefined) return -1;
  return preA.localeCompare(preB);
}

/**
 * Turn the Releases API payload into the history: published, stable releases
 * only, newest version first.
 */
export function parseReleaseFeed(payload: unknown): Release[] {
  if (!Array.isArray(payload)) {
    const message =
      payload && typeof payload === 'object' && 'message' in payload ? String(payload.message) : 'not a list';
    throw new Error(`unexpected releases payload: ${message}`);
  }

  const releases: Release[] = [];
  for (const entry of payload as Record<string, unknown>[]) {
    const tag = typeof entry.tag_name === 'string' ? entry.tag_name : '';
    const published = typeof entry.published_at === 'string' ? entry.published_at : '';
    if (entry.draft === true || entry.prerelease === true) continue;
    if (!/^v\d+\.\d+\.\d+$/.test(tag) || published.length < 10) continue;
    releases.push({
      version: tag.slice(1),
      date: published.slice(0, 10),
      notes: typeof entry.body === 'string' ? entry.body : '',
      url: typeof entry.html_url === 'string' ? entry.html_url : `${RELEASES_URL}/tag/${tag}`,
    });
  }
  return releases.sort((a, b) => compareVersions(b.version, a.version));
}

/**
 * Render release notes to HTML: headings, bullet lists and paragraphs, with
 * `renderInline` for the inline layer. Release notes use nothing else, and the
 * inline renderer escapes HTML, so a note cannot inject markup. Headings are
 * demoted so they nest under the page's per-release `<h2>`.
 */
export function renderNotes(markdown: string): string {
  const out: string[] = [];
  let paragraph: string[] = [];
  let listOpen = false;

  const closeParagraph = () => {
    if (paragraph.length > 0) out.push(`<p>${renderInline(paragraph.join(' '))}</p>`);
    paragraph = [];
  };
  const closeList = () => {
    if (listOpen) out.push('</ul>');
    listOpen = false;
  };

  for (const raw of markdown.replace(/\r\n?/g, '\n').split('\n')) {
    const line = raw.trimEnd();
    const heading = /^(#{1,6})\s+(.*)$/.exec(line);
    const item = /^\s*[-*]\s+(.*)$/.exec(line);

    if (heading) {
      closeParagraph();
      closeList();
      const level = Math.min((heading[1] ?? '#').length + 1, 6);
      out.push(`<h${level}>${renderInline(heading[2] ?? '')}</h${level}>`);
    } else if (item) {
      closeParagraph();
      if (!listOpen) out.push('<ul>');
      listOpen = true;
      out.push(`<li>${renderInline(item[1] ?? '')}</li>`);
    } else if (line.trim() === '') {
      closeParagraph();
      closeList();
    } else if (listOpen && /^\s+\S/.test(raw)) {
      // A wrapped continuation of the previous list item.
      const last = out.pop() ?? '<li></li>';
      out.push(last.replace(/<\/li>$/, ` ${renderInline(line.trim())}</li>`));
    } else {
      closeList();
      paragraph.push(line.trim());
    }
  }
  closeParagraph();
  closeList();
  return out.join('\n');
}

export interface LoadOptions {
  fetchImpl?: typeof fetch;
  /** Fail instead of falling back when the feed cannot be read. */
  strict?: boolean;
  token?: string;
  repoRoot?: string;
}

/** Build the history from the release feed, or from `Cargo.toml` alone. */
export async function loadReleaseHistory(options: LoadOptions = {}): Promise<ReleaseHistory> {
  const fetchImpl = options.fetchImpl ?? fetch;
  const strict = options.strict ?? Boolean(process.env.CI);
  const token = options.token ?? process.env.RELEASES_API_TOKEN ?? process.env.GITHUB_TOKEN ?? '';

  try {
    const response = await fetchImpl(RELEASES_API, {
      headers: {
        Accept: 'application/vnd.github+json',
        'User-Agent': 'mechcrate-site-build',
        ...(token ? { Authorization: `Bearer ${token}` } : {}),
      },
      signal: AbortSignal.timeout(15_000),
    });
    if (!response.ok) throw new Error(`HTTP ${response.status} from the releases feed`);
    const releases = parseReleaseFeed(await response.json());
    const newest = releases[0];
    if (!newest) throw new Error('the releases feed lists no published release');
    return { current: { version: newest.version, date: newest.date }, releases, source: 'feed' };
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    if (strict) {
      throw new Error(
        `cannot read the release feed (${RELEASES_API}): ${reason}. ` +
          'In CI this stops the build so a deploy never ships an empty releases page.'
      );
    }
    console.warn(`[releases] feed unavailable (${reason}); using the Cargo.toml version, no history`);
    return {
      current: { version: workspaceVersion(options.repoRoot), date: null },
      releases: [],
      source: 'workspace',
    };
  }
}

let cached: Promise<ReleaseHistory> | undefined;

/** One feed read per build, shared by every page that asks. */
export function releaseHistory(): Promise<ReleaseHistory> {
  cached ??= loadReleaseHistory();
  return cached;
}
