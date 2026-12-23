# Design

## Context

`CHANGELOG.md` currently records the ETHOS 0.2.0 pin move under `Unreleased`, while the five completed Changes are archived under `openspec/changes/archive/2026-12-23-*`. The user asked for those five archived Changes to be recorded in the changelog.

## Goals / Non-Goals

**Goals**

- Name all five archived OpenSpec Changes in `CHANGELOG.md` under `Unreleased`.

**Non-Goals**

- No product behavior, release, or documentation changes outside the changelog.

## Decisions

### D1. One `Changed` bullet listing the five archived Changes

Keep a Changelog's standard `Changed` category is used under `Unreleased`. One bullet lists all five Change ids so the mapping is explicit without duplicating the `0.1.0` release notes.

## Risks / Trade-offs

- [Future Changes add more archived records] → each change to this record is made under its own OpenSpec Change.

## Migration Plan

Revert the changelog entry if the record needs correction.
