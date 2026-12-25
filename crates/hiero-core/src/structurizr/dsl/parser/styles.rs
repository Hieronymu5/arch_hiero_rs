//! Styles, themes, and terminology.

use super::{
    ColorScheme, Ctx, DslFile, ElementStyle, Fail, Holder, INSTALLED_THEMES, IconPosition,
    LineStyle, Parser, R, RelationshipStyle, Routing, Shape, Tokens, Value, boolean, color, fail,
    image_type, integer, is_web, resolve,
};

impl Parser<'_> {
    pub(super) fn style_tag(t: &Tokens, keyword: &str) -> R<String> {
        if t.has(3) {
            return fail(format!("Too many tokens, expected: {keyword} <tag> {{"));
        }
        let tokens = t.without_context_start();
        if !tokens.has(1) {
            return fail(format!("Expected: {keyword} <tag> {{"));
        }
        let tag = tokens.get(1);
        if tag.is_empty() {
            return fail("A tag must be specified");
        }
        Ok(tag)
    }

    pub(super) fn element_style(&mut self, t: &Tokens, scheme: Option<ColorScheme>) -> R<usize> {
        let tag = Self::style_tag(t, "element")?;
        if let Some(i) = self
            .element_styles
            .iter()
            .position(|s| s.tag == tag && s.color_scheme == scheme)
        {
            return Ok(i);
        }
        self.element_styles.push(ElementStyle {
            tag,
            color_scheme: scheme,
            ..ElementStyle::default()
        });
        Ok(self.element_styles.len() - 1)
    }

    pub(super) fn relationship_style(
        &mut self,
        t: &Tokens,
        scheme: Option<ColorScheme>,
    ) -> R<usize> {
        let tag = Self::style_tag(t, "relationship")?;
        if let Some(i) = self
            .relationship_styles
            .iter()
            .position(|s| s.tag == tag && s.color_scheme == scheme)
        {
            return Ok(i);
        }
        self.relationship_styles.push(RelationshipStyle {
            tag,
            color_scheme: scheme,
            ..RelationshipStyle::default()
        });
        Ok(self.relationship_styles.len() - 1)
    }

    pub(super) fn element_style_field(
        &mut self,
        i: usize,
        t: &Tokens,
        lower: &str,
        path: &str,
    ) -> R<()> {
        let value = || t.one(&format!("{lower} <value>"));
        match lower {
            "shape" => {
                let v = value()?;
                let shape = Shape::VALUES
                    .iter()
                    .find(|s| s.to_lowercase() == v.to_lowercase())
                    .and_then(|s| Shape::parse(s));
                let Some(shape) = shape else {
                    return fail(format!("The shape \"{}\" is not valid", v.to_lowercase()));
                };
                self.element_styles[i].shape = Some(shape);
            }
            "background" | "stroke" | "color" | "colour" => {
                let c = color(&value()?)?;
                let style = &mut self.element_styles[i];
                match lower {
                    "background" => style.background = Some(c),
                    "stroke" => style.stroke = Some(c),
                    _ => style.color = Some(c),
                }
            }
            "strokewidth" => {
                let n = integer(
                    &value()?,
                    "Stroke width must be an integer between 1 and 10",
                )?;
                self.element_styles[i].stroke_width = Some(n.clamp(1, 10) as f64);
            }
            "border" => {
                let v = value()?;
                let Some(border) = LineStyle::VALUES
                    .iter()
                    .find(|s| s.to_lowercase() == v.to_lowercase())
                    .and_then(|s| LineStyle::parse(s))
                else {
                    return fail("Expected: border <solid|dashed|dotted>");
                };
                self.element_styles[i].border = Some(border);
            }
            "opacity" => {
                let n = integer(&value()?, "Opacity must be an integer between 0 and 100")?;
                self.element_styles[i].opacity = Some(n.clamp(0, 100) as f64);
            }
            "width" | "height" | "fontsize" => {
                let what = match lower {
                    "fontsize" => "Font size",
                    "width" => "Width",
                    _ => "Height",
                };
                let n = integer(&value()?, &format!("{what} must be a positive integer"))? as f64;
                let style = &mut self.element_styles[i];
                match lower {
                    "width" => style.width = Some(n),
                    "height" => style.height = Some(n),
                    _ => style.font_size = Some(n),
                }
            }
            "metadata" | "description" => {
                let b = boolean(&value()?, &format!("Expected: {lower} <true|false>"))?;
                if lower == "metadata" {
                    self.element_styles[i].metadata = Some(b);
                } else {
                    self.element_styles[i].description = Some(b);
                }
            }
            "icon" => {
                let icon = value()?;
                if icon.starts_with("data:image/") || is_web(&icon) {
                    self.element_styles[i].icon = Some(icon);
                    return Ok(());
                }
                let target = resolve(path, &icon);
                let Some(base64) = self.base64(&target) else {
                    return fail(format!("{icon} does not exist"));
                };
                self.element_styles[i].icon =
                    Some(format!("data:{};base64,{base64}", image_type(&target)));
            }
            "iconposition" => {
                let v = value()?;
                let Some(position) = IconPosition::VALUES
                    .iter()
                    .find(|p| p.to_lowercase() == v.to_lowercase())
                    .and_then(|p| IconPosition::parse(p))
                else {
                    return fail("Expected: iconPosition <Top|Bottom|Left>");
                };
                self.element_styles[i].icon_position = Some(position);
            }
            "properties" => self
                .stack
                .push(Ctx::Properties(vec![Holder::ElementStyle(i)])),
            _ => return fail("Unexpected tokens"),
        }
        Ok(())
    }

    pub(super) fn relationship_style_field(&mut self, i: usize, t: &Tokens, lower: &str) -> R<()> {
        let value = || t.one(&format!("{lower} <value>"));
        match lower {
            "thickness" => {
                let n = integer(&value()?, "Thickness must be a positive integer")?;
                self.relationship_styles[i].thickness = Some(n as f64);
            }
            "color" | "colour" => {
                let c = color(&value()?)?;
                self.relationship_styles[i].color = Some(c);
            }
            "dashed" => {
                let b = boolean(&value()?, "Expected: dashed <true|false>")?;
                self.relationship_styles[i].dashed = Some(b);
            }
            "opacity" => {
                let n = integer(&value()?, "Opacity must be an integer between 0 and 100")?;
                self.relationship_styles[i].opacity = Some(n.clamp(0, 100) as f64);
            }
            "width" | "fontsize" => {
                let n = integer(&value()?, "Must be a positive integer")? as f64;
                if lower == "width" {
                    self.relationship_styles[i].width = Some(n);
                } else {
                    self.relationship_styles[i].font_size = Some(n);
                }
            }
            "position" => {
                let n = integer(&value()?, "Position must be an integer between 0 and 100")?;
                self.relationship_styles[i].position = Some(n.clamp(0, 100) as f64);
            }
            "style" => {
                let v = value()?;
                let Some(line) = LineStyle::VALUES
                    .iter()
                    .find(|s| s.to_lowercase() == v.to_lowercase())
                    .and_then(|s| LineStyle::parse(s))
                else {
                    return fail("Expected: style <solid|dashed|dotted>");
                };
                self.relationship_styles[i].style = Some(line);
            }
            "routing" => {
                let v = value()?;
                let Some(routing) = Routing::VALUES
                    .iter()
                    .find(|s| s.to_lowercase() == v.to_lowercase())
                    .and_then(|s| Routing::parse(s))
                else {
                    return fail("Expected: routing <direct|orthogonal|curved>");
                };
                self.relationship_styles[i].routing = Some(routing);
            }
            "jump" | "metadata" | "description" => {
                let b = boolean(&value()?, &format!("Expected: {lower} <true|false>"))?;
                let s = &mut self.relationship_styles[i];
                match lower {
                    "jump" => s.jump = Some(b),
                    "metadata" => s.metadata = Some(b),
                    _ => s.description = Some(b),
                }
            }
            "properties" => self
                .stack
                .push(Ctx::Properties(vec![Holder::RelationshipStyle(i)])),
            _ => return fail("Unexpected tokens"),
        }
        Ok(())
    }

    pub(super) fn theme(&mut self, t: &Tokens, lower: &str, path: &str) -> R<()> {
        if !t.has(1) {
            return fail(if lower == "theme" {
                "Expected: theme <name|url|file>"
            } else {
                "Expected: themes <name|url|file> [name|url|file] ... [name|url|file]"
            });
        }
        if lower == "theme" && t.has(2) {
            return fail("Too many tokens, expected: theme <name|url|file>");
        }
        for i in 1..t.size() {
            let token = t.get(i);
            let theme = if token.to_lowercase() == "default" {
                "https://static.structurizr.com/themes/default/theme.json".to_owned()
            } else {
                token
            };
            if INSTALLED_THEMES.contains(&theme.as_str()) || is_web(&theme) {
                if !self.themes.contains(&theme) {
                    self.themes.push(theme);
                }
            } else {
                let target = resolve(path, &theme);
                let Some(DslFile::Text(text)) = self.files.get(&target) else {
                    return fail(format!("Theme {theme} does not exist at {target}"));
                };
                let json: Value = serde_json::from_str(text)
                    .map_err(|e| Fail::Message(format!("Theme {theme} isn't valid JSON: {e}")))?;
                for style in json
                    .get("elements")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let style: ElementStyle =
                        serde_json::from_value(style.clone()).map_err(|e| {
                            Fail::Message(format!(
                                "Theme {theme} has a style that can’t be read: {e}"
                            ))
                        })?;
                    self.element_styles.push(style);
                }
                for style in json
                    .get("relationships")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let style: RelationshipStyle =
                        serde_json::from_value(style.clone()).map_err(|e| {
                            Fail::Message(format!(
                                "Theme {theme} has a style that can’t be read: {e}"
                            ))
                        })?;
                    self.relationship_styles.push(style);
                }
            }
        }
        Ok(())
    }

    pub(super) fn terminology_line(&mut self, t: &Tokens, lower: &str) -> R<()> {
        if lower == "metadata" {
            let symbol = match t
                .one("metadata <square|round|curly|angle|double-angle|none>")?
                .to_lowercase()
                .as_str()
            {
                "square" => "SquareBrackets",
                "round" => "RoundBrackets",
                "curly" => "CurlyBrackets",
                "angle" => "AngleBrackets",
                "double-angle" => "DoubleAngleBrackets",
                "none" => "None",
                _ => {
                    return fail(format!(
                        "The symbol type \"{}\" is not valid",
                        t.get(1).to_lowercase()
                    ));
                }
            };
            self.metadata_symbols = Some(symbol);
            return Ok(());
        }
        let term = match lower {
            "person" => "person",
            "softwaresystem" => "softwareSystem",
            "container" => "container",
            "component" => "component",
            "deploymentnode" => "deploymentNode",
            "infrastructurenode" => "infrastructureNode",
            "relationship" => "relationship",
            _ => return fail("Unexpected tokens"),
        };
        let value = t.one(&format!("{term} <term>"))?;
        match self.terminology.iter_mut().find(|(k, _)| *k == term) {
            Some(existing) => existing.1 = value,
            None => self.terminology.push((term, value)),
        }
        Ok(())
    }
}
