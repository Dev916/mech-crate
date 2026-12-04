import { readFileSync } from 'node:fs';
import { join } from 'node:path';

import { describe, expect, it } from 'vitest';

import { LATEST_RELEASE, RELEASES } from '../../data/releases.ts';
import { defaultRepoRoot } from '../../loaders/lib/sources.ts';

/** `[workspace.package] version` from the repository's root Cargo.toml. */
function workspaceVersion(): string {
  const manifest = readFileSync(join(defaultRepoRoot(), 'Cargo.toml'), 'utf8');
  const section = manifest.slice(manifest.indexOf('[workspace.package]'));
  const match = /^version\s*=\s*"([^"]+)"/m.exec(section);
  if (!match?.[1]) throw new Error('no [workspace.package] version in Cargo.toml');
  return match[1];
}

describe('release history', () => {
  // The landing page prints LATEST_RELEASE.version as the current version. A
  // release that bumps Cargo.toml without adding its entry would leave the site
  // advertising the previous one, so that is a build failure, not a chore.
  it('leads with the version the workspace builds', () => {
    expect(LATEST_RELEASE.version).toBe(workspaceVersion());
  });

  it('is ordered newest first with no duplicates', () => {
    const key = (version: string) => version.split('.').map((part) => Number(part).toString().padStart(6, '0')).join('.');
    const versions = RELEASES.map((release) => release.version);
    expect(versions).toEqual([...versions].sort((a, b) => key(b).localeCompare(key(a))));
    expect(new Set(versions).size).toBe(versions.length);
  });

  it('gives every release a date, a summary and at least one highlight', () => {
    for (const release of RELEASES) {
      expect(release.date, release.version).toMatch(/^\d{4}-\d{2}-\d{2}$/);
      expect(release.summary.length, release.version).toBeGreaterThan(10);
      expect(release.highlights.length, release.version).toBeGreaterThan(0);
    }
  });
});
