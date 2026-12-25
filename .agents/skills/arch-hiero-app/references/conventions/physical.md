# Physical conventions

- A new diagram has an **End User** zone at the top and an **Intranet** network with **Perimeter**, **Business**, and **Restricted** zones stacked in it. Rename the network for a data centre, and add a `network` beside it for each other one. A new network copies the existing one's zones and their sizes. The End User zone widens to span the networks.
- Zones stack top to bottom in their network and span its width; only their height changes. A zone 200 tall holds one row of figures. Make it 320 tall to stack two, such as a load balancer above the servers behind it.
- Figures are 120 × 100. Give a tier's figures the same `x` for vertical arrows.
- Use `instanceCount` for a cluster of identical servers, which draws one figure with "×4" beside it. Use separate figures when the copies play different roles, such as a primary and a replica.
- `serverType` is `virtual-machine` or `container`, or omitted for a physical server. `databaseType` sets the database's logo and its arrows' usual port.
- Give arrows a `protocol` and `port`, such as `HTTPS` and `443`.
