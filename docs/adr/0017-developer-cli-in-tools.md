# 0017: Developer CLI lives in `tools/viewdocs-dev`, not in `@viewdocs/node`

- Status: accepted
- Date: 2026-11-01
- Deciders: owner

## Context

`apps/cli` is a Phase 7 app (convention §1 forbids creating it earlier) and `@viewdocs/node` may depend on core only
(convention §6). A command-line harness is still needed now to render a document to PNG/SVG and print text
(architect §16, Phase 1: "CLI-style harness renders a docx to PNG") and to generate goldens.

## Decision

The harness is the workspace package `tools/viewdocs-dev` (private, never shipped). It composes core,
`@viewdocs/node` and an engine adapter like an app composition root would. `@viewdocs/node` keeps only Node adapters.

## Consequences

The harness is not a product surface; `apps/cli` is still designed in Phase 7.

## Compliance

dependency-cruiser rule `node-not-engine`.
