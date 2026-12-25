# Deployed component conventions

- Add layers in order from top to bottom, such as End User, Perimeter, Business, and Restricted zones. Their `characteristics`, such as "Internet facing" or "Behind firewall", are drawn across their top.
- Add components to a layer with `parent_id`, in order from left to right. Layers and components size themselves, so positions and `resize_element` only set the order.
- Each line of a component's description is a one-line bullet, so keep lines short and use several.
- `dependency` is `internal` (yellow) or `external` (red, such as a third-party identity provider), or omitted for a core component (green).
- `protocols` are drawn across the top of a component, and `techStack` as logos along the bottom. The `techStack` ids, such as `springboot`, `angular`, and `mysql`, are listed under `propValues.techStack` in `list_diagram_types`, grouped by category. An edit with any other id is refused.
