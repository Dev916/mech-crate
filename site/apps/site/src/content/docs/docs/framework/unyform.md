---
title: Remote blueprints
description: The optional Unyform integration. Organization-connected blueprints, and why nothing in mx depends on it.
sidebar:
  order: 9
---

Local blueprints are fully self-sufficient. Scaffolding, the router, the compose and
env conventions, `mx docs` and `mx doctor` need no account, no login, and no
network call. If you never read past this paragraph you lose nothing.

For teams that want organization-connected scaffolding, mx integrates with
[unyform](https://unyform.ai): `mx login` links your organization, and blueprints
generated from your connected repositories become available alongside the local
blueprints. That is the extent of it: an optional cloud *source of blueprints*, not a
dependency.

## The commands

```bash
mx login       # link your organization
mx whoami      # who you are logged in as
mx logout      # unlink
```

The same three also live under `mx unyform login | logout | whoami`.

Once linked, the remote blueprint verbs become useful:

```bash
mx blueprints pull <name>       # fetch a blueprint
mx blueprints versions <name>   # what versions exist
mx blueprints cache             # manage the local cache
mx blueprints apply <name>      # apply it to the current project
```

Pulled blueprints appear in `mx blueprints list` next to the local ones and are
applied by the same `mx add --blueprint <name>`, so nothing downstream of the blueprint
knows or cares where it came from.

`mx cc-plugin` installs or uninstalls the Unyform Claude Code plugin hooks. Also
optional, also inert if you skip it.

## Honest state

One defect on this path is open in the
[known-broken lane](https://github.com/Dev916/mech-crate/blob/main/tests/KNOWN_BROKEN.md),
with a red test asserting the fixed behaviour:

- **`mech-crate-9be`**: `mx blueprints apply <r> --fix` produces output identical to
  a plain apply, i.e. the advertised dependency-drift comparison is not happening.

It does not affect local blueprints. See [Testing](/docs/framework/testing/) for what
that lane is and why defects are published rather than hidden.

`mech-crate-rnj` used to sit beside it: the CLI client and the MCP server client
requested different `/v1/orgs/<segment>/recipes` paths (organization id versus
slug) against the same API. Both now address every org-scoped route by the
organization **slug**, the segment the Unyform gateway matches a signed-in
caller's memberships against, through one shared path helper. `mx login` records
the slug, and a credentials file written before that recovers it once from the
account endpoint.

## Related

- [Blueprints](/docs/framework/blueprints/): the local blueprints, and how to write one
- [Infra credentials](/docs/framework/infra-credentials/): a different kind of
  credential, kept in a different place
