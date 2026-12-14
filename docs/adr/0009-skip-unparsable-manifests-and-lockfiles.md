---
status: accepted
date: 2026-12-12
applies-to: [crates/toolchain-common/**, toolchains/**]
---

# Skip manifests and lockfiles that can't be parsed

## Context

moon calls a toolchain's `parse_lock` and `parse_manifest` while it hashes tasks, fingerprints
dependency installs and focuses `docker prune` installs. It returns any error from them, so a file
that the plugin can't parse fails every task that hashes it, including tasks unrelated to the file.

[ADR-0008](0008-parse-other-tools-formats-leniently.md) skips entries that can't be parsed (rule 5)
and parses newer format versions with the newest one it supports (rule 9). Rule 8 still lets plugin
code return an error when a whole file can't be parsed, since the tool that owns it would fail too.
That reasoning doesn't hold for every failure:

- Parsers from other crates can reject files that their tool accepts. When this ADR was written,
  `package-lock-json-parser` required a top-level `name`, which npm 12 leaves out of fresh v4
  lockfiles, so every task in an npm 12 workspace failed.
- A new format, like Yarn 6's JSON `yarn.lock`, fails every task until the plugin ships a parser.

A manifest or lockfile only refines what moon hashes, so failing every task costs more than a less
exact hash. The .NET toolchain's `parse_manifest` already warned and returned an empty output when
MSBuild couldn't evaluate a project.

## Decision

1. A toolchain's `parse_lock` and `parse_manifest` MUST NOT return an error when the file can't be
   read or parsed. They MUST return a default output instead.
2. They MUST warn with `host_log!`, naming the file and the parser's error. Toolchains SHOULD use
   `toolchain_common::skip_unparsable_file`, which does both.
3. Where invalid files are expected, like test fixtures in Go's `testdata`, plugin code MAY log
   with `debug!` instead of warning, as ADR-0008 rule 8 allows.
4. Errors that aren't about the file, like an invalid toolchain config, MAY still be returned.

This narrows ADR-0008 rule 8 for these two functions. Other functions that parse files, like
`extend_project_graph` and `locate_dependencies_root`, still follow rule 8.

## Exceptions

- The .NET toolchain's `parse_manifest` warns and returns early itself when MSBuild can't evaluate
  a project (rules 1 and 2), instead of calling `skip_unparsable_file` (rule 2's SHOULD). The
  evaluation runs `dotnet`, so its failures aren't parse errors, and the warning names MSBuild.

## Consequences

- A file that can't be parsed no longer fails tasks. Tasks hash without its versions, and
  `docker prune` gets no package name from it, until it's fixed or the plugin supports it.
- Users see a warning for each file, so a less exact hash doesn't go unnoticed. moon caches these
  calls by input, so a file warns once per run and toolchain config, not once per task.
- moon doesn't need to skip lockfiles that fail to parse itself.
- Fixes for other crates' parsers still go upstream, but don't block users meanwhile.
