# 0004 – Local AI as coordinator, organizing always works without AI

- Status: accepted
- Date: 2026-12-10

## Context

The AI should act like another coordinating member of the household. External AI services are ruled out because of the sensitive data. Devices differ widely in performance.

## Decision

- Local models only (llama.cpp, whisper.cpp), behind a pluggable interface (`crates/ai`).
- Default: a small model (1–4 B parameters, depending on the device) on every device; stronger devices can add a larger model.
- Order of implementation: (1) every device has a small AI, (2) only one device has AI and takes over the AI jobs of the others, (3) later, no AI at all, in which case people take over the coordinator tasks.
- Calendar, tasks and reminders always work without AI.

## Consequences

- Devices with 2 GB RAM take part without their own AI.
- Models are downloaded on demand, not shipped with the app.
