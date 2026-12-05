# Release notes

One file per release, named for the version without the leading `v`:
`release-notes/0.1.10.md`. The file is the body of the GitHub release, and
mechcrate.dev renders its releases page from the published releases, so this is
the only place release notes are written.

## Cutting a release

1. In one pull request: bump `[workspace.package] version` in `Cargo.toml`, run
   `cargo update --workspace --offline`, and add `release-notes/<version>.md`.
   CI fails the pull request when the crate version has no notes file.
2. Merge, then push an annotated tag `v<version>` on the merge commit.
3. `release.yml` creates the draft release with the notes from the file, builds
   every platform, publishes, opens the Homebrew tap pull request and redeploys
   mechcrate.dev. Nothing is edited by hand afterwards.

A prerelease (`0.1.10-rc.1`) may have a notes file. Without one the release
says "Automated release", so a rehearsal needs no notes.

## Writing the notes

Headings, bullet lists and paragraphs with inline markdown: the site renders
nothing else. Write for someone deciding whether to update: what changed for
them, and what they have to do, if anything.

## Correcting published notes

Change the file in a pull request, then after it merges:

```bash
gh release edit v<version> --repo unyform-ai/mech-crate-releases \
  --notes-file release-notes/<version>.md
gh workflow run site.yml --ref main
```

Releases before 0.1.9 have their notes on the
[releases page](https://github.com/unyform-ai/mech-crate-releases/releases) only.
