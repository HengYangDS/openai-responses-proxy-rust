---
subject: openai-responses-proxy-rust:documentation
role: index
state: canonical
relations:
  part_of: ../README.md
---

# Documentation

Start with the project README for the product purpose and workspace overview. The remaining pages own architecture, durable decisions, governance, installation, and reference material.

| Domain       | Document                                   | Owns                                                         |
| ------------ | ------------------------------------------ | ------------------------------------------------------------ |
| Overview     | [Project README](../README.md)             | Product purpose and workspace overview.                      |
| Architecture | [Architecture](architecture/README.md)     | System boundaries, crates, and distribution model.           |
| Decisions    | [Decisions](decisions/README.md)           | Durable rulings and the reasons behind them.                 |
| Governance   | [Governance](governance/README.md)         | Release refs, proof gates, and layout rules.                 |
| Install      | [Install](guides/install.md)               | Download verification, extraction, PATH setup, and boundary. |
| Use          | [Connect a client](guides/client-route.md) | Base-URL routing, port selection, and listener verification. |
| Reference    | [Reference](reference/README.md)           | CLI, configuration, compatibility, and release artifacts.    |
| Contribution | [CONTRIBUTING](../CONTRIBUTING.md)         | Change and verification workflow.                            |
| History      | [Changelog](../CHANGELOG.md)               | Published release history.                                   |

Source, tests, `VERSION`, and native release evidence remain the authoritative owners of current facts; prose explains and routes.
