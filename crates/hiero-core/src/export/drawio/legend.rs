//! Drawing a diagram legend as draw.io cells.

use super::{
    BACKGROUND, LEGEND_BAND, LEGEND_BORDER, LEGEND_FOOTER, LEGEND_HEADER, LEGEND_ICON,
    LEGEND_MUTED, LEGEND_PADDING, Legend, Point, Rect, Style, TEXT, base64, cell, escape_xml,
    fmt_num, rect_attributes, round2, rounded,
};

impl Legend {
    /// The legend's cells, with its top-left corner at `at`, its lines drawn in `line_color`
    /// and its own border `border_width` wide, as the diagram's elements' lines are.
    pub fn cells(&self, at: Point, line_color: &str, border_width: f64) -> Vec<String> {
        let layout = self.layout(at);
        let (x, y, w, h) = (at.x, at.y, layout.width, layout.height);
        let column = layout.column;
        let text =
            |id: &str, r: Rect, value: &str, size: f64, align: &str, color: &str, bold: bool| {
                let style = Style::new()
                    .set("text", 1)
                    .set("html", 1)
                    .set("whiteSpace", "wrap")
                    .set("align", align)
                    .set("verticalAlign", "middle")
                    .set("spacing", 0)
                    .set("strokeColor", "none")
                    .set("fillColor", "none")
                    .set("fontColor", color)
                    .num("fontSize", size)
                    .set("fontStyle", u8::from(bold));
                cell(
                    id,
                    &escape_xml(&escape_xml(value)),
                    &style.build(),
                    "1",
                    &rect_attributes(r),
                )
            };
        let band = |id: &str, top: f64, height: f64, value: &str| {
            let style = Style::new()
                .set("html", 1)
                .set("rounded", 0)
                .set("fillColor", LEGEND_BAND)
                .set("strokeColor", "none")
                .set("fontColor", TEXT)
                .set("fontSize", 14)
                .set("fontStyle", 1);
            cell(
                id,
                &escape_xml(value),
                &style.build(),
                "1",
                &rect_attributes(Rect::new(x + 1.0, top, w - 2.0, height)),
            )
        };
        let frame = rounded(Style::new().set("html", 1))
            .set("fillColor", BACKGROUND)
            .set("strokeColor", LEGEND_BORDER)
            .num("strokeWidth", border_width);
        let mut cells = vec![
            cell(
                "legend",
                "",
                &frame.build(),
                "1",
                &rect_attributes(Rect::new(x, y, w, h)),
            ),
            band("legend-title", y + 1.0, LEGEND_HEADER - 1.0, "Legend"),
            band(
                "legend-footer",
                y + h - LEGEND_FOOTER,
                LEGEND_FOOTER - 1.0,
                "",
            ),
        ];
        for (i, (l, at)) in self.lines.iter().zip(&layout.lines).enumerate() {
            let mut style = Style::new()
                .set("html", 1)
                .set("rounded", 0)
                .set("endArrow", "block")
                .set("endFill", 1)
                .set("endSize", 5)
                .set("strokeColor", line_color)
                .set("strokeWidth", 2);
            if l.dashed {
                style = style.set("dashed", 1).set("dashPattern", "4 2 4 2");
            }
            let middle = fmt_num(round2(at.y + 9.0));
            cells.push(format!(
                "        <mxCell id=\"legend-line-{i}\" value=\"\" style=\"{}\" edge=\"1\" parent=\"1\">\n          <mxGeometry relative=\"1\" as=\"geometry\">\n            <mxPoint x=\"{}\" y=\"{middle}\" as=\"sourcePoint\" />\n            <mxPoint x=\"{}\" y=\"{middle}\" as=\"targetPoint\" />\n          </mxGeometry>\n        </mxCell>",
                style.build(),
                fmt_num(round2(at.x)),
                fmt_num(round2(at.x + 36.0)),
            ));
            cells.push(text(
                &format!("legend-line-{i}-label"),
                Rect::new(at.x + 44.0, at.y, column - 46.0, 18.0),
                &l.label,
                11.0,
                "left",
                TEXT,
                false,
            ));
        }
        for (i, (s, at)) in self.swatches.iter().zip(&layout.swatches).enumerate() {
            let style = Style::new()
                .set("html", 1)
                .set("rounded", 0)
                .set("fillColor", &s.fill)
                .set("strokeColor", s.border())
                .set("strokeWidth", 1);
            cells.push(cell(
                &format!("legend-swatch-{i}"),
                "",
                &style.build(),
                "1",
                &rect_attributes(Rect::new(at.x, at.y, 14.0, 14.0)),
            ));
            cells.push(text(
                &format!("legend-swatch-{i}-label"),
                Rect::new(at.x + 22.0, at.y - 2.0, column - 24.0, 18.0),
                &s.label,
                11.0,
                "left",
                TEXT,
                false,
            ));
        }
        if let (Some(title), Some(at)) = (&self.icons_title, layout.icons_title) {
            cells.push(text(
                "legend-icons-title",
                Rect::new(at.x, at.y + 2.0, w - LEGEND_PADDING * 2.0, 18.0),
                title,
                12.0,
                "left",
                TEXT,
                true,
            ));
        }
        for (i, (icon, at)) in self.icons.iter().zip(&layout.icons).enumerate() {
            // draw.io keeps data URLs in styles without ";base64", as ";" separates styles.
            let data = base64::encode(icon.png);
            let style = Style::new()
                .set("shape", "image")
                .set("html", 1)
                .set("aspect", "fixed")
                .set("imageAspect", 0)
                .set("image", format!("data:image/png,{data}"));
            cells.push(cell(
                &format!("legend-icon-{i}"),
                "",
                &style.build(),
                "1",
                &rect_attributes(Rect::new(at.x, at.y, LEGEND_ICON, LEGEND_ICON)),
            ));
            cells.push(text(
                &format!("legend-icon-{i}-label"),
                Rect::new(at.x + 23.0, at.y - 1.0, column - 24.0, 18.0),
                &icon.label,
                11.0,
                "left",
                TEXT,
                false,
            ));
        }
        let footer = y + h - LEGEND_FOOTER + 7.0;
        let half = w / 2.0 - LEGEND_PADDING;
        cells.push(text(
            "legend-generated",
            Rect::new(x + LEGEND_PADDING, footer, half, 16.0),
            &format!("Generated {}", self.stamp.generated),
            10.0,
            "left",
            LEGEND_MUTED,
            false,
        ));
        cells.push(text(
            "legend-version",
            Rect::new(x + w / 2.0, footer, half, 16.0),
            &self.stamp.version,
            10.0,
            "right",
            TEXT,
            true,
        ));
        cells
    }
}
