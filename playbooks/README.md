# geors deployment playbooks

Agentic memory for standing up a self-hosted geors instance on **donatello** (10.0.0.242),
serving the Vancouver/BC–Alberta–WA–OR–CA footprint described in `02-requirements-map.md`.

Repo: `/home/robchartier/geo/geors` on donatello. Fork `nothingmn/geors` of `Fanna1119/geors`.
As of 2026-12-21 the fork sits exactly on upstream `main` (d47fdc1, pushed 2026-10-23); no local commits.

## State

- **Recon: done.** See `01-recon.md`.
- **Requirements: amended 2026-12-21.** Contact details, opening hours and brand must be kept,
  returned and (for brand) searchable on every location — a fork change before deployment.
  Field list and change scope: `02-requirements-map.md`.
- **Design: proposed, not agreed.** See `03-deployment-design.md`. Nothing is built, pulled or started yet.
- **Runbook: stub.** See `04-operations-runbook.md`; fill in with real output as each step is executed.

## Index

| File | What it answers |
|---|---|
| `01-recon.md` | What geors is, how it works, API surface, build and runtime facts |
| `02-requirements-map.md` | The 23 requirements vs what the code actually does today, with gaps named |
| `03-deployment-design.md` | Proposed compose stack, volumes, ports, data plan, update schedule, open decisions |
| `04-operations-runbook.md` | Commands and checks, to be written from real runs |

## Rules for the next agent

- Do not treat `03` as approved. Rob locks the plan before anything is built, pulled, or started.
- Every claim in these files came from reading the repo at `d47fdc1` or from a live check on
  donatello; estimates are labelled **estimate**. Replace an estimate with a measurement when you
  have one, and say which.
- Facts that change (port, volume path, source names) belong here, not in chat.
