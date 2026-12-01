# Structurizr's own test workspaces

These files are copied unchanged from the Structurizr project
(https://github.com/structurizr/structurizr, v6.2.4), which is licensed under the Apache
License 2.0. They test that ArchHiero reads workspaces Structurizr and its older versions
wrote.

| File | Copied from |
| --- | --- |
| `big-bank-plc.json` | `structurizr-export/src/test/resources/big-bank-plc.json` |
| `amazon-web-services.json` | `structurizr-export/src/test/resources/amazon-web-services.json` |
| `groups.json` | `structurizr-export/src/test/resources/groups.json` |
| `spring-petclinic.json` | `structurizr-dsl/src/test/resources/dsl/spring-petclinic/workspace.json` |
| `extend.json` | `structurizr-dsl/src/test/resources/dsl/extend/workspace.json` |
| `legacy-31.json` | `structurizr-client/src/test/resources/backwardsCompatibility/structurizr-31-workspace.json` |
| `legacy-36141.json` | `structurizr-client/src/test/resources/backwardsCompatibility/structurizr-36141-workspace.json` |
| `legacy-39459.json` | `structurizr-client/src/test/resources/backwardsCompatibility/structurizr-39459-workspace.json` |
| `views-without-order.json` | `structurizr-client/src/test/resources/backwardsCompatibility/views-without-order.json` |

The `legacy-*` files come from older Structurizr versions, with fields it no longer writes,
such as `defaultTags`, `branding`, and Graphviz layouts.
